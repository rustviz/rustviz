//! A reference can outlast rustc's separate tracking of its reborrow
//! through an unnamed slot. Prove the storage kill as well as continued
//! region membership, independently of the reference's visible use.
use super::*;

mod branches;

#[derive(Clone, Copy)]
pub(in super::super) enum IntermediateCut {
    Receipt,
    Input,
    Handoff,
    Supply,
    Parent,
    IndexedField,
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn intermediate_visit(&self, p: &Proven) -> Option<(Location, IntermediateCut)> {
        if p.expansion.is_some() || p.execution.reborrow.is_some() {
            return None;
        }
        match (p.fact(), &p.domain.witness) {
            (
                Fact::Store {
                    dest,
                    origin: None,
                    stored: None,
                    iterator: false,
                },
                MarkWitness::Point(Cut::At(issue)),
            ) => {
                let (place, _) = self.assignment(*issue)?;
                if !matches!(dest.ty, Category::SharedRef | Category::MutRef)
                    || !dest.id.projection.is_empty()
                    || place.as_local()? != dest.id.local
                    || self.shadowed.contains(&dest.id.local)
                {
                    return None;
                }
                Some((*issue, IntermediateCut::Receipt))
            }
            (
                Fact::Result {
                    via:
                        ResultPath::Deref {
                            borrow: Some(site),
                            receiver: Some(_),
                            ..
                        },
                    ..
                },
                MarkWitness::Edge(call, normal),
            ) => {
                let [.., issue, last] = p.route() else {
                    return None;
                };
                let (input, _) = self.assignment(*issue)?;
                let TerminatorKind::Call {
                    args,
                    target: Some(target),
                    func,
                    ..
                } = self.term(*call)?
                else {
                    return None;
                };
                let [arg] = args.as_ref() else { return None };
                if call != last
                    || site != &format!("{issue:?}")
                    || !matches!(arg.node, Operand::Move(value) if value==*input)
                    || self.tcx.trait_of_assoc(func.const_fn_def()?.0)?
                        != self.tcx.lang_items().deref_mut_trait()?
                    || target.start_location() != *normal
                    || !self.real_edge(*call, *normal)
                    || self.prev.get(normal)?.as_slice() != [*call]
                    || self.consumer(*issue, *input)? != *call
                {
                    return None;
                }
                Some((*issue, IntermediateCut::Input))
            }
            (
                Fact::Borrow {
                    loan,
                    to: None,
                    usage: None,
                    formatting: None,
                },
                MarkWitness::Point(Cut::At(at)),
            ) => self
                .selected_reborrow(p, loan, *at)
                .map(|issue| (issue, IntermediateCut::Parent)),
            (Fact::Handoff { delivery: d }, MarkWitness::Point(Cut::At(at))) => {
                if let Some(Parcel::ReturnBorrow { .. }) = d.parcel {
                    return self
                        .indexed_field_cut(p, d, *at)
                        .map(|issue| (issue, IntermediateCut::IndexedField));
                }
                if d.source_side {
                    return self
                        .moved_reborrow(p, d, *at)
                        .map(|issue| (issue, IntermediateCut::Supply));
                }
                let ItemOrigin::Borrow {
                    issue,
                    kind: LoanKind::Mutable,
                    ..
                } = &d.origin
                else {
                    return None;
                };
                let Recipient::Binding { root, .. } = &d.destination else {
                    return None;
                };
                let (to, Rvalue::Ref(_, _, from)) = self.assignment(*issue)? else {
                    return None;
                };
                if root.local == RETURN_PLACE
                    || !d.definitions.contains(issue)
                    || d.input.as_ref()? != &PlaceId::new(self.tcx, *to)
                    || !p.route().contains(issue)
                    || !p.route().contains(at)
                    || self.names.contains_key(&to.as_local()?)
                {
                    return None;
                }
                // A selected arm can supply a scratch slot with several
                // definitions. Exclude automatic inner references used
                // only to prepare another unnamed reference.
                match from.projection.as_ref() {
                    [ProjectionElem::Deref]
                        if self.definitions.get(&to.local)?.len() > 1
                            && !self.inserted_reference(*issue, *to)?
                            && !self.direct_join(*issue, *to)
                            && self.definitions.get(&from.local)?.iter().all(|&x| {
                                matches!(self.assignment(x), Some((_, Rvalue::Ref(..))))
                            }) => {}
                    [ProjectionElem::Deref, ProjectionElem::Deref] if !d.components.is_empty() => {}
                    _ => return None,
                }
                Some((*issue, IntermediateCut::Handoff))
            }
            _ => None,
        }
    }

    fn inserted_reference(&self, issue: Location, to: Place<'tcx>) -> Option<bool> {
        use rustc_hir::intravisit::{self, Visitor};
        use ty::adjustment::{Adjust, AutoBorrow};
        struct Adjusted<'tcx> {
            tcx: TyCtxt<'tcx>,
            typeck: &'tcx ty::TypeckResults<'tcx>,
            span: rustc_span::Span,
            target: Ty<'tcx>,
            found: bool,
        }
        impl<'tcx> Visitor<'tcx> for Adjusted<'tcx> {
            fn visit_expr(&mut self, expr: &'tcx rustc_hir::Expr<'tcx>) {
                if expr.span == self.span && self.typeck.hir_owner == expr.hir_id.owner {
                    self.found |= self.typeck.expr_adjustments(expr).iter().any(|adj| {
                        matches!(adj.kind, Adjust::Borrow(AutoBorrow::Ref(..)))
                            && self.tcx.erase_and_anonymize_regions(adj.target) == self.target
                    });
                }
                intravisit::walk_expr(self, expr);
            }
        }
        let def = self.mir.source.def_id().as_local()?;
        let body = self.tcx.hir_maybe_body_owned_by(def)?;
        if !self.tcx.has_typeck_results(def) {
            return None;
        }
        let mut adjusted = Adjusted {
            tcx: self.tcx,
            typeck: self.tcx.typeck(def),
            span: self.mir.source_info(issue).span,
            target: self
                .tcx
                .erase_and_anonymize_regions(to.ty(self.mir, self.tcx).ty),
            found: false,
        };
        adjusted.visit_body(body);
        Some(adjusted.found)
    }
}

impl<'tcx> state::State<'_, 'tcx> {
    pub(super) fn intermediate_cut(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
    ) -> Option<(IntermediateCut, String)> {
        let (issue, place) = c.intermediate_visit(p)?;
        let (dest, Rvalue::Ref(region, kind, src)) = c.assignment(issue)? else {
            return None;
        };
        let base = src.local;
        let ty::ReVar(vid) = region.kind() else {
            return None;
        };
        let k = *c.issues.get(&issue)?;
        let (&start, bd) = c.bwf.borrow_set.location_map().get_index(k)?;
        if start != issue
            || bd.assigned_place() != *dest
            || bd.borrowed_place() != *src
            || bd.kind() != *kind
            || bd.region() != vid
            || !matches!(
                kind,
                BorrowKind::Shared
                    | BorrowKind::Mut {
                        kind: MutBorrowKind::Default
                    }
            )
            || !c.raw.issued.contains(&(k as u32, loc(issue)))
            || c.mir[issue.block].is_cleanup
            || !c.reachable.contains(&issue)
            || c.mir.source_info(issue).span.from_expansion()
            || base == dest.as_local()?
            || base.index() <= c.mir.arg_count
            || c.names.contains_key(&base)
            || c.mir.local_decls[base].is_user_variable()
            || !matches!(src.projection.first(), Some(ProjectionElem::Deref))
            || !matches!(c.mir.local_decls[base].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
        {
            return None;
        }
        // On a plain transfer there is no branch between the Ref and
        // StorageDead. For the adjustment, follow only DerefMut's
        // normal result and reject other ways into that block.
        let (block, offset) = match (&p.domain.witness, place) {
            (MarkWitness::Edge(call, normal), IntermediateCut::Input) => {
                if issue.block != call.block || issue.statement_index >= call.statement_index {
                    return None;
                }
                (normal.block, normal.statement_index)
            }
            _ => (issue.block, issue.statement_index + 1),
        };
        let mut deaths = scope_exit::storage_ends(c.mir, base)
            .into_iter()
            .filter(|x| x.block == block && x.statement_index >= offset);
        let cut = deaths.next()?;
        let to = cut.successor_within_block();
        let points = c.raw.regions.get(&vid.as_u32())?;
        if deaths.next().is_some()
            || !c.real_edge(cut, to)
            || !c.live_since(issue, Some(k), vid.as_u32(), cut)
            || !c.raw.killed.contains(&(k as u32, loc(cut)))
            || ![issue, cut, to].iter().all(|&at| points.contains(&loc(at)))
            || !self.in_scope(k, issue, true)
            || !self.in_scope(k, cut, false)
            || self.in_scope(k, cut, true)
            || self.in_scope(k, to, false)
        {
            return None;
        }
        Some((place,format!(" → bw{k} issued at {issue:?} through {base:?} → {cut:?} StorageDead({base:?}) → {to:?}, untracked, '?{} region continues",vid.as_u32())))
    }
}
