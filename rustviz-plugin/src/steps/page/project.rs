//! Apply `skip` after composition, before placement. A sign, even
//! one shared by several sentences, goes or stays as a whole. Dots
//! closing different names at one brace need not go together.
use super::{model::*, *};
use crate::steps::words::{Claim, Delivery};
use std::collections::BTreeSet;

// Disjoint sets for columns, event occurrences and one fixed point
// for all obligations that have to stay. The artist can work directly
// from the ports, text links and dates of its finished composition.
struct Groups {
    parent: Vec<usize>,
    weight: Vec<usize>,
    fixed: usize,
    events: usize,
    tokens: BTreeMap<usize, usize>,
}

impl Groups {
    fn root(&mut self, mut a: usize) -> usize {
        while self.parent[a] != a {
            self.parent[a] = self.parent[self.parent[a]];
            a = self.parent[a];
        }
        a
    }

    fn join(&mut self, a: usize, b: usize) {
        let (mut x, mut y) = (self.root(a), self.root(b));
        if x == y {
            return;
        }
        if self.weight[x] < self.weight[y] {
            std::mem::swap(&mut x, &mut y);
        }
        self.parent[y] = x;
        self.weight[x] += self.weight[y];
    }

    fn port(&self, p: Port) -> usize {
        match p {
            Port::Column(s) => s,
            Port::Function(i) | Port::Build(i, _) => self.events + i,
            // Literal is the origin of a return to the caller.
            Port::Caller | Port::Literal => self.fixed,
        }
    }

    fn fact(&self, h: &History, f: Fact) -> usize {
        use Fact::*;
        match f {
            Heading(s)
            | Fixed(s)
            | Scope(s)
            | End(s)
            | Gap(_, s)
            | Between(s, _)
            | Departure(s) => s,
            Event(i) | Element(i, _) | ResultType(i) | Function(i) | Direct(i, _) => {
                self.events + i
            }
            Release(n) | Storage(n, _) => self.events + h.shared.ends[n].issue,
        }
    }

    fn word(&mut self, h: &History, at: usize, w: &Word) {
        self.join(at, self.fact(h, w.fact));
        for piece in &w.pieces {
            // A link to a calculation can enclose several names.
            let mentions: Vec<_> = self
                .tokens
                .range(piece.start..piece.end)
                .map(|(_, &p)| p)
                .collect();
            for p in mentions {
                self.join(at, p);
            }
        }
    }

    fn trace(&mut self, h: &History, b: &Body) {
        for &(site, port) in &b.tokens {
            self.tokens.insert(site.start, self.port(port));
        }
        // A captured argument has an address inside a string, even
        // though it has no separate colour in the code panel.
        for (&id, loan) in &h.shared.loans {
            if let history::Action::Borrow { source, .. } = h.events[id].action {
                self.tokens.insert(source.token.start, source.slot);
            }
            self.join(self.events + id, loan.owner);
        }
        for r in h.shared.references.values() {
            match r.origin {
                history::Origin::Issue(i) => self.join(r.slot, self.events + i),
                history::Origin::Parameter(s) => self.join(r.slot, s),
                history::Origin::Literal => {}
            }
        }
        for (&operand, arg) in &h.shared.arguments {
            self.join(self.events + operand, self.events + arg.call);
            self.join(self.events + arg.call, self.events + arg.issue);
            if let Some(i) = arg.through {
                self.join(self.events + arg.call, self.events + i);
            }
        }
        for (s, col) in b.columns.iter().enumerate() {
            if let Some(loss) = col.invalid {
                self.join(s, self.fact(h, loss));
            }
            for w in col
                .heading
                .iter()
                .chain(col.scope.iter().map(|(_, w)| w))
                .chain(b.intervals[s].iter().map(|i| &i.word))
            {
                self.word(h, s, w);
            }
        }
        for moment in &b.moments {
            for d in &moment.dots {
                for w in &d.words {
                    self.word(h, d.slot, w);
                }
                if let Some(id) = d.drop {
                    self.join(d.slot, self.events + id);
                }
            }
            if let Some(a) = &moment.arrow {
                let at = self.port(a.from);
                self.join(at, self.port(a.to));
                if matches!((a.from, a.to), (Port::Function(_), Port::Function(_))) {
                    // Giving a result to another call is observable
                    // even if no visible binding keeps either value.
                    self.join(at, self.fixed);
                }
                for &(s, _) in &a.returns {
                    self.join(at, s);
                }
                self.word(h, at, &a.word);
            }
            for sign in &moment.signs {
                let at = self.port(sign.port);
                for w in &sign.words {
                    self.word(h, at, w);
                    if matches!(
                        w.claim,
                        Claim::UnusedResult(..)
                            | Claim::Finish {
                                to: Delivery::Unused | Delivery::Call(_),
                                ..
                            }
                    ) {
                        self.join(at, self.fixed);
                    }
                }
            }
        }
    }
}

pub(super) fn excerpt(file: &File, f: &Function, h: &History, b: &mut Body) {
    let requested: Vec<_> = f
        .bindings
        .iter()
        .enumerate()
        .skip(f.parameters)
        .filter(|(_, v)| file.author.skip.contains(&v.declared.first))
        .map(|(s, _)| s)
        .collect();
    if requested.is_empty() {
        return;
    }
    let events = b.columns.len();
    let fixed = events + h.events.len();
    let mut g = Groups {
        parent: (0..=fixed).collect(),
        weight: vec![1; fixed + 1],
        fixed,
        events,
        tokens: BTreeMap::new(),
    };
    let mut names = BTreeMap::new();
    let mut declarations = BTreeMap::new();
    for (s, var) in f.bindings.iter().enumerate() {
        // The numbers of homonyms are themselves information, even
        // when no insertion interval shows a change of spelling.
        if let Some(other) = names.insert(&var.name, s) {
            g.join(s, other);
        }
        if let Some(other) = declarations.insert(var.declared.start, s) {
            g.join(s, other);
        }
    }
    for s in 0..events {
        if requested.binary_search(&s).is_err() {
            g.join(s, fixed);
        }
    }
    g.trace(h, b);
    let mut omit: BTreeSet<_> = requested.into_iter().map(|s| g.root(s)).collect();
    omit.remove(&g.root(fixed));
    if omit.is_empty() {
        return;
    }
    let gone: Vec<_> = (0..=fixed).map(|n| omit.contains(&g.root(n))).collect();
    for (s, intervals) in b.intervals.iter_mut().enumerate() {
        if gone[s] {
            intervals.clear();
            b.omitted.insert(s);
        }
    }
    b.tokens.retain(|&(_, port)| !gone[g.port(port)]);
    b.moments.retain_mut(|m| {
        m.dots.retain(|d| !gone[d.slot]);
        m.signs.retain(|s| !gone[g.port(s.port)]);
        if m.arrow.as_ref().is_some_and(|a| gone[g.port(a.from)]) {
            m.arrow = None;
        }
        m.arrow.is_some() || !m.signs.is_empty() || !m.dots.is_empty()
    });
}
