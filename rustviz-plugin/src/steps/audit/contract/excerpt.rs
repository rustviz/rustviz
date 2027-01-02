//! Prove the exact exception to completeness. Start from the full
//! consumer contract and the replay, including requirements with no
//! named column. Removing a fact is permissible only in a component
//! reached from a requested declaration and from no surviving root.
use super::*;
use Fact::{Event, Function as Call, Heading as Name, ResultType as Product};

// Only a name has a stable slot on every visit. Connect distinct
// event numbers for a call or product through its verified head.
type Node = (usize, Fact);

#[derive(Default)]
struct Obligations {
    visit: usize,
    edges: BTreeMap<Node, BTreeSet<Node>>,
    keep: BTreeSet<Node>,
    heads: BTreeMap<(history::Op, (usize, usize)), Node>,
    names: BTreeMap<usize, Fact>,
}

impl Obligations {
    fn at(&self, key: Fact) -> Node {
        (
            if matches!(key, Name(_)) {
                0
            } else {
                self.visit
            },
            key,
        )
    }

    fn root(&mut self, key: Fact) {
        self.keep.insert(self.at(key));
    }

    fn pair(&mut self, a: Fact, b: Fact) {
        self.link(self.at(a), self.at(b));
    }

    fn link(&mut self, a: Node, b: Node) {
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
                self.root(t);
            }
            Subject::Literal => {}
        }
    }

    fn require(&mut self, parent: Fact, sentence: &Sentence) {
        let key = sentence.fact;
        self.pair(parent, key);
        for site in &sentence.sites {
            // Underlines include a possible composite expression.
            let names: Vec<_> = self
                .names
                .range(site.start..site.end)
                .map(|(_, &n)| n)
                .collect();
            for other in names {
                self.pair(key, other);
            }
        }
    }

    fn index(&mut self, f: &Function, h: &Facts<'_>) {
        self.names.clear();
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
            if e.arm_value.is_some() {
                self.root(Event(id));
            }
            match &e.action {
                Action::Read { source, .. }
                | Action::Mention { source, .. }
                | Action::Borrow { source, .. }
                | Action::Load { source, .. } => {
                    self.names.insert(source.token.start, Name(source.slot));
                }
                Action::Write { target, .. }
                | Action::WriteField { target, .. }
                | Action::Store { target, .. } => {
                    self.names.insert(target.token.start, Name(target.slot));
                }
                Action::Save {
                    input: Input::From(k),
                    ..
                } => self.pair(Event(id), Event(*k)),
                Action::Build { shape, .. } => {
                    let here = self.at(Event(id));
                    if let Some(other) = self
                        .heads
                        .insert((history::Op::Build, shape.head.bounds()), here)
                    {
                        self.link(other, here);
                    }
                }
                Action::Call { path, args, .. } => {
                    let here = self.at(Call(id));
                    if let Some(other) = self.heads.insert((history::Op::Call, path.bounds()), here)
                    {
                        self.link(here, other);
                    }
                    for arg in args {
                        if matches!(arg,Input::From(k) if matches!(h.events[*k].action,Action::Save{..}))
                        {
                            self.root(Call(id));
                        }
                    }
                    self.names.insert(path.start, Call(id));
                }
                _ => {}
            }
        }
        for t in &h.turns {
            let values = self
                .names
                .range(t.fork.test.start..t.fork.test.end)
                .map(|(_, &n)| self.at(n))
                .collect::<Vec<_>>();
            self.keep.extend(values);
        }
        // Reference identity outlives the loan. Include the original
        // supplier even in a scope with no intervening gap or release.
        for r in h.shared.references.values() {
            match r.origin {
                Origin::Issue(i) => self.pair(Name(r.slot), Name(h.shared.loans[&i].owner)),
                Origin::Result(i) => self.pair(Name(r.slot), Call(i)),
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
            if let Some(w) = &t.sign {
                self.require(key, w);
            }
            // The second sentence on an input sign reports an
            // independent delivery. So does a product sent to a call.
            if t.sign.is_some()
                || matches!(
                    (t.from, t.to),
                    (Subject::Build(..) | Subject::Call(_), Subject::Call(_))
                )
            {
                self.root(key);
            }
        }
        for sign in c.free.values() {
            self.root(Call(sign.call));
            self.require(Call(sign.call), &sign.word);
        }
        for (&key, (to, _, word)) in &c.loose {
            self.require(key, word);
            self.endpoint(key, *to);
            // Its own completion without a destination, as opposed
            // to a constant or a calculation paid into this product.
            if matches!(*to, Subject::Build(k, _) if key == Event(k)) {
                self.root(key);
            }
        }
    }

    fn reachable(&self, roots: &BTreeSet<Node>) -> BTreeSet<Node> {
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

pub(in crate::steps::audit) fn excerpt(file: &File, m: &mut Member<'_>) {
    let f = m.f;
    let mut requested = BTreeSet::new();
    let mut graph = Obligations::default();
    for s in 0..m.contracts[0].columns.len() {
        let root = m.places.place(s).slot;
        if root != s {
            graph.pair(Name(s), Name(root));
            continue;
        }
        if s >= f.parameters
            && f.bindings
                .get(s)
                .is_some_and(|b| file.author.skip.contains(&b.declared.first))
        {
            requested.insert(graph.at(Name(s)));
        } else {
            graph.root(Name(s));
        }
    }
    if requested.is_empty() {
        return;
    }
    for fork in m.forks.values() {
        for &s in &fork.columns {
            graph.root(Name(s));
        }
    }
    for (v, (h, c)) in m.visits.iter().zip(&m.contracts).enumerate() {
        graph.visit = v;
        graph.index(f, h);
        graph.read(c);
    }
    let forced = graph.reachable(&graph.keep);
    let eligible = graph.reachable(&requested);
    for (v, c) in m.contracts.iter_mut().enumerate() {
        graph.visit = v;
        let retain = |fact: Fact| {
            let k = graph.at(fact);
            forced.contains(&k) || !eligible.contains(&k)
        };
        c.omitted = (0..m.places.named())
            .filter(|&s| !retain(Name(s)))
            .collect();
        if v == 0 {
            for (s, b) in f.bindings.iter().enumerate() {
                if requested.contains(&graph.at(Name(s))) {
                    c.requests.push((b.declared.first, c.omitted.contains(&s)));
                }
            }
        }
        c.transfers.retain(|_, t| retain(t.word.fact));
        c.loose.retain(|&k, _| retain(k));
        c.builds.retain(|&id, _| retain(Product(id)));
        c.calls.retain(|&id, _| retain(Call(id)));
        c.groups.retain(|&k, _| retain(k));
    }
}
