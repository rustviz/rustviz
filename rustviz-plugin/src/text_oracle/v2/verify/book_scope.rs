//! Scope and field explanations for the approved ownership examples.
//!
//! Look up a moved value by the precise operand and move path, then bind
//! the explanation to its final mark. A partial place, a reinitialized
//! owner, or two independent control-flow paths require different proofs.
use super::*;
use crate::facts::EndProjection;
use rustc_hir::LangItem;
use rustc_middle::ty::TypeVisitableExt;

mod compose;
pub(in super::super) use compose::{arrange, component_parent};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(in super::super) enum Handle {
    Rc,
    Arc,
    Weak,
}

impl Handle {
    pub(in super::super) fn name(self) -> &'static str {
        match self {
            Handle::Rc => "Rc",
            Handle::Arc => "Arc",
            Handle::Weak => "Weak",
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A whole, named handle is the object dropped. A handle inside a
    // struct does not justify this claim about the enclosing struct.
    pub(super) fn dropped_handle(&self, p: &Proven) -> Option<Handle> {
        let Fact::Drop { place, temporary: false, .. } = &p.fact else { return None };
        if !place.id.projection.is_empty()
            || p.domain.body.def_index() != self.mir.source.def_id().index.as_u32()
        {
            return None;
        }
        use crate::svg_generator::data::RcKind;
        let ty = self.mir.local_decls[place.id.local].ty;
        Some(match crate::ty_notes::rc_kind(self.tcx, ty)? {
            RcKind::Rc => Handle::Rc,
            RcKind::Arc => Handle::Arc,
            RcKind::RcWeak | RcKind::ArcWeak => Handle::Weak,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super) enum Detail {
    Handle(Handle),
    Sibling {
        moved: Named,
        destination: Named,
        sibling: Named,
        scalar: String,
    },
    Receiver {
        field: Named,
    },
    Pair {
        first: Named,
        left: Named,
        last: Named,
        right: Named,
    },
    First {
        part: Named,
        destination: Named,
    },
    Last {
        part: Named,
        destination: Named,
    },
    End,
    Remaining,
    Present {
        binding: Named,
    },
    Absent {
        line: usize,
    },
}

// Facts at distinct cuts are associated only after layout. A candidate
// cannot change a sentence before the grouping checks in compose.
pub(super) struct Candidate {
    detail: Detail,
    evidence: String,
    partner: Option<Location>,
}

impl Candidate {
    fn new(detail: Detail, evidence: String) -> Self {
        Self {
            detail,
            evidence,
            partner: None,
        }
    }

    fn paired(mut self, at: Location) -> Self {
        self.partner = Some(at);
        self
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn book_candidates(&self, md: &MoveData<'tcx>, out: &mut [Proven]) {
        for p in out {
            if let Some(w) = self.scope_wording(md, p) {
                p.execution.book_scope = Some(Box::new(w));
            }
        }
    }

    fn scope_wording(&self, md: &MoveData<'tcx>, p: &Proven) -> Option<Candidate> {
        if p.capture.is_some()
            || p.expansion.is_some()
            || p.execution.cleanup_only
            || p.contrast.is_some()
            || p.both.is_some()
            || p.execution.poll.is_some()
            || !p.execution.drop_regions.is_empty()
            || p.execution.bound_returns.is_some()
            || p.execution.jump.is_some()
            || p.execution.scope_contents.is_some()
        {
            return None;
        }
        let MarkWitness::Point(cut) = p.domain.witness else {
            return None;
        };
        match (&p.fact, cut) {
            (
                Fact::Drop {
                    place,
                    decision: DropDecision::Direct,
                    scope_resource: Some(true),
                    flag: false,
                    temporary: false,
                    exit: None,
                    leg: None,
                    ..
                },
                Cut::At(at),
            ) if place.id.projection.is_empty() => {
                let id = place.id.local;
                let ty = self.mir.local_decls[id].ty;
                let handle = p.execution.drop_handle?;
                let TerminatorKind::Drop {
                    place: actual,
                    replace: false,
                    ..
                } = self.term(at)?
                else {
                    return None;
                };
                if actual.as_local() != Some(id) || p.execution.scope_end.is_none() {
                    return None;
                }
                Some(Candidate::new(
                    Detail::Handle(handle),
                    format!(
                        "{at:?}: retained drop of {id:?} with diagnostic item {handle:?}, {ty:?}"
                    ),
                ))
            }
            (
                Fact::Drop {
                    place,
                    decision: DropDecision::Partial { parts },
                    flag: false,
                    temporary: false,
                    exit: None,
                    leg: None,
                    ..
                },
                Cut::At(at),
            ) if parts.moved && place.id.projection.is_empty() => {
                self.only_remaining(at, place, parts, p.execution.scope_end?)
            }
            (
                Fact::NoPayload {
                    place,
                    subject,
                    boxed: false,
                    checked: true,
                    variant: None,
                    known,
                    ..
                },
                Cut::At(at),
            ) if place.id == *subject && subject.projection.is_empty() => {
                if p.cue.is_some() {
                    self.option_end(md, p, at, place, known.as_deref())
                } else if known.is_none() && p.execution.early_exits.is_empty() {
                    self.remaining_scalar(md, at, place)
                } else {
                    None
                }
            }
            (Fact::FieldsMoved { place, paths }, Cut::AfterNormal(at))
                if place.id.projection.is_empty()
                    && !self.mir.local_decls[place.id.local].mutability.is_mut() =>
            {
                self.immutable_fields(md, place, paths, at)
            }
            _ => None,
        }
    }

    // Two drop-requiring direct fields of this struct, one consumed and
    // one retained. A Copy field may remain, so say "only ... is dropped"
    // without claiming the others are unreadable.
    fn only_remaining(
        &self,
        at: Location,
        owner: &Named,
        parts: &OpenProduct,
        end: Location,
    ) -> Option<Candidate> {
        let id = owner.id.local;
        let ty = self.mir.local_decls[id].ty;
        let ty::Adt(def, args) = ty.kind() else {
            return None;
        };
        if !def.is_struct()
            || def.has_dtor(self.tcx)
            || ty.has_param()
            || !owner.id.contains(&parts.skipped.id)
            || !owner.id.contains(&parts.retained.id)
        {
            return None;
        }
        let [EndProjection::Field(gone)] = parts.skipped.id.projection[..] else {
            return None;
        };
        let [EndProjection::Field(kept)] = parts.retained.id.projection[..] else {
            return None;
        };
        let TerminatorKind::Drop {
            place,
            target,
            replace: false,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        if place.as_local() != Some(id) || target.start_location() != end || gone == kept {
            return None;
        }
        let fields = &def.non_enum_variant().fields;
        let dropping = fields
            .iter_enumerated()
            .filter_map(|(i, f)| {
                self.tcx
                    .erase_and_anonymize_regions(crate::facts::type_parts::field_ty(self.tcx, self.mir, f, args))
                    .needs_drop(self.tcx, self.mir.typing_env(self.tcx))
                    .then_some(i.index())
            })
            .collect::<BTreeSet<_>>();
        if dropping != BTreeSet::from([gone, kept]) {
            return None;
        }
        let evidence = format!(
            "{at:?}: drop-requiring fields of {id:?}: {dropping:?}, field {gone} moved, \
             only {kept} retained, target {end:?}"
        );
        Some(Candidate::new(Detail::Remaining, evidence).paired(end))
    }

    // NLL emits Move for some Copy operands too. Require both the move
    // path at this location and a non-Copy transfer into a named binding.
    fn field_destination(
        &self,
        md: &MoveData<'tcx>,
        at: Location,
        owner: Local,
    ) -> Option<(Place<'tcx>, Named)> {
        let (dest, Rvalue::Use(op @ Operand::Move(src))) = self.assignment(at)? else {
            return None;
        };
        let slot = dest.as_local()?;
        if src.local != owner
            || slot == owner
            || self.passing(op) != Some(Pass::Move)
            || !md.loc_map[at]
                .iter()
                .any(|&i| md.move_paths[md.moves[i].path].place == *src)
            || self.mir.source_info(at).span.from_expansion()
            || self.shadowed.contains(&slot)
            || self.shadowed.contains(&owner)
            || !self.mir.local_decls[slot].is_user_variable()
            || self.mir[at.block].is_cleanup
            || !self.reachable.contains(&at)
        {
            return None;
        }
        let name = self.named(*dest)?;
        (name.id == PlaceId::local(slot)).then_some((*src, name))
    }

    fn one_field_transfer(
        &self,
        md: &MoveData<'tcx>,
        local: Local,
        at: Location,
    ) -> Option<(Location, Place<'tcx>, Named)> {
        let mut uses = md.moves.iter().filter_map(|m| {
            let q = md.move_paths[m.path].place;
            (q.local == local
                && !q.projection.is_empty()
                && !self.mir[m.source.block].is_cleanup
                && self.reachable.contains(&m.source))
            .then_some(m.source)
        });
        let read = uses.next()?;
        if uses.next().is_some() || !self.setup_dominates(read, at) {
            return None;
        }
        let (from, to) = self.field_destination(md, read, local)?;
        Some((read, from, to))
    }

    fn remaining_scalar(
        &self,
        md: &MoveData<'tcx>,
        at: Location,
        owner: &Named,
    ) -> Option<Candidate> {
        let id = owner.id.local;
        let decl = &self.mir.local_decls[id];
        let ty::Adt(def, args) = decl.ty.kind() else {
            return None;
        };
        if !def.is_struct()
            || def.has_dtor(self.tcx)
            || decl.mutability.is_mut()
            || decl.ty.has_param()
            || def.non_enum_variant().fields.len() != 2
        {
            return None;
        }
        let TerminatorKind::Drop {
            place,
            replace: false,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        if place.as_local() != Some(id) {
            return None;
        }
        let (read, from, to) = self.one_field_transfer(md, id, at)?;
        let [ProjectionElem::Field(field, ty)] = from.projection[..] else {
            return None;
        };
        if !self
            .tcx
            .erase_and_anonymize_regions(ty)
            .needs_drop(self.tcx, self.mir.typing_env(self.tcx))
        {
            return None;
        }
        let other = rustc_abi::FieldIdx::from_usize(1 - field.index());
        let sibling_ty = crate::facts::type_parts::field_ty(self.tcx, self.mir, &def.non_enum_variant().fields[other], args);
        if !matches!(
            sibling_ty.kind(),
            ty::Int(_) | ty::Uint(_) | ty::Bool | ty::Char | ty::Float(_)
        ) {
            return None;
        }
        let other_place =
            Place::from(id).project_deeper(&[ProjectionElem::Field(other, sibling_ty)], self.tcx);
        let evidence = format!(
            "{read:?}: {:?} = move {from:?}, sibling {other_place:?} is {sibling_ty:?} \
             (scalar), before empty drop at {at:?}",
            to.id
        );
        Some(Candidate::new(
            Detail::Sibling {
                moved: self.named(from)?,
                destination: to,
                sibling: self.named(other_place)?,
                scalar: sibling_ty.to_string(),
            },
            evidence,
        ))
    }

    fn immutable_fields(
        &self,
        md: &MoveData<'tcx>,
        owner: &Named,
        paths: &[PlaceId],
        at: Location,
    ) -> Option<Candidate> {
        let local = owner.id.local;
        let decl = &self.mir.local_decls[local];
        let ty = decl.ty;
        if self.shadowed.contains(&local) || self.mir.source_info(at).span.from_expansion() {
            return None;
        }
        match ty.kind() {
            ty::Adt(def, _)
                if def.is_struct()
                    && !def.has_dtor(self.tcx)
                    && def.non_enum_variant().fields.len() == 1
                    && paths.len() == 1 =>
            {
                // By-value method receiver, single field moved directly to _0.
                if local.index() != 1
                    || !self
                        .tcx
                        .opt_associated_item(self.mir.source.def_id())?
                        .is_method()
                {
                    return None;
                }
                let (dest, Rvalue::Use(op @ Operand::Move(src))) = self.assignment(at)? else {
                    return None;
                };
                if dest.as_local() != Some(RETURN_PLACE)
                    || src.local != local
                    || !matches!(src.projection[..], [ProjectionElem::Field(..)])
                    || PlaceId::new(self.tcx, *src) != paths[0]
                    || self.passing(op) != Some(Pass::Move)
                    || !md.loc_map[at]
                        .iter()
                        .any(|&i| md.move_paths[md.moves[i].path].place == *src)
                {
                    return None;
                }
                let evidence = format!(
                    "{at:?}: {dest:?} = move {src:?}, only field of immutable receiver {local:?}"
                );
                Some(Candidate::new(
                    Detail::Receiver {
                        field: self.named(*src)?,
                    },
                    evidence,
                ))
            }
            ty::Tuple(fields) if fields.len() == 2 && paths.len() == 2 => {
                let bb = &self.mir[at.block].statements;
                let first = Location {
                    block: at.block,
                    statement_index: (0..at.statement_index).rev().find(|&i| {
                        !matches!(
                            bb[i].kind,
                            StatementKind::StorageLive(_) | StatementKind::Nop
                        )
                    })?,
                };
                let check = |where_, idx| {
                    let (src, dest) = self.field_destination(md, where_, local)?;
                    if !matches!(src.projection[..],[ProjectionElem::Field(f,_)]if f.index()==idx)
                        || !paths.contains(&PlaceId::new(self.tcx, src))
                    {
                        return None;
                    }
                    let LocalInfo::User(BindingForm::Var(var)) =
                        self.mir.local_decls[dest.id.local].local_info()
                    else {
                        return None;
                    };
                    Some((var.pat_span, self.named(src)?, dest))
                };
                let (pattern, x, a) = check(first, 0)?;
                let (other, y, b) = check(at, 1)?;
                if pattern != other
                    || pattern.from_expansion()
                    || pattern.is_dummy()
                    || a.id == b.id
                {
                    return None;
                }
                let evidence = format!(
                    "pattern {pattern:?}, {first:?}: {:?} = move {:?}, \
                     {at:?}: {:?} = move {:?}, immutable {local:?}",
                    a.id, x.id, b.id, y.id
                );
                Some(
                    Candidate::new(
                        Detail::Pair {
                            first: x,
                            left: a,
                            last: y,
                            right: b,
                        },
                        evidence,
                    )
                    .paired(first),
                )
            }
            _ => None,
        }
    }

    fn option_end(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
        at: Location,
        owner: &Named,
        known: Option<&str>,
    ) -> Option<Candidate> {
        let local = owner.id.local;
        if local.index() == 0
            || local.index() > self.mir.arg_count
            || self.mir.local_decls[local].mutability.is_mut()
        {
            return None;
        }
        let ty::Adt(def, args) = self.mir.local_decls[local].ty.kind() else {
            return None;
        };
        if !self.tcx.is_lang_item(def.did(), LangItem::Option) {
            return None;
        }
        self.string_origin(args.type_at(0))?;
        let Cue::Enum {
            source,
            selected,
            choice: Choice::Variant(_),
            ..
        } = p.cue()?
        else {
            return None;
        };
        let (branch, edge) = p.arm()?;
        if *source != owner.id || !self.setup_dominates(edge, at) {
            return None;
        }
        let TerminatorKind::Drop {
            place,
            replace: false,
            target,
            ..
        } = self.term(at)?
        else {
            return None;
        };
        let end = target.start_location();
        if place.as_local() != Some(local)
            || !matches!(self.term(end), Some(TerminatorKind::Return))
        {
            return None;
        }
        let drops = scope_exit::direct_drops(self.mir, local);
        if drops.len() != 2 || !drops.contains(&at) {
            return None;
        }
        if self.tcx.is_lang_item(*selected, LangItem::OptionSome)
            && p.execution.moved_string
            && known.is_none()
            && p.execution.early_exits.is_empty()
        {
            let (read, from, to) = self.one_field_transfer(md, local, at)?;
            let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] = from.projection[..]
            else {
                return None;
            };
            if f.index() != 0
                || def.variant(v).def_id != *selected
                || !self.setup_dominates(edge, read)
            {
                return None;
            }
            let evidence = format!(
                "{branch:?} -> {edge:?} Some, {read:?}: {:?} = move {from:?}, \
                 empty input {at:?} before {end:?}",
                to.id
            );
            Some(Candidate::new(Detail::Present { binding: to }, evidence).paired(end))
        } else if self.tcx.is_lang_item(*selected, LangItem::OptionNone)
            && !p.execution.moved_string
            && known.is_some()
        {
            let &[(line, false, write)] = p.execution.early_exits.as_slice() else {
                return None;
            };
            if !self.setup_dominates(edge, write) || !self.setup_dominates(write, at) {
                return None;
            }
            let evidence = format!(
                "{branch:?} -> {edge:?} None, early return at {write:?} on L{line}, \
                 empty input {at:?} before {end:?}"
            );
            Some(Candidate::new(Detail::Absent { line }, evidence).paired(end))
        } else {
            None
        }
    }
}
