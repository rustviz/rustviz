//! Read the lifetime constraints from compiler locals throughout the
//! function, including assignments on other normal paths. Issue numbers,
//! receipts and dates, by contrast, belong to just one execution.
use super::*;

#[derive(Default)]
pub(in crate::steps::audit) struct Continuations {
    pub(in crate::steps::audit::witnesses) arrivals: super::arrivals::Arrivals,
    future: BTreeSet<([usize; 2], usize)>,
    incoming: BTreeMap<usize, BTreeSet<usize>>,
}

impl Continuations {
    pub(in crate::steps::audit) fn collect<'a>(
        proofs: impl Iterator<Item = &'a Proof>,
    ) -> Result<Self> {
        let mut all = Self::default();
        let proofs = proofs.collect::<Vec<_>>();
        all.arrivals.header(&proofs)?;
        for proof in &proofs {
            all.arrivals.collect(proof)?;
        }
        for proof in proofs {
            let raw = &proof.loans;
            let d = &raw.instructions;
            if d.path.is_empty() {
                continue;
            }
            ensure!(
                d.switches.len() == proof.observed.turns.len()
                    && d.points.len() == proof.observed.events.len(),
                "missing dispatch or instruction date"
            );
            // The next use must precede the first installation after
            // this switch. A mention of an empty name is a use, too.
            for &[first, entry] in &d.switches {
                ensure!(
                    0 < first && first <= entry && all.arrivals.successor(proof, entry).is_some(),
                    "bad dispatch"
                );
                for (&slot, &local) in &d.named {
                    if all.arrivals.next(&proof.observed, slot)
                        && !d
                            .pointers
                            .iter()
                            .any(|p| p.local == local && first < p.defined)
                    {
                        all.future.insert((d.path[first - 1], local));
                    }
                    let Some(dates) = d.uses.get(&local) else {
                        continue;
                    };
                    if let Some(&use_at) = dates.get(dates.partition_point(|&at| at <= first)) {
                        if !d
                            .pointers
                            .iter()
                            .any(|p| p.local == local && first < p.defined && p.defined < use_at)
                        {
                            all.future.insert((d.path[first - 1], local));
                        }
                    }
                }
            }
            for p in &d.pointers {
                let parents = all.incoming.entry(p.local).or_default();
                match p.from {
                    Source::Local(l)
                    | Source::Reborrow(l)
                    | Source::Conversion(l)
                    | Source::Borrow(Some(l)) => {
                        parents.insert(l);
                    }
                    Source::Call => {
                        let k = event(
                            proof,
                            p.defined,
                            |a| matches!(a, Call {result,..} if result.is_reference()),
                        )?;
                        let a = raw
                            .instances
                            .iter()
                            .find(|a| a.call == k)
                            .context("missing call constraints")?;
                        let r = a.result.context("no output region")?;
                        let reaches = sources(&a.outlives, r);
                        let permanent = sources(&a.outlives, 0);
                        for input in raw.formals.iter().filter(|i| i.call == k) {
                            if reaches.contains(&input.region) && !permanent.contains(&input.region)
                            {
                                parents.extend(input.local());
                            }
                        }
                    }
                    Source::Parameter | Source::Literal | Source::Borrow(None) => (),
                }
            }
        }
        Ok(all)
    }

    // Work back through the compiler transfer graph from mutable
    // inputs, including copies of parameters without a local issue.
    pub(super) fn check_inputs(&self, f: &Function, proof: &Proof) -> Result<()> {
        let d = &proof.loans.instructions;
        let mut pending = vec![];
        for s in 0..f.parameters {
            if f.bindings[s].ty.is_mutable_reference() {
                pending.push(*d.named.get(&s).context("missing input pointer")?);
            }
        }
        let mut bound = BTreeSet::new();
        while let Some(l) = pending.pop() {
            if bound.insert(l) {
                pending.extend(self.incoming.get(&l).into_iter().flatten().copied());
            }
        }
        let names = d
            .named
            .iter()
            .filter_map(|(&s, l)| bound.contains(l).then_some(s));
        ensure!(
            proof.observed.shared.caller_bound.iter().copied().eq(names),
            "wrong caller lifetimes"
        );
        Ok(())
    }

    // Start at each name and walk back to the issues that can reach
    // its region. Never follow a definition to an issue on another visit.
    pub(super) fn obligations(&self, proof: &Proof) -> Result<Obligations> {
        let d = &proof.loans.instructions;
        let mut seeds = BTreeMap::<usize, BTreeSet<Id>>::new();
        for p in &d.pointers {
            if let Source::Borrow(base) = p.from {
                let k = event(proof, p.defined, |a| matches!(a, Borrow { .. }))?;
                let Borrow { access, source, .. } = proof.observed.events[k].action else {
                    unreachable!()
                };
                ensure!(
                    access.through == base.is_some()
                        && base.is_none_or(|l| d.named.get(&source.slot) == Some(&l)),
                    "wrong source local of a borrow"
                );
                ensure!(
                    seeds.entry(p.local).or_default().insert(k),
                    "repeated issue at one installation"
                );
            }
        }
        let trace = |local| {
            let mut needs = BTreeSet::new();
            let mut seen = BTreeSet::new();
            let mut stack = vec![local];
            while let Some(l) = stack.pop() {
                if !seen.insert(l) {
                    continue;
                }
                if let Some(issues) = seeds.get(&l) {
                    needs.extend(issues.iter().copied());
                }
                if let Some(earlier) = self.incoming.get(&l) {
                    stack.extend(earlier);
                }
            }
            needs
        };
        let named = d.named.iter().map(|(&slot, &l)| (slot, trace(l))).collect();
        // The immediate destination may also be a private local
        // assigned along several incoming edges. Use the actual call
        // instruction, before following any reborrow or movement.
        let mut results = BTreeMap::new();
        for p in &d.pointers {
            if let Source::Call = p.from {
                let call = event(
                    proof,
                    p.defined,
                    |a| matches!(a, Call {result,..} if result.is_reference()),
                )?;
                ensure!(
                    results.insert(call, trace(p.local)).is_none(),
                    "two destinations of a call"
                );
            }
        }
        let mut saved = BTreeMap::new();
        for formal in &proof.loans.formals {
            if let Some(local) = formal.local() {
                let key = (formal.call, formal.argument);
                ensure!(
                    saved.insert(key, trace(local)).is_none(),
                    "duplicate argument place"
                );
            }
        }
        Ok(Obligations {
            named,
            results,
            saved,
        })
    }

    pub(super) fn departure(
        &self,
        proof: &Proof,
        local: usize,
        last: Id,
        before: Option<usize>,
    ) -> Option<usize> {
        let d = &proof.loans.instructions;
        d.switches
            .iter()
            .enumerate()
            .rfind(|&(n, &[first, _])| {
                last < proof.observed.turns[n].start
                    && before.is_none_or(|date| first < date)
                    && self.future.contains(&(d.path[first - 1], local))
            })
            .map(|(turn, _)| turn)
    }
}

pub(super) struct Obligations {
    named: BTreeMap<Slot, BTreeSet<Id>>,
    pub(super) results: BTreeMap<Id, BTreeSet<Id>>,
    pub(super) saved: BTreeMap<(Id, usize), BTreeSet<Id>>,
}

impl Obligations {
    pub(super) fn for_slot(&self, slot: Slot) -> impl Iterator<Item = Id> + '_ {
        self.named.get(&slot).into_iter().flatten().copied()
    }

    // For the operands themselves, resolve nested calls by the checked
    // positions of their required inputs. The earliest use identifies the
    // supplying name when several operands carry the same region.
    pub(super) fn inputs(&self, h: &History, argument: Id) -> Result<BTreeMap<Id, (Slot, Id)>> {
        let mut needed = BTreeMap::new();
        let mut stack = vec![argument];
        while let Some(id) = stack.pop() {
            match &h.events[id].action {
                Call { args, requires, .. } => {
                    for input in requires.iter().rev() {
                        if let Input::From(i) = *args[input.position].address(&h.events) {
                            ensure!(i < id, "late contributor");
                            stack.push(i);
                        }
                    }
                }
                Read {
                    source, receipt, ..
                }
                | Borrow {
                    source, receipt, ..
                } => {
                    for i in self.for_slot(source.slot) {
                        needed.entry(i).or_insert((source.slot, *receipt));
                    }
                }
                _ => (),
            }
        }
        Ok(needed)
    }
}
