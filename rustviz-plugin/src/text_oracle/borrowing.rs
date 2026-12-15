//! Point claims. Never use a source row, renderer label or a region
//! intersection to choose a reaching definition.
use super::*;

fn named(m: &Mir, l: u32) -> Option<&str> {
    m.numbered
        .get(&l)
        .or_else(|| m.names.get(&l))
        .map(String::as_str)
}

// Prove every definition, including definitions on a later loop visit.
// This deliberately loses precision across overwrites. A cycle without
// a proven source, an opaque call or an exposed slot stops the proof.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Input,
    Iter,
    Receiver,
    Next,
}

fn derived(m: &Mir, local: u32, want: Source, stack: &mut Vec<u32>) -> bool {
    if local == 0 || stack.contains(&local) || m.exposed.contains_key(&local) || stack.len() >= 32 {
        return false;
    }
    if local <= m.args && !(want == Source::Input && m.tied.contains(&(local, "_".into()))) {
        return false;
    }
    // An iterator can be replaced via &mut even when the opaque
    // iterator type is outside the reference-slot exposure analysis.
    // Allow just the one use on this path to the next() receiver.
    if matches!(want, Source::Iter | Source::Receiver) {
        let mut uses = m.steps.values().filter(|s| {
            s.operands.iter().any(|(l, k, _)| {
                *l == local && !matches!(k.as_str(), "Store" | "Call" | "PlaceMention" | "Inspect")
            })
        });
        let Some(s) = uses.next() else { return false };
        if uses.next().is_some()
            || s.dest.as_ref().map(|d| &d.0) != stack.last()
            || s.inputs.len() != 1
            || s.inputs[0].local != local
        {
            return false;
        }
    }
    stack.push(local);
    let mut found = local <= m.args;
    let ok = m.steps.values().all(|s| {
        let Some((dst, path, _)) = &s.dest else {
            return !s.defs.contains(&local) || s.stmt.starts_with("Storage");
        };
        if *dst != local {
            return true;
        }
        found = true;
        let [arg] = s.inputs.as_slice() else {
            return false;
        };
        if path != "_" || arg.local == 0 {
            return false;
        }
        if want == Source::Input
            && s.operation == "use"
            && arg.local <= m.args
            && m.tied.contains(&(arg.local, arg.path.clone()))
            && !m.exposed.contains_key(&arg.local)
            && !m
                .steps
                .values()
                .any(|step| step.dest.as_ref().is_some_and(|d| d.0 == arg.local))
        {
            return true;
        }
        let next = match (want, s.operation.as_str(), arg.path.as_str()) {
            (_, "use", "_") => want,
            (Source::Input, "ref", p) if p.starts_with("_*") && p.matches('*').count() == 1 => {
                Source::Input
            }
            (Source::Input, "use", "_#1.0") => Source::Next,
            (Source::Next, _, "_") if s.iterator_next => Source::Receiver,
            (Source::Receiver, "ref", "_*") => Source::Receiver,
            (Source::Receiver, "ref", "_") => Source::Iter,
            (Source::Iter, _, "_") if s.slice_iter => Source::Input,
            _ => return false,
        };
        derived(m, arg.local, next, stack)
    });
    stack.pop();
    found && ok
}

// Start on the exact return operand. Its value must be installed in
// _0 on this route, possibly packed into nested aggregates. Follow only
// whole-value moves/copies and exact reborrows, never arbitrary calls.
fn returned(g: &Graph<'_>, at: Loc, local: u32, mutable: bool) -> Option<String> {
    let m = &g.b.mir;
    // A folded mark can carry both the initialization and the
    // subsequent read, or both links of a reborrow chain.
    let step = &m.steps[&at];
    let mut pos = at;
    let mut carried = BTreeSet::new();
    let initialized = step
        .dest
        .as_ref()
        .is_some_and(|(d, p, _)| *d == local && p == "_");
    if let [i] = step.inputs.as_slice() {
        if step.operation == "ref" && i.path == "_*" && i.local != local && !initialized {
            let (&prev, s) = m
                .steps
                .range((at.0, 0)..at)
                .rev()
                .find(|(_, s)| s.defs.contains(&i.local))?;
            if s.operation == "ref" && s.inputs.iter().any(|a| a.local == local && a.path == "_*") {
                pos = prev;
            }
        }
    }
    let start = pos;
    let mut proof = vec![];
    for _ in 0..256 {
        let s = m.steps.get(&pos)?;
        if s.flag == "return" {
            return carried.contains(&0).then(|| proof.join(" -> "));
        }
        let mut add = None;
        if let Some((dest, path, kind)) = &s.dest {
            let first = pos == start;
            let takes = s.inputs.iter().any(|i| {
                if first {
                    if i.local != local {
                        return false;
                    }
                    if s.operation == "ref" {
                        return i.path == "_*" && i.mode == if mutable { "mut" } else { "shared" };
                    }
                    if i.ty != if mutable { "mut" } else { "shared" } {
                        return false;
                    }
                } else if !carried.contains(&i.local) {
                    return false;
                }
                if s.operation == "ref" && m.refs.contains(&i.local) {
                    return i.path == "_*" && i.mode == if mutable { "mut" } else { "shared" };
                }
                i.path == "_"
                    && (matches!(s.operation.as_str(), "use" | "aggregate" | "array")
                        || s.operation.starts_with("variant#"))
            });
            if first && initialized {
                add = Some(local);
                proof.push(format!("{} {}", fmt(pos), s.stmt));
            } else if takes
                && path == "_"
                && !m.exposed.contains_key(dest)
                && (!first
                    || s.operation != "ref"
                    || kind == if mutable { "mut" } else { "shared" })
            {
                proof.push(format!("{} {}", fmt(pos), s.stmt));
                add = Some(*dest);
            }
            carried.remove(dest);
        }
        for l in &s.defs {
            carried.remove(l);
        }
        carried.extend(add);
        if carried.is_empty() {
            return None;
        }
        pos = if m.steps.contains_key(&(pos.0, pos.1 + 1)) {
            (pos.0, pos.1 + 1)
        } else {
            let [next] = g.edges.get(&pos.0)?.1.as_slice() else {
                return None;
            };
            *next
        };
    }
    None
}

fn issue(g: &Graph<'_>, c: &Claim, at: Loc, t: &str, slot: &str, arrow: bool) -> Option<String> {
    let m = &g.b.mir;
    let s = &m.steps[&at];
    let [arg] = s.inputs.as_slice() else {
        return None;
    };
    let (dst, path, _) = s.dest.as_ref()?;
    if c.subject.issue.as_deref() != Some(&fmt(at))
        || s.operation != "ref"
        || path != "_"
        || m.indirect.contains(&at)
        || m.exposed.contains_key(dst)
        || m.exposed.contains_key(&arg.local)
    {
        return None;
    }
    let mutable = arg.mode == "mut";
    let how = if mutable { "mutably" } else { "immutably" };
    let kind = if mutable { "mutable" } else { "shared" };
    // Actual passage through a compiler receiver adjustment also
    // proves the weaker preparation wording. Never use the converse.
    let normalized;
    // Compact receiver statements use the same proof. Only normalize
    // the complete sentence with this issue's subject, mode and direction.
    let short = (!arrow && c.subject.binding == arg.local).then(|| {
        if arg.path == "_" && !mutable {
            if let Some(mac) = t.strip_prefix(&format!("A shared reference to {slot} is passed to "))
                .and_then(|s| s.strip_suffix(&format!(" for formatting, so {slot} isn't moved")))
                .filter(|s| s.ends_with('!')) {
                return Some(format!("{mac} borrows {slot} for formatting through an implicit shared reference, so {slot} isn't moved"));
            }
        }
        if arg.path != "_" { return None; }
        let call = t.strip_prefix(&format!("Rust prepares a {kind} reference to {slot} for "))
            .or_else(|| t.strip_suffix(&format!(" takes a {kind} reference to {slot} as self")))?;
        Some(format!("{slot} is passed to {call} by {kind} reference (as self, implicitly borrowed)"))
    }).flatten();
    let t = if let Some(short) = short.as_deref() { short } else if !arrow
        && c.subject.binding == arg.local
        && (t.starts_with(&format!("{slot} is prepared for "))
            || t.starts_with(&format!(
                "A {kind} reference through {slot} is prepared for "
            ))) {
        normalized = t.replacen(" is prepared for ", " is passed to ", 1);
        &normalized
    } else {
        t
    };
    let noun = if m.resource.contains(dst) {
        "resource"
    } else {
        "value"
    };
    let local = c.subject.binding;
    let mut proof = if let Some(k) = c.subject.loan {
        let b = g.b.borrows.get(&k)?;
        if b.at != at || b.base != Some(arg.local) || !g.b.issued.contains(&(k, at)) {
            return None;
        }
        format!("bw{k} {} {}", fmt(at), s.stmt)
    } else {
        // A shared reborrow through a shared reference can be absent
        // from the NLL issue relation. The exact typed Ref still forms
        // a reference, but establishes no region or lifetime claim.
        if mutable
            || !arg.path.starts_with("_*")
            || !m.refs.contains(&arg.local)
            || m.mutable.contains(&arg.local)
            || g.b.issued.iter().any(|(_, p)| *p == at)
        {
            return None;
        }
        format!("shared reborrow {} {}", fmt(at), s.stmt)
    };
    // A staged binding can be initialized by a shared reborrow of
    // a field after the carrier issue. Require that exact definition
    // in the same block before either reference can be reassigned.
    if !arrow
        && !mutable
        && local != *dst
        && !m.exposed.contains_key(&local)
        && (t.starts_with("The reference being prepared for ")
            || t.starts_with(&format!("{slot} immutably borrows ")))
    {
        let (&p, init) = m
            .steps
            .range((at.0, at.1 + 1)..=(at.0, u32::MAX))
            .find(|(_, step)| {
                step.defs.contains(dst) || step.dest.as_ref().is_some_and(|d| d.0 == local)
            })?;
        let [i] = init.inputs.as_slice() else {
            return None;
        };
        let (to, path, ty) = init.dest.as_ref()?;
        let what = if m.resource.contains(&local) {
            "resource"
        } else {
            "value"
        };
        if *to == local
            && path == "_"
            && ty == "shared"
            && init.operation == "ref"
            && i.mode == "shared"
            && i.local == *dst
            && i.path.starts_with("_*.")
            && i.path.matches('*').count() == 1
            && !m.indirect.contains(&p)
            && local > m.args
            && !m
                .steps
                .iter()
                .any(|(at, s)| *at != p && s.dest.as_ref().is_some_and(|d| d.0 == local))
            && (t == format!("The reference being prepared for {slot} immutably borrows a {what}")
                || t == format!("{slot} immutably borrows a {what}"))
        {
            return Some(format!("{proof} -> {} {}", fmt(p), init.stmt));
        }
        return None;
    }
    if arrow {
        let adj = if mutable { "Mutable" } else { "Immutable" };
        if arg.local != local
            || arg.path != "_"
            || t != format!("{adj} borrow from {slot} to {}", named(m, *dst)?)
        {
            return None;
        }
    } else if local == *dst {
        if t != format!("{slot} {how} borrows a {noun}")
            && t != format!("The reference being prepared for {slot} {how} borrows a {noun}")
        {
            if arg.path != "_" {
                return None;
            }
            let lender = named(m, arg.local)?;
            if t == format!("The borrow checker keeps {lender} borrowed while {slot} is in use") {
                // Only one definition of this holder. Every actual read
                // must be covered by this issue's inferred region.
                let k = c.subject.loan?;
                let region = g.b.regions.get(&g.b.borrows[&k].region)?;
                if local <= m.args
                    || !g.b.holders(k).contains(&local)
                    || m.steps.iter().any(|(p, s)| {
                        (*p != at && s.dest.as_ref().is_some_and(|d| d.0 == local))
                            || s.uses.contains(&local)
                                && !g.b.fake_reads.contains(p)
                                && !region.contains(p)
                    })
                    || !m
                        .steps
                        .iter()
                        .any(|(p, s)| s.uses.contains(&local) && !g.b.fake_reads.contains(p))
                {
                    return None;
                }
            } else if t != format!("{slot} is a {kind} reference to {lender}") {
                return None;
            }
        }
    } else if local == arg.local && arg.path == "_*" {
        let call = g.edges[&at.0].0;
        if receiver(g, call, local, mutable, slot, t)? != at { return None; }
        proof.push_str(&format!(" -> {} {}", fmt(call), m.steps[&call].stmt));
    } else if local == arg.local && arg.path == "_" {
        // A call annotation must identify the same issued operand.
        // For a two-phase receiver this asserts passage at activation,
        // not exclusivity during argument evaluation.
        let call = borrow_call(g, at, local, *dst, mutable, slot, t).or_else(|| {
            let method = t
                .strip_prefix(&format!("{slot} is passed to "))?
                .strip_suffix(&format!(
                    " by {kind} reference (as self, implicitly borrowed)"
                ))?;
            relations::slice_method(g, at, method)
        })?;
        proof.push_str(&format!(" -> {} {}", fmt(call), m.steps[&call].stmt));
    } else {
        return None;
    }
    Some(proof)
}

// Formatting uses a tuple of temporary references. Follow its fields
// through the sequence of Argument constructors, which need not all
// be in the issue block. Stop at joins, escapes or another definition.
pub(super) fn borrow_call(
    g: &Graph<'_>,
    at: Loc,
    local: u32,
    dst: u32,
    mutable: bool,
    slot: &str,
    t: &str,
) -> Option<Loc> {
    let m = &g.b.mir;
    let mut pack = None;
    let mut temp = None;
    let mut p = at;
    let mut live = true;
    for _ in 0..512 {
        let s = &m.steps[&p];
        if p != at {
            if s.defs.contains(&local)
                || s.operands
                    .iter()
                    .any(|(l, k, _)| *l == local && k == "Move")
            {
                return None;
            }
            if s.defs.contains(&dst) {
                live = false
            }
            if pack.is_some_and(|(l, _)| s.defs.contains(&l)) {
                return None;
            }
            if temp.is_some_and(|l| s.defs.contains(&l)) {
                temp = None
            }
            if let Some((out, path, _)) = &s.dest {
                if path == "_" && !m.exposed.contains_key(out) {
                    if !mutable && live && s.operation == "aggregate" && pack.is_none() {
                        if let Some(input) = s
                            .inputs
                            .iter()
                            .find(|i| i.local == dst && i.mode == "move" && i.path == "_")
                        {
                            pack = Some((*out, input.index));
                            live = false;
                        }
                    } else if let (Some((tuple, index)), [field]) = (pack, s.inputs.as_slice()) {
                        if s.operation == "ref"
                            && field.local == tuple
                            && field.mode == "shared"
                            && field.path == format!("_.{index}*")
                        {
                            temp = Some(*out);
                        }
                    }
                }
            }
        }
        if p != g.edges[&p.0].0 {
            p.1 += 1;
            continue;
        }
        let op = s.operation.strip_prefix("call:")?;
        let name = op.rsplit("::").next()?;
        let kind = if mutable { "mutable" } else { "shared" };
        let receiver = format!(
            "{slot} is passed to {name} by {kind} reference (as self, implicitly borrowed)"
        );
        let permission = if mutable {
            "may read or write it"
        } else {
            "may read it"
        };
        if live
            && s.method
            && s.inputs.first().is_some_and(|i| {
                i.local == dst
                    && i.path == "_"
                    && i.index == 0
                    && i.ty == if mutable { "mut" } else { "shared" }
            })
            && (t == receiver || t == format!("{receiver}. {name} {permission}"))
        {
            return Some(p);
        }
        if op.starts_with("core::fmt::rt::Argument::")
            && s.inputs
                .first()
                .is_some_and(|i| i.path == "_" && Some(i.local) == temp)
        {
            let mac = s.format_macro.as_ref()?;
            let base = format!(
                "{mac}! borrows {slot} for formatting through an implicit shared reference"
            );
            if t == base || t == format!("{base}, so {slot} isn't moved") {
                return Some(p);
            }
        }
        let [next] = g.edges[&p.0].1.as_slice() else {
            return None;
        };
        if g.joins.contains(next) {
            return None;
        }
        p = *next;
    }
    None
}

pub(super) fn qualified(g: &Graph<'_>, at: Loc, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let Some(scope) = g.scope(q, false) else {
        return false;
    };
    if scope.except || scope.tests.is_empty() {
        return false;
    }
    scope.tests.iter().all(|&(test, to)| {
        fam1::reaches(g, 0, test.0, None)
            && fam1::reaches(g, to, at.0, None)
            && !fam1::reaches(g, 0, at.0, Some(test.0))
            && g.edges[&test.0].1.iter().any(|e| e.0 == to)
            && g.edges[&test.0]
                .1
                .iter()
                .all(|e| e.0 == to || !fam1::reaches(g, e.0, at.0, None))
    })
}

pub(super) fn judge(
    g: &Graph<'_>,
    c: &Claim,
    obs: &[Obs],
    r: &surface::Record,
    slot: &str,
) -> Verdict {
    use Verdict::*;
    let [o] = obs else {
        return Skip("ambiguous operand");
    };
    let at = o.start.at;
    let m = &g.b.mir;
    let l = c.subject.binding;
    if c.template == "borrow.issue" && g.valid(o) && o.start.phase == Phase::At && o.start.via.is_none()
        && c.marks == [format!("Operand({})", fmt(at))] && r.qualifier.is_empty()
        && c.stated.force == "Universal" && c.subject.issue.as_deref() == Some(&fmt(at))
    {
        if let Some(proof) =
            installation(g, c, r, at, slot).or_else(|| field_issue(g, c, r, at, slot))
        {
            return Pass(proof);
        }
    }
    if (named(m, l) != Some(slot) && !(l <= m.args && slot == format!("(parameter {l})")))
        || !g.valid(o)
        || o.start.phase != Phase::At
        || c.marks != [format!("Operand({})", fmt(at))]
        || c.template != "borrow.type" && !qualified(g, at, &r.qualifier)
        || c.stated.force
            != if r.qualifier.is_empty() {
                "Universal"
            } else {
                "Conditional"
            }
    {
        return Skip("unresolved operand or qualifier");
    }
    let t = r.text.trim_end_matches('.');
    let mutable = m.mutable.contains(&l);
    let noun = if m.resource.contains(&l) {
        "resource"
    } else {
        "value"
    };
    match c.template.as_str() {
        "borrow.type" => {
            if let Some(ty) = m.ref_types.get(&l) {
                if t == format!("The type of {slot} is {ty}")
                    || t == format!("the type of {slot} is {ty}")
                {
                    return Pass(format!("_{l}: {ty}"));
                }
            }
        }
        "borrow.issue" => {
            if let Some(proof) = issue(g, c, at, t, slot, r.kind == "arrow") {
                return Pass(proof);
            }
        }
        "borrow.parameter" if l <= m.args && at == (0, 0) && m.refs.contains(&l) => {
            let how = if mutable { "a mutable" } else { "an immutable" };
            if t == format!("{slot} is {how} borrow from the caller") {
                return Pass(format!("argument _{l} is {how} reference"));
            }
        }
        "borrow.caller" if m.refs.contains(&l) => {
            let Some(rest) = t.strip_prefix("The ").or_else(|| t.strip_prefix("the ")) else {
                return Skip("caller wording");
            };
            let shared = format!("{noun} {slot} points to is immutably borrowed by the caller");
            let exclusive = format!(
                "{noun} {slot} points to is mutably borrowed by the caller through {slot}; {slot} can't be used while the borrow is live"
            );
            if !derived(m, l, Source::Input, &mut vec![]) {
                return Skip("unproven parameter origin");
            }
            if rest == shared && !mutable
                || mutable && (rest == exclusive || rest == format!("{shared} through {slot}"))
            {
                if let Some(proof) = returned(g, at, l, rest == exclusive) {
                    return Pass(proof);
                }
            }
        }
        _ => (),
    }
    Skip("no matching borrow operand")
}

// A call can be drawn at both the reborrow and the method. They must
// describe the same self argument. Follow the *actual* first operand
// back to its unique reborrow of the data behind this binding.
pub(super) fn receiver(g: &Graph<'_>, call: Loc, local: u32, mutable: bool, slot: &str, t: &str) -> Option<Loc> {
    let m = &g.b.mir;
    let step = m.steps.get(&call)?;
    let receiver = step.inputs.first()?;
    if !step.method
        || receiver.index != 0
        || receiver.path != "_"
        || receiver.ty != if mutable { "mut" } else { "shared" }
        || !m.refs.contains(&local)
        || !m.bindings.contains_key(&local)
        || m.exposed.contains_key(&local)
        || m.exposed.contains_key(&receiver.local)
        || named(m, local)? != slot
    {
        return None;
    }
    let name = step.operation.strip_prefix("call:")?.rsplit("::").next()?;
    let (kind, access) = if mutable {
        ("mutable", "read or write")
    } else {
        ("shared", "read")
    };
    let main = format!("A {kind} reference through {slot} is passed to {name} (as self)");
    if t != main && t != format!("{main}. {name} may {access} through it") {
        return None;
    }
    for (&at, def) in m.steps.range((call.0, 0)..call).rev() {
        if def.defs.contains(&local)
            || m.indirect.contains(&at)
            || def
                .operands
                .iter()
                .any(|(v, k, _)| (*v == local || *v == receiver.local) && matches!(k.as_str(), "Move" | "Drop"))
        {
            return None;
        }
        if def.defs.contains(&receiver.local) {
            let [source] = def.inputs.as_slice() else { return None };
            return (operand(def, "Store") == Some(receiver.local)
                && def.operation == "ref"
                && source.mode == if mutable { "mut" } else { "shared" }
                && source.local == local
                && source.path == "_*"
                && m.derived.contains(&(receiver.local, at))
                && fam1::reaches(g, 0, call.0, None))
            .then_some(at);
        }
    }
    None
}

// A user field can be the actual lender of a named reference or
// the operand being formatted. Match its full compiler projection,
// the exact loan issued at this dot or arrow and its destination.
fn field_issue(g: &Graph<'_>, c: &Claim, r: &surface::Record, at: Loc, slot: &str) -> Option<String> {
    let m = &g.b.mir;
    let s = &m.steps[&at];
    let [arg] = s.inputs.as_slice() else { return None };
    if !s.direct_ref || s.operation != "ref" || !arg.path.starts_with("_.") {
        return None;
    }
    let dst = operand(s, "Store")?;
    let root = arg.local;
    let name = binding::place_name(m, root, &arg.path)?;
    let k = c.subject.loan?;
    let loan = g.b.borrows.get(&k)?;
    if !g.b.issued.contains(&(k, at))
        || loan.at != at
        || loan.base != Some(root)
        || !m.derived.contains(&(dst, at))
        || !fam1::reaches(g, 0, at.0, None)
    {
        return None;
    }
    let t = r.text.strip_suffix('.').unwrap_or(&r.text);
    let l = c.subject.binding;
    if l == root && name == slot && r.kind == "dot" && arg.mode == "shared" {
        let call = borrow_call(g, at, l, dst, false, slot, t)?;
        let (issue, proof) = binding::format_argument(g, call, l, slot, t, true)?;
        return (issue == at).then_some(proof);
    }
    let holder = binding::place_name(m, dst, "_")?;
    let (adjective, kind) = match arg.mode.as_str() {
        "shared" => ("Immutable", "shared"),
        "mut" => ("Mutable", "mutable"),
        _ => return None,
    };
    let matches = match r.kind.as_str() {
        "arrow" => l == root && name == slot && t == format!("{adjective} borrow from {name} to {holder}"),
        "dot" => l == dst && holder == slot && t == format!("{holder} is a {kind} reference to {name}"),
        _ => false,
    };
    matches.then(|| format!("bw{k} {} {}", fmt(at), s.stmt))
}

// Match the actual installation rather than requiring the first
// temporary of a chain to be the user binding. An immediate arrow
// asserts a transfer. A "keeps borrowed" line additionally needs
// a unique initialization and coverage of every use by this region.
fn installation(
    g: &Graph<'_>,
    c: &Claim,
    r: &surface::Record,
    at: Loc,
    slot: &str,
) -> Option<String> {
    let m = &g.b.mir;
    let s = &m.steps[&at];
    let [source] = s.inputs.as_slice() else {
        return None;
    };
    if s.operation != "ref"
        || !s.direct_ref
        || m.indirect.contains(&at)
        || !fam1::reaches(g, 0, at.0, None)
    {
        return None;
    }
    let k = c.subject.loan?;
    let loan = g.b.borrows.get(&k)?;
    if loan.at != at || loan.base != Some(source.local) || !g.b.issued.contains(&(k, at)) {
        return None;
    }
    let (adj, adv, kind) = match source.mode.as_str() {
        "mut" => ("Mutable", "mutably", "mutable"),
        "shared" => ("Immutable", "immutably", "shared"),
        _ => return None,
    };
    let local = c.subject.binding;
    let from = if source.path == "_*" && m.refs.contains(&source.local) {
        format!("*{}", named(m, source.local)?)
    } else {
        binding::place_name(m, source.local, &source.path)?
    };
    let t = r.text.trim_end_matches('.');
    let end = if r.kind == "arrow" {
        if source.local != local || !(from == slot || from == format!("*{slot}")) {
            return None;
        }
        let target = t.strip_prefix(&format!("{adj} borrow from {from} to "))?;
        m.bindings
            .keys()
            .find_map(|&l| relations::installed(m, at, l, target))?
    } else if r.kind == "dot" {
        let h = local;
        let first = operand(s, "Store")?;
        let installed = relations::installed(m, at, h, slot);
        let tracking =
            t == format!("The borrow checker keeps {from} borrowed while {slot} is in use");
        let (end, field) = if let Some(p) = installed {
            (p, false)
        } else {
            // A shared destructuring borrow (&(*tmp).field) comes
            // from the parent, but doesn't designate the whole parent.
            if source.mode != "shared"
                || named(m, h) != Some(slot)
                || m.exposed.contains_key(&first)
            {
                return None;
            }
            let (&p, def) = m
                .steps
                .range((at.0, at.1 + 1)..=(at.0, u32::MAX))
                .find(|(_, d)| {
                    d.defs.contains(&first) || d.dest.as_ref().is_some_and(|v| v.0 == h)
                })?;
            let [arg] = def.inputs.as_slice() else {
                return None;
            };
            if def.operation != "ref"
                || operand(def, "Store") != Some(h)
                || arg.local != first
                || arg.mode != "shared"
                || !arg.path.starts_with("_*.")
                || arg.path.matches('*').count() != 1
                || m.indirect.contains(&p)
                || !m.refs.contains(&h)
            {
                return None;
            }
            (p, true)
        };
        let noun = if m.resource.contains(&(if field { h } else { first })) {
            "resource"
        } else {
            "value"
        };
        if tracking {
            let region = g.b.regions.get(&loan.region)?;
            if h <= m.args || source.path != "_" || m.exposed.contains_key(&h) {
                return None;
            }
            let mut read = false;
            for (&p, step) in &m.steps {
                if p != end && step.dest.as_ref().is_some_and(|v| v.0 == h) {
                    return None;
                }
                if step.uses.contains(&h) && !g.b.fake_reads.contains(&p) {
                    if !region.contains(&p) {
                        return None;
                    }
                    read = true;
                }
            }
            if !read {
                return None;
            }
        } else if !(t == format!("{slot} {adv} borrows a {noun}")
            || t == format!("The reference being prepared for {slot} {adv} borrows a {noun}")
            || !field && t == format!("{slot} is a {kind} reference to {from}"))
        {
            return None;
        }
        end
    } else {
        return None;
    };
    Some(format!(
        "bw{k} {} {} -> {} {}",
        fmt(at),
        s.stmt,
        fmt(end),
        m.steps[&end].stmt
    ))
}
