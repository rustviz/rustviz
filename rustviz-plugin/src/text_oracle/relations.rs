//! Extra obligations on an otherwise proven loan boundary. A true
//! boundary never certifies an arbitrary suffix of the sentence.
use super::*;

fn call(s: &Step, name: &str) -> bool {
    let Some(op) = s.operation.strip_prefix("call:") else {
        return false;
    };
    if let Some(mac) = name.strip_suffix('!') {
        // Argument constructors also have the formatting expansion.
        // Only the outer print actually completes that operation.
        return s.format_macro.as_deref() == Some(mac)
            && matches!(
                (mac, op),
                ("print" | "println", "std::io::_print")
                    | ("eprint" | "eprintln", "std::io::_eprint")
            );
    }
    op == name || op.rsplit("::").next() == Some(name)
}

// The compiler may adjust a Vec receiver to a slice before the
// method call. Follow the exact argument, both return edges and the
// fresh slice reborrow. A user-defined Deref may return unrelated data.
pub(super) fn slice_method(g: &Graph<'_>, at: Loc, name: &str) -> Option<Loc> {
    let m = &g.b.mir;
    let issue = m.steps.get(&at)?;
    let [source] = issue.inputs.as_slice() else {
        return None;
    };
    let receiver = operand(issue, "Store")?;
    let (call_at, succ) = g.edges.get(&at.0)?;
    let convert = &m.steps[call_at];
    let [to] = succ.as_slice() else { return None };
    let (convert_path, ty) = match source.mode.as_str() {
        "shared" => ("call:std::ops::Deref::deref", "shared"),
        "mut" => ("call:std::ops::DerefMut::deref_mut", "mut"),
        _ => return None,
    };
    let result = operand(convert, "Call")?;
    if issue.operation != "ref"
        || source.path != "_"
        || *call_at != (at.0, at.1 + 1)
        || convert.operation != convert_path
        || g.joins.contains(to)
        || !convert
            .stmt
            .starts_with(&format!("_{result} = <std::vec::Vec<"))
        || !matches!(convert.inputs.as_slice(),[a] if a.local==receiver && a.index==0 && a.path=="_" && a.ty==ty)
        || m.exposed.contains_key(&receiver)
        || m.exposed.contains_key(&result)
    {
        return None;
    }
    let reborrow = &m.steps[to];
    let tmp = operand(reborrow, "Store")?;
    let end = g.edges.get(&to.0)?.0;
    let invoke = &m.steps[&end];
    if end.1 <= to.1
        || reborrow.operation != "ref"
        || m.exposed.contains_key(&tmp)
        || !matches!(reborrow.inputs.as_slice(),[a] if a.local==result && a.mode==source.mode && a.path=="_*")
        || m.steps
            .range((to.0, to.1 + 1)..end)
            .any(|(_, s)| s.defs.contains(&tmp) || s.uses.contains(&tmp))
        || !invoke.method
        || !invoke.operation.starts_with("call:core::slice::")
        || !call(invoke, name)
        || !invoke
            .inputs
            .iter()
            .any(|a| a.local == tmp && a.index == 0 && a.path == "_" && a.ty == ty)
    {
        return None;
    }
    Some(end)
}

fn prepared(m: &Mir, at: Loc, o: &Obs, name: &str) -> Option<()> {
    let via = o.start.via?;
    let receiver = operand(&m.steps[&at], "Store")?;
    let def = &m.steps[&via];
    let tmp = operand(def, "Store")?;
    let end = &m.steps[&o.start.at];
    let [arg] = def.inputs.as_slice() else {
        return None;
    };
    (via == (at.0, at.1 + 1)
        && o.start.at == (via.0, via.1 + 1)
        && def.operation == "ref"
        && arg.local == receiver
        && matches!(arg.path.as_str(), "_*" | "_**")
        && call(end, name)
        && end
            .inputs
            .iter()
            .any(|i| i.local == tmp && i.path == "_" && i.mode == "move"))
    .then_some(())
}

pub(super) fn whole_release(g: &Graph<'_>, k: u32, obs: &[Obs], base: u32, label: &str) -> bool {
    let b = g.b;
    let m = &b.mir;
    let [i] = m.steps[&b.borrows[&k].at].inputs.as_slice() else {
        return false;
    };
    let kind = match i.mode.as_str() {
        "mut" => "mutably",
        "shared" => "immutably",
        _ => return false,
    };
    if i.local != base {
        return false;
    }
    let Some(place) = binding::place_name(m, base, &i.path) else {
        return false;
    };
    // A field can have a different type from its aggregate. The
    // reference produced by this Ref gives the exact referent type.
    let Some(dst) = operand(&m.steps[&b.borrows[&k].at], "Store") else {
        return false;
    };
    let subject = if matches!(i.ty.as_str(), "shared" | "mut") {
        place.clone()
    } else {
        format!(
            "{place}'s {}",
            if m.resource.contains(&dst) {
                "resource"
            } else {
                "value"
            }
        )
    };
    // The short form names the entire option, including None. A
    // downcast or field loan cannot justify that whole-place release.
    (label == format!("{subject} is no longer {kind} borrowed")
        || i.path == "_" && m.options.contains(&base)
            && label == format!("{place} is no longer {kind} borrowed")) &&
        // With overlapping loans, the end of one is not a release
        // of the lender. An issue at the next cut has not run yet.
        !b.borrows.iter().any(|(&id, loan)| id != k && loan.base == Some(base) &&
            obs.iter().any(|o| o.start.at != loan.at &&
                b.regions.get(&loan.region).is_none_or(|live| live.contains(&o.start.at))))
}

// Only a direct operand is evidence for "through this read". This
// does not name the referent at the read, which may have changed.
pub(super) fn through_read(g: &Graph<'_>, k: u32, h: u32, obs: &[Obs], words: &str) -> bool {
    let m = &g.b.mir;
    let loan = &g.b.borrows[&k];
    let Some(base) = loan.base else { return false };
    let Some(n) = m.numbered.get(&h).or_else(|| m.names.get(&h)) else {
        return false;
    };
    let Some((release, rest)) = words.split_once(". ") else {
        return false;
    };
    rest == format!("The borrow checker tracks this loan through this read of {n}.")
        && whole_release(g, k, obs, base, release)
        && operand(&m.steps[&loan.at], "Store") == Some(h)
        && obs.iter().all(|o| {
            o.start.via.is_some_and(|p| {
                g.b.regions
                    .get(&loan.region)
                    .is_some_and(|r| r.contains(&p) && !r.contains(&o.start.at))
                    && !g.b.fake_reads.contains(&p)
                    && m.steps[&p].operands.iter().any(|(i, role, _)| {
                        *i == h
                            && matches!(role.as_str(), "Move" | "Copy" | "Borrow" | "SharedBorrow")
                    })
            })
        })
}

pub(super) fn complete_end(
    g: &Graph<'_>,
    k: u32,
    h: u32,
    obs: &[Obs],
    head: &str,
    words: &str,
    guard: bool,
) -> Option<()> {
    let b = g.b;
    let loan = &b.borrows[&k];
    let m = &b.mir;
    let base = loan.base?;
    let issue = &m.steps[&loan.at];
    let edge = |o: &Obs| {
        o.start.via.is_some_and(|p| {
            b.regions
                .get(&loan.region)
                .is_some_and(|r| r.contains(&p) && !r.contains(&o.start.at))
        })
    };
    if !obs.iter().all(edge) {
        return None;
    }
    if words.contains("; on the paths") {
        return None;
    }
    let tail = words.split_once(". ").map(|(_, s)| s.trim_end_matches('.'));
    if head == "The temporary borrow used to prepare the argument ends here" {
        let name = tail?.strip_prefix("The reborrow is passed to ")?;
        return obs.iter().try_for_each(|o| prepared(m, loan.at, o, name));
    }
    if let Some(name) = head
        .strip_prefix("This borrow ends when ")
        .and_then(|t| t.strip_suffix(" returns"))
    {
        return (tail.is_none()
            && obs
                .iter()
                .all(|o| call(&m.steps[&o.start.via.unwrap()], name)))
        .then_some(());
    }
    if let Some(method) = head
        .strip_prefix("this was the borrow ")
        .or_else(|| head.strip_prefix("This was the borrow "))
        .or_else(|| head.strip_prefix("This is the end of the borrow "))
        .and_then(|s| s.strip_suffix(" took"))
    {
        if tail.is_some() {
            return None;
        }
        let i = loan.at;
        if passed(m, i, method).is_some() {
            return Some(());
        }
        let v = operand(issue, "Store")?;
        let (p, _) = g.edges.get(&i.0)?;
        let step = &m.steps[p];
        if *p != (i.0, i.1 + 1)
            || !matches!(step.inputs.as_slice(),[a] if a.local==v && a.path=="_")
        {
            return None;
        }
        if call(step, method) {
            return Some(());
        }
        return slice_method(g, i, method).map(|_| ());
    }
    if whole_release(g, k, obs, base, head) {
        return tail.is_none().then_some(());
    }
    let [arg] = issue.inputs.as_slice() else {
        return None;
    };
    let (kind, mode) = match arg.mode.as_str() {
        "mut" => ("mutable", "mutable"),
        "shared" => ("shared", "immutable"),
        _ => return None,
    };
    if arg.local != base {
        return None;
    }
    if tail.is_none()
        && head == format!("This {kind} borrow ends here; that loan no longer restricts access")
    {
        return Some(());
    }
    let owner = if arg.path == "_*" {
        format!("the data behind {}", binding::place_name(m, base, "_")?)
    } else {
        binding::place_name(m, base, &arg.path)?
    };
    if let Some(tail) = tail {
        let tail = if let Some(rest) = tail.strip_prefix(&format!(
            "The borrow checker kept {owner} borrowed because "
        )) {
            let (who, rest) = rest.split_once(" could refer to it. ")?;
            if !b
                .holders(k)
                .iter()
                .any(|&v| possible_use(g, k, v, who).is_some())
            {
                return None;
            }
            rest
        } else if let Some(rest) =
            tail.strip_prefix("The borrow checker tracked this loan through ")
        {
            // Region propagation suffices for tracking, never identity.
            let (who, rest) = rest.split_once(". ")?;
            if !b.holders(k).iter().any(|&v| {
                let n = m.numbered.get(&v).or_else(|| m.names.get(&v));
                n.is_some_and(|n| n == who)
                    && !m.exposed.contains_key(&v)
                    && fam2a::definition(m, v).is_some()
                    && m.steps.iter().any(|(&at, s)| {
                        let carries = |l| m.derived.contains(&(l, loan.at));
                        operand(s, "Store") == Some(v)
                            && (carries(v)
                                || s.operation == "closure"
                                    && s.inputs.iter().any(|a| carries(a.local) && a.path == "_"))
                            && used_in_region(g, k, v, at).is_some()
                    })
                    || possible_use(g, k, v, who).is_some()
            }) {
                return None;
            }
            rest
        } else {
            tail
        };
        let explanation = format!("This borrow no longer restricts access to {owner}");
        if tail != explanation {
            let noun = if m.resource.contains(&operand(issue, "Store")?) {
                "resource"
            } else {
                "value"
            };
            if tail != format!("{explanation}. Ending the borrow doesn't move the {noun}") {
                return None;
            }
        }
    }
    if guard && !head.contains(" is dropped") && !head.contains("destructor") {
        if let Some((who, _)) = head
            .strip_prefix("On paths where ")
            .and_then(|s| s.split_once("'s shared reference relies on the "))
        {
            if head.ends_with("because the reference is no longer used")
                && !b.holders(k).iter().any(|v| {
                    m.names.get(v).is_some_and(|n| n == who)
                        && obs.iter().all(|o| no_more_reads(g, *v, o.start.at))
                })
            {
                return None;
            }
        }
        // Release::matches checks kind, place and possible holder. The
        // conditional only asserts a release on issuing executions.
        return Some(());
    }
    let borrow = format!("{kind} borrow of {owner}");
    if head == format!("The {borrow} ends here; that loan no longer restricts access")
        || head == format!("The {borrow} ends here")
        || head == format!("The {borrow} ends")
        || head == format!("the {borrow} ends, so that loan no longer restricts access")
    {
        return Some(());
    }
    // A folded release on the lender can name a projected
    // reborrow (e.g. a binding from matching &Some). Require an
    // independently derived chain to this same loan.
    if h == base
        && m.derived.iter().any(|&(v, p)| {
            p == loan.at
                && m.refs.contains(&v)
                && !m.exposed.contains_key(&v)
                && m.numbered
                    .get(&v)
                    .or_else(|| m.names.get(&v))
                    .is_some_and(|n| {
                        head == format!(
                            "{n}'s {borrow} ends, so that loan no longer restricts access"
                        )
                    })
        })
    {
        return Some(());
    }
    let dst = m.numbered.get(&h).or_else(|| m.names.get(&h))?;
    // The checker can track more than one borrow of an earlier
    // holder. Naming the slot here requires positive provenance.
    if tail.is_none()
        && head
            == format!(
                "{dst}'s {mode} borrow ends; the borrow checker tracks a borrow of {owner} here"
            )
    {
        if h != base && m.refs.contains(&h) && epochs::ends_in(g, h, loan.at, obs) {
            return Some(());
        }
        return (arg.path == "_"
            && h != base
            && m.refs.contains(&h)
            && m.derived.contains(&(h, loan.at))
            && !m.exposed.contains_key(&h)
            && installed(m, loan.at, h, dst).is_some()
            && obs.iter().all(|o| {
                let p = o.start.via.unwrap();
                if p.0 == loan.at.0 {
                    p >= loan.at
                } else {
                    !fam1::reaches(g, 0, p.0, Some(loan.at.0))
                }
            }))
        .then_some(());
    }
    if head == format!("{dst}'s {mode} borrow ends; this is the borrow of {owner}")
        || head == format!("{dst}'s {borrow} ends")
        || head == format!("{dst}'s {borrow} ends, so that loan no longer restricts access")
    {
        // The universal walk and uncertain_identity check the reaching
        // issue for a named reference.
        return m.refs.contains(&h).then_some(());
    }
    None
}

// Match the *entire* permission, including its subject. The issued
// reference must be the named binding, a call operand or the reference
// packed into the matching formatting argument. A name in the transitive
// holder set would not establish that relationship.
pub(super) fn origin(g: &Graph<'_>, at: Loc, text: &str) -> Option<()> {
    let m = &g.b.mir;
    let s = &m.steps[&at];
    let [i] = s.inputs.as_slice() else {
        return None;
    };
    if s.operation != "ref" || !matches!(i.mode.as_str(), "mut" | "shared") {
        return None;
    }
    let mutable = i.mode == "mut";
    let dst = operand(s, "Store")?;
    // A reservation permits intervening reads. Do not certify an
    // exclusive permission across another use before activation.
    if mutable && !s.direct_ref {
        let invoke = g.edges.get(&at.0)?.0;
        let call = &m.steps[&invoke];
        if invoke <= at
            || !call.operation.starts_with("call:")
            || !call
                .inputs
                .iter()
                .any(|a| a.local == dst && a.path == "_" && a.ty == "mut")
            || m.steps
                .range((at.0, at.1 + 1)..invoke)
                .any(|(_, step)| step.uses.contains(&i.local) || step.defs.contains(&dst))
        {
            return None;
        }
    }
    let indirect = i.path == "_*";
    if indirect && !m.refs.contains(&i.local) {
        return None;
    }
    let place = binding::place_name(m, i.local, if indirect { "_" } else { &i.path })?;
    let noun = if m.resource.contains(&dst) {
        "resource"
    } else {
        "value"
    };
    let subject = if indirect {
        format!("The {noun} {place} points to")
    } else if m.refs.contains(&i.local) || i.ty == "shared" || i.ty == "mut" {
        place.clone()
    } else {
        format!("{place}'s {noun}")
    };
    let how = if mutable { "mutably" } else { "immutably" };
    let by = text.strip_prefix(&format!("{subject} is {how} borrowed by "))?;
    let by = if mutable {
        by.strip_suffix(&format!("; {place} can't be used while the borrow is live"))?
    } else if indirect {
        by
    } else {
        by.strip_suffix(&format!("; {place} is read-only while the borrow is live"))?
    };
    let by = if indirect {
        by.strip_suffix(&format!(" through {place}"))?
    } else {
        by
    };
    if m.numbered
        .get(&dst)
        .or_else(|| m.names.get(&dst))
        .is_some_and(|n| n == by)
    {
        return Some(());
    }
    if let Some(step) = m.steps.get(&(at.0, at.1 + 1)) {
        if step.operation == "ref"
            && matches!(step.inputs.as_slice(),[a] if a.path=="_*" && a.local==dst && a.mode==i.mode)
            && operand(step, "Store").is_some_and(|l| {
                m.numbered
                    .get(&l)
                    .or_else(|| m.names.get(&l))
                    .is_some_and(|n| n == by)
            })
        {
            return Some(());
        }
    }
    if by.ends_with('!') && !indirect && !mutable {
        let claim =
            format!("{by} borrows {place} for formatting through an implicit shared reference");
        borrowing::borrow_call(g, at, i.local, dst, false, &place, &claim)?;
        return Some(());
    }
    if passed(m, at, by).is_some() || slice_method(g, at, by).is_some() {
        return Some(());
    }
    if m.bindings
        .keys()
        .any(|l| installed(m, at, *l, by).is_some())
    {
        return Some(());
    }
    None
}

pub(super) fn other(
    g: &Graph<'_>,
    k: u32,
    h: u32,
    obs: &[Obs],
    template: &str,
    text: &str,
) -> Option<()> {
    let m = &g.b.mir;
    let name = |i| m.numbered.get(&i).or_else(|| m.names.get(&i));
    let b = &g.b.borrows[&k];
    let [i] = m.steps[&b.at].inputs.as_slice() else {
        return None;
    };
    let place = if i.path == "_*" {
        format!("the data behind {}", name(i.local)?)
    } else {
        binding::place_name(m, i.local, &i.path)?
    };
    let text = text.trim_end_matches('.');
    let borrower = name(h)?;
    let kind = if m.mutable.contains(&h) {
        "mutable"
    } else {
        "shared"
    };
    match template {
        "borrow.held" => (text == format!("{borrower} held this borrow")).then_some(()),
        "borrow.stops" => {
            let ended = obs.iter().all(|o| {
                o.start.via.is_some_and(|p| {
                    g.b.regions
                        .get(&b.region)
                        .is_some_and(|r| r.contains(&p) && !r.contains(&o.start.at))
                })
            });
            (text==format!("{borrower} doesn't use this borrow again on this path")
            || ended && text.strip_prefix("The ").or_else(||text.strip_prefix("the "))==Some(&format!("borrow ended here; its holder {borrower} doesn't use it again on this path"))
            || obs.iter().all(|o|g.b.regions[&b.region].contains(&o.start.at))
            && text==format!("{borrower} stops using its {kind} reference; the borrow continues: {place} stays borrowed")).then_some(())
        }
        "borrow.continues" => {
            if text == format!("{place} stays borrowed while the `for` loop's iterator is in use") {
                return fam1::iterator_use(g, k, b.at).map(|_| ());
            }
            if text == format!("{place} stays borrowed") {
                return Some(());
            }
            if text
                == format!(
                    "A reference here is no longer used, but the borrow checker still tracks the borrow: {place} stays borrowed"
                )
            {
                // The reference left behind must not have another read.
                return obs
                    .iter()
                    .all(|o| no_more_reads(g, h, o.start.at) && g.b.holders(k).contains(&h))
                    .then_some(());
            }
            None
        }
        _ => None,
    }
}

pub(super) fn no_more_reads(g: &Graph<'_>, h: u32, at: Loc) -> bool {
    !g.b.mir.steps.iter().any(|(&p, s)| {
        s.uses.contains(&h)
            && !g.b.fake_reads.contains(&p)
            && (p.0 == at.0 && p >= at
                || g.edges[&at.0]
                    .1
                    .iter()
                    .any(|t| fam1::reaches(g, t.0, p.0, None)))
    })
}

// Guard checking introduces a shallow borrow of the match place.
// Use its compiler span to check the printed location of the
// scrutinee, only after identifying the actual runtime comparison.
// Neither PlaceMention nor FakeRead is a runtime use.
pub(super) fn match_end(
    g: &Graph<'_>,
    k: u32,
    h: u32,
    name: &str,
    obs: &[Obs],
    text: &str,
) -> Option<()> {
    let [o] = obs else { return None };
    let m = &g.b.mir;
    let loan = &g.b.borrows[&k];
    let via = o.start.via?;
    let region = g.b.regions.get(&loan.region)?;
    if !region.contains(&via) || region.contains(&o.start.at) || !g.b.fake_reads.contains(&via) {
        return None;
    }
    let guard = operand(&m.steps[&via], "Inspect")?;
    let (&at, fake) = m
        .steps
        .iter()
        .find(|(_, s)| operand(s, "Store") == Some(guard))?;
    if !fake
        .operands
        .iter()
        .any(|(i, k, _)| *i == h && k == "FakeBorrow")
        || !g.edges[&at.0].1.contains(&(via.0, 0))
    {
        return None;
    }
    let line = fake.written.as_ref()?.split_once(':')?.0;
    if text != format!("The borrow ended after {name}'s last use at {line} on this path") {
        return None;
    }
    let mut reads = m.steps.iter().filter(|(p, s)| {
        !g.b.fake_reads.contains(*p)
            && s.operands.iter().any(|(l, r, _)| {
                *l == h && matches!(r.as_str(), "Copy" | "Move" | "Borrow" | "SharedBorrow")
            })
    });
    let (&p, read) = reads.next()?;
    if reads.next().is_some()
        || !region.contains(&p)
        || !fam1::reaches(g, p.0, at.0, None)
        || read.operation != "ref"
        || p.1 == 0
    {
        return None;
    }
    let mention = &m.steps[&(p.0, p.1 - 1)];
    (mention.span == fake.span
        && operand(mention, "PlaceMention") == Some(h)
        && m.steps[&g.edges[&p.0].0]
            .inputs
            .iter()
            .any(|i| Some(i.local) == operand(read, "Store")))
    .then_some(())
}

// For a two-test let-chain, follow only executable successors. Each
// test's false arm must end storage of precisely the bindings that
// were made on that prefix before entering the common failure block.
pub(super) fn chain(g: &Graph<'_>, base: u32, issue: Loc, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let lender = binding::place_name(m, base, "_")?;
    let mut bb = 0;
    let mut seen = BTreeSet::new();
    let mut fail = None;
    let mut made = Vec::new();
    for n in 1..=2 {
        loop {
            if !seen.insert(bb) {
                return None;
            }
            let (term, succ) = g.edges.get(&bb)?;
            for (&at, s) in m.steps.range((bb, 0)..=*term) {
                if s.direct_ref
                    && matches!(s.inputs.as_slice(),[i] if i.local==base && i.path=="_" && i.mode=="shared")
                {
                    let holder = operand(s, "Store")?;
                    if !g
                        .b
                        .issued
                        .iter()
                        .any(|(k, p)| *p == at && g.b.borrows[k].base == Some(base))
                    {
                        return None;
                    }
                    made.push((at, holder, binding::place_name(m, holder, "_")?));
                }
            }
            if let Some(sw) = g.switches.get(term) {
                if !sw.boolean || sw.value.is_some() || made.len() != n {
                    return None;
                }
                let mut edge = sw.target(0)?;
                let mut pending: BTreeSet<_> = made.iter().map(|v| v.1).collect();
                let mut route = BTreeSet::new();
                while !pending.is_empty() || fail.is_some_and(|f| edge != f) {
                    if !route.insert(edge) {
                        return None;
                    }
                    let (end, targets) = g.edges.get(&edge)?;
                    for s in m.steps.range((edge, 0)..=*end).map(|(_, s)| s) {
                        if pending.iter().any(|h| s.uses.contains(h)) {
                            return None;
                        }
                        pending.retain(|h| s.stmt != format!("StorageDead(_{h});"));
                    }
                    let [next] = targets.as_slice() else {
                        return None;
                    };
                    edge = next.0;
                }
                if !m.imaginary.values().any(|&b| b == edge) {
                    return None;
                }
                fail = Some(edge);
                bb = sw.target(1)?;
                break;
            }
            let [next] = succ.as_slice() else { return None };
            bb = next.0;
        }
    }
    let [(aa, _, a), (ba, _, b)] = made.as_slice() else {
        return None;
    };
    let expected = format!(
        "{a} borrows {lender} by shared reference, and {a} goes out of scope when the condition turns out false. If {b} was bound, it borrowed {lender} by shared reference and goes out of scope when the condition turns out false. When the condition turns out false, the else branch runs."
    );
    (a != b && [*aa, *ba].contains(&issue) && text == expected).then(|| {
        format!(
            "{} {} and {} {} -> failure bb{}",
            fmt(*aa),
            m.steps[aa].stmt,
            fmt(*ba),
            m.steps[ba].stmt,
            fail.unwrap()
        )
    })
}

// A temporary tuple can use one staging local per operand. Resolve
// only a unique direct move or copy, never arbitrary expression text.
pub(super) fn tuple_inputs(m: &Mir, l: u32) -> Option<String> {
    let store = fam2a::definition(m, l)?;
    let [a, b] = store.inputs.as_slice() else {
        return None;
    };
    if !store.product || !store.stmt.starts_with(&format!("_{l} = (")) {
        return None;
    }
    let source = |i: &holders::typed::Input| {
        if i.path != "_" {
            return None;
        }
        if let Some(n) = binding::place_name(m, i.local, "_") {
            return Some(n);
        }
        let step = fam2a::definition(m, i.local)?;
        let [src] = step.inputs.as_slice() else {
            return None;
        };
        if step.operation != "use" {
            return None;
        }
        binding::place_name(m, src.local, &src.path)
    };
    Some(format!("({}, {})", source(a)?, source(b)?))
}

// Prove which reference field was installed. The aggregate must be
// formed in the straight-line prefix of the actual branch test.
pub(super) fn sibling(g: &Graph<'_>, issue: Loc, h: u32, name: &str, text: &str, at: Loc) -> bool {
    let prove = || -> Option<()> {
        let m = &g.b.mir;
        let end = if issue.0 == at.0 {
            at
        } else {
            let (term, next) = g.edges.get(&issue.0)?;
            if next.as_slice() != [(at.0, 0)]
                || g.edges
                    .iter()
                    .any(|(&bb, (_, edges))| bb != issue.0 && edges.contains(&(at.0, 0)))
                || m.steps
                    .range((at.0, 0)..at)
                    .any(|(_, s)| s.defs.contains(&h))
            {
                return None;
            }
            *term
        };
        if issue >= end || m.exposed.contains_key(&h) {
            return None;
        }
        let src = &m.steps[&issue];
        let [arg] = src.inputs.as_slice() else {
            return None;
        };
        if arg.mode != "shared" || !src.direct_ref {
            return None;
        }
        let root = binding::place_name(m, arg.local, &arg.path)?;
        let mut slot = operand(src, "Store")?;
        let mut field = None;
        for (_, def) in m.steps.range((issue.0, issue.1 + 1)..end) {
            if def.parts.iter().any(|(l, _, _)| *l == h) {
                if !def.product || operand(def, "Store") != Some(h) || field.is_some() {
                    return None;
                }
                let i = def
                    .inputs
                    .iter()
                    .find(|i| i.local == slot && i.path == "_")?;
                field = Some(binding::place_name(m, h, &format!("_.{}", i.index))?);
            } else if def.operation == "ref"
                && matches!(def.inputs.as_slice(), [i] if i.mode=="shared" && i.local==slot && i.path=="_*")
            {
                slot = operand(def, "Store")?;
            } else if field.is_none() && def.defs.contains(&slot)
                || def.defs.contains(&h) && field.is_some()
            {
                return None;
            }
        }
        let f = field?;
        (text==format!("On the If path, the shared reference {f} holds here is not used again. Its line goes on because the borrow checker still tracks the borrow on another path through the containing value. {f} is a shared reference to {root}") && f.starts_with(name)).then_some(())
    };
    prove().is_some()
}

// Within an issuing block, transport a particular reference through
// actual Use operands and compiler-inserted reborrows. Do not walk
// through a call, a predecessor join, or a writable alias. Stop at the
// first user binding: a later copy is not the original borrower.
fn route(m: &Mir, at: Loc, dest: Option<(u32, &str)>, method: Option<&str>) -> Option<Loc> {
    let s = m.steps.get(&at)?;
    let [source] = s.inputs.as_slice() else {
        return None;
    };
    if s.operation != "ref" || !matches!(source.mode.as_str(), "mut" | "shared") {
        return None;
    }
    let mut temp = operand(s, "Store")?;
    let ty = if source.mode == "mut" {
        "mut"
    } else {
        "shared"
    };
    let match_dest = |temp, path: &str, n: &str| {
        if binding::place_name(m, temp, path).as_deref() == Some(n) {
            return true;
        }
        let Some(index) = path.strip_prefix("_.").and_then(|p| p.parse().ok()) else {
            return false;
        };
        m.drop_fields.get(&(temp, index)).is_some_and(|field| {
            m.numbered
                .get(&temp)
                .or_else(|| m.names.get(&temp))
                .is_some_and(|name| n == format!("{name}.{field}"))
        })
    };
    let mut path = String::from("_");
    let mut installed = at;
    if dest.is_some_and(|(l, n)| temp == l && binding::place_name(m, l, "_").as_deref() == Some(n))
    {
        return Some(at);
    }
    for (&p, step) in m.steps.range((at.0, at.1 + 1)..=(at.0, u32::MAX)).take(128) {
        if m.exposed.contains_key(&temp) {
            return None;
        }
        let input = step.inputs.iter().find(|i| i.local == temp);
        if let Some(i) = input {
            if method.is_some_and(|name| call(step, name))
                && path == "_"
                && i.path == "_"
                && i.ty == ty
                && matches!(i.mode.as_str(), "move" | "copy")
            {
                return Some(p);
            }
            if m.bindings.contains_key(&temp) {
                return None;
            }
            if step.operation == "ref" && path == "_" && i.path == "_*" && i.mode == source.mode {
                let next = operand(step, "Store")?;
                if !m.ref_types.contains_key(&temp)
                    || m.ref_types.get(&next) != m.ref_types.get(&temp)
                {
                    return None;
                }
            } else if (step.operation == "use" || step.product)
                && i.path == "_"
                && matches!(i.mode.as_str(), "move" | "copy")
            {
                if step.product {
                    path.insert_str(1, &format!(".{}", i.index))
                }
            } else {
                return None;
            }
            let (out, to, _) = step.dest.as_ref()?;
            if *out != operand(step, "Store")? {
                return None;
            }
            temp = *out;
            if to != "_" {
                path.insert_str(1, to.strip_prefix('_')?)
            }
            installed = p;
        } else if step.defs.contains(&temp) || step.parts.iter().any(|(v, _, _)| *v == temp) {
            return None;
        }
        if dest.is_some_and(|(l, n)| temp == l && match_dest(l, &path, n)) {
            return Some(installed);
        }
    }
    None
}
pub(super) fn installed(m: &Mir, at: Loc, h: u32, name: &str) -> Option<Loc> {
    let n = m.numbered.get(&h).or_else(|| m.names.get(&h))?;
    if !name.starts_with(n) {
        return None;
    }
    route(m, at, Some((h, name)), None)
}
pub(super) fn passed(m: &Mir, at: Loc, name: &str) -> Option<Loc> {
    route(m, at, None, Some(name))
}

// The causal clause "because X could refer to it" needs more than
// inclusion in the same region. Find a concrete installation and a
// use reachable within the loan before that installation is killed.
fn possible_use(g: &Graph<'_>, k: u32, h: u32, name: &str) -> Option<()> {
    let b = g.b;
    let loan = b.borrows.get(&k)?;
    let m = &b.mir;
    // A derived local may point only to a field, or be a closure
    // capturing a reborrow. Neither establishes referent identity.
    let install = installed(m, loan.at, h, name)?;
    used_in_region(g, k, h, install)
}

fn used_in_region(g: &Graph<'_>, k: u32, h: u32, install: Loc) -> Option<()> {
    let b = g.b;
    let loan = b.borrows.get(&k)?;
    let m = &b.mir;
    let region = b.regions.get(&loan.region)?;
    let mut seen = BTreeSet::new();
    let mut todo = vec![(install.0, install.1 + 1)];
    while let Some(p) = todo.pop() {
        if !seen.insert(p) || !region.contains(&p) || b.killed.contains(&(k, p)) || p == loan.at {
            continue;
        }
        let s = &m.steps[&p];
        if s.uses.contains(&h) && !b.fake_reads.contains(&p) && !s.stmt.starts_with("PlaceMention(")
        {
            return Some(());
        }
        if s.defs.contains(&h) || s.parts.iter().any(|(v, _, _)| *v == h) {
            continue;
        }
        let (term, next) = g.edges.get(&p.0)?;
        if *term == p {
            todo.extend(next)
        } else {
            todo.push((p.0, p.1 + 1))
        }
    }
    None
}
