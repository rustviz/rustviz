//! Extra lifetime requirements of whole values. The flow of issues
//! through type positions is independent of the flow of receipts.
//! In particular an earlier pop can depend on a later push.
use super::{Check, Error, Function, Kind, Paths, Slot};
use crate::steps::history::{Action::*, *};
use crate::steps::Site;
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Position {
    node: usize,
    invariant: bool,
}

#[derive(Clone, Default)]
struct Value {
    cells: Vec<Position>,
    // The pointer's own path is already accounted for by carriers.
    skip: usize,
}

#[derive(Default)]
struct Flow {
    edges: Vec<Vec<usize>>,
    selected: BTreeMap<Site, Value>,
    // The pointed-to value becomes the value of a reference name.
    // Requirements crossing this edge count even at its first lifetime.
    opens: BTreeSet<(usize, usize)>,
}

impl Flow {
    fn fresh(&mut self, invariant: bool) -> Position {
        let node = self.edges.len();
        self.edges.push(vec![]);
        Position { node, invariant }
    }

    fn value(&mut self, t: &Kind) -> Value {
        let mut cells = vec![];
        if t.is_reference() {
            cells.push(self.fresh(false));
        }
        let skip = cells.len();
        for &invariant in t.inner_lifetimes() {
            cells.push(self.fresh(t.is_mutable_reference() || invariant));
        }
        Value { cells, skip }
    }

    fn edge(&mut self, from: Position, to: Position, both: bool) {
        self.edges[from.node].push(to.node);
        if both {
            self.edges[to.node].push(from.node);
        }
    }

    fn transfer(&mut self, from: &[Position], to: &[Position]) -> Check<()> {
        if from.len() != to.len() {
            return Err(Error::Carrier);
        }
        for (&a, &b) in from.iter().zip(to) {
            self.edge(a, b, a.invariant);
        }
        Ok(())
    }

    // The actual lifetime is required to outlive the corresponding
    // formal. The result supplies the return destination conversely.
    fn connect(
        &mut self,
        values: &[Value],
        inputs: &[Input],
        rows: &[Vec<usize>],
        requires: &[RequiredInput],
        views: &Views,
        result: &Value,
    ) -> Check<()> {
        if rows.is_empty() {
            return Ok(());
        }
        if rows.len() != inputs.len() + 1 {
            return Err(Error::Carrier);
        }
        let mut parameters = BTreeMap::new();
        for (n, row) in rows.iter().enumerate() {
            let value = match inputs.get(n) {
                None => result,
                Some(Input::From(k)) => &values[*k],
                _ => continue,
            };
            let row = if matches!(views.get(&n), Some(View::SavedPointer)) {
                row.strip_prefix(&[0]).ok_or(Error::Carrier)?
            } else {
                row
            };
            if value.cells.len() != row.len() {
                return Err(Error::Carrier);
            }
            for (&p, &cell) in row.iter().zip(&value.cells) {
                if p == 0 {
                    continue;
                }
                let parameter = *parameters.entry(p).or_insert_with(|| self.fresh(false));
                if n == inputs.len() {
                    self.edge(parameter, cell, cell.invariant)
                } else {
                    self.edge(cell, parameter, cell.invariant);
                    if rows[inputs.len()].first() == Some(&p)
                        && requires.iter().any(|r| r.position == n && r.stored)
                    {
                        self.opens.insert((cell.node, parameter.node));
                    }
                }
            }
        }
        Ok(())
    }

    fn finish(&self, seeds: Vec<(usize, Id)>) -> BTreeMap<usize, [BTreeSet<Id>; 2]> {
        let mut reached = BTreeMap::<usize, [BTreeSet<Id>; 2]>::new();
        let mut queue: Vec<_> = seeds
            .into_iter()
            .map(|(p, issue)| (p, issue, false))
            .collect();
        while let Some((p, issue, opened)) = queue.pop() {
            if reached.entry(p).or_default()[usize::from(opened)].insert(issue) {
                queue.extend(
                    self.edges[p]
                        .iter()
                        .map(|&q| (q, issue, opened || self.opens.contains(&(p, q)))),
                );
            }
        }
        reached
    }
}

// A binding or a choice with one private result has one set
// of positions in the body. Uses and loans belong to a visit.
pub(super) fn requirements(f: &Function, paths: &mut Paths<History>) -> Check<()> {
    if f.bindings.iter().all(|b| b.ty.inner_lifetimes().is_empty())
        && paths.iter().all(|p| {
            !p.value.events.iter().any(|e| match &e.action {
                Build { result, .. } | Call { result, .. } => !result.inner_lifetimes().is_empty(),
                _ => false,
            })
        })
    {
        return Ok(());
    }
    let mut flow = Flow::default();
    let names: Vec<_> = f.bindings.iter().map(|b| flow.value(&b.ty)).collect();
    let mut visits = Vec::with_capacity(paths.len());
    for path in paths.iter() {
        visits.push(constraints(f, &path.value, &mut flow, &names)?);
    }
    for (visit, h) in visits.into_iter().zip(paths.values_mut()) {
        visit.record(&names, &flow, &mut h.shared);
    }
    Ok(())
}

struct Visit {
    seeds: Vec<(usize, Id)>,
    values: Vec<Value>,
    consumers: BTreeMap<Id, (Holder, Id)>,
    receipts: BTreeMap<Id, Slot>,
    last: BTreeMap<Id, Id>,
}

fn constraints(f: &Function, h: &History, flow: &mut Flow, names: &[Value]) -> Check<Visit> {
    let events = &h.events;
    let shared = &h.shared;
    let mut seeds = Vec::new();
    let mut values: Vec<Value> = Vec::with_capacity(events.len());
    let mut consumers = BTreeMap::new();
    let mut receipts = BTreeMap::new();
    let mut last = BTreeMap::new();
    let mut completions = BTreeMap::new();
    let mut storage = BTreeMap::new();
    for (id, e) in events.iter().enumerate() {
        let mut value = Value::default();
        match &e.action {
            Enter { slot } => {
                receipts.insert(id, *slot);
            }
            Save {
                choice,
                input,
                result,
            } => {
                value = if let Some(place) = flow.selected.get(choice) {
                    place.clone()
                } else {
                    let place = flow.value(result);
                    flow.selected.insert(*choice, place.clone());
                    place
                };
                if let Input::From(k) = *input {
                    flow.transfer(&values[k].cells, &value.cells)?;
                }
            }
            Compute {
                result,
                operator: Operator::CopyElement,
                ..
            } if result.is_reference() => {
                let call = e.action.reference_element().ok_or(Error::Carrier)?;
                let from = values[call].cells.get(1..).ok_or(Error::Carrier)?;
                value = flow.value(result);
                flow.transfer(from, &value.cells)?;
                flow.opens.insert((from[0].node, value.cells[0].node));
            }
            Write { target, input, .. } => {
                let slot = target.slot;
                receipts.insert(id, slot);
                if let Input::From(k) = *input {
                    let mut from = &values[k].cells[..];
                    let into = &names[slot].cells[..];
                    let selected = shared
                        .references
                        .get(&id)
                        .is_some_and(|r| r.origin == Origin::Element(k));
                    if selected
                        || !f.bindings[slot].ty.is_reference() && shared.results.contains_key(&k)
                    {
                        from = from.get(1..).ok_or(Error::Carrier)?;
                        if selected {
                            flow.opens
                                .insert((from.first().ok_or(Error::Carrier)?.node, into[0].node));
                        }
                    }
                    flow.transfer(from, into)?;
                    consumers.insert(k, (Holder::Named { slot, receipt: id }, id));
                }
            }
            Borrow {
                source,
                receipt,
                access,
            } => {
                last.insert(*receipt, id);
                let head = flow.fresh(false);
                value.cells.push(head);
                seeds.extend(shared.lineage(id).map(|issue| (head.node, issue)));
                let name = &names[source.slot];
                let ty = &f.bindings[source.slot].ty;
                // The lifetime of a pointer supplies the reborrow.
                // Borrowing the pointer itself retains that lifetime
                // one level in. Only the typed positions cross visits.
                if ty.is_reference() {
                    let pointer = if access.through {
                        head
                    } else {
                        let address = flow.fresh(false);
                        value.cells.push(address);
                        address
                    };
                    flow.edge(name.cells[0], pointer, false);
                }
                value.skip = value.cells.len();
                for (&invariant, &source) in
                    ty.inner_lifetimes().iter().zip(&name.cells[name.skip..])
                {
                    let both =
                        invariant || access.kind != BorrowKind::Shared && !shared.weakens(id);
                    let to = flow.fresh(both);
                    flow.edge(source, to, both);
                    value.cells.push(to);
                }
            }
            Read {
                source, receipt, ..
            } => {
                last.insert(*receipt, id);
                value = flow.value(&f.bindings[source.slot].ty);
                flow.transfer(&names[source.slot].cells, &value.cells)?;
            }
            InspectResult { call } => {
                consumers.insert(*call, (Holder::Tested { call: *call }, id));
            }
            Inspect { receipt, .. } | DropThrough { receipt, .. } => {
                last.insert(*receipt, id);
            }
            Load {
                source,
                receipt,
                result,
                ..
            } => {
                last.insert(*receipt, id);
                value = flow.value(result);
                for (&from, &to) in names[source.slot].cells[1..].iter().zip(&value.cells) {
                    flow.edge(from, to, to.invariant);
                }
            }
            Store {
                target,
                receipt,
                input,
                ..
            } => {
                last.insert(*receipt, id);
                if let Input::From(k) = *input {
                    flow.transfer(&values[k].cells, &names[target.slot].cells[1..])?;
                }
            }
            PrepareList { head } => {
                if storage.insert(*head, id).is_some() {
                    return Err(Error::Carrier);
                }
            }
            Build {
                fields,
                shape,
                result,
                ..
            } => {
                value = flow.value(result);
                let array = storage.remove(&shape.head);
                if let Some(k) = array {
                    // Moving the array into the vector is directional.
                    // A later push need not constrain the earlier storage.
                    let array = flow.value(result);
                    flow.transfer(&array.cells, &value.cells)?;
                    values[k] = array;
                    consumers.insert(
                        k,
                        (
                            Holder::Contribution {
                                operand: k,
                                build: id,
                            },
                            id,
                        ),
                    );
                }
                let into = array.map_or(&value, |k| &values[k]);
                let mut offset = 0;
                for item in fields {
                    // Positions of a tuple concatenate. Every list
                    // position, by contrast, supplies the same cells.
                    let start = if matches!(shape.constructor, Constructor::Tuple) {
                        offset
                    } else {
                        0
                    };
                    let k = match &item.element {
                        Element::Constant {
                            value:
                                Constant {
                                    value: Literal::Text(_) | Literal::Address(_),
                                    ..
                                },
                            ..
                        } => {
                            offset += 1;
                            continue;
                        }
                        Element::Constant { .. } => continue,
                        Element::Produced(k) => *k,
                    };
                    let input = &values[k].cells;
                    offset = start + input.len();
                    if !input.is_empty() {
                        flow.transfer(input, into.cells.get(start..offset).ok_or(Error::Carrier)?)?;
                        consumers.insert(
                            k,
                            (
                                Holder::Contribution {
                                    operand: k,
                                    build: id,
                                },
                                id,
                            ),
                        );
                    }
                }
            }
            Lend {
                value: k, access, ..
            } => {
                // This fresh outer address cannot name any earlier
                // issue. Its referent still supplies the inner cells.
                value.cells.push(flow.fresh(false));
                value.skip = 1;
                for &from in &values[*k].cells {
                    let both =
                        from.invariant || access.kind != BorrowKind::Shared && !shared.weakens(id);
                    let to = flow.fresh(both);
                    flow.edge(from, to, both);
                    value.cells.push(to);
                }
            }
            Complete { call } => {
                completions.insert(*call, id);
            }
            Call {
                parameters,
                requires,
                views,
                args,
                result,
                ..
            } => {
                value = flow.value(result);
                flow.connect(&values, args, parameters, requires, views, &value)?;
                if result.is_reference() {
                    let head = value.cells[0];
                    for requirement in RequiredInput::direct(requires) {
                        if let Input::From(k) = args[requirement.position] {
                            let parent = values[k].cells.first().ok_or(Error::Carrier)?;
                            flow.edge(*parent, head, false);
                        }
                    }
                    seeds.extend(
                        shared
                            .required(&Origin::Result(id))
                            .map(|issue| (head.node, issue)),
                    );
                }
                for arg in args {
                    if let Input::From(k) = *arg {
                        consumers.insert(
                            k,
                            (
                                Holder::Argument {
                                    operand: k,
                                    call: id,
                                },
                                completions.get(&id).copied().unwrap_or(id),
                            ),
                        );
                    }
                }
            }
            _ => {}
        }
        values.push(value);
    }
    Ok(Visit {
        seeds,
        values,
        consumers,
        receipts,
        last,
    })
}

impl Visit {
    fn record(self, names: &[Value], flow: &Flow, shared: &mut Shared) {
        let Visit {
            seeds,
            values,
            consumers,
            receipts,
            last,
        } = self;
        let reached = flow.finish(seeds);
        for &call in shared.results.keys() {
            if let Some([_, opened]) = reached.get(&values[call].cells[0].node) {
                if !opened.is_empty() {
                    shared.opened.insert(call, opened.iter().copied().collect());
                }
            }
        }
        let mut save = |id, by, last, value: &Value, skip| {
            let mut issues = BTreeSet::new();
            for (position, p) in value.cells.iter().enumerate() {
                let Some([direct, opened]) = reached.get(&p.node) else {
                    continue;
                };
                issues.extend(opened.iter().copied());
                if position >= skip {
                    issues.extend(direct.iter().copied());
                }
            }
            if !issues.is_empty() {
                shared.enclosed.insert(
                    id,
                    Held {
                        by,
                        last,
                        issues: issues.into_iter().collect(),
                    },
                );
            }
        };
        for (receipt, slot) in receipts {
            let name = &names[slot];
            save(
                receipt,
                Holder::Named { slot, receipt },
                last.get(&receipt).copied().unwrap_or(receipt),
                name,
                name.skip,
            );
        }
        for (producer, (by, last)) in consumers {
            let value = &values[producer];
            let skip = if matches!(by, Holder::Contribution { .. }) {
                0
            } else {
                value.skip
            };
            save(producer, by, last, value, skip);
        }
    }
}

// An output of a call is delivered on the very edge where the
// inputs are consumed. Complete and Call share that boundary.
pub(super) fn start(events: &[Event], id: Id) -> Id {
    // A printer can lend a saved whole. Follow both links to
    // keep its contents required from the selected transfer.
    let id = match events[id].action {
        Lend { value, .. } => value,
        _ => id,
    };
    let id = match events[id].action {
        Save {
            input: Input::From(value),
            ..
        } => value,
        _ => id,
    };
    // The lookup and the read through its address are one
    // uninterrupted delivery of the contents.
    let id = events[id].action.reference_element().unwrap_or(id);
    if id > 0 && matches!(events[id-1].action,Complete{call} if call==id) {
        id - 1
    } else {
        id
    }
}

// Extend a dormant receipt up to a proposed use. This can bridge
// one or more holes, but never a hole before this receipt. A later
// incompatible operation already matters at the first point which
// would connect the receipt to that operation.
pub(super) fn obstructions(
    f: &Function,
    turns: &[Turn],
    events: &[Event],
    shared: &mut Shared,
    closes: &[Close],
    losses: &BTreeMap<Id, (Id, Loss)>,
    removed: &BTreeMap<Id, Id>,
) {
    if shared.enclosed.is_empty() {
        return;
    }
    let mut left = vec![(events.len(), usize::MAX); f.bindings.len()];
    for c in closes {
        for &slot in &c.slots {
            left[slot] = (c.cut, c.block.end);
        }
    }
    // For each issue walk the component containing its first
    // conflict backwards. A disconnected receipt may be usable
    // even though it has exactly the same type as an old one.
    let mut barriers = BTreeMap::new();
    for end in &shared.ends {
        let issue = end.issue;
        let owner = shared.loans[&issue].owner;
        if owner >= f.bindings.len() {
            continue;
        }
        let (mut time, cause) = if let Some(&(at, why)) = losses.get(&issue) {
            ((start(events, at), usize::MAX), why)
        } else if !f.bindings[owner].ty.is_reference() {
            (left[owner], Loss::Close(owner))
        } else {
            continue;
        };
        let mut bridge = None;
        for (&key, required) in shared.enclosed.range(..time.0).rev() {
            if required.last >= time.0 && required.issues.binary_search(&issue).is_ok() {
                time = (start(events, key), usize::MAX);
                bridge = Some(key);
            }
        }
        barriers.insert(
            issue,
            (
                time,
                end.at(turns),
                Barrier {
                    issue,
                    cause,
                    bridge,
                },
            ),
        );
    }
    for (&key, held) in &shared.enclosed {
        let Holder::Named { slot, receipt } = held.by else {
            continue;
        };
        if key != receipt {
            continue;
        }
        let stop = removed
            .get(&receipt)
            .map_or(left[slot], |&end| (end, usize::MAX));
        let first = held
            .issues
            .iter()
            .filter_map(|issue| barriers.get(issue))
            .filter(|&&(time, after, _)| (receipt, usize::MAX) <= after && time < stop)
            .min_by_key(|&&(time, _, b)| (time, b.issue));
        if let Some(&(at, _, barrier)) = first {
            // A named pointer to a product can lose its own permission
            // before the first conflicting use of an element.
            if let Some(issue) = shared.references.get(&receipt).and_then(|r| r.obstacle()) {
                let direct = losses
                    .get(&issue)
                    .map_or(left[shared.loans[&issue].owner], |&(event, _)| {
                        (start(events, event), usize::MAX)
                    });
                if direct <= at {
                    continue;
                }
            }
            shared.blocked.insert(receipt, barrier);
        }
    }
}
