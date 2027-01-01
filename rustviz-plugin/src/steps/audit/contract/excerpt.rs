//! Prove the exact exception to completeness. Start from the full
//! consumer contract and the replay, including requirements with no
//! named column. Removing a fact is permissible only in a component
//! reached from a requested declaration and from no surviving root.
use super::*;
use Fact::{Event, Function as Call, Heading as Name, ResultType as Product};

#[derive(Default)]
struct Obligations {
    edges: BTreeMap<Fact, BTreeSet<Fact>>,
    keep: BTreeSet<Fact>,
    names: BTreeMap<usize, Fact>,
}

impl Obligations {
    fn pair(&mut self, a: Fact, b: Fact) {
        if a != b {
            self.edges.entry(a).or_default().insert(b);
            self.edges.entry(b).or_default().insert(a);
        }
    }

    fn endpoint(&mut self, t: Fact, p: Subject) {
        match p {
            Subject::Slot(s) => self.pair(t, Name(s)),
            Subject::Call(k) => self.pair(t, Call(k)),
            Subject::Build(k, _) => self.pair(t, Product(k)),
            Subject::Caller => {
                self.keep.insert(t);
            }
            Subject::Literal => {}
        }
    }

    fn require(&mut self, parent: Fact, sentence: &Sentence) {
        let key = sentence.fact;
        self.pair(parent, key);
        for site in &sentence.sites {
            // Underlines include a possible composite expression.
            for (_, &other) in self.names.range(site.start..site.end) {
                if other != key {
                    self.edges.entry(key).or_default().insert(other);
                    self.edges.entry(other).or_default().insert(key);
                }
            }
        }
    }

    fn index(&mut self, f: &Function, h: &Facts<'_>) {
        let mut family = BTreeMap::new();
        let mut declaration = BTreeMap::new();
        for (s, b) in f.bindings.iter().enumerate() {
            self.names.insert(b.token.start, Name(s));
            // Even disjoint declarations can require the same
            // numbering. Include every name of the same declaration.
            self.pair(*family.entry(&b.name).or_insert(Name(s)), Name(s));
            self.pair(
                *declaration
                    .entry((b.declared.start, b.declared.end))
                    .or_insert(Name(s)),
                Name(s),
            );
        }
        for (id, e) in h.events.iter().enumerate() {
            match e.action {
                Action::Read { source, .. }
                | Action::Borrow { source, .. }
                | Action::Load { source, .. } => {
                    self.names.insert(source.token.start, Name(source.slot));
                }
                Action::Write { target, .. }
                | Action::WriteField { target, .. }
                | Action::Store { target, .. } => {
                    self.names.insert(target.token.start, Name(target.slot));
                }
                Action::Call { path, .. } => {
                    self.names.insert(path.start, Call(id));
                }
                _ => {}
            }
        }
        // Reference identity outlives the loan. Include the original
        // supplier even in a scope with no intervening gap or release.
        for r in h.shared.references.values() {
            match r.origin {
                Origin::Issue(i) => self.pair(Name(r.slot), Name(h.shared.loans[&i].owner)),
                Origin::Parameter(p) => self.pair(Name(r.slot), Name(p)),
                Origin::Literal => {}
            }
        }
        for &(call, loan) in h.held.keys() {
            self.pair(Call(call), Name(h.shared.loans[&loan].owner));
        }
    }

    fn read(&mut self, c: &Contract) {
        for (s, col) in c.columns.iter().enumerate() {
            for w in col
                .title
                .iter()
                .chain(col.scope.iter().map(|(_, word)| word))
                .chain(col.changes.iter().flat_map(|change| &change.words))
                .chain(col.intervals.iter().map(|g| &g.word))
            {
                self.require(Name(s), w);
            }
            for d in col.changes.iter().filter_map(|d| d.destruction) {
                self.pair(Name(s), Event(d));
            }
        }
        for (&payment, &group) in &c.groups {
            self.pair(payment, group);
        }
        for (&id, build) in &c.builds {
            self.require(Product(id), &build.identity);
        }
        for t in c.transfers.values() {
            let key = t.word.fact;
            self.require(key, &t.word);
            self.endpoint(key, t.from);
            self.endpoint(key, t.to);
            for w in &t.sign {
                self.require(key, w);
            }
            // The second sentence on an input sign reports an
            // independent delivery. So does a product sent to a call.
            if t.sign.len() > 1 || matches!((t.from, t.to), (Subject::Build(..), Subject::Call(_)))
            {
                self.keep.insert(key);
            }
        }
        for (&id, (_, dest, word)) in &c.free {
            self.keep.insert(Call(id));
            self.require(Call(id), word);
            if let Some(to) = *dest {
                self.pair(Call(id), Call(to));
            }
        }
        for (&key, (to, _, word)) in &c.loose {
            self.require(key, word);
            self.endpoint(key, *to);
            // Its own completion without a destination, as opposed
            // to a constant or a calculation paid into this product.
            if matches!(*to, Subject::Build(k, _) if key == Event(k)) {
                self.keep.insert(key);
            }
        }
    }

    fn reachable(&self, roots: &BTreeSet<Fact>) -> BTreeSet<Fact> {
        let mut reached = roots.clone();
        let mut work: Vec<_> = roots.iter().copied().collect();
        while let Some(k) = work.pop() {
            if let Some(neighbors) = self.edges.get(&k) {
                for &n in neighbors {
                    if reached.insert(n) {
                        work.push(n);
                    }
                }
            }
        }
        reached
    }
}

impl Contract {
    pub(super) fn excerpt(&mut self, file: &File, f: &Function, h: &Facts<'_>) {
        let mut requested = BTreeSet::new();
        let mut obligations = Obligations::default();
        for s in 0..self.columns.len() {
            let root = self.places.place(s).slot;
            if s != root {
                obligations.pair(Name(s), Name(root));
                continue;
            }
            if s >= f.parameters
                && f.bindings
                    .get(s)
                    .is_some_and(|b| file.author.skip.contains(&b.declared.first))
            {
                requested.insert(Name(s));
            } else {
                obligations.keep.insert(Name(s));
            }
        }
        if requested.is_empty() {
            return;
        }
        obligations.index(f, h);
        obligations.read(self);
        let forced = obligations.reachable(&obligations.keep);
        let eligible = obligations.reachable(&requested);
        let retain = |k: Fact| forced.contains(&k) || !eligible.contains(&k);
        self.omitted = (0..self.places.named())
            .filter(|&s| !retain(Name(s)))
            .collect();
        for (s, b) in f.bindings.iter().enumerate() {
            if requested.contains(&Name(s)) {
                self.requests
                    .push((b.declared.first, self.omitted.contains(&s)));
            }
        }
        self.transfers.retain(|_, t| retain(t.word.fact));
        self.loose.retain(|&k, _| retain(k));
        self.builds.retain(|&id, _| retain(Product(id)));
        self.calls.retain(|&id, _| retain(Call(id)));
        self.groups.retain(|&k, _| retain(k));
    }
}
