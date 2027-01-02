//! Recover named values from their actual definitions. A pointer can
//! name one particular call even if no local loan reaches the result.
use super::*;
use crate::steps::{
    history::{Action, Demand, Holder, LoanEnd},
    replay::{Instructions, Source},
};

mod lifetimes;
pub(in crate::steps::audit) use lifetimes::Continuations;
use lifetimes::Obligations;

// The value of a reserved operand may have been saved before the
// receiving call. The interval starts with this use of the operand,
// independently of earlier uses of the same named pointer.
struct Holding {
    start: Id,
    end: Id,
    departure: Option<usize>,
    by: Holder,
    issues: Vec<Id>,
}

impl Holding {
    fn until(&self, h: &History) -> (Id, usize) {
        match self.departure {
            None => (self.end, usize::MAX),
            Some(i) => (h.turns[i].start, h.turns[i].fork.test.end),
        }
    }
}

// A public reborrow depends on the earlier value of the single
// mutable pointer it dereferences. Read the receipt at the issue,
// checking descent independently of the stored parent links.
pub(super) fn chain(h: &History, heads: &[Id]) -> Result<Vec<Id>> {
    let mut all = vec![];
    let mut todo = heads.iter().copied().rev().collect::<Vec<_>>();
    while let Some(k) = todo.pop() {
        let loan = h.shared.loans.get(&k).context("missing ancestor")?;
        all.push(k);
        if let Lend { value, access, .. } = h.events[k].action {
            ensure!(
                !access.through && value == loan.receipt && value < k && loan.parents.is_empty(),
                "wrong fresh root"
            );
            continue;
        }
        let Borrow {
            access,
            receipt,
            source,
        } = h.events[k].action
        else {
            bail!("missing issue")
        };
        let previous = if access.through {
            let r = h.shared.references.get(&receipt).context("missing base")?;
            ensure!(receipt < k && r.slot == source.slot, "wrong pointer base");
            match r.origin {
                Origin::Parameter(_) => vec![],
                Origin::Issue(i) if i < receipt => vec![i],
                Origin::Result(call) if call < receipt => {
                    let inputs = issues(h, &r.origin)?;
                    ensure!(
                        !inputs.is_empty()
                            && inputs.iter().all(|&i| i < call)
                            && matches!(
                                &h.events[call].action,
                                Call {
                                    result: Kind::Mutable(_),
                                    ..
                                }
                            ),
                        "missing mutable result"
                    );
                    inputs.to_vec()
                }
                _ => bail!("not an earlier mutable pointer"),
            }
        } else {
            vec![]
        };
        ensure!(loan.parents == previous, "wrong parents of a reborrow");
        todo.extend(previous);
    }
    Ok(all)
}

#[derive(Clone, Copy)]
struct Value {
    // Private receiver loans cannot be installed in a name.
    origin: Option<Origin>,
    // For an anonymous pointer this is the public operation that
    // supplied it. Copies from a name start a new operand.
    operand: Option<Id>,
    // Whether this operand passed through String's Deref since
    // its public source. A new read of a name starts afresh.
    slice: bool,
    name: Option<(Slot, Id)>,
}

fn event(proof: &Proof, date: usize, test: impl Fn(&Action) -> bool) -> Result<Id> {
    let points = &proof.loans.instructions.points;
    let start = points.partition_point(|&n| n < date);
    let mut matches = (start..points.partition_point(|&n| n <= date))
        .filter(|&i| test(&proof.observed.events[i].action));
    let one = matches.next().context("missing reference operation")?;
    ensure!(matches.next().is_none(), "ambiguous reference operation");
    Ok(one)
}

// Several uses can be paid by one instruction, e.g. a dereference
// on each side of a copy. Read it from the last effect backwards.
// A direct copy is the installation itself. On a selected arm
// the read and the eventual delivery can share an instruction.
// Only the read consumes the private address.
fn element_read(proof: &Proof, date: usize, slot: Option<Slot>, call: Id) -> Result<Id> {
    let read = event(proof, date, |a| {
        matches!(a, Write {target, input: Input::From(k), ..}
                    if Some(target.slot) == slot && *k == call)
            || elements::operand(a) == Some(call)
    })?;
    ensure!(call < read, "element read before its address");
    Ok(read)
}

fn last_use(proof: &Proof, date: usize, slot: Slot, receipt: Id) -> Result<Id> {
    let points = &proof.loans.instructions.points;
    let first = points.partition_point(|&n| n < date);
    let next = points.partition_point(|&n| n <= date);
    (first..next)
        .rev()
        .find(|&i| match proof.observed.events[i].action {
            Read {
                source, receipt: k, ..
            }
            | Load {
                source, receipt: k, ..
            }
            | Borrow {
                source, receipt: k, ..
            }
            | Mention {
                source,
                receipt: Some(k),
                ..
            }
            | Mention {
                source,
                former: Some(k),
                ..
            }
            | Store {
                target: source,
                receipt: k,
                ..
            }
            | DropThrough {
                target: source,
                receipt: k,
            } => source.slot == slot && k == receipt,
            Inspect {
                slot: s,
                receipt: k,
            } => s == slot && k == receipt,
            _ => false,
        })
        .context("missing last pointer use")
}

// A completed call supplies its result right at the end of the
// saved operands' demand, even if the Write is a later instruction.
fn available(h: &History, k: Id) -> Id {
    let k = match h.events[k].action {
        Save {
            input: Input::From(i),
            ..
        } => i,
        _ => k,
    };
    let k = elements::operand(&h.events[k].action).unwrap_or(k);
    if k > 0 && matches!(h.events[k-1].action,Complete{call} if call==k) {
        k - 1
    } else {
        k
    }
}

fn empty_names(
    proof: &Proof,
    future: &Continuations,
    required: &Obligations,
    held: &mut Vec<Holding>,
) -> Result<()> {
    let h = &proof.observed;
    let d = &proof.loans.instructions;
    for (start, e) in h.events.iter().enumerate() {
        let Empty { slot } = e.action else { continue };
        let Some(&local) = d.named.get(&slot) else {
            continue;
        };
        let defined = d
            .pointers
            .iter()
            .find(|p| p.local == local)
            .map(|p| p.defined);
        let date = d
            .uses
            .get(&local)
            .into_iter()
            .flatten()
            .rev()
            .find(|&&date| defined.is_none_or(|end| date < end));
        let end = if let Some(&date) = date {
            let k = event(
                proof,
                date,
                |a| matches!(a,Mention{source,receipt:None,former:None,..} if source.slot==slot),
            )?;
            ensure!(start < k, "early use of an empty name");
            k
        } else {
            start
        };
        let departure = future.departure(proof, local, end, defined);
        if end > start || departure.is_some() {
            held.push(Holding {
                start,
                end,
                departure,
                by: Holder::Lifetime {
                    slot,
                    receipt: None,
                    argument: None,
                },
                issues: required.for_slot(slot).collect(),
            });
        }
    }
    Ok(())
}

// Attribute each compiler use to the latest strictly earlier
// installation. In p = p that puts the read on the old receipt.
// A mention before any installation belongs to the empty binding.
fn periods(d: &Instructions) -> Result<Vec<Option<usize>>> {
    let mut by_local = BTreeMap::<_, Vec<_>>::new();
    let mut last = vec![None; d.pointers.len()];
    let mut next = vec![None; d.pointers.len()];
    for (n, p) in d.pointers.iter().enumerate() {
        let dates = by_local.entry(p.local).or_default();
        ensure!(
            p.defined <= d.path.len() && (p.defined == 0) == matches!(p.from, Source::Parameter),
            "wrong pointer definition date"
        );
        if let Some(&(date, previous)) = dates.last() {
            ensure!(date < p.defined, "unordered pointer definitions");
            next[previous] = Some(p.defined);
        }
        dates.push((p.defined, n));
    }
    for (l, dates) in by_local {
        for &use_at in d.uses.get(&l).into_iter().flatten() {
            ensure!(use_at > 0 && use_at <= d.path.len(), "unknown pointer use");
            let before = dates.partition_point(|&(date, _)| date < use_at);
            if let Some(&(_, n)) = dates[..before].last() {
                last[n] = Some(use_at);
            }
        }
    }
    ensure!(
        last.into_iter().eq(d.pointers.iter().map(|p| p.used)),
        "wrong last use of a pointer"
    );
    Ok(next)
}

fn names(
    proof: &Proof,
    future: &Continuations,
    required: &Obligations,
    held: &mut Vec<Holding>,
) -> Result<BTreeMap<usize, Value>> {
    let h = &proof.observed;
    let mut seen = BTreeSet::new();
    let mut locals = BTreeMap::<usize, Value>::new();
    let d = &proof.loans.instructions;
    let mut used_lent = BTreeSet::new();
    for (ptr, next) in d.pointers.iter().zip(periods(d)?) {
        let at = ptr.defined;
        let mut slice = false;
        let (origin, operand) = match ptr.from {
            Source::Parameter => (
                Some(Origin::Parameter(ptr.slot.context("unnamed parameter")?)),
                None,
            ),
            Source::Literal => (Some(Origin::Literal), None),
            Source::Borrow(base) => {
                let k = event(proof, at, |a| matches!(a, Borrow { .. } | Lend { .. }))?;
                let origin = if let Lend { value, .. } = h.events[k].action {
                    let visible = proof.loans.issues.contains_key(&k);
                    let loan = if visible {
                        &proof.loans.issues[&k]
                    } else {
                        proof.loans.lent.get(&k).context("missing private issue")?
                    };
                    ensure!(
                        value < k
                            && d.points[value] < at
                            && loan.owner.is_none()
                            && loan.reserve == location(d, k)?
                            && (visible || used_lent.insert(k)),
                        "wrong private receiver instruction"
                    );
                    visible.then_some(Origin::Issue(k))
                } else {
                    if let Some(l) = base {
                        let Borrow {
                            source, receipt, ..
                        } = h.events[k].action
                        else {
                            unreachable!()
                        };
                        ensure!(
                            locals.get(&l).and_then(|v| v.name) == Some((source.slot, receipt)),
                            "superseded reborrow base"
                        );
                    }
                    Some(Origin::Issue(k))
                };
                (origin, Some(k))
            }
            Source::Saved(l) => {
                let p = locals.get(&l).context("missing private pointer")?;
                let w = proof
                    .loans
                    .pointer_slots
                    .get(&l)
                    .context("missing address of pointer")?;
                ensure!(
                    p.name.is_none()
                        && at > 0
                        && proof.loans.instructions.path.get(at - 1) == Some(&w.reserve),
                    "wrong saved pointer"
                );
                (None, p.operand)
            }
            Source::Element(l) => {
                let address = locals.get(&l).context("no private address")?;
                let Some(Origin::Result(k)) = address.origin else {
                    bail!("missing element call")
                };
                ensure!(
                    address.name.is_none()
                        && d.elements
                            .get(&l)
                            .is_some_and(|&(end, slot, _)| end == at && slot == ptr.slot),
                    "wrong element assignment"
                );
                // Direct installation consumes the address. A distinct
                // read produces the reference passed on to its consumer.
                let read = element_read(proof, at, ptr.slot, k)?;
                let source = if elements::operand(&h.events[read].action).is_some() {
                    ensure!(
                        matches!(
                            h.events[read].action,
                            Compute {
                                result: Kind::Shared(_),
                                ..
                            }
                        ),
                        "non-reference at element pointer"
                    );
                    read
                } else {
                    k
                };
                (Some(Origin::Element(k)), Some(source))
            }
            Source::Call => {
                let k = event(
                    proof,
                    at,
                    |a| matches!(a, Call { result, .. } if result.is_reference()),
                )?;
                (Some(Origin::Result(k)), Some(k))
            }
            Source::Local(l) | Source::Reborrow(l) | Source::Slice(l) | Source::Conversion(l) => {
                let parent = locals.get(&l).context("undefined reference supplier")?;
                let input = if let Some((slot, r)) = parent.name {
                    Some(event(
                        proof,
                        at,
                        |a| matches!(a, Read { source, receipt, .. } if source.slot == slot && *receipt == r),
                    )?)
                } else {
                    slice = parent.slice;
                    parent.operand
                };
                if matches!(ptr.from, Source::Conversion(_)) {
                    let id = input.context("missing slice operand")?;
                    ensure!(
                        !slice && h.shared.slices.contains(&id),
                        "wrong slice operand"
                    );
                    slice = true;
                }
                (parent.origin, input)
            }
        };
        let mut value = Value {
            origin,
            operand,
            slice,
            name: None,
        };
        if let Some(slot) = ptr.slot {
            let receipt = event(proof, at, |a| match a {
                Enter { slot: s } => at == 0 && *s == slot,
                Write { target, input, .. } => {
                    at != 0
                        && target.slot == slot
                        && *input == operand.map_or(Input::Constant, Input::From)
                }
                _ => false,
            })?;
            let r = h
                .shared
                .references
                .get(&receipt)
                .context("missing reference receipt")?;
            ensure!(
                r.slot == slot && Some(r.origin) == origin && seen.insert(receipt),
                "wrong reference origin"
            );
            value.name = Some((slot, receipt));
            // Check the delivery separately from any later uses of
            // this name. Only a demand from the installed value itself
            // can justify labelling that value as the holder.
            ensure!(
                proof.loans.instructions.named.get(&slot) == Some(&ptr.local),
                "wrong reference local"
            );
            let actual = chain(h, issues(h, &r.origin)?)?
                .into_iter()
                .collect::<BTreeSet<_>>();
            let named = Holder::Named { slot, receipt };
            let lifetime = Holder::Lifetime {
                slot,
                receipt: Some(receipt),
                argument: None,
            };
            // The address supplying a projected assignment is owed
            // independently by the element consumer, below.
            if let Some(k) = operand.filter(|_| !matches!(ptr.from, Source::Element(_))) {
                let start = available(h, k);
                ensure!(start < receipt, "late pointer delivery");
                let extra = required.inputs(h, k)?;
                held.push(Holding {
                    start,
                    end: receipt,
                    departure: None,
                    by: named,
                    issues: actual.iter().copied().collect(),
                });
                held.push(Holding {
                    start,
                    end: receipt,
                    departure: None,
                    by: lifetime,
                    issues: extra
                        .keys()
                        .filter(|i| !actual.contains(i))
                        .copied()
                        .collect(),
                });
            }
            let used = ptr.used;
            let end = if let Some(date) = used {
                last_use(proof, date, slot, receipt)?
            } else {
                receipt
            };
            ensure!(receipt <= end, "use before reference receipt");
            let departure = future.departure(proof, ptr.local, end, next);
            if end > receipt || departure.is_some() {
                let (direct, other) = required
                    .for_slot(slot)
                    .partition::<Vec<_>, _>(|i| actual.contains(i));
                ensure!(
                    direct.iter().copied().eq(actual),
                    "actual loan absent from input constraints"
                );
                held.push(Holding {
                    start: receipt,
                    end,
                    departure,
                    by: named,
                    issues: direct,
                });
                held.push(Holding {
                    start: receipt,
                    end,
                    departure,
                    by: lifetime,
                    issues: other,
                });
            }
        }
        if ptr.local == 0 {
            // The instruction defining the MIR return place supplies
            // the result. Its final use is the return terminator.
            // Closing locals can have effects between those points.
            let id = event(proof, at, |a| matches!(a, Return { .. }))?;
            let input = operand.map_or(Input::Constant, Input::From);
            ensure!(
                value.name.is_none() && next.is_none() && ptr.used == Some(d.path.len()),
                "wrong lifetime of the return place"
            );
            ensure!(
                operand.is_none_or(|k| k < id)
                    && matches!(&h.events[id].action, Return { input: given } if *given == input),
                "wrong supplier of returned reference"
            );
        }
        if let Some(previous) = locals.insert(ptr.local, value) {
            let (slot, before) = previous.name.context("repeated anonymous pointer")?;
            ensure!(
                value.name.is_some_and(|(to, id)| to == slot && id > before),
                "unordered reference receipts"
            );
        }
    }
    ensure!(
        used_lent.len() == proof.loans.lent.len(),
        "extra private issue"
    );
    ensure!(
        seen.len() == h.shared.references.len(),
        "extra reference receipt"
    );
    Ok(locals)
}

// The completion and all its saved inputs share the actual call site.
// Match by argument position first, before looking at any issue sets.
fn operands(
    proof: &Proof,
    locals: &BTreeMap<usize, Value>,
    required: &Obligations,
    held: &mut Vec<Holding>,
) -> Result<()> {
    let h = &proof.observed;
    let raw = &proof.loans;
    let dates = &raw.instructions;
    let mut calls = BTreeMap::new();
    for formal in &raw.formals {
        let call = formal.call;
        let Call { args, .. } = &h.events[call].action else {
            bail!("missing operand call")
        };
        let input = args
            .get(formal.argument)
            .context("missing formal input")?
            .address(&h.events);
        let operand = if let Some(l) = formal.local() {
            let v = locals.get(&l).context("missing operand local")?;
            ensure!(v.name.is_none(), "unsaved argument");
            if let Some(k) = v.operand {
                if h.shared.arguments.contains_key(&k) || raw.lent.contains_key(&k) {
                    ensure!(raw.arguments.get(&k) == Some(&l), "wrong saved local");
                }
            }
            v.operand
        } else {
            None
        };
        ensure!(
            *input == operand.map_or(Input::Constant, Input::From),
            "wrong argument occurrence"
        );
        calls.insert(call, formal.at);
    }
    for f in &raw.formatting {
        calls.insert(f.call, f.sink);
    }
    ensure!(
        raw.arguments.keys().copied().eq(h
            .shared
            .arguments
            .keys()
            .chain(raw.lent.keys())
            .copied()
            .collect::<BTreeSet<_>>()),
        "missing compiler operand"
    );
    for (call, e) in h.events.iter().enumerate() {
        let Call { ref args, .. } = e.action else {
            continue;
        };
        for input in args {
            let Input::From(operand) = *input.address(&h.events) else {
                continue;
            };
            let mut extra = required.inputs(h, operand)?;
            let mut actual = BTreeSet::new();
            if let Some(w) = h.shared.arguments.get(&operand) {
                ensure!(w.call == call, "wrong call of a saved input");
                actual.extend(chain(h, &w.issues)?);
            }
            if actual.is_empty() && extra.is_empty() {
                continue;
            }
            let end = h.events[..call]
                .iter()
                .rposition(|e| !matches!(e.action, EndTemporary { .. }))
                .context("missing completion")?;
            let print = matches!(
                e.action,
                Call {
                    format: Some(_),
                    ..
                }
            );
            let at = calls.get(&call).context("missing call instruction")?;
            ensure!(
                operand < end
                    && matches!(h.events[end].action, Complete { call: k } if k == call)
                    && (print || end + 1 == call && dates.points[end] == dates.points[call])
                    && location(dates, end)? == *at,
                "wrong completion"
            );
            let start = available(h, operand);
            for i in &actual {
                extra.remove(i);
            }
            held.push(Holding {
                start,
                end,
                by: Holder::Argument { operand, call },
                issues: actual.into_iter().collect(),
                departure: None,
            });
            for (i, (slot, receipt)) in extra {
                held.push(Holding {
                    start,
                    end,
                    by: Holder::Lifetime {
                        slot,
                        receipt: Some(receipt),
                        argument: Some((operand, call)),
                    },
                    issues: vec![i],
                    departure: None,
                });
            }
        }
    }
    Ok(())
}

// A whole can keep an issue at a position even if no variable
// points at that issue directly. The compiler transition limits
// which occurrences actually matter. A later assignment can tie
// positions on both sides of a hole without reviving the loan.
// The independent backwards pass in basis::intervals checks the
// positions and connectivity before accepting a page.
fn contents(proof: &Proof, held: &mut Vec<Holding>) -> Result<()> {
    let h = &proof.observed;
    if h.shared.enclosed.is_empty() {
        return Ok(());
    }
    let dates = &proof.loans.instructions;
    let order: BTreeMap<_, _> = dates
        .path
        .iter()
        .copied()
        .enumerate()
        .map(|(i, p)| (p, i + 1))
        .collect();
    let mut limit = BTreeMap::new();
    for t in &proof.loans.ends {
        let &until = order.get(&t.after).context("missing last instruction")?;
        // A primary kill on retirement limits access to the
        // pointer slot. Its child can still need the referent.
        limit.insert(
            t.issue,
            if t.after == t.before {
                usize::MAX
            } else {
                until
            },
        );
    }
    for (&first, owner) in &h.shared.enclosed {
        ensure!(
            first <= owner.last && owner.last < h.events.len(),
            "wrong inner lifetime"
        );
        for &issue in &owner.issues {
            // The production can already carry this position
            // while the installation is still pending.
            let value = match h.events[first].action {
                Write {
                    input: Input::From(k),
                    ..
                }
                | Lend { value: k, .. } => k,
                _ => first,
            };
            let start = available(h, value).max(issue);
            let departure = h
                .shared
                .carried
                .get(&first)
                .copied()
                .filter(|&t| owner.last < h.turns[t].start);
            let until = departure.map_or((owner.last, usize::MAX), |t| {
                (h.turns[t].start, h.turns[t].fork.test.end)
            });
            if (start, usize::MAX) > until
                || dates.points[start] > *limit.get(&issue).context("unknown inner issue")?
            {
                continue;
            }
            held.push(Holding {
                start,
                end: owner.last,
                by: owner.by,
                issues: vec![issue],
                departure,
            });
        }
    }
    Ok(())
}

fn location(dates: &Instructions, k: Id) -> Result<[usize; 2]> {
    let i = dates
        .points
        .get(k)
        .and_then(|n| n.checked_sub(1))
        .context("undated operation")?;
    dates.path.get(i).copied().context("missing instruction")
}

// A mutable parameter has no StorageDead. A local reborrow
// assigned into its lifetime can still be needed at Return, even
// on a visit that never actually transfers it to the parameter.
fn inputs(
    f: &Function,
    proof: &Proof,
    required: &Obligations,
    held: &mut Vec<Holding>,
) -> Result<usize> {
    let h = &proof.observed;
    let d = &proof.loans.instructions;
    let mut terminal = h.events.len();
    if f.result.is_reference() {
        for &issue in &required.returned {
            held.push(Holding {
                start: issue,
                end: usize::MAX,
                departure: None,
                by: Holder::Result,
                issues: vec![issue],
            });
        }
    }
    {
        for slot in 0..f.parameters {
            let b = &f.bindings[slot];
            if !b.ty.is_reference() {
                continue;
            }
            if !b.mutable {
                ensure!(
                    required.for_slot(slot).next().is_none(),
                    "transfer to a fixed parameter"
                );
                continue;
            }
            terminal = terminal.checked_sub(1).context("absent parameter end")?;
            let e = &h.events[terminal];
            ensure!(
                matches!(e.action, Retire{slot:s} if s == slot)
                    && e.row == b.scope.last
                    && d.points[terminal] == d.path.len(),
                "wrong parameter end at Return"
            );
            for issue in required.for_slot(slot) {
                ensure!(issue < terminal, "late parameter obligation");
                held.push(Holding {
                    start: issue,
                    end: terminal,
                    departure: None,
                    by: Holder::Parameter { slot },
                    issues: vec![issue],
                });
            }
        }
    }
    Ok(h.events.len() - terminal)
}

// Only the next installation can end a restriction on this pointer.
// Its former referent may still be needed by a different name.
fn replacements(h: &History) -> Result<BTreeMap<Id, Id>> {
    let mut current = BTreeMap::new();
    let mut replaced = BTreeMap::new();
    for (id, e) in h.events.iter().enumerate() {
        if let Some(r) = h.shared.references.get(&id) {
            if let Some(old) = current.insert(r.slot, id) {
                ensure!(
                    matches!(e.action, Write { target, .. } if target.slot == r.slot),
                    "wrong replacement"
                );
                replaced.insert(old, id);
            }
        }
    }
    Ok(replaced)
}

// A compiler StorageDead is a primary effect. It must correspond
// to exactly one public retirement at the closing brace of this name.
// An earlier final use can release a restriction before this limit.
fn retirements(
    file: &File,
    f: &Function,
    proof: &Proof,
    terminal: usize,
) -> Result<BTreeMap<Slot, Id>> {
    let dates = &proof.loans.instructions;
    let mut retired = BTreeMap::new();
    for (&slot, &(date, span)) in &dates.storage {
        let e = event(
            proof,
            date,
            |a| matches!(*a, Retire { slot: s } if s == slot),
        )?;
        let scope = f.bindings[slot].scope;
        let at = file.original_site(span).context("storage source")?;
        ensure!(
            at.end == scope.end
                && at.last == scope.last
                && proof.observed.events[e].row == scope.last
                && file.text[..scope.end].ends_with('}'),
            "wrong storage date"
        );
        retired.insert(slot, e);
    }
    let total = proof
        .observed
        .events
        .iter()
        .filter(|e| matches!(e.action, Retire { .. }))
        .count();
    ensure!(retired.len() + terminal == total, "extra retirement");
    Ok(retired)
}

// A holder matters between its receipt and its last demand. Keep
// repeated occurrences. Clip each public link separately, including
// when its pointer disappears before a child receives the address.
fn gaps(
    file: &File,
    h: &History,
    held: &[Holding],
    last: &BTreeMap<Id, &Holding>,
    retired: &BTreeMap<Slot, Id>,
    replaced: &BTreeMap<Id, Id>,
) -> Result<()> {
    for g in &h.gaps {
        ensure!(g.active.len() == g.slots.len(), "wrong holder columns");
        // Taking a bypass can advance past the test and the
        // entire choice without another event. Use the insertion
        // byte to break ties, just as we date an entrance in until.
        let byte = g
            .inline
            .or_else(|| file.lines.get(g.first.checked_sub(1)?).copied())
            .context("missing insertion row")?;
        let at = (g.cut, byte);
        let mut due = BTreeMap::<Slot, Vec<Demand>>::new();
        for v in held {
            if g.cut <= v.start || at > v.until(h) {
                continue;
            }
            for &issue in &v.issues {
                if issue >= g.cut || last.get(&issue).is_none_or(|v| v.until(h) < at) {
                    continue;
                }
                let owner = h.shared.loans[&issue].owner;
                let receipt = h.shared.loans[&issue].receipt;
                if let Lend { value, .. } = h.events[issue].action {
                    ensure!(
                        value == receipt
                            && matches!(v.by, Holder::Argument { .. })
                            && !h.events[..g.cut]
                                .iter()
                                .any(|e| matches!(e.action,EndTemporary{value:k,..} if k==value)),
                        "expired anonymous argument"
                    );
                    continue;
                }
                if !retired.get(&owner).is_some_and(|&end| end < g.cut)
                    && !replaced.get(&receipt).is_some_and(|&end| end < g.cut)
                {
                    due.entry(owner)
                        .or_default()
                        .push(Demand { issue, by: v.by });
                }
            }
        }
        for (s, a) in g.active.iter().zip(&g.slots) {
            let mut expected = due.remove(s).unwrap_or_default();
            expected.sort_by_key(|d| (d.by, std::cmp::Reverse(d.issue)));
            ensure!(expected == a.demands, "wrong holders at gap");
        }
        ensure!(due.is_empty(), "holder without an owner at this gap");
    }
    Ok(())
}

// The call span ends at the final delimiter. Assignments and
// inspections instead wait for the complete right operand. The
// syntax scan checks that operand against the typed expression.
fn end_row(file: &File, proof: &Proof, id: Id) -> Result<usize> {
    let dates = &proof.loans.instructions;
    let events = &proof.observed.events;
    match events[id].action {
        Complete { call } | InspectResult { call } => {
            ensure!(
                match events[id].action {
                    Complete { .. } =>
                        id + 1 == call
                            || matches!(
                                events.get(id + 1).map(|e| &e.action),
                                Some(EndTemporary { .. })
                            ) && id < call
                                && events[id + 1..call]
                                    .iter()
                                    .all(|e| matches!(e.action, EndTemporary { .. })),
                    _ => call + 1 == id,
                },
                "wrong side of a call"
            );
            let Call { path, .. } = events[call].action else {
                bail!("missing call at completion")
            };
            if file.snippet(path).starts_with('[') {
                return Ok(path.last);
            }
            let site = file
                .range(path.start, dates.parts[call])
                .context("call extent")?;
            super::super::end_row(file, site, path.start)
        }
        Inspect { slot, receipt } if receipt < id => {
            let Write { target, rhs, .. } = events[receipt].action else {
                bail!("missing inspected value")
            };
            ensure!(target.slot == slot, "inspection of another binding");
            Ok(rhs.last)
        }
        DropThrough { target, receipt } => events[id + 1..]
            .iter()
            .find_map(|e| match e.action {
                Store {
                    target: p,
                    receipt: r,
                    rhs,
                    ..
                } if target == p && r == receipt => Some(rhs.last),
                _ => None,
            })
            .context("missing installation through a pointer"),
        // A copied subscript in a let receives its value at the
        // bracket, even if the initializer has outer parentheses.
        Write {
            input: Input::From(call),
            ..
        } if proof.observed.shared.results.contains_key(&call)
            && !proof.observed.shared.references.contains_key(&id) =>
        {
            let Call { path, .. } = events[call].action else {
                bail!("missing subscript")
            };
            ensure!(
                call < id && file.snippet(path).starts_with('['),
                "missing element copy"
            );
            Ok(path.last)
        }
        Store { rhs, .. } | Write { rhs, .. } => Ok(rhs.last),
        Read { source, .. } | Mention { source, .. } => Ok(source.token.first),
        // The listing checks the last byte of the written star.
        // Retirement is dated independently against StorageDead.
        Load { .. } | Retire { .. } | Build { .. } => Ok(events[id].row),
        ref a @ Compute { .. } => {
            let call = elements::operand(a).context("wrong source of copied element")?;
            let Call { path, .. } = events[call].action else {
                bail!("missing subscript")
            };
            ensure!(call < id, "wrong date of copied element");
            Ok(path.last)
        }
        _ => bail!("undated delivery"),
    }
}

// A later occurrence of the same lifetime can only prolong a loan
// when a chain of overlapping demands reaches back to the issue.
// Scan the beginnings in instruction order and keep the farthest
// reachable demand. At a shared completion the last operand wins.
fn connected<'a>(h: &History, held: &'a [Holding]) -> Result<BTreeMap<Id, &'a Holding>> {
    let mut ordered = held.iter().collect::<Vec<_>>();
    ordered.sort_by_key(|v| (v.start, v.by));
    let mut last = BTreeMap::<Id, &Holding>::new();
    for v in ordered {
        for &issue in &v.issues {
            let reached = last
                .get(&issue)
                .map_or((issue, usize::MAX), |old| old.until(h));
            if (v.start, usize::MAX) <= reached && reached <= v.until(h) {
                last.insert(issue, v);
            }
        }
    }
    ensure!(
        last.keys().eq(h.shared.loans.keys()),
        "loan without a holder"
    );
    Ok(last)
}

fn ends(
    file: &File,
    proof: &Proof,
    last: &BTreeMap<Id, &Holding>,
    retired: &BTreeMap<Slot, Id>,
    replaced: &BTreeMap<Id, Id>,
) -> Result<()> {
    let h = &proof.observed;
    let dates = &proof.loans.instructions;
    let mut expected = Vec::with_capacity(last.len());
    for (&k, &v) in last {
        let slot = h.shared.loans[&k].owner;
        let (mut point, mut by) = (v.until(h), v.by);
        let last = match v.departure {
            Some(turn) => history::Requirement::Entrance { turn },
            None if by == Holder::Result => history::Requirement::Caller,
            None => history::Requirement::Use(point.0),
        };
        if let Some(&d) = replaced
            .get(&h.shared.loans[&k].receipt)
            .filter(|&&d| (d, usize::MAX) <= point)
        {
            by = Holder::Replaced { slot, last };
            point = (d, usize::MAX);
        } else if let Some(&d) = retired.get(&slot).filter(|&&d| (d, usize::MAX) < point) {
            by = Holder::Storage { slot, last };
            point = (d, usize::MAX);
        } else if by == Holder::Result {
            continue;
        }
        expected.push((point, k, by, v.departure));
    }
    expected.sort_by_key(|&(point, k, ..)| (point, k));
    ensure!(
        expected.len() == h.shared.ends.len(),
        "wrong last use of a loan"
    );

    // Two exits at a common entrance need not have the same
    // instruction. Check each by issue, then check their trace order.
    let mut edges = BTreeMap::new();
    for edge in &proof.loans.ends {
        ensure!(
            edges.insert(edge.issue, edge).is_none(),
            "duplicate loan edge"
        );
    }
    ensure!(expected.len() == edges.len(), "missing loan edge");
    let mut order = Vec::with_capacity(expected.len());
    for (((after, rank), k, by, turn), end) in expected.into_iter().zip(&h.shared.ends) {
        ensure!(k == end.issue, "wrong last use of a loan");
        let edge = edges.get(&k).context("missing loan edge")?;
        let primary = matches!(
            by,
            Holder::Storage { .. } | Holder::Parameter { .. } | Holder::Replaced { .. }
        );
        let date = if let Some(n) = turn.filter(|_| !primary) {
            let history::End::Entry { turn, departed } = &end.point else {
                bail!("missing entrance")
            };
            // The branch reader independently requires every
            // departing name and all its reachable use sites.
            ensure!(*turn == n && !departed.is_empty(), "wrong entrance");
            let physical = lifetimes::decisions(h)
                .position(|turn| turn == n)
                .context("entrance without a switch")?;
            let [first, entry] = dates.switches[physical];
            (first..=entry)
                .find(|&i| dates.path[i - 1] == edge.after && dates.path[i] == edge.before)
                .context("wrong compiler edge at entrance")?
        } else {
            ensure!(
                rank == usize::MAX && end == &LoanEnd::used(k, after, by),
                "wrong last use of a loan (due {by:?} after {after}, received {end:?})"
            );
            let date = dates.points[after];
            ensure!(
                location(dates, after)? == edge.after
                    && if primary {
                        edge.before == edge.after
                    } else {
                        dates.path.get(date) == Some(&edge.before)
                    },
                "wrong compiler edge at loan end"
            );
            ensure!(
                end_row(file, proof, after)? == h.events[after].row,
                "wrong line of last use"
            );
            date
        };
        order.push((date, !primary, k));
    }
    order.sort_unstable();
    ensure!(
        order
            .iter()
            .map(|p| p.2)
            .eq(proof.loans.ends.iter().map(|e| e.issue)),
        "wrong order of compiler edges"
    );
    Ok(())
}

// The compiler groups statements into blocks. In each interval
// between two statements an insertion is possible at the start
// of a line just after whitespace, never inside a block comment.
// An adjacent pair on the same row also allows one edit just
// past the full statement, including any detached semicolon.
fn check_cuts(file: &File, h: &History, raw: &Instructions) -> Result<()> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
    let mut supplied = h
        .gaps
        .iter()
        .flat_map(|g| (g.first..=g.last).map(move |row| (row, g.inline, g.cut)));
    let mut cut = 0;
    for &(start, stop, previous) in &raw.intervals {
        while raw.parts.get(cut).is_some_and(|&p| p <= start) {
            cut += 1;
        }
        let mut left = start;
        for t in tokenize(&file.text[start..stop], FrontmatterAllowed::No) {
            let right = left + t.len as usize;
            if t.kind == TokenKind::Whitespace {
                let first = file.lines.partition_point(|&b| b <= left);
                let last = file.lines.partition_point(|&b| b <= right);
                for row in first + 1..=last {
                    ensure!(
                        supplied.next() == Some((row, None, cut)),
                        "wrong insertion point"
                    );
                }
            }
            left = right;
        }
        if let Some(end) = previous {
            ensure!(start <= end && end <= stop, "wrong statement margin");
            let row = file.lines.partition_point(|&b| b <= stop);
            if file.lines[row - 1] < end {
                let after = raw.parts.partition_point(|&p| p <= end);
                ensure!(
                    supplied.next() == Some((row, Some(end), after)),
                    "wrong inline insertion point"
                );
            }
        }
    }
    ensure!(supplied.next().is_none(), "extra insertion point");
    Ok(())
}

pub(super) fn verify(
    file: &File,
    f: &Function,
    proof: &Proof,
    future: &Continuations,
) -> Result<()> {
    let h = &proof.observed;
    let raw = &proof.loans;
    let dates = &raw.instructions;
    // A local owning the container can be dropped after the
    // returned reference was read. No other operation can follow.
    if !dates.path.is_empty() {
        check_cuts(file, h, dates)?;
        ensure!(
            dates.points.len() == h.events.len()
                && dates.points.is_sorted()
                && dates.parts.len() == h.events.len()
                && dates.parts.is_sorted(),
            "missing instruction date"
        );
    }
    ensure!(
        raw.issues.keys().eq(h.shared.loans.keys()),
        "wrong issue list"
    );
    for (&k, loan) in &h.shared.loans {
        if let Lend { value, .. } = h.events.get(k).context("missing loan")?.action {
            ensure!(
                value == loan.receipt
                    && raw.issues[&k].owner.is_none()
                    && raw.issues[&k].reserve == location(dates, k)?,
                "wrong loan of fresh place"
            );
            continue;
        }
        let Borrow {
            source, receipt, ..
        } = h.events.get(k).context("missing borrow")?.action
        else {
            bail!("missing loan operation")
        };
        ensure!(
            source.slot == loan.owner
                && raw.issues[&k].owner.is_none_or(|s| s == source.slot)
                && receipt == loan.receipt
                && location(dates, k)? == raw.issues[&k].reserve,
            "wrong loan instruction"
        );
    }
    let mut held = vec![];
    future.check_inputs(f, proof)?;
    let required = future.obligations(proof)?;
    empty_names(proof, future, &required, &mut held)?;
    let locals = names(proof, future, &required, &mut held)?;
    // A copied element has no named pointer. Date the end on the
    // instruction that reads it after the method returns.
    let mut copies = BTreeSet::new();
    for (&local, &(date, slot, span)) in &dates.elements {
        let ptr = dates
            .pointers
            .iter()
            .find(|p| p.local == local)
            .context("missing element pointer")?;
        let Some(Origin::Result(call)) = locals[&local].origin else {
            bail!("element supplier")
        };
        let write = element_read(proof, date, slot, call)?;
        let Call { path, .. } = h.events[call].action else {
            bail!("missing index")
        };
        let expression = file.original_site(span).context("element source")?;
        ensure!(
            matches!(ptr.from, Source::Call)
                && ptr.slot.is_none()
                && ptr.used == Some(date)
                && ptr.defined < date
                && expression.start < path.start
                && path.end <= expression.end
                && file.snippet(path).starts_with('[')
                && elements::copy(f, &h.events, write)?.is_some_and(|(k, _)| k == call)
                && copies.insert(call),
            "wrong element consumer"
        );
        let mut issues = chain(h, issues(h, &Origin::Result(call))?)?
            .into_iter()
            .collect::<BTreeSet<_>>();
        issues.extend(required.inputs(h, call)?.keys().copied());
        held.push(Holding {
            start: available(h, call),
            end: write,
            by: Holder::Element { call },
            issues: issues.into_iter().collect(),
            departure: None,
        });
    }
    for id in 0..h.events.len() {
        if let Some((call, _)) = elements::copy(f, &h.events, id)? {
            ensure!(copies.remove(&call), "missing element read");
        }
    }
    ensure!(copies.is_empty(), "unreported physical copy");
    ensure!(
        locals.contains_key(&0) == f.result.is_reference(),
        "wrong return place"
    );
    // The return local supplies one more possible holder. A
    // reborrow delivered to the caller must never get a local end.
    let wrong = if matches!(f.result, Kind::Mutable(_)) {
        "wrong mutable return"
    } else {
        "wrong shared return"
    };
    ensure!(
        required.returned == h.shared.returned,
        "{wrong}, wrong loans required by return place"
    );
    if !h.shared.returned.is_empty() {
        let output = locals.get(&0).context("missing return place")?;
        let origin = output.origin.context("no returned address")?;
        let selected = chain(h, issues(h, &origin)?)?
            .into_iter()
            .collect::<BTreeSet<_>>();
        let evidence = raw
            .returned_issues(origin)
            .context("wrong returned supplier")?;
        ensure!(
            output.name.is_none()
                && !output.slice
                && selected.is_subset(&required.returned)
                && evidence.keys().copied().eq(selected.iter().copied())
                && (!f.result.is_mutable_reference() || !selected.is_empty()),
            "{wrong}, unexpected set of loans"
        );
        for &k in &required.returned {
            let Borrow { source, access, .. } = h.events[k].action else {
                bail!("not a borrow")
            };
            ensure!(
                access.through
                    && matches!(f.bindings[source.slot].ty, Kind::Mutable(_))
                    && evidence.get(&k).is_none_or(|&s| s == source.slot)
                    && (origin != Origin::Issue(k)
                        || !f.result.is_mutable_reference()
                        || access.kind != BorrowKind::Shared),
                "wrong returned supplier"
            );
        }
    } else {
        ensure!(
            !matches!(f.result, Kind::Mutable(_))
                && locals
                    .get(&0)
                    .and_then(|o| o.origin)
                    .is_none_or(|o| issues(h, &o).is_ok_and(|loans| loans.is_empty())),
            "{wrong}, missing loan"
        );
    }
    if h.shared.returned.is_empty() && matches!(f.result, Kind::Shared(_)) && !h.turns.is_empty() {
        let output = locals.get(&0).context("missing return place")?;
        if let Some(Origin::Result(_) | Origin::Literal | Origin::Element(_)) = output.origin {
            let (origin, _, _) = raw.returned_regions().context("wrong region at return")?;
            ensure!(
                Some(origin) == output.origin && issues(h, &origin)?.is_empty(),
                "wrong source of returned reference"
            );
        }
    }
    // A returned copy can have passed through an installed local.
    // Check the final read and all region edges back to the input,
    // even when the HIR arm supplied that local instead of _0.
    if let Some(output) = locals.get(&0) {
        if let (Kind::Shared(_), Some(Origin::Parameter(slot)), Some(k)) =
            (&f.result, output.origin, output.operand)
        {
            if !output.slice
                && matches!(
                    h.events[k].action,
                    Read {
                        mode: Mode::Copy,
                        ..
                    }
                )
            {
                let (from, to) = raw
                    .copied_regions(slot)
                    .context("wrong region of a returned copy")?;
                ensure!(
                    sources(&raw.assumptions, to).contains(&from)
                        || sources(&raw.assumptions, 0).contains(&from),
                    "input lifetime too short for return"
                );
            }
        }
    }
    // The private addresses may include a conversion. Follow them
    // through to _0 even though no loan of the parameter slot is issued.
    for (id, e) in h.events.iter().enumerate() {
        if let Read {
            source,
            mode: Mode::Field(_),
            ..
        } = &e.action
        {
            let result = locals.get(&0).context("missing field reference")?;
            ensure!(
                result.origin == Some(Origin::Parameter(source.slot))
                    && result.operand == Some(id)
                    && result.name.is_none()
                    && result.slice == h.shared.slices.contains(&id),
                "wrong field reference in the return place"
            );
        }
    }
    operands(proof, &locals, &required, &mut held)?;
    contents(proof, &mut held)?;
    let terminal = inputs(f, proof, &required, &mut held)?;
    let retired = retirements(file, f, proof, terminal)?;
    let replaced = replacements(h)?;
    let last = connected(h, &held)?;
    ends(file, proof, &last, &retired, &replaced)?;
    gaps(file, h, &held, &last, &retired, &replaced)
}
