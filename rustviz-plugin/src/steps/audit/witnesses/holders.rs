//! Recover named values from their actual definitions. A pointer can
//! name one particular call even if no local loan reaches the result.
use super::*;
use crate::steps::{
    history::{Action, Demand, Holder, LoanEnd},
    replay::{Instructions, Source},
};

// Reachability at a dispatch is a property of the graph. Each
// returning continuation occurs on a checked path. Index by actual
// switch location and compiler local, independently of arm numbers
// and of the event numbering on either side of an earlier choice.
#[derive(Default)]
pub(in crate::steps::audit) struct Continuations(BTreeSet<([usize; 2], usize)>);

impl Continuations {
    pub(in crate::steps::audit) fn collect<'a>(
        proofs: impl Iterator<Item = &'a Proof>,
    ) -> Result<Self> {
        let mut future = Self::default();
        for proof in proofs {
            let d = &proof.loans.instructions;
            if d.path.is_empty() {
                continue;
            }
            ensure!(
                d.switches.len() == proof.observed.turns.len(),
                "missing dispatch"
            );
            for &[first, entry] in &d.switches {
                ensure!(
                    0 < first && first <= entry && entry < d.path.len(),
                    "bad dispatch"
                );
                for p in &d.pointers {
                    if p.slot.is_some() && p.defined < first && p.used.is_some_and(|at| at > first)
                    {
                        future.0.insert((d.path[first - 1], p.local));
                    }
                }
            }
        }
        Ok(future)
    }

    fn departure(&self, proof: &Proof, local: usize, last: Id) -> Option<usize> {
        let d = &proof.loans.instructions;
        d.switches
            .iter()
            .enumerate()
            .rfind(|&(n, &[first, _])| {
                last < proof.observed.turns[n].start && self.0.contains(&(d.path[first - 1], local))
            })
            .map(|(turn, _)| turn)
    }
}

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
    for &head in heads {
        let mut k = head;
        loop {
            let loan = h.shared.loans.get(&k).context("missing ancestor")?;
            all.push(k);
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
                    Origin::Parameter(_) => None,
                    Origin::Issue(i) if i < receipt => Some(i),
                    Origin::Result(call) if call < receipt => {
                        let [i] = issues(h, &r.origin)? else {
                            bail!("wrong mutable supplier")
                        };
                        ensure!(
                            *i < call
                                && matches!(
                                    &h.events[call].action,
                                    Call {
                                        result: Kind::Mutable(_),
                                        ..
                                    }
                                ),
                            "missing mutable result"
                        );
                        Some(*i)
                    }
                    _ => bail!("not an earlier mutable pointer"),
                }
            } else {
                None
            };
            ensure!(loan.parent == previous, "wrong parent of a reborrow");
            let Some(prior) = previous else { break };
            k = prior;
        }
    }
    Ok(all)
}

#[derive(Clone, Copy)]
struct Value {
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

fn names(
    proof: &Proof,
    future: &Continuations,
    held: &mut Vec<Holding>,
) -> Result<BTreeMap<usize, Value>> {
    let h = &proof.observed;
    let mut seen = BTreeSet::new();
    let mut locals = BTreeMap::<usize, Value>::new();
    for ptr in &proof.loans.instructions.pointers {
        let at = ptr.defined;
        let mut slice = false;
        let (origin, operand) = match ptr.from {
            Source::Parameter => (
                Some(Origin::Parameter(ptr.slot.context("unnamed parameter")?)),
                None,
            ),
            Source::Literal => (Some(Origin::Literal), None),
            Source::Borrow => {
                let k = event(proof, at, |a| matches!(a, Borrow { .. } | Lend { .. }))?;
                if matches!(h.events[k].action, Lend { .. }) {
                    let borrow = proof.loans.lent.get(&k).context("missing temporary loan")?;
                    ensure!(
                        location(&proof.loans.instructions, k)? == borrow.reserve,
                        "wrong temporary address"
                    );
                    (None, Some(k))
                } else {
                    (Some(Origin::Issue(k)), Some(k))
                }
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
            Source::Call => {
                let k = event(
                    proof,
                    at,
                    |a| matches!(a, Call { result, .. } if result.is_reference()),
                )?;
                (Some(Origin::Result(k)), Some(k))
            }
            Source::Local(l) | Source::Slice(l) | Source::Conversion(l) => {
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
                r.slot == slot && Some(r.origin) == origin && seen.insert(receipt),
                "wrong reference origin"
            );
            value.name = Some((slot, receipt));
            // A let inspection includes any type ascription. A write
            // with no subsequent use can itself be the last demand.
            let needs = issues(h, &r.origin)?;
            if !needs.is_empty() {
                let end = if let Some(last) = ptr.used {
                    last_use(proof, last, slot, receipt)?
                } else {
                    receipt
                };
                ensure!(receipt <= end, "use before reference receipt");
                held.push(Holding {
                    start: receipt,
                    end,
                    by: Holder::Named { slot, receipt },
                    issues: chain(h, needs)?,
                    departure: future.departure(proof, ptr.local, end),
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
fn operands(proof: &Proof, locals: &BTreeMap<usize, Value>, held: &mut Vec<Holding>) -> Result<()> {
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
        raw.arguments.len() == h.shared.arguments.len() + raw.lent.len()
            && raw
                .arguments
                .keys()
                .all(|k| h.shared.arguments.contains_key(k) != raw.lent.contains_key(k)),
        "missing compiler operand"
    );
    for (&operand, w) in &h.shared.arguments {
        let call = w.call;
        let end = h.events[..call]
            .iter()
            .rposition(|e| !matches!(e.action, EndTemporary { .. }))
            .context("missing completion")?;
        let at = calls.get(&call).context("missing call instruction")?;
        let print = matches!(
            h.events[call].action,
            Call {
                format: Some(_),
                ..
            }
        );
        ensure!(
            operand < end
                && matches!(h.events[end].action, Complete { call: k } if k == call)
                && (print || end + 1 == call && dates.points[end] == dates.points[call])
                && location(dates, end)? == *at,
            "wrong completion"
        );
        held.push(Holding {
            start: operand,
            end,
            by: Holder::Argument { operand, call },
            issues: chain(h, &w.issues)?,
            departure: None,
        });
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
            let start = first.max(issue);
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

// A compiler StorageDead is a primary effect. It must correspond
// to exactly one public retirement at the closing brace of this name.
// An earlier final use can release a restriction before this limit.
fn retirements(file: &File, f: &Function, proof: &Proof) -> Result<BTreeMap<Slot, Id>> {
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
    ensure!(retired.len() == total, "extra retirement");
    Ok(retired)
}

// A holder matters between its receipt and its last demand. Keep
// repeated occurrences. Clip each public link separately, including
// when its pointer disappears before a child receives the address.
fn gaps(h: &History, held: &[Holding], retired: &BTreeMap<Slot, Id>) -> Result<()> {
    for g in &h.gaps {
        ensure!(g.active.len() == g.slots.len(), "wrong holder columns");
        let mut due = BTreeMap::<Slot, Vec<Demand>>::new();
        for v in held {
            if g.cut <= v.start {
                continue;
            }
            let live = match v.departure {
                Some(n) => {
                    let t = &h.turns[n];
                    g.cut < t.start || g.cut == t.start && g.first <= t.fork.test.last
                }
                None => g.cut <= v.end,
            };
            if !live {
                continue;
            }
            for &issue in &v.issues {
                let owner = h.shared.loans[&issue].owner;
                if !retired.get(&owner).is_some_and(|&end| end < g.cut) {
                    due.entry(owner)
                        .or_default()
                        .push(Demand { issue, by: v.by });
                }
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

// For a call follow its written head to its own final delimiter,
// leaving outer grouping in the expression span. A let inspection
// can instead follow the final brace of an initializer block.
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
        DropThrough { target, .. } => {
            let next = events[id + 1..]
                .iter()
                .position(|e| {
                    matches!(
                        e.action, Store { target: p, .. } if p == target
                    )
                })
                .context("missing installation through a pointer")?;
            id + 1 + next
        }
        _ => id,
    };
    let k = match events[receipt].action {
        Complete { call } if call > receipt => call,
        Read { .. } | Load { .. } | Mention { .. } | Retire { .. } | Build { .. } => receipt,
        Write {
            input: Input::From(k),
            ..
        }
        | Store {
            input: Input::From(k) | Input::Computed(k),
            ..
        } if k < receipt => k,
        Store {
            target,
            input: Input::Constant,
            ..
        } => return Ok(target.token.first),
        _ => bail!("missing source for a loan end"),
    };
    match events[k].action {
        Call { path, .. }
            if k > 0 && matches!(events[k-1].action, Complete { call } if call == k) =>
        {
            let site = file
                .range(path.start, dates.parts[k])
                .context("call extent")?;
            super::super::end_row(file, site, path.start)
        }
        Read { source, .. } | Borrow { source, .. } | Mention { source, .. } => {
            Ok(source.token.first)
        }
        // The checked producer supplies the value even when a drop
        // or a private transfer intervenes. Listing checks the end
        // of each explicit load against its source star. Retirement
        // dates were independently checked against StorageDead.
        Load { .. } | Compute { .. } | Build { .. } | Call { .. } | Retire { .. } => {
            Ok(events[k].row)
        }
        _ => bail!("undated delivery"),
    }
}

fn ends(file: &File, proof: &Proof, held: &[Holding], retired: &BTreeMap<Slot, Id>) -> Result<()> {
    let h = &proof.observed;
    let dates = &proof.loans.instructions;
    // A receipt can follow completion at the very same instruction.
    // Of operands consumed together, the last evaluated one supplies
    // the representative. Every operand still needs a link.
    let mut last = BTreeMap::<Id, &Holding>::new();
    for v in held {
        for &issue in &v.issues {
            let old = last.entry(issue).or_insert(v);
            if (old.until(h), old.by) < (v.until(h), v.by) {
                *old = v;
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
    let mut expected = Vec::with_capacity(last.len());
    for (k, v) in last {
        let slot = h.shared.loans[&k].owner;
        let (mut point, mut by) = (v.until(h), v.by);
        if let Some(&d) = retired.get(&slot) {
            if (d, usize::MAX) < point {
                by = Holder::Storage {
                    slot,
                    last: match v.departure {
                        Some(turn) => history::Requirement::Entrance { turn },
                        None => history::Requirement::Use(point.0),
                    },
                };
                point = (d, usize::MAX);
            }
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
        let storage = matches!(by, Holder::Storage { .. });
        let date = if let Some(n) = turn.filter(|_| !storage) {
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
                "wrong last use of a loan (due {by:?} after {after}, received {end:?})"
            );
            let date = dates.points[after];
            ensure!(
                location(dates, after)? == edge.after
                    && if storage {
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
        order.push((date, !storage, k));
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
    let locals = names(proof, future, &mut held)?;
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
        let write = event(proof, date, |a| {
            matches!(a, Write { target, input: Input::From(k) }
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
        held.push(Holding {
            start: call,
            end: write,
            by: Holder::Element { call },
            issues: chain(h, issues(h, &Origin::Result(call))?)?,
            departure: None,
        });
    }
    for e in &h.events {
        if let Write {
            target,
            input: Input::From(k),
        } = e.action
        {
            if h.shared.results.contains_key(&k) && !f.bindings[target.slot].ty.is_reference() {
                ensure!(copies.contains(&k), "missing element read");
            }
        }
    }
    // The return local supplies one more possible holder. A
    // reborrow delivered to the caller must never get a local end.
    if matches!(f.result, Kind::Mutable(_)) {
        let output = locals.get(&0).context("missing return place")?;
        let k = output.operand.context("missing returned borrow")?;
        let Borrow {
            source,
            receipt,
            access,
        } = h.events[k].action
        else {
            bail!("mutable return without a reborrow");
        };
        ensure!(
            output.origin == Some(Origin::Issue(k))
                && output.name.is_none()
                && !output.slice
                && h.shared.returned == Some(k)
                && h.shared.loans.len() == 1
                && access.through
                && access.kind == BorrowKind::Mutable
                && source.slot < f.parameters
                && f.bindings[source.slot].ty == f.result
                && matches!(h.events[receipt].action, Enter{slot} if slot==source.slot)
                && matches!(h.events.last().map(|e| &e.action),Some(Return{input:Input::From(id)}) if *id==k)
                && h.gaps.iter().all(|g| g.cut <= k)
                && raw.returned_parameter(source.slot, k),
            "wrong mutable return"
        );
    } else {
        ensure!(h.shared.returned.is_none(), "unpromised mutable loan");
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
    operands(proof, &locals, &mut held)?;
    contents(proof, &mut held)?;
    let retired = retirements(file, f, proof)?;
    ends(file, proof, &held, &retired)?;
    gaps(h, &held, &retired)
}
