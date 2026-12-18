//! A static is initialized by its own MIR body. No use of that
//! allocation in a function proves what was written here.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::def::DefKind;
mod access;

impl Compiler<'_, '_> {
    pub(super) fn static_destination(&self) -> Option<(Named, bool, usize)> {
        let id = self.mir.source.def_id().as_local()?;
        let DefKind::Static {
            mutability,
            nested: false,
            ..
        } = self.tcx.def_kind(id)
        else {
            return None;
        };
        let rustc_hir::Node::Item(item) = self.tcx.hir_node_by_def_id(id) else {
            return None;
        };
        let name = self.tcx.hir_node_by_def_id(id).ident()?;
        let span = self.tcx.def_span(id);
        if item.owner_id.def_id != id
            || span.from_expansion()
            || span.is_dummy()
            || name.span.from_expansion()
            || !item.span.contains(name.span)
            || self.tcx.item_name(id.to_def_id()) != name.name
        {
            return None;
        }
        let ty = self.mir.return_ty();
        let declared = self
            .tcx
            .type_of(id)
            .instantiate_identity()
            .skip_normalization();
        if self.tcx.erase_and_anonymize_regions(ty)
            != self.tcx.erase_and_anonymize_regions(declared)
        {
            return None;
        }
        let place = Named {
            components: Vec::new(),
            id: PlaceId::local(RETURN_PLACE),
            name: name.name.to_string(),
            ty: self.category(ty),
        };
        Some((place, mutability.is_mut(), self.tcx.row_of(span).0))
    }

    // An item has one final value. A branch that supplies only one of
    // several possible values cannot justify a literal or call name.
    fn initial_contents(&self, at: Location) -> Option<InitialContents> {
        if let Some((dest, rv)) = self.assignment(at) {
            if dest.as_local() != Some(RETURN_PLACE) {
                return None;
            }
            if matches!(self.item_read(at, rv), Some(StoreOrigin::StaticStr)) {
                return Some(InitialContents::Literal);
            }
        } else {
            match self.term(at)? {
                TerminatorKind::Call {
                    destination,
                    func,
                    target: Some(_),
                    ..
                } if destination.as_local() == Some(RETURN_PLACE) => {
                    if let Some(callee) = func
                        .const_fn_def()
                        .and_then(|(id, _)| self.written_qualifier(at, id))
                        .or_else(|| self.result_name(at, func))
                    {
                        return Some(InitialContents::Produced { callee });
                    }
                }
                TerminatorKind::Return => {}
                _ => return None,
            }
        }
        Some(match self.mir.return_ty().kind() {
            ty::Array(_, size) => InitialContents::Array {
                count: size.try_to_target_usize(self.tcx)?,
            },
            ty::Adt(adt, _) if adt.is_struct() => InitialContents::Struct {
                name: self.tcx.item_name(adt.did()).to_string(),
                fields: adt.non_enum_variant().fields.len(),
            },
            ty::Ref(_, t, _) => InitialContents::Reference {
                slice: matches!(t.kind(), ty::Slice(_)),
            },
            _ => InitialContents::Value {
                label: self.value_label(Place::from(RETURN_PLACE))?,
            },
        })
    }

    pub(super) fn static_initializer(
        &self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        let Some((dest, mutable, row)) = self.static_destination() else {
            return;
        };
        let body = w.base.body.def_index();
        let mut cols = extra
            .columns
            .iter()
            .filter(|(_, (b, ps))| *b == body && ps.as_slice() == std::slice::from_ref(&dest.id));
        let (Some((&hash, _)), None) = (cols.next(), cols.next()) else {
            return;
        };
        // Prefer the precise assignment or successful call. At a
        // join, restrict the claim to the type at the return point.
        let at = match self.definitions.get(&RETURN_PLACE).map(Vec::as_slice) {
            Some(&[at]) => at,
            Some(_) => {
                let mut ends = self
                    .reachable
                    .iter()
                    .copied()
                    .filter(|&pt| matches!(self.term(pt), Some(TerminatorKind::Return)));
                let (Some(at), None) = (ends.next(), ends.next()) else {
                    return;
                };
                at
            }
            None => return,
        };
        let Some(value) = self.initial_contents(at) else {
            return;
        };
        let Some(node) = extra.reserve(body, at, row, "dot", "static_init", dest.name.clone())
        else {
            return;
        };
        let mut domain = w.base.clone();
        let (witness, cut) = if let Some(TerminatorKind::Call {
            target: Some(bb), ..
        }) = self.term(at)
        {
            let to = bb.start_location();
            (
                MarkWitness::Point(Cut::AfterNormal(at)),
                Cut::OnEdge(at, to),
            )
        } else {
            (MarkWitness::Point(Cut::At(at)), Cut::At(at))
        };
        domain.mark = MarkRef::Operand(at);
        domain.witness = witness;
        out.push(Proven {
            evidence: format!(
                "{} initialized at {at:?} {}",
                dest.name,
                self.raw.mir.steps[&loc(at)].stmt
            ),
            fact: Fact::StaticInit {
                dest,
                hash,
                mutable,
                value,
            },
            execution: Default::default(),
            node,
            domain,
            context: vec![cut],
            route: vec![at],
            order: (0, 0, 0),
            arm: None,
            cue: None,
            both: None,
            expansion: None,
            capture: None,
            departure: None,
            last_read: None,
            approach: None,
            contrast: None,
        });
    }

    pub(super) fn check_static_initializer(
        &self,
        p: &Proven,
        dest: &Named,
        hash: u64,
        mutable: bool,
        value: &InitialContents,
        extra: &marks::Extra<'_>,
    ) -> bool {
        let Some((expected, mode, row)) = self.static_destination() else {
            return false;
        };
        let b = self.mir.source.def_id().index.as_u32();
        let Some(&(line, _)) = extra.rows.get(&row) else {
            return false;
        };
        if *dest != expected
            || mode != mutable
            || b != p.domain.body.def_index()
            || !extra
                .columns
                .get(&hash)
                .is_some_and(|(id, places)| *id == b && places.as_slice() == [expected.id])
            || extra.source_line(p.node, b) != Some(line)
        {
            return false;
        }
        let &[at] = p.route.as_slice() else {
            return false;
        };
        if !self.reachable.contains(&at)
            || self.mir[at.block].is_cleanup
            || self.initial_contents(at).as_ref() != Some(value)
        {
            return false;
        }
        if matches!(self.term(at), Some(TerminatorKind::Return)) {
            return p.domain.witness == MarkWitness::Point(Cut::At(at));
        }
        if self.definitions.get(&RETURN_PLACE).map(Vec::as_slice) != Some(&[at][..]) {
            return false;
        }
        if let Some(TerminatorKind::Call {
            target: Some(bb), ..
        }) = self.term(at)
        {
            let end = bb.start_location();
            p.domain.witness == MarkWitness::Point(Cut::AfterNormal(at))
                && p.context == [Cut::OnEdge(at, end)]
                && self.real_edge(at, end)
        } else {
            p.domain.witness == MarkWitness::Point(Cut::At(at))
        }
    }
}
