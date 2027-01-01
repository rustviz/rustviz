//! A standard dereference returns a pointer with the lifetime of
//! the loan supplied to this operation. Check that particular
//! constraint, even if other paths equate some element lifetimes.
use super::*;

impl<'tcx> Walk<'_, 'tcx> {
    pub(super) fn conversion(
        &mut self,
        tcx: TyCtxt<'tcx>,
        step: usize,
        point: usize,
        raw: &PoloniusInput,
        regions: &Regions,
        source: Local,
        dest: Local,
    ) -> Check<()> {
        let c = self
            .carriers
            .get(&source)
            .ok_or(bad(step, "missing view supplier"))?;
        let region = self.region(dest, regions)?;
        let loc = self.path[step];
        let mir::TerminatorKind::Call { func, .. } = &self.facts.body[loc.block].terminator().kind
        else {
            return Err(bad(step, "missing conversion"));
        };
        let mut inner = BTreeSet::new();
        tcx.for_each_free_region(&func.ty(&self.facts.body.local_decls, tcx), |r| {
            if let ty::ReVar(v) = r.kind() {
                inner.insert(v.as_usize());
            }
        });
        let invalid = bad(step, "view lifetime");
        let mut children = raw.subset_base.iter().filter_map(|&(a, b, p)| {
            (a.as_usize() == c.region && p.as_usize() == point).then_some(b)
        });
        let via = children
            .next()
            .ok_or_else(|| bad(step, "missing view input edge"))?;
        if children.next().is_some()
            || raw.universal_region.contains(&via)
            || raw.use_of_var_derefs_origin.iter().any(|&(_, v)| v == via)
            || c.operand.is_none()
            || c.receipt.is_some()
        {
            return Err(invalid);
        }
        let mut delivered = false;
        for &(from, to, at) in &raw.subset_base {
            if from == via {
                if at.as_usize() != point || to.as_usize() != region || delivered {
                    return Err(invalid);
                }
                delivered = true;
            }
            if to == via
                && (at.as_usize() != point
                    || from.as_usize() != c.region && !inner.contains(&from.as_usize()))
            {
                return Err(invalid);
            }
        }
        if !delivered {
            return Err(bad(step, "missing view result edge"));
        }
        self.evidence
            .flows
            .insert(dest.index(), vec![c.region, via.as_usize(), region]);
        let carrier = Carrier {
            root: c.root,
            trail: c.trail.clone(),
            receipt: None,
            operand: c.operand,
            origin: c.origin,
            region,
            first: step + 1,
            last: self.live.last(self.path, dest, step + 1)?,
        };
        if self.carriers.insert(dest, carrier).is_some() {
            return Err(bad(step, "view overwrote a supplier"));
        }
        Ok(())
    }
}

#[test]
fn each_edge_of_a_conversion_belongs_at_the_dereference() {
    use crate::steps::{compiler_test::with_compiler, lowered};
    with_compiler("20/borrowing_contents", |tcx, file| {
        for name in ["show_title", "sort_titles", "prefix"] {
            let id = tcx
                .hir_body_owners()
                .find(|&d| tcx.def_path_str(d) == name)
                .unwrap();
            let chain = lowered::read(tcx, &file, id).map_err(|e| e.0).unwrap();
            let inspect = |change: Option<(usize, usize)>| {
                let mut m = Machine::from_compiler(tcx, &file, id, &chain).unwrap();
                let mut h = m.trace().unwrap();
                let mut raw = m.facts.input_facts.as_deref().unwrap().clone();
                if let Some(edge) = change {
                    let wrong = raw.cfg_edge[0].0;
                    let effect = raw
                        .subset_base
                        .iter_mut()
                        .find(|(u, v, _)| (u.as_usize(), v.as_usize()) == edge)
                        .unwrap();
                    assert_ne!(effect.2, wrong);
                    effect.2 = wrong;
                }
                prove(&m, &raw, &mut h)
            };
            let proof = inspect(None).unwrap();
            let outputs: Vec<_> = chain
                .temporaries
                .views
                .calls
                .values()
                .map(|(_, output)| output.index())
                .chain(proof.slices.values().map(|slice| slice.output))
                .collect();
            assert_eq!(
                outputs.len(),
                if name == "show_title" { 1 } else { 2 },
                "{name}"
            );
            for output in outputs {
                let flow = &proof.flows[&output];
                assert_eq!(flow.len(), 3);
                for edge in flow.windows(2) {
                    assert!(matches!(
                        inspect(Some((edge[0], edge[1]))),
                        Err(Error::Loan { .. })
                    ));
                }
            }
        }
    });
}
