//! A receipt names one installation. Derive its supplier from
//! that installation, then find the interval for which each holder
//! actually requires each link. Additional lifetime inclusions and
//! intervals through a join are checked in coverage.
use super::*;
use family::operation;
use history::Action::*;

pub(super) struct Sources {
    pub references: BTreeMap<Id, Reference>,
    pub results: history::Results,
    pub contributing: BTreeMap<Id, BTreeSet<Id>>,
    pub returned: BTreeSet<Id>,
    pub returned_by: BTreeMap<Id, Id>,
    pub loans: BTreeMap<Id, Loan>,
    pub paths: BTreeMap<Id, Vec<Id>>,
    /// Last use that actually needs the value. The region can
    /// have a strictly later last use at a PlaceMention.
    pub value_last: BTreeMap<Id, Id>,
    pub last: BTreeMap<Id, Id>,
    pub changes: Vec<Vec<(Id, State)>>,
    pub exit: Vec<State>,
    pub retired: BTreeMap<Slot, Id>,
}

// Immediate issues are indexed by the producing call. Only a
// result with a checked application can be a source of issues.
pub(super) fn heads<'a>(results: &'a history::Results, origin: &'a Origin) -> Result<&'a [Id]> {
    Ok(match origin {
        Origin::Issue(i) => std::slice::from_ref(i),
        Origin::Result(k) => results.get(k).context("unknown result")?,
        Origin::Literal | Origin::Parameter(_) | Origin::Element(_) => &[],
    })
}

impl Sources {
    pub(super) fn obligations(&self, r: &Reference) -> BTreeSet<Id> {
        let heads: &[Id] = match &r.origin {
            Origin::Literal | Origin::Parameter(_) | Origin::Element(_) => &[],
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
    pub through: BTreeMap<(Id, Holder), family::When>,
    pub ends: Vec<LoanEnd>,
    pub keepers: Vec<Need>,
}

impl Basis<'_> {
    // Every intervening end has a separate obligation at the
    // format expression. No other event can separate the two.
    pub(super) fn completion(&self, id: Id) -> Option<Id> {
        let at = self
            .events
            .get(..id)?
            .iter()
            .rposition(|e| !matches!(e.action, EndTemporary { .. }))?;
        matches!(self.events[at].action,Complete{call} if call==id).then_some(at)
    }

    // Lend and Save forward a value produced by an earlier
    // event. The private input begins at that production.
    pub(super) fn operand_start(&self, id: Id) -> Id {
        let id = match self.events[id].action {
            Lend { value, .. } => value,
            _ => id,
        };
        let producer = match self.events[id].action {
            Save {
                input: Input::From(value),
                ..
            } => value,
            _ => id,
        };
        // The first instruction of an indexed reference operand
        // is the production of the private address.
        let producer = elements::operand(&self.events[producer].action).unwrap_or(producer);
        self.completion(producer).unwrap_or(producer)
    }

    pub(super) fn sources(&self) -> Result<Sources> {
        let f = self.f;
        let mut changes = vec![Vec::<(Id, State)>::new(); f.bindings.len()];
        let mut references = BTreeMap::<Id, Reference>::new();
        let mut loans = BTreeMap::new();
        let mut results = history::Results::new();
        let mut contributing = BTreeMap::<Id, BTreeSet<Id>>::new();
        let mut returned = BTreeSet::new();
        let mut returned_by = BTreeMap::<Id, Id>::new();
        let mut paths = BTreeMap::<Id, Vec<Id>>::new();
        let mut last = BTreeMap::new();
        let mut value_last = BTreeMap::new();
        let mut retired = BTreeMap::new();
        // Every named receipt with drop glue must leave exactly
        // once, by a move or by one of the two named destructions.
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
            let mut require = |slot: Slot, receipt: Id| -> Result<()> {
                ensure!(
                    matches!(changes.get(slot).and_then(|all| all.last()), Some((_,State::Full(k))) if *k == receipt),
                    "wrong reaching receipt"
                );
                last.insert(receipt, id);
                value_last.insert(receipt, id);
                Ok(())
            };
            // Keep this match exhaustive. New operations have to say
            // which installations they use, displace or produce.
            let (slot, state) = match *action {
                Enter { slot } => (slot, State::Full(id)),
                Empty { slot } => (slot, State::Empty),
                Write {
                    target,
                    input: _,
                    rhs: _,
                } => (target.slot, State::Full(id)),
                Mention {
                    source,
                    pattern: _,
                    receipt,
                    former,
                } => {
                    let slot = source.slot;
                    let ty = &f.bindings[slot].ty;
                    let actual = match changes[slot].as_slice() {
                        [.., (_, State::Full(k))] => (Some(*k), None),
                        [.., (_, State::Full(k)), (_, State::Moved(_))] if reference(ty) => {
                            (None, Some(*k))
                        }
                        [] => bail!("undeclared mention"),
                        _ => (None, None),
                    };
                    ensure!((receipt, former) == actual, "wrong mentioned receipt");
                    if ty.has_lifetimes() {
                        let k = receipt.or(former).unwrap_or(changes[slot][0].0);
                        last.insert(k, id);
                    }
                    continue;
                }
                Read {
                    source,
                    receipt,
                    ref mode,
                } => {
                    require(source.slot, receipt)?;
                    if *mode != Mode::Move {
                        continue;
                    }
                    if drops(&f.bindings[source.slot].ty) {
                        ensure!(due.remove(&receipt), "move of a departed value");
                    }
                    (source.slot, State::Moved(id))
                }
                Load {
                    source,
                    receipt,
                    result: _,
                    base_end: _,
                    index: _,
                    implicit: _,
                    direct: _,
                }
                | Store {
                    target: source,
                    receipt,
                    input: _,
                    rhs: _,
                }
                | DropThrough {
                    target: source,
                    receipt,
                } => {
                    require(source.slot, receipt)?;
                    continue;
                }
                Borrow {
                    source,
                    receipt,
                    access,
                } => {
                    let owner = source.slot;
                    require(owner, receipt)?;
                    let parents = if access.through {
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
                                vec![k]
                            }
                            Origin::Result(call) => {
                                let inputs = &results[&call];
                                ensure!(!inputs.is_empty(), "no mutable inputs");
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
                                inputs.clone()
                            }
                            Origin::Parameter(_) => vec![],
                            Origin::Literal | Origin::Element(_) => bail!("no mutable supplier"),
                        }
                    } else {
                        vec![]
                    };
                    let mut path = Vec::new();
                    for k in &parents {
                        path.extend_from_slice(paths.get(k).context("no prior parent")?);
                    }
                    path.push(id);
                    paths.insert(id, path);
                    loans.insert(
                        id,
                        Loan {
                            owner,
                            receipt,
                            parents,
                        },
                    );
                    continue;
                }
                Inspect { slot, receipt } => {
                    ensure!(
                        f.bindings[slot].ty.has_lifetimes(),
                        "inspection without lifetimes"
                    );
                    require(slot, receipt)?;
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
                        due.remove(&value)
                            && matches!(changes[slot].last(), Some((_,State::Full(k))) if *k==value),
                        "wrong departing receipt"
                    );
                    continue;
                }
                Complete { call } => {
                    ensure!(
                        self.completion(call) == Some(id)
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
                    ref format,
                    ..
                } => {
                    if format.is_none() {
                        for arg in args {
                            let Input::From(v) = *arg.address(self.events) else {
                                continue;
                            };
                            ensure!(v < id, "late argument");
                            let Lend { value, access, .. } = self.events[v].action else {
                                continue;
                            };
                            ensure!(!access.through && value < v, "not a fresh loan");
                            if super::super::whole(super::super::temporary_type(
                                f,
                                self.events,
                                value,
                            )?) {
                                ensure!(
                                    loans
                                        .insert(v, Loan::temporary(f.bindings.len(), value))
                                        .is_none(),
                                    "duplicate input"
                                );
                                paths.insert(v, vec![v]);
                            }
                        }
                    }
                    if reference(result) {
                        // Contributing positions are checked by syntax. Distinct
                        // positions can require exactly the same set of issues.
                        let mut needs = BTreeSet::new();
                        let mut leaves = BTreeSet::new();
                        for r in history::RequiredInput::direct(requires) {
                            let origin = match *args[r.position].address(self.events) {
                                Input::Constant => Origin::Literal,
                                Input::From(v) if v < id => match self.events[v].action {
                                    Lend { .. } => {
                                        leaves.insert(v);
                                        if loans.contains_key(&v) {
                                            Origin::Issue(v)
                                        } else {
                                            Origin::Literal
                                        }
                                    }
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
                                    Compute { .. } => {
                                        let (call, _) = elements::copy(self.f, self.events, v)?
                                            .context("missing projected input")?;
                                        Origin::Element(call)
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
                    input: Input::From(v),
                } if reference(&f.result) => {
                    ensure!(v < id, "forward result");
                    let origin = match self.events[v].action {
                        Borrow { .. } => Origin::Issue(v),
                        Read { receipt, .. } => {
                            references
                                .get(&receipt)
                                .context("no returned receipt")?
                                .origin
                        }
                        Call { .. } => Origin::Result(v),
                        Compute { .. } => Origin::Element(
                            elements::copy(f, self.events, v)?
                                .context("no returned element")?
                                .0,
                        ),
                        _ => bail!("wrong origin at return"),
                    };
                    for &head in heads(&results, &origin)? {
                        ensure!(head <= v, "forward loan at return");
                        for &issue in paths.get(&head).context("missing return chain")? {
                            let Borrow {
                                source,
                                access,
                                receipt,
                            } = self.events[issue].action
                            else {
                                bail!("missing loan at return");
                            };
                            ensure!(access.through, "returning a local address");
                            if loans[&issue].parents.is_empty() {
                                ensure!(references.get(&receipt).is_some_and(|r|
                                    r.slot == source.slot && matches!(r.origin, Origin::Parameter(n) if n < f.parameters)),
                                    "no input supplying returned borrow");
                            }
                            if origin == Origin::Issue(issue)
                                && matches!(f.result, Kind::Mutable(_))
                            {
                                ensure!(
                                    access.kind != BorrowKind::Shared,
                                    "wrong return permission"
                                );
                            }
                            returned.insert(issue);
                        }
                    }
                    continue;
                }
                Compute { .. } if elements::reference(&self.events[id].action) => {
                    ensure!(
                        elements::copy(self.f, self.events, id)?.is_some(),
                        "not a stored reference"
                    );
                    contributing.insert(id, BTreeSet::new());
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
                | Lend { .. }
                | PrepareList { .. }
                | InspectResult { .. }
                | EndTemporary { .. }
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
                    } if f.bindings[slot].ty.literal_address() => Origin::Literal,
                    Write {
                        input: Input::From(k),
                        ..
                    } if k < id => match self.events[k].action {
                        Borrow { .. } => Origin::Issue(k),
                        Call { .. } if results.contains_key(&k) => {
                            if elements::copy(self.f, self.events, id)?.is_some() {
                                Origin::Element(k)
                            } else {
                                Origin::Result(k)
                            }
                        }
                        Read { receipt, .. } => {
                            references
                                .get(&receipt)
                                .context("missing reference source")?
                                .origin
                        }
                        Compute { .. } => {
                            let (call, _) = elements::copy(self.f, self.events, k)?
                                .context("missing element supplier")?;
                            Origin::Element(call)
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
            if state == State::Full(id) && drops(&f.bindings[slot].ty) {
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
            !returned.is_empty() || !matches!(f.result, Kind::Mutable(_)),
            "missing final reborrow"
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
            retired,
        })
    }

    // Date the explanations independently of the intervals below.
    // Follow actual deliveries backwards. A call first needs *all*
    // its reference arguments until completion. A later use of the
    // result extends only the inputs selected by the declaration.
    // Reverse evaluation order reaches an enclosing call before its
    // operands, and a pointer's users before its installation.
    pub(super) fn descendant_uses(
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
            if let Some((k, _)) = elements::copy(self.f, self.events, i)? {
                let end = operation(i);
                dates.insert(Holder::Element { call: k }, end);
                extend(&mut need[k], end);
            }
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
                } if s.references.contains_key(&i)
                    && elements::copy(self.f, self.events, i)?.is_none() =>
                {
                    extend(&mut need[*k], date.context("missing reference delivery")?);
                }
                Call { args, requires, .. } => {
                    for (position, a) in args.iter().enumerate() {
                        let Input::From(k) = *a.address(self.events) else {
                            continue;
                        };
                        let Some(w) = arguments.get(&k) else { continue };
                        ensure!(w.call == i, "operand owed to another call");
                        let mut end = operation(self.completion(i).context("undated operand")?);
                        if history::RequiredInput::direct(requires).any(|r| r.position == position)
                        {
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
    pub(super) fn departures(&self, closes: &[Close], exit: &[State]) -> Result<Vec<Option<Id>>> {
        let mut destruction = vec![None; exit.len()];
        let mut charged = 0;
        for c in closes {
            let mut next = c.cut;
            if c.outer {
                for slot in 0..self.f.parameters {
                    let b = &self.f.bindings[slot];
                    if b.mutable && reference(&b.ty) {
                        next = next.checked_sub(1).context("missing input boundary")?;
                        ensure!(
                            self.events[next].action == Retire { slot }
                                && self.events[next].row == c.block.last
                                && self.positions[next] == c.block.end - 1,
                            "wrong return boundary"
                        );
                        charged += 1;
                    }
                }
            }
            // In reverse order the delivery from an adjusted body
            // follows all parameters and precedes the local deaths.
            for (index, &slot) in c.slots.iter().enumerate() {
                if c.outer && index == self.f.parameters && self.f.body.outgoing.is_some() {
                    next = next.checked_sub(1).context("missing adjusted delivery")?;
                    ensure!(
                        matches!(self.events[next].action, Return { .. })
                            && self.positions[next] == c.block.end - 1,
                        "wrong final adjustment"
                    );
                }
                let b = &self.f.bindings[slot];
                let action = match exit[slot] {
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
                        && self.positions[next] == c.block.end - 1,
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
