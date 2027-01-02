//! Apply `skip` after composition, before placement. A sign, even
//! one shared by several sentences, goes or stays as a whole. Dots
//! closing different names at one brace need not go together.
use super::{model::*, *};
use crate::steps::words::{Claim, Delivery, Receipt};
use std::collections::BTreeSet;

// Disjoint sets for columns, event occurrences and one fixed point
// for all obligations that have to stay. The artist can work directly
// from the ports, text links and dates of its finished composition.
pub(super) struct Request {
    requested: Vec<Slot>,
    heads: BTreeMap<(history::Op, usize), usize>,
    parent: Vec<usize>,
    weight: Vec<usize>,
    fixed: usize,
    events: usize,
    tokens: BTreeMap<usize, usize>,
}

impl Request {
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
            | State(s)
            | Fixed(s)
            | Scope(s)
            | End(s)
            | Gap(_, s)
            | Inline(_, s)
            | Between(s, _)
            | Spelling(s)
            | Along(s, _)
            | Departure(s) => s,
            Event(i) | Element(i, _) | ResultType(i) | Function(i) | Direct(i, _) => {
                self.events + i
            }
            Release(n) | Storage(n, _) => self.events + h.shared.ends[n].issue,
            ResultColumn(_) | TestColumn(_) | TestEnd(..) => self.fixed,
            Control(..) | At(..) | StoreAt(_) | DirectAt(_) | ReleaseAt(..) | ReleaseOn(..)
            | ReleaseFrom(..) | StorageAt(..) | StorageOn(..) | StorageAcross(..)
            | StorageFor(..) | OneEnd(..) | Prior(_) | Way(..) => {
                unreachable!("project from complete visits before common marks are folded")
            }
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

    // Slots already have their final identity. Give each event
    // its own address, then identify a call or a construction
    // across visits by the written head.
    pub(super) fn observe(&mut self, h: &History, b: &Body) {
        self.events = self.parent.len();
        self.parent
            .extend(self.events..self.events + h.events.len());
        self.weight.resize(self.parent.len(), 1);
        self.tokens.clear();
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
        for turn in &h.turns {
            let test = turn.fork.test;
            for p in self
                .tokens
                .range(test.start..test.end)
                .map(|(_, &p)| p)
                .collect::<Vec<_>>()
            {
                self.join(p, self.fixed);
            }
        }
        for (i, e) in h.events.iter().enumerate() {
            // Labels checked that each of these folded port keys
            // maps back to just one full written head.
            let head = match &e.action {
                history::Action::Call { path, .. } => Some(path.start),
                history::Action::Build { shape, .. } => Some(shape.head.start),
                _ => None,
            };
            if let Some(key) = head {
                let event = self.events + i;
                if let Some(other) = self.heads.insert((e.action.op(), key), event) {
                    self.join(event, other);
                }
            }
            if e.arm_value.is_some() {
                self.join(self.events + i, self.fixed);
            }
            if let history::Action::Call { args, .. } = &e.action {
                if args.iter().any(|arg|matches!(arg,history::Input::From(k) if matches!(h.events[*k].action,history::Action::Save{..}))){
                    self.join(self.events+i,self.fixed);
                }
            }
        }
        for r in h.shared.references.values() {
            match r.origin {
                history::Origin::Issue(i) | history::Origin::Result(i) => {
                    self.join(r.slot, self.events + i)
                }
                history::Origin::Parameter(s) => self.join(r.slot, s),
                history::Origin::Literal => {}
            }
        }
        for (&operand, arg) in &h.shared.arguments {
            self.join(self.events + operand, self.events + arg.call);
            for &i in &arg.issues {
                self.join(self.events + arg.call, self.events + i);
            }
        }
        for (s, col) in b.columns.iter().enumerate() {
            for &loss in col.invalid.values() {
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
                for id in d.drop.into_iter().chain(d.install) {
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
                            | Claim::Result(..)
                            | Claim::ReferenceResult {
                                to: Receipt::Argument(_) | Receipt::Unused,
                                ..
                            }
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

impl Request {
    pub(super) fn new(file: &File, f: &Function, b: &Body) -> Option<Self> {
        let requested: Vec<_> = f
            .bindings
            .iter()
            .enumerate()
            .skip(f.parameters)
            .filter(|(_, v)| file.author.skip.contains(&v.declared.first))
            .map(|(s, _)| s)
            .collect();
        if requested.is_empty() {
            return None;
        }
        let fixed = b.columns.len();
        let mut g = Self {
            requested,
            heads: BTreeMap::new(),
            parent: (0..=fixed).collect(),
            weight: vec![1; fixed + 1],
            fixed,
            events: 0,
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
            if let Some(other) = declarations.insert(var.declared.bounds(), s) {
                g.join(s, other);
            }
        }
        for s in 0..fixed {
            if g.requested.binary_search(&s).is_err() {
                g.join(s, fixed);
            }
        }
        Some(g)
    }

    // Control marks and shared returns are independent obligations.
    // A column carrying a fork is already incident to these marks,
    // even if the request would remove every change on that column.
    fn controls(&mut self, trail: &branch::Trail) {
        for stage in &trail.stages {
            match stage {
                branch::Stage::Split { slots, arms, .. } => {
                    for &slot in slots {
                        self.join(slot, self.fixed);
                    }
                    for arm in arms {
                        self.controls(arm);
                    }
                }
                branch::Stage::Return { tips, .. } => {
                    for (_, tip) in tips.iter() {
                        for d in &tip.dots {
                            self.join(d.slot, self.fixed);
                        }
                    }
                }
                branch::Stage::Repeat(r) => {
                    for &s in r.start.keys() {
                        self.join(s, self.fixed);
                    }
                    for trail in r.parts() {
                        self.controls(trail);
                    }
                }
                branch::Stage::Point(..) | branch::Stage::Edit { .. } | branch::Stage::Jump(_) => {}
            }
        }
    }

    pub(super) fn apply(mut self, b: &mut Body) {
        if let Some(forest) = &b.branches {
            self.controls(&forest.root);
        }
        let mut omit = BTreeSet::new();
        for s in std::mem::take(&mut self.requested) {
            omit.insert(self.root(s));
        }
        omit.remove(&self.root(self.fixed));
        if omit.is_empty() {
            return;
        }
        let gone: Vec<_> = (0..self.parent.len())
            .map(|n| omit.contains(&self.root(n)))
            .collect();
        let folded = b.branches.is_some();
        let keep = |port: Port| {
            !gone[match port {
                Port::Function(byte) if folded => self.heads[&(history::Op::Call, byte)],
                Port::Build(byte, _) if folded => self.heads[&(history::Op::Build, byte)],
                _ => self.port(port),
            }]
        };
        for (s, intervals) in b.intervals.iter_mut().enumerate() {
            if gone[s] {
                intervals.clear();
                b.omitted.insert(s);
            }
        }
        b.tokens.retain(|&(_, port)| keep(port));
        b.calls.retain(|&id, _| keep(Port::Function(id)));
        let restrict = |m: &mut Moment| {
            m.dots.retain(|d| !gone[d.slot]);
            m.signs.retain(|s| keep(s.port));
            if m.arrow.as_ref().is_some_and(|a| !keep(a.from)) {
                m.arrow = None;
            }
            m.arrow.is_some() || !m.signs.is_empty() || !m.dots.is_empty()
        };
        b.moments.retain_mut(restrict);
        if let Some(forest) = &mut b.branches {
            restrict_points(&mut forest.root, &restrict, &gone);
        }
    }
}

fn restrict_points(trail: &mut branch::Trail, keep: &impl Fn(&mut Moment) -> bool, gone: &[bool]) {
    trail.stages.retain_mut(|stage| match stage {
        branch::Stage::Point(m, _, cuts) => {
            cuts.retain(|&s| !gone[s]);
            let kept = keep(m);
            assert!(kept || cuts.is_empty(), "loss without its obstacle");
            kept
        }
        branch::Stage::Split { arms, .. } => {
            for arm in arms {
                restrict_points(arm, keep, gone);
            }
            true
        }
        branch::Stage::Repeat(r) => {
            for t in r.parts_mut() {
                restrict_points(t, keep, gone);
            }
            true
        }
        branch::Stage::Return { .. } | branch::Stage::Edit { .. } | branch::Stage::Jump(_) => true,
    });
}
