//! Narrow MIR counterexamples to stronger runtime claims.
use super::*;

// Follow unique whole-place definitions in the independent MIR dump.
// No mutably exposed address and no redefinition of a projection.
fn single_store(m: &Mir, local: u32) -> Option<(Loc, &Step)> {
    definition(m, local, None)
}

// When tracing one field, a store to another field is harmless.
fn definition(m: &Mir, local: u32, field: Option<usize>) -> Option<(Loc, &Step)> {
    let mut def = None;
    for (&at, s) in &m.steps {
        if s.operands.iter().any(|(l, role, _)| {
            *l == local && matches!(role.as_str(), "Borrow" | "RawBorrow" | "AsmOutput")
        }) {
            return None;
        }
        if let Some((l, p, _)) = &s.dest {
            if *l != local {
                continue;
            }
            if field.is_some_and(|f| {
                p.strip_prefix("_.")
                    .and_then(|v| v.parse::<usize>().ok())
                    .is_some_and(|i| i != f)
            }) {
                continue;
            }
            if p != "_" || def.replace((at, s)).is_some() {
                return None;
            }
        }
    }
    def
}

// Refute persistence by finding a replacement through the same pointer
// on the straight path into the test. Resolve both referents from MIR
// before comparing the displayed names.
pub(super) fn changed_slot(g: &Graph<'_>, o: &Obs, h: u32, text: &str) -> Option<String> {
    let m = &g.b.mir;
    let old = text.strip_prefix(&format!("{} still points to ", m.names.get(&h)?))?;
    let via = o.start.via?;
    let prev = predecessor(g, via.0)?;
    let mut ptr = None;
    for s in m.steps.values() {
        if s.operation == "ref"
            && matches!(s.inputs.as_slice(), [i] if i.local == h && i.path == "_" && i.mode == "mut")
        {
            if ptr.replace(operand(s, "Store")?).is_some() {
                return None;
            }
        }
    }
    let ptr = ptr?;
    // A single definition of the pointer and only the final raw read
    // of the referent after the write. Decline other intervening uses.
    if m.steps
        .values()
        .filter(|s| matches!(&s.dest,Some((l,p,_)) if *l == ptr && p == "_"))
        .count()
        != 1
        || m.steps
            .range((via.0, 0)..=via)
            .any(|(_, s)| s.operands.iter().any(|(l, ..)| *l == h || *l == ptr))
    {
        return None;
    }
    for (_, store) in m.steps.range((prev.0, 0)..prev).rev() {
        if store
            .operands
            .iter()
            .any(|(l, r, _)| *l == h && r != "RawBorrow" || *l == ptr && r != "Store")
        {
            return None;
        }
        let Some((l, path, _)) = &store.dest else {
            continue;
        };
        if *l != ptr {
            continue;
        }
        let [src] = store.inputs.as_slice() else {
            return None;
        };
        if path != "_*" || store.operation != "use" || src.path != "_" {
            return None;
        }
        let (_, rb) = single_store(m, src.local)?;
        let [addr] = rb.inputs.as_slice() else {
            return None;
        };
        if rb.operation != "ref" || addr.path != "_*" {
            return None;
        }
        let (_, init) = single_store(m, addr.local)?;
        let [target] = init.inputs.as_slice() else {
            return None;
        };
        if init.operation == "ref" && target.path == "_" && m.names.get(&target.local)? != old {
            return Some(format!(
                "slot _{h} replaced before {}: {} -> {} -> {}",
                fmt(via),
                init.stmt,
                rb.stmt,
                store.stmt
            ));
        }
    }
    None
}

// Work backwards from the sole projected read, through the local
// callee's aggregate return. Track issues, not just the final referent.
// This also works for synthetic reborrows without a numbered NLL loan.
pub(super) fn other_argument(g: &Graph<'_>, h: u32, issue: Loc) -> Option<String> {
    let m = &g.b.mir;
    let (_, call) = single_store(m, h)?;
    let id = call.local_call?;
    let callee = &g.bodies.iter().find(|b| b.mir.id == Some(id))?.mir;
    if callee.args != 2 || call.inputs.len() != 2 {
        return None;
    }
    let (_, ret) = single_store(callee, 0)?;
    if ret.operation != "aggregate" {
        return None;
    }
    let mut reads = m
        .steps
        .values()
        .flat_map(|s| &s.inputs)
        .filter(|i| i.local == h);
    let read = reads.next()?;
    if reads.next().is_some() {
        return None;
    }
    let field = read.path.strip_prefix("_.")?.parse::<usize>().ok()?;
    let member = ret
        .inputs
        .iter()
        .find(|i| i.index == field && i.path == "_")?;
    let (_, from) = single_store(callee, member.local)?;
    let [param] = from.inputs.as_slice() else {
        return None;
    };
    if from.operation != "ref"
        || param.path != "_*"
        || !(1..=2).contains(&param.local)
        || callee.steps.values().any(|s| {
            s.defs.contains(&param.local)
                || s.operands.iter().any(|(l, role, _)| {
                    *l == param.local && matches!(role.as_str(), "Borrow" | "RawBorrow")
                })
        })
    {
        return None;
    }
    let trace = |idx| {
        let mut local = call
            .inputs
            .iter()
            .find(|i| i.index == idx && i.path == "_")?
            .local;
        let mut chain = BTreeSet::new();
        while local > m.args {
            let (at, def) = single_store(m, local)?;
            let [src] = def.inputs.as_slice() else {
                return None;
            };
            if !chain.insert(at) {
                return None;
            }
            if def.operation == "ref" && src.path == "_" {
                break;
            }
            if !(def.operation == "ref" && src.path == "_*" || def.string_deref && src.path == "_")
            {
                return None;
            }
            local = src.local;
        }
        Some(chain)
    };
    let selected = (param.local - 1) as usize;
    (trace(1 - selected)?.contains(&issue) && !trace(selected)?.contains(&issue)).then(|| {
        format!(
            "{} feeds the other argument: field {field} comes from {} in {}",
            fmt(issue),
            from.stmt,
            ret.stmt
        )
    })
}

// An issue overwritten even before the first value read cannot reach
// another holder. Follow a closed sequence of mutable reborrows in
// the issuing block. A setter must write before any use of its input.
pub(super) fn lost_issue(g: &Graph<'_>, issue: Loc) -> Option<String> {
    let m = &g.b.mir;
    let init = &m.steps[&issue];
    let slot = operand(init, "Store")?;
    if slot <= m.args || !matches!(&init.dest, Some((_, path, _)) if path == "_") {
        return None;
    }
    let mut aliases = BTreeSet::from([slot]);
    for (_, s) in m.steps.range((issue.0, issue.1 + 1)..=(issue.0, u32::MAX)) {
        if !s
            .operands
            .iter()
            .any(|(l, r, _)| aliases.contains(l) && r != "Inspect")
        {
            continue;
        }
        let projection = |l| if l == slot { "_" } else { "_*" };
        if s.operation == "ref"
            && matches!(s.inputs.as_slice(),
            [i] if aliases.contains(&i.local) && i.path == projection(i.local) && i.mode == "mut")
        {
            aliases.insert(operand(s, "Store")?);
            continue;
        }
        let store = if let Some(id) = s.local_call {
            let mut args = s.inputs.iter().filter(|i| aliases.contains(&i.local));
            let arg = args.next()?;
            if arg.local == slot || arg.path != "_" || args.next().is_some() {
                return None;
            }
            let callee = &g.bodies.iter().find(|b| b.mir.id == Some(id))?.mir;
            let param = arg.index as u32 + 1;
            let (_, write) = callee
                .steps
                .range((0, 0)..=(0, u32::MAX))
                .find(|(_, step)| step.operands.iter().any(|(l, _, _)| *l == param))?;
            if !matches!(&write.dest, Some((l, path, _)) if *l == param && path == "_*")
                || write.inputs.iter().any(|i| i.local == param)
            {
                return None;
            }
            write
        } else {
            if !matches!(&s.dest, Some((l,path,_)) if aliases.contains(l) && path == projection(*l))
                || s.inputs.iter().any(|i| aliases.contains(&i.local))
            {
                return None;
            }
            s
        };
        return (store.operation == "use").then(|| {
            format!(
                "replaced before first read: {} -> {}",
                init.stmt, store.stmt
            )
        });
    }
    None
}

// This counterexample concerns the claim that a different holder
// received the original loan as a return value. It says nothing about
// the end of a loan in its own slot at an earlier observation.
pub(super) fn installed_result(m: &Mir, h: u32) -> bool {
    // Match only a result installed into this holder, through a
    // reborrow of the returned reference.
    m.steps.values().any(|s| {
        if !matches!(&s.dest, Some((l,p,_)) if *l == h && p.starts_with("_.")) {
            return false;
        }
        let [src] = s.inputs.as_slice() else {
            return false;
        };
        let Some((_, rb)) = single_store(m, src.local) else {
            return false;
        };
        let [addr] = rb.inputs.as_slice() else {
            return false;
        };
        rb.operation == "ref"
            && addr.path == "_*"
            && single_store(m, addr.local).is_some_and(|(_, call)| {
                call.local_call.is_some()
                    && call.inputs.len() == 2
                    && matches!(&call.dest, Some((_, _, ty)) if ty == "shared")
            })
    })
}

// A loan passed through a changed slot to a call that returns a reference
// is a candidate only. Without a proof of the returned argument, checking
// region membership is insufficient to certify a subsequent runtime use.
pub(super) fn unproven_input(m: &Mir, issue: Loc, h: u32) -> bool {
    let mut values = BTreeSet::new();
    for (&at, step) in m.steps.range(issue..=(issue.0, u32::MAX)) {
        if at != issue && !step.inputs.iter().any(|i| values.contains(&i.local)) {
            continue;
        }
        if step.local_call.is_some() && step.inputs.iter().any(|i| i.ty == "mut") {
            return true;
        }
        if !matches!(step.operation.as_str(), "ref" | "use") {
            continue;
        }
        let Some((l, path, _)) = &step.dest else {
            continue;
        };
        if path == "_*"
            || (*l != h
                && m.steps
                    .values()
                    .filter(|s| matches!(&s.dest, Some((dst, p, _)) if dst == l && p == "_"))
                    .count()
                    > 1)
        {
            return true;
        }
        values.insert(*l);
    }
    false
}

// A switch with a common continuation on both arms is not a test
// that can bypass the loop body. Follow only unconditional real edges
// (the next decision may be the actual exit test).
pub(super) fn rejoining_arms(g: &Graph<'_>, o: &Obs) -> Option<String> {
    let at = o.start.via?;
    let sw = g.switches.get(&at)?;
    if !sw.boolean {
        return None;
    }
    let arms = [sw.target(0)?, sw.target(1)?];
    let straight = |mut bb| {
        let mut blocks = BTreeSet::new();
        while bb != at.0 && blocks.insert(bb) {
            let Some((_, next)) = g.edges.get(&bb) else {
                break;
            };
            let [to] = next.as_slice() else { break };
            bb = to.0;
        }
        blocks
    };
    let left = straight(arms[0]);
    let right = straight(arms[1]);
    let join = left
        .intersection(&right)
        .find(|&&b| reaches(g, b, at.0, None))?;
    Some(format!(
        "both successors of {} rejoin at bb{join} inside the loop",
        fmt(at)
    ))
}

// Reading a projected reference keeps other loans in the aggregate's
// type live. It does not use them. Independently trace the *read* field
// backwards through whole copies to a direct borrow. A write to a sibling
// is harmless, but another definition or an exposed address is not.
pub(super) fn different_field(g: &Graph<'_>, o: &Obs, h: u32, base: u32) -> Option<String> {
    let m = &g.b.mir;
    let read = m.steps.get(&o.start.via?)?;
    let [input] = read.inputs.as_slice() else {
        return None;
    };
    if input.local != h || read.operation != "ref" {
        return None;
    }
    let path = input.path.strip_suffix('*')?;
    let field = path.strip_prefix("_.")?.parse::<usize>().ok()?;
    let mut local = h;
    let mut seen = BTreeSet::new();
    while local > m.args && seen.insert(local) {
        let (_, store) = definition(m, local, Some(field))?;
        match store.operation.as_str() {
            "use" => {
                let [src] = store.inputs.as_slice() else {
                    return None;
                };
                if src.path != "_" {
                    return None;
                }
                local = src.local;
            }
            "aggregate" => {
                let src = store.inputs.get(field)?;
                if src.index != field || src.path != "_" {
                    return None;
                }
                if src.local <= m.args {
                    return None;
                }
                let (_, init) = single_store(m, src.local)?;
                let [rhs] = init.inputs.as_slice() else {
                    return None;
                };
                return (init.operation == "ref" && rhs.path == "_" && rhs.local != base).then(
                    || {
                        format!(
                            "read of a different field: {} -> {} -> {}",
                            init.stmt, store.stmt, read.stmt
                        )
                    },
                );
            }
            _ => return None,
        }
    }
    None
}
