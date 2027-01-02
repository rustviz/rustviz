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
        let Borrow {
            access,
            receipt,
            source,
            ..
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
    origin: Origin,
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

// The event is at the actual read. An exhaustive enum test
// can retain its demand one instruction longer. The impossible
// suffix requires the same pointer through dispatch.
fn demand_dates(proof: &Proof) -> Result<Vec<usize>> {
    use history::{Label, Selector};
    let h = &proof.observed;
    let d = &proof.loans.instructions;
    let mut dates = d.points.clone();
    for (n, turn) in h.turns.iter().enumerate() {
        let Input::From(k) = turn.input else { continue };
        let Load { source, .. } = h.events.get(k).context("unknown inspection")?.action else {
            continue;
        };
        let case = |label| {
            matches!(
                label,
                Label::Case {
                    selector: Selector::Variant(_),
                    ..
                }
            )
        };
        let arms = &turn.fork.arms;
        if !arms.first().is_some_and(|a| {
            case(a.label)
                || matches!(
                    a.label,
                    Label::Let {
                        selector: Selector::Variant(_),
                        ..
                    }
                )
        }) {
            continue;
        }
        let [first, _] = *d.switches.get(n).context("missing tag test")?;
        let local = d.named.get(&source.slot).context("unknown tag input")?;
        let uses = d.uses.get(local).context("missing tag use")?;
        let from = first.checked_sub(3).context("no tag instructions")?;
        let instructions = d.path.get(from..first).context("missing switch")?;
        ensure!(
            instructions
                .windows(2)
                .all(|p| p[0][0] == p[1][0] && p[0][1].checked_add(1) == Some(p[1][1]))
                && uses.binary_search(&(first - 2)).is_ok()
                && uses.binary_search(&(first - 1)).is_ok()
                && uses.binary_search(&first).is_err(),
            "wrong uses at tag inspection"
        );
        let full = arms.iter().all(|a| case(a.label));
        ensure!(dates[k] == first - 1, "wrong date of tag inspection");
        if full {
            dates[k] = first;
        }
    }
    ensure!(dates.is_sorted(), "reordered pointer demands");
    Ok(dates)
}

// Several uses can be paid by one instruction, e.g. a dereference
// on each side of a copy. Read it from the last effect backwards.
fn last_use(proof: &Proof, points: &[usize], date: usize, slot: Slot, receipt: Id) -> Result<Id> {
    // A repeated comparison has several actual pointer uses.
    // The compiler reader checks each of these dates against
    // the input relation. The first one pays the inspection.
    let mut date = date;
    for t in &proof.observed.turns {
        let Input::From(k) = t.input else { continue };
        if t.trial.is_none() {
            continue;
        }
        let Some([start, end]) = probes::inspection(proof, k) else {
            continue;
        };
        if start <= date && date <= end {
            ensure!(
                matches!(proof.observed.events[k].action,Load{source,..} if source.slot==slot),
                "unrelated pointer in decision"
            );
            date = start;
            break;
        }
    }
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
                ..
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
    let dates = &proof.loans.instructions;
    for (ptr, next) in dates.pointers.iter().zip(periods(dates)?) {
        let at = ptr.defined;
        let mut slice = false;
        let (origin, operand) = match ptr.from {
            Source::Parameter => (
                Origin::Parameter(ptr.slot.context("unnamed parameter")?),
                None,
            ),
            Source::Literal => (Origin::Literal, None),
            Source::Borrow(base) => {
                let k = event(proof, at, |a| matches!(a, Borrow { .. }))?;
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
                (Origin::Issue(k), Some(k))
            }
            Source::Call => {
                let k = event(
                    proof,
                    at,
                    |a| matches!(a, Call { result, .. } if result.is_reference()),
                )?;
                (Origin::Result(k), Some(k))
            }
            Source::Local(l) | Source::Reborrow(l) | Source::Conversion(l) => {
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
                r.slot == slot && r.origin == origin && seen.insert(receipt),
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
            if let Some(k) = operand {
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
            let end = if let Some(date) = ptr.used.filter(|&d| d > at) {
                last_use(proof, &dates.points, date, slot, receipt)?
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
                value.name.is_none() && next.is_none() && ptr.used == Some(dates.path.len()),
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
                if h.shared.arguments.contains_key(&k) {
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
        raw.arguments.keys().eq(h.shared.arguments.keys()),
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
            let end = call.checked_sub(1).context("missing completion")?;
            let at = calls.get(&call).context("missing call instruction")?;
            ensure!(
                operand < end
                    && matches!(h.events[end].action, Complete { call: k } if k == call)
                    && dates.points[end] == dates.points[call]
                    && location(dates, call)? == *at,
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

pub(super) fn location(dates: &Instructions, k: Id) -> Result<[usize; 2]> {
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
    if !f.result.is_reference() {
        for slot in 0..f.parameters {
            let b = &f.bindings[slot];
            if !b.ty.is_mutable_reference() {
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
// to one retirement at the last token in the name's scope.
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
        let binding = &f.bindings[slot];
        let scope = binding.scope;
        let close = proof
            .observed
            .closes
            .iter()
            .find(|c| c.slots.contains(&slot))
            .context("retired outside its frame")?;
        let at = file.original_site(span).context("storage source")?;
        ensure!(
            at.end == scope.end
                && at.last == scope.last
                && proof.observed.events[e].row == scope.last
                && scope == close.block
                && binding.last.start <= at.start
                && binding.last.end == at.end
                && (close.arm || file.text[..scope.end].ends_with('}')),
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
    f: &Function,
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
        // The owner of a reborrow can be a private subject.
        // Such an issue is still owed at the gap. It gives no
        // name that could be used in an edit.
        for (&s, expected) in &mut due {
            ensure!(
                f.bindings.get(s).is_some_and(|b| b.subject.is_some()),
                "holder without an owner at this gap"
            );
            expected.sort_by_key(|d| (d.by, std::cmp::Reverse(d.issue)));
        }
        ensure!(due == g.subjects, "wrong holders on a private subject");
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
        Complete { call } if call > id => {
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
        DropThrough {
            target,
            receipt,
            ref field,
        } => events[id + 1..]
            .iter()
            .find_map(|e| match e.action {
                Store {
                    target: p,
                    receipt: r,
                    rhs,
                    field: ref f,
                    ..
                } if target == p && r == receipt && field == f => Some(rhs.last),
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
                call + 1 == id && file.snippet(path).starts_with('['),
                "missing element copy"
            );
            Ok(path.last)
        }
        Store { rhs, .. } | Write { rhs, .. } => Ok(rhs.last),
        Read { source, .. } | Mention { source, .. } => Ok(source.date().first),
        // The listing checks the last byte of the written star.
        // Retirement is dated independently against StorageDead.
        Load { .. } | Retire { .. } => Ok(events[id].row),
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
            if h.shared.returned == Some(issue) {
                continue;
            }
            let reached = last
                .get(&issue)
                .map_or((issue, usize::MAX), |old| old.until(h));
            if (v.start, usize::MAX) <= reached && reached <= v.until(h) {
                last.insert(issue, v);
            }
        }
    }
    ensure!(
        last.keys().eq(h
            .shared
            .loans
            .keys()
            .filter(|&&k| Some(k) != h.shared.returned)),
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
    let demand = demand_dates(proof)?;
    let mut expected = Vec::with_capacity(last.len());
    for (&k, &v) in last {
        let slot = h.shared.loans[&k].owner;
        let (mut point, mut by) = (v.until(h), v.by);
        let last = match v.departure {
            Some(turn) => history::Requirement::Entrance { turn },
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
            let [first, entry] = dates.switches[n];
            (first..=entry)
                .find(|&i| dates.path[i - 1] == edge.after && dates.path[i] == edge.before)
                .context("wrong compiler edge at entrance")?
        } else {
            ensure!(
                rank == usize::MAX && end == &LoanEnd::used(k, after, by),
                "wrong last use of a loan"
            );
            // compiler_edges replays the exact loss from the
            // first read to entry for a repeated inspection.
            let date = if let Some([start, end]) = probes::inspection(proof, after) {
                (start..=end)
                    .find(|&n| n != 0 && dates.path.get(n - 1) == Some(&edge.after))
                    .context("loss outside inspection")?
            } else {
                demand[after]
            };
            ensure!(
                dates
                    .path
                    .get(date.checked_sub(1).context("absent demand")?)
                    == Some(&edge.after)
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
        let Borrow {
            source,
            receipt,
            ref field,
            ..
        } = h.events.get(k).context("missing borrow")?.action
        else {
            bail!("missing loan operation")
        };
        ensure!(
            source.slot == loan.owner
                && field.as_ref().map(|f| f.index) == loan.field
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
        let Origin::Result(call) = locals[&local].origin else {
            bail!("element supplier")
        };
        let write = event(proof, date, |a| {
            matches!(a, Write { target, input: Input::From(k), .. }
                if target.slot == slot && *k == call)
        })?;
        let Call { path, .. } = h.events[call].action else {
            bail!("missing index")
        };
        let expression = file.original_site(span).context("element source")?;
        ensure!(
            matches!(ptr.from, Source::Call)
                && ptr.slot.is_none()
                && ptr.used == Some(date)
                && ptr.defined < date
                && call + 1 == write
                && expression.start < path.start
                && path.end <= expression.end
                && file.snippet(path).starts_with('[')
                && !f.bindings[slot].ty.is_reference()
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
    for e in &h.events {
        if let Write {
            target,
            input: Input::From(k),
            ..
        } = e.action
        {
            if h.shared.results.contains_key(&k) && !f.bindings[target.slot].ty.is_reference() {
                ensure!(copies.contains(&k), "missing element read");
            }
        }
    }
    ensure!(
        locals.contains_key(&0) == f.result.is_reference(),
        "wrong return place"
    );
    // The return local supplies one more possible holder. A
    // reborrow delivered to the caller must never get a local end.
    if matches!(f.result, Kind::Mutable(_)) {
        let output = locals.get(&0).context("missing return place")?;
        let k = output.operand.context("missing returned borrow")?;
        let Borrow {
            source,
            receipt,
            access,
            field: None,
        } = h.events[k].action
        else {
            bail!("mutable return without a reborrow");
        };
        ensure!(
            output.origin == Origin::Issue(k)
                && output.name.is_none()
                && !output.slice
                && h.shared.returned == Some(k)
                && h.shared.loans.len() == 1
                && access.through
                && access.kind == BorrowKind::Mutable
                && source.slot < f.parameters
                && f.bindings[source.slot].ty == f.result
                && matches!(h.events[receipt].action, Enter{slot} if slot==source.slot)
                && h.gaps.iter().all(|g| g.cut <= k)
                && raw.returned_parameter(source.slot, k),
            "wrong mutable return"
        );
    } else if let Some(k) = h.shared.returned {
        let output = locals.get(&0).context("missing return place")?;
        let Origin::Result(call) = output.origin else {
            bail!("missing returned operation")
        };
        ensure!(
            k < call && h.shared.loans.contains_key(&k),
            "missing returned receiver"
        );
        let Borrow {
            source,
            receipt,
            access,
            field: None,
        } = h.events[k].action
        else {
            bail!("missing loan of the receiver")
        };
        ensure!(
            matches!(f.result, Kind::Shared(_))
                && h.shared.loans.len() == 1
                && h.turns.is_empty()
                && source.slot < f.parameters
                && matches!(f.bindings[source.slot].ty, Kind::Mutable(_))
                && access.through
                && access.kind == BorrowKind::Shared
                && matches!(h.events[receipt].action, Enter { slot } if slot == source.slot)
                && output.operand == Some(call)
                && output.name.is_none()
                && !output.slice
                && h.gaps.iter().all(|g| g.cut <= k)
                && issues(h, &output.origin)? == [k]
                && raw.returned_view(source.slot, k, call),
            "wrong shared return"
        );
    } else {
        ensure!(
            !matches!(f.result, Kind::Shared(_))
                || !f.bindings[..f.parameters]
                    .iter()
                    .any(|b| matches!(b.ty, Kind::Mutable(_))),
            "missing returned loan"
        );
    }
    // For a choice, even a literal may go through several unnamed
    // pointers. Recover the last public operand from their definitions
    // and follow the region edges independently to the same source.
    if matches!(f.result, Kind::Shared(_)) && !h.turns.is_empty() {
        let output = locals.get(&0).context("missing return place")?;
        if let Origin::Result(_) | Origin::Literal = output.origin {
            let (origin, _, _) = raw.returned_regions().context("wrong region at return")?;
            ensure!(
                origin == output.origin && issues(h, &origin)?.is_empty(),
                "wrong source of returned reference"
            );
        }
    }
    // A returned copy can have passed through an installed local.
    // Check the final read and all region edges back to the input,
    // even when the HIR arm supplied that local instead of _0.
    if let Some(output) = locals.get(&0) {
        if let (Kind::Shared(_), Origin::Parameter(slot), Some(k)) =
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
    // Only a projected address actually delivered to the caller
    // must reach _0. The same address expression can instead install
    // a local pointer. Its base may itself have a local name.
    if let Some(result) = locals.get(&0) {
        if let Some(id) = result.operand {
            if let Read {
                source,
                mode: Mode::Share,
                field: Some(_),
                ..
            } = &h.events[id].action
            {
                ensure!(
                    result.origin == Origin::Parameter(source.slot)
                        && result.name.is_none()
                        && result.slice == h.shared.slices.contains(&id),
                    "wrong field reference in the return place"
                );
                let (from, to) = raw
                    .copied_regions(source.slot)
                    .context("wrong region of returned address")?;
                ensure!(
                    sources(&raw.assumptions, to).contains(&from)
                        || sources(&raw.assumptions, 0).contains(&from),
                    "input lifetime too short for field return"
                );
            }
        }
    }
    operands(proof, &locals, &required, &mut held)?;
    let terminal = inputs(f, proof, &required, &mut held)?;
    let retired = retirements(file, f, proof, terminal)?;
    let replaced = replacements(h)?;
    let last = connected(h, &held)?;
    ends(file, proof, &last, &retired, &replaced)?;
    gaps(file, f, h, &held, &last, &retired, &replaced)
}
