//! Rustc-only loan checks. No support, selected atoms, or producer verdicts
//! enter the walk. The subject names a candidate loan, checked against
//! both the NLL dump and the independently extracted issue relation.
use super::*;

type Roots = BTreeMap<u32, BTreeSet<Loc>>;

pub(super) fn roots(b: &Body, local: u32) -> Roots {
    let mut out = Roots::new();
    loop {
        let n = out.len();
        for (&k, loan) in &b.borrows {
            let Some(base) = loan.base else { continue };
            if out.contains_key(&k) || !b.issued.contains(&(k, loan.at)) {
                continue;
            }
            if base != local && !out.values().any(|reads| reads.contains(&loan.at)) {
                continue;
            }
            let holders = b.holders(k);
            let Some(region) = b.regions.get(&loan.region) else {
                continue;
            };
            let reads = region
                .iter()
                .copied()
                .filter(|at| {
                    !b.fake_reads.contains(at)
                        && b.mir
                            .steps
                            .get(at)
                            .is_some_and(|s| s.uses.iter().any(|i| holders.contains(i)))
                })
                .collect();
            out.insert(k, reads);
        }
        if out.len() == n {
            return out;
        }
    }
}
pub(super) fn advance(b: &Body, loans: &Roots, at: Loc, st: &mut State) {
    for &k in loans.keys() {
        let loan = &b.borrows[&k];
        if at == loan.at && !st.started {
            st.pending.insert(k);
        } else if at == loan.at || !b.regions[&loan.region].contains(&at) || b.killed.contains(&(k, at)) {
            st.pending.remove(&k);
        }
    }
}

// A loan may be in a region after a merge without ever having been
// issued on this path. Keep those two facts separate.
#[derive(Clone, Default, Hash, PartialEq, Eq)]
struct Visit {
    issued: bool,
    // A mutable loan of the holder itself can let a callee replace
    // its contents. A mutable reborrow of *h alone cannot change h.
    addresses: BTreeSet<u32>,
    escaped: bool,
    sibling_origin: Option<Loc>,
    bypass: bool,
    alternate: bool,
    closed: bool,
    mutable: bool,
    sibling: bool,
    shared: BTreeSet<u32>,
    field: Option<u32>,
    replaced: bool,
    // Reborrows of *h taken while h still designates this lender.
    // Later argument evaluation can overwrite h without changing them.
    reserved: BTreeSet<u32>,
    last_store: Option<Loc>,
    // Positive provenance only. Forget calls, unknown values and joins
    // within aggregates, rather than inferring a lender from a debug name.
    roots: BTreeMap<u32, u32>,
    indirect: BTreeMap<u32, u32>,
    live: bool,
    defined: bool,
    used: bool,
    outcome: Option<&'static str>,
    choices: BTreeMap<Loc, u32>,
    inputs: BTreeMap<u32, u32>,
}

// Only a normal SwitchInt edge is executable. A falseEdge's
// imaginary target identifies the failed pattern, never a path by
// itself. Require the matching arm to lead directly to this issue.
fn pattern_switch(g: &Graph<'_>, issue: Loc) -> Option<(Loc, u32)> {
    g.switches.iter().find_map(|(&at, s)| {
        if !s.option || s.value.is_some() {
            return None;
        }
        let shim = s.target(1)?;
        let other = s.target(0)?;
        (g.b.mir.imaginary.get(&shim) == Some(&other) && g.edges.get(&shim)?.1.as_slice() == [(issue.0, 0)])
            .then_some((at, other))
    })
}

// Two real assignments of distinct projected places to the same
// reference binding immediately before a common join. A claim on
// matching the pattern as a whole must cover both.
fn sibling_origins(g: &Graph<'_>, issue: Loc) -> BTreeSet<Loc> {
    let b = g.b;
    let store = &b.mir.steps[&issue];
    let Some(dst) = operand(store, "Store") else {
        return BTreeSet::new();
    };
    let borrowed = |s: &Step| {
        s.operands
            .iter()
            .find(|(_, r, _)| r.ends_with("Borrow"))
            .map(|(l, _, p)| (*l, p.clone()))
    };
    let join = &g.edges[&issue.0].1;
    b.borrows
        .values()
        .filter_map(|l| {
            let alt = &b.mir.steps[&l.at];
            (l.at.0 != issue.0
                && join.len() == 1
                && &g.edges.get(&l.at.0)?.1 == join
                && operand(alt, "Store") == Some(dst)
                && borrowed(alt)
                    .zip(borrowed(store))
                    .is_some_and(|((a, p), (b, q))| a == b && p != q))
            .then_some(l.at)
        })
        .collect()
}

// These are implications about one loan, not assertions that it was
// taken. A path on which a particular holder received that loan must
// also have issued it. Prove the stronger release over all issuing paths.
// A counterexample to that stronger statement alone cannot refute a
// holder-qualified claim.
#[derive(Clone, Copy, Debug)]
struct Release<'a> {
    holder: Option<&'a str>,
    borrow: &'a str,
}

impl<'a> Release<'a> {
    fn parse(text: &'a str) -> Option<Self> {
        if let Some(head) =
            text.strip_suffix(" ends here on the paths where it was made, so that loan no longer restricts access")
        {
            let (holder, borrow) = match head.split_once("'s ") {
                Some((h, b)) => (Some(h), b),
                None => (
                    None,
                    head.strip_prefix("the ")
                        .or_else(|| head.strip_prefix("The "))
                        .or_else(|| head.strip_prefix("This "))
                        .or_else(|| head.strip_prefix("this "))?,
                ),
            };
            return Some(Self { holder, borrow });
        }
        if let Some(head) = text
            .strip_prefix("On the paths that gave ")
            .and_then(|s| s.strip_suffix(", that borrow ends here"))
        {
            let (h, borrow) = head.split_once(" an ").or_else(|| head.split_once(" a "))?;
            return Some(Self {
                holder: Some(h),
                borrow,
            });
        }
        if let Some(head) = text
            .strip_prefix("Any ")
            .or_else(|| text.strip_prefix("any "))
            .and_then(|s| s.strip_suffix(" still holds ends here"))
        {
            let (borrow, h) = head.split_once(" that ")?;
            return Some(Self {
                holder: Some(h),
                borrow,
            });
        }
        let condition = text.strip_prefix("On paths where ")?;
        if let Some((h, tail)) = condition.split_once(" still holds ") {
            let borrow = tail.strip_suffix(", that borrow ends here")?;
            return Some(Self {
                holder: Some(h),
                borrow: borrow.strip_prefix("an ").or_else(|| borrow.strip_prefix("a "))?,
            });
        }
        if let Some(head) = condition.strip_prefix("this ") {
            let borrow = head
                .strip_suffix(" was made, it ends here; that loan no longer restricts access")
                .or_else(|| head.strip_suffix(" was made, it ends here"))?;
            return Some(Self { holder: None, borrow });
        }
        if let Some((h, tail)) = condition.split_once(" holds this ") {
            let (borrow, when) = tail.split_once(", it ends ")?;
            if when == "here"
                || when.starts_with("when ")
                    && (when.ends_with(" is dropped")
                        || when.ends_with(
                            " is dropped: its destructor can use this reference before the replacement is installed",
                        ))
            {
                return Some(Self {
                    holder: Some(h),
                    borrow,
                });
            }
        }
        let (h, tail) = condition.split_once("'s shared reference relies on the ")?;
        let borrow = tail
            .strip_suffix(", that borrow ends here")
            .or_else(|| tail.strip_suffix(", that borrow ends here because the reference is no longer used"))?;
        borrow.starts_with("mutable borrow of ").then_some(Self {
            holder: Some(h),
            borrow,
        })
    }

    // Check the words against the independent issue, including its
    // mutability. The holder may be a field of the local, and need
    // not be the column on which the release is drawn.
    fn matches(self, b: &Body, k: u32, base: u32) -> bool {
        let (kind, place) = self
            .borrow
            .split_once(" of ")
            .map_or((self.borrow, None), |(k, p)| (k, Some(p)));
        let issue = &b.mir.steps[&b.borrows[&k].at];
        let role = match kind {
            "shared borrow" | "immutable borrow" => "SharedBorrow",
            "mutable borrow" => "Borrow",
            _ => return false,
        };
        issue.operands.iter().any(|(l, r, p)| {
            *l == base
                && r == role
                && place.is_none_or(|place| {
                    b.mir.names.get(l).is_some_and(|n| {
                        issue
                            .projection
                            .as_ref()
                            .map_or_else(|| place == n, |(_, field)| place == format!("{n}.{field}"))
                            || p.contains('*') && place == format!("the data behind {n}")
                    })
                })
        }) && self.holder.is_none_or(|h| {
            let root = h.split('.').next().unwrap();
            b.holders(k).iter().any(|i| {
                b.mir
                    .numbered
                    .get(i)
                    .or_else(|| b.mir.names.get(i))
                    .is_some_and(|n| n == root)
                    && (h == root
                        || relations::installed(&b.mir, b.borrows[&k].at, *i, h).is_some())
            })
        })
    }
}

// A CFG bypass is not a concrete counterexample when its selector
// contradicts a reaching constant, or depends on an opaque call. Replay
// only negative witnesses. This refinement can withdraw a counterexample,
// never certify the opposite: the walk may have merged other prefixes.
fn branch_limit(g: &Graph<'_>, path: &[u32]) -> Option<&'static str> {
    #[derive(Clone, Copy)]
    enum Value {
        Known(u128),
        Opaque,
        Projected,
    }
    let mut values = BTreeMap::new();
    let mut fields = BTreeMap::<u32, BTreeMap<u32, Value>>::new();
    let mut uncertainty = None;
    for pair in path.windows(2) {
        let bb = pair[0];
        let term = g.edges[&bb].0;
        for (&at, s) in g.b.mir.steps.range((bb, 0)..=term) {
            if let Some(sw) = g.switches.get(&at) {
                let l = operand(s, "Move").or_else(|| operand(s, "Copy"));
                match l.and_then(|l| values.get(&l)) {
                    Some(Value::Known(n))
                        if u32::try_from(*n)
                            .ok()
                            .and_then(|v| sw.target(v))
                            .is_some_and(|t| t != pair[1]) =>
                    {
                        return Some("counterexample contradicts reaching constant")
                    }
                    Some(Value::Opaque) => uncertainty = Some("counterexample depends on call result"),
                    Some(Value::Projected) => return Some("unresolved projected discriminant"),
                    _ => {}
                }
            }
            let store = operand(s, "Store");
            let source = s.stmt.split_once(" = ").and_then(|(_, rhs)| {
                if rhs.starts_with("copy ") {
                    operand(s, "Copy")
                } else if rhs.starts_with("move ") {
                    operand(s, "Move")
                } else {
                    None
                }
            });
            let mut aggregate = source.and_then(|l| fields.get(&l).cloned());
            let mut value = s
                .value
                .map(Value::Known)
                .or_else(|| source.and_then(|l| values.get(&l).copied()));
            if s.flag == "option" {
                value = s
                    .operands
                    .iter()
                    .find(|(_, r, _)| r == "Inspect")
                    .and_then(|(l, _, p)| {
                        if whole(p, *l) {
                            return values.get(l).copied();
                        }
                        Some(
                            s.projection
                                .as_ref()
                                .and_then(|(f, _)| fields.get(l)?.get(f).copied())
                                .unwrap_or(Value::Projected),
                        )
                    });
            } else if s.flag.starts_with("int ") && s.uses.iter().any(|l| matches!(values.get(l), Some(Value::Opaque)))
            {
                value = Some(Value::Opaque);
            } else if !s.fields.is_empty() {
                aggregate = Some(
                    s.fields
                        .iter()
                        .filter_map(|&(i, l)| Some((i, *values.get(&l)?)))
                        .collect(),
                );
            }
            for (l, r, _) in &s.operands {
                if matches!(
                    r.as_str(),
                    "Store" | "Call" | "Borrow" | "RawBorrow" | "SetDiscriminant" | "AsmOutput"
                ) {
                    values.remove(l);
                    fields.remove(l);
                }
            }
            if let Some(l) = store {
                if let Some(v) = value {
                    values.insert(l, v);
                }
                if let Some(fs) = aggregate {
                    fields.insert(l, fs);
                }
            }
            if let Some(l) = operand(s, "Call") {
                values.insert(l, Value::Opaque);
            }
        }
    }
    uncertainty
}

// A conditional end still needs a possible issuing arm. For a direct
// constructor -> test, follow the actual tag, excluding re-entry to the
// switch. No inference from source spelling or alternative order.
fn excluded_arm(g: &Graph<'_>, issue: Loc, o: &Obs) -> Option<String> {
    let via = o.start.via?;
    let sw = g.switches.get(&via)?;
    if !sw.option || g.edges[&issue.0].1 != [(via.0, 0)] {
        return None;
    }
    let steps = &g.b.mir.steps;
    let discr = operand(&steps[&via], "Move").or_else(|| operand(&steps[&via], "Copy"))?;
    let (&tag, read) = steps
        .range((via.0, 0)..via)
        .rev()
        .find(|(_, s)| s.defs.contains(&discr))?;
    let local = operand(read, "Inspect")?;
    if read.flag != "option" || steps.range((via.0, 0)..via).any(|(_, s)| s.defs.contains(&local)) {
        return None;
    }
    let (&store, ctor) = steps
        .range(issue..g.edges[&issue.0].0)
        .rev()
        .find(|(_, s)| s.defs.contains(&local))?;
    let value = u32::try_from(ctor.value?).ok()?;
    if ctor.flag != "aggregate" || operand(ctor, "Store") != Some(local) {
        return None;
    }
    let taken = sw.target(value)?;
    let mut todo = vec![taken];
    let mut seen = BTreeSet::new();
    if taken == o.start.at.0 {
        return None;
    }
    while let Some(bb) = todo.pop() {
        if bb == via.0 {
            return None;
        }
        if seen.insert(bb) {
            todo.extend(g.edges.get(&bb)?.1.iter().map(|e| e.0));
        }
    }
    Some(format!(
        "{} {} -> {} {} -> bb{taken}, not bb{}",
        fmt(store),
        ctor.stmt,
        fmt(tag),
        read.stmt,
        o.start.at.0
    ))
}

// Check the assignment independently of the NLL kill. The move must
// store the very temporary borrowed through this slot (possibly after
// another reborrow at the join). A switch can exclude the other input.
fn self_store(g: &Graph<'_>, issue: Loc, base: u32, o: &Obs, qualifier: &str) -> Option<Verdict> {
    let steps = &g.b.mir.steps;
    let at = o.start.via?;
    let src = &steps[&issue];
    let dst = &steps[&at];
    let temp = operand(src, "Store")?;
    // NLL renumbers region annotations independently at each use.
    // Compare the typed local and projection, never the printed type.
    let (local,path,_) = dst.dest.as_ref()?;
    if *local != base || path.contains('?') || src.operation != "ref"
        || !src.inputs.iter().any(|i| i.local == base && i.path.strip_suffix('*') == Some(path)) {
        return None;
    }
    let arg = operand(dst, "Move")?;
    let evidence = format!("{} {} -> {} {}", fmt(issue), src.stmt, fmt(at), dst.stmt);
    if issue.0 == at.0 && issue.1 + 1 == at.1 && temp == arg && qualifier.is_empty() {
        return Some(Verdict::Pass(evidence));
    }
    if at.1 == 0 || g.edges[&issue.0].1 != [(at.0, 0)] || issue.1 + 1 != g.edges[&issue.0].0 .1 {
        return None;
    }
    let join = &steps[&(at.0, 0)];
    if operand(join, "Store") != Some(arg)
        || !join
            .operands
            .iter()
            .any(|(i, r, p)| *i == temp && r == "Borrow" && p == &format!("(*_{temp})"))
        || steps
            .range((at.0, 1)..at)
            .any(|(_, s)| s.defs.contains(&arg) || s.defs.contains(&base))
    {
        return None;
    }
    for (&test, sw) in &g.switches {
        if !sw.boolean || sw.value.is_some() {
            continue;
        }
        for (val, label) in [(0, "On the Else path"), (1, "On the If path")] {
            if sw.target(val) != Some(issue.0) {
                continue;
            }
            let other = sw.target(1 - val)?;
            if g.edges[&other].1 != [(at.0, 0)] {
                continue;
            }
            let alt = steps
                .range((other, 0)..g.edges[&other].0)
                .find(|(_, s)| operand(s, "Store") == Some(temp))?
                .1;
            if !steps
                .range((other, 0)..g.edges[&other].0)
                .any(|(_, s)| s.operands.iter().any(|(i, r, _)| r == "Borrow" && *i != base))
                || steps
                    .range((other, 0)..g.edges[&other].0)
                    .any(|(_, s)| s.uses.contains(&base))
            {
                continue;
            }
            let proof = format!(
                "{} {} -> {evidence} via {}. Other arm: {}",
                fmt(test),
                steps[&test].stmt,
                join.stmt,
                alt.stmt
            );
            return Some(if qualifier == label {
                Verdict::Pass(proof)
            } else if qualifier.is_empty() {
                Verdict::Fail(format!("assignment bypasses reborrow: {proof}"))
            } else {
                Verdict::Skip("unmatched assignment arm")
            });
        }
    }
    None
}

// A kill through an address does not invalidate a separately stored
// reference. Require a use before any redefinition in the same block.
fn kept_after_write(b: &Body, issue: Loc, base: u32, o: &Obs, text: &str) -> Option<Verdict> {
    let at = o.start.via?;
    let src = &b.mir.steps[&issue];
    let dst = &b.mir.steps[&at];
    let kept = operand(src, "Store")?;
    let name = b.mir.names.get(&kept)?;
    let slot = b.mir.names.get(&base)?;
    if issue.0 != at.0
        || o.start.at.0 != at.0
        || at >= o.start.at
        || issue >= at
        || !src
            .operands
            .iter()
            .any(|(i, r, p)| *i == base && r == "Borrow" && p == &format!("(*(*_{base}))"))
        || !dst
            .operands
            .iter()
            .any(|(i, r, p)| *i == base && r == "Store" && p == &format!("(*_{base})"))
    {
        return None;
    }
    let (&later, read) = b.mir.steps.range(o.start.at..=(at.0, u32::MAX)).find(|(_, s)| {
        s.operands
            .iter()
            .any(|(i, r, p)| *i == kept && matches!(r.as_str(), "Copy" | "Move") && p.contains('*'))
    })?;
    if b.mir
        .steps
        .range((issue.0, issue.1 + 1)..later)
        .any(|(_, s)| s.defs.contains(&kept))
    {
        return None;
    }
    let proof = format!(
        "{} {} -> {} {} -> {} {}",
        fmt(issue),
        src.stmt,
        fmt(at),
        dst.stmt,
        fmt(later),
        read.stmt
    );
    if text.starts_with(&format!("{name}'s mutable borrow ends")) {
        return Some(Verdict::Fail(format!(
            "derived reference used after slot write: {proof}"
        )));
    }
    (text == format!("The borrow checker stops tracking this loan through the data behind {slot}.")
        || text==format!("Giving *{slot} another reference ends the borrow checker's loan of the data behind *{slot}, but {name} still holds its reference and uses it later: what *{slot} pointed to stays borrowed through {name}."))
    .then_some(Verdict::Pass(proof))
}

// A bb with a loop-carried assignment can still be reached before
// the first issue. Look for a direct first-visit counterexample. Only
// follow a straight entry prefix, then the Some edge of Iterator::next.
// Reject any escape or write that could have filled the empty slot.
fn empty_stop(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record) -> Option<String> {
    let [o] = obs else { return None };
    if c.template != "borrow.continues"
        || !g.valid(o)
        || !r
            .text
            .starts_with("A reference here is no longer used, but the borrow checker still tracks the borrow")
        || !matches!(r.qualifier.as_str(), "" | "On the path that runs the loop's body")
    {
        return None;
    }
    let issue = witness::loc(c.subject.issue.as_deref()?)?;
    let at = o.start.at;
    let h = c.subject.binding;
    let steps = &g.b.mir.steps;
    let src = steps.get(&issue)?;
    if at.0 != issue.0
        || at >= issue
        || !src.operands.iter().any(|(l, role, p)| {
            role == "SharedBorrow"
                && p == &format!("(*_{l})")
                && g.b
                    .mir
                    .names
                    .get(l)
                    .is_some_and(|name| r.text.ends_with(&format!("the data behind {name} stays borrowed.")))
                && c.subject
                    .origin
                    .as_ref()
                    .is_none_or(|v| v["local"].as_u64() == Some(*l as u64))
        })
    {
        return None;
    }
    let mut path = Vec::new();
    let mut bb = 0;
    let mut init = None;
    let mut iter = false;
    let mut enters = false;
    while !path.contains(&bb) {
        path.push(bb);
        let (last, succ) = g.edges.get(&bb)?;
        let end = if bb == at.0 { at } else { *last };
        for (&p, s) in steps.range((bb, 0)..=end) {
            if p == at {
                break;
            }
            if init.is_none() && s.stmt.starts_with("StorageLive(") {
                continue;
            }
            if s.defs.contains(&h) {
                if s.flag != "aggregate"
                    || s.value != Some(0)
                    || !s.stmt.ends_with("::None;")
                    || operand(s, "Store") != Some(h)
                {
                    return None;
                }
                init = Some(p);
            }
            if s.operands
                .iter()
                .any(|(l, role, _)| *l == h && !matches!(role.as_str(), "Store" | "Inspect" | "Copy"))
            {
                return None;
            }
        }
        if bb == at.0 && enters {
            let p = init?;
            return Some(format!(
                "empty on first visit via {path:?}: {} {} -> {} before {} {}",
                fmt(p),
                steps[&p].stmt,
                fmt(at),
                fmt(issue),
                src.stmt
            ));
        }
        if let [next] = succ.as_slice() {
            iter = steps[last].stmt.contains(" as std::iter::Iterator>::next(");
            bb = next.0;
        } else {
            let sw = g.switches.get(last)?;
            if !iter || !sw.option || sw.target(1) != Some(at.0) {
                return None;
            }
            enters = true;
            bb = at.0;
        }
    }
    None
}

// The hidden iterator is initialized by a move of the into_iter
// result. Require a single such definition and a single static read,
// the receiver borrow feeding next. Check the region at that use and
// at the call on every visit, independently of the loop's trip count.
pub(super) fn iterator_use(g: &Graph<'_>, k: u32, issue: Loc) -> Option<String> {
    let b = g.b;
    let steps = &b.mir.steps;
    let region = b.regions.get(&b.borrows.get(&k)?.region)?;
    let tmp = operand(&steps[&issue], "Store")?;
    let (call, next) = g.edges.get(&issue.0)?;
    let [to] = next.as_slice() else {
        return None;
    };
    if *call != (issue.0, issue.1 + 1)
        || !steps[call].stmt.contains(" as std::iter::IntoIterator>::into_iter(")
        || operand(&steps[call], "Move") != Some(tmp)
    {
        return None;
    }
    let result = operand(&steps[call], "Call")?;
    let (&init, mv) = steps
        .range(*to..=g.edges[&to.0].0)
        .find(|(_, s)| operand(s, "Move") == Some(result))?;
    let storage = operand(mv, "Store")?;
    if !b.holders(k).contains(&storage) {
        return None;
    }
    let mut reads = steps
        .iter()
        .filter(|(p, s)| **p != init && !b.fake_reads.contains(p) && s.operands.iter().any(|(i, _, _)| *i == storage));
    let (&read, borrow) = reads.next()?;
    if reads.next().is_some() || operand(borrow, "Borrow") != Some(storage) {
        return None;
    }
    let receiver = operand(borrow, "Store")?;
    let reborrow = steps.get(&(read.0, read.1 + 1))?;
    let at = g.edges[&read.0].0;
    if at.1 != read.1 + 2
        || !reborrow
            .operands
            .iter()
            .any(|(l, r, p)| *l == receiver && r == "Borrow" && p == &format!("(*_{receiver})"))
        || operand(&steps[&at], "Move")? != operand(reborrow, "Store")?
        || !steps[&at].stmt.contains(" as std::iter::Iterator>::next(")
        || ![issue, *call, init, read, at].iter().all(|p| region.contains(p))
    {
        return None;
    }
    Some(format!(
        "{} {} -> {} {} -> {} {} -> {} {} in '?{}",
        fmt(*call),
        steps[call].stmt,
        fmt(init),
        mv.stmt,
        fmt(read),
        borrow.stmt,
        fmt(at),
        steps[&at].stmt,
        b.borrows[&k].region
    ))
}

// Follow the compiler's real predecessors. A unique predecessor is
// important here: an inner loop must not reuse the same iterator item.
fn predecessor(g: &Graph<'_>, bb: u32) -> Option<Loc> {
    let mut incoming = g.edges.values().filter(|(_, edges)| edges.contains(&(bb, 0)));
    let at = incoming.next()?.0;
    incoming.next().is_none().then_some(at)
}

pub(super) fn reaches(g: &Graph<'_>, from: u32, to: u32, avoid: Option<u32>) -> bool {
    let mut todo = vec![from];
    let mut seen = BTreeSet::new();
    while let Some(bb) = todo.pop() {
        if Some(bb) == avoid || !seen.insert(bb) {
            continue;
        }
        if bb == to {
            return true;
        }
        if let Some((_, edges)) = g.edges.get(&bb) {
            todo.extend(edges.iter().map(|e| e.0));
        }
    }
    false
}

// A release just before its own issue needs a second visit. Prove
// uniqueness independently, tracing a typed constant Range through the
// into_iter move, the next receiver, Some and a scalar comparison.
fn single_visit(g: &Graph<'_>, via: Loc, to: u32) -> Option<String> {
    let m = &g.b.mir;
    let sw = g.switches.get(&via)?;
    let def = |l: u32| {
        let mut ds = m
            .steps
            .iter()
            .filter(|(_, s)| operand(s, "Store") == Some(l) || operand(s, "Call") == Some(l));
        let (&at, s) = ds.next()?;
        ds.next().is_none().then_some((at, s))
    };
    let (cmp, test) = def(operand(&m.steps[&via], "Move")?)?;
    if cmp.0 != via.0 || !test.flag.starts_with("int ") {
        return None;
    }
    let input = operand(test, "Move")?;
    let (copy, mv) = def(input)?;
    let (read, payload) = def(operand(mv, "Copy")?)?;
    let item = payload
        .operands
        .iter()
        .find_map(|(l, r, p)| (r == "Copy" && p.starts_with(&format!("((_{l} as Some).0: "))).then_some(*l))?;
    let mut bb = via.0;
    let mut seen = BTreeSet::new();
    while seen.insert(bb) && bb != read.0 {
        bb = predecessor(g, bb)?.0;
    }
    if bb != read.0 || !seen.contains(&copy.0) {
        return None;
    }
    let tag = predecessor(g, read.0)?;
    if g.switches.get(&tag)?.target(1)? != read.0 {
        return None;
    }
    let (next, call) = def(item)?;
    if predecessor(g, tag.0)? != next || !call.stmt.contains(" as std::iter::Iterator>::next(") {
        return None;
    }
    let (_, reborrow) = def(operand(call, "Move")?)?;
    let receiver = reborrow
        .operands
        .iter()
        .find_map(|(l, r, p)| (r == "Borrow" && p == &format!("(*_{l})")).then_some(*l))?;
    let (borrow, take) = def(receiver)?;
    let iterator = operand(take, "Borrow")?;
    let (init, store) = def(iterator)?;
    let (into, convert) = def(operand(store, "Move")?)?;
    if !convert.stmt.contains(" as std::iter::IntoIterator>::into_iter(")
        || predecessor(g, init.0)? != into
        || g.edges[&into.0].1.iter().any(|e| reaches(g, e.0, into.0, None))
        || m.steps.iter().any(|(&at, s)| {
            at != borrow
                && s.operands.iter().any(|(l, r, _)| {
                    [iterator, item, input, operand(mv, "Copy").unwrap()].contains(l)
                        && matches!(r.as_str(), "Borrow" | "RawBorrow")
                })
        })
    {
        return None;
    }
    let (_, range) = def(operand(convert, "Move")?)?;
    let (lo, hi) = range.range?;
    if hi <= lo || hi - lo > 64 {
        return None;
    }
    let mut only = None;
    for n in lo..hi {
        let choice = comparison(&test.flag, &BTreeMap::from([(input, n)]))?;
        if sw.target(choice as u32)? == to && only.replace(n).is_some() {
            return None;
        }
    }
    Some(format!(
        "{} -> {} -> {} only for {}",
        range.stmt, call.stmt, test.stmt, only?
    ))
}

fn impossible_release(g: &Graph<'_>, issue: Loc, o: &Obs) -> Option<String> {
    let via = o.start.via?;
    let sw = g.switches.get(&via)?;
    let to = o.start.at.0;
    if issue.0 == to && o.start.at < issue && predecessor(g, to)? == via {
        return single_visit(g, via, to);
    }
    let previous = predecessor(g, issue.0)?;
    let first = g.switches.get(&previous)?;
    let l = first.input?;
    if !first.boolean
        || !sw.boolean
        || sw.input != Some(l)
        || g.edges[&issue.0].1 != [(via.0, 0)]
        || g.edges[&via.0].1.iter().any(|e| reaches(g, e.0, via.0, None))
        || g.b.mir.steps.iter().any(|(at, s)| {
            ([issue.0, via.0].contains(&at.0) && s.defs.contains(&l))
                || s.operands
                    .iter()
                    .any(|(i, r, _)| *i == l && matches!(r.as_str(), "Borrow" | "RawBorrow"))
        })
    {
        return None;
    }
    (0..=1)
        .all(|n| first.target(n) != Some(issue.0) || sw.target(n) != Some(to))
        .then(|| format!("opposite outcomes of _{l} at {} and {}", fmt(previous), fmt(via)))
}

// Collect tests that must select this issue. The discriminant
// operand, field projection and alternative destination all come
// from rustc, independently of the producer's branch ids.
fn option_condition(g: &Graph<'_>, base: u32, issue: Loc) -> Option<String> {
    let mut fields = BTreeMap::new();
    for (&at, sw) in &g.switches {
        if !sw.option || at.1 == 0 || reaches(g, 0, issue.0, Some(at.0)) {
            continue;
        }
        let tag = &g.b.mir.steps[&(at.0, at.1 - 1)];
        let Some((field, _)) = &tag.projection else { continue };
        if !tag.operands.iter().any(|(l, r, _)| *l == base && r == "Inspect") {
            continue;
        }
        let selected = |n| Some(reaches(g, sw.target(n)?, issue.0, Some(at.0)));
        let value = match (selected(0)?, selected(1)?) {
            (true, false) => "None",
            (false, true) => "Some",
            _ => continue,
        };
        fields.insert(*field, format!("field {field} is {value}"));
    }
    (!fields.is_empty()).then(|| format!(" when {}", fields.into_values().collect::<Vec<_>>().join(" and ")))
}

// A span can summarise several different loans. Require continuous
// region coverage on every normal route to the displayed boundary,
// including those the renderer excludes. This stronger sufficient
// condition can miss a proof but cannot use exclusions as evidence.
pub(super) fn covered(g: &Graph<'_>, o: &Obs, k: u32) -> bool {
    let [stop] = o.stops.as_slice() else { return false };
    let Some(region) = g.b.regions.get(&g.b.borrows[&k].region) else {
        return false;
    };
    let mut todo = vec![o.start.at];
    let mut seen = BTreeSet::new();
    while let Some(p) = todo.pop() {
        if p == stop.at || !seen.insert(p) {
            continue;
        }
        if !region.contains(&p) || g.b.killed.contains(&(k, p)) {
            return false;
        }
        let (last, next) = &g.edges[&p.0];
        if p != *last {
            todo.push((p.0, p.1 + 1));
        } else {
            todo.extend(next);
        }
    }
    !seen.is_empty()
}

fn holder_span(g: &Graph<'_>, o: &Obs, base: u32, k: u32, text: &str) -> Option<String> {
    let b = g.b;
    let m = &b.mir;
    let noun = if m.bindings.get(&base)?.resource { "resource" } else { "value" };
    let name = m.names.get(&base)?;
    let at = b.borrows[&k].at;
    let s = &m.steps[&at];
    if let Some(list) = text.strip_prefix(&format!("{name}'s {noun} is being shared by one or more variables. {name} stays borrowed while any of these holders still uses a borrow of it: ")) {
        let (first,second) = list.split_once(" and ")?;
        let loans: Vec<_> = b.borrows.iter().filter_map(|(&id,l)| {
            (l.base == Some(base) && b.issued.contains(&(id,l.at)) &&
                operand(&m.steps[&l.at],"SharedBorrow")==Some(base)).then_some(id)
        }).collect();
        if !loans.contains(&k) || ![first,second].iter().all(|&who| loans.iter().any(|&id|
            b.holders(id).iter().any(|h| m.names.get(h).is_some_and(|n| n==who)))) { return None; }
        let live = loans.iter().find(|&&id| {
            let issued = b.borrows[&id].at;
            !reaches(g,0,o.start.at.0,Some(issued.0)) &&
                (issued.0 != o.start.at.0 || issued <= o.start.at) && covered(g,o,id)
        })?;
        return Some(format!("{} {} -> {first}/{second}; bw{live} covers span",fmt(at),s.stmt));
    }
    let h = operand(s, "Store")?;
    let who = m.names.get(&h)?;
    if text != format!("{name}'s {noun} stays mutably borrowed during iteration. While the iterator or a reference it yielded keeps the borrow live, {name} can't be used. {name} stays borrowed while {who} is in use") ||
        operand(s,"Borrow")!=Some(base) || !covered(g,o,k) || reaches(g,0,o.start.at.0,Some(at.0)) {return None;}
    let holders = b.holders(k);
    let region = b.regions.get(&b.borrows[&k].region)?;
    let read = m.steps.iter().find(|(p, t)| {
        region.contains(p)
            && t.operands
                .iter()
                .any(|(i, r, p)| *i == h && r == "SharedBorrow" && p == &format!("(*_{h})"))
    })?;
    let next = m.steps.iter().find(|(p, t)| {
        region.contains(p)
            && t.stmt.contains(" as std::iter::Iterator>::next(")
            && operand(t, "Call").is_some_and(|item| holders.contains(&item))
            && !reaches(g, 0, o.start.at.0, Some(p.0))
    })?;
    Some(format!("{} -> {} -> {}", s.stmt, read.1.stmt, next.1.stmt))
}

// A call can retarget an exposed slot. Verify the new, weaker
// explanation using the NLL subset relation, without inferring which
// reference the callee stored.
fn possible_source(g: &Graph<'_>, o: &Obs, h: u32, k: u32, r: &surface::Record) -> Option<String> {
    let b = g.b;
    let m = &b.mir;
    let via = o.start.via?;
    let name = m.names.get(&h)?;
    let issue = b.borrows[&k].at;
    let lender = m.names.get(&b.borrows[&k].base?)?;
    if !b.holders(k).contains(&h) {
        return None;
    }
    let exit = &m.steps[&g.edges.get(&o.start.at.0)?.0];
    if r.qualifier == "On the path inside this macro invocation that panics"
        && r.text
            == format!(
                "{}, the borrow checker includes this loan among the possible sources of {name}.",
                r.qualifier
            )
        && g.switches.contains_key(&via)
        && exit.expansion
        && exit.flag == "diverges"
        && exit.stmt.contains("panicking::panic")
    {
        return Some(format!(
            "{} -> _{h}, {} -> {}",
            m.steps[&issue].stmt, m.steps[&via].stmt, exit.stmt
        ));
    }
    if !r.qualifier.is_empty() {
        return None;
    }
    let (sources, tail) = r
        .text
        .strip_prefix("The borrow checker considers ")?
        .split_once(" possible sources for ")?;
    let (field, end) = tail.split_once("; ")?;
    let prior = field.strip_prefix("the earlier reference in ");
    let field = prior.unwrap_or(field);
    // "Earlier" requires two installations, not just a projected
    // assignment. The first one must follow this particular issue.
    if prior.is_some() {
        let stores: Vec<_> = m.steps.iter().filter(|(&at, s)| {
            s.dest.as_ref().is_some_and(|d| d.0 == h)
                && reaches(g, issue.0, at.0, None) && (issue.0 != at.0 || issue < at)
                && reaches(g, at.0, via.0, None) && (at.0 != via.0 || at <= via)
        }).map(|(&at, _)| at).collect();
        if !stores.iter().any(|a| stores.iter().any(|z| {
            if a.0 == z.0 { a < z } else { reaches(g, a.0, z.0, None) }
        })) {
            return None;
        }
    }
    let (a, z) = sources.split_once(" and ")?;
    if !field.starts_with(&format!("{name}."))
        || ![a, z].contains(&lender.as_str())
        || end != format!("neither stays borrowed through {field} after this.")
    {
        return None;
    }
    let mut proof = Vec::new();
    for src in [a, z] {
        let (_, l) = b.borrows.iter().find(|&(&id, l)| {
            l.base.and_then(|x| m.names.get(&x)).is_some_and(|n| n == src)
                && b.issued.contains(&(id, l.at))
                && b.holders(id).contains(&h)
                && b.regions
                    .get(&l.region)
                    .is_some_and(|rs| rs.contains(&via) && !rs.contains(&o.start.at))
        })?;
        proof.push(m.steps[&l.at].stmt.clone());
    }
    Some(format!("{proof:?} -> _{h}, regions end after {}", fmt(via)))
}

fn exposed_constant(g: &Graph<'_>, h: u32, o: &Obs, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let name = m.names.get(&h)?;
    if text
        != format!(
        "{name} no longer uses its current reference. A mutable borrow of {name} can change which reference it holds."
    ) {
        return None;
    }
    let (_, store) = m
        .steps
        .iter()
        .find(|(p, s)| p.0 == 0 && operand(s, "Store") == Some(h) && s.stmt.contains(" = const \""))?;
    let (p, t) = m
        .steps
        .iter()
        .find(|(p, s)| p.0 == 0 && operand(s, "Borrow") == Some(h))?;
    if *p >= o.start.at
        || m.steps.iter().any(|(&at, s)| {
            s.uses.contains(&h)
                && (if at.0 == o.start.at.0 {
                    at >= o.start.at
                } else {
                    reaches(g, o.start.at.0, at.0, None)
                })
        })
    {
        return None;
    }
    Some(format!(
        "{} -> {}; no read after {}",
        store.stmt,
        t.stmt,
        fmt(o.start.at)
    ))
}

fn reserved_field(g: &Graph<'_>, base: u32, o: &Obs, text: &str) -> Option<Verdict> {
    let b = g.b;
    let m = &b.mir;
    let name = m.names.get(&base)?;
    let (place, who) = text
        .strip_prefix("The borrow checker keeps ")?
        .strip_suffix(" is in use.")?
        .split_once(" borrowed while ")?;
    for (&k, l) in &b.borrows {
        let s = &m.steps[&l.at];
        if l.base != Some(base)
            || !b.issued.contains(&(k, l.at))
            || !b.regions[&l.region].contains(&o.start.at)
            || !s.operands.iter().any(|(i, r, _)| *i == base && r == "Borrow")
        {
            continue;
        }
        let Some((_, field)) = &s.projection else { continue };
        let tmp = operand(s, "Store")?;
        let (call, t) = m.steps.iter().find(|(p, t)| {
            b.regions[&l.region].contains(p)
                && operand(t, "Call")
                    .and_then(|d| m.names.get(&d))
                    .is_some_and(|n| n == who)
                && operand(t, "Move") == Some(tmp)
        })?;
        let h = operand(t, "Call")?;
        if !b.holders(k).contains(&h)
            || !m.steps.iter().any(|(p, t)| {
                b.regions[&l.region].contains(p)
                    && reaches(g, call.0, p.0, None)
                    && t.uses.contains(&h)
                    && !b.fake_reads.contains(p)
            })
        {
            continue;
        }
        let proof = format!("{} {} -> {} {}", fmt(l.at), s.stmt, fmt(*call), t.stmt);
        if place == format!("{name}.{field}") {
            return Some(Verdict::Pass(proof));
        }
    }
    None
}

// A direct Option::as_ref preserves the tag. Prove the whole chain
// in one block, then follow Some through rustc's false-edge shim to
// the unique closure store. Do not infer a tag from an arbitrary call.
fn some_capture(g: &Graph<'_>, issue: Loc, base: u32, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let source = &m.steps[&issue];
    let capture = m.steps.get(&(issue.0, issue.1 + 1))?;
    if operand(source, "Borrow") != Some(base)
        || !capture.stmt.contains(" = {closure@")
        || operand(capture, "Move")? != operand(source, "Store")?
    {
        return None;
    }
    let noun = if m.bindings.get(&base)?.resource { "resource" } else { "value" };
    let name = m.names.get(&base)?;
    let closure = m.names.get(&operand(capture, "Store")?)?;
    if text
        != format!("{name}'s {noun} is mutably borrowed by {closure}; {name} can't be used while the borrow is live.")
    {
        return None;
    }
    let shim = predecessor(g, issue.0)?;
    let switch = predecessor(g, shim.0)?;
    let sw = g.switches.get(&switch)?;
    if !sw.option || sw.target(1)? != shim.0 || g.edges[&shim.0].1.as_slice() != [(issue.0, 0)] {
        return None;
    }
    let tag = m.steps.get(&(switch.0, switch.1.checked_sub(1)?))?;
    let call = predecessor(g, switch.0)?;
    let convert = &m.steps[&call];
    if !convert.stmt.contains(" = std::option::Option::<")
        || !convert.stmt.contains(">::as_ref(")
        || operand(convert, "Call")? != operand(tag, "Inspect")?
    {
        return None;
    }
    let borrow = m.steps.get(&(call.0, call.1.checked_sub(1)?))?;
    if operand(convert, "Move")? != operand(borrow, "Store")? {
        return None;
    }
    let input = operand(borrow, "SharedBorrow")?;
    let (_, init) = m
        .steps
        .range((call.0, 0)..call)
        .rev()
        .find(|(_, s)| s.defs.contains(&input))?;
    if init.flag != "aggregate" || init.value != Some(1) || !init.stmt.contains(" = std::option::Option::<") {
        return None;
    }
    Some(format!(
        "{} -> {} -> {} -> {}",
        init.stmt, convert.stmt, source.stmt, capture.stmt
    ))
}

// Only certify a projected stop when even the entire enclosing
// local is unread from here on. On sibling spans require a real read
// through the aggregate on the other arm while the region is live.
fn projected_stop(g: &Graph<'_>, o: &Obs, k: u32, h: u32, text: &str) -> Option<String> {
    let b = g.b;
    let m = &b.mir;
    let name = m.names.get(&h)?;
    let l = &b.borrows[&k];
    let region = b.regions.get(&l.region)?;
    if !b.holders(k).contains(&h) {
        return None;
    }
    let at = o.start.at;
    let read = |p: Loc, s: &Step| s.uses.contains(&h) && !b.fake_reads.contains(&p);
    // A holder dot can state the conditional end separately from the stop.
    let stop = text.strip_prefix("If this borrow is still live, it ends here. ").unwrap_or(text);
    if let Some(field) = stop
        .strip_prefix("If ")?
        .strip_suffix(" held this borrow, it doesn't use it again on this path.")
    {
        // Reads after a fresh aggregate store belong to a new
        // generation. Only cut a loop at an unconditional whole store
        // following the issue, with no read of h before the store.
        let fresh = m
            .steps
            .range(l.at..=g.edges[&l.at.0].0)
            .find(|(&p, s)| read(p, s) || operand(s, "Store") == Some(h))
            .and_then(|(_, s)| (s.flag == "aggregate" && operand(s, "Store") == Some(h)).then_some(l.at.0));
        if field.starts_with(&format!("{name}."))
            && region.contains(&o.start.via?)
            && !region.contains(&at)
            && !m.steps.iter().any(|(&p, s)| {
                read(p, s) && (p.0 == at.0 && p >= at || g.edges[&at.0].1.iter().any(|t| reaches(g, t.0, p.0, fresh)))
            })
        {
            return Some(format!(
                "{} -> {} outside region, no later read of this _{h}",
                m.steps[&l.at].stmt,
                fmt(at)
            ));
        }
    }
    None
}

fn loop_stop(g: &Graph<'_>, o: &Obs, k: u32, h: u32, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let via = o.start.via?;
    let at = o.start.at;
    let sw = g.switches.get(&via)?;
    let l = &g.b.borrows[&k];
    let region = g.b.regions.get(&l.region)?;
    let name = m.names.get(&h)?;
    let field = text.strip_prefix("If this borrow is still live, it ends here. If ")?
        .strip_suffix(" held this borrow, it doesn't use it again on this path.")?;
    if !field.starts_with(&format!("{name}.")) || !g.b.holders(k).contains(&h)
        || !sw.option || sw.target(1)? != at.0 || !reaches(g, at.0, via.0, None)
        || !region.contains(&via) || region.contains(&at) {
        return None;
    }
    let (_, tag) = m.steps.range((via.0,0)..via).rev().find(|(_,s)| s.flag == "option")?;
    let next = m.steps.values().find(|s| s.operation.ends_with("::Iterator::next")
        && operand(s,"Call").is_some_and(|l| tag.uses.contains(&l)))?;
    let (_, first) = m.steps.range(at..=g.edges[&at.0].0).find(|(_,s)|
        s.uses.contains(&h) || operand(s, "Store") == Some(h))?;
    if first.uses.contains(&h) || operand(first, "Store") != Some(h) { return None }
    Some(format!("{} -> {} outside bw{k}, then {}", next.stmt, fmt(at), first.stmt))
}

fn sibling_read(g: &Graph<'_>, o: &Obs, k: u32, h: u32, text: &str) -> Option<String> {
    let b = g.b;
    let l = &b.borrows[&k];
    let name = b.mir.names.get(&h)?;
    let at = o.start.at;
    let sw = g.switches.get(&at)?;
    let (yes, no) = (sw.target(1)?, sw.target(0)?);
    if !sw.boolean
        || !b.holders(k).contains(&h)
        || !relations::sibling(g, l.at, h, name, text, at)
        || !o.stops.iter().any(|s| s.via == Some(at) && s.at.0 == no)
    {
        return None;
    }
    let mut other = None;
    for (&p, s) in &b.mir.steps {
        if !s.uses.contains(&h) || b.fake_reads.contains(&p) {
            continue;
        }
        if reaches(g, yes, p.0, None) {
            return None;
        }
        if reaches(g, no, p.0, None) && b.regions[&l.region].contains(&p) {
            other = Some(s);
        }
    }
    Some(format!(
        "{} -> {} -> {}",
        b.mir.steps[&l.at].stmt, b.mir.steps[&at].stmt, other?.stmt
    ))
}

// The newly worded caller sentence is about the last read of a
// reference value, not a particular synthetic BorrowIndex. Follow
// copies through a tuple back to reference arguments. Require every
// defining path to originate there and a final reborrow into the call.
fn caller_copy(g: &Graph<'_>, h: u32, o: &Obs, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let name = m.names.get(&h)?;
    if text
        != format!(
            "If {name} holds a reference derived from the caller's borrow, this is its last use of that reference."
        )
    {
        return None;
    }
    let via = o.start.via?;
    let call = &m.steps[&via];
    let prev = m.steps.get(&(via.0, via.1.checked_sub(1)?))?;
    if operand(call, "Move")? != operand(prev, "Store")?
        || !prev
            .operands
            .iter()
            .any(|(i, r, p)| *i == h && r == "SharedBorrow" && p == &format!("(*_{h})"))
        || m.steps
            .iter()
            .any(|(&p, s)| s.uses.contains(&h) && reaches(g, o.start.at.0, p.0, None))
    {
        return None;
    }
    let mut pending = vec![h];
    let mut checked = BTreeSet::new();
    let mut args = BTreeSet::new();
    while let Some(i) = pending.pop() {
        if !checked.insert(i) {
            continue;
        }
        if (1..=m.args).contains(&i) && m.refs.contains(&i) {
            args.insert(i);
            continue;
        }
        let mut defined = false;
        for s in m.steps.values() {
            if operand(s, "Call") == Some(i) || operand(s, "Borrow") == Some(i) {
                return None;
            }
            if operand(s, "Store") != Some(i) {
                continue;
            }
            let mut inputs = s
                .operands
                .iter()
                .filter(|(_, r, _)| matches!(r.as_str(), "Copy" | "Move" | "SharedBorrow"))
                .peekable();
            inputs.peek()?;
            pending.extend(inputs.map(|(j, _, _)| *j));
            defined = true;
        }
        if !defined {
            return None;
        }
    }
    (!args.is_empty()).then(|| format!("args {args:?} -> _{h} -> {} -> {}", prev.stmt, call.stmt))
}

// A successful literal pattern followed by a boolean guard. Both
// switches must select the observed block through their true edges.
fn guarded_arm(g: &Graph<'_>, o: &Obs, q: &str) -> Option<Scope> {
    let guard = predecessor(g, o.start.at.0)?;
    let cond = g.switches.get(&guard)?;
    let shim = predecessor(g, guard.0)?;
    let pattern = predecessor(g, shim.0)?;
    let tag = g.switches.get(&pattern)?;
    let cmp = predecessor(g, pattern.0)?;
    let s = &g.b.mir.steps[&cmp];
    if !cond.boolean
        || !tag.boolean
        || cond.target(1)? != o.start.at.0
        || tag.target(1)? != shim.0
        || cond.source.is_empty()
        || !g.b.mir.imaginary.contains_key(&shim.0)
        || operand(s, "Call")? != operand(&g.b.mir.steps[&pattern], "Move")?
        || !s.stmt.contains(" = <str as std::cmp::PartialEq>::eq(")
        || !s.stmt.contains(&format!(", const {})", tag.source))
        || q != format!("On the {} if {} path", tag.source, cond.source)
    {
        return None;
    }
    Some(Scope {
        tests: vec![(pattern, shim.0), (guard, o.start.at.0)],
        ..Scope::default()
    })
}

// A replacement drop and a fresh store separate two generations of
// the holder. Follow the normal route from the issue to the last use
// and require both the replacement and a read of the new value.
fn replacement_use(g: &Graph<'_>, o: &Obs, k: u32, base: u32, text: &str) -> Option<String> {
    let b = g.b;
    let m = &b.mir;
    let noun = if m.bindings.get(&base)?.resource { "resource" } else { "value" };
    let name = m.names.get(&base)?;
    let who=text.strip_prefix(&format!("{name}'s {noun} is no longer immutably borrowed. The borrow checker tracks this borrow until the last use of the replacement value in "))?.strip_suffix(" here.")?;
    let l = &b.borrows[&k];
    let h = b
        .holders(k)
        .into_iter()
        .find(|i| m.names.get(i).is_some_and(|n| n == who))?;
    let region = b.regions.get(&l.region)?;
    let via = o.start.via?;
    if !region.contains(&via) || region.contains(&o.start.at) {
        return None;
    }
    let mut bb = l.at.0;
    let mut seen = BTreeSet::new();
    let mut replacement = None;
    let mut read = None;
    while seen.insert(bb) {
        let (term, succ) = &g.edges[&bb];
        let end = if bb == via.0 { via } else { *term };
        for (&p, s) in m.steps.range((bb, 0)..=end) {
            if bb == l.at.0 && p < l.at {
                continue;
            }
            if !region.contains(&p) {
                return None;
            }
            if s.flag == "replace" && operand(s, "Drop") == Some(h) {
                let [next] = succ.as_slice() else { return None };
                let store = &m.steps[next];
                if operand(store, "Store") != Some(h) {
                    return None;
                }
                replacement = Some((&s.stmt, &store.stmt));
                read = None;
            }
            if replacement.is_some()
                && s.uses.contains(&h)
                && !b.fake_reads.contains(&p)
                && operand(s, "Drop") != Some(h)
            {
                read = Some(&s.stmt);
            }
        }
        if bb == via.0 {
            if m.steps.iter().any(|(&p, s)| {
                s.uses.contains(&h)
                    && operand(s, "Drop") != Some(h)
                    && !b.fake_reads.contains(&p)
                    && reaches(g, o.start.at.0, p.0, None)
            }) {
                return None;
            }
            return Some(format!(
                "{} -> {:?} -> {} -> {}",
                m.steps[&l.at].stmt,
                replacement?,
                read?,
                fmt(via)
            ));
        }
        let [next] = succ.as_slice() else { return None };
        bb = next.0;
    }
    None
}

// "While it holds this borrow" requires evidence that this particular
// loan reached the holder. Accept only a straight chain of local stores
// within the issuing block. An opaque call or projected store cannot
// certify the assignment. Check the region cut on the exact store edge.
fn unused_reference(g: &Graph<'_>, k: u32, binding: u32, o: &Obs, text: &str) -> Option<String> {
    let b = g.b;
    let loan = &b.borrows[&k];
    let region = &b.regions[&loan.region];
    let store = o.start.via?;
    if store.0 != loan.at.0 || store < loan.at || region.contains(&o.start.at) {
        return None;
    }
    let mut prev = None;
    for (&at, step) in b.mir.steps.range(loan.at..=store) {
        let (dst, path, ty) = step.dest.as_ref()?;
        let [input] = step.inputs.as_slice() else { return None };
        if !region.contains(&at) || path != "_" || !matches!(ty.as_str(), "shared" | "mut") {
            return None;
        }
        if let Some(src) = prev {
            if input.local != src || !matches!((step.operation.as_str(), input.path.as_str()), ("ref", "_*") | ("use", "_")) {
                return None;
            }
        } else if step.operation != "ref" {
            return None;
        }
        prev = Some(*dst);
    }
    let holder = prev?;
    if binding != holder && Some(binding) != loan.base { return None; }
    let name = b.mir.names.get(&holder)?;
    if text != format!("{name} isn't used while it holds this borrow, so the borrow ends right away.") {
        return None;
    }
    // Check the value, not just the binding. Subsequent uses after
    // a whole reassignment are uses of the next generation.
    let mut todo = vec![o.start.at];
    let mut seen = BTreeSet::new();
    while let Some(at) = todo.pop() {
        if !seen.insert(at) { continue; }
        let s = b.mir.steps.get(&at)?;
        if !b.fake_reads.contains(&at) && s.operands.iter().any(|(l, role, _)| {
            *l == holder && !(role == "Store" && matches!(&s.dest, Some((_, p, _)) if p == "_"))
        }) {
            return None;
        }
        if !s.dest.as_ref().is_some_and(|(l, p, _)| *l == holder && p == "_") {
            todo.extend(b.succ.get(&at).into_iter().flatten().copied());
        }
    }
    Some(format!("{} -> {}: unused _{holder}, region ends before {}", b.mir.steps[&loan.at].stmt, b.mir.steps[&store].stmt, fmt(o.start.at)))
}

#[path = "counterexamples.rs"]
mod counterexamples;

pub(super) fn judge(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Verdict {
    use Verdict::*;
    let b = g.b;
    let k = c.subject.loan.unwrap();
    let h = c.subject.binding;
    let Some(loan) = b.borrows.get(&k) else {
        if let [o] = obs {
            if let Some(proof) = endpoint::shared_call(g, c, o, r) {
                return Pass(proof);
            }
        }
        if let ("borrow.last_holder", [o]) = (c.template.as_str(), obs) {
            if g.valid(o) {
                if r.text.ends_with(" uses this borrow for the last time here.") {
                    if let Some(proof) = c.subject.issue.as_deref().and_then(witness::loc)
                        .and_then(|at| counterexamples::other_argument(g, h, at))
                    {
                        return Fail(proof);
                    }
                }
                if r.qualifier.is_empty() {
                    if let Some(proof) = caller_copy(g, h, o, &r.text) {
                        return Pass(proof);
                    }
                }
            }
        }
        if let ("borrow.stops", [o]) = (c.template.as_str(), obs) {
            if r.qualifier.is_empty() {
                if let Some(proof) = exposed_constant(g, h, o, &r.text) {
                    return Pass(proof);
                }
            }
        }
        return empty_stop(g, c, obs, r).map(Fail).unwrap_or(Skip("synthetic loan"));
    };
    if c.subject.issue.as_deref().and_then(witness::loc) != Some(loan.at) || !b.issued.contains(&(k, loan.at)) {
        return Skip("unidentified issue");
    }
    let Some(base) = loan.base else {
        return Skip("no borrowed place");
    };
    if c.subject.origin.as_ref().and_then(|v| v["local"].as_u64()) != Some(base as u64) {
        return Skip("origin mismatch");
    }
    if !obs.iter().all(|o| g.valid(o)) {
        return Skip("invalid loan observation");
    }
    let Some(region) = b.regions.get(&loan.region) else {
        return Skip("no region");
    };
    let issue = loan.at;
    let dest = operand(&b.mir.steps[&issue], "Store");
    if c.template == "borrow.end" {
        for o in obs {
            if let Some(proof) = impossible_release(g, issue, o) {
                return Fail(format!("infeasible prior issue at {}: {proof}", fmt(issue)));
            }
        }
    }
    if let ("borrow.end", [o]) = (c.template.as_str(), obs) {
        if r.qualifier.is_empty() && c.stated.force == "Universal" && c.stated.asserted.is_empty() {
            if let Some(proof) = endpoint::prove(g, k, h, o, &r.text) {
                return Pass(proof);
            }
        }
        if r.qualifier.is_empty() && r.text.ends_with("so the borrow ends right away.") {
            if let Some(proof) = unused_reference(g, k, h, o, &r.text) {
                return Pass(proof);
            }
        }
        if let Some(name) = r
            .text
            .trim_end_matches('.')
            .strip_suffix(" now holds the reborrow through its previous reference")
        {
            if h != base || b.mir.names.get(&base).map(String::as_str) != name.split('.').next() {
                return Skip("reborrow slot");
            }
            return self_store(g, issue, base, o, &r.qualifier).unwrap_or(Skip("unresolved reborrow store"));
        }
        if b.killed.contains(&(k, o.start.via.unwrap_or(issue))) {
            if let Some(v) = kept_after_write(b, issue, base, o, &r.text) {
                return v;
            }
        }
    }
    if c.template=="borrow.continues" && h==base && r.qualifier.is_empty()
        && r.text=="The for loop's iterator keeps this borrow live until the loop ends, or, on a path that leaves through a break, until the iterator's last use."
        && obs.iter().all(|o|o.start.at==issue) {
        return iterator_use(g,k,issue).map(Pass).unwrap_or(Skip("unresolved iterator use"));
    }
    let chain = c.template == "borrow.chain_origin";
    let dead_note = c.template == "borrow.already_over";
    let stroke = c.template == "borrow.in_use";
    let received = c.template == "borrow.received";
    if let [o] = obs {
        // The Some successor of Iterator::next is also a loop entry.
        // Only the current generation stops here. A whole assignment
        // must precede any subsequent use on this edge.
        if c.template == "borrow.stops" && r.qualifier == "On the path that runs the loop's body" {
            if let Some(proof) = loop_stop(g, o, k, h, &r.text) {
                return Pass(proof);
            }
        }
        if r.qualifier.is_empty() {
            let extra = match c.template.as_str() {
                "borrow.origin" if h == base && o.start.at == issue => some_capture(g, issue, base, &r.text),
                "borrow.end" if h == base && r.text.contains("last use of the replacement value in ") => {
                    // A valid end by itself cannot certify the replacement or its holder.
                    return replacement_use(g, o, k, base, &r.text)
                        .map(Pass)
                        .unwrap_or(Skip("unproven replacement use"));
                }
                "borrow.other_path" => sibling_read(g, o, k, h, &r.text),
                "borrow.stops" => projected_stop(g, o, k, h, &r.text),
                _ => None,
            };
            if let Some(proof) = extra {
                return Pass(proof);
            }
        }
        if stroke && h == base && r.qualifier.is_empty() {
            if let Some(proof) = holder_span(g, o, base, k, &r.text) {
                return Pass(proof);
            }
        }
        if matches!(c.template.as_str(), "borrow.end" | "borrow.held") {
            if let Some(proof) = possible_source(g, o, h, k, r) {
                return Pass(proof);
            }
        }
        if h == base && c.template == "borrow.end" && r.qualifier.is_empty() {
            if let Some(v) = reserved_field(g, base, o, &r.text) {
                return v;
            }
        }
    }
    if c.template == "borrow.other_path" {
        return Skip("sibling span requires reborrow flow");
    }
    if let [o] = obs {
        let at = o.start.at;
        let s = &b.mir.steps[&at];
        let src = &b.mir.steps[&issue];
        let names = &b.mir.names;
        let subject = names.get(&base);
        if chain && at == issue && h == base && r.qualifier.is_empty() {
            if let Some(proof) = relations::chain(g, base, issue, &r.text) {
                return Pass(proof);
            }
        }
        // Unlike a row-level path assertion the new wording names the
        // exact write. Verify an actual access and a dead region there.
        if dead_note
            && r.qualifier.is_empty()
            && r.text.starts_with("By this write, ")
            && dest == Some(h)
            && subject.zip(names.get(&h)).is_some_and(|(l, n)| {
                r.text == format!("By this write, {n}'s borrow of {l} is already over. The reference is no longer used.")
                    && relations::no_more_reads(g, h, at)
            })
            && s.operands
                .iter()
                .any(|(i, r, p)| *i == base && whole(p, *i) && matches!(r.as_str(), "Borrow" | "Store"))
            && g.switches.is_empty()
        {
            if region.contains(&at) {
                return Fail(format!("loan still live at write: {} {}", fmt(at), s.stmt));
            }
            let mut bb = 0;
            let mut seen = BTreeSet::new();
            let mut issued = false;
            while seen.insert(bb) {
                if bb == at.0 && (issued || bb == issue.0 && issue < at) {
                    return Pass(format!(
                        "{} {} -> {} {} outside '?{}",
                        fmt(issue),
                        src.stmt,
                        fmt(at),
                        s.stmt,
                        loan.region
                    ));
                }
                issued |= bb == issue.0;
                let [next] = g.edges[&bb].1.as_slice() else { break };
                bb = next.0;
            }
        }
    }
    let shared_capture = stroke
        && r.text.contains(" stays mutably borrowed while closure ")
        && r.text.contains(" holds a shared reborrow.");
    if stroke {
        // A single shared reborrow moved into the displayed closure
        // cannot be its claimed mutable capture. Only diagnose at the
        // actual closure store, with no arm exclusions to resolve.
        let [o] = obs else {
            return Skip("compound holder span");
        };
        let at = o.start.at;
        let s = &b.mir.steps[&at];
        let shared = at.1.checked_sub(1).and_then(|i| b.mir.steps.get(&(at.0, i)));
        if !o.arms.is_empty()
            || !r.qualifier.is_empty()
            || o.start.phase != Phase::AfterNormal
            || !s.stmt.contains(" = {closure@")
            || s.flag != "aggregate"
            || !operand(s, "Store").and_then(|l| b.mir.names.get(&l)).is_some_and(|n| {
                r.text.contains(&format!("mutably borrowed by closure {n};"))
                    || shared_capture
                        && b.mir.names.get(&base).is_some_and(|owner| b.mir.bindings.get(&base).is_some_and(|binding|
                            binding.resource && r.text==format!("{owner}'s resource stays mutably borrowed while closure {n} holds a shared reborrow. {owner} can't be used until the mutable borrow ends")))
                        && operand(&b.mir.steps[&issue], "Borrow") == Some(base)
            })
            || s.operands
                .iter()
                .filter(|(_, r, _)| matches!(r.as_str(), "Move" | "Copy"))
                .count()
                != 1
            || !shared.is_some_and(|t| {
                operand(t, "Store").is_some_and(|l| operand(s, "Move") == Some(l))
                    && t.operands
                        .iter()
                        .any(|(i, r, p)| r == "SharedBorrow" && Some(*i) == dest && p == &format!("(*_{i})"))
            })
        {
            return Skip("holder span requires value flow");
        }
    }
    // A 'before it can turn out false' assertion includes an earlier
    // boolean test whose true edge reaches the binding via falseEdge
    // and whose false edge goes directly to the same failure target.
    let early = chain
        .then(|| {
            g.switches.iter().find_map(|(&at, s)| {
                if !s.boolean || s.value.is_some() {
                    return None;
                }
                let shim = s.target(1)?;
                let other = s.target(0)?;
                (b.mir.imaginary.get(&shim) == Some(&other) && g.edges.get(&shim)?.1.as_slice() == [(issue.0, 0)])
                    .then_some((at, other))
            })
        })
        .flatten();
    if chain
        && (early.is_none()
            || !r.text.contains(" before it can turn out false")
            || !r.qualifier.is_empty()
            || !dest.and_then(|i| b.mir.names.get(&i)).is_some_and(|n| {
                r.text
                    .split_once(" before it can turn out false")
                    .is_some_and(|(t, _)| t.ends_with(&format!(" and {n}")))
            }))
    {
        return Skip("compound condition scope");
    }
    if dead_note
        && (!r.text.contains(" isn't used again, so ")
            || !r.text.ends_with("only on the other paths.")
            || dest != Some(h)
            || g.switches.len() > 1)
    {
        return Skip("write path scope");
    }
    let qualified_write = dead_note
        && b.mir.names.get(&h).zip(b.mir.names.get(&base)).is_some_and(|(n,l)|
            r.text == format!("{n} isn't used again, so {n}'s borrow of {l} is already over here; {l} stays borrowed only on the other paths."))
        && matches!(r.qualifier.as_str(), "On the If path" | "On the Else path")
        && g.switches.len() == 1
        && g.switches.iter().any(|(p, sw)| {
            sw.boolean
                && sw.value.is_none()
                && obs.iter().all(|o| {
                    sw.target(u32::from(r.qualifier == "On the If path")) == Some(o.start.at.0)
                        && !region.contains(&o.start.at)
                        && b.mir.steps[&o.start.at]
                            .operands
                            .iter()
                            .any(|(l, r, _)| *l == base && r == "Borrow")
                })
                && sw.target(u32::from(r.qualifier != "On the If path")).is_some_and(|bb| {
                    region.contains(p)
                        && b.mir
                            .steps
                            .range((bb, 0)..=g.edges[&bb].0)
                            .any(|(at, s)| region.contains(at) && s.uses.contains(&h) && !b.fake_reads.contains(at))
                })
        });
    let matching = r.qualifier == "If the pattern matches" && c.template == "borrow.origin";
    let siblings = if matching || received && r.qualifier.is_empty() {
        sibling_origins(g, issue)
    } else {
        BTreeSet::new()
    };
    // An alternative-specific statement applies just at that issue,
    // not on the sibling which assigns the other projection. Verify the
    // printed tuple field against the actual typed borrow operand.
    if r.text.contains(" in this alternative")
        && matches!(r.qualifier.as_str(), "On the If path" | "On the Else path")
        && g.switches.len() == 1
        && g.switches.values().all(|sw| {
            sw.boolean
                && sw
                    .target(u32::from(r.qualifier == "On the If path"))
                    .is_some_and(|bb| reaches(g, bb, issue.0, None))
        })
    {
        return Fail(format!("arm already identified by {} at {}", r.qualifier, fmt(issue)));
    }
    if (r.text.contains(" in this alternative") || r.text.contains(" when field "))
        && (matching || r.qualifier.is_empty())
    {
        let siblings = sibling_origins(g, issue);
        let condition = option_condition(g, base, issue);
        let line = r
            .text
            .strip_prefix(&format!("{}: ", r.qualifier))
            .unwrap_or(&r.text)
            .replacen(condition.as_deref().unwrap_or(" in this alternative"), "", 1);
        if siblings.is_empty() || !obs.iter().all(|o| o.start.at == issue) {
            return Skip("unresolved projection alternatives");
        }
        let src = &b.mir.steps[&issue];
        let Some((_, _, p)) = src.operands.iter().find(|(i, r, _)| *i == base && r == "SharedBorrow") else {
            return Skip("alternative borrow kind");
        };
        let Some(field) = p
            .trim_start_matches('(')
            .strip_prefix(&format!("_{base}."))
            .and_then(|s| s.split_once(':'))
            .map(|p| p.0)
            .filter(|x| x.parse::<u32>().is_ok())
        else {
            return Skip("nested alternative field");
        };
        let Some(who) = dest.and_then(|d| b.mir.names.get(&d)) else {
            return Skip("unknown alternative binding");
        };
        if p.contains(" as Some)") {
            let Some(expected) = condition else {
                return Skip("unresolved tuple tests");
            };
            if !r.text.contains(&expected) || line.contains(" when field ") || line.contains(" in this alternative") {
                return Fail(format!(
                    "ambiguous projection at {}: {} requires{expected}",
                    fmt(issue),
                    src.stmt
                ));
            }
        }
        let ok = if received {
            dest == Some(h) && p.contains(" as Some)") && relations::tuple_inputs(&b.mir,base).is_some_and(|tuple|
                line.trim_end_matches('.')==format!("{who} immutably borrows the Some payload of field {field} of the temporary created by {tuple}"))
        } else {
            h == base && b.mir.names.get(&base).is_some_and(|n| {
                let place = format!("{n}.{field}");
                let noun = if dest.is_some_and(|d| b.mir.resource.contains(&d)) { "resource" } else { "value" };
                let line = line.trim_end_matches('.');
                // The outer Option need not always contain a resource.
                // The shorter permission is still about the same
                // projected issue and the same discriminant tests.
                line == format!("{place}'s {noun} is immutably borrowed by {who}; {place} is read-only while the borrow is live")
                    || matches!(src.inputs.as_slice(), [i] if i.local == base && i.mode == "shared"
                        && i.path == format!("_.{field}#1.0"))
                        && line == format!("{place}'s value is immutably borrowed by {who}. {place} is read-only while the borrow is live")
            })
        };
        if ok {
            return Pass(format!(
                "{} {} ({field}), alternative {siblings:?}",
                fmt(issue),
                src.stmt
            ));
        }
        return Skip("alternative field wording");
    }
    // A two-arm label ending in the wildcard covers both successors.
    // Require a unique binary switch and the same named destination on
    // the other path before diagnosing an over-broad source attribution.
    let exhaustive = c.template == "borrow.origin"
        && r.qualifier.starts_with("On the ")
        && r.qualifier.ends_with(" and _ paths")
        && g.switches.len() == 1
        && g.switches.values().all(|sw| sw.cases.len() == 2 && sw.value.is_none());
    // Match the displayed condition to rustc's switch source. This
    // asserts only the pattern, not a subsequent Try/branch decision.
    let pattern = r
        .qualifier
        .strip_prefix("If ")
        .and_then(|q| {
            q.split_once(" matches Some(")
                .map(|(_, t)| (1, t))
                .or_else(|| q.split_once(" doesn't match Some(").map(|(_, t)| (0, t)))
        })
        .map(|(value, tail)| (value, format!("Some({tail}")));
    let scope = g.scope(&r.qualifier, false).or_else(|| {
        if exhaustive || matching && !siblings.is_empty() {
            return Some(Scope::default());
        }
        if let Some((value, src)) = &pattern {
            let mut switches = g.switches.iter().filter(|(_, sw)| sw.option && &sw.source == src);
            let (&p, sw) = switches.next()?;
            if switches.next().is_some() {
                return None;
            }
            return Some(Scope {
                tests: vec![(p, sw.target(*value)?)],
                ..Scope::default()
            });
        }
        // The two boolean outcomes together impose no restriction.
        // Individual observations still have to complete.
        if matches!(
            r.qualifier.as_str(),
            "On the If and Else paths" | "On the Else and If paths"
        ) && g.switches.values().any(|s| s.boolean)
        {
            return Some(Scope::default());
        }
        // Validate a displayed branch directly at its MIR successor.
        // For an early residual, require the falseEdge shim and the
        // compiler's Break projection on its real continuation.
        let on_edge = |o: &Obs| {
            let Some(from) = o.start.via else {
                return false;
            };
            let to = o.start.at.0;

            if let Some(sw) = g.switches.get(&from).filter(|s| s.boolean && !s.source.is_empty()) {
                if (0..=1).any(|n| sw.target(n) == Some(to) && r.qualifier == format!("If {} is {}", sw.source, n == 1))
                {
                    return true;
                }
            }
            match r.qualifier.as_str() {
                "If the loop's iterator is exhausted" => {
                    b.mir.steps[&from].stmt.starts_with("falseEdge")
                        && g.edges[&from.0].1 == [o.start.at]
                        && g.switches.iter().any(|(at, sw)| {
                            sw.option
                                && sw.target(0) == Some(from.0)
                                && g.edges.values().any(|(p, succ)| {
                                    succ.contains(&(at.0, 0))
                                        && b.mir.steps[p].stmt.contains(" as std::iter::Iterator>::next(")
                                })
                        })
                }
                "On the path that runs the loop's body" => g.switches.get(&from).is_some_and(|sw| {
                    sw.option
                        && sw.target(1) == Some(to)
                        && g.edges.values().any(|(p, succ)| {
                            succ.contains(&(from.0, 0))
                                && b.mir.steps[p].stmt.contains(" as std::iter::Iterator>::next(")
                        })
                }),
                "On an outgoing branch" => g.switches.contains_key(&from),
                "On the If let path" => g
                    .switches
                    .get(&from)
                    .is_some_and(|s| s.option && s.target(1) == Some(to)),
                "On the None path" | "If the pattern doesn't match" => g
                    .switches
                    .get(&from)
                    .is_some_and(|s| s.option && s.target(0) == Some(to)),
                "On the path inside this macro invocation that panics" => {
                    g.switches.contains_key(&from) && b.mir.steps[&g.edges[&to].0].flag == "diverges"
                }
                "If this match guard fails" => {
                    g.switches
                        .get(&from)
                        .is_some_and(|s| s.boolean && s.target(0) == Some(to))
                        && b.mir.imaginary.values().any(|&bb| g.edges[&to].1.contains(&(bb, 0)))
                }
                q if q.starts_with("On the early-return `?` at ")
                    || q.starts_with("If the `?` at ") && q.ends_with(" returns early") =>
                {
                    b.mir.steps[&from].stmt.starts_with("falseEdge")
                        && b.mir
                            .steps
                            .range(o.start.at..=g.edges[&to].0)
                            .any(|(_, s)| s.stmt.contains(" as Break)"))
                }
                _ => false,
            }
        };
        if let ("borrow.last_holder", [o]) = (c.template.as_str(), obs) {
            if let Some(guard) = guarded_arm(g, o, &r.qualifier) {
                return Some(guard);
            }
        }
        if obs.iter().all(on_edge) {
            return Some(Scope::default());
        }
        // If an edge itself selects the asserted arm, other tests in
        // the function need not be disambiguated.
        let val = match r.qualifier.as_str() {
            "On the If path" => 1,
            "On the Else path" => 0,
            _ => return None,
        };
        obs.iter()
            .all(|o| {
                o.start
                    .via
                    .and_then(|at| g.switches.get(&at))
                    .is_some_and(|sw| sw.boolean && sw.target(val) == Some(o.start.at.0))
            })
            .then(Scope::default)
    });
    let Some(mut scope) = scope.filter(|s| !s.except) else {
        return Skip("unsupported loan qualifier");
    };
    // At an edge that itself decides the displayed condition a
    // previous visit to this loop test imposes no additional constraint.
    scope
        .tests
        .retain(|&(at, to)| !obs.iter().all(|o| o.start.via == Some(at) && o.start.at.0 == to));
    let text = r
        .text
        .strip_prefix(&format!("{}: ", r.qualifier))
        .or_else(|| r.text.strip_prefix(&format!("{}, ", r.qualifier)))
        .unwrap_or(&r.text);
    let text = if dead_note {
        text.strip_prefix("On this path ").unwrap_or(text)
    } else {
        text
    };
    let whole_text = text;
    let text = text.split(". ").next().unwrap().trim_end_matches('.');
    let text = text.split("; on the paths").next().unwrap();
    let text = text.strip_prefix("On this path, ").unwrap_or(text);
    // "If the borrow written at ... is taken" restricts an origin
    // assertion to this issue. Compare the printed position with its
    // exact rustc span only after establishing the loan independently.
    let text = if let Some((pos, body)) = text
        .strip_prefix("If the borrow written at ")
        .and_then(|s| s.split_once(" is taken, "))
    {
        if c.template != "borrow.origin" || b.mir.steps[&issue].written.as_deref() != Some(pos) {
            return Skip("unmatched guarded issue");
        }
        body
    } else {
        text
    };
    // Disambiguated ends carry an exact compiler source span.
    let labelled;
    let text = if let Some((head, tail)) = text
        .split_once(" made at ")
        .filter(|(h, _)| c.template == "borrow.end" && !h.starts_with("For ") && h.contains(" borrow of "))
    {
        let Some((pos, rest)) = tail.split_once(" ends") else {
            return Skip("unknown labelled end");
        };
        if b.mir.steps[&issue].written.as_deref() != Some(pos) {
            return Skip("unmatched release location");
        }
        labelled = format!("{head} ends{rest}");
        &labelled
    } else {
        text
    };
    let scoped_end = text.starts_with("The ")
        && text.contains(" borrow of ")
        && text.ends_with("ends here; that loan no longer restricts access");
    // An unqualified, named end also needs a unique site. A different
    // mandatory issue of the same place and kind exiting on the same
    // edge would otherwise be indistinguishable on this dot.
    if let [o] = obs {
        if let Some(via) = o
            .start
            .via
            .filter(|via| scoped_end && !r.text.contains(" made at ") && !reaches(g, 0, via.0, Some(issue.0)))
        {
            let place = |s: &Step| s.operands.iter().find(|(_, r, _)| r.ends_with("Borrow")).cloned();
            if let Some(other) = b.borrows.iter().find_map(|(&other, l)| {
                (l.at != issue
                    && l.at.0 == issue.0 // only co-issued sites in the same straight-line block
                    && l.base == Some(base)
                    && b.holders(k).contains(&h)
                    && b.holders(other).contains(&h)
                    && place(&b.mir.steps[&l.at]) == place(&b.mir.steps[&issue])
                    && b.mir.steps[&l.at].written != b.mir.steps[&issue].written
                    && !reaches(g, 0, via.0, Some(l.at.0))
                    && b.regions
                        .get(&l.region)
                        .is_some_and(|rs| rs.contains(&via) && !rs.contains(&o.start.at)))
                .then_some(l)
            }) {
                return Fail(format!(
                    "indistinguishable releases at {} and {}",
                    fmt(issue),
                    fmt(other.at)
                ));
            }
        }
    }
    if let ("borrow.end", [o]) = (c.template.as_str(), obs) {
        if text.starts_with("At loop exit the borrow checker still allows for zero iterations,") {
            if let Some(proof) = counterexamples::rejoining_arms(g, o) {
                return Fail(proof);
            }
        }
    }
    if h != base && dest != Some(h)
        && (c.template == "borrow.last_holder" && text.ends_with(" uses this borrow for the last time here")
            || c.template == "borrow.end" && text.contains("this is the borrow of "))
        && counterexamples::installed_result(&b.mir, h)
    {
        if let Some(proof) = counterexamples::lost_issue(g, issue) {
            return Fail(proof);
        }
        if counterexamples::unproven_input(&b.mir, issue, h) {
            return Skip("unresolved call through reassigned reference");
        }
    }
    if let ("borrow.last_holder", [o]) = (c.template.as_str(), obs) {
        if let Some(proof) = counterexamples::changed_slot(g, o, h, text) {
            return Fail(proof);
        }
        if text == format!("{slot} uses this borrow for the last time here")
            && b.mir.names.get(&h).is_some_and(|n| n == slot)
        {
            if let Some(proof) = counterexamples::different_field(g, o, h, base) {
                return Fail(proof);
            }
        }
    }
    // This statement is about tracking through the last use, not the
    // loan selected at runtime. Keep the normal region and use checks.
    let selected = c.template == "borrow.last_holder" && b.mir.names.get(&h).is_some_and(|n|
        text == format!("If this borrow is selected, the borrow checker tracks it until {n}'s last use here"));
    let tracking = c.template == "borrow.end"
        && text
            .strip_prefix("The borrow checker no longer tracks the ")
            .and_then(|s| s.split_once(" through "))
            .is_some_and(|(borrow, h)| {
                Release {
                    holder: Some(h),
                    borrow,
                }
                .matches(b, k, base)
            });
    let guard = (c.template == "borrow.end").then(|| Release::parse(text)).flatten();
    if let Some(release) = guard {
        if !release.matches(b, k, base) {
            return Skip("guarded borrow identity");
        }
        for o in obs {
            if let Some(proof) = excluded_arm(g, issue, o) {
                return Fail(format!("issuing variant excludes end: {proof}"));
            }
        }
        if let Some((_, tail)) = text.split_once(", it ends when ") {
            let Some((owner, _)) = tail.split_once(" is dropped") else {
                return Skip("unknown drop wording");
            };
            if !obs.iter().all(|o| {
                o.start.via.is_some_and(|at| {
                    let step = &b.mir.steps[&at];
                    let old = owner.strip_prefix("the old ");
                    (old.is_none() || step.flag == "replace")
                        && operand(step, "Drop")
                            .and_then(|l| b.mir.names.get(&l))
                            .map(String::as_str)
                            == Some(old.unwrap_or(owner))
                })
            }) {
                return Skip("unmatched holder drop");
            }
        }
    }
    if guard.is_none()
        && !selected
        && !stroke
        && (text.contains(", if ")
            || text.contains("the borrow checker tracks")
                && !(c.template == "borrow.end"
                    && text.contains(" borrow ends; the borrow checker tracks a borrow of ")
                    && text.ends_with(" here")
                    && relations::complete_end(g, k, h, obs, text, whole_text, false).is_some())
            || text.starts_with("If ")
            || text.starts_with("On ")
            || text.starts_with("When ")
            || text.contains("on the paths")
            || text.contains("could ")
            || text.contains(" may ")
            || text.contains(" or ")
            || text.contains("can refer"))
    {
        return Skip("embedded qualification");
    }
    let holder = matches!(
        c.template.as_str(),
        "borrow.held" | "borrow.stops" | "borrow.last_holder"
    );
    let borrower = b.mir.names.get(&h);
    if holder && (!text.contains(slot) || borrower.map(String::as_str) != Some(slot)) {
        return Skip("holder slot");
    }
    let lender = b.mir.names.get(&base);
    let explicit = lender.is_some_and(|name| {
        text.split("borrow of ").skip(1).any(|part| {
            part.trim_start_matches('*')
                .strip_prefix(name)
                .is_some_and(|suffix| suffix.is_empty() || suffix.starts_with([' ', '.', ',', ':', ';']))
        })
    });
    // A "no longer" clause refers to the named lender. Check its
    // loan's end and reject a release directly before issue. An
    // anonymous call end needs the normal return of a MIR call.
    let released = h == base
        && (c.template=="borrow.end" && text.contains(" is no longer ")
            && relations::whole_release(g,k,obs,base,text)
        || lender.is_some_and(|name| {
            ["", "'s resource", "'s value"].iter().any(|noun| {
                ["mutably", "immutably"]
                    .iter()
                    .any(|kind| text == format!("{name}{noun} is no longer {kind} borrowed"))
            })
        }));
    if released && r.text.contains("single lifetime also covered") {
        // A release at this edge cannot establish the extra assertion
        // that the previous reference extended this loan.
        return Skip("lifetime explanation");
    }
    let returned = text.starts_with("This borrow ends when ") && text.ends_with(" returns");
    if returned
        && !obs.iter().all(|o| {
            o.start.via.is_some_and(|p| {
                b.mir.steps[&p].operands.iter().any(|(_, r, _)| r == "Call") && g.edges[&p.0].1.contains(&o.start.at)
            })
        })
    {
        return Skip("no direct call return");
    }
    let call_end = text.starts_with("This is the end of the borrow ") && text.ends_with(" took");
    let call_history = text.starts_with("this was the borrow ") || text.starts_with("This was the borrow ");
    let preparing = text == "The temporary borrow used to prepare the argument ends here";
    let through_read =
        c.template == "borrow.last_holder" && relations::through_read(g, k, h, obs, &r.text);
    let current = through_read || b.mir.names.get(&h).is_some_and(|n| {
        text == format!("The borrow checker tracks this borrow until the last use of the current reference in {n} here")
            || r.text.ends_with(&format!(". The borrow checker kept it borrowed until the last use of the current reference in {n}, because the same lifetime also covered the earlier reference."))
    });
    let until = selected || current
        || b.mir
            .names
            .get(&h)
            .is_some_and(|name| text.ends_with(&format!(" until {name}'s last use here")))
            && (text.starts_with("The borrow checker tracks the immutable borrow of ") && explicit
                || text.starts_with("The borrow checker tracks this borrow until "));
    let ok = match c.template.as_str() {
        "borrow.chain_origin" | "borrow.already_over" | "borrow.in_use" => true,
        "borrow.received" => text.contains(" borrows ") && text.contains("temporary created by"),
        "borrow.origin" => text.contains("borrowed by") && base == h,
        "borrow.end" => {
            tracking
                || preparing
                || until
                || guard.is_some()
                || explicit
                    && (text.contains(" borrow ends") || text.contains(" ends") || text.contains("no longer used"))
                    && !text.starts_with("Assigning ")
                || text.contains("mutable borrow it relies on ends")
                || text.starts_with("This mutable borrow ends")
                || text.starts_with("This shared borrow ends")
                || released
                || returned
                || call_end
                || call_history
        }
        "borrow.held" => text.ends_with("held this borrow"),
        "borrow.stops" => text.contains("doesn't use") || text.contains("stops using"),
        "borrow.continues" => {
            text.contains("borrow continues") || text.contains("borrow stays live") || text.contains("stays borrowed")
        }
        "borrow.last_holder" => {
            until
                || text.contains("uses this borrow for the last time")
                || text.contains("last use at L")
                || text.contains("was last used at L")
                || text.contains("the borrow ends with") && text.contains("one lifetime also covers")
        }
        _ => false,
    };
    if !ok {
        return Skip("unsupported loan wording");
    }
    let carriers = b.holders(k);
    let carries = carriers.contains(&h);
    if let Some((_, source)) = r.text.split_once("The borrow checker includes ") {
        let Some((who, name)) = source.split_once(" among the possible sources of ") else {
            return Skip("unresolved source wording");
        };
        if !lender.is_some_and(|n| n == who)
            || !carriers.iter().any(|i| {
                b.mir
                    .names
                    .get(i)
                    .is_some_and(|n| name.strip_prefix(n).is_some_and(|rest| rest.starts_with('.')))
            })
        {
            return Skip("unresolved source holder");
        }
    }
    if until && !carries {
        return Skip("unresolved tracking holder");
    }

    // The capture is made by moving the just-borrowed temporary
    // into a closure aggregate. An unqualified origin on a common
    // dot also has to hold on the normal sibling that skips creation.
    let capture = c.template == "borrow.origin"
        && r.qualifier.is_empty()
        && b.mir.steps.get(&(issue.0, issue.1 + 1)).is_some_and(|s| {
            s.flag == "aggregate"
                && s.stmt.contains(" = {closure@")
                && dest.is_some_and(|d| s.operands.iter().any(|(i, r, _)| *i == d && r == "Move"))
                && operand(s, "Store")
                    .and_then(|l| b.mir.names.get(&l))
                    .is_some_and(|n| text.contains(&format!("borrowed by {n};")))
        });
    let bypass = if capture { pattern_switch(g, issue) } else { early };
    if received && (dest != Some(h) || !carries) {
        return Skip("indirect recipient");
    }
    let recipient = if exhaustive && text.starts_with("The borrow written at ") {
        let names: Vec<_> = b
            .mir
            .names
            .iter()
            .filter_map(|(&i, name)| {
                (carriers.contains(&i) && text.contains(&format!("borrowed by {name};"))).then_some(i)
            })
            .collect();
        match names.as_slice() {
            [i] => Some(*i),
            _ => return Skip("ambiguous destination"),
        }
    } else {
        None
    };
    let field = borrower
        .and_then(|name| text.strip_prefix(&format!("{name}.")))
        .and_then(|suffix| suffix.split_once("'s ")?.0.parse::<usize>().ok());
    let named_holder = borrower.is_some_and(|name| {
        text.starts_with(&format!("{name}."))
            || text.starts_with(&format!("{name}'s"))
            || text.starts_with(&format!("The value {name} points to"))
    });
    let provenance = named_holder
        && (text.contains("this is the borrow of")
            || text.contains("the borrow checker tracks a borrow of")
            || text.contains("mutable borrow it relies on")
            || text.contains("points to holds")
            || field.is_some());
    let retarget = text.contains("one lifetime also covers") && text.contains(" refers to ");
    let arrow = r.kind == "arrow" && named_holder && explicit;
    let through_other = c.template == "borrow.continues"
        && text.contains("through another reference")
        && lender.is_some_and(|n| text.ends_with(&format!("{n} stays borrowed")));
    let alternatives: Vec<_> = carriers
        .iter()
        .filter(|&&i| i != h && b.mir.names.contains_key(&i))
        .collect();
    // A mutable address may escape into a call which exchanges the
    // holders. The incoming assignments cannot exclude that transfer.
    if through_other
        && b.mir.steps.values().any(|s| {
            s.operands
                .iter()
                .any(|(i, role, _)| role == "Borrow" && (*i == h || alternatives.contains(&i)))
        })
    {
        return Skip("mutable holder escape");
    }
    let track = recipient.is_some() || h != base && (provenance || holder || arrow || through_other);
    let dead = format!("StorageDead(_{h});");
    let implicit = text.starts_with("This mutable borrow ends")
        && b.mir.steps[&loan.at]
            .operands
            .iter()
            .any(|(_, role, _)| role == "Borrow");
    if holder && !carries && !until {
        return Skip("unresolved holder flow");
    }
    let other: BTreeSet<_> = b
        .borrows
        .iter()
        .filter_map(|(&id, l)| (id != k && l.base == Some(base) && b.issued.contains(&(id, l.at))).then_some(l.at))
        .collect();
    let mut ambiguous = false;
    let mut proof = None;
    for o in obs {
        let start = o.start;
        if !received && !dead_note && !stroke && !chain && c.template != "borrow.origin" && start.via.is_none() {
            return Skip("missing release edge");
        }
        if guard.is_some() && !start.via.is_some_and(|at| region.contains(&at)) {
            return Skip("guarded release outside loan region");
        }
        // A mere permission at a join needn't imply that every
        // route borrowed the named value. Diagnose a premature release
        // only when this edge leads straight into that loan's issue.
        let premature = released && start.at.0 == issue.0 && start.at.1 < issue.1;
        let before_call = (call_end || preparing)
            && start.via.is_some_and(|via| {
                let arg = &b.mir.steps[&via];
                let call = &b.mir.steps[&start.at];
                call.operands.iter().any(|(_, r, _)| r == "Call")
                    && operand(arg, "Store").is_some_and(|d| {
                        call.operands
                            .iter()
                            .any(|(i, r, _)| *i == d && matches!(r.as_str(), "Move" | "Copy"))
                    })
                    && arg
                        .operands
                        .iter()
                        .any(|(i, r, p)| Some(*i) == dest && r == "SharedBorrow" && p.contains('*'))
            });
        if preparing && !before_call {
            return Skip("unproved argument reborrow");
        }
        // A compiler falseEdge shim is transparent. If a later switch
        // selects the shim, a named pattern alone also covers its
        // siblings. Demand an actual subsequent carrier use there.
        let split = start.via.and_then(|from| {
            pattern.as_ref()?;
            if from.1 != 0 || !b.mir.steps[&from].stmt.starts_with("falseEdge") {
                return None;
            }
            let mut preds = g.edges.values().filter(|(_, succ)| succ.contains(&from));
            let &(term, _) = preds.next()?;
            (preds.next().is_none() && g.switches.contains_key(&term) && scope.tests.iter().all(|&(at, _)| at != term))
                .then_some((term, from))
        });
        let mut seen = HashSet::new();
        let mut todo = VecDeque::from([(
            0,
            None,
            Visit {
                defined: h <= b.mir.args,
                ..Default::default()
            },
            vec![],
        )]);
        let mut reached = false;
        let mut boundary = None;
        // Owners exists only when every reachable edge increases the
        // block number. An execution beyond an unobserved cut can never
        // come back to it. Keep alternate witnesses (including bypasses
        // at return) and every execution that already has an outcome.
        let ordered = g.owners.is_some() && !dead_note && split.is_none()
            && scope.tests.is_empty() && scope.inputs.is_empty();
        let no_bypass = bypass.is_none() && siblings.is_empty() && recipient.is_none();
        while let Some((bb, via, mut v, mut path)) = todo.pop_front() {
            if ordered && bb > start.at.0 && v.outcome.is_none() && (v.issued || no_bypass) {
                continue;
            }
            if !seen.insert((bb, via, v.clone())) {
                continue;
            }
            if seen.len() > 10000 {
                return Skip("loan walk budget");
            }
            path.push(bb);
            let Some((term, succ)) = g.edges.get(&bb) else {
                return Skip("no block");
            };
            for (&at, s) in b.mir.steps.range((bb, 0)..=*term) {
                let incoming = if at.1 == 0 { via } else { Some((bb, at.1 - 1)) };
                let live_before = v.live;
                v.live &= region.contains(&at);
                if at == start.at && start.via.is_none_or(|p| incoming == Some(p)) && v.outcome.is_none() {
                    // The release is evaluated on arrival, before the next instruction.
                    let origin = if field.is_some() {
                        v.field
                            .as_ref()
                            .or_else(|| (field == Some(0)).then(|| v.roots.get(&h)).flatten())
                    } else if text.contains("points to holds") {
                        v.indirect.get(&h).and_then(|i| v.roots.get(i))
                    } else {
                        v.roots.get(&h)
                    };
                    let reserved_argument = start.via.is_some_and(|p| {
                        let call = &b.mir.steps[&p];
                        operand(call, "Call").is_some()
                            && call
                                .operands
                                .iter()
                                .any(|(i, role, place)| role == "Move" && whole(place, *i) && v.reserved.contains(i))
                    });
                    let wrong = !reserved_argument
                        && guard.is_none()
                        && h != base
                        && (provenance || arrow && !v.issued && (!v.alternate || b.mir.refs.contains(&h)))
                        && origin.is_some_and(|i| *i != base && b.mir.names.contains_key(i))
                        && (explicit || text.contains("mutable borrow it relies on"))
                        && (!v.issued
                            || v.replaced
                            || text.contains("points to holds")
                            || text.contains("mutable borrow it relies on"));
                    let assigned = start.via.is_some_and(|via| {
                        let store = &b.mir.steps[&via];
                        dest.is_some()
                            && operand(store, "Move") == dest
                            && store.operands.iter().any(|(l, r, _)| *l == base && r == "Store")
                    });
                    let reason = match c.template.as_str() {
                        "borrow.in_use" if shared_capture && v.live => "",
                        "borrow.in_use" if v.live => "shared reborrow attributed as mutable",
                        "borrow.in_use" => return Skip("unresolved capture"),
                        "borrow.already_over" if v.live => "loan still live at write",
                        "borrow.already_over" => "",
                        "borrow.chain_origin" | "borrow.origin" | "borrow.received" if loan.at != at => {
                            return Skip("origin placement")
                        }
                        "borrow.chain_origin" | "borrow.origin" | "borrow.received" => "",
                        "borrow.end" if guard.is_some() && !v.issued => {
                            // Not evidence of a release. A constant switch
                            // can even make the issue unreachable. In that
                            // case require an independent NLL boundary proof.
                            "guard not taken"
                        }
                        "borrow.end" if scoped_end && v.issued && !live_before => "loan expired before join",
                        "borrow.end" if until && !v.used => return Skip("tracking without read"),
                        "borrow.end" if call_end && before_call && v.issued => "coercion loan ended before call",
                        _ if holder && v.escaped => return Skip("possible callee retarget through &mut"),
                        "borrow.last_holder" if retarget => {
                            let Some(name) = origin.and_then(|i| b.mir.names.get(i)) else {
                                return Skip("unknown reaching reference");
                            };
                            if text.contains(&format!(" refers to {name},")) {
                                return Skip("unresolved region holder");
                            }
                            "different referent at claimed last use"
                        }
                        "borrow.end"
                            if arrow
                                && guard.is_none()
                                && text.contains("'s mutable borrow of ")
                                && v.shared.contains(&h)
                                && origin == Some(&base) =>
                        {
                            "shared reborrow attributed as mutable"
                        }
                        "borrow.end" if wrong => "different reaching lender",
                        "borrow.stops"
                            if v.replaced
                                && v.roots
                                    .get(&h)
                                    .is_some_and(|&i| i != base && b.mir.names.contains_key(&i))
                                && text.contains("the borrow continues") =>
                        {
                            "holder retargeted before stop"
                        }
                        "borrow.end"
                            if !v.issued
                                && !v.alternate
                                && (explicit
                                    || premature
                                    || implicit && !v.mutable
                                    || text.contains("mutable borrow it relies on")) =>
                        {
                            "issue bypassed"
                        }
                        _ if !v.issued => {
                            ambiguous = true;
                            ""
                        }
                        "borrow.end"
                            if v.live && guard.is_some_and(|g| g.holder.is_some()) && origin != Some(&base) =>
                        {
                            return Skip("unresolved guarded holder")
                        }
                        "borrow.end" if v.live => "loan live at successor",
                        "borrow.end"
                            if assigned && region.contains(&at) && text.starts_with("The mutable borrow of *") =>
                        {
                            "reborrow stored back within region"
                        }
                        "borrow.continues"
                            if through_other
                                && v.roots.get(&h) == Some(&base)
                                && !alternatives.is_empty()
                                && alternatives.iter().all(|i| {
                                    v.roots
                                        .get(i)
                                        .is_some_and(|&l| l != base && b.mir.names.contains_key(&l))
                                }) =>
                        {
                            "other holders carry different loans"
                        }
                        "borrow.continues" if !v.live && !v.alternate && explicit => "loan no longer live",
                        "borrow.continues" if !v.live => {
                            ambiguous = true;
                            ""
                        }
                        _ if holder && !v.defined => "holder never installed",
                        "borrow.last_holder" if !v.used => {
                            ambiguous = true;
                            ""
                        }
                        _ => "",
                    };
                    v.outcome = Some(reason);
                    if !reason.is_empty() && (wrong || v.replaced) {
                        v.last_store = v.last_store.or(start.via)
                    }
                }
                if siblings.contains(&at) {
                    v.sibling_origin = Some(at);
                }
                if at == loan.at {
                    // The same edge may be revisited after issue. Do not
                    // let an earlier bypass mask a later live loan.
                    if v.outcome == Some("guard not taken") {
                        v.outcome = None;
                    }
                    v.sibling = false
                }
                if v.sibling
                    && v.live
                    && !b.fake_reads.contains(&at)
                    && v.outcome.is_none()
                    && matches!(c.template.as_str(), "borrow.end" | "borrow.last_holder")
                    && s.uses.iter().any(|i| carriers.contains(i) && (!holder || h == *i))
                {
                    v.outcome = Some("use on another matching continuation");
                    v.last_store = Some(at);
                }
                if implicit && s.operands.iter().any(|(_, role, _)| role == "Borrow") {
                    v.mutable = true
                }
                if v.outcome.is_some() && at == loan.at {
                    v.closed = true
                }
                v.alternate |= other.contains(&at);
                if at == loan.at {
                    v.live = true;
                    v.issued = true;
                    v.used = false;
                }
                if (v.live || v.issued && dest == Some(h) && region.contains(&at) && !v.closed)
                    && s.uses.contains(&h)
                    && !b.fake_reads.contains(&at)
                    && (carries || until)
                {
                    v.used = true;
                    // A merged qualifier covers both outcomes. Keep the
                    // read as a witness even after StorageDead clears used.
                    if dead_note
                        && v.bypass
                        && v.outcome.is_none()
                        && matches!(
                            r.qualifier.as_str(),
                            "On the Else and If paths" | "On the If and Else paths"
                        )
                    {
                        v.last_store = Some(at);
                    }
                    if !v.closed
                        && v.outcome == Some("")
                        && (until || matches!(c.template.as_str(), "borrow.last_holder" | "borrow.stops"))
                    {
                        v.outcome = Some("holder used later");
                        v.last_store = Some(at);
                    }
                }
                // Last use of the variable is stronger than last use of
                // this reference. Look beyond a reassignment of the slot.
                if until
                    && !current
                    && text.starts_with("The borrow checker tracks this borrow until ")
                    && v.closed
                    && v.outcome == Some("")
                    && s.uses.contains(&h)
                    && !b.fake_reads.contains(&at)
                {
                    v.outcome = Some("holder reused with another reference");
                    v.last_store = Some(at);
                }
                if s.defs.contains(&h) || s.stmt == dead {
                    v.closed |= v.outcome.is_some();
                    v.defined = s.defs.contains(&h);
                    v.used = false;
                }
                if holder && v.outcome.is_none() {
                    v.escape(s, h);
                }
                if track && v.outcome.is_none() {
                    let target = recipient.unwrap_or(h);
                    let before = v.roots.get(&target).copied();
                    if provenance && v.issued && field.is_none() {
                        v.reserved.retain(|i| !s.defs.contains(i));
                        if before == Some(base)
                            && s.operands
                                .iter()
                                .any(|(i, r, p)| *i == h && r == "Borrow" && p == &format!("(*_{h})"))
                        {
                            if let Some(tmp) = operand(s, "Store") {
                                v.reserved.insert(tmp);
                            }
                        }
                    }
                    v.store(s, target, field);
                    if v.roots.get(&target).copied() != before || s.defs.contains(&target) {
                        v.replaced |= before.is_some() && v.issued;
                        v.last_store = Some(at);
                    }
                }
                v.live &= !b.killed.contains(&(k, at));
            }
            // Once the loan has been issued and its boundary observed,
            // a completed release cannot change on the suffix. A holder
            // check can still see a later read until the holder closes.
            // Only truncate unconditional paths with a known return.
            let complete = v.issued && v.outcome == Some("") && !dead_note && !until
                && (v.closed || !matches!(c.template.as_str(), "borrow.last_holder" | "borrow.stops"))
                && scope.tests.is_empty() && scope.inputs.is_empty()
                && g.owners.as_ref().is_some_and(|dag| dag.finishes.contains(&bb));
            if (complete || g.panic_exits.contains(term) || matches!(b.mir.steps[term].flag.as_str(), "return" | "diverges"))
                && scope.tests.iter().all(|(p, t)| v.choices.get(p) == Some(t))
                && scope.inputs.iter().all(|(l, t)| v.inputs.get(l) == Some(t))
            {
                if b.mir.steps[term].flag == "return" {
                    if !v.issued && v.bypass {
                        v.outcome = Some(if chain {
                            "later binding bypassed on condition failure"
                        } else {
                            "capture bypassed on normal branch"
                        });
                    }
                    if !v.issued && v.sibling_origin.is_some() {
                        v.outcome = Some("different projection on matching branch");
                        v.last_store = v.sibling_origin;
                    }
                    if dead_note && v.issued {
                        if g.switches.is_empty() && v.outcome == Some("") {
                            v.outcome = Some("no other normal branch");
                        } else if v.outcome.is_none() && v.last_store.is_some() {
                            v.outcome = Some("holder read on other asserted branch");
                        }
                    }
                }
                if !v.issued && recipient.is_some_and(|i| v.roots.get(&i) == Some(&base)) {
                    v.outcome = Some("different origin on asserted arm");
                }
                if let Some(reason) = v.outcome.filter(|r| !r.is_empty() || !reached) {
                    let msg = format!(
                        "bw{k} {} {} -> {} via {path:?}",
                        fmt(loan.at),
                        b.mir.steps[&loan.at].stmt,
                        start.label()
                    );
                    if reason == "guard not taken" {
                        if let Some(pred) = start.via.filter(|_| !region.contains(&start.at)) {
                            boundary = Some(format!(
                                "conditional NLL boundary {} -> {} (bypass): {msg}",
                                fmt(pred),
                                fmt(start.at)
                            ));
                        }
                    } else if !reason.is_empty() {
                        // A release immediately before issue is a local edge
                        // error. No competing reaching value is required.
                        if !premature
                            && matches!(
                                reason,
                                "issue bypassed"
                                    | "different reaching lender"
                                    | "capture bypassed on normal branch"
                                    | "different projection on matching branch"
                            )
                        {
                            if let Some(limit) = branch_limit(g, &path) {
                                return Skip(limit);
                            }
                        }
                        let detail = v
                            .last_store
                            .map(|p| format!("; {} {}", fmt(p), b.mir.steps[&p].stmt))
                            .unwrap_or_default();
                        return Fail(format!("{reason}: {msg}{detail}"));
                    } else {
                        reached = true;
                        proof.get_or_insert(msg);
                    }
                }
            }
            if complete { continue; }
            for &to in succ {
                let mut next = v.clone();
                next.bypass |= bypass == Some((*term, to.0));
                if dead_note && g.switches.contains_key(term) {
                    next.bypass = true;
                }
                if let Some((at, from)) = split {
                    if *term == at {
                        next.sibling = to != from
                    }
                }
                if let Some(sw) = g.switches.get(term) {
                    if let Some(l) = sw.input.filter(|l| g.stable.contains(l)) {
                        let val = u32::from(sw.target(1) == Some(to.0));
                        if sw.target(0) != sw.target(1) && next.inputs.insert(l, val).is_some_and(|old| old != val) {
                            continue;
                        }
                    }
                    if scope.tests.iter().any(|(p, _)| p == term) {
                        if next.choices.insert(*term, to.0).is_some() {
                            return Skip("conditional loop visit");
                        }
                    }
                }
                todo.push_back((to.0, Some(*term), next, path.clone()));
            }
        }
        if !reached {
            if let Some(edge) = boundary {
                proof.get_or_insert(edge);
            } else {
                return Skip("no completed asserted release");
            }
        }
    }
    if chain || stroke && !shared_capture || dead_note && !qualified_write {
        return Skip("unproven compound assertion");
    }
    if ambiguous {
        return Skip("alternative or implicit loan");
    }
    // A boundary or a use cannot certify additional relations in the
    // same range. Consume the complete wording before granting PASS.
    if c.template == "borrow.origin"
        && (whole_text.contains(". ")
            || whole_text.contains("; on the paths")
            || relations::origin(g, issue, text).is_none())
    {
        return Skip("unproved origin relation");
    }
    if matches!(
        c.template.as_str(),
        "borrow.held" | "borrow.stops" | "borrow.continues" | "borrow.received"
    ) && relations::other(g, k, h, obs, &c.template, whole_text).is_none()
    {
        return Skip("unproved holder relation");
    }
    if c.template == "borrow.end"
        && relations::complete_end(g, k, h, obs, text, whole_text, guard.is_some()).is_none()
    {
        return Skip("unproved endpoint relation");
    }
    if c.template == "borrow.last_holder"
        && !through_read
        && (whole_text.contains(". ")
            || whole_text.contains("; on the paths")
            || !borrower.is_some_and(|name| {
                text == format!("{name} uses this borrow for the last time here")
                    || text
                        == format!(
                            "The borrow checker tracks this borrow until {name}'s last use here"
                        )
                    || selected
                    || relations::match_end(g, k, h, name, obs, text).is_some()
            }))
    {
        return Skip("unproved last-use relation");
    }
    proof.map_or(Skip("empty loan domain"), Pass)
}

impl Visit {
    fn escape(&mut self, s: &Step, h: u32) {
        let address = s.operands.iter().any(|(i, r, p)| {
            r == "Borrow" && *i == h && !p.contains('*')
                || matches!(r.as_str(), "Move" | "Copy" | "Borrow") && self.addresses.contains(i)
        });
        if address && s.operands.iter().any(|(_, r, _)| r == "Call") {
            self.escaped = true;
        }
        for i in &s.defs {
            self.addresses.remove(i);
        }
        if s.defs.contains(&h) {
            self.escaped = false;
        }
        if address {
            if let Some(i) = operand(s, "Store") {
                self.addresses.insert(i);
            }
        }
    }

    fn store(&mut self, s: &Step, h: u32, field: Option<usize>) {
        if let Some(f) = field {
            if s.defs.contains(&h) {
                self.field = None;
                if operand(s, "Store") == Some(h) && s.stmt.starts_with(&format!("_{h} = (")) {
                    self.field = s
                        .operands
                        .iter()
                        .filter(|(_, r, _)| matches!(r.as_str(), "Move" | "Copy"))
                        .nth(f)
                        .and_then(|(l, _, p)| whole(p, *l).then(|| self.roots.get(l).copied()).flatten());
                }
            }
        }
        // A call through a mutable pointer can replace its referent.
        if s.operands.iter().any(|(_, r, _)| r == "Call") {
            for &(i, _, _) in &s.operands {
                if self.shared.contains(&i) {
                    continue;
                }
                if let Some(&dest) = self.indirect.get(&i) {
                    self.roots.remove(&dest);
                }
            }
        }
        // Forward a single borrow through whole-place stores, copies,
        // reborrows and single-operand aggregates. Track a store through
        // a known reference separately from replacement of the reference.
        let mut values = s
            .operands
            .iter()
            .filter(|(_, role, _)| matches!(role.as_str(), "Move" | "Copy" | "Borrow" | "SharedBorrow" | "RawBorrow"));
        let source = operand(s, "Move");
        let shared = s.operands.iter().any(|(_, role, _)| role == "SharedBorrow")
            || source.is_some_and(|i| self.shared.contains(&i));
        let value = values.next().and_then(|(i, role, p)| {
            if values.next().is_some() {
                return None;
            }
            if role.ends_with("Borrow") && whole(p, *i) {
                Some((*i, true))
            } else if whole(p, *i) || p == &format!("(*_{i})") {
                self.roots.get(i).copied().map(|r| (r, false))
            } else {
                None
            }
        });
        for i in &s.defs {
            self.roots.remove(i);
            self.indirect.remove(i);
            self.shared.remove(i);
        }
        for (i, role, p) in &s.operands {
            if role != "Store" {
                continue;
            }
            if whole(p, *i) {
                if let Some((r, direct)) = value {
                    self.roots.insert(*i, r);
                    if shared {
                        self.shared.insert(*i);
                    }
                    if direct {
                        self.indirect.insert(*i, r);
                    }
                }
            } else if p == &format!("(*_{i})") {
                if let Some(&dest) = self.indirect.get(i) {
                    if dest == h && self.issued {
                        self.replaced = true
                    }
                    self.roots.remove(&dest);
                    if let Some((r, _)) = value {
                        self.roots.insert(dest, r);
                    }
                }
            } else {
                self.roots.remove(i);
            }
        }
    }
}

// A live region includes loans of sibling slots. It is not proof of a
// particular reference, even if the candidate binding itself was read.
// Apply the veto after checking for independent counterexamples, so we
// never turn an actual contradiction into a skip.
pub(super) fn uncertain_identity(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record) -> bool {
    let m = &g.b.mir;
    let h = c.subject.binding;
    let exposed = |l| {
        m.exposed.get(&l).is_some_and(|sites| {
            sites.iter().any(|&p| {
                obs.iter().any(|o| {
                    let at = o.start.at;
                    p.0 == at.0 && p <= at
                        || g.edges
                            .get(&p.0)
                            .is_some_and(|(_, edges)| edges.iter().any(|e| reaches(g, e.0, at.0, None)))
                })
            })
        })
    };
    if c.template == "borrow.origin" && c.subject.issue.as_deref().and_then(witness::loc)
        .is_some_and(|at| m.indirect.contains(&at)) {
        return true;
    }
    let issue_at = c.subject.issue.as_deref().and_then(witness::loc);
    let proved = issue_at.is_some_and(|at| m.derived.contains(&(h, at))
        || c.template == "borrow.end" && m.refs.contains(&h) && epochs::ends_in(g, h, at, obs));
    if c.template == "borrow.continues" {
        // A restriction ("stays borrowed") does not identify a holder.
        // A handoff does. Its continuing slot can differ from h, which
        // names the outgoing reference. Without an independent destination
        // witness, reject a possibly exposed handoff anywhere on this path.
        if r.text.contains("through another reference") {
            return !proved || !issue_at.is_some_and(|at| m.derived.iter().any(|&(l, origin)|
                l != h && origin == at && m.names.contains_key(&l) && !exposed(l)))
                || m.exposed.keys().copied().any(exposed);
        }
        return r.text.contains("after passing it to") && (!proved || exposed(h));
    }
    if c.template.starts_with("last_use.") {
        return m.refs.contains(&h) && exposed(h);
    }
    if !matches!(
        c.template.as_str(),
        "borrow.last_holder"
            | "borrow.held"
            | "borrow.stops"
            | "borrow.received"
            | "borrow.in_use"
            | "borrow.end"
            | "borrow.chain_origin"
            | "borrow.origin"
    ) {
        return false;
    }
    let issue = c
        .subject
        .issue
        .as_deref()
        .and_then(witness::loc)
        .and_then(|at| m.steps.get(&at));
    let dst = issue.and_then(|s| s.dest.as_ref()).map(|d| d.0);
    // The dedicated proofs for lifetime tracking, possible sources and
    // no later access do not identify a runtime loan. Their exact wording
    // and witnesses have already been checked by judge.
    if let [o] = obs {
        if c.template == "borrow.stops" && exposed_constant(g, h, o, &r.text).is_some() {
            return false;
        }
        if matches!(c.template.as_str(), "borrow.held" | "borrow.end") {
            if let Some(k) = c.subject.loan.filter(|k| g.b.borrows.contains_key(k)) {
                if possible_source(g, o, h, k, r).is_some() {
                    return false;
                }
            }
        }
    }
    // This release names the borrowed place only. The column
    // need not still hold the loan (a pointer can be repointed).
    if c.template == "borrow.end" && r.qualifier.is_empty()
        && c.subject.loan.filter(|k| g.b.borrows.contains_key(k)).is_some_and(|k| {
            let loan = &g.b.borrows[&k];
            loan.base.is_some_and(|l| m.numbered.get(&l).or_else(||m.names.get(&l)).is_some_and(|n|
                matches!(m.steps[&loan.at].inputs.as_slice(), [i] if i.local==l && i.path=="_"
                    && r.text == format!("The {} borrow of {n} ends here.",if i.mode=="mut" {"mutable"} else {"shared"}))))
        }) {return false}
    if c.template == "borrow.last_holder"
        && c.subject
            .loan
            .filter(|k| g.b.borrows.contains_key(k))
            .is_some_and(|k| relations::through_read(g, k, h, obs, &r.text))
    {
        return false;
    }
    if matches!(c.template.as_str(),"borrow.last_holder" | "borrow.end") && m.names.get(&h).is_some_and(|n|
        (r.text.starts_with("The borrow checker tracks ") || r.text.starts_with("If this borrow is selected, the borrow checker tracks "))
            && r.text.ends_with(&format!("until {n}'s last use here."))
        || r.text.ends_with(&format!("until the last use of the current reference in {n}, because the same lifetime also covered the earlier reference."))) {
        return false;
    }
    // A later change of the source cannot change a snapshot. Exposures
    // that can reach the copy have already propagated to its destination.
    // A naked call boundary and a whole-place release say nothing
    // about the current contents of a reference slot. Both require
    // the exact issued loan and ending edge, even after a repoint.
    if c.template == "borrow.end"
        && r.qualifier.is_empty()
        && (r.text.starts_with("This borrow ends when ")
            || r.text.ends_with(" is no longer immutably borrowed.")
            || r.text.ends_with(" is no longer mutably borrowed."))
        && c.subject.loan.is_some_and(|k| {
            g.b.borrows.contains_key(&k)
                && relations::complete_end(
                    g,
                    k,
                    h,
                    obs,
                    r.text.trim_end_matches('.'),
                    &r.text,
                    false,
                )
                .is_some()
        })
    {
        return false;
    }
    if exposed(h) || dst.is_some_and(exposed) {
        return true;
    }
    // A use witness plus region membership proves liveness only. Require
    // the *same issue* at the holder, including for an end which names
    // the stored lender. The caller-copy monitor proves a conditional
    // read of a parameter, without identifying a concrete issue.
    match c.template.as_str() {
        "borrow.last_holder" if issue_at.is_none() && matches!(obs, [o] if caller_copy(g,h,o,&r.text).is_some()) => false,
        "borrow.last_holder" | "borrow.held" => !proved,
        // Receipt is the store itself. Other match arms can assign the same
        // local without changing what this particular Ref installed.
        "borrow.received" => dst != Some(h) || !issue.is_some_and(|s| s.operation == "ref"
            && s.dest.as_ref().is_some_and(|d| d.1 == "_")) || !obs.iter().all(|o| Some(o.start.at) == issue_at),
        "borrow.stops" => !proved && !matches!(obs, [o] if c.subject.loan.filter(|k|g.b.borrows.contains_key(k)).is_some_and(|k|
            loop_stop(g,o,k,h,&r.text).is_some() || projected_stop(g,o,k,h,&r.text).is_some())),
        // The receiver of a two-phase call can be reserved before
        // reassignment. Require the exact issue at the consumed argument,
        // and a direct reborrow of h. The caller's current h is irrelevant.
        "borrow.end" if r.text.contains("this is the borrow of ") => !proved && !obs.iter().all(|o| {
            let Some(call) = o.start.via.and_then(|p| m.steps.get(&p)) else {return false};
            call.operation.starts_with("call:") && dst == Some(h) && call.inputs.iter().any(|arg|
                arg.mode == "move" && arg.path == "_" && issue_at.is_some_and(|at| m.derived.contains(&(arg.local,at)))
                && m.steps.values().any(|s| s.operation=="ref" && s.dest.as_ref().is_some_and(|d|d.0==arg.local)
                    && matches!(s.inputs.as_slice(),[i] if i.mode=="mut" && i.local==h && i.path=="_*")))
        }),
        "borrow.end" if m.refs.contains(&h)
            && c.subject.loan.and_then(|k| g.b.borrows.get(&k)).and_then(|l| l.base) != Some(h)
            && m.names.get(&h).is_some_and(|name| r.text.starts_with(&format!("{name}'s "))) => !proved,
        _ => false,
    }
}
