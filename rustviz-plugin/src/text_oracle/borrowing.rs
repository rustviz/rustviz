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

fn derived(
    m: &Mir,
    local: u32,
    want: Source,
    stack: &mut Vec<u32>,
    roots: &mut BTreeSet<u32>,
) -> bool {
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
    if found {
        roots.insert(local);
    }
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
            roots.insert(arg.local);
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
        derived(m, arg.local, next, stack, roots)
    });
    stack.pop();
    found && ok
}

// Start on the exact return operand. Its value must be installed in
// _0 on this route, possibly packed into nested aggregates. Follow only
// whole-value moves/copies and exact reborrows, never arbitrary calls.
fn returned(g: &Graph<'_>, at: Loc, local: u32) -> Option<(bool, String)> {
    let m = &g.b.mir;
    // A folded mark can carry both the initialization and the
    // subsequent read, or both links of a reborrow chain.
    let step = m.steps.get(&at)?;
    let mut pos = at;
    // Each pair identifies a carrier and the kind of the particular
    // reference inside it. Packing or moving a tuple preserves that kind.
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
            let shared = carried.contains(&(0, false));
            let mutable = carried.contains(&(0, true));
            return (shared != mutable).then(|| (mutable, proof.join(" -> ")));
        }
        let mut add = BTreeSet::new();
        if let Some((dest, path, kind)) = &s.dest {
            if path == "_" && !m.exposed.contains_key(dest) {
                if pos == start && initialized {
                    add.insert((local, kind == "mut"));
                } else {
                    for i in &s.inputs {
                        for mutable in [false, true] {
                            let source = if pos == start {
                                i.local == local && mutable == m.mutable.contains(&local)
                            } else {
                                carried.contains(&(i.local, mutable))
                            };
                            if !source {
                                continue;
                            }
                            if s.operation == "ref" && i.path == "_*" && m.refs.contains(&i.local) {
                                // Only a fresh reborrow can downgrade &mut to &.
                                add.insert((*dest, i.mode == "mut"));
                            } else if i.path == "_"
                                && (matches!(s.operation.as_str(), "use" | "aggregate" | "array")
                                    || s.operation.starts_with("variant#"))
                            {
                                add.insert((*dest, mutable));
                            }
                        }
                    }
                }
            }
            carried.retain(|(l, _)| l != dest);
        }
        if !add.is_empty() {
            proof.push(format!("{} {}", fmt(pos), s.stmt));
        }
        carried.retain(|(l, _)| !s.defs.contains(l));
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

// A tied field of a by-value parameter does not imply that the
// container itself stays borrowed. Nor may we pick one of several roots.
pub(crate) struct Caller<'a> {
    param: Option<&'a str>,
    mutable: bool,
    proof: String,
}

impl Caller<'_> {
    pub(crate) fn sentence(&self) -> Option<String> {
        let p = self.param?;
        let kind = if self.mutable {
            "a mutable"
        } else {
            "an immutable"
        };
        Some(format!("caller gets back {kind} reference into {p}, so {p} stays borrowed while the result is used"))
    }
}

pub(crate) fn caller<'a>(g: &'a Graph<'_>, at: Loc, local: u32) -> Option<Caller<'a>> {
    let m = &g.b.mir;
    let mut roots = BTreeSet::new();
    if !m.refs.contains(&local) || !derived(m, local, Source::Input, &mut vec![], &mut roots) {
        return None;
    }
    let (mutable, proof) = returned(g, at, local)?;
    let param = roots
        .first()
        .filter(|&&l| roots.len() == 1 && m.tied.contains(&(l, "_".into())))
        .and_then(|&l| named(m, l));
    Some(Caller {
        param,
        mutable,
        proof,
    })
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
    } else if local == arg.local && arg.path == "_" {
        // A call annotation must identify the same issued operand.
        // For a two-phase receiver this asserts passage at activation,
        // not exclusivity during argument evaluation.
        let call = borrow_call(g, at, local, *dst, mutable, slot, t)?;
        proof.push_str(&format!(" -> {} {}", fmt(call), m.steps[&call].stmt));
    } else {
        return None;
    }
    Some(proof)
}

// Formatting uses a tuple of temporary references. Follow its fields
// through the sequence of Argument constructors, which need not all
// be in the issue block. Stop at joins, escapes or another definition.
fn borrow_call(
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

fn qualified(g: &Graph<'_>, at: Loc, q: &str) -> bool {
    if q.is_empty() {
        return true;
    }
    let Some(scope) = g.scope(q, false) else {
        return false;
    };
    let [(test, to)] = scope.tests.as_slice() else {
        return false;
    };
    !scope.except
        && scope.inputs.is_empty()
        && fam1::reaches(g, 0, test.0, None)
        && fam1::reaches(g, *to, at.0, None)
        && !fam1::reaches(g, 0, at.0, Some(test.0))
        && g.edges[&test.0].1.iter().any(|e| e.0 == *to)
        && g.edges[&test.0]
            .1
            .iter()
            .all(|e| e.0 == *to || !fam1::reaches(g, e.0, at.0, None))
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
            let Some(result) = caller(g, at, l) else {
                return Skip("unproven parameter origin or return");
            };
            // The legacy restriction names the slot. It only follows
            // from exclusivity if the slot still holds that reference.
            let legacy = if result.mutable {
                mutable
                    && rest == exclusive
                    && m.steps
                        .values()
                        .filter(|s| s.dest.as_ref().is_some_and(|d| d.0 == l))
                        .count()
                        == usize::from(l > m.args)
            } else if mutable {
                rest == format!("{shared} through {slot}")
            } else {
                rest == shared
            };
            if legacy || result.sentence().as_deref() == Some(rest) {
                return Pass(result.proof);
            }
        }
        _ => (),
    }
    Skip("no matching borrow operand")
}
