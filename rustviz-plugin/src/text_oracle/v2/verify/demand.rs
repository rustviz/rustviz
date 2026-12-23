//! Evidence about demand for an input within this body. Seed an
//! independent analysis of the rustc facts with a different token for
//! each reference parameter. A caller's lifetime is universal. Its
//! in-body uses are not. Do not use the inferred extent of the
//! universal lifetime to answer a question about those uses.
use super::*;
use polonius_engine::{Algorithm, Output};
use rustc_borrowck::consumers::BorrowIndex;

#[derive(Default)]
pub(super) struct InputDemand {
    // Origins carrying the probe, before a use. Its identity is
    // independent of the incoming parameter tokens.
    pub(super) through:BTreeSet<(Location,u32)>,
    pub(super) before: BTreeSet<(Location, Local)>,
    pub(super) during: BTreeSet<(Location, Local)>,
}

impl Compiler<'_, '_> {
    pub(super) fn local_demands(&self, probe: Option<Location>) -> Option<InputDemand> {
        let table = self.bwf.location_table.as_ref()?;
        let mut facts = crate::loan_flow::in_full(self.bwf.input_facts.as_ref()?);
        // Synthetic tokens, never borrow indices in a printed proof.
        facts.loan_issued_at.clear();
        facts.loan_killed_at.clear();
        facts.loan_invalidated_at.clear();
        facts.known_placeholder_subset.clear();
        facts.placeholder.clear();
        facts.universal_region.clear();
        for l in self.mir.args_iter() {
            let ty::Ref(r, t, _) = self.mir.local_decls[l].ty.kind() else {
                continue;
            };
            let ty::ReVar(origin) = r.kind() else {
                continue;
            };
            facts.loan_issued_at.push((
                origin.into(),
                BorrowIndex::from_usize(l.index()),
                table.start_index(Location::START),
            ));
            // A reference stored *through* an input can remain visible
            // outside. Its contained lifetimes must stay live.
            for arg in t.walk() {
                if let Some(region) = arg.as_region() {
                    if let ty::ReVar(r) = region.kind() {
                        facts.universal_region.push(r.into())
                    }
                }
            }
        }
        // A fresh token for a single unindexed MIR Ref. Local 0
        // can never be an incoming argument. Use it only in this
        // isolated computation, never as a compiler loan number.
        if let Some(at) = probe {
            let (_, Rvalue::Ref(r, _, _)) = self.assignment(at)? else {
                return None;
            };
            let ty::ReVar(vid) = r.kind() else {
                return None;
            };
            facts.loan_issued_at.push((
                vid.into(),
                BorrowIndex::from_usize(0),
                table.mid_index(at),
            ));
        }
        // A global outlives relation (including between universal
        // regions of different parameters) is not a local transfer.
        // Check the full set of points, irrespective of duplicate rows.
        let mut sites = BTreeMap::<_, BTreeSet<_>>::new();
        for &(from, to, p) in &facts.subset_base {
            sites.entry((from, to)).or_default().insert(p);
        }
        let n = table.all_points().count();
        facts
            .subset_base
            .retain(|&(a, b, _)| n < 2 || sites[&(a, b)].len() != n);
        let output = Output::compute(&facts, Algorithm::DatafrogOpt, true);
        let mut result = InputDemand::default();
        for point in table.all_points() {
            let Some(sets) = output.origin_contains_loan_at.get(&point) else {
                continue;
            };
            let at = table.to_location(point);
            let found = if table.start_index(at) == point {
                if probe.is_some(){
                    for (origin,tokens) in sets {
                        if tokens.iter().any(|t|t.index()==0){
                            result.through.insert((at,origin.as_u32()));
                        }
                    }
                }
                &mut result.before
            } else {
                &mut result.during
            };
            for token in sets.values().flatten() {
                found.insert((at, Local::from_usize(token.index())));
            }
        }
        Some(result)
    }

    // Require both a real drop in demand, on this particular edge,
    // and backward liveness ruling out another direct use. The latter
    // alone would be true on every edge after the parameter was read.
    pub(super) fn input_boundary(
        &mut self,
        p: &PlaceId,
        slot: usize,
        w: &MarkWitness,
    ) -> Option<(Fact, String)> {
        let MarkWitness::Edge(a, b) = *w else {
            return None;
        };
        let holder = self.incoming(p, slot)?;
        let l = p.local;
        if !self.real_edge(a, b) || !self.dead_on_entry(b, l) {
            return None;
        }
        let scope = self
            .input_scope
            .get_or_init(|| self.local_demands(None))
            .as_ref()?;
        let before = scope.before.contains(&(a, l));
        let during = scope.during.contains(&(a, l));
        if !(before || during) || scope.before.contains(&(b, l)) {
            return None;
        }
        // A drop of demand for the input does not imply that its
        // parameter still holds that input. Check the slot separately.
        let branch=matches!(self.term(a),Some(TerminatorKind::SwitchInt{..})) &&
            !self.invalid_choice(b) && self.next.get(&a).cloned().is_some_and(|legs|
                legs.iter().any(|&other|other!=b && !self.invalid_choice(other) && !self.dead_on_entry(other,l)));
        let evidence=format!("parameter {l:?}, local origin demand {a:?} start={before}, mid={during}, {b:?} start=false, dead on entry");
        Some((
            Fact::CallerBoundary {
                holder,
                slot,
                boundary: Boundary::Demand { before, during, branch },
            },
            evidence,
        ))
    }
}

impl Compiler<'_, '_> {
    // Independently reconstructed demand is for the original *input*.
    // A directly live parameter can already contain a different input.
    // Conversely, if the address was taken, say only what the backward
    // cursor proves about direct reads. Do not exclude an indirect use.
    pub(super) fn slot_boundary(
        &mut self,
        p: &PlaceId,
        slot: usize,
        a: Location,
        b: Location,
        unwind: bool,
    ) -> Option<(Fact, String)> {
        let holder = self.input_slot(p, slot)?;
        let l = p.local;
        if !self.reachable.contains(&a)
            || !(if unwind {
                self.diverging(a, b)
            } else {
                self.real_edge(a, b)
            })
        {
            return None;
        }
        let scope = self
            .input_scope
            .get_or_init(|| self.local_demands(None))
            .as_ref()?;
        let before = scope.before.contains(&(a, l));
        let during = scope.during.contains(&(a, l));
        if !(before || during) || scope.before.contains(&(b, l)) {
            return None;
        }
        let boundary = if self.dead_on_entry(b, l) {
            Boundary::Slot {
                before,
                during,
                unwind,
            }
        } else {
            if unwind || self.exposed.contains(&l) {
                return None;
            }
            let &[store] = self.definitions.get(&l)?.as_slice() else {
                return None;
            };
            let (dst, Rvalue::Use(op)) = self.assignment(store)? else {
                return None;
            };
            let replacement = op.place()?;
            if dst.as_local() != Some(l)
                || replacement.local == l
                || self.run(Location::START, store).is_none()
                || self.run(store, a).is_none()
                || store == a
            {
                return None;
            }
            let from = self.prior(replacement, store)?;
            let (temp, Rvalue::Use(Operand::Copy(q) | Operand::Move(q))) = self.assignment(from)?
            else {
                return None;
            };
            if *temp != replacement
                || !self
                    .mir
                    .args_iter()
                    .any(|x| Some(x) == q.as_local() && x != l)
                || self.definitions.contains_key(&q.local)
                || self.exposed.contains(&q.local)
            {
                return None;
            }
            Boundary::Reassigned {
                before,
                during,
                store: format!("{store:?}"),
            }
        };
        let evidence = format!(
            "incoming {l:?}, local origin demand {a:?}->{b:?}: {boundary:?}, absent on successor"
        );
        Some((
            Fact::CallerBoundary {
                holder,
                slot,
                boundary,
            },
            evidence,
        ))
    }
}

impl Compiler<'_, '_> {
    // For an unindexed borrow prove the precise end of local
    // reference demand, including through the next trip around a
    // loop. Compare with the actual NLL region separately: neither
    // a new permission nor the death of a caller loan follows.
    pub(super) fn demand_exit(
        &self,
        issue: Location,
        loan: &Loan,
        at: Location,
        to: Location,
    ) -> Option<(Fact, String)> {
        if loan.index.is_some()
            || self.issues.contains_key(&issue)
            || !self.reachable.contains(&issue)
            || !self.real_edge(at, to)
            || loan.via.is_some()
        {
            return None;
        }
        let (_, Rvalue::Ref(r, _, src)) = self.assignment(issue)? else {
            return None;
        };
        if !matches!(r.kind(),ty::ReVar(v) if v.as_u32()==loan.region)
            || loan.source.id != PlaceId::new(self.tcx, *src)
        {
            return None;
        }
        let region = self.raw.regions.get(&loan.region)?;
        let region_before = region.contains(&loc(at));
        let region_after = region.contains(&loc(to));
        if region_after && !self.live_since(issue, None, loan.region, at) {
            return None;
        }
        let scope = self.local_demands(Some(issue))?;
        let before = scope.before.contains(&(at, RETURN_PLACE));
        let during = scope.during.contains(&(at, RETURN_PLACE));
        if !(before || during) || scope.before.contains(&(to, RETURN_PLACE)) {
            return None;
        }
        let link = Some(EndLink::Demand {
            before,
            during,
            region_before,
            region_after,
        });
        let evidence=format!("Ref at {issue:?}, '?{}, demand {at:?} start {before} mid {during} absent at {to:?}, NLL {region_before}->{region_after}",loan.region);
        Some((
            Fact::End {
                loan: loan.clone(),
                link,
                possible: None,
                returning: None,
                purpose: None,
                guard_end: None,
                secondary: None,
                operand: None,
            },
            evidence,
        ))
    }
}
