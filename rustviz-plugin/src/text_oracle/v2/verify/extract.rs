//! Projection *from* a call's result. The type of every intermediate
//! place decides the product slot or dereference, and the eventual
//! operand decides whether the recipient got a copy, move or reference.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    fn part(&self, p: Place<'tcx>) -> Option<Vec<Part>> {
        if p.projection.is_empty() {
            return None;
        }
        p.iter_projections()
            .map(|(base, e)| {
                let ty = base.ty(self.mir, self.tcx).ty;
                match e {
                    ProjectionElem::Deref if ty.is_ref() => Some(Part::Deref),
                    ProjectionElem::Field(i, _) => match ty.kind() {
                        ty::Tuple(_) => Some(Part::Field(i.index().to_string())),
                        ty::Adt(adt, _) if adt.is_struct() => Some(Part::Field(
                            adt.non_enum_variant().fields[i].name.to_string(),
                        )),
                        _ => None,
                    },
                    ProjectionElem::ConstantIndex {
                        offset,
                        from_end: false,
                        ..
                    } if ty.is_array() || ty.is_slice() => Some(Part::Element(offset)),
                    _ => None,
                }
            })
            .collect()
    }

    fn extraction(&self, rv: &Rvalue<'tcx>) -> Option<(Place<'tcx>, Extraction)> {
        match rv {
            Rvalue::Ref(
                _,
                BorrowKind::Shared
                | BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                q,
            ) => Some((*q, Extraction::Borrow)),
            Rvalue::Use(op) => {
                let q = op.place()?;
                let ty = self
                    .tcx
                    .erase_and_anonymize_regions(q.ty(self.mir, self.tcx).ty);
                let copy = self
                    .tcx
                    .type_is_copy_modulo_regions(self.mir.typing_env(self.tcx), ty);
                match (op, copy) {
                    (Operand::Move(_), false) => Some((q, Extraction::Move)),
                    (Operand::Copy(_), true) => Some((q, Extraction::Copy)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    // Only cross storage bookkeeping and reads from this same
    // freshly assigned result temporary. Each binding on a destructure
    // gets its own read, never the first read of the whole product.
    pub(super) fn extract(
        &self,
        at: Location,
        p: Place<'tcx>,
        to: &Target,
    ) -> Option<(Named, ResultPath, Vec<Location>)> {
        let local = p.as_local()?;
        if local.index() <= self.mir.arg_count
            || self.mir.local_decls[local].is_user_variable()
            || self.definitions.get(&local)?.as_slice() != [at]
        {
            return None;
        }
        // The result might itself contain exposed references. This
        // proves only the value read, never what a pointer denotes.
        // No calls or indirect writes can intervene after assignment.
        let mut cursor = at;
        for _ in 0..96 {
            let next = match self.term(cursor) {
                Some(TerminatorKind::FalseEdge { real_target, .. }) => real_target.start_location(),
                Some(TerminatorKind::Goto { target }) => target.start_location(),
                _ => {
                    let &[next] = self.next.get(&cursor)?.as_slice() else {
                        return None;
                    };
                    next
                }
            };
            if self.run(cursor, next) != Some(1) || next == at {
                return None;
            }
            cursor = next;
            let Some(stmt) = self.mir[next.block].statements.get(next.statement_index) else {
                if matches!(
                    self.term(next),
                    Some(TerminatorKind::FalseEdge { .. } | TerminatorKind::Goto { .. })
                ) {
                    continue;
                }
                return None;
            };
            match &stmt.kind {
                StatementKind::StorageLive(l) | StatementKind::StorageDead(l) if *l != local => {
                    continue
                }
                StatementKind::Nop
                | StatementKind::PlaceMention(_)
                | StatementKind::FakeRead(_) => continue,
                StatementKind::Assign(a) if a.0.local != local => {
                    let (src, mode) = self.extraction(&a.1)?;
                    if src.local != local {
                        return None;
                    }
                    let path = self.part(src)?;
                    let ty = self.category(a.0.ty(self.mir, self.tcx).ty);
                    let mut route = vec![at, next];
                    let received = self.deliver(&mut route, a.0, to, vec![], ty);
                    let dest = match received {
                        Some(Destination::Place(dest)) => dest,
                        Some(Destination::Return) => {
                            self.receiving_place(Place::from(RETURN_PLACE))?
                        }
                        _ if a.0.as_local().is_some() => continue,
                        _ => return None,
                    };
                    let via = if mode == Extraction::Borrow && path == [Part::Deref] {
                        ResultPath::Reborrow
                    } else {
                        ResultPath::Projection {
                            source: PlaceId::new(self.tcx, src),
                            path,
                            mode,
                        }
                    };
                    return Some((dest, via, route));
                }
                _ => return None,
            }
        }
        None
    }
}
