//! Transfer checks use the compiler CFG and the displayed qualifier.
//! The renderer's partition and audit never supply possible origins.
use super::*;
use fam2b::{Flow, Origins, Query};

pub(super) fn judge(
    g: &Graph<'_>,
    c: &Claim,
    obs: &[Obs],
    r: &surface::Record,
    slot: &str,
) -> Verdict {
    let verdict = judge_flow(g, c, obs, r, slot);
    if matches!(verdict, Verdict::Pass(_)) && c.template != "flow.access" {
        let t = r.text.trim_end_matches('.');
        let Some(mut q) = Query::new(c) else {
            return Verdict::Skip("unsupported place");
        };
        q.guard = g.b.mir.guards.contains(&q.root);
        q.alternative = t.ends_with(" on one pattern alternative");
        q.result_payload = t.starts_with("The Ok payload of ");
        // The same range can have a move to an anonymous temporary
        // and a second claim for the reborrow. Re-prove the latter,
        // including both printed names, before accepting the former.
        if matches!(
            q.flow,
            Flow::Moved {
                to: None,
                callee: None,
                ..
            }
        ) && q.source == "_"
            && t.starts_with("Rust moves ")
            && obs.iter().all(|o| {
                g.b.mir.steps[&o.start.at]
                    .dest
                    .as_ref()
                    .is_some_and(|d| d.1 == "_" && !g.b.mir.bindings.contains_key(&d.0))
            })
            && r.claims.iter().any(|other| {
                let Some(stored) = Query::new(other) else {
                    return false;
                };
                if other.body != c.body
                    || stored.root != q.root
                    || !matches!(stored.flow, Flow::StoredInto { reborrow: true, .. })
                {
                    return false;
                }
                let Some(points) = witness::parse(&other.witness) else {
                    return false;
                };
                matches!(judge_flow(g, other, &points, r, slot), Verdict::Pass(_))
                    && transfer_words::complete(g, &stored, &points, t).is_some()
            })
        {
            return verdict;
        }
        if transfer_words::complete(g, &q, obs, t).is_none() {
            return Verdict::Skip("unproved transfer relation");
        }
    }
    verdict
}

fn judge_flow(g: &Graph<'_>, c: &Claim, obs: &[Obs], r: &surface::Record, slot: &str) -> Verdict {
    use Verdict::*;
    let Some(mut query) = Query::new(c) else {
        return Skip("unsupported place");
    };
    let m = &g.b.mir;
    let t = if c.template == "flow.access" {
        // Re-prove the exact antecedent below with the ordinary
        // PassedByRef walk. Check the permission against the actual
        // argument type and its compiler-derived origin as well.
        let Some(sentence) = permission(g, c, obs, r, slot, &query) else {
            return Skip("unproved call permission");
        };
        sentence
    } else {
        r.text.trim_end_matches('.')
    };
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
    if c.template == "flow.passed"
        && r.qualifier.is_empty()
        && t.contains(" for formatting through an implicit shared reference")
    {
        if let Flow::PassedByRef {
            mutable: false,
            callee,
            arg: Some(0),
        } = query.flow
        {
            if matches!(obs,[o] if o.start.at == callee && o.start.via.is_none())
                && c.marks == [format!("Operand({})",fmt(callee))]
            {
                if let Some((_,proof)) = binding::format_argument(g, callee, query.root, slot, t, true) {
                    return Pass(proof);
                }
            }
        }
    }
    let staged_call =
        matches!(query.flow, Flow::Called { .. }) && t.contains("An early exit skips the call");
    query.alternative = staged_call
        || t.ends_with(" on one branch")
        || t.ends_with(" on one pattern alternative")
        || t.contains("when that reference comes from ")
        || t.starts_with("The pattern binding ") && t.contains(" would copy ");
    query.conversion = t.ends_with(" is moved into the call to `into_iter` for the `for` loop");
    query.guard = t == format!("The borrowed value is modified through *{slot}") && m.guards.contains(&query.root);
    // Check only literal template variants, not conditional alternatives,
    // call permissions, or transfers already qualified as a component.
    // These titles describe an intermediate component, a closure
    // environment, or a conditional receipt. They do not assert that the
    // named value is the entire, unconditional argument or result.
    if t.contains(" into the closure ")
        || t.contains(" into the indexing ")
        || t.contains(", if ")
        || !t.contains(" on one pattern alternative") && t.contains(" is moved to a ")
            && !(t.ends_with(" is moved to a tuple")
                && matches!(query.flow, Flow::StoredInto { copy:false, reborrow:false, .. })
                && query.source == "_" && obs.iter().all(|o| m.steps[&o.start.at].tuple))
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
    query.result_payload = t.starts_with("The Ok payload of ");
    query.indexed_label = t.contains("[_] is modified through");
    query.alternate_store =
        obs.len() > 1 && (t.contains(" gets the block's value: ") || t.contains(" gets the loop's value: "));
    let payload_reborrow = t.starts_with(&format!("Rust moves {slot} into a temporary and stores a fresh mutable reborrow in "))
        && t.ends_with(". The data it points to stays in place");
    // Keep the ordinary reachability and reaching-definition walk.
    // A numeric downcast alone does not identify a standard variant.
    let option_source = query.source == "_#1.0" && m.options.contains(&query.root)
        && matches!(query.flow, Flow::Moved { to: Some(_), callee: None, .. }
            | Flow::Copied { to: Some(_), callee: None, .. });
    if t.contains(" payload of ") && !option_source && !query.result_payload && !payload_reborrow && !matches!(query.flow, Flow::StoredInto { .. })
        || t.contains(" to field ")
        || t.starts_with("Move from field ")
        || t.starts_with("Copy from field ")
    {
        return Skip("component wording");
    }
    if let Flow::Copied { to: Some(dest), .. } = query.flow {
        if t.starts_with("The pattern binding ") {
            let expected = missed_copies(g, query.root, dest, obs);
            let actual = t.split_once(". Neither ").map(|(_, tail)| format!("Neither {tail}"));
            if expected != actual {
                return Fail(format!("constant pattern outcomes disagree: {expected:?}"));
            }
        }
    }
    if let Flow::Derived { relation: fam2b::Relation::Through, .. } = query.flow {
        if let Some((_, target)) = t.split_once(" moves into ") {
            if obs.is_empty() || obs.iter().any(|o| slice_destination(m, &m.steps[&o.start.at]).as_deref() != Some(target)) {
                return Fail(format!("no matching write to {target}"));
            }
        }
    }
    let literal = match &query.flow {
        Flow::Derived {relation,..} => match relation {
            fam2b::Relation::Reborrow(mutable)=>t.starts_with(&format!("{slot} receives a {} reborrow through the reference returned by ", if *mutable {"mutable"}else{"shared"})),
            fam2b::Relation::Through=>t.starts_with("When this operand is evaluated, the value returned by ") && (t.contains(" is moved into the place assigned through the temporary reference returned by ") || t.contains(" moves into ")),
            fam2b::Relation::Wrapped=>t.contains(", Some containing the value returned by ") || t.ends_with("is moved out as part of the closure's return value"),
            fam2b::Relation::Success=>t.contains("the success value of `?` applied to the result of ") || t.starts_with("If the `?` succeeds, the output of applying `?` to ") && t.ends_with(" is moved into the return value for the caller"),
            fam2b::Relation::ShortCircuit(v)=>t.contains(&format!(", {v} if the expression short-circuits, otherwise the value returned by ")),
        },
        Flow::ClosureInit{..}=>t.contains("The binding is empty on the path that skips its initialization"),
        Flow::Prepared{mutable,..}=>{
            let kind=if *mutable {"mutable"}else{"shared"};
            t.starts_with(&format!("A {kind} reference derived from {slot} goes into the argument passed to ")) ||
                t.starts_with(&format!("The arm borrowing {slot} would pass a {kind} reference to "))
        },
        Flow::Replaced{..}=>t==format!("{slot} is moved into a temporary for the call. Assigning a new closure to {slot} in the argument makes {slot} usable again. The call consumes the original closure"),
        Flow::PassedByRef { mutable, callee, arg } => {
            let Some(name) = m
                .steps
                .get(callee)
                .and_then(|s| s.operation.strip_prefix("call:"))
                .and_then(|s| s.rsplit("::").next())
            else {
                return Skip("indirect callee");
            };
            let kind = if *mutable { "mutable" } else { "shared" };
            let call=&m.steps[callee];
            let receiver = *arg == Some(0) && call.method && call.inputs.first().is_some_and(|op| {
                op.index == 0 && op.ty == if *mutable { "mut" } else { "shared" }
                    && m.steps.range((callee.0,0)..*callee).rev().map(|(_,s)|s)
                        .find(|s|s.defs.contains(&op.local)).is_some_and(|s|s.operation=="ref" && s.inputs.iter().any(|i|i.local==query.root && i.path=="_"))
            });
            let format_arg = !mutable && *arg==Some(0) && direct_format(m,*callee,query.root)==Some(())
                && call.operation.starts_with("call:core::fmt::rt::Argument::")
                && call.format_macro.as_ref().is_some_and(|mac| {
                    let base=format!("{mac}! borrows {slot} for formatting through an implicit shared reference");
                    t==base || t==format!("{base}, so {slot} isn't moved")
                });
            let through = *arg == Some(0) && matches!(obs, [o] if o.start.at == *callee)
                && borrowing::receiver(g, *callee, query.root, *mutable, slot, t).is_some();
            through || format_arg || receiver && t == format!("{slot} is passed to {name} by {kind} reference (as self, implicitly borrowed)")
                || t == format!("{slot} is passed to {name} by {kind} reference")
                || !mutable && t==format!("{slot} is passed to {name} by shared reference. {name} may read it")
        }
        Flow::ReturnedRef { .. } => {
            t.starts_with(&format!("{slot} passes its reference to the caller"))
                && t.contains("continues in the returned value")
        }
        Flow::IteratorInput { .. } => query.conversion || t.contains(" is moved into the `for` loop's iterator"),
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
                || t.starts_with("Part of ") && (t.contains(" is moved to ") || t.ends_with(" is moved out to build an argument"))
                || t.contains(" is part of ") && t.ends_with(" is moved with it")
                || payload_reborrow
                || t.contains("A move out of this binding can be followed by a move back into it")
                || t.contains(" is moved to ") && t.contains(", as part of ")
        }
        Flow::Copied { .. } => {
            t.starts_with("Copy from ")
                || t.ends_with(" value is copied")
                || t==format!("A value reached through {slot} is copied")
                || t.starts_with("The pattern binding ") && t.contains(" would copy ")
                || t.contains(" is copied to ") && t.contains(", as part of ")
        }
        Flow::StoredInto {reborrow:true,..}=> payload_reborrow,
        Flow::StoredInto { .. } => {
            t.contains(" is moved to ") || t.starts_with("Move from ") || t.starts_with("Copy from ")
        }
        Flow::WrittenThrough { .. } => {
            t.contains(" is modified through ")
                || t.contains(" is assigned a new value through ")
                || t.contains(" is replaced through ")
        }
        Flow::Called { .. } => t == format!("{slot} is called here")
            || t==format!("{slot} moves before the arguments are evaluated. An early exit skips the call. Otherwise the call consumes the closure. You can't use the moved closure again"),
    };
    if !literal {
        return Skip("different transfer wording");
    }
    if matches!(query.flow, Flow::PassedByRef { .. } | Flow::Captured { .. })
        && m.names.get(&query.root).map(String::as_str) != Some(slot)
    {
        return Skip("projected reference slot");
    }
    if matches!(query.flow, Flow::Moved { .. }) && t.contains(" is part of ") && t.ends_with(" is moved with it") {
        let value = if t.starts_with("On the If path: ") {
            1
        } else if t.starts_with("On the Else path: ") {
            0
        } else {
            return Skip("unknown arm");
        };
        for o in obs {
            if !g.switches.values().any(|s| {
                s.boolean
                    && s.value.is_none()
                    && s.target(value) == Some(o.start.at.0)
                    && s.target(1 - value) != s.target(value)
            }) {
                return Fail(format!("no matching branch for {}", fmt(o.start.at)));
            }
        }
    }
    if let Flow::Derived {
        producer,
        relation: fam2b::Relation::ShortCircuit(value),
        ..
    } = query.flow
    {
        if !obs.iter().any(|o| Some(o.start.at) == producer)
            || !obs.iter().any(|o| m.steps[&o.start.at].value == Some(value as u128))
        {
            return Fail("missing short-circuit or call store".into());
        }
    }
    if t.ends_with(" is moved out to build an argument") {
        for o in obs {
            let read = &m.steps[&o.start.at];
            let Some((tmp, _, _)) = read.dest.as_ref() else {
                return Fail(read.stmt.clone());
            };
            if !m.steps.values().any(|s| {
                matches!(s.operation.as_str(), "array" | "aggregate")
                    && s.inputs
                        .iter()
                        .any(|i| i.mode == "move" && i.local == *tmp && i.path == "_")
            }) {
                return Fail(format!("no aggregate consumes {}", read.stmt));
            }
        }
    }
    if let Flow::Prepared { call, mutable } = query.flow {
        let [o] = obs else { return Skip("ambiguous borrow") };
        return prepared_argument(g, o.start.at, call, query.root, mutable, t);
    }
    if staged_call {
        let Flow::Called { callee } = query.flow else {
            unreachable!()
        };
        let Some(s) = m.steps.get(&callee) else {
            return Skip("unknown call");
        };
        if !s.operation.ends_with("::FnOnce::call_once")
            || !s.inputs.first().is_some_and(|arg| {
                arg.mode == "move"
                    && obs.iter().any(|o| {
                        let read = &m.steps[&o.start.at];
                        read.operation == "use"
                            && read.dest.as_ref().is_some_and(|d| d.0 == arg.local && d.1 == "_")
                            && read
                                .inputs
                                .iter()
                                .any(|i| i.mode == "move" && i.local == query.root && i.path == "_")
                    })
            })
        {
            return Fail(format!("receiver was not staged for {}", s.stmt));
        }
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
    // A statement limited to one alternative must have an actual
    // supporting installation and a different installation. A condition
    // that holds everywhere is not an explanation for a split.
    let mut other = None;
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
                            // A source local introduced on only one arm
                            // makes no assertion about the sibling arm.
                            Err("source not evaluated")
                                if matches!(query.flow, Flow::StoredInto { reborrow: true, .. }) => {}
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
                && matches!(query.flow, Flow::Returned { .. } | Flow::Derived { .. });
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
                    if ok {
                        good.get_or_insert(proof);
                    } else if query.alternative {
                        other.get_or_insert(proof);
                    } else {
                        return Fail(proof);
                    }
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
        if matches!(query.flow, Flow::ClosureInit { .. }) {
            let mut seen = BTreeSet::new();
            let mut work = vec![0];
            let mut bypass = false;
            while let Some(bb) = work.pop() {
                if !seen.insert(bb) {
                    continue;
                }
                let Some((end, edges)) = g.edges.get(&bb) else { continue };
                if m.steps
                    .range((bb, 0)..=*end)
                    .any(|(_, s)| s.dest.as_ref().is_some_and(|d| d.0 == query.root))
                {
                    continue;
                }
                bypass |= m.steps[end].flag == "return";
                work.extend(edges.iter().map(|x| x.0));
            }
            if !bypass
                || m.steps
                    .values()
                    .any(|s| s.inputs.iter().any(|i| i.local == query.root && i.mode == "move"))
            {
                return Fail("missing uninitialized path or move out of binding".into());
            }
        }
        if !reached {
            unknown.get_or_insert("empty asserted domain");
        }
    }
    if let Some(why) = unknown {
        Skip(why)
    } else if query.alternative {
        match (good, other) {
            (Some(yes), Some(no)) => Pass(format!("{yes} | other: {no}")),
            (Some(yes), None) => Fail(format!("no alternative to {yes}")),
            (None, Some(no)) => Fail(format!("no supporting alternative: {no}")),
            _ => Skip("no alternatives"),
        }
    } else if let Some(proof) = good {
        Pass(proof)
    } else {
        Skip("no witness")
    }
}

// Check the argument that actually reaches the call from this borrow.
// Keep the two identical borrows in vec![&one, &one] separate. Follow
// only the forwarding operations in these templates, never arbitrary calls.
fn prepared_argument(g: &Graph<'_>, issue: Loc, call: Loc, root: u32, mutable: bool, text: &str) -> Verdict {
    use Verdict::*;
    let m = &g.b.mir;
    let loan = &m.steps[&issue];
    let Some(receiver) = m.steps.get(&call) else {
        return Skip("unknown consumer");
    };
    let Some(name) = receiver
        .operation
        .strip_prefix("call:")
        .and_then(|s| s.rsplit("::").next())
    else {
        return Skip("indirect call");
    };
    let mode = if mutable { "mut" } else { "shared" };
    if loan.operation != "ref"
        || !loan
            .inputs
            .iter()
            .any(|i| i.local == root && i.path == "_" && i.mode == mode)
        || !text.contains(&format!("to {name}."))
    {
        return Fail(format!("{} -> {}", loan.stmt, receiver.stmt));
    }
    let aggregate = text.starts_with("A ");
    let mut seen = HashSet::new();
    let mut work = VecDeque::from([(issue.0, BTreeMap::<u32, bool>::new(), true, vec![])]);
    let mut proof = None;
    while let Some((bb, mut taint, first, mut path)) = work.pop_front() {
        if !seen.insert((bb, taint.clone(), first)) {
            continue;
        }
        if seen.len() > 4000 {
            return Skip("argument state budget");
        }
        path.push(bb);
        let Some((end, edges)) = g.edges.get(&bb) else {
            return Skip("unknown block");
        };
        for (&at, s) in m.steps.range((if first { issue } else { (bb, 0) })..=*end) {
            if at == call {
                let evidence = format!(
                    "{} {} via {path:?} to {} {}",
                    fmt(issue),
                    loan.stmt,
                    fmt(call),
                    receiver.stmt
                );
                if !s.inputs.iter().any(|i| {
                    taint.get(&i.local) == Some(&aggregate)
                        && if aggregate {
                            i.mode == "move" && i.ty == "value"
                        } else {
                            i.ty == mode
                        }
                }) {
                    return Fail(evidence);
                }
                proof = Some(evidence);
                break;
            }
            let Some((dst, projection, _)) = &s.dest else { continue };
            let incoming = s.inputs.iter().filter_map(|i| taint.get(&i.local).copied()).max();
            if projection == "_" {
                taint.remove(dst);
            }
            if at == issue {
                taint.insert(*dst, false);
                continue;
            }
            if let Some(nested) = incoming {
                match s.operation.as_str() {
                    "array" | "aggregate" => {
                        taint.insert(*dst, true);
                    }
                    "use"
                    | "ref"
                    | "call:std::ops::Deref::deref"
                    | "call:std::boxed::box_assume_init_into_vec_unsafe" => {
                        taint.insert(*dst, nested);
                    }
                    _ => (),
                }
            }
        }
        if *end != call {
            for &(to, _) in edges {
                work.push_back((to, taint.clone(), false, path.clone()));
            }
        }
    }
    proof.map(Pass).unwrap_or(Skip("no argument receipt"))
}

// Reconstruct the destination independently, starting at the write,
// not at the temporary's label. Require unique definitions throughout.
pub(super) fn definition(m: &Mir, local: u32) -> Option<&Step> {
    let mut defs = m.steps.values().filter(|s| s.dest.as_ref().is_some_and(|d| d.0 == local && d.1 == "_"));
    let s = defs.next()?;
    defs.next().is_none().then_some(s)
}

fn slice_destination(m: &Mir, store: &Step) -> Option<String> {
    let (dst, path, _) = store.dest.as_ref()?;
    let unwrap = definition(m, *dst)?;
    if !unwrap.operation.ends_with("::unwrap") || unwrap.inputs.first()?.ty != "option" {
        return None;
    }
    let select = definition(m, unwrap.inputs[0].local)?;
    let reborrow = definition(m, select.inputs.first()?.local)?;
    let [slice] = reborrow.inputs.as_slice() else { return None };
    let deref = definition(m, slice.local)?;
    if slice.path != "_*" || !deref.operation.ends_with("::DerefMut::deref_mut") || !deref.stmt.contains("<std::vec::Vec<") {
        return None;
    }
    let receiver = definition(m, deref.inputs.first()?.local)?;
    let name = m.names.get(&operand(receiver, "Borrow")?)?;
    let element = if select.operation.ends_with("::get_mut") {
        format!("{name}[{}]", select.literals.get(&1)?)
    } else if select.operation.ends_with("::last_mut") {
        format!("the last element of {name}")
    } else {
        return None;
    };
    if path == "_*" {
        Some(element)
    } else {
        Some(format!("the {} field of {element}", store.field_name.as_ref()?))
    }
}

// Check that both real copies require successful comparisons, and
// evaluate the discriminating tuple fields from rustc's literal operands.
pub(super) fn missed_copies(g: &Graph<'_>, root: u32, dest: u32, obs: &[Obs]) -> Option<String> {
    let m = &g.b.mir;
    let tuple = definition(m, root)?;
    let mut arms = BTreeMap::new();
    for (at, sw) in &g.switches {
        let Some((l, path)) = &m.steps[at].tested_place else { continue };
        if *l != root { continue; }
        let (outer, inner) = path.strip_prefix("_.")?.split_once('.')?;
        let part = tuple.inputs.get(outer.parse::<usize>().ok()?)?;
        let value = *definition(m, part.local)?.literals.get(&inner.parse::<usize>().ok()?)?;
        if sw.cases.len() != 2 { return None }
        let fail = *sw.cases.get("otherwise")?;
        let (label, yes) = sw.cases.iter().find(|(k,_)| *k != "otherwise")?;
        let [(copy, _)] = g.edges.get(yes)?.1.as_slice() else {return None};
        if !obs.iter().any(|o| o.start.at.0 == *copy && operand(&m.steps[&o.start.at], "Store") == Some(dest)) {
            return None;
        }
        let want = label.parse::<u128>().ok()?;
        if value == want {return None}
        arms.insert(at.0, (fail, value, want));
    }
    if arms.len() != 2 || obs.len() != 2 {return None}
    let &(next, x, want) = arms.values().find(|(next, ..)| arms.contains_key(next))?;
    let &(_, y, second) = arms.get(&next)?;
    (want == second).then_some(format!("Neither {x} nor {y} matches {want}. Nothing is copied to {}", m.names.get(&dest)?))
}

// The first call in a formatting expansion can take one local from
// a tuple of references. Require the exact field, not any input to
// the macro or any projection of the named root.
fn direct_format(m:&Mir,at:Loc,root:u32)->Option<()> {
    let definition=|before:Loc, l:u32| {
        let (&loc,s)=m.steps.range((at.0,0)..before).rev().find(|(_,s)|s.defs.contains(&l))?;
        (operand(s,"Store")==Some(l)).then_some((loc,s))
    };
    let [arg]=m.steps[&at].inputs.as_slice() else{return None};
    let (read,s)=definition(at,arg.local)?;
    let [field]=s.inputs.as_slice() else{return None};
    if arg.path!="_" || s.operation!="ref" || field.mode!="shared" {return None}
    let index=field.path.strip_prefix("_.")?.strip_suffix('*')?.parse::<usize>().ok()?;
    let (pack,tuple)=definition(read,field.local)?;
    let item=tuple.inputs.get(index)?;
    if tuple.operation!="aggregate" || item.path!="_" || item.index!=index || item.mode!="move" {return None}
    let (start,borrow)=definition(pack,item.local)?;
    let [source]=borrow.inputs.as_slice() else{return None};
    (borrow.operation=="ref" && source.mode=="shared" && source.local==root && source.path=="_"
        && !m.steps.range(start..at).any(|(_,s)|s.defs.contains(&root)
           || s.operands.iter().any(|(l,k,_)| *l==root && k=="Move"))).then_some(())
}

fn permission<'a>(
    g: &Graph<'_>,
    c: &'a Claim,
    obs: &[Obs],
    r: &surface::Record,
    slot: &str,
    query: &Query,
) -> Option<&'a str> {
    let [o] = obs else { return None };
    let Flow::PassedByRef { mutable, callee, arg } = query.flow else {
        return None;
    };
    let m = &g.b.mir;
    let root = query.root;
    if !r.qualifier.is_empty()
        || o.start.at != callee
        || o.start.via.is_some()
        || !m.bindings.contains_key(&root)
        || m.exposed.contains_key(&root)
    {
        return None;
    }
    let step = m.steps.get(&callee)?;
    let name = step.operation.strip_prefix("call:")?.rsplit("::").next()?;
    let (kind, access) = if mutable {
        ("mutable", "read or write")
    } else {
        ("shared", "read")
    };
    let first = c.subject.antecedent.as_deref()?.strip_suffix('.')?;
    if r.text == format!("{name} may {access} through it") {
        return (arg == Some(0) && borrowing::receiver(g, callee, root, mutable, slot, first).is_some())
            .then_some(first);
    }
    let main = format!("{slot} is passed to {name} by {kind} reference");
    let receiver = arg == Some(0) && step.method && first == format!("{main} (as self, implicitly borrowed)");
    if !(first == main || receiver) || r.text != format!("{name} may {access} it") {
        return None;
    }
    let subject = step.inputs.iter().any(|input| {
        input.path == "_"
            && input.ty == if mutable { "mut" } else { "shared" }
            && arg.is_none_or(|n| n == input.index)
            && m.derived.iter().any(|&(local, at)| {
                if input.local != local || at.0 != callee.0 || at >= callee {
                    return false;
                }
                let def = &m.steps[&at];
                // Receiver reservations confer the method's permission
                // at the call, not during argument evaluation.
                (def.direct_ref || receiver && mutable)
                    && def.operation == "ref"
                    && matches!(def.inputs.as_slice(), [source] if source.local == root && source.path == "_"
                        && source.mode == if mutable {"mut"} else {"shared"})
            })
    });
    subject.then_some(first)
}
