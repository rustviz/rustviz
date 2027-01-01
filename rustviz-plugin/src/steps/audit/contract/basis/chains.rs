//! A receipt names one installation. Derive its supplier from
//! that installation, then find the interval for which each holder
//! requires each link. Taking the last endpoint gives a loan end.
//! The intervals containing a break give all its keepers.
use super::*;
use family::operation;
use history::Action::*;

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
    pub retired: BTreeMap<Slot, Id>,
}

// Immediate issues are indexed by the producing call. Only a
// result with a checked application can be a source of issues.
fn heads<'a>(results: &'a history::Results, origin: &'a Origin) -> Result<&'a [Id]> {
    Ok(match origin {
        Origin::Issue(i) => std::slice::from_ref(i),
        Origin::Result(k) => results.get(k).context("unknown result")?,
        Origin::Literal | Origin::Parameter(_) => &[],
    })
}

impl Sources {
    pub(super) fn required<'a>(
        &'a self,
        origin: &'a Origin,
    ) -> Result<impl Iterator<Item = Id> + 'a> {
        Ok(heads(&self.results, origin)?
            .iter()
            .flat_map(|k| self.paths[k].iter().copied()))
    }
}

pub(super) struct Need {
    pub demand: Demand,
    pub from: Id,
    pub until: family::When,
}

pub(super) struct Coverage {
    pub arguments: BTreeMap<Id, Waiting>,
    pub held: Held,
    pub ends: Vec<LoanEnd>,
    pub keepers: Vec<Need>,
    pub products: intervals::Products,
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

    pub(super) fn sources(&self) -> Result<Sources> {
        let f = self.f;
        let mut changes = vec![Vec::<(Id, State)>::new(); f.bindings.len()];
        let mut references = BTreeMap::<Id, Reference>::new();
        let mut loans = BTreeMap::new();
        let mut results = history::Results::new();
        let mut contributing = BTreeMap::<Id, BTreeSet<Id>>::new();
        let mut returned = None;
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
                    matches!(changes[slot].last(), Some((_,State::Full(k))) if *k == receipt),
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
                Write { target, input: _ } => (target.slot, State::Full(id)),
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
                    if let Some(k) = receipt.or(former).filter(|_| reference(ty)) {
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
                    implicit: _,
                    direct: _,
                }
                | Store {
                    target: source,
                    receipt,
                    input: _,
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
                    if owner < f.bindings.len() {
                        require(owner, receipt)?;
                    } else {
                        ensure!(
                            !access.through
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
                            receipt,
                            parent,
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
                    ..
                } => {
                    if reference(result) {
                        // Contributing positions are checked by syntax. Distinct
                        // positions can require exactly the same set of issues.
                        let mut needs = BTreeSet::new();
                        let mut leaves = BTreeSet::new();
                        for r in requires {
                            let origin = match args[r.position] {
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
                | Lend { .. }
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
                    changes[slot].iter().all(|&(_, s)| s == State::Empty),
                    "second pointer installation"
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
            returned.is_some() == matches!(f.result, Kind::Mutable(_)),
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
                        let Input::From(k) = *a else { continue };
                        let Some(w) = arguments.get(&k) else { continue };
                        ensure!(w.call == i, "operand owed to another call");
                        let mut end = operation(self.completion(i).context("undated operand")?);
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

    pub(super) fn coverage(
        &self,
        s: &Sources,
        turns: &[history::Turn],
        later: &family::Later,
        positions: BTreeMap<Id, history::Held>,
        hits: &conflicts::Hits,
        closes: &[Close],
    ) -> Result<Coverage> {
        let mut held = Held::new();
        let mut arguments = BTreeMap::new();
        let mut keepers = Vec::new();
        let mut final_use = BTreeMap::new();
        let mut owe = |issue, by, from, until| {
            keepers.push(Need {
                demand: Demand { issue, by },
                from,
                until,
            });
            let end = final_use.entry(issue).or_insert((until, by));
            // At the same call take the last contributing operand.
            *end = (*end).max((until, by));
        };
        for (&receipt, r) in &s.references {
            let by = Holder::Named {
                slot: r.slot,
                receipt,
            };
            // Even without an inspection, assigning the pointer to
            // the slot requires it up to that installation.
            let actual = operation(s.last.get(&receipt).copied().unwrap_or(receipt));
            let last = later
                .get(&receipt)
                .map_or(actual, |edge| edge.at.max(actual));
            for issue in s.required(&r.origin)? {
                owe(issue, by, receipt, last);
            }
        }
        for (call, e) in self.events.iter().enumerate() {
            if let Write {
                target,
                input: Input::From(k),
            } = e.action
            {
                if !reference(&self.f.bindings[target.slot].ty) {
                    if let Some(required) = s.results.get(&k) {
                        ensure!(
                            k + 1 == call
                                && target.token == self.f.bindings[target.slot].token
                                && matches!((&self.events[k].action,&self.f.bindings[target.slot].ty),
                            (Call{result:Kind::Shared(inner),..},Kind::Value(t)) if inner==t),
                            "wrong element delivery"
                        );
                        for &head in required {
                            for &issue in &s.paths[&head] {
                                owe(issue, Holder::Element { call: k }, k, operation(call));
                            }
                        }
                    }
                }
            }
            let Call {
                args,
                format,
                views,
                ..
            } = &e.action
            else {
                continue;
            };
            for (position, arg) in args.iter().enumerate() {
                let Input::From(operand) = *arg else { continue };
                ensure!(operand < call, "argument position");
                let (token, issues) = match self.events[operand].action {
                    Borrow {
                        source, receipt, ..
                    } => {
                        let mut issues = vec![operand];
                        // Formatting reads the value behind the saved
                        // address. The address itself is another issue.
                        if format.is_some()
                            || matches!(views.get(&position), Some(history::View::Pointer))
                        {
                            if let Some(r) = s.references.get(&receipt) {
                                issues.extend_from_slice(heads(&s.results, &r.origin)?);
                            }
                        }
                        (source.token, issues)
                    }
                    Read {
                        source, receipt, ..
                    } => {
                        let Some(r) = s.references.get(&receipt) else {
                            continue;
                        };
                        (source.token, heads(&s.results, &r.origin)?.to_vec())
                    }
                    Call { path, .. } if s.results.contains_key(&operand) => {
                        (path, s.results[&operand].clone())
                    }
                    _ => continue,
                };
                if issues.is_empty() {
                    continue;
                }
                let after = self.completion(call).context("missing completion")?;
                ensure!(
                    operand < after
                        && matches!(self.events[after].action, Complete{call:k} if k==call),
                    "missing call completion"
                );
                ensure!(
                    !turns.iter().any(|t| operand < t.start && t.start <= after),
                    "address held across a choice"
                );
                let by = Holder::Argument { operand, call };
                for &head in &issues {
                    for &k in &s.paths[&head] {
                        owe(k, by, operand, operation(after));
                        held.entry((call, k)).or_default().push((operand, token));
                    }
                }
                ensure!(
                    arguments
                        .insert(operand, Waiting { issues, call })
                        .is_none(),
                    "repeated argument"
                );
            }
        }
        let products = self.intervals(
            s,
            later,
            positions,
            hits,
            &mut final_use,
            &mut keepers,
            &mut held,
            closes,
        )?;
        ensure!(
            final_use
                .keys()
                .eq(s.loans.keys().filter(|&&k| Some(k) != s.returned)),
            "missing final demand"
        );
        // A retirement cuts just the restriction on that pointer.
        // Earlier links can still be needed after it leaves scope.
        let mut ends = Vec::new();
        let mut entries = family::entries(later)?;
        for (issue, (when, by)) in final_use {
            let slot = s.loans[&issue].owner;
            let end = if let Some(&at) = s.retired.get(&slot).filter(|&&at| operation(at) < when) {
                let last = if when.1 == usize::MAX {
                    history::Requirement::Use(when.0)
                } else {
                    let Holder::Named { receipt, .. } = by else {
                        bail!("unnamed demand at dispatch")
                    };
                    history::Requirement::Entrance {
                        turn: later[&receipt].turn,
                    }
                };
                LoanEnd::used(issue, at, Holder::Storage { slot, last })
            } else if when.1 == usize::MAX {
                LoanEnd::used(issue, when.0, by)
            } else {
                let Holder::Named { receipt, .. } = by else {
                    bail!("unnamed end at dispatch")
                };
                let turn = later[&receipt].turn;
                let departed = entries
                    .remove(&(issue, turn))
                    .context("entry without readers")?;
                LoanEnd {
                    issue,
                    point: history::End::Entry { turn, departed },
                }
            };
            ends.push(end);
        }
        ends.sort_by_key(|e| (e.at(turns), e.issue));
        keepers.sort_by_key(|n| (n.demand.by, n.demand.issue));
        keepers.dedup_by_key(|n| n.demand);
        Ok(Coverage {
            arguments,
            held,
            ends,
            keepers,
            products,
        })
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
            for &slot in &c.slots {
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
