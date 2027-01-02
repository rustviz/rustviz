//! A receipt names one installation. Derive its supplier from
//! that installation, then find the interval for which each holder
//! actually requires each link. Additional lifetime inclusions and
//! intervals through a join are checked in coverage.
use super::*;
use family::operation;
use history::{Action::*, Family, Subject};

pub(super) struct Sources {
    pub references: BTreeMap<Id, Reference>,
    pub results: history::Results,
    pub contributing: BTreeMap<Id, BTreeSet<Id>>,
    pub returned: Option<Id>,
    pub returned_by: BTreeMap<Id, Id>,
    pub loans: BTreeMap<Id, Loan>,
    pub paths: BTreeMap<Id, Vec<Id>>,
    /// Last use that actually needs the value. The region can
    /// have a strictly later last use at a PlaceMention.
    pub value_last: BTreeMap<Id, Id>,
    pub last: BTreeMap<Id, Id>,
    pub changes: Vec<Vec<(Id, State)>>,
    pub exit: Vec<State>,
    pub displaced: BTreeMap<(Id, Subject), Id>,
    pub retired: BTreeMap<Slot, Id>,
}

// Immediate issues are indexed by the producing call. Only a
// result with a checked application can be a source of issues.
pub(super) fn heads<'a>(results: &'a history::Results, origin: &'a Origin) -> Result<&'a [Id]> {
    Ok(match origin {
        Origin::Issue(i) => std::slice::from_ref(i),
        Origin::Result(k) => results.get(k).context("unknown result")?,
        Origin::Literal | Origin::Parameter(_) => &[],
    })
}

impl Sources {
    pub(super) fn obligations(&self, r: &Reference) -> BTreeSet<Id> {
        let heads: &[Id] = match &r.origin {
            Origin::Literal | Origin::Parameter(_) => &[],
            Origin::Issue(k) => std::slice::from_ref(k),
            Origin::Result(call) => &self.results[call],
        };
        heads
            .iter()
            .flat_map(|k| self.paths[k].iter().copied())
            .collect()
    }
}

pub(super) struct Need {
    pub demand: Demand,
    pub from: Id,
    pub until: family::When,
}

pub(super) struct Coverage {
    pub spans: edits::Spans,
    pub arguments: BTreeMap<Id, Waiting>,
    pub held: Held,
    pub ends: Vec<LoanEnd>,
    pub keepers: Vec<Need>,
    pub through: BTreeMap<(Id, Holder), family::When>,
}

impl Basis<'_> {
    pub(super) fn sources(
        &self,
        children: &[Vec<members::Child>],
        parts: &history::Parts,
    ) -> Result<Sources> {
        let f = self.f;
        let mut changes = vec![Vec::<(Id, State)>::new(); f.bindings.len()];
        let mut references = BTreeMap::<Id, Reference>::new();
        let mut loans = BTreeMap::new();
        let mut results = history::Results::new();
        let mut contributing = BTreeMap::<Id, BTreeSet<Id>>::new();
        let view = matches!(f.result, Kind::Shared(_))
            && f.bindings[..f.parameters]
                .iter()
                .any(|b| matches!(b.ty, Kind::Mutable(_)));
        let mut returned = None;
        let mut returned_by = BTreeMap::<Id, Id>::new();
        let mut paths = BTreeMap::<Id, Vec<Id>>::new();
        let mut last = BTreeMap::new();
        let mut value_last = BTreeMap::new();
        let mut retired = BTreeMap::new();
        let mut destruction = BTreeMap::new();
        let mut displaced = BTreeMap::new();
        let mut replaced = BTreeMap::new();
        // A root without tracked members pays one whole debt.
        // For products members() proves the per-leaf account.
        let mut due = BTreeSet::new();
        for (
            id,
            Event {
                row: _,
                arm_value: _,
                action,
            },
        ) in self.events.iter().enumerate()
        {
            // Require the actual receipt on every use, including an
            // unnamed inspection. A destructor is not an extra use.
            let mut require = |slot: Slot, receipt: Id, selected: bool| -> Result<Id> {
                let root = match changes[slot].last().copied() {
                    Some((_, State::Full(k))) => k,
                    Some((_, State::Partial(k))) if selected => k,
                    _ => bail!("use of unavailable root"),
                };
                // Selected operands are checked against their own
                // position in members(). Packed printing uses the root.
                ensure!(
                    (selected && !children[slot].is_empty()) || root == receipt,
                    "wrong reaching receipt"
                );
                last.insert(root, id);
                value_last.insert(root, id);
                Ok(root)
            };
            // Keep this match exhaustive. New operations have to say
            // which installations they use, displace or produce.
            let (slot, state) = match *action {
                Enter { slot } => (slot, State::Full(id)),
                Empty { slot } => (slot, State::Empty),
                Mention {
                    source,
                    pattern: _,
                    receipt,
                    former,
                } => {
                    let slot = source.slot;
                    let ty = &f.bindings[slot].ty;
                    let actual = match changes[slot].as_slice() {
                        [.., (_, State::Full(k) | State::Partial(k))] => (Some(*k), None),
                        [.., (_, State::Full(k)), (_, State::Moved(_))] if reference(ty) => {
                            (None, Some(*k))
                        }
                        [] => bail!("undeclared mention"),
                        _ => (None, None),
                    };
                    ensure!((receipt, former) == actual, "wrong mentioned receipt");
                    if reference(ty) {
                        let k = receipt.or(former).unwrap_or(changes[slot][0].0);
                        last.insert(k, id);
                    }
                    continue;
                }
                Write {
                    target,
                    input: _,
                    rhs: _,
                } => {
                    let slot = target.slot;
                    if let Some(&(_, state @ (State::Full(value) | State::Partial(value)))) =
                        changes[slot].last()
                    {
                        // A replacement first touches the old value at
                        // its destruction, or at the store if none is
                        // due. For a partial value members() proves
                        // the exact bill, down to its last child.
                        let paid = destruction.remove(&value);
                        if f.bindings[slot].owned().sum() {
                            ensure!(
                                paid.is_some()
                                    == parts.ladders.get(&value).map_or_else(
                                        || drops(&f.bindings[slot].ty),
                                        |bill| bill.0.values().any(|row| row.retained())
                                    ),
                                "wrong sum replacement"
                            );
                        } else if let State::Full(_) = state {
                            ensure!(
                                paid.is_some() == drops(&f.bindings[slot].ty),
                                "wrong destruction at replacement"
                            );
                        } else {
                            ensure!(!f.bindings[slot].members.is_empty(), "partial scalar");
                        }
                        let at = paid.unwrap_or(id);
                        displaced.insert((at, Subject::root(slot)), value);
                        for (index, child) in children[slot].iter().enumerate() {
                            if let State::Full(k) = child.before(at)? {
                                displaced.insert((at, Subject::member(slot, index)), k);
                            }
                        }
                    }
                    (slot, State::Full(id))
                }
                WriteField {
                    target,
                    ref field,
                    input: _,
                } => {
                    let slot = target.slot;
                    let root = match changes[slot].last().copied() {
                        Some((_, State::Full(k) | State::Partial(k))) => k,
                        _ => bail!("field written without an owner"),
                    };
                    last.insert(root, id);
                    value_last.insert(root, id);
                    let addr = Subject::member(slot, field.index);
                    let at = replaced.remove(&addr).unwrap_or(id);
                    for (i, c) in children[slot].iter().enumerate() {
                        let other = &f.bindings[slot].members[i].path;
                        if field.path.iter().zip(other).all(|(x, y)| x == y) {
                            if let State::Full(k) = c.before(at)? {
                                displaced.insert((at, Subject::member(slot, i)), k);
                            }
                        }
                    }
                    displaced.insert((at, Subject::root(slot)), root);
                    let mut state = State::Full(root);
                    for c in &children[slot] {
                        if !matches!(c.before(id + 1)?, State::Full(_)) {
                            state = State::Partial(root)
                        }
                    }
                    (slot, state)
                }
                Drop {
                    value: _,
                    cause: Cause::Field { slot, index },
                } => {
                    ensure!(
                        children[slot].get(index).is_some()
                            && replaced.insert(Subject::member(slot, index), id).is_none(),
                        "invalid or repeated old field"
                    );
                    continue;
                }
                Read {
                    source,
                    receipt,
                    ref mode,
                    ref field,
                } => {
                    let root = require(source.slot, receipt, field.is_some())?;
                    if field.is_some() && reference(&f.bindings[source.slot].ty) {
                        ensure!(
                            matches!(f.bindings[source.slot].ty, Kind::Shared(_))
                                && *mode == Mode::Share,
                            "moving a field through a reference"
                        );
                    }
                    if *mode != Mode::Move {
                        continue;
                    }
                    if children[source.slot].is_empty() && drops(&f.bindings[source.slot].ty) {
                        ensure!(due.remove(&receipt), "move of a departed value");
                    }
                    (
                        source.slot,
                        if field.is_some() {
                            State::Partial(root)
                        } else {
                            State::Moved(id)
                        },
                    )
                }
                Load {
                    source,
                    receipt,
                    result: _,
                    base_end: _,
                    field: _,
                    implicit: _,
                    direct: _,
                }
                | Store {
                    target: source,
                    field: _,
                    receipt,
                    input: _,
                    rhs: _,
                }
                | DropThrough {
                    target: source,
                    field: _,
                    receipt,
                } => {
                    require(source.slot, receipt, false)?;
                    continue;
                }
                Borrow {
                    source,
                    receipt,
                    access,
                    ref field,
                } => {
                    ensure!(
                        field.is_none()
                            || (access.through == reference(&f.bindings[source.slot].ty)
                                && (access.kind == history::BorrowKind::Shared
                                    || access.through
                                    || f.bindings[source.slot].mutable)),
                        "wrong field access"
                    );
                    let owner = source.slot;
                    if owner < f.bindings.len() {
                        require(owner, receipt, field.is_some())?;
                    } else {
                        ensure!(
                            field.is_none()
                                && !access.through
                                && access.kind == BorrowKind::Shared
                                && receipt < id
                                && matches!(
                                    self.events[receipt].action,
                                    Call {
                                        result: Kind::STRING,
                                        ..
                                    }
                                ),
                            "wrong temporary owner"
                        );
                    }
                    let parent = if access.through {
                        ensure!(
                            matches!(f.bindings[owner].ty, Kind::Mutable(_)),
                            "wrong pointer"
                        );
                        let r = references
                            .get(&receipt)
                            .context("missing reborrow supplier")?;
                        match r.origin {
                            Origin::Issue(k) => {
                                if let Some(&call) = returned_by.get(&k) {
                                    returned_by.insert(id, call);
                                }
                                Some(k)
                            }
                            Origin::Result(call) => {
                                let [k] = results[&call][..] else {
                                    bail!("no single mutable input")
                                };
                                ensure!(
                                    matches!(
                                        self.events[call].action,
                                        Call {
                                            result: Kind::Mutable(_),
                                            ..
                                        }
                                    ),
                                    "shared result as mutable supplier"
                                );
                                returned_by.insert(id, call);
                                Some(k)
                            }
                            Origin::Parameter(_) => None,
                            Origin::Literal => bail!("reborrow from literal"),
                        }
                    } else {
                        None
                    };
                    let mut path = if let Some(k) = parent {
                        paths.get(&k).context("no prior parent")?.clone()
                    } else {
                        vec![]
                    };
                    path.push(id);
                    paths.insert(id, path);
                    loans.insert(
                        id,
                        Loan {
                            owner,
                            field: field.as_ref().map(|s| s.index),
                            receipt,
                            parent,
                        },
                    );
                    continue;
                }
                Inspect { slot, receipt } => {
                    ensure!(
                        references.contains_key(&receipt),
                        "inspection of non-reference"
                    );
                    require(slot, receipt, false)?;
                    continue;
                }
                Retire { slot } => {
                    ensure!(retired.insert(slot, id).is_none(), "repeated retirement");
                    continue;
                }
                Drop {
                    value,
                    cause: Cause::Replace(slot) | Cause::Exit(slot),
                } => {
                    ensure!(
                        (!children[slot].is_empty() || due.remove(&value))
                            && matches!(changes[slot].last(), Some((_,State::Full(k) | State::Partial(k))) if *k==value),
                        "wrong departing receipt"
                    );
                    if matches!(
                        action,
                        Drop {
                            cause: Cause::Replace(_),
                            ..
                        }
                    ) {
                        ensure!(
                            destruction.insert(value, id).is_none(),
                            "repeated destruction"
                        );
                    }
                    continue;
                }
                Complete { call } => {
                    ensure!(
                        id + 1 == call
                            && matches!(
                                self.events.get(call).map(|e| &e.action),
                                Some(Call { .. })
                            ),
                        "missing call"
                    );
                    continue;
                }
                Call {
                    ref args,
                    ref result,
                    ref requires,
                    ..
                } => {
                    if reference(result) {
                        // Contributing positions are checked by syntax. Distinct
                        // positions can require exactly the same set of issues.
                        let mut needs = BTreeSet::new();
                        let mut leaves = BTreeSet::new();
                        for r in requires {
                            let origin = match *args[r.position].address(self.events) {
                                Input::Constant => Origin::Literal,
                                Input::From(v) if v < id => match self.events[v].action {
                                    Borrow { .. } => {
                                        leaves.insert(v);
                                        Origin::Issue(v)
                                    }
                                    Read { receipt, .. } => {
                                        leaves.insert(v);
                                        references
                                            .get(&receipt)
                                            .context("no reference input")?
                                            .origin
                                    }
                                    Call { .. } => {
                                        leaves.extend(
                                            contributing
                                                .get(&v)
                                                .context("missing result sources")?,
                                        );
                                        Origin::Result(v)
                                    }
                                    _ => bail!("wrong reference argument"),
                                },
                                _ => bail!("no reference producer"),
                            };
                            needs.extend(heads(&results, &origin)?.iter().copied());
                        }
                        results.insert(id, needs.into_iter().collect());
                        contributing.insert(id, leaves);
                    }
                    continue;
                }
                Return {
                    input: Input::From(call),
                } if view => {
                    ensure!(call < id, "forward result");
                    let Call {
                        ref args,
                        ref requires,
                        ..
                    } = self.events[call].action
                    else {
                        bail!("missing operation on the parameter")
                    };
                    let Some(&Input::From(k)) = args.first() else {
                        bail!("missing receiver")
                    };
                    ensure!(
                        k < call
                            && id + 1 == self.events.len()
                            && requires.len() == 1
                            && requires[0].position == 0
                            && matches!(self.events[k].action, Borrow { source, access, receipt, field:None }
                                if source.slot < f.parameters && access.through && access.kind == BorrowKind::Shared
                                && matches!(self.events[receipt].action, Enter { slot } if slot == source.slot))
                            && returned.replace(k).is_none(),
                        "wrong returned view"
                    );
                    continue;
                }
                Return {
                    input: Input::From(k),
                } if matches!(f.result, Kind::Mutable(_)) => {
                    ensure!(
                        k < id
                            && matches!(self.events[k].action,Borrow{source,access,..}
                        if source.slot<f.parameters && access.through && access.kind==BorrowKind::Mutable)
                            && returned.replace(k).is_none(),
                        "wrong returned reborrow"
                    );
                    continue;
                }
                Compute {
                    site: _,
                    operator: _,
                    kind: _,
                    args: _,
                    result: _,
                }
                | Build {
                    site: _,
                    shape: _,
                    fields: _,
                    result: _,
                }
                | Save {
                    choice: _,
                    input: _,
                    result: _,
                }
                | Unused { value: _ }
                | Return { input: _ }
                | Drop {
                    value: _,
                    cause:
                        Cause::Discard
                        | Cause::Test {
                            turn: _,
                            completed: _,
                        },
                } => continue,
            };
            if state == State::Full(id) && reference(&f.bindings[slot].ty) {
                ensure!(
                    f.bindings[slot].mutable
                        || changes[slot].iter().all(|&(_, s)| s == State::Empty),
                    "replacing a fixed pointer"
                );
                let origin = match *action {
                    Enter { .. } => Origin::Parameter(slot),
                    Write {
                        input: Input::Constant,
                        ..
                    } if f.bindings[slot].ty == Kind::STR => Origin::Literal,
                    Write {
                        input: Input::From(k),
                        ..
                    } if k < id => match self.events[k].action {
                        Borrow { .. } => Origin::Issue(k),
                        Call { .. } if results.contains_key(&k) => Origin::Result(k),
                        Read { receipt, .. } => {
                            references
                                .get(&receipt)
                                .context("missing reference source")?
                                .origin
                        }
                        _ => bail!("not a pointer supplier"),
                    },
                    _ => bail!("missing pointer supplier"),
                };
                references.insert(
                    id,
                    Reference {
                        slot,
                        origin,
                        lost: None,
                        conflicts: Vec::new(),
                        ancestor: None,
                    },
                );
            }
            if children[slot].is_empty() && state == State::Full(id) && drops(&f.bindings[slot].ty)
            {
                ensure!(
                    !matches!(changes[slot].last(),Some((_,State::Full(k))) if due.contains(k)),
                    "missing named destruction"
                );
                due.insert(id);
            }
            changes[slot].push((id, state));
        }
        ensure!(due.is_empty(), "missing named destruction");
        ensure!(
            returned.is_some() == (matches!(f.result, Kind::Mutable(_)) || view),
            "missing final reborrow"
        );
        ensure!(
            destruction.is_empty() && replaced.is_empty(),
            "destruction without replacement"
        );
        let exit = changes
            .iter()
            .map(|v| v.last().map_or(State::Empty, |p| p.1))
            .collect();
        Ok(Sources {
            references,
            results,
            contributing,
            returned,
            returned_by,
            loans,
            paths,
            value_last,
            last,
            changes,
            exit,
            displaced,
            retired,
        })
    }

    // Date the explanations independently of the intervals below.
    // Follow actual deliveries backwards. A call first needs *all*
    // its reference arguments until completion. A later use of the
    // result extends only the inputs selected by the declaration.
    // Reverse evaluation order reaches an enclosing call before its
    // operands, and a pointer's users before its installation.
    pub(super) fn through_use(
        &self,
        s: &Sources,
        arguments: &BTreeMap<Id, Waiting>,
        later: &family::Later,
    ) -> Result<BTreeMap<Holder, family::When>> {
        let mut dates = BTreeMap::new();
        let mut need = vec![None; self.events.len()];
        let extend =
            |d: &mut Option<family::When>, end| *d = Some(d.map_or(end, |old| old.max(end)));
        for (&id, r) in &s.references {
            let at = operation(s.last.get(&id).copied().unwrap_or(id));
            ensure!(r.slot < self.f.bindings.len(), "unnamed pointer receipt");
            need[id] = Some(later.get(&id).map_or(at, |edge| edge.at.max(at)));
        }
        for (i, e) in self.events.iter().enumerate().rev() {
            let date = need[i];
            if let Some(r) = s.references.get(&i) {
                let end = date.context("undated reference")?;
                dates.insert(
                    Holder::Named {
                        slot: r.slot,
                        receipt: i,
                    },
                    end,
                );
            }
            match &e.action {
                Write {
                    input: Input::From(k),
                    ..
                } if s.references.contains_key(&i) => {
                    extend(&mut need[*k], date.context("missing reference delivery")?);
                }
                Write {
                    input: Input::From(k),
                    ..
                } if s.results.contains_key(k) => {
                    let end = operation(i);
                    dates.insert(Holder::Element { call: *k }, end);
                    extend(&mut need[*k], end);
                }
                Call { args, requires, .. } => {
                    for (position, a) in args.iter().enumerate() {
                        let Input::From(k) = *a.address(self.events) else {
                            continue;
                        };
                        let Some(w) = arguments.get(&k) else { continue };
                        ensure!(w.call == i, "operand owed to another call");
                        let mut end = operation(i - 1);
                        if requires.iter().any(|r| r.position == position) {
                            if let Some(use_at) = date {
                                end = end.max(use_at);
                            }
                        }
                        dates.insert(
                            Holder::Argument {
                                operand: k,
                                call: i,
                            },
                            end,
                        );
                        extend(&mut need[k], end);
                    }
                }
                Read { receipt, .. } | Borrow { receipt, .. }
                    if s.references.contains_key(receipt) =>
                {
                    if let Some(end) = date {
                        extend(&mut need[*receipt], end);
                    }
                }
                _ => {}
            }
        }
        Ok(dates)
    }
}

// Every named drop and every retirement is in the consecutive
// suffix of a close. Read that suffix backwards, in declaration
// order. The same brace can end several loans and kill their bases.
impl Basis<'_> {
    pub(super) fn departures(
        &self,
        closes: &[Close],
        exit: &[State],
        parts: &history::Parts,
    ) -> Result<Vec<Option<Id>>> {
        let mut destruction = vec![None; exit.len()];
        let mut charged = 0;
        for c in closes {
            let mut next = c.cut;
            if c.outer {
                for slot in 0..self.f.parameters {
                    let b = &self.f.bindings[slot];
                    if !self.f.result.is_reference()
                        && b.mutable
                        && matches!(b.ty, Kind::Mutable(_))
                    {
                        next = next.checked_sub(1).context("missing input boundary")?;
                        ensure!(
                            self.events[next].action == Retire { slot }
                                && self.events[next].row == c.block.last
                                && self.positions[next] == c.block.end - usize::from(!c.arm),
                            "wrong return boundary"
                        );
                        charged += 1;
                    }
                }
            }
            for &slot in &c.slots {
                let b = &self.f.bindings[slot];
                let action = match exit[slot] {
                    State::Partial(value) | State::Full(value) if b.owned().sum() => {
                        if !parts.ladders.get(&value).map_or_else(
                            || drops(&b.ty),
                            |bill| bill.0.values().any(|row| row.retained()),
                        ) {
                            continue;
                        }
                        Drop {
                            value,
                            cause: Cause::Exit(slot),
                        }
                    }
                    State::Partial(value)
                        if parts
                            .exit
                            .get(&slot)
                            .context("no account for partial value")?
                            .iter()
                            .enumerate()
                            .any(|(i, s)| {
                                matches!(s, State::Full(_))
                                    && b.members.leaf(i)
                                    && b.members[i].drops()
                            }) =>
                    {
                        Drop {
                            value,
                            cause: Cause::Exit(slot),
                        }
                    }
                    State::Full(value) if drops(&b.ty) => Drop {
                        value,
                        cause: Cause::Exit(slot),
                    },
                    _ if slot >= self.f.parameters && matches!(b.ty, Kind::Mutable(_)) => {
                        Retire { slot }
                    }
                    _ => continue,
                };
                next = next.checked_sub(1).context("missing operation at close")?;
                let e = &self.events[next];
                ensure!(
                    e.action == action
                        && e.row == c.block.last
                        && self.positions[next] == c.block.end - usize::from(!c.arm),
                    "wrong operation or order at close"
                );
                if matches!(action, Drop { .. }) {
                    destruction[slot] = Some(next);
                }
                charged += 1;
            }
        }
        let observed = self
            .events
            .iter()
            .filter(|e| {
                matches!(
                    e.action,
                    Drop {
                        cause: Cause::Exit(_),
                        ..
                    } | Retire { .. }
                )
            })
            .count();
        ensure!(observed == charged, "extra operation at close");
        Ok(destruction)
    }
}
