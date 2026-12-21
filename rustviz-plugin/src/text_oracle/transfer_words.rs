//! A reaching operand doesn't prove the rest of a transfer label. Match
//! complete sentences using the compiler's actual endpoints, kind and
//! operation. The ordinary transfer walk must still prove the data flow.
use super::*;
use fam2b::{Flow, Query, Relation};

fn name(m: &Mir, l: u32) -> Option<&str> {
    if l == 0 {
        Some("the caller")
    } else {
        m.numbered
            .get(&l)
            .or_else(|| m.names.get(&l))
            .map(String::as_str)
    }
}

fn field(m: &Mir, l: u32, path: &str) -> Option<String> {
    if let Some(n) = binding::place_name(m, l, path) {
        return Some(n);
    }
    let root = name(m, l)?;
    if path == "_*" && m.refs.contains(&l) {
        return Some(format!("*{root}"));
    }
    let f = path.strip_prefix("_*.")?.parse::<u32>().ok()?;
    Some(format!("{root}.{}", m.referent_fields.get(&(l, f))?))
}

fn callee(m: &Mir, at: Loc, label: &str) -> bool {
    let Some(s) = m.steps.get(&at) else {
        return false;
    };
    let Some(op) = s.operation.strip_prefix("call:") else {
        return false;
    };
    if label.is_empty() {
        return false;
    }
    if label == op
        || op.rsplit("::").next() == Some(label)
        || binding::returned(m, at, label).is_some()
    {
        return true;
    }
    if op.ends_with("::call_once") || op.ends_with("::call_mut") || op.ends_with("::call") {
        if let Some(v) = s.inputs.iter().find(|i| i.index == 0) {
            if name(m, v.local) == Some(label) {
                return true;
            }
            if let Some(s) = fam2a::definition(m, v.local) {
                return matches!(s.operation.as_str(), "use" | "ref")
                    && matches!(s.inputs.as_slice(),[src] if src.path=="_" && name(m,src.local)==Some(label));
            }
        }
    }
    false
}

// A call to an impl method may have an opaque DefPath, but an
// associated constructor still has a typed, compiler-supplied name.
fn returned(m: &Mir, at: Loc, to: u32, t: &str) -> Option<()> {
    let dst = name(m, to)?;
    let source = t.strip_suffix(&format!(" to {dst}"))?;
    let mode = if m.bindings.get(&to)?.copy {
        "Copy"
    } else {
        "Move"
    };
    let op = source.strip_prefix(&format!("{mode} from "))?;
    let label = op.strip_prefix("the value returned by ").unwrap_or(op);
    callee(m, at, label).then_some(())
}

fn write(m: &Mir, q: &Query, s: &Step, t: &str) -> Option<()> {
    let h = q.root;
    let n = name(m, h)?;
    let (dst, path, _) = s.dest.as_ref()?;
    if q.guard && t == format!("The borrowed value is modified through *{n}") {
        return Some(());
    }
    if *dst != h {
        return None;
    }
    let at = field(m, h, path)?;
    let t = t
        .strip_prefix("When this assignment runs, the value at ")
        .map(|rest| format!("The value at {rest}"))
        .unwrap_or_else(|| t.to_owned());
    if t == format!("The value at {at} is modified through {n}")
        || t == format!("The value at {at} is modified through {n} (at {at})")
        || t == format!("{at} is assigned a new value through {n}")
        || t == format!("{at} is modified through {n} (at {at})")
    {
        return Some(());
    }
    if m.input_refs.contains(&h)
        && t == format!("{at} is modified through {n} (at {at}) in the caller's value")
    {
        return Some(());
    }
    if q.result_payload && path == "_*" {
        // Query::check requires a Result iterator item. Also prove the
        // printed Result is the one passed to that iterator.
        let mut l = h;
        // Destructure Some, call next, unwrap the two autoref steps,
        // then follow the moved iterator back to its sole input.
        for (op, mode, path) in [
            ("use", "move", "_#1.0"),
            ("call:std::iter::Iterator::next", "move", "_"),
            ("ref", "mut", "_*"),
            ("ref", "mut", "_"),
            ("use", "move", "_"),
            ("into_iter", "move", "_"),
            ("ref", "mut", "_"),
        ] {
            let def = fam2a::definition(m, l)?;
            let [arg] = def.inputs.as_slice() else {
                return None;
            };
            if !(if op == "into_iter" {
                def.result_iter
            } else {
                def.operation == op
            }) || arg.path != path
                || arg.mode != mode
            {
                return None;
            }
            l = arg.local;
        }
        return (t
            == format!(
                "The Ok payload of {} is modified through {n} (at *{n})",
                name(m, l)?
            ))
        .then_some(());
    }
    // Any further statement about what changes needs the actual
    // provenance of this reference, including a re-point via an alias.
    if path != "_*" || m.exposed.contains_key(&h) {
        return None;
    }
    // DERIVED requires a single definition outside any cycle. Do not
    // take the first matching source through a reborrow or projection.
    let (_, issue) = m
        .derived
        .iter()
        .find(|(l, issue_loc)| *l == h && operand(&m.steps[issue_loc], "Store") == Some(h))?;
    let src = &m.steps[issue];
    if !src.direct_ref {
        return None;
    }
    let [arg] = src.inputs.as_slice() else {
        return None;
    };
    let place = field(m, arg.local, &arg.path)?;
    let noun = if *m.targets.get(&h)? {
        "resource"
    } else {
        "value"
    };
    (t == format!("{place} is modified through {n} (at *{n})")
        || t == format!("{place}'s {noun} is modified through {n}")
        || t == format!("Assigning to *{n} through {n} writes to {place}'s {noun}")
        || t == format!("Assigning to *{n} through {n} writes to {place}"))
    .then_some(())
}

fn derived(
    m: &Mir,
    q: &Query,
    obs: &[Obs],
    to: u32,
    at: Option<Loc>,
    relation: Relation,
    t: &str,
) -> Option<()> {
    let dst = if matches!(relation, Relation::Through) {
        ""
    } else {
        name(m, to)?
    };
    let step = &m.steps[&obs.first()?.start.at];
    match (relation, at) {
        (Relation::Through, Some(p)) => {
            let (call, _) = t
                .strip_prefix("At the store, the value returned by ")?
                .split_once(" moves into ")?;
            // The caller separately checks slice_destination.
            callee(m, p, call).then_some(())
        }
        (Relation::Reborrow(mutable), Some(p)) => {
            let kind = if mutable { "mutable" } else { "shared" };
            callee(
                m,
                p,
                t.strip_prefix(&format!(
                    "{dst} receives a {kind} reborrow through the reference returned by "
                ))?,
            )
            .then_some(())
        }
        (Relation::Success, Some(p)) => {
            let mode = if m.bindings.get(&to)?.copy {
                "copy"
            } else {
                "move"
            };
            let label = if mode == "copy" {
                t.strip_prefix(&format!(
                    "{dst} receives a copy of the success value of `?` applied to the result of "
                ))?
            } else {
                t.strip_prefix("Move the success value of `?` applied to the result of ")?
                    .strip_suffix(&format!(" to {dst}"))?
            };
            callee(m, p, label).then_some(())
        }
        (Relation::Success, None) => {
            let input = step.inputs.first()?;
            let n = m
                .steps
                .values()
                .filter(|s| s.operation.ends_with("::Try::branch"))
                .filter_map(|s| s.inputs.first())
                .find_map(|i| {
                    name(m, i.local)
                        .or_else(|| name(m, fam2a::definition(m, i.local)?.inputs.first()?.local))
                })?;
            (to==0 && input.mode=="move" && m.steps.values().filter(|s|s.operation.ends_with("::Try::branch")).count()==1
                && t==format!("If the `?` succeeds, the output of applying `?` to {n} is moved into the return value for the caller")).then_some(())
        }
        (Relation::Wrapped, None) => {
            let n = m.capture.as_ref()?;
            (to==0 && q.root==1 && t==format!("When the closure body returns, the closure's captured {n} is moved out as part of the closure's return value")).then_some(())
        }
        (Relation::Wrapped | Relation::ShortCircuit(_), Some(p)) => {
            let (lo, hi) = m.steps[&p].origin;
            let (line, _, _, kind) = m.breaks.iter().find(|(_, a, b, _)| *a <= lo && hi <= *b)?;
            let rest = t.strip_prefix(&format!(
                "{dst} gets the {kind}'s value: on the path through the `break` at L{line}, "
            ))?;
            let label = match relation {
                Relation::Wrapped => rest.strip_prefix("Some containing the value returned by ")?,
                Relation::ShortCircuit(v) => rest.strip_prefix(&format!(
                    "{v} if the expression short-circuits, otherwise the value returned by "
                ))?,
                _ => return None,
            };
            callee(m, p, label).then_some(())
        }
        _ => None,
    }
}

pub(super) fn complete(g: &Graph<'_>, q: &Query, obs: &[Obs], t: &str) -> Option<()> {
    let m = &g.b.mir;
    let root = || name(m, q.root);
    match &q.flow {
        Flow::Moved {
            to, callee: call, ..
        }
        | Flow::Copied {
            to, callee: call, ..
        } => {
            if t.starts_with("The pattern binding ") {
                let src = field(m, q.root, &q.source)?;
                let dst = name(m, (*to)?)?;
                return (t
                    == format!(
                        "The pattern binding {dst} from {src} would copy {src}.0 to {dst}.0"
                    ))
                .then_some(());
            }
            let n = root()?;
            if q.copying && t == format!("A value reached through {n} is copied") {
                return q.source.contains('*').then_some(());
            }
            if !q.copying
                && q.source == "_*"
                && t == format!("Part of {n}'s resource (*{n}) is moved out to build an argument")
            {
                return m.bindings.get(&q.root)?.resource.then_some(());
            }
            if !q.copying && q.source == "_" && t.contains(" is moved with it") {
                let (_, tail) = t.split_once(": ")?;
                return m.components.iter().any(|((l,_),(suffix,_,_))| *l==q.root &&
                    tail==format!("{n}{suffix} is part of {n}, which is moved on this line, so {n}{suffix} is moved with it")).then_some(());
            }
            if q.source == "_#1.0" && m.options.contains(&q.root) {
                let dst = name(m, (*to)?)?;
                let mode = if q.copying { "Copy" } else { "Move" };
                return (call.is_none()
                    && q.copying == m.bindings.get(&q.root)?.copy
                    && t == format!("{mode} from the Some payload of {n} to {dst}"))
                .then_some(());
            }
            let src = field(m, q.root, &q.source)?;
            if q.copying && t == format!("{src}'s value is copied") {
                return Some(());
            }
            let mode = if q.copying { "Copy" } else { "Move" };
            let dst = t.strip_prefix(&format!("{mode} from {src} to "))?;
            if let Some(call) = call {
                return callee(m, *call, dst).then_some(());
            }
            let dest = name(m, (*to)?)?;
            (dst == dest
                || dst == format!("the value being prepared for {dest}")
                || q.alternative
                    && dst
                        == format!(
                            "the value being prepared for {dest} on one pattern alternative"
                        ))
            .then_some(())
        }
        Flow::StoredInto {
            place,
            copy,
            reborrow,
            ..
        } => {
            let src = field(m, q.root, &q.source)?;
            if !*copy
                && !*reborrow
                && q.source == "_"
                && obs.iter().all(|o| m.steps[&o.start.at].tuple)
                && (t == format!("{src}'s value is moved to a tuple")
                    || m.bindings.get(&q.root).is_some_and(|b| b.resource)
                        && t == format!("{src}'s resource is moved to a tuple"))
            {
                return Some(());
            }
            let dst = name(m, place.local)?;
            if *reborrow {
                return (q.target=="_#1.0" && t==format!("Rust moves {src} into a temporary and stores a fresh mutable reborrow in the Some payload of {dst}. The data it points to stays in place")).then_some(());
            }
            let mode = if *copy { "Copy" } else { "Move" };
            let to = field(m, place.local, &q.target)?;
            let field = to.strip_prefix(dst)?.strip_prefix('.')?;
            (t == format!(
                "{mode} from {src} to the value being prepared for field {field} of {dst}"
            ))
            .then_some(())
        }
        Flow::Returned { producer, to } => returned(m, (*producer)?, *to, t),
        Flow::Derived {
            producer,
            to,
            relation,
        } => derived(m, q, obs, *to, *producer, *relation, t),
        Flow::WrittenThrough { .. } => obs
            .iter()
            .try_for_each(|o| write(m, q, &m.steps[&o.start.at], t)),
        Flow::Captured { mutable, call, .. } => {
            let mode = if *mutable { "mutable" } else { "shared" };
            let start = t.strip_suffix(&format!(" captures {} by {mode} reference", root()?))?;
            if let Some(p) = call {
                return callee(m, *p, start.strip_prefix("The closure passed to ")?).then_some(());
            }
            (start == "The closure").then_some(())
        }
        Flow::Prepared { call, mutable } => {
            let (kind, access) = if *mutable {
                ("mutable", "read or write")
            } else {
                ("shared", "read")
            };
            let label = m
                .steps
                .get(call)?
                .operation
                .strip_prefix("call:")?
                .rsplit("::")
                .next()?;
            let n = root()?;
            (t==format!("A {kind} reference derived from {n} goes into the argument passed to {label}. {label} may {access} through it")
                || t==format!("The arm borrowing {n} would pass a {kind} reference to {label}. In that case {label} may {access} through it")).then_some(())
        }
        Flow::ReturnedRef { lender } => {
            let holder = name(m, q.holder)?;
            let n = name(m, *lender)?;
            let origin = if m.slice_refs.contains(lender) {
                format!("an element of *{n}")
            } else {
                format!("the data behind {n}")
            };
            (t==format!("{holder} passes its reference to the caller; when that reference comes from {origin}, its borrow continues in the returned value")).then_some(())
        }
        Flow::ClosureInit { local } => {
            let n = name(m, *local)?;
            (t==format!("{n} goes out of scope. Its captured resource is dropped here if {n} still holds the closure (Rust tracks this with a runtime drop flag). The binding is empty on the path that skips its initialization")
                && m.steps.values().any(|s|operand(s,"Drop")==Some(*local) && s.flag!="replace" && s.elaborated.is_some_and(|(_,flag)|flag))).then_some(())
        }
        Flow::IteratorInput { .. } => {
            let n = root()?;
            (m.bindings.get(&q.root)?.resource
                && t == format!(
                    "{n}'s resource is moved into the call to `into_iter` for the `for` loop"
                ))
            .then_some(())
        }
        Flow::Called { callee } => {
            if t.contains("An early exit skips the call") {
                return Some(());
            }
            let n = root()?;
            if t != format!("{n} is called here") {
                return None;
            }
            let s = m.steps.get(callee)?;
            let closure_call = (s.operation.ends_with("::Fn::call")
                || s.operation.ends_with("::FnMut::call_mut")
                || s.operation.ends_with("::FnOnce::call_once"))
                && s.inputs.first().is_some_and(|a| {
                    a.path == "_"
                        && (a.local == q.root
                            || m.derived.iter().any(|&(l, p)| {
                                l == a.local
                                    && m.steps.get(&p).is_some_and(|r| {
                                        r.operation == "ref"
                                            && matches!(r.inputs.as_slice(), [i] if i.local == q.root && i.path == "_")
                                    })
                            })
                            || m.steps.values().any(|r| {
                                matches!(r.operation.as_str(), "use" | "ref")
                                    && r.dest.as_ref().is_some_and(|(d, p, _)| *d == a.local && p == "_")
                                    && matches!(r.inputs.as_slice(), [i] if i.local == q.root && i.path == "_")
                            }))
                });
            let fn_ptr_call = s.operation == "call:"
                && s.operands
                    .iter()
                    .any(|(l, role, _)| *l == q.root && matches!(role.as_str(), "Copy" | "Move"));
            (closure_call || fn_ptr_call).then_some(())
        }
        Flow::PassedByRef { .. } | Flow::Replaced { .. } => Some(()),
    }
}
