//! Recover named values from their actual definitions. A pointer can
//! name one particular call even if no local loan reaches the result.
use super::*;
use crate::steps::{
    history::{Action, Demand, Holder, LoanEnd},
    replay::{Instructions, Source},
};

struct Holding<'a> {
    start: Id,
    end: Id,
    by: Holder,
    issues: &'a [Id],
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

fn names<'a>(proof: &'a Proof, held: &mut Vec<Holding<'a>>) -> Result<BTreeMap<usize, Value>> {
    let h = &proof.observed;
    let mut seen = BTreeSet::new();
    let mut locals = BTreeMap::<usize, Value>::new();
    for ptr in &proof.loans.instructions.pointers {
        let at = ptr.defined;
        let mut slice = false;
        let (origin, operand) = match ptr.from {
            Source::Parameter => (
                Origin::Parameter(ptr.slot.context("unnamed parameter")?),
                None,
            ),
            Source::Literal => (Origin::Literal, None),
            Source::Borrow => {
                let k = event(proof, at, |a| matches!(a, Borrow { .. }))?;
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
            Source::Local(l) | Source::Conversion(l) => {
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
                Write { target, input } => {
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
            // A let inspection includes any type ascription. A write
            // with no subsequent use can itself be the last demand.
            let needs = issues(h, &r.origin)?;
            if !needs.is_empty() {
                let end = if let Some(last) = ptr.used {
                    event(proof, last, |a| match a {
                        Read {
                            source, receipt: k, ..
                        }
                        | Borrow {
                            source, receipt: k, ..
                        } => source.slot == slot && *k == receipt,
                        Inspect {
                            slot: s,
                            receipt: k,
                        } => *s == slot && *k == receipt,
                        _ => false,
                    })?
                } else {
                    receipt
                };
                ensure!(receipt <= end, "use before reference receipt");
                held.push(Holding {
                    start: receipt,
                    end,
                    by: Holder::Named { slot, receipt },
                    issues: needs,
                });
            }
        }
        ensure!(
            locals.insert(ptr.local, value).is_none(),
            "repeated reference definition"
        );
    }
    ensure!(
        seen.len() == h.shared.references.len(),
        "extra reference receipt"
    );
    Ok(locals)
}

// The completion and all its saved inputs share the actual call site.
// Match by argument position first, before looking at any issue sets.
fn operands<'a>(
    proof: &'a Proof,
    locals: &BTreeMap<usize, Value>,
    held: &mut Vec<Holding<'a>>,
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
        let input = args.get(formal.argument).context("missing formal input")?;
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
    for (&operand, w) in &h.shared.arguments {
        let call = w.call;
        let end = call.checked_sub(1).context("missing completion")?;
        let at = calls.get(&call).context("missing call instruction")?;
        ensure!(
            operand < end
                && matches!(h.events[end].action, Complete { call: k } if k == call)
                && dates.points[end] == dates.points[call]
                && location(dates, call)? == *at,
            "wrong completion"
        );
        held.push(Holding {
            start: operand,
            end,
            by: Holder::Argument { operand, call },
            issues: &w.issues,
        });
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

// A holder matters at exactly the cuts after it receives the value
// through the cut before its last use. Preserve repeated occurrences
// of the same issue, including two saved copies of the same name.
fn gaps(h: &History, held: &[Holding<'_>]) -> Result<()> {
    for g in &h.gaps {
        ensure!(g.active.len() == g.slots.len(), "wrong holder columns");
        let mut due = BTreeMap::<Slot, Vec<Demand>>::new();
        for v in held.iter().filter(|v| v.start < g.cut && g.cut <= v.end) {
            for &issue in v.issues {
                let owner = h.shared.loans.get(&issue).context("missing owner")?.owner;
                due.entry(owner)
                    .or_default()
                    .push(Demand { issue, by: v.by });
            }
        }
        for (s, a) in g.active.iter().zip(&g.slots) {
            let mut expected = due.remove(s).unwrap_or_default();
            expected.sort_by_key(|d| (d.by, d.issue));
            ensure!(expected == a.demands, "wrong holders at gap");
        }
        ensure!(due.is_empty(), "holder without an owner at this gap");
    }
    Ok(())
}

// The closing delimiter dates a completed call. A final inspection
// of a let follows the initializer's brace, or the value's delivery
// for a simple initializer. The byte on a copy or address is the end
// of its source token, and on a call it is the end of the expression.
fn end_row(file: &File, proof: &Proof, id: Id) -> Result<usize> {
    let dates = &proof.loans.instructions;
    let events = &proof.observed.events;
    let receipt = match events[id].action {
        Inspect { slot, receipt } => {
            if let Some(&row) = dates.braces.get(&slot) {
                return Ok(row);
            }
            receipt
        }
        _ => id,
    };
    let k = match events[receipt].action {
        Complete { .. } | Read { .. } => receipt,
        Write {
            input: Input::From(k),
            ..
        } if k < receipt => k,
        _ => bail!("missing source for a loan end"),
    };
    let end = dates.parts[k];
    Ok(file.lines.partition_point(|&b| b < end))
}

fn ends(file: &File, proof: &Proof, held: &[Holding<'_>]) -> Result<()> {
    let h = &proof.observed;
    let dates = &proof.loans.instructions;
    // A receipt can follow completion at the very same instruction.
    // Of operands consumed together, the last evaluated one supplies
    // the representative. Every operand still needs a link.
    let mut last = BTreeMap::<Id, (Id, Holder)>::new();
    for v in held {
        let candidate = (v.end, v.by);
        for &issue in v.issues {
            let old = last.entry(issue).or_insert(candidate);
            *old = (*old).max(candidate);
        }
    }
    let mut expected = last
        .into_iter()
        .map(|(issue, (after, by))| LoanEnd { issue, after, by })
        .collect::<Vec<_>>();
    expected.sort_by_key(|e| (e.after, e.issue));
    ensure!(expected == h.shared.ends, "wrong last use of a loan");
    ensure!(
        expected.len() == proof.loans.ends.len(),
        "missing loan edge"
    );
    for (end, edge) in expected.iter().zip(&proof.loans.ends) {
        ensure!(
            end.issue == edge.issue
                && location(dates, end.after)? == edge.after
                && dates.path.get(dates.points[end.after]) == Some(&edge.before),
            "wrong compiler edge at loan end"
        );
        ensure!(
            end_row(file, proof, end.after)? == h.events[end.after].row,
            "wrong line of last use"
        );
    }
    Ok(())
}

// The compiler groups statements into blocks. In each interval
// between two statements an insertion is possible at the start
// of a line just after whitespace, never inside a block comment.
fn check_cuts(file: &File, h: &History, raw: &Instructions) -> Result<()> {
    use rustc_lexer::{tokenize, FrontmatterAllowed, TokenKind};
    let mut supplied = h
        .gaps
        .iter()
        .flat_map(|g| (g.first..=g.last).map(move |row| (row, g.cut)));
    let mut cut = 0;
    for &[start, stop] in &raw.intervals {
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
                    ensure!(supplied.next() == Some((row, cut)), "wrong insertion point");
                }
            }
            left = right;
        }
    }
    ensure!(supplied.next().is_none(), "extra insertion point");
    Ok(())
}

pub(super) fn verify(file: &File, proof: &Proof) -> Result<()> {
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
    let locals = names(proof, &mut held)?;
    // The private addresses may include a conversion. Follow them
    // through to _0 even though no loan of the slot self is issued.
    for (id, e) in h.events.iter().enumerate() {
        if matches!(
            e.action,
            Read {
                mode: Mode::Field(_),
                ..
            }
        ) {
            let result = locals.get(&0).context("missing field reference")?;
            ensure!(
                result.origin == Origin::Parameter(0)
                    && result.operand == Some(id)
                    && result.name.is_none()
                    && result.slice == h.shared.slices.contains(&id),
                "wrong field reference in the return place"
            );
        }
    }
    operands(proof, &locals, &mut held)?;
    ends(file, proof, &held)?;
    gaps(h, &held)
}
