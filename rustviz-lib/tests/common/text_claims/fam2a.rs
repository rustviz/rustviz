//! Transfer checks use the compiler CFG and the displayed qualifier.
//! The renderer's partition and audit never supply possible origins.
use super::*;
use fam2b::{Flow, Origins, Query};

pub(super) fn judge(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Verdict {
    use Verdict::*;
    let Some(mut query) = Query::new(c) else {
        return Skip("unsupported place");
    };
    let m = &g.b.mir;
    let t = r.text.trim_end_matches('.');
    if !obs.iter().all(|o| g.valid(o) && o.start.phase == Phase::At) {
        return Skip("unidentified instruction");
    }
    if (r.qualifier.is_empty() && c.stated.force != "Universal")
        || (!r.qualifier.is_empty() && c.stated.force != "Conditional")
    {
        return Fail("wrong transfer force".into());
    }
    let Some(scope) = g.scope(&r.qualifier, false) else {
        return Skip("unsupported qualifier");
    };
    if !scope.tests.is_empty() || !scope.inputs.is_empty() {
        return Skip("conditional transfer");
    }
    if !slot.is_empty() && !t.contains(slot) {
        return Skip("unstated endpoint");
    }
    // Check only literal template variants, not conditional alternatives,
    // call permissions, or transfers already qualified as a component.
    // These titles describe an intermediate component, a closure
    // environment, or a conditional receipt. They do not assert that the
    // named value is the entire, unconditional argument or result.
    if t.contains(" into the closure ")
        || t.contains(" into the indexing ")
        || t.contains(", if ")
        || t.contains(" is moved to a ")
        || t.contains(" is moved to an ")
        || t.contains(" with ") && t.contains(" is moved to ")
    {
        return Skip("indirect or qualified wording");
    }
    if matches!(query.flow, Flow::Copied { .. } | Flow::Moved { .. }) && t.starts_with("Copy from ") && t.contains('[')
    {
        return Skip("index expression");
    }
    query.temporary = t.starts_with("When this operand is evaluated, the value returned by ");
    query.indexed_label = t.contains("[_] is modified through");
    query.alternate_store =
        obs.len() > 1 && (t.contains(" gets the block's value: ") || t.contains(" gets the loop's value: "));
    if t.contains(" payload of ") && !matches!(query.flow, Flow::StoredInto { .. })
        || t.contains(" to field ")
        || t.starts_with("Move from field ")
        || t.starts_with("Copy from field ")
    {
        return Skip("component wording");
    }
    let literal = match &query.flow {
        Flow::PassedByRef { mutable, callee, .. } => {
            let Some(name) = m
                .steps
                .get(callee)
                .and_then(|s| s.operation.strip_prefix("call:"))
                .and_then(|s| s.rsplit("::").next())
            else {
                return Skip("indirect callee");
            };
            let kind = if *mutable { "mutable" } else { "shared" };
            t == format!("{slot} is passed to {name} by {kind} reference")
        }
        Flow::ReturnedRef { .. } => {
            t.starts_with(&format!("{slot} passes its reference to the caller"))
                && t.contains("continues in the returned value")
        }
        Flow::IteratorInput { .. } => t.contains(" is moved into the `for` loop's iterator"),
        Flow::Captured { mutable, .. } => t.contains(&format!(
            "captures {slot} by {} reference",
            if *mutable { "mutable" } else { "shared" }
        )),
        Flow::Returned { .. } => {
            t.starts_with("Move from ")
                || t.starts_with("Copy from ")
                || t.contains(" receives the value ") && t.ends_with(" returns")
                || t.starts_with("When this operand is evaluated, the value returned by ")
                || (t.contains(" gets the block's value: ") || t.contains(" gets the loop's value: "))
                    && t.contains(", the value returned by ")
                || t.ends_with("as the closure's return value")
        }
        Flow::Moved { .. } => {
            t.starts_with("Move from ")
                || t.starts_with("Part of ") && t.contains(" is moved to ")
                || t.contains(" is moved to ") && t.contains(", as part of ")
        }
        Flow::Copied { .. } => {
            t.starts_with("Copy from ")
                || t.ends_with(" value is copied")
                || t.contains(" is copied to ") && t.contains(", as part of ")
        }
        Flow::StoredInto { .. } => {
            t.contains(" is moved to ") || t.starts_with("Move from ") || t.starts_with("Copy from ")
        }
        Flow::WrittenThrough { .. } => {
            t.contains(" is modified through ")
                || t.contains(" is assigned a new value through ")
                || t.contains(" is replaced through ")
        }
        Flow::Called { .. } => t == format!("{slot} is called here"),
    };
    if !literal {
        return Skip("different transfer wording");
    }
    if matches!(query.flow, Flow::PassedByRef { .. } | Flow::Captured { .. })
        && m.names.get(&query.root).map(String::as_str) != Some(slot)
    {
        return Skip("projected reference slot");
    }
    // Unrelated assignments to the same destination are not alternatives
    // of a single pattern installation. Require projected reads of the
    // same aggregate for a union of staged assignments.
    if obs.len() > 1
        && matches!(
            query.flow,
            Flow::Moved { .. } | Flow::Copied { .. } | Flow::StoredInto { .. }
        )
    {
        let mut source = None;
        for o in obs {
            let [input] = m.steps[&o.start.at].inputs.as_slice() else {
                return Skip("distinct assignments");
            };
            if input.path == "_" || source.replace(input.local).is_some_and(|l| l != input.local) {
                return Skip("distinct assignments");
            }
        }
    }
    let mut good = None;
    let mut unknown = None;
    for o in obs {
        let mark = o.start.at;
        let mut seen = HashSet::new();
        let mut work = VecDeque::from([(0, Origins::default(), BTreeMap::new(), None, vec![])]);
        let mut reached = false;
        while let Some((block, mut state, choices, mut answer, mut path)) = work.pop_front() {
            if !seen.insert((block, state.clone(), choices.clone(), answer)) {
                continue;
            }
            if seen.len() > 4000 {
                unknown = Some("state budget");
                break;
            }
            let Some((end, succ)) = g.edges.get(&block) else {
                unknown = Some("unknown block");
                break;
            };
            let answer_at_entry = answer.is_some();
            path.push(block);
            for (&at, s) in m.steps.range((block, 0)..=*end) {
                if answer_at_entry {
                    break;
                }
                if mark == at {
                    // Retain the unselected prefix on a loop. No store
                    // occurs on the unwind path of a result-producing call.
                    if matches!(query.flow, Flow::Called { .. }) {
                        state.observed = true;
                        state.called = false;
                    } else {
                        match query.check(m, at, &state) {
                            Ok(v) => answer = Some(v),
                            Err(reason) => unknown = Some(reason),
                        }
                    }
                }
                query.update(&mut state, at, s);
            }
            let exit = matches!(m.steps[end].flag.as_str(), "return" | "diverges");
            let interrupt = g.panic_exits.contains(end);
            let called = matches!(query.flow, Flow::Called { .. }) && state.observed;
            // Arguments are evaluated even on unwind. A call's result
            // only exists on its normal successor.
            let awaiting_result = mark == *end
                && m.steps[end].operation.starts_with("call:")
                && matches!(query.flow, Flow::Returned { .. });
            if (exit || interrupt) && !awaiting_result {
                if let Some(ok) = answer.or_else(|| (called && exit).then_some(state.called)) {
                    reached = true;
                    let proof = format!(
                        "{} {} via {path:?}; end {} {}",
                        fmt(mark),
                        m.steps[&mark].stmt,
                        fmt(*end),
                        m.steps[end].stmt
                    );
                    if !ok {
                        return Fail(proof);
                    }
                    good.get_or_insert(proof);
                }
            }

            for &(to, _) in succ {
                let mut next = choices.clone();
                if let Some(sw) = g.switches.get(end) {
                    if let Some(l) = sw.input.filter(|l| g.stable.contains(l)) {
                        if sw.target(0) != sw.target(1) {
                            let v = sw.target(1) == Some(to);
                            if next.insert(l, v).is_some_and(|old| old != v) {
                                continue;
                            }
                        }
                    }
                }
                if answer.is_some() {
                    work.push_back((to, Origins::default(), next.clone(), answer, path.clone()));
                }
                if !answer_at_entry {
                    work.push_back((to, state.clone(), next, None, path.clone()));
                }
            }
        }
        if !reached {
            unknown.get_or_insert("empty asserted domain");
        }
    }
    if let Some(why) = unknown {
        Skip(why)
    } else if let Some(proof) = good {
        Pass(proof)
    } else {
        Skip("no witness")
    }
}
