//! Exact transfers at a compiler operand. Never infer a source from
//! another use of the same name or a call on the same source line.
use super::*;
use holders::typed::Input;

// Downcast(1).Field(0) is the Some payload only on the actual
// standard Option type. Never infer a variant from source spelling.
pub(super) fn some_payload(m: &Mir, input: &Input) -> bool {
    m.options.contains(&input.local) && input.path == "_#1.0"
}

pub(super) fn consume(
    g: &Graph<'_>,
    at: Loc,
    l: u32,
    slot: &str,
    text: &str,
    resource: bool,
) -> Option<String> {
    let m = &g.b.mir;
    if m.refs.contains(&l) || !fam1::reaches(g, 0, at.0, None) {
        return None;
    }
    if text.starts_with("Part of ") {
        let s = m.steps.get(&at)?;
        let [i] = s.inputs.as_slice() else {
            return None;
        };
        let value = operand(s, "Store")?;
        let target = binding::place_name(m, value, "_")?;
        return (s.operation == "use"
            && i.local == l
            && i.mode == "move"
            && some_payload(m, i)
            && (text == format!("Part of {slot} (the Some payload) moves to {target}")
                || text == format!("Part of {slot}'s value (the Some payload of {slot}) is moved to {target}")))
        .then(|| format!("{} {} moves Some into _{value}", fmt(at), s.stmt));
    }
    let tail = text
        .strip_prefix(&format!("{slot}'s value is moved "))
        .or_else(|| {
            text.strip_prefix(&format!("{slot}'s resource is moved "))
                .filter(|_| resource)
        })?;
    let mut p = at;
    let mut local = l;
    // A move may first fill a compiler temporary. Require consecutive
    // Use instructions, without a branch, projected access or escape.
    let mut seen = BTreeSet::new();
    while seen.insert(p) {
        let s = m.steps.get(&p)?;
        if !s
            .inputs
            .iter()
            .any(|i| i.local == local && i.path == "_" && i.mode == "move")
        {
            return None;
        }
        if let Some(f) = s.operation.strip_prefix("call:") {
            let matches = if binding::without_contents(m, l, tail) == "into drop, which drops it" {
                s.mem_drop && s.inputs.len() == 1
            } else {
                let name = tail.strip_prefix("to ")?;
                !name.is_empty() && (name == f || Some(name) == f.rsplit("::").next())
            };
            return matches
                .then(|| format!("{} {} consumes _{l} from {}", fmt(p), s.stmt, fmt(at)));
        }
        if s.tuple && tail == "to a tuple" {
            return Some(format!("{} {} moves _{l} into tuple", fmt(p), s.stmt));
        }
        if s.operation != "use" {
            return None;
        }
        local = operand(s, "Store")?;
        if local == 0 {
            // A store to the return place is not by itself a return.
            return (tail == "to the caller" && returns(g, p).is_some())
                .then(|| format!("{} {} into return place", fmt(p), s.stmt));
        }
        if m.bindings.contains_key(&local) || m.exposed.contains_key(&local) {
            return None;
        }
        p = next_use(g, p, local, "_")?;
    }
    None
}

fn returns(g: &Graph<'_>, mut at: Loc) -> Option<()> {
    let m = &g.b.mir;
    let mut seen = BTreeSet::new();
    loop {
        if !seen.insert(at) {
            return None;
        }
        let (term, edges) = g.edges.get(&at.0)?;
        at = if at != *term {
            (at.0, at.1 + 1)
        } else {
            let [one] = edges.as_slice() else { return None };
            *one
        };
        let step = m.steps.get(&at)?;
        if step.flag == "return" {
            return Some(());
        }
        if step.defs.contains(&0)
            || step.parts.iter().any(|(v, _, _)| *v == 0)
            || m.exposed.contains_key(&0)
        {
            return None;
        }
    }
}

// First access on a unique predecessor chain. A join with
// alternative writers, aliasable storage or a cycle fails closed.
fn prior_access(g: &Graph<'_>, mut at: Loc, l: u32) -> Option<Loc> {
    let m = &g.b.mir;
    if l <= m.args || m.bindings.contains_key(&l) || m.exposed.contains_key(&l) {
        return None;
    }
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        at = if at.1 > 0 {
            (at.0, at.1 - 1)
        } else {
            let mut incoming = g
                .edges
                .values()
                .filter(|(_, targets)| targets.contains(&at));
            let prev = incoming.next()?.0;
            if incoming.next().is_some() {
                return None;
            }
            prev
        };
        let s = m.steps.get(&at)?;
        if s.defs.contains(&l)
            || s.uses.contains(&l)
            || s.parts.iter().chain(&s.operands).any(|(v, _, _)| *v == l)
        {
            return Some(at);
        }
    }
    None
}

fn produced(g: &Graph<'_>, at: Loc, l: u32, name: &str) -> Option<()> {
    let m = &g.b.mir;
    let p = prior_access(g, at, l)?;
    if operand(&m.steps[&p], "Call") != Some(l) {
        return None;
    }
    binding::returned(m, p, name)
}

// The standard list form of vec! builds its array in a boxed
// MaybeUninit allocation and moves that box into the intrinsic.
// Follow the argument back to the actual array store. This projection
// is specific to the pinned toolchain. Neither a user macro nor the
// repeat form has this proof.
pub(super) fn vector_array(g: &Graph<'_>, at: Loc) -> Option<Loc> {
    let m = &g.b.mir;
    let moved = |s: &Step| {
        let [i] = s.inputs.as_slice() else {
            return None;
        };
        (i.mode == "move" && i.path == "_").then_some(i.local)
    };
    let arg = moved(&m.steps[&at])?;
    let a = prior_access(g, at, arg)?;
    let pass = &m.steps[&a];
    if pass.operation != "use" || operand(pass, "Store") != Some(arg) {
        return None;
    }
    let allocation = moved(pass)?;
    let store = prior_access(g, a, allocation)?;
    let s = &m.steps[&store];
    let (dst, path, _) = s.dest.as_ref()?;
    (*dst == allocation && path == "_*.1.0.0" && s.operation == "array").then_some(store)
}

// The renderer coalesces several literal copies into one sentence.
// Account for every literal and destination in their actual order.
fn literal_list(s: &Step, slot: &str, text: &str) -> Option<()> {
    let [first, middle @ .., last] = s.inputs.as_slice() else {
        return None;
    };
    let part = |i: &Input| {
        if i.mode != "constant" {
            return None;
        }
        Some(format!(
            "{} to element {} of {slot}",
            s.literals.get(&i.index)?,
            i.index
        ))
    };
    let mut expected = format!("Copy from {}", part(first)?);
    for i in middle {
        expected.push_str(&format!(", {}", part(i)?));
    }
    expected.push_str(&format!(" and {}", part(last)?));
    (text == expected).then_some(())
}

pub(super) fn component(g: &Graph<'_>, at: Loc, l: u32, slot: &str, text: &str) -> Option<()> {
    let m = &g.b.mir;
    let s = m.steps.get(&at)?;
    let dest = s.dest.as_ref()?;
    if dest.0 != l || dest.1 != "_" {
        return None;
    }
    let at = if s.vec_list { vector_array(g, at)? } else { at };
    let s = &m.steps[&at];
    if s.operation == "array"
        && text.starts_with("Copy from ")
        && literal_list(s, slot, text).is_some()
    {
        return Some(());
    }
    for i in &s.inputs {
        let part = if s.product {
            let Some((field, _, _)) = m.components.get(&(l, vec![i.index])) else {
                continue;
            };
            format!("field {} of {slot}", field.strip_prefix('.')?)
        } else if s.operation == "array" {
            format!("element {} of {slot}", i.index)
        } else if dest.2 == "option" && s.operation == "variant#1" && i.index == 0 {
            format!("the Some payload of {slot}")
        } else {
            return None;
        };
        // A one-field constructor can put the producer first. Keep the
        // variant, local, mode, operand and reaching call in the proof.
        if dest.2 == "option" && s.operation == "variant#1" && i.index == 0
            && s.inputs.len() == 1 && i.mode == "move" && i.path == "_"
        {
            if let Some(name) = text.strip_prefix("The result of ")
                .and_then(|t| t.strip_suffix(&format!(" moves into {slot}'s Some payload")))
            {
                return produced(g, at, i.local, name);
            }
        }
        let Some(title) = text.strip_suffix(&format!(" to {part}")) else {
            continue;
        };
        let mode = match i.mode.as_str() {
            "constant" => {
                return (title == format!("Copy from {}", s.literals.get(&i.index)?)).then_some(())
            }
            "copy" => "Copy",
            "move" => "Move",
            _ => return None,
        };
        let source = title.strip_prefix(&format!("{mode} from "))?;
        if let Some(name) = source.strip_prefix("the value returned by ") {
            if i.path != "_" {
                return None;
            }
            return produced(g, at, i.local, name);
        }
        return (binding::place_name(m, i.local, &i.path)? == source).then_some(());
    }
    None
}

// An assignment to an intermediate slot can be separated from
// its use by argument evaluation or destruction of the old value.
// Require a unique normal continuation, with no intervening access
// to this slot, and stop at the first read, write or storage change.
fn next_use(g: &Graph<'_>, mut at: Loc, local: u32, path: &str) -> Option<Loc> {
    let m = &g.b.mir;
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        let (term, edges) = g.edges.get(&at.0)?;
        if at == *term {
            let [to] = edges.as_slice() else { return None };
            at = *to;
        } else {
            at.1 += 1;
        }
        let s = m.steps.get(&at)?;
        if !s.defs.contains(&local) {
            // PlaceMention does not read the tuple. During pattern
            // destructuring a sibling can be moved out first. Require
            // a plain, disjoint field operand for that exception.
            if s.operands.iter().any(|(v, _, _)| *v == local)
                && s.operands
                    .iter()
                    .filter(|(v, _, _)| *v == local)
                    .all(|(_, role, _)| role == "PlaceMention")
            {
                continue;
            }
            if s.operation == "use"
                && matches!(s.inputs.as_slice(), [i] if i.local==local
                    && matches!(i.mode.as_str(), "move"|"copy") && siblings(&i.path, path))
                && s.dest.as_ref().is_some_and(|d| d.0 != local && d.1 == "_")
            {
                continue;
            }
        }
        if s.uses.contains(&local)
            || s.defs.contains(&local)
            || s.operands.iter().any(|(v, _, _)| *v == local)
        {
            return Some(at);
        }
    }
    None
}

fn siblings(left: &str, right: &str) -> bool {
    let fields = |p: &str| {
        p.strip_prefix("_.")?
            .split('.')
            .map(|v| v.parse::<u32>().ok())
            .collect::<Option<Vec<_>>>()
    };
    matches!((fields(left),fields(right)),(Some(a),Some(b)) if !a.starts_with(&b) && !b.starts_with(&a))
}

// A compiler scratch slot holds a previously moved value only when
// every predecessor chain leads back to that precise whole move.
// Stop on aliasable storage, other writes or an earlier consumption.
pub(super) fn previous(g: &Graph<'_>, mut at: Loc, name: &str) -> Option<()> {
    let m = &g.b.mir;
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        let move_to = m.steps.get(&at)?;
        let [input] = move_to.inputs.as_slice() else {
            return None;
        };
        if input.mode != "move" || move_to.operation != "use" {
            return None;
        }
        let tmp = input.local;
        if seen.len() > 1 && binding::place_name(m, tmp, &input.path).as_deref() == Some(name) {
            return Some(());
        }
        if input.path != "_" {
            return None;
        }
        at = prior_access(g, at, tmp)?;
        if operand(&m.steps[&at], "Store") != Some(tmp) {
            return None;
        }
    }
    None
}

// Follow a value moved into a local or a field, allowing the compiler
// to prepare sibling arguments in between. Stop at the first access,
// escape, branch or redefinition of the scratch slot.
pub(super) fn stored(g: &Graph<'_>, mut at: Loc, mut l: u32, name: &str) -> Option<String> {
    let m = &g.b.mir;
    let from = at;
    let mut tracked = String::from("_");
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        let s = m.steps.get(&at)?;
        let arg = s
            .inputs
            .iter()
            .find(|i| i.local == l && i.mode == "move" && i.path == tracked)?;
        if s.operation != "use" && !s.product {
            return None;
        }
        let (dst, path, _) = s.dest.as_ref()?;
        let target = if s.product {
            format!("{path}.{}", arg.index)
        } else {
            path.clone()
        };
        if let Some(place) = binding::place_name(m, *dst, &target) {
            return (place == name)
                .then(|| format!("{} to {place} via {} {}", fmt(from), fmt(at), s.stmt));
        }
        // A destructuring assignment moves a field through a fresh
        // unnamed pattern local before replacing the target. Require
        // the entire field, no debug name, no alias, and a plain move.
        let pattern_temp = tracked.starts_with("_.")
            && s.operation == "use"
            && !m.names.contains_key(dst)
            && !m.numbered.contains_key(dst);
        if path != "_"
            || *dst <= m.args
            || m.bindings.contains_key(dst) && !pattern_temp
            || m.exposed.contains_key(dst)
        {
            return None;
        }
        l = *dst;
        tracked = target;
        at = next_use(g, at, l, &tracked)?;
    }
    None
}
