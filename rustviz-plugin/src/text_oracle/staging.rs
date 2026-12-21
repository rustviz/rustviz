//! A staged result is the value computed in an arm and retained in
//! the destination slot until the binding's ForLet observation. A proof
//! of the latter alone cannot establish the first half of the sentence.
//! ForLet observes the value written in the arm. It need not write it.
use super::*;

pub(super) fn description<'a>(t: &'a str, slot: &str) -> Option<&'a str> {
    t.strip_prefix("This branch's value ")?
        .strip_suffix(&format!(". After the branches join, {slot} holds this value"))
}

pub(super) fn proves(g: &Graph<'_>, c: &Claim, obs: &[Obs], label: &str) -> Option<()> {
    let m = &g.b.mir;
    let l = c.subject.binding;
    let binding = m.bindings.get(&l)?;
    let completion = witness::loc(c.completion.as_deref()?)?;
    if l <= m.args || g.b.mir.exposed.contains_key(&l) {
        return None;
    }
    match label {
        "owns a resource" if binding.resource => {}
        "is a copyable value" if binding.copy => {}
        "is computed here" => {}
        _ if !m.refs.contains(&l) => {
            let label = if let Some(rest) = label.strip_prefix("owns a resource and ") {
                if !binding.resource {
                    return None;
                }
                rest
            } else {
                label
            };
            let roots = label.strip_prefix("holds references to ")?;
            for root in roots.split(" and ") {
                epochs::carries(g, l, root, obs)?;
            }
        }
        _ if m.refs.contains(&l) => {
            let kind = if m.mutable.contains(&l) {
                "mutable"
            } else {
                "shared"
            };
            let stem = format!("is a {kind} reference");
            if label != stem {
                let root = label.strip_prefix(&format!("{stem} to "))?;
                epochs::proves(g, l, root, obs, None)?;
            }
        }
        _ => return None,
    }
    // The main walk proves completion, the join and the selected
    // observation. Here require a producing store on this arm, and
    // forbid a later replacement, move, or loss on the way to ForLet.
    for o in obs {
        let at = producer(g, o.start, l)?;
        let step = m.steps.get(&at)?;
        if !(operand(step, "Store") == Some(l) || operand(step, "Call") == Some(l))
            || at.0 == completion.0
        {
            return None;
        }
        let mut seen = BTreeSet::new();
        let mut todo = vec![at];
        let mut arrived = false;
        while let Some(p) = todo.pop() {
            if !seen.insert(p) {
                continue;
            }
            let (term, successors) = g.edges.get(&p.0)?;
            let mut visit = |next| -> Option<()> {
                if next == completion {
                    arrived = true;
                } else {
                    let s = m.steps.get(&next)?;
                    if s.defs.contains(&l) || s.parts.iter().any(|(v, _, _)| *v == l) {
                        return None;
                    }
                    todo.push(next);
                }
                Some(())
            };
            if *term == p {
                for &next in successors {
                    visit(next)?;
                }
            } else {
                visit((p.0, p.1 + 1))?;
            }
        }
        if !arrived {
            return None;
        }
    }
    Some(())
}

// A segment approaching the join can start at the Goto after a
// store or on a call's normal continuation. Walk back only over
// unambiguous, straight-line edges and require the actual producer.
// A common definition preceding a split is not an arm's value.
pub(super) fn producer(g: &Graph<'_>, start: Cut, l: u32) -> Option<Loc> {
    let m = &g.b.mir;
    if start.phase == Phase::AfterNormal && start.via.is_none() {
        return Some(start.at);
    }
    if start.phase != Phase::Before {
        return None;
    }
    let mut pos = start.at;
    let mut seen = BTreeSet::new();
    while seen.insert(pos) {
        // An OnEdge observation names its own predecessor. In
        // `if p { f() } else { g() }` both calls can return directly
        // to the same block. The common block by itself proves neither.
        let at = if let Some(via) = start.via.filter(|_| pos == start.at) {
            let (term, succ) = g.edges.get(&via.0)?;
            if *term != via || succ.as_slice() != [pos] {
                return None;
            }
            via
        } else if pos.1 > 0 {
            (pos.0, pos.1 - 1)
        } else {
            let mut incoming = g
                .edges
                .values()
                .filter(|(_, targets)| targets.contains(&pos));
            let (term, succ) = incoming.next()?;
            if succ.as_slice() != [pos] || incoming.next().is_some() {
                return None;
            }
            *term
        };
        let s = m.steps.get(&at)?;
        if s.defs.contains(&l) || s.parts.iter().any(|(v, _, _)| *v == l) {
            return Some(at);
        }
        pos = at;
    }
    None
}
