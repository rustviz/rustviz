//! Pull the prerequisites of a use back through the typed operations.
//! A receipt uses the lifetime positions of its declaration. At an
//! installation we must therefore consider every supplier of that
//! declaration, including ones later in the text.
use super::*;
use chains::Sources;
use history::{Action::*, Constant, Constructor, Element, Literal};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Position {
    Binding(Slot, usize),
    Selected(Site, usize),
    Operand(Id, usize),
    Formal(Id, usize),
}
use Position::*;

#[derive(Default)]
struct Inverse {
    requires: BTreeMap<Position, Vec<Position>>,
    sources: BTreeMap<Position, Id>,
    opened: BTreeSet<(Position, Position)>,
}

impl Inverse {
    fn connect(&mut self, destination: Position, source: Position, invariant: bool) {
        self.requires.entry(destination).or_default().push(source);
        if invariant {
            self.requires.entry(source).or_default().push(destination);
        }
    }

    fn inputs(&self, p: Position, interior: bool) -> impl Iterator<Item = (Position, bool)> + '_ {
        self.requires
            .get(&p)
            .into_iter()
            .flatten()
            .map(move |&q| (q, interior || self.opened.contains(&(p, q))))
    }

    fn collect(
        &self,
        s: &Sources,
        body: &Bindings,
        cells: impl Iterator<Item = (Position, bool)>,
    ) -> Vec<Id> {
        let mut walk: Vec<_> = cells.collect();
        let mut seen = BTreeSet::new();
        let mut loans = BTreeSet::new();
        while let Some((p, interior)) = walk.pop() {
            if seen.insert((p, interior)) {
                if interior {
                    if let Some(issue) = self.sources.get(&p) {
                        loans.extend(s.paths[issue].iter().copied());
                    }
                }
                walk.extend(self.inputs(p, interior));
                if let Some(inputs) = body.0.get(&p) {
                    walk.extend(inputs.iter().map(|&(q, opened)| (q, interior || opened)));
                }
            }
        }
        loans.into_iter().collect()
    }
}

#[derive(Default, Clone)]
struct Shape {
    outer: usize,
    invariant: Vec<bool>,
}

impl Shape {
    fn positions(ground: &Ground) -> &[bool] {
        match ground {
            Ground::Whole(value) => &value.invariant,
            Ground::Slice(slice) => &slice.invariant,
            _ => &[],
        }
    }

    fn read(t: &Kind) -> Self {
        let (base, pointer, mutable) = match t {
            Kind::Value(v) => (v, 0, false),
            Kind::Shared(v) => (v, 1, false),
            Kind::Mutable(v) => (v, 1, true),
        };
        let mut invariant = vec![false; pointer];
        invariant.extend(Self::positions(base).iter().map(|&b| b || mutable));
        Self {
            outer: pointer,
            invariant,
        }
    }
    fn width(&self) -> usize {
        self.invariant.len()
    }
}

// Stop at the next common destination, retaining whether an
// element was opened. A private result has a destination on
// every visit to the choice just as a binding does. Event and
// loan numbers cannot leave the visit that owns them.
#[derive(Default)]
pub(super) struct Bindings(BTreeMap<Position, BTreeSet<(Position, bool)>>);

impl Bindings {
    fn include(&mut self, graph: &Inverse) {
        for &p in graph.requires.keys() {
            if !matches!(p, Binding(..) | Selected(..)) {
                continue;
            }
            let mut seen = BTreeSet::new();
            let mut stack: Vec<_> = graph.inputs(p, false).collect();
            while let Some((q, opened)) = stack.pop() {
                if matches!(q, Binding(..) | Selected(..)) {
                    self.0.entry(p).or_default().insert((q, opened));
                } else if seen.insert((q, opened)) {
                    stack.extend(graph.inputs(q, opened));
                }
            }
        }
    }
}

#[derive(Default)]
pub(super) struct Requirements {
    graph: Inverse,
    types: Vec<Shape>,
    shapes: Vec<Shape>,
    consumers: BTreeMap<Id, (Holder, Id)>,
}

impl Basis<'_> {
    pub(super) fn requirements(
        &self,
        forwarded: &BTreeMap<Id, Vec<Forward>>,
        body: &mut Bindings,
    ) -> Result<Requirements> {
        let types: Vec<_> = self.f.bindings.iter().map(|b| Shape::read(&b.ty)).collect();
        let mut shapes: Vec<_> = self
            .events
            .iter()
            .map(|e| match &e.action {
                Call { result, .. }
                | Load { result, .. }
                | Compute { result, .. }
                | Build { result, .. }
                | Save { result, .. } => Shape::read(result),
                Read { source, .. } => Shape::read(&self.f.bindings[source.slot].ty),
                _ => Shape::default(),
            })
            .collect();
        if types.iter().chain(&shapes).all(|t| t.width() == t.outer) {
            return Ok(Requirements::default());
        }
        let shared = |id| {
            forwarded
                .get(&id)
                .is_some_and(|a| a.iter().any(|step| step.kind == BorrowKind::Shared))
        };
        let mut graph = Inverse::default();
        let mut consumers = BTreeMap::new();
        let mut storage = BTreeMap::new();
        for (i, e) in self.events.iter().enumerate() {
            match &e.action {
                Save { choice, input, .. } => {
                    if let Input::From(k) = *input {
                        ensure!(
                            k < i && shapes[i].invariant == shapes[k].invariant,
                            "different lifetime positions in a selected value"
                        );
                    }
                    for (n, &both) in shapes[i].invariant.iter().enumerate() {
                        let cell = Selected(*choice, n);
                        graph.connect(Operand(i, n), cell, true);
                        if let Input::From(k) = *input {
                            graph.connect(cell, Operand(k, n), both);
                        }
                    }
                }
                Compute { .. } if elements::reference(&e.action) => {
                    let (call, _) =
                        elements::copy(self.f, self.events, i)?.context("reference calculation")?;
                    ensure!(
                        shapes[call].width() == shapes[i].width() + 1,
                        "wrong element lifetime count"
                    );
                    for (n, &fixed) in shapes[i].invariant.iter().enumerate() {
                        let from = Operand(call, n + 1);
                        let to = Operand(i, n);
                        if n == 0 {
                            graph.opened.insert((to, from));
                        }
                        graph.connect(to, from, fixed);
                    }
                }
                InspectResult { call } => {
                    ensure!(
                        call + 1 == i
                            && matches!(self.events[*call].action, Call { .. })
                            && consumers
                                .insert(*call, (Holder::Tested { call: *call }, i))
                                .is_none(),
                        "unmatched tag read"
                    );
                }
                Lend { value, access, .. } => {
                    let mut invariant = vec![false];
                    for (n, &cell) in shapes[*value].invariant.iter().enumerate() {
                        let both = cell || access.kind != BorrowKind::Shared && !shared(i);
                        graph.connect(Operand(i, n + 1), Operand(*value, n), both);
                        invariant.push(both);
                    }
                    shapes[i] = Shape {
                        outer: 1,
                        invariant,
                    };
                }
                Borrow { source, access, .. } => {
                    let slot = source.slot;
                    let base = &types[slot];
                    let grant = access.kind != BorrowKind::Shared && !shared(i);
                    let prefix = 1 + if access.through { 0 } else { base.outer };
                    let mut out = Shape {
                        outer: prefix,
                        invariant: vec![false; prefix],
                    };
                    graph.sources.insert(Operand(i, 0), i);
                    if base.outer == 1 {
                        // Both &*p and &p require the outer lifetime
                        // of p at the last of the prefix positions.
                        graph.connect(Operand(i, prefix - 1), Binding(slot, 0), false);
                    }
                    let inner = match &self.f.bindings[slot].ty {
                        Kind::Value(v) | Kind::Shared(v) | Kind::Mutable(v) => v,
                    };
                    for (n, &fixed) in Shape::positions(inner).iter().enumerate() {
                        out.invariant.push(grant || fixed);
                        graph.connect(
                            Operand(i, n + prefix),
                            Binding(slot, n + base.outer),
                            grant || fixed,
                        );
                    }
                    shapes[i] = out;
                }
                Read { source, .. } | Load { source, .. } => {
                    let offset = usize::from(matches!(e.action, Load { .. }));
                    for (n, &inv) in shapes[i].invariant.iter().enumerate() {
                        graph.connect(Operand(i, n), Binding(source.slot, n + offset), inv);
                    }
                }
                Write {
                    target,
                    input: Input::From(k),
                    ..
                }
                | Store {
                    target,
                    input: Input::From(k),
                    ..
                } => {
                    let offset = usize::from(matches!(e.action, Store { .. }));
                    let t = &shapes[*k];
                    let deref = usize::from(elements::copy(self.f, self.events, i)?.is_some());
                    ensure!(
                        t.width() + offset == types[target.slot].width() + deref,
                        "store lifetime arity"
                    );
                    for (n, &inv) in t.invariant.iter().enumerate().skip(deref) {
                        let to = Binding(target.slot, n + offset - deref);
                        if deref == 1 && n == 1 {
                            graph.opened.insert((to, Operand(*k, n)));
                        }
                        graph.connect(to, Operand(*k, n), inv);
                    }
                    if offset == 0 {
                        consumers.insert(
                            *k,
                            (
                                Holder::Named {
                                    slot: target.slot,
                                    receipt: i,
                                },
                                i,
                            ),
                        );
                    }
                }
                PrepareList { head } => {
                    ensure!(storage.insert(*head, i).is_none(), "repeated list storage");
                }
                Build { shape, fields, .. } => {
                    // Read tuple positions from the right. All written
                    // vector inputs address the single element type.
                    let total = shapes[i].width();
                    let target = if total > 0 && shape.constructor == Constructor::List {
                        let at = storage
                            .remove(&shape.head)
                            .context("list without storage")?;
                        shapes[at] = shapes[i].clone();
                        for n in 0..total {
                            graph.connect(Operand(i, n), Operand(at, n), shapes[i].invariant[n]);
                        }
                        consumers.insert(
                            at,
                            (
                                Holder::Contribution {
                                    operand: at,
                                    build: i,
                                },
                                i,
                            ),
                        );
                        at
                    } else {
                        i
                    };
                    let tuple = matches!(shape.constructor, Constructor::Tuple);
                    let mut cursor = total;
                    for part in fields.iter().rev() {
                        let n = match &part.element {
                            Element::Constant {
                                value:
                                    Constant {
                                        value: Literal::Text(_) | Literal::Address(_),
                                        ..
                                    },
                                ..
                            } => 1,
                            Element::Constant { .. } => 0,
                            Element::Produced(k) => shapes[*k].width(),
                        };
                        let base = if tuple {
                            cursor = cursor
                                .checked_sub(n)
                                .context("overlapping tuple lifetimes")?;
                            cursor
                        } else {
                            ensure!(n == total || n == 0, "wrong lifetime count for position");
                            0
                        };
                        if let Element::Produced(k) = part.element {
                            for j in 0..n {
                                graph.connect(
                                    Operand(target, base + j),
                                    Operand(k, j),
                                    shapes[i].invariant[base + j],
                                );
                            }
                            consumers.insert(
                                k,
                                (
                                    Holder::Contribution {
                                        operand: k,
                                        build: i,
                                    },
                                    i,
                                ),
                            );
                        }
                    }
                    ensure!(!tuple || cursor == 0, "missing lifetime position");
                }
                Call {
                    args,
                    requires,
                    parameters,
                    views,
                    ..
                } => {
                    for supplier in history::RequiredInput::direct(requires) {
                        if let Input::From(operand) = args[supplier.position] {
                            ensure!(
                                shapes[i].outer == 1 && shapes[operand].outer > 0,
                                "non-pointer supplier"
                            );
                            graph.connect(Operand(i, 0), Operand(operand, 0), false);
                        }
                    }
                    if !parameters.is_empty() {
                        ensure!(parameters.len() == args.len() + 1, "formal count");
                        let output = &parameters[args.len()];
                        ensure!(output.len() == shapes[i].width(), "result lifetime count");
                        for (n, &p) in output.iter().enumerate() {
                            if p == 0 {
                                ensure!(
                                    n == 0 && !requires.is_empty(),
                                    "returned independent lifetime"
                                );
                                continue;
                            }
                            graph.connect(Operand(i, n), Formal(i, p), shapes[i].invariant[n]);
                        }
                    }
                    for (index, arg) in args.iter().enumerate() {
                        let Input::From(k) = *arg else { continue };
                        consumers.insert(
                            k,
                            (
                                Holder::Argument {
                                    operand: k,
                                    call: i,
                                },
                                self.completion(i).unwrap_or(i),
                            ),
                        );
                        let Some(row) = parameters.get(index) else {
                            continue;
                        };
                        let offset = usize::from(matches!(
                            views.get(&index),
                            Some(history::View::SavedPointer)
                        ));
                        ensure!(
                            offset == 0 || row.first() == Some(&0),
                            "saved pointer needs an independent lifetime"
                        );
                        let row = &row[offset..];
                        ensure!(row.len() == shapes[k].width(), "argument lifetime count");
                        for (n, &p) in row.iter().enumerate() {
                            if p != 0 {
                                let edge = (Formal(i, p), Operand(k, n));
                                graph.connect(edge.0, edge.1, shapes[k].invariant[n]);
                                // Entering a type through its contents can
                                // expose a loan at the root of the result.
                                if (offset > 0 || n >= shapes[k].outer)
                                    && shapes[i].outer == 1
                                    && parameters[args.len()].first() == Some(&p)
                                {
                                    graph.opened.insert(edge);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }
        }
        body.include(&graph);
        ensure!(storage.is_empty(), "unused storage");
        Ok(Requirements {
            graph,
            types,
            shapes,
            consumers,
        })
    }
}

impl Requirements {
    pub(super) fn opened(&self, s: &Sources, body: &Bindings) -> history::Results {
        s.results
            .keys()
            .filter_map(|&id| {
                let issues = self
                    .graph
                    .collect(s, body, std::iter::once((Operand(id, 0), false)));
                (!issues.is_empty()).then_some((id, issues))
            })
            .collect()
    }

    pub(super) fn positions(
        self,
        s: &Sources,
        body: &Bindings,
    ) -> Result<BTreeMap<Id, history::Held>> {
        let Self {
            graph,
            types,
            shapes,
            consumers,
        } = self;
        let mut held = BTreeMap::new();
        if types.is_empty() && shapes.is_empty() {
            return Ok(held);
        }
        for (slot, changes) in s.changes.iter().enumerate() {
            let t = &types[slot];
            let issues = graph.collect(
                s,
                body,
                (0..t.width()).map(|p| (Binding(slot, p), p >= t.outer)),
            );
            if issues.is_empty() {
                continue;
            }
            for &(_, state) in changes {
                let State::Full(receipt) = state else {
                    continue;
                };
                let by = Holder::Named { slot, receipt };
                let last = s.last.get(&receipt).copied().unwrap_or(receipt);
                held.insert(
                    receipt,
                    history::Held {
                        by,
                        last,
                        issues: issues.clone(),
                    },
                );
            }
        }
        for (k, (by, last)) in consumers {
            let first = if matches!(by, Holder::Contribution { .. }) {
                0
            } else {
                shapes[k].outer
            };
            let issues = graph.collect(
                s,
                body,
                (0..shapes[k].width()).map(|p| (Operand(k, p), p >= first)),
            );
            if !issues.is_empty() {
                ensure!(k < last, "consumption before production");
                ensure!(
                    held.insert(k, history::Held { by, last, issues }).is_none(),
                    "receipt also a saved input"
                );
            }
        }
        Ok(held)
    }
}
