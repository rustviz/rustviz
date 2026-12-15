//! Exact reborrow and iterator endpoints. The issue, transport, last
//! use by the operation, and loss of the loan must all agree.
use super::*;

pub(super) fn prove(g: &Graph<'_>, k: u32, h: u32, o: &Obs, text: &str) -> Option<String> {
    let b = g.b;
    let m = &b.mir;
    let loan = b.borrows.get(&k)?;
    let region = b.regions.get(&loan.region)?;
    let prev = o.start.via?;
    let next = o.start.at;
    let at = loan.at;
    let step = m.steps.get(&at)?;
    let [i] = step.inputs.as_slice() else {
        return None;
    };
    let base = loan.base?;
    if !o.stops.is_empty()
        || h != base
        || i.local != base
        || step.operation != "ref"
        || !matches!(i.mode.as_str(), "shared" | "mut")
        || !region.contains(&prev)
        || region.contains(&next)
        || !fam1::reaches(g, 0, at.0, None)
    {
        return None;
    }
    let label = text.strip_suffix('.').unwrap_or(text);
    let name = binding::place_name(m, base, "_")?;
    let received = operand(step, "Store")?;
    if let Some(by) = label
        .strip_suffix(&format!(
            " no longer borrows the {} {name} points to",
            if m.targets.get(&base) == Some(&true) {
                "resource"
            } else {
                "value"
            }
        ))
        .filter(|_| i.path == "_*" && m.refs.contains(&base))
    {
        // A call's argument is the direct reborrow, not a reference
        // read from a different visit or produced by an opaque call.
        if by.is_empty()
            || m.exposed.contains_key(&base)
            || relations::passed(m, at, by)? != prev
            || !g.edges.get(&prev.0)?.1.contains(&next)
            || m.steps.range((at.0, at.1 + 1)..=prev).any(|(p, s)| {
                !region.contains(p)
                    || b.killed.contains(&(k, *p))
                    || s.dest.as_ref().is_some_and(|d| d.0 == base && d.1 == "_")
            })
        {
            return None;
        }
        return Some(format!(
            "{} {} passed at {} {} ends on {}",
            fmt(at),
            step.stmt,
            fmt(prev),
            m.steps[&prev].stmt,
            fmt(next)
        ));
    }
    let owner = if i.path == "_*" && m.refs.contains(&base) && !m.exposed.contains_key(&base) {
        format!("the data behind {name}")
    } else {
        binding::place_name(m, base, &i.path)?
    };
    let end =
        format!("When the iterator runs out of items, the `for` loop's borrow of {owner} ends");
    if label != end && label != format!("{end}. This borrow no longer restricts access to {owner}")
    {
        return None;
    }
    let test = exhaustion(g, at, received, prev, next)?;
    // The one installation must dominate every visit to next. Check
    // the loan itself all the way to the None edge, including back edges.
    let mut pending = vec![prev];
    let mut seen = BTreeSet::new();
    let mut found = false;
    while let Some(p) = pending.pop() {
        if p == at {
            found = true;
            continue;
        }
        if !seen.insert(p) {
            continue;
        }
        if p == (0, 0) || !region.contains(&p) || b.killed.contains(&(k, p)) || seen.len() > 1024 {
            return None;
        }
        if p.1 > 0 {
            pending.push((p.0, p.1 - 1));
        } else {
            pending.extend(
                g.edges
                    .values()
                    .filter(|(_, succ)| succ.contains(&p))
                    .map(|(term, _)| *term),
            );
        }
    }
    found.then(|| {
        format!(
            "{} {} -> {} {} None -> {} to {}",
            fmt(at),
            step.stmt,
            fmt(test),
            m.steps[&test].stmt,
            fmt(prev),
            fmt(next)
        )
    })
}

fn exhaustion(g: &Graph<'_>, issue: Loc, input: u32, prev: Loc, exit: Loc) -> Option<Loc> {
    let m = &g.b.mir;
    // rustc's false edge into the Some arm isn't an executable use.
    let test = if g.switches.contains_key(&prev) {
        prev
    } else {
        if prev.1 != 0
            || !m.steps[&prev].stmt.starts_with("falseEdge")
            || g.edges.get(&prev.0)?.1.as_slice() != [exit]
        {
            return None;
        }
        let mut pred = g.edges.values().filter(|(_, succ)| succ.contains(&prev));
        let p = pred.next()?.0;
        if pred.next().is_some() {
            return None;
        }
        p
    };
    let sw = g.switches.get(&test)?;
    let none = if prev == test { exit } else { prev };
    if !sw.option || sw.target(0)? != none.0 || sw.target(1)? == none.0 {
        return None;
    }
    // Every link is a unique whole-local definition with exactly the
    // indicated use. A mutable alias or second use of the iterator can
    // replace it, even if its storage has a single simple assignment.
    let definition = |l: u32, used: Loc| -> Option<(Loc, &Step)> {
        if l <= m.args || m.exposed.contains_key(&l) {
            return None;
        }
        let mut one = None;
        for (&at, s) in &m.steps {
            if s.dest.as_ref().is_some_and(|d| d.0 == l) {
                if one.is_some()
                    || !(operand(s, "Store") == Some(l) || operand(s, "Call") == Some(l))
                {
                    return None;
                }
                one = Some((at, s));
            }
            let item = matches!(s.inputs.as_slice(), [a] if a.local == l && a.path == "_#1.0" && matches!(a.mode.as_str(),"copy"|"move"))
                && s.operation == "use";
            if at != used
                && !item
                && s.operands.iter().any(|(v, r, _)| {
                    *v == l
                        && !matches!(
                            r.as_str(),
                            "Store" | "Call" | "PlaceMention" | "Inspect" | "Drop"
                        )
                })
            {
                return None;
            }
        }
        one
    };
    let (read, discr) = definition(operand(&m.steps[&test], "Move")?, test)?;
    let (next, call) = definition(operand(discr, "Inspect")?, read)?;
    if read.0 != test.0
        || !call.for_next
        || !call.iterator_next
        || g.edges.get(&next.0)?.1.as_slice() != [(test.0, 0)]
    {
        return None;
    }
    let (rb, r) = definition(operand(call, "Move")?, next)?;
    let [re] = r.inputs.as_slice() else {
        return None;
    };
    if re.mode != "mut" || re.path != "_*" {
        return None;
    }
    let (take, s) = definition(re.local, rb)?;
    if take.0 != next.0 || rb.0 != next.0 {
        return None;
    }
    let (install, mv) = definition(operand(s, "Borrow")?, take)?;
    let (into, convert) = definition(operand(mv, "Move")?, install)?;
    if mv.operation != "use" || convert.into_iter? != 0 {
        return None;
    }
    let source = operand(convert, "Move")?;
    let (start, producer) = definition(source, into)?;
    if source == input && start == issue {
        return Some(test);
    }
    if !producer.method || !producer.operation.starts_with("call:core::slice::") {
        return None;
    }
    let method = producer.operation.rsplit("::").next()?;
    if !matches!(method, "iter" | "iter_mut") {
        return None;
    }
    let direct = operand(producer, "Move") == Some(input) && definition(input, start)?.0 == issue;
    (direct || relations::slice_method(g, issue, method) == Some(start)).then_some(test)
}

// An immutable reborrow through &T need not have a BorrowIndex.
// Never assign the renderer's synthetic id to some other loan. Prove
// the creation and actual argument at the given MIR statement. For an
// end also require the exact inference variable's last live edge.
pub(super) fn shared_call(
    g: &Graph<'_>,
    c: &Claim,
    o: &Obs,
    r: &surface::Record,
) -> Option<String> {
    let m = &g.b.mir;
    let h = c.subject.binding;
    let at = witness::loc(c.subject.issue.as_deref()?)?;
    let step = m.steps.get(&at)?;
    let vid = step.shared_region()?;
    if !r.qualifier.is_empty()
        || c.stated.force != "Universal"
        || !c.stated.asserted.is_empty()
        || !g.valid(o)
        || !o.stops.is_empty()
        || !m.refs.contains(&h)
        || m.mutable.contains(&h)
        || step.inputs[0].local != h
        || m.exposed.contains_key(&h)
        || m.indirect.contains(&at)
        || g.b.issued.iter().any(|&(_, p)| p == at)
        || g.b.borrows.values().any(|b| b.at == at)
        || !fam1::reaches(g, 0, at.0, None)
    {
        return None;
    }
    let holder = binding::place_name(m, h, "_")?;
    let noun = if m.targets.get(&h) == Some(&true) {
        "resource"
    } else {
        "value"
    };
    let text = r.text.strip_suffix('.').unwrap_or(&r.text);
    let (call, successors) = g.edges.get(&at.0)?;
    let callee = &m.steps[call];
    let full = callee.operation.strip_prefix("call:")?;
    if !matches!(c.template.as_str(), "borrow.origin" | "borrow.end") {
        return None;
    }
    let reference = operand(step, "Store")?;
    if m.bindings.contains_key(&reference)
        || m.exposed.contains_key(&reference)
        || !callee
            .inputs
            .iter()
            .any(|i| i.local == reference && i.path == "_" && i.ty == "shared" && i.mode == "move")
        || m.steps.range((at.0, at.1 + 1)..*call).any(|(_, s)| {
            s.operands
                .iter()
                .any(|(v, _, _)| *v == reference || *v == h)
        })
    {
        return None;
    }
    let matches=[full,full.rsplit("::").next()?].into_iter().any(|name| {
        if c.template=="borrow.origin" {
            text==format!("The {noun} {holder} points to is immutably borrowed by {name}")
        } else {
            text==format!("{name} no longer borrows the {noun} {holder} points to")
                || text==format!("This borrow ends when {name} returns")
                || text==format!("The shared borrow of the data behind {holder} that {name} took ends when {name} returns")
        }
    });
    if !matches {
        return None;
    }
    if c.template == "borrow.origin" {
        if o.start.at != at || o.start.phase != Phase::At || o.start.via.is_some() {
            return None;
        }
    } else {
        let region = g.b.regions.get(&vid)?;
        if o.start.via != Some(*call)
            || successors.as_slice() != [o.start.at]
            || region.contains(&o.start.at)
            || !m.steps.range(at..=*call).all(|(p, _)| region.contains(p))
        {
            return None;
        }
    }
    Some(format!(
        "{} {} passed at {} {} region '?{vid} to {}",
        fmt(at),
        step.stmt,
        fmt(*call),
        callee.stmt,
        fmt(o.start.at)
    ))
}
