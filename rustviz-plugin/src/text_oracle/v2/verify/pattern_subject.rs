//! A heading about just "Some" cannot distinguish the two switches
//! in `if let Some(b) = y && let Some(a) = &x`. The borrow of x, for
//! example, is conditional on *y*. The display row can identify a need
//! for disambiguation. Only the operand of the actual switch can supply
//! the name, including when it is a field or a fresh reference.
use super::*;
use crate::row_space::RowOf;
use rustc_hir as hir;
use rustc_hir::def_id::DefId;
use rustc_hir::intravisit::{self, Visitor};

pub(super) struct Peer {
    other: Location,
    constructor: Option<DefId>,
    expression: hir::HirId,
}
impl Peer {
    fn mismatch(&self, selected: DefId) -> bool {
        self.constructor.is_some_and(|written| written != selected)
    }
}

#[derive(Default)]
struct Patterns<'v>(Vec<(&'v rustc_hir::Pat<'v>, &'v hir::Expr<'v>)>);

impl<'v> Visitor<'v> for Patterns<'v> {
    fn visit_expr(&mut self, expr: &'v rustc_hir::Expr<'v>) {
        if let rustc_hir::ExprKind::Let(binding) = expr.kind {
            let pat = binding.pat.span;
            let init = binding.init.span;
            if [pat, init]
                .iter()
                .all(|s| !s.is_dummy() && !s.is_empty() && !s.from_expansion())
            {
                self.0.push((binding.pat, binding.init));
            }
        }
        intravisit::walk_expr(self, expr);
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Index pairs once per body. Discriminate actual let-pattern
    // switches, not evaluations of two unrelated Boolean operands,
    // match arms, macro internals, or two views of one pattern.
    fn peers(&self) -> BTreeMap<Location, Peer> {
        let mut pats = Patterns::default();
        if let Some(body) = self
            .mir
            .source
            .def_id()
            .as_local()
            .and_then(|id| self.tcx.hir_maybe_body_owned_by(id))
        {
            pats.visit_body(body);
        }
        if pats.0.len() < 2 {
            return BTreeMap::new();
        }
        let mut rows = BTreeMap::<_, Vec<_>>::new();
        for (bb, data) in self.mir.basic_blocks.iter_enumerated() {
            let TerminatorKind::SwitchInt { discr, .. } = &data.terminator().kind else {
                continue;
            };
            let split = self.mir.terminator_loc(bb);
            let Some(key) = discr.place().and_then(|p| p.as_local()) else {
                continue;
            };
            let Some([def]) = self.definitions.get(&key).map(Vec::as_slice) else {
                continue;
            };
            let Some((out, Rvalue::Discriminant(input))) = self.assignment(*def) else {
                continue;
            };
            let Some(adt) = input.ty(self.mir, self.tcx).ty.ty_adt_def() else {
                continue;
            };
            let at = self.mir.source_info(split).span;
            let read = self.mir.source_info(*def).span;
            if !self.reachable.contains(&split) || !adt.is_enum() || out.as_local() != Some(key) {
                continue;
            }
            let Some(&(pat, init)) = only(
                pats.0
                    .iter()
                    .filter(|(p, x)| p.span == at && x.span == read),
            ) else {
                continue;
            };
            let constructor = self
                .pattern_constructor(pat)
                .filter(|id| adt.variants().iter().any(|v| v.def_id == *id));
            rows.entry(self.tcx.row_of(at).0).or_default().push((
                split,
                at,
                adt.did(),
                constructor,
                init.hir_id,
            ));
        }
        let mut peers = BTreeMap::new();
        for tests in rows.values() {
            for &(split, span, adt, constructor, expression) in tests {
                if let Some(&(other, _, _, _, _)) = tests
                    .iter()
                    .find(|(_, at, ty, _, _)| *at != span && *ty == adt)
                {
                    peers.insert(
                        split,
                        Peer {
                            other,
                            constructor,
                            expression,
                        },
                    );
                }
            }
        }
        peers
    }

    pub(super) fn pattern_subject(
        &self,
        split: Location,
        def: Location,
        input: Place<'tcx>,
        selected: DefId,
    ) -> Option<Box<TestedInput>> {
        let peer = self
            .pattern_peers
            .get_or_init(|| self.peers())
            .get(&split)?;
        let (subject, reads) = self
            .tested_place(def, input)
            .or_else(|| self.pattern_call_result(peer, def, input))
            .unwrap_or_else(|| {
                (
                    PatternSubject::Unnamed {
                        discriminant: PlaceId::new(self.tcx, input),
                    },
                    vec![def],
                )
            });
        Some(Box::new(TestedInput {
            subject,
            split,
            other: peer.other,
            mismatch: peer.mismatch(selected),
            reads,
        }))
    }

    fn tested_place(
        &self,
        def: Location,
        input: Place<'tcx>,
    ) -> Option<(PatternSubject, Vec<Location>)> {
        let (subject, reads) = if self.names.contains_key(&input.local) {
            (input, vec![def])
        } else {
            // Do not chase a pointer parameter or a method result.
            // A direct borrow of this very operand is required.
            let [ProjectionElem::Deref] = &input.projection[..] else {
                return None;
            };
            let &[at] = self.definitions.get(&input.local)?.as_slice() else {
                return None;
            };
            let (temp, Rvalue::Ref(_, _, from)) = self.assignment(at)? else {
                return None;
            };
            if temp.as_local() != Some(input.local)
                || self.exposed.contains(&input.local)
                || self.mir.local_decls[input.local].is_user_variable()
                || self.mir.source_info(at).span != self.mir.source_info(def).span
            {
                return None;
            }
            self.straight(at, def)?;
            (*from, vec![at, def])
        };
        self.names.get(&subject.local)?;
        let place = self.named(subject)?;
        Some((PatternSubject::Place { place }, reads))
    }

    // A temporary discriminant can belong to a call. Recover the
    // written test only for a uniquely defined, directly tested result.
    // Restrict the excerpt to an unexpanded call with no arguments (or
    // a method with one receiver). A function pointer must itself be
    // copied directly from the resolved, unshadowed local.
    fn pattern_call_result(
        &self,
        peer: &Peer,
        def: Location,
        input: Place<'tcx>,
    ) -> Option<(PatternSubject, Vec<Location>)> {
        let result = input.as_local()?;
        let &[call] = self.definitions.get(&result)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Call {
            destination,
            target: Some(block),
            call_source: CallSource::Normal,
            func,
            args,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let span = self.mir.source_info(call).span;
        let hir::Node::Expr(e) = self.tcx.hir_node(peer.expression) else {
            return None;
        };
        if *destination != input
            || span != e.span
            || e.span != self.mir.source_info(def).span
            || span.is_dummy()
            || span.from_expansion()
            || self.exposed.contains(&result)
            || self.mir.local_decls[result].is_user_variable()
            || *block != def.block
            || self.prev.get(&block.start_location())?.as_slice() != [call]
        {
            return None;
        }
        self.straight(block.start_location(), def)?;
        let tc = self.tcx.typeck(e.hir_id.owner);
        let written = self.tcx.sess.source_map().span_to_snippet(span).ok()?;
        if written.len() > 45
            || written.contains("..")
            || !written
                .chars()
                .all(|c| c.is_alphanumeric() || "._()".contains(c))
        {
            return None;
        }
        match e.kind {
            hir::ExprKind::MethodCall(_, receiver, [], _) if args.len() == 1 => {
                let hir::ExprKind::Path(path) = &receiver.kind else {
                    return None;
                };
                if !matches!(tc.qpath_res(path, receiver.hir_id), hir::def::Res::Local(_))
                    || tc.type_dependent_def_id(e.hir_id)? != func.const_fn_def()?.0
                {
                    return None;
                }
            }
            hir::ExprKind::Call(f, []) if args.is_empty() => {
                let hir::ExprKind::Path(path) = &f.kind else {
                    return None;
                };
                match tc.expr_ty(f).kind() {
                    ty::FnDef(id, _) if *id == func.const_fn_def()?.0 => (),
                    ty::FnPtr(..)
                        if matches!(tc.qpath_res(path, f.hir_id), hir::def::Res::Local(_)) =>
                    {
                        let temp = func.place()?.as_local()?;
                        let &[copy] = self.definitions.get(&temp)?.as_slice() else {
                            return None;
                        };
                        let (dest, Rvalue::Use(Operand::Copy(from))) = self.assignment(copy)?
                        else {
                            return None;
                        };
                        if dest.as_local() != Some(temp)
                            || self.exposed.contains(&temp)
                            || self.mir.local_decls[temp].is_user_variable()
                            || self.mir.source_info(copy).span != f.span
                            || written != format!("{}()", self.names.get(&from.as_local()?)?)
                        {
                            return None;
                        }
                        self.straight(copy, call)?;
                    }
                    _ => return None,
                }
            }
            _ => return None,
        }
        Some((
            PatternSubject::Result {
                written,
                expression: e.hir_id.local_id.as_u32(),
                call,
            },
            vec![call, def],
        ))
    }

    // Read forward from the proposed witness. Reconstruct the named
    // place and the unique enum discriminant that selects this edge.
    pub(super) fn check_pattern_subject(
        &self,
        split: Location,
        leg: Location,
        cue: &Cue,
        tested: &TestedInput,
    ) -> Option<()> {
        let Cue::Enum {
            choice: Choice::Variant(name),
            def,
            source,
            value,
            selected,
            ..
        } = cue
        else {
            return None;
        };
        let (&at, prior) = tested.reads.split_last()?;
        let (dest, Rvalue::Discriminant(input)) = self.assignment(at)? else {
            return None;
        };
        let TerminatorKind::SwitchInt { discr, targets } = self.term(split)? else {
            return None;
        };
        let peer = self.pattern_peers.get()?.get(&split)?;
        if tested.split != split
            || tested.other == split
            || !self.real_edge(split, leg)
            || peer.other != tested.other
            || tested.mismatch != peer.mismatch(*selected)
            || *def != format!("{at:?}")
            || *source != PlaceId::new(self.tcx, *input)
            || *dest != discr.place()?
            || self.definitions.get(&dest.as_local()?)?.as_slice() != [at]
        {
            return None;
        }
        self.straight(at, split)?;
        let adt = input.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        let (index, d) = only(
            adt.discriminants(self.tcx)
                .filter(|(_, d)| targets.target_for_value(d.val).start_location() == leg),
        )?;
        if *selected != adt.variant(index).def_id
            || adt.variant(index).name.as_str() != name.as_str()
            || *value != d.val.to_string()
        {
            return None;
        }
        let place = match &tested.subject {
            PatternSubject::Unnamed { discriminant } => {
                return (prior.is_empty() && discriminant == source).then_some(())
            }
            PatternSubject::Result {
                written,
                expression,
                call,
            } => {
                let TerminatorKind::Call {
                    destination,
                    target: Some(block),
                    ..
                } = self.term(*call)?
                else {
                    return None;
                };
                if prior != [*call]
                    || *destination != *input
                    || at.block != *block
                    || self.definitions.get(&input.as_local()?)?.as_slice() != [*call]
                    || peer.expression.local_id.as_u32() != *expression
                    || self
                        .tcx
                        .sess
                        .source_map()
                        .span_to_snippet(self.mir.source_info(at).span)
                        .ok()?
                        != *written
                {
                    return None;
                }
                let (checked, reads) = self.pattern_call_result(peer, at, *input)?;
                return (checked == tested.subject && reads == tested.reads).then_some(());
            }
            PatternSubject::Place { place } => place,
        };
        let expected = match prior {
            [] => *input,
            [borrow] => {
                let (slot, Rvalue::Ref(_, _, object)) = self.assignment(*borrow)? else {
                    return None;
                };
                if slot.as_local()? != input.local
                    || input.projection[..] != [ProjectionElem::Deref]
                    || self.mir.local_decls[input.local].is_user_variable()
                    || self.definitions.get(&input.local)?.as_slice() != [*borrow]
                    || self.exposed.contains(&input.local)
                    || self.mir.source_info(*borrow).span != self.mir.source_info(at).span
                {
                    return None;
                }
                self.straight(*borrow, at)?;
                *object
            }
            _ => return None,
        };
        self.names.get(&expected.local)?;
        (&self.named(expected)? == place).then_some(())
    }
}
