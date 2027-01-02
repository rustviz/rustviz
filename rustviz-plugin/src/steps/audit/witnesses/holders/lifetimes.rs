//! Read the lifetime constraints from compiler locals throughout the
//! function, including assignments on other normal paths. Issue numbers,
//! receipts and dates, by contrast, belong to just one execution.
use super::*;

// Consequences of a short circuit share an incoming edge with the
// preceding question. The operand check has to establish which ones
// they are. Only the first question can lose demand on that edge.
pub(super) fn decisions(h: &History) -> impl DoubleEndedIterator<Item = usize> + '_ {
    h.turns
        .iter()
        .enumerate()
        .filter_map(|(n, t)| (!t.determined).then_some(n))
}

#[derive(Default)]
pub(in crate::steps::audit) struct Continuations {
    future: BTreeSet<([usize; 2], usize)>,
    incoming: BTreeMap<usize, BTreeSet<usize>>,
}

impl Continuations {
    pub(in crate::steps::audit) fn collect<'a>(
        proofs: impl Iterator<Item = &'a Proof>,
    ) -> Result<Self> {
        let mut all = Self::default();
        for proof in proofs {
            let raw = &proof.loans;
            let d = &raw.instructions;
            if d.path.is_empty() {
                continue;
            }
            ensure!(
                d.switches.len() == decisions(&proof.observed).count()
                    && d.points.len() == proof.observed.events.len(),
                "missing dispatch or instruction date"
            );
            // The next use must precede the first installation after
            // this switch. A mention of an empty name is a use, too.
            let h = &proof.observed;
            for (turn, &[first, entry]) in decisions(h).zip(&d.switches) {
                ensure!(
                    0 < first && first <= entry && entry < d.path.len(),
                    "bad dispatch"
                );
                // The switch consumes an integer. For an enum the
                // previous instruction, in that block, consumed the tag.
                // A nested constant test can have the same preceding
                // event. Match the input of this particular test.
                let test = &h.turns[turn];
                if let (Some(read), Input::From(source)) = (test.start.checked_sub(1), &test.input)
                {
                    let tag = match h.events.get(read).map(|e| &e.action) {
                        Some(InspectResult { call }) => call == source,
                        Some(Read {
                            mode: Mode::Discriminant,
                            ..
                        }) => read == *source,
                        _ => false,
                    };
                    if tag {
                        let [block, statement] = d.path[first - 1];
                        ensure!(
                            first >= 2
                                && statement > 0
                                && d.path[first - 2] == [block, statement - 1]
                                && d.points[read] == first - 1,
                            "tag read at wrong instruction"
                        );
                    }
                }
                for &local in d.named.values() {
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
                    | Source::Slice(l)
                    | Source::Saved(l)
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
                    Source::Parameter
                    | Source::Literal
                    | Source::Borrow(None)
                    | Source::Element(_) => (),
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
        if f.result.is_reference() {
            pending.push(0);
        }
        for s in 0..f.parameters {
            if f.bindings[s].ty.is_reference() {
                pending.push(*d.named.get(&s).context("missing input pointer")?);
            }
        }
        let mut bound = BTreeSet::new();
        while let Some(l) = pending.pop() {
            if bound.insert(l) {
                pending.extend(self.incoming.get(&l).into_iter().flatten().copied());
            }
        }
        let names = d.named.iter().filter_map(|(&s, l)| {
            (bound.contains(l) && f.bindings[s].ty.is_mutable_reference()).then_some(s)
        });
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
                let k = event(proof, p.defined, |a| {
                    matches!(a, Borrow { .. } | Lend { .. })
                })?;
                if matches!(proof.observed.events[k].action, Lend { .. }) {
                    // The private receiver has no name whose permission
                    // could be limited. Its issue still needs an operand.
                    ensure!(base.is_none() && p.slot.is_none(), "named temporary");
                    if proof.loans.issues.contains_key(&k) {
                        ensure!(
                            seeds.entry(p.local).or_default().insert(k),
                            "repeated loan of a fresh result"
                        );
                    }
                    continue;
                }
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
        // The return place has physical local zero. Use exactly the
        // same dependency search as for a user declaration.
        let reaching = |local| {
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
        Ok(Obligations {
            required: d
                .named
                .iter()
                .map(|(&slot, &l)| (slot, reaching(l)))
                .collect(),
            returned: reaching(0),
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
        decisions(&proof.observed)
            .rev()
            .zip(d.switches.iter().rev())
            .find(|&(n, &[first, _])| {
                last < proof.observed.turns[n].start
                    && before.is_none_or(|date| first < date)
                    && self.future.contains(&(d.path[first - 1], local))
            })
            .map(|(turn, _)| turn)
    }
}

pub(super) struct Obligations {
    required: BTreeMap<Slot, BTreeSet<Id>>,
    pub(super) returned: BTreeSet<Id>,
}

impl Obligations {
    pub(super) fn for_slot(&self, slot: Slot) -> impl Iterator<Item = Id> + '_ {
        self.required.get(&slot).into_iter().flatten().copied()
    }

    // Before the destination gets its value only the actual operands
    // count. Resolve nested calls by the already checked positions of
    // their required inputs. The earliest occurrence identifies the
    // supplying name when several operands carry the same region.
    pub(super) fn inputs(&self, h: &History, argument: Id) -> Result<BTreeMap<Id, (Slot, Id)>> {
        let mut needed = BTreeMap::new();
        let mut stack = vec![argument];
        while let Some(id) = stack.pop() {
            match &h.events[id].action {
                Call { args, requires, .. } => {
                    for input in crate::steps::history::RequiredInput::direct(requires).rev() {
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
