//! Predicates for the extra assertions in a compound range. Never read
//! renderer verdicts. The matching primary proposition must pass too.
use super::*;

pub(super) fn judge(
    g: &Graph<'_>,
    c: &Claim,
    obs: &[Obs],
    r: &surface::Record,
    slot: &str,
) -> Verdict {
    prove(g, c, obs, r, slot).map_or(Verdict::Skip("unproved relation"), Verdict::Pass)
}

fn prove(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Option<String> {
    if !obligations::bundle(r, slot)
        || c.subject.binding == 0
        || !c.subject.fields.is_empty()
            && !matches!(
                c.template.as_str(),
                "binding.member" | "binding.restricted" | "binding.sharer" | "binding.flag"
            )
    {
        return None;
    }
    if !r.qualifier.is_empty()
        && r.claims[0].template.starts_with("binding.")
        && !matches!(obs, [o] if borrowing::qualified(g, o.start.at, &r.qualifier))
    {
        return None;
    }
    let m = &g.b.mir;
    let h = c.subject.binding;
    let text = r.text.strip_suffix('.').unwrap_or(&r.text);

    if matches!(
        c.template.as_str(),
        "binding.read" | "binding.write" | "binding.referent" | "binding.initial"
    ) {
        return reference(g, c, obs, slot, text);
    }
    if matches!(c.template.as_str(), "borrow.method" | "borrow.projection")
        || c.template == "borrow.restriction"
            && r.claims[0].template == "borrow.origin"
            && text.starts_with("The ")
    {
        return through(
            g,
            c,
            obs,
            slot,
            text,
            r.claims[0].template == "borrow.origin",
        );
    }
    if c.template == "transfer.payload" {
        return payload(g, c, obs, slot, text, &r.claims[0].template);
    }
    if c.template == "borrow.duration" {
        return duration(g, c, obs, slot, text);
    }
    if r.claims[0].template == "borrow.end" {
        return endpoint(g, c, obs, slot, text);
    }
    if c.template == "borrow.source" {
        let [o] = obs else { return None };
        let at = o.start.at;
        let step = &m.steps[&at];
        let [src] = step.inputs.as_slice() else {
            return None;
        };
        let source = binding::place_name(m, src.local, &src.path)?;
        let mode = if m.mutable.contains(&h) {
            "mutable"
        } else {
            "shared"
        };
        return (o.start.phase == Phase::At
            && o.start.via.is_none()
            && c.subject.issue.as_deref().and_then(witness::loc) == Some(at)
            && c.marks == [format!("Operand({})", fmt(at))]
            && step.direct_ref
            && step.operation == "ref"
            && !m.indirect.contains(&at)
            && operand(step, "Store") == Some(h)
            && src.mode == if mode == "mutable" { "mut" } else { "shared" }
            && src.path == "_"
            && !m.exposed.contains_key(&h)
            && m.refs.contains(&h)
            && binding::place_name(m, h, "_")? == slot
            && fam1::reaches(g, 0, at.0, None)
            && (text == format!("{slot} is a {mode} reference to {source}")
                || text
                    == format!(
                        "The borrow checker keeps {source} borrowed while {slot} is in use"
                    )))
        .then(|| format!("{} {} from _{} {source}", fmt(at), step.stmt, src.local));
    }

    if r.claims[0].template == "binding.lent" {
        return loan_span(g, c, obs, slot, text);
    }
    if matches!(c.template.as_str(), "init.source" | "init.second") {
        let (first, second) = obligations::staged_sources(text, slot)?;
        let source = if c.template == "init.source" {
            first
        } else {
            second?
        };
        let description = staging::description(text, slot)?;
        if m.refs.contains(&h) {
            let mode = if m.mutable.contains(&h) {
                "mutable"
            } else {
                "shared"
            };
            if description != format!("is a {mode} reference to {source}") {
                return None;
            }
            epochs::proves(g, h, source, obs, None)?;
        } else {
            if !description.starts_with("holds references to ") {
                return None;
            }
            epochs::carries(g, h, source, obs)?;
        }
        return Some(format!(
            "_{h} retains a reference to {source} on {}",
            c.witness
        ));
    }
    if c.template == "binding.assignment" {
        return assignment(g, c, obs, slot, text);
    }
    // Init proves the observation at the join. Require the other
    // sentence's actual arm store, classification and uninterrupted
    // retention as well, including the edge of a returning call.
    if c.template == "init.producer" {
        let label = staging::description(text, slot)?;
        staging::proves(g, c, obs, label)?;
        let mut producers = vec![];
        for o in obs {
            let p = staging::producer(g, o.start, h)?;
            producers.push(format!("{} {}", fmt(p), m.steps[&p].stmt));
        }
        return Some(format!(
            "{} until {}",
            producers.join(", "),
            c.completion.as_ref()?
        ));
    }

    let [o] = obs else { return None };
    let at = o.start.at;
    if o.start.phase != Phase::At
        || o.start.via.is_some()
        || !fam1::reaches(g, 0, at.0, None)
        || c.template != "borrow.restriction" && c.marks != [format!("Operand({})", fmt(at))]
    {
        return None;
    }
    let step = m.steps.get(&at)?;
    if matches!(
        c.template.as_str(),
        "borrow.receiver" | "borrow.autoref" | "borrow.read" | "borrow.write"
    ) {
        let at_issue = r.claims[0].template == "borrow.issue";
        return receiver(g, c, at, slot, text, at_issue);
    }
    if matches!(
        c.template.as_str(),
        "binding.contents" | "binding.member" | "binding.destruction"
    ) {
        return cleanup(g, c, at, slot, text);
    }
    if c.template == "transfer.write" {
        // Resolve the exact occurrence and argument again. Passing a
        // shared coercion of a mutable input confers no write access.
        let query = fam2b::Query::new(c)?;
        let fam2b::Flow::PassedByRef {
            mutable: true,
            callee,
            arg: Some(n),
        } = query.flow
        else {
            return None;
        };
        let input = step.inputs.iter().find(|i| i.index as usize == n)?;
        if at != callee || input.ty != "mut" || input.path != "_" {
            return None;
        }
        let Verdict::Pass(evidence) = fam2a::judge(g, &r.claims[0], obs, r, slot) else {
            return None;
        };
        return Some(format!("{} argument {n} is mutable, {evidence}", fmt(at)));
    }
    if c.template == "transfer.result" {
        let fam2b::Flow::Returned {
            producer: Some(p),
            to,
        } = fam2b::Query::new(c)?.flow
        else {
            return None;
        };
        let callee = text
            .strip_prefix("Move from the value returned by ")?
            .strip_suffix(&format!(" to {slot}"))?;
        if p != at
            || to != h
            || operand(step, "Call") != Some(h)
            || m.bindings.get(&h)?.copy
            || binding::place_name(m, h, "_")? != slot
            || g.edges[&at.0].1.is_empty()
        {
            return None;
        }
        binding::returned(m, at, callee)?;
        return Some(format!("{} {} produces _{h}", fmt(at), step.stmt));
    }
    if c.template == "binding.flag" {
        // A switch guarding a different field or the replacement of
        // this binding is insufficient. The elaborated drop and this
        // exact whole-place terminator must agree.
        if text
            == format!("On this path, any initialized value still held by {slot} is dropped here")
        {
            let block = if c.subject.fields.is_empty() {
                step.elaborated.filter(|(_, flag)| *flag)?.0
            } else {
                *step.guarded_fields.get(&c.subject.fields)?
            };
            return (operand(step, "Drop") == Some(h) && step.flag != "replace")
                .then(|| format!("{} {} guarded at bb{block} for {slot}", fmt(at), step.stmt));
        }
        let (block, true) = step.elaborated? else {
            return None;
        };
        return (operand(step, "Drop") == Some(h)
            && step.flag != "replace"
            && m.bindings.get(&h)?.resource)
            .then(|| {
                format!(
                    "{} {} gated by elaborated drop bb{block}",
                    fmt(at),
                    step.stmt
                )
            });
    }
    if c.template.starts_with("format.") {
        // Follow the tuple in *both* directions, including its field.
        // A different invocation on the same row is not a witness.
        let (issue, call) = match r.claims[0].template.as_str() {
            "flow.passed" => (binding::format_argument(g, at, h, slot, text, true)?.0, at),
            "borrow.issue" => {
                let dst = operand(step, "Store")?;
                (
                    at,
                    borrowing::borrow_call(g, at, h, dst, false, slot, text)?,
                )
            }
            _ => return None,
        };
        let borrow = &m.steps[&issue];
        let [src] = borrow.inputs.as_slice() else {
            return None;
        };
        let dst = operand(borrow, "Store")?;
        if !borrow.expansion
            || !borrow.direct_ref
            || src.mode != "shared"
            || src.local != h
            || binding::place_name(m, h, &src.path)? != slot
            || m.bindings.contains_key(&dst)
            || !m.steps[&call].expansion
            || m.steps[&call].origin != borrow.origin
        {
            return None;
        }
        if c.template == "format.implicit" {
            let (start, proof) = binding::format_argument(g, call, h, slot, text, true)?;
            return (start == issue).then_some(proof);
        }
        // The format argument is formed by borrowing the place, not
        // moving it. Exclude an intervening move, including another
        // operand in this invocation, up to the format constructor.
        if borrowing::borrow_call(g, issue, h, dst, false, slot, text)? != call
            || m.steps[&call]
                .operands
                .iter()
                .any(|(l, k, _)| *l == h && k == "Move")
        {
            return None;
        }
        return Some(format!(
            "{} {} retained _{h} to {}",
            fmt(issue),
            borrow.stmt,
            fmt(call)
        ));
    }
    if c.subject.issue.as_deref().and_then(witness::loc) != Some(at)
        || step.operation != "ref"
        || !step.direct_ref
        || m.indirect.contains(&at)
    {
        return None;
    }
    let [src] = step.inputs.as_slice() else {
        return None;
    };
    let dst = operand(step, "Store")?;
    if src.local != h || binding::place_name(m, h, &src.path)? != slot || !m.refs.contains(&dst) {
        return None;
    }
    let loan = c.subject.loan?;
    let info = g.b.borrows.get(&loan)?;
    if !g.b.issued.contains(&(loan, at)) || info.at != at || info.base != Some(h) {
        return None;
    }
    let mutable = src.mode == "mut";
    if (src.mode != "shared" && !mutable) || m.mutable.contains(&dst) != mutable {
        return None;
    }
    match c.template.as_str() {
        "borrow.target" => {
            let label = binding::place_name(m, dst, "_")?;
            let mode = if mutable { "Mutable" } else { "Immutable" };
            (src.path == "_"
                && !m.exposed.contains_key(&dst)
                && text == format!("{mode} borrow from {slot} to {label}"))
            .then(|| format!("{} {} destination _{dst} = {label}", fmt(at), step.stmt))
        }
        "borrow.restriction" => {
            // Only loans of a whole place. Do not infer an exclusive
            // restriction during a two-phase reservation or read-only
            // access for data permitting interior mutation.
            if src.path != "_"
                || !mutable && !step.frozen_ref
                || !m.bindings.contains_key(&h)
                || text.starts_with(&format!("{slot}'s resource ")) && !m.bindings[&h].resource
            {
                return None;
            }
            let restriction = if mutable {
                "can't be used"
            } else {
                "is read-only"
            };
            (text.ends_with(&format!("; {slot} {restriction} while the borrow is live"))).then(
                || {
                    format!(
                        "bw{loan} {} {} direct {} of _{h}",
                        fmt(at),
                        step.stmt,
                        src.mode
                    )
                },
            )
        }
        _ => None,
    }
}

/// The reference *type* alone is insufficient. The capability must
/// hold over the displayed span, and a name requires its own origin.
/// A caller's initial argument and its current referent are different
/// propositions. Reassignment rules out the shortcut through the input.
fn reference(g: &Graph<'_>, c: &Claim, obs: &[Obs], slot: &str, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let h = c.subject.binding;
    if !m.refs.contains(&h)
        || m.exposed.contains_key(&h)
        || binding::place_name(m, h, "_")? != slot
        || !obs.iter().all(|o| g.valid(o))
    {
        return None;
    }
    let mutable = m.mutable.contains(&h);
    let mode = if mutable { "mutable" } else { "shared" };
    let proof = binding::initialized(g, c, obs, h)?;
    match c.template.as_str() {
        "binding.read" | "binding.write" => {
            let noun = if *m.targets.get(&h)? {
                "resource"
            } else {
                "value"
            };
            let prefix = if mutable {
                binding::exclusive(g, h, obs)?;
                let shared_slot = m
                    .ref_types
                    .get(&h)
                    .is_some_and(|ty| ty.starts_with("&mut &") && !ty.starts_with("&mut &mut "));
                if shared_slot {
                    format!(
                        "{slot} mutably borrows a shared reference. You can replace *{slot}, but direct assignment to **{slot} is forbidden"
                    )
                } else {
                    format!(
                        "{slot} holds a mutable reference; it can read and write the borrowed {noun}"
                    )
                }
            } else {
                if c.template == "binding.write" {
                    return None;
                }
                format!("{slot} holds an immutable reference; it can read the borrowed {noun}")
            };
            // Without a named target, there is no separate origin
            // proof over the stroke. Require actual demand for this
            // reference at the far end, before another assignment.
            if text == prefix {
                read_after(g, h, obs)?;
            }
            (text == prefix || text.strip_prefix(&prefix)?.starts_with(". "))
                .then(|| format!("{} _{h} {mode} {noun} {proof}", c.template))
        }
        "binding.initial" | "binding.referent" => {
            let (_, target) = text.split_once(&format!(". {slot} is a {mode} reference to "))?;
            if target == format!("the caller's value (initially *{slot})") {
                if h > m.args || !m.input_refs.contains(&h) || m.closure_body {
                    return None;
                }
                if c.template == "binding.initial" {
                    return Some(format!("formal argument _{h} {mode} {slot}, {proof}"));
                }
                if m.steps
                    .values()
                    .any(|step| step.dest.as_ref().is_some_and(|d| d.0 == h && d.1 == "_"))
                {
                    return None;
                }
            } else {
                if c.template == "binding.initial" {
                    return None;
                }
                epochs::proves(g, h, target, obs, None)?;
            }
            Some(format!("_{h} {mode} points to {target}, {proof}"))
        }
        _ => None,
    }
}

/// In safe code, a real use requires that the reference remain valid.
/// Initialization alone could survive past the referent's destruction.
/// Follow only a straight continuation with no intervening definition
/// or exit. Earlier iterations and reads before the cut cannot help.
fn read_after(g: &Graph<'_>, h: u32, obs: &[Obs]) -> Option<()> {
    let m = &g.b.mir;
    for o in obs {
        let [end] = o.stops.as_slice() else {
            return None;
        };
        if end.phase != Phase::Before || end.via.is_some() {
            return None;
        }
        let mut at = end.at;
        let mut seen = BTreeSet::new();
        loop {
            if !seen.insert(at) || seen.len() > 128 {
                return None;
            }
            let step = m.steps.get(&at)?;
            if step.uses.contains(&h)
                && !g.b.fake_reads.contains(&at)
                && step.operands.iter().any(|(local, kind, _)| {
                    *local == h
                        && matches!(kind.as_str(), "Move" | "Copy" | "SharedBorrow" | "Borrow")
                })
            {
                break;
            }
            if step.defs.contains(&h)
                || step.parts.iter().any(|(v, _, _)| *v == h)
                || m.indirect.contains(&at)
            {
                return None;
            }
            let (term, successors) = g.edges.get(&at.0)?;
            if at == *term {
                let [next] = successors.as_slice() else {
                    return None;
                };
                at = *next;
            } else {
                at.1 += 1;
            }
        }
    }
    Some(())
}

/// Check identity at the *last live cut*, not merely somewhere in
/// the region. The release concerns only this loan. In particular
/// another live loan can still prevent access. For the non-move
/// conclusion reject any consumed lender at the edge.
fn endpoint(g: &Graph<'_>, c: &Claim, obs: &[Obs], slot: &str, text: &str) -> Option<String> {
    let b = g.b;
    let m = &b.mir;
    let k = c.subject.loan?;
    let loan = b.borrows.get(&k)?;
    let issue = loan.at;
    let base = loan.base?;
    let step = m.steps.get(&issue)?;
    let [src] = step.inputs.as_slice() else {
        return None;
    };
    let live = b.regions.get(&loan.region)?;
    let mode = match src.mode.as_str() {
        "mut" => "mutable",
        "shared" => "shared",
        _ => return None,
    };
    if !b.issued.contains(&(k, issue))
        || step.operation != "ref"
        || src.local != base
        || !fam1::reaches(g, 0, issue.0, None)
        || !obs.iter().all(|o| {
            g.valid(o)
                && o.start.via.is_some_and(|p| live.contains(&p))
                && !live.contains(&o.start.at)
        })
    {
        return None;
    }
    let evidence = format!("bw{k} {} {} ends on {}", fmt(issue), step.stmt, c.witness);
    let h = c.subject.binding;
    if c.template == "borrow.release"
        && text == format!("This {mode} borrow ends here; that loan no longer restricts access")
    {
        return Some(evidence);
    }
    // Folded endings on a holder column name the original lender.
    // Do not derive that name from the current contents of the holder.
    if text.starts_with("The ")
        && step.direct_ref
        && src.path == "_"
        && !m.indirect.contains(&issue)
        && !m.exposed.contains_key(&base)
        && c.subject.issue.as_deref().and_then(witness::loc) == Some(issue)
        && matches!(c.template.as_str(), "borrow.source" | "borrow.release")
    {
        let owner = binding::place_name(m, base, "_")?;
        return (text
            == format!(
                "The {mode} borrow of {owner} ends here; that loan no longer restricts access"
            ))
        .then(|| format!("{evidence}, _{base} = {owner}"));
    }
    if !step.direct_ref
        || !m.refs.contains(&h)
        || binding::place_name(m, h, "_")? != slot
        || m.indirect.contains(&issue)
        || m.exposed.contains_key(&base)
        || !epochs::ends_in(g, h, issue, obs)
    {
        return None;
    }
    let owner = binding::place_name(m, base, &src.path)?;
    let head = format!("{slot}'s {mode} borrow of {owner} ends");
    if c.template == "borrow.source" {
        let adj = if mode == "shared" {
            "immutable"
        } else {
            "mutable"
        };
        return (text == format!("{slot}'s {adj} borrow ends; this is the borrow of {owner}")
            || text.starts_with(&format!("{head}. ")))
        .then(|| format!("{evidence}, _{h} via {owner}"));
    }
    let release = format!("{head}. This borrow no longer restricts access to {owner}");
    if c.template == "borrow.release" {
        return (text == release || text.starts_with(&format!("{release}. "))).then_some(evidence);
    }
    let dst = operand(step, "Store")?;
    let noun = if m.resource.contains(&dst) {
        "resource"
    } else {
        "value"
    };
    if c.template != "borrow.preserved"
        || text != format!("{release}. Ending the borrow doesn't move the {noun}")
        || obs.iter().any(|o| {
            m.steps[&o.start.via.unwrap()]
                .operands
                .iter()
                .any(|(l, k, _)| *l == base && matches!(k.as_str(), "Move" | "Drop"))
        })
    {
        return None;
    }
    Some(format!("{evidence}, no move of _{base}"))
}

/// On the lender's line, name the exact reference that spans the
/// observation. For exclusive access require an immediate direct
/// borrow of the exact displayed place, excluding reservations.
fn loan_span(g: &Graph<'_>, c: &Claim, obs: &[Obs], slot: &str, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let root = c.subject.binding;
    let p = witness::loc(c.subject.issue.as_deref()?)?;
    let step = m.steps.get(&p)?;
    let dst = operand(step, "Store")?;
    let [src] = step.inputs.as_slice() else {
        return None;
    };
    let holder = binding::place_name(m, dst, "_")?;
    let noun = if *m.targets.get(&dst)? {
        "resource"
    } else {
        "value"
    };
    if !step.direct_ref
        || step.operation != "ref"
        || src.local != root
        || binding::place_name(m, root, &src.path)? != slot
        || if c.subject.fields.is_empty() {
            src.path != "_"
        } else {
            let (suffix, _, _) = m.components.get(&(root, c.subject.fields.clone()))?;
            slot != format!("{}{suffix}", binding::place_name(m, root, "_")?)
        }
        || m.indirect.contains(&p)
        || m.exposed.contains_key(&root)
        || m.exposed.contains_key(&dst)
        || !obs.iter().all(|o| g.valid(o))
    {
        return None;
    }
    let expected = match (c.template.as_str(), src.mode.as_str()) {
        ("binding.sharer", "shared") => format!(
            "{slot}'s {noun} is being shared by one or more variables. {holder} holds a shared borrow"
        ),
        ("binding.restricted", "mut") => format!(
            "{slot}'s {noun} is mutably borrowed by {holder}; {slot} can't be used until the borrow ends"
        ),
        _ => return None,
    };
    if text != expected {
        return None;
    }
    let (&k, _) = g.b.borrows.iter().find(|(k, loan)| {
        loan.at == p && loan.base == Some(root) && g.b.issued.contains(&(**k, p))
    })?;
    if m.derived.contains(&(dst, p)) {
        binding::live_loan(g, obs, k, p)?;
    } else {
        epochs::proves(g, dst, slot, obs, Some(p))?;
    }
    let proof = binding::initialized(g, c, obs, dst)?;
    Some(format!(
        "{} {} from _{root} to _{dst} {proof}",
        fmt(p),
        step.stmt
    ))
}

/// A receiver is argument zero of the resolved method. A call
/// annotation starts at the terminator; the dot starts at the Ref.
/// Meet at the same temporary in the same block. In particular,
/// mutable access at an input loan cannot prove mutable passage.
fn receiver(
    g: &Graph<'_>,
    c: &Claim,
    at: Loc,
    slot: &str,
    text: &str,
    at_issue: bool,
) -> Option<String> {
    let m = &g.b.mir;
    let root = c.subject.binding;
    let call = g.edges.get(&at.0)?.0;
    let step = m.steps.get(&call)?;
    let arg = step.inputs.first()?;
    let dst = arg.local;
    let name = step.operation.strip_prefix("call:")?.rsplit("::").next()?;
    let mode = match arg.ty.as_str() {
        "mut" => "mutable",
        "shared" => "shared",
        _ => return None,
    };
    let implicit = text.starts_with(&format!("{slot} is passed to "));
    let sentence = if implicit {
        format!("{slot} is passed to {name} by {mode} reference (as self, implicitly borrowed)")
    } else {
        format!("A {mode} reference through {slot} is passed to {name} (as self)")
    };
    if !step.method
        || arg.index != 0
        || arg.path != "_"
        || !m.refs.contains(&dst)
        || !text.starts_with(&sentence)
        || !at_issue && at != call
        || !fam1::reaches(g, 0, call.0, None)
        || binding::place_name(m, root, "_")? != slot
        || m.exposed.contains_key(&root)
        || m.exposed.contains_key(&dst)
        || !implicit && !m.refs.contains(&root)
    {
        return None;
    }
    let (&p, def) = m
        .steps
        .range((call.0, 0)..call)
        .rev()
        .find(|(_, s)| s.defs.contains(&dst))?;
    let [src] = def.inputs.as_slice() else {
        return None;
    };
    if operand(def, "Store") != Some(dst)
        || def.operation != "ref"
        || m.indirect.contains(&p)
        || src.mode != arg.ty
        || src.local != root
        || src.path != if implicit { "_" } else { "_*" }
        || at_issue && (p != at || c.subject.issue.as_deref().and_then(witness::loc) != Some(p))
        || m.steps.range((p.0, p.1 + 1)..call).any(|(q, s)| {
            s.defs.contains(&root)
                || m.indirect.contains(q)
                || s.operands.iter().any(|(l, k, _)| {
                    (*l == root || *l == dst) && matches!(k.as_str(), "Move" | "Drop")
                })
        })
    {
        return None;
    }
    let detail = match c.template.as_str() {
        "borrow.autoref" if implicit && step.auto_receiver && !m.bindings.contains_key(&dst) => {
            "compiler receiver adjustment"
        }
        "borrow.receiver" => "receiver",
        "borrow.read" if text.contains(&format!(". {name} may read")) => "readable",
        "borrow.write"
            if arg.ty == "mut" && text.contains(&format!(". {name} may read or write")) =>
        {
            "writable"
        }
        _ => return None,
    };
    Some(format!(
        "{detail} {} {} -> {} {} argument 0 {mode}",
        fmt(p),
        def.stmt,
        fmt(call),
        step.stmt
    ))
}

/// A reference parameter may have changed target. This proof only
/// names the referent *of the exact receiver operand* and checks the
/// direct reborrow of that dereference, never the original parameter.
fn through(
    g: &Graph<'_>,
    c: &Claim,
    obs: &[Obs],
    slot: &str,
    text: &str,
    origin: bool,
) -> Option<String> {
    let b = g.b;
    let m = &b.mir;
    let h = c.subject.binding;
    let k = c.subject.loan?;
    let at = witness::loc(c.subject.issue.as_deref()?)?;
    let def = m.steps.get(&at)?;
    // A shared reborrow through &T may have no BorrowIndex. Use the
    // actual region of this MIR Ref in that case, never another loan
    // with the same lender. The endpoint must still be a live edge.
    let region_id = match b.borrows.get(&k) {
        Some(loan) if loan.at == at && loan.base == Some(h) && b.issued.contains(&(k, at)) => {
            loan.region
        }
        None if !m.mutable.contains(&h)
            && !b.issued.iter().any(|&(_, p)| p == at)
            && !b.borrows.values().any(|x| x.at == at) =>
        {
            def.shared_region()?
        }
        _ => return None,
    };
    let [src] = def.inputs.as_slice() else {
        return None;
    };
    let dst = operand(def, "Store")?;
    if src.path != "_*"
        || src.local != h
        || def.operation != "ref"
        || !matches!(src.mode.as_str(), "mut" | "shared")
        || !m.refs.contains(&h)
        || m.exposed.contains_key(&h)
        || m.exposed.contains_key(&dst)
        || m.bindings.contains_key(&dst)
        || !fam1::reaches(g, 0, at.0, None)
        || !obs.iter().all(|o| g.valid(o))
        || binding::place_name(m, h, "_")? != slot
    {
        return None;
    }
    let (call, _) = g.edges.get(&at.0)?;
    let method = &m.steps[call];
    let name = method
        .operation
        .strip_prefix("call:")?
        .rsplit("::")
        .next()?;
    let noun = if m.resource.contains(&dst) {
        "resource"
    } else {
        "value"
    };
    if origin {
        if !matches!(obs,[o] if o.start.at==at && o.start.via.is_none() && o.start.phase==Phase::At) {
            return None;
        }
        if src.mode == "shared" {
            let head = format!("The {noun} {slot} points to is immutably borrowed by {name}");
            if text != head && text != format!("{head} through {slot}") {
                return None;
            }
        } else if src.mode == "mut" {
            if !m.mutable.contains(&h)
                || text
                    != format!(
                        "The {noun} {slot} points to is mutably borrowed by {name} through {slot}; {slot} can't be used while the borrow is live"
                    )
            {
                return None;
            }
        } else {
            return None;
        }
    } else {
        let region = b.regions.get(&region_id)?;
        if text != format!("{name} no longer borrows the {noun} {slot} points to")
            || !region.contains(call)
            || !obs
                .iter()
                .all(|o| o.start.via == Some(*call) && !region.contains(&o.start.at))
        {
            return None;
        }
    }
    if c.template == "borrow.restriction" {
        let unused_before_call = *call > at
            && !m.steps.range((at.0, at.1 + 1)..*call).any(|(p, s)| {
                m.indirect.contains(p)
                    || s.defs.contains(&h)
                    || s.uses.contains(&h)
                    || s.operands.iter().any(|(v, _, _)| *v == h)
            });
        if src.mode != "mut" || !m.mutable.contains(&h) || !(def.direct_ref || unused_before_call) {
            return None;
        }
        return Some(format!(
            "region '?{region_id} {} {} exclusive reborrow of _{h}",
            fmt(at),
            def.stmt
        ));
    }
    if c.template == "borrow.projection" {
        return Some(format!(
            "region '?{region_id} {} {} dereferences _{h}, {noun}",
            fmt(at),
            def.stmt
        ));
    }
    let receiver = method.inputs.first()?;
    if !method.method
        || receiver.index != 0
        || receiver.ty != src.mode
        || receiver.local != dst
        || receiver.path != "_"
        || *call <= at
        || m.steps.range((at.0, at.1 + 1)..*call).any(|(p, s)| {
            m.indirect.contains(p)
                || s.defs.contains(&dst)
                || s.defs.contains(&h)
                || s.operands.iter().any(|(v, k, _)| {
                    (*v == h || *v == dst) && matches!(k.as_str(), "Move" | "Drop")
                })
        })
    {
        return None;
    }
    Some(format!(
        "region '?{region_id} {} -> {} {} receiver _{dst}",
        fmt(at),
        fmt(*call),
        method.stmt
    ))
}

/// "While r is in use" requires a nonempty set of real reads, each
/// reached by this issued reference and covered by its NLL region.
fn duration(g: &Graph<'_>, c: &Claim, obs: &[Obs], slot: &str, text: &str) -> Option<String> {
    let h = c.subject.binding;
    let b = g.b;
    let m = &b.mir;
    let [o] = obs else {
        return None;
    };
    let k = c.subject.loan?;
    let issue = b.borrows.get(&k)?;
    let owner = binding::place_name(m, issue.base?, "_")?;
    let region = b.regions.get(&issue.region)?;
    if o.start.at != issue.at
        || o.start.via.is_some()
        || !g.valid(o)
        || operand(&m.steps[&issue.at], "Store") != Some(h)
        || text != format!("The borrow checker keeps {owner} borrowed while {slot} is in use")
    {
        return None;
    }
    let reads: Vec<_> = m
        .steps
        .iter()
        .filter_map(|(at, s)| (s.uses.contains(&h) && !b.fake_reads.contains(at)).then_some(*at))
        .collect();
    if reads.is_empty() || !reads.iter().all(|at| region.contains(at)) {
        return None;
    }
    epochs::arrives(g, h, issue.at, &reads)?;
    Some(format!(
        "bw{k} {} -> reads of _{h} at {reads:?}",
        fmt(issue.at)
    ))
}

/// The downcast must be on the actual Option local and its payload
/// must be the operand of this assignment to the printed destination.
fn payload(
    g: &Graph<'_>,
    c: &Claim,
    obs: &[Obs],
    slot: &str,
    text: &str,
    template: &str,
) -> Option<String> {
    let [o] = obs else {
        return None;
    };
    let at = o.start.at;
    let m = &g.b.mir;
    let step = m.steps.get(&at)?;
    let [src] = step.inputs.as_slice() else {
        return None;
    };
    let dst = operand(step, "Store")?;
    let from = binding::place_name(m, src.local, "_")?;
    let to = binding::place_name(m, dst, "_")?;
    let mode = match src.mode.as_str() {
        "move" => "Move",
        "copy" => "Copy",
        _ => return None,
    };
    let install = template == "binding.install";
    let (local, who, phase) = if install {
        (dst, &to, Phase::AfterNormal)
    } else {
        (src.local, &from, Phase::At)
    };
    if !movement::some_payload(m, src)
        || step.operation != "use"
        || o.start.phase != phase
        || o.start.via.is_some()
        || !g.valid(o)
        || !fam1::reaches(g, 0, at.0, None)
        || c.subject.binding != local
        || who != slot
        || m.indirect.contains(&at)
        || m.exposed.contains_key(&src.local)
        || m.exposed.contains_key(&dst)
        || if template == "binding.consume" {
            mode != "Move"
                || !(text == format!("Part of {from} (the Some payload) moves to {to}")
                    || text
                        == format!(
                            "Part of {from}'s value (the Some payload of {from}) is moved to {to}"
                        ))
        } else {
            text != format!("{mode} from the Some payload of {from} to {to}")
        }
    {
        return None;
    }
    Some(format!("{} {} Some.0 to _{dst}", fmt(at), step.stmt))
}

fn cleanup(g: &Graph<'_>, c: &Claim, at: Loc, slot: &str, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let l = c.subject.binding;
    let step = m.steps.get(&at)?;
    let root = binding::place_name(m, l, "_")?;
    if c.template == "binding.destruction" {
        if root != slot || !text.ends_with(" is moved into drop, which drops it") {
            return None;
        }
        // This follows actual Move operands to rustc's mem_drop
        // diagnostic item, not a user-defined function named drop.
        return movement::consume(g, at, l, slot, text, m.bindings.get(&l)?.resource);
    }
    if operand(step, "Drop") != Some(l) || step.flag == "replace" {
        return None;
    }
    if c.template == "binding.contents" {
        let stripped = binding::without_contents(m, l, text);
        return (stripped != text && slot == root).then(|| {
            format!(
                "{} {} contains {} String",
                fmt(at),
                step.stmt,
                m.strings[&l]
            )
        });
    }
    let (field, _, resource) = m.components.get(&(l, c.subject.fields.clone()))?;
    let noun = if *resource { "resource" } else { "value" };
    (slot == format!("{root}{field}")
        && !c.subject.fields.is_empty()
        && text == format!("{slot} goes out of scope. Its {noun} is dropped as part of {root}"))
    .then(|| format!("{} {} field {field} of _{l}", fmt(at), step.stmt))
}

/// An initialized slot at a join need not have been assigned in the
/// arms. Trace each actual predecessor back to its own whole-place
/// store or returned result. An earlier common definition, an argument
/// or a write through an alias cannot satisfy this second statement.
fn assignment(g: &Graph<'_>, c: &Claim, obs: &[Obs], slot: &str, text: &str) -> Option<String> {
    obligations::assigned(text, slot)?;
    let [o] = obs else {
        return None;
    };
    let m = &g.b.mir;
    let h = c.subject.binding;
    let at = o.start.at;
    if at.1 != 0
        || o.start.phase != Phase::Before
        || o.start.via.is_some()
        || h <= m.args
        || m.exposed.contains_key(&h)
        || binding::place_name(m, h, "_")? != slot
        || !g.valid(o)
        || !g.joins.contains(&at)
        || c.marks != [format!("Operand({})", fmt(at))]
    {
        return None;
    }
    let mut producers = BTreeSet::new();
    for (via, succ) in g.edges.values().filter(|(_, succ)| succ.contains(&at)) {
        if succ.as_slice() != [at] {
            return None;
        }
        let p = staging::producer(
            g,
            Cut {
                via: Some(*via),
                ..o.start
            },
            h,
        )?;
        let step = &m.steps[&p];
        if !(operand(step, "Store") == Some(h) || operand(step, "Call") == Some(h))
            || !fam1::reaches(g, 0, p.0, None)
            || !producers.insert(p)
        {
            return None;
        }
    }
    (producers.len() >= 2).then(|| format!("{} assignments of _{h} at {producers:?}", fmt(at)))
}
