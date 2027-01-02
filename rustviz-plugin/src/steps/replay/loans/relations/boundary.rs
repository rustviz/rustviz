//! One check for the promised output and the incoming lifetimes.
//! A parameter may share a region with other parameters or the output.
//! Keep each syntactic obligation, even on a visit on which that
//! parameter holds a different address.
use super::super::Holder;
use super::*;

#[derive(Default)]
pub(super) struct Boundary {
    pub(super) obligations: BTreeMap<usize, BTreeSet<Holder>>,
    pub(super) exposed: Vec<BTreeSet<usize>>,
}

impl Boundary {
    pub(super) fn read(
        w: &Walk<'_, '_>,
        h: &History,
        raw: &PoloniusInput,
        reach: &[BTreeSet<usize>],
    ) -> Check<Self> {
        let graph = w.facts.region_inference_context.constraint_sccs();
        let component = |r| {
            graph
                .scc_indices()
                .get(ty::RegionVid::from_usize(r))
                .map(|n| n.as_usize())
                .ok_or(bad(0, "unknown boundary region"))
        };
        let mut obligations = BTreeMap::<_, BTreeSet<_>>::new();
        let mut exposed = vec![BTreeSet::new(); graph.num_sccs()];
        let universal = raw
            .universal_region
            .iter()
            .map(|r| component(r.as_usize()))
            .collect::<Check<BTreeSet<_>>>()?;
        let mut charge = |region, indices: &BTreeSet<usize>, holder| -> Check<()> {
            let node = component(region)?;
            if !universal.contains(&node) {
                return Err(bad(0, "missing universal tie"));
            }
            for &i in indices {
                exposed[node].insert(i);
                obligations.entry(i).or_default().insert(holder);
            }
            Ok(())
        };
        // Each input has its own local, including equal lifetimes.
        for local in w.facts.body.args_iter() {
            if let Some(indices) = w.origins.get(&local) {
                let slot = w.outline.named(local).ok_or(bad(0, "input local"))?;
                let var = &w.outline.vars[slot];
                if !var.mutable || !var.kind.is_reference() {
                    return Err(bad(0, "transfer to fixed lifetime"));
                }
                let region = w
                    .carriers
                    .first(local)
                    .ok_or(bad(0, "input lifetime"))?
                    .region;
                charge(region, indices, Holder::Parameter { slot })?;
            }
        }
        // The selected definition must explain exactly the selected
        // issues. Other transfers can demand earlier loans as well.
        let none = BTreeSet::new();
        let returned = w.origins.get(&mir::RETURN_PLACE).unwrap_or(&none);
        if !returned.is_empty() || !h.shared.returned.is_empty() {
            let result = w
                .carriers
                .first(mir::RETURN_PLACE)
                .ok_or(bad(0, "missing return carrier"))?;
            let [r, promise] = w.evidence.promise.ok_or(bad(0, "missing return promise"))?;
            if promise == 0
                || result.region != r
                || result
                    .origin
                    .is_none_or(|origin| h.shared.obligations(origin) != h.shared.returned)
                || result
                    .trail
                    .iter()
                    .any(|k| !returned.contains(k) || !w.reserved.contains(k))
            {
                return Err(bad(0, "wrong loans at the return place"));
            }
            charge(promise, returned, Holder::Result)?;
        }
        // The independent local transfers above give the seeds.
        // A required lifetime can also outlive a use of a parameter
        // which received none of the corresponding addresses.
        for node in graph.all_sccs().collect::<Vec<_>>().into_iter().rev() {
            let pending = exposed[node.as_usize()].clone();
            if pending.is_empty() {
                continue;
            }
            for &next in graph.successors(node) {
                exposed[next.as_usize()].extend(&pending);
            }
        }
        if universal.iter().any(|&node| reach[node] != exposed[node]) {
            return Err(bad(0, "unexplained universal lifetime"));
        }
        Ok(Self {
            obligations,
            exposed,
        })
    }
}
