//! The inputs and outputs of a folded mark are separate occurrences.
//! Linear effects must happen on *every* visit. A fact on a common
//! prefix need not hold for a later, arm-local operation and vice versa.
//! Keep imaginary edges for NLL/dataflow, not for witnessing a visit.
use super::*;

impl Compiler<'_, '_> {
    fn single_entry(&self, from: Location, to: Location) -> bool {
        to != START_BLOCK.start_location()
            && self.real_edge(from, to)
            && self.prev[&to]
                .iter()
                .all(|&p| p == from || !self.real_edge(p, to))
    }

    // A coroutine can be cancelled during an async drop. Rustc keeps
    // that cleanup as a third successor (neither unwind nor normal
    // return). A *normal* visit continues only via Drop::target. Keep
    // cancellation in the reachability and loan graphs.
    pub(super) fn normal_step(&self, from: Location, to: Location) -> bool {
        match self.term(from) {
            Some(TerminatorKind::Drop { target, drop: Some(cancel), .. }) =>
                target != cancel && target.start_location() == to && self.real_edge(from, to),
            _ => self.only_return(from, to),
        }
    }

    // Both directions are unique. FalseEdge's imaginary successor can
    // neither select a different visit nor cause an operation to execute.
    fn next_on_run(&self, at: Location) -> Option<Location> {
        let next = self.next.get(&at)?.iter().copied().find(|&b| self.real_edge(at, b))?;
        (self.normal_step(at, next) && self.single_entry(at, next)).then_some(next)
    }

    pub(super) fn run(&self, a: Location, z: Location) -> Option<usize> {
        let mut at = a;
        for i in 0..=self.next.len() {
            if at == z {
                return Some(i);
            }
            at = self.next_on_run(at)?;
        }
        None
    }

    /// A write can be preceded by the RHS, the receiver borrow and
    /// a destructor, then followed by the release or the next use.
    /// Stop in either direction at the first ambiguous visit.
    pub(super) fn run_through(&self, store: Location) -> BTreeMap<Location, isize> {
        let mut steps = BTreeMap::from([(store, 0)]);
        let mut at = store;
        while let Some(next) = self.next_on_run(at) {
            if steps.insert(next, steps[&at] + 1).is_some() { return BTreeMap::new(); }
            at = next;
        }
        at = store;
        while let Some(prev) = self.prev.get(&at).and_then(|ps|
            ps.iter().copied().find(|&p| self.next_on_run(p) == Some(at))) {
            if steps.insert(prev, steps[&at] - 1).is_some() { return BTreeMap::new(); }
            at = prev;
        }
        steps
    }

    // A real, uniquely selected switch leg. Both the incoming edge
    // itself and subsequent effects before any merge can be folded here.
    pub(super) fn selected(&self, r: &Request) -> Option<(Location, Location)> {
        let (a, b) = r.arm_edge.or(r.terminal_edge)?;
        if r.after_join.is_some()
            || !matches!(self.term(a), Some(TerminatorKind::SwitchInt { .. }))
            || !self.single_entry(a, b)
            || self.branch(b) != Some((a, b))
        {
            return None;
        }
        let edge = Cut::OnEdge(a, b);
        if !r.folded.contains(&edge) {
            return None;
        }
        for &cut in r.folded.iter().chain(&r.anchors) {
            if cut == edge || cut == Cut::Before(a) {
                continue;
            }
            let target = origin(cut);
            if target == a || !self.normal(cut) {
                return None;
            }
            self.run(b, target)?;
        }
        Some((a, b))
    }

    fn normal(&self, cut: Cut) -> bool {
        let at = origin(cut);
        self.reachable.contains(&at)
            && match cut {
                Cut::OnEdge(a, b) => self.real_edge(a, b) && self.only_return(a, b),
                Cut::AfterNormal(x) if matches!(self.term(x), Some(TerminatorKind::Drop { .. })) =>
                    self.next[&x].iter().any(|&z| self.normal_step(x, z)),
                Cut::AfterNormal(x) => {
                    self.next[&x]
                        .iter()
                        .filter(|&&z| self.real_edge(x, z))
                        .count()
                        == 1
                }
                _ => true,
            }
    }

    // Every real way of reaching the later anchor passes the proposed
    // occurrence during this visit. Stop before a back edge: even a
    // dominating statement may belong to an earlier loop iteration.
    pub(super) fn prefix(&self, at: Location, other: Location) -> bool {
        self.prefix_from(other, |p| p == at)
    }

    // The same proof can stop at one precise occurrence on each
    // incoming leg. Still visit every real edge and reject cycles.
    pub(super) fn prefix_from(&self, other: Location, stops: impl Fn(Location) -> bool) -> bool {
        let mut pending = vec![(other, false)];
        let mut done = BTreeSet::new();
        let mut active = BTreeSet::new();
        while let Some((p, leaving)) = pending.pop() {
            if stops(p) || done.contains(&p) {
                continue;
            }
            if leaving {
                done.insert(p);
                active.remove(&p);
                continue;
            }
            if !active.insert(p)
                || p == START_BLOCK.start_location()
                || done.len() + active.len() > 4096
            {
                return false;
            }
            pending.push((p, true));
            let Some(preds) = self.prev.get(&p) else {
                return false;
            };
            let n = pending.len();
            for &pred in preds {
                if self.real_edge(pred, p) {
                    pending.push((pred, false))
                }
            }
            if pending.len() == n {
                return false;
            }
        }
        true
    }

    pub(super) fn diverging(&self, at: Location, to: Location) -> bool {
        matches!(self.term(at),Some(TerminatorKind::Call {
            target:None, unwind:UnwindAction::Cleanup(bb), ..
        }) if bb.start_location()==to && self.mir[*bb].is_cleanup)
    }

    // This union covers the comparison's only normal end and the
    // assertion reporter's unwind. It is not a choice of two source
    // paths. Keep both region cuts in the proof.
    pub(super) fn assertion_end(&self, w: &MarkWitness) -> Option<&'static str> {
        let MarkWitness::Union(exits) = w else { return None };
        let &[MarkWitness::Edge(test, success), MarkWitness::Edge(call, cleanup)] =
            exits.as_slice() else { return None };
        let Cue::AssertSuccess { mac, failure } = self.assertion_success(test, success)?
            else { return None };
        (failure == format!("{call:?}") && self.diverging(call, cleanup)).then_some(mac)
    }

    // A single branch-specific cut cannot stand for the whole dot.
    // It can constrain an earlier occurrence if the split itself has
    // an input on the dot, or a complete set of exits is accounted for.
    fn anchored(&self, r: &Request, cut: Cut) -> bool {
        if self.normal(cut) {
            return true;
        }
        let Cut::OnEdge(a, b) = cut else { return false };
        self.reachable.contains(&a)
            && (self.diverging(a, b)
                || (self.real_edge(a, b)
                    && matches!(self.term(a), Some(TerminatorKind::SwitchInt { .. }))
                    && (r.anchors.contains(&Cut::Before(a))
                        || r.folded
                            .iter()
                            .any(|cut| matches!(cut,Cut::OnEdge(_,z) if *z==a))
                        || self.next[&a].iter().all(|&z| {
                            r.folded.iter().any(|&edge| {
                                matches!(edge,Cut::OnEdge(e,_) if self.run(z,e).is_some())
                                    || edge == Cut::OnEdge(a, z)
                            })
                        }))))
    }

    // Recover a common prefix independently of any later folded visit.
    // In particular, an end specific to one outcome cannot use this
    // argument: a switch edge is not itself a guaranteed occurrence.
    pub(super) fn ordered(&self, r: &Request, at: Location) -> Option<usize> {
        let selected = self.selected(r);
        let mut rank = usize::from(r.after_join.is_some());
        let here = match r.domain.witness {
            MarkWitness::Point(c) => c,
            MarkWitness::Edge(a, b) => Cut::OnEdge(a, b),
            _ => return None,
        };
        if let Some((a, b)) = selected {
            if here == Cut::OnEdge(a, b) {
                return matches!(
                    r.question,
                    Question::Change(_, Some(_), _) | Question::Caller(..)
                )
                .then_some(0);
            }
            return self.run(b, at)?.checked_add(1);
        }
        if !self.normal(here) {
            return None;
        }
        for (i, &cut) in r.folded.iter().chain(&r.anchors).enumerate() {
            let p = origin(cut);
            if !self.anchored(r, cut) {
                return None;
            }
            if p == at {
                continue;
            }
            if self.run(p, at).is_some() {
                if !self.normal(cut) {
                    return None;
                }
                if i < r.folded.len() {
                    rank += 1
                }
            } else if self.run(at, p).is_none() {
                // A selected leg, join or exit has its own domain. Do
                // not borrow a prefix from outside that domain.
                if r.after_join.is_some()
                    || r.arm_edge.is_some()
                    || !matches!(r.question, Question::Change(..) | Question::Caller(..))
                    || !self.prefix(at, p)
                {
                    return None;
                }
            }
        }
        Some(rank)
    }

    // Two exits of the *same* issued loan on one physical mark.
    // Require a complete binary partition: on one edge the region
    // expires immediately, on the other it lasts along an exclusive
    // run up to its own boundary. No nested decisions or early merges.
    // A diverging call can have just an unwind edge in borrowck MIR.
    pub(super) fn frontier(&mut self, r: &Request) -> Option<(Fact, MarkWitness, String, usize)> {
        let MarkWitness::Edge(split, first) = r.domain.witness else {
            return None;
        };
        if r.arm_edge.is_some()
            || self.selected(r).is_some()
            || r.after_join.is_some()
            || r.ends.len() != 2
            || !matches!(self.term(split), Some(TerminatorKind::SwitchInt { .. }))
            || !self.real_edge(split, first)
        {
            return None;
        }
        let next = self.next.get(&split)?;
        if next.len() != 2 {
            return None;
        }
        let other = *next.iter().find(|&&v| v != first)?;
        let &(end, exit) = r.ends.iter().find(|&&(a, b)| (a, b) != (split, first))?;
        if end == split {
            if exit != other || first > other {
                return None;
            }
        } else {
            if !self.single_entry(split, other) {
                return None;
            }
            self.run(other, end)?;
            if !self.normal(Cut::OnEdge(end, exit)) && !self.diverging(end, exit) {
                return None;
            }
        }
        // No location outside the prefix or the two straight tails
        // can add another visit to this folded mark.
        for &cut in r.folded.iter().chain(&r.anchors) {
            if cut == Cut::OnEdge(split, first)
                || cut == Cut::OnEdge(split, other)
                || cut == Cut::OnEdge(end, exit)
            {
                continue;
            }
            if !self.normal(cut) {
                return None;
            }
            let x = origin(cut);
            if self.run(x, split).is_some() {
                continue;
            }
            if ![first, other]
                .iter()
                .any(|&z| self.single_entry(split, z) && self.run(z, x).is_some())
            {
                return None;
            }
        }
        let witness = MarkWitness::Union(vec![
            MarkWitness::Edge(split, first),
            MarkWitness::Edge(end, exit),
        ]);
        if let Question::Caller(p, slot) = &r.question {
            let (fact, evidence) = self.caller_boundary(p, *slot, &witness)?;
            return Some((fact, witness, evidence, *slot));
        }
        let Question::Change(p, Some(k), _) = &r.question else {
            return None;
        };
        let (issue, loan) = self.issued(*k)?;
        let region = self.raw.regions.get(&loan.region)?;
        if !p.contains(&loan.source.id)
            || !self.ends(issue, &loan, split, first)
            || region.contains(&loc(exit))
            || !self.live_since(issue, loan.index, loan.region, end)
        {
            return None;
        }
        let proof = format!(
            "region '?{} exits at {split:?} -> {first:?} and {end:?} -> {exit:?}",
            loan.region
        );
        Some((
            Fact::End {
                loan,
                returning: None,
                link: None,
                possible: None,
                purpose: None,
                guard_end: None,
                secondary: None,
                operand: None,
            },
            witness,
            proof,
            k.slot,
        ))
    }
}

impl Compiler<'_, '_> {
    // Observe a destructor at its own NLL cut, restricted to a
    // particular diverging call and its cleanup edge. The runtime
    // replay must confirm the same call/drop pair independently.
    pub(super) fn cleanup_visit(&self, r: &Request, at: Location) -> Option<usize> {
        let Question::Destruction {
            exit: Some(exit), ..
        } = r.question
        else {
            return None;
        };
        let TerminatorKind::Call {
            target: None,
            unwind: UnwindAction::Cleanup(first),
            ..
        } = *self.term(exit)?
        else {
            return None;
        };
        let edge = Cut::OnEdge(exit, first.start_location());
        if r.departure != Some(exit)
            || !self.reachable.contains(&exit)
            || !r.anchors.contains(&edge)
            || !r
                .anchors
                .iter()
                .all(|&x| x == Cut::Before(exit) || x == edge)
            || r.after_join.is_some()
            || r.arm_edge.is_some()
            || r.terminal_edge.is_some()
        {
            return None;
        }
        let mut cursor = first;
        let mut distances = BTreeMap::new();
        while self.mir[cursor].is_cleanup {
            let end = self.mir.terminator_loc(cursor);
            if distances.insert(end, distances.len()).is_some() {
                return None;
            }
            cursor = match self.mir[cursor].terminator().kind {
                TerminatorKind::Drop { target, .. } | TerminatorKind::Goto { target } => target,
                _ => break,
            };
        }
        if !r
            .folded
            .iter()
            .all(|cut| matches!(cut,Cut::At(x) if distances.contains_key(x)))
        {
            return None;
        }
        distances.get(&at).copied()
    }
}

impl Compiler<'_, '_> {
    // An early return can enter the same cleanup sequence as another
    // return. All real normal continuations from *this* terminal must
    // reach the proposed cut. We still use the merged initialization
    // and drop-flag facts, so no state from a sibling is assumed.
    pub(super) fn departure_visit(&self, r: &Request, at: Location) -> Option<(Location, usize)> {
        let exit = r.departure?;
        if r.after_join.is_some()
            || !self.reachable.contains(&exit)
            || !r.anchors.contains(&Cut::Before(exit))
            || matches!(r.question,Question::Destruction{exit:x,..} if x!=Some(exit))
        {
            return None;
        }
        let mut suffix = BTreeMap::new();
        let mut cursor = exit;
        while !suffix.contains_key(&cursor) && suffix.len() < 4096 {
            // The first operation can produce a return value. After
            // that only ordinary cleanup may intervene. In particular,
            // never follow a new initialization on the next loop pass.
            if cursor != exit {
                let data = &self.mir[cursor.block];
                match data.statements.get(cursor.statement_index) {
                    Some(s)
                        if matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::Nop) => {
                    }
                    None if matches!(
                        data.terminator().kind,
                        TerminatorKind::Drop { replace: false, .. }
                            | TerminatorKind::Goto { .. }
                            | TerminatorKind::Return
                    ) => {}
                    _ => break,
                }
            }
            suffix.insert(cursor, suffix.len() as isize);
            let Some(next) = self
                .next
                .get(&cursor)?
                .iter()
                .copied()
                .find(|&n| self.real_edge(cursor, n))
            else {
                break;
            };
            if !self.only_return(cursor, next) {
                break;
            }
            cursor = next;
        }
        let offset = |x| {
            suffix
                .get(&x)
                .copied()
                .or_else(|| self.run(x, exit).map(|d| -(d as isize)))
        };
        if matches!(r.question, Question::Destruction { .. }) && !suffix.contains_key(&at) {
            return None;
        }
        let here = offset(at)?;
        let mut order = 0;
        for (i, &cut) in r.folded.iter().chain(&r.anchors).enumerate() {
            if !self.normal(cut) {
                return None;
            }
            let position = offset(origin(cut))?;
            if position < here && i < r.folded.len() {
                order += 1
            }
        }
        Some((exit, order))
    }
}

impl Compiler<'_, '_> {
    // Several alternative operands can be folded onto one replacement
    // mark. Only the common suffix belongs unconditionally to that
    // mark. Require all earlier fragments to lead there, no intervening
    // branch, and one of them on *every* real incoming route.
    pub(super) fn common_suffix(&self, r: &Request, at: Location) -> Option<usize> {
        if r.departure.is_some()
            || r.arm_edge.is_some()
            || r.terminal_edge.is_some()
            || r.after_join.is_some()
        {
            return None;
        }
        // An or-pattern can initialize a holder from different
        // operands, then borrow that holder and release the loan in a
        // common continuation. Only take the *observed* issue or end.
        let cut = match r.domain.witness {
            MarkWitness::Point(Cut::At(x)) => Cut::At(x),
            MarkWitness::Edge(a, b) => Cut::OnEdge(a, b),
            _ => return None,
        };
        if !r.folded.contains(&cut) {
            return None;
        }
        match &r.question {
            Question::Change(_, Some(_), _) | Question::Caller(..) => {}
            Question::Destruction { exit: None, .. } if matches!(cut, Cut::At(_)) => {}
            Question::Change(p, None, None)
                if self
                    .assignment(at)
                    .is_some_and(|(dest, _)| PlaceId::new(self.tcx, *dest) == *p) => {}
            _ => return None,
        }
        let mut incoming = BTreeSet::new();
        let mut covered = BTreeSet::from([at]);
        let mut rank = 0;
        for (i, &cut) in r.folded.iter().chain(&r.anchors).enumerate() {
            if !self.normal(cut) {
                return None;
            }
            let p = origin(cut);
            if p == at || self.run(at, p).is_some() {
                continue;
            }
            if i < r.folded.len() {
                rank += 1
            }
            if self.run(p, at).is_some() {
                continue;
            }
            if !incoming.insert(p) {
                continue;
            }
            let mut cursor = p;
            let mut seen = BTreeSet::new();
            while cursor != at {
                if seen.len() >= 1024 || !seen.insert(cursor) {
                    return None;
                }
                covered.insert(cursor);
                let next = self
                    .next
                    .get(&cursor)?
                    .iter()
                    .copied()
                    .find(|&n| self.real_edge(cursor, n))?;
                if next == START_BLOCK.start_location() || !self.only_return(cursor, next) {
                    return None;
                }
                cursor = next;
            }
        }
        if incoming.len() < 2 {
            return None;
        }
        // Each frontier has a unique suffix ending here, so their
        // union is acyclic. Crossing outside that union fails closed.
        let mut pending = vec![at];
        let mut done = BTreeSet::new();
        while let Some(p) = pending.pop() {
            if incoming.contains(&p) || !done.insert(p) {
                continue;
            }
            if done.len() > 4096 || p == START_BLOCK.start_location() || !covered.contains(&p) {
                return None;
            }
            let len = pending.len();
            pending.extend(
                self.prev
                    .get(&p)?
                    .iter()
                    .copied()
                    .filter(|&q| self.real_edge(q, p)),
            );
            if pending.len() == len {
                return None;
            }
        }
        Some(rank)
    }
}

// An arm-independent two-phase borrow has a different BorrowIndex
// on each leg. Preserve both indices, both normal returns and the
// order within each leg. No single-arm event can use this argument.
struct MethodVisit<'a> {
    start: &'a Request,
    end: &'a Request,
    split: Location,
    entry: Location,
    loan: Loan,
    method: ReceiverUse,
}

impl Compiler<'_, '_> {
    fn method_visit<'a>(&self, requests: &[&'a Request], at: Location) -> Option<MethodVisit<'a>> {
        let start = *requests
            .iter()
            .find(|r| r.domain.witness == MarkWitness::Point(Cut::At(at)))?;
        let Question::Change(p, Some(k), None) = &start.question else {
            return None;
        };
        let (issue, loan) = self.issued(*k)?;
        if issue != at
            || loan.index != Some(k.slot)
            || loan.receiver.is_some()
            || loan.kind != LoanKind::Mutable
            || *p != loan.source.id
        {
            return None;
        }
        let (_, data) = self.bwf.borrow_set.location_map().get_index(k.slot)?;
        let TwoPhaseActivation::ActivatedAt(call) = data.activation_location() else {
            return None;
        };
        let method = self.activation_method(at, call)?;
        let TerminatorKind::Call {
            target: Some(bb), ..
        } = self.term(call)?
        else {
            return None;
        };
        let after = bb.start_location();
        let end=*requests.iter().find(|r|r.domain.witness==MarkWitness::Edge(call,after) &&
            matches!(&r.question,Question::Change(q,Some(l),None) if p==q && l.slot==k.slot && l.issue==Some(at)))?;
        let (split, entry) = self.branch(at)?;
        if !self.single_entry(split, entry)
            || !self.ends(at, &loan, call, after)
            || !self.normal(Cut::OnEdge(call, after))
        {
            return None;
        }
        self.run(entry, at)?;
        self.run(at, call)?;
        Some(MethodVisit {
            start,
            end,
            split,
            entry,
            loan,
            method,
        })
    }

    pub(super) fn paired_calls(&self, requests: &[Request], out: &mut Vec<Proven>) {
        let mut used = BTreeSet::new();
        let mut occupied = BTreeSet::new();
        for p in out.iter() {
            occupied.insert(p.node);
            if let Fact::Borrow { loan, .. }
            | Fact::Reserve { loan, .. }
            | Fact::End { loan, .. }
            | Fact::Activate { loan, .. } = &p.fact
            {
                used.extend(loan.index)
            }
        }
        for group in requests.chunk_by(|a, b| a.node == b.node) {
            let r = &group[0];
            if r.folded.len() != 4
                || r.arm_edge.is_some()
                || r.after_join.is_some()
                || r.terminal_edge.is_some()
                || r.departure.is_some()
                || occupied.contains(&r.node)
                || !matches!(r.domain.mark, MarkRef::DotEffect(_) | MarkRef::Operand(_))
            {
                continue;
            }
            let cuts = r
                .folded
                .iter()
                .chain(&r.anchors)
                .copied()
                .collect::<Vec<_>>();
            if !cuts.iter().all(|&c| self.normal(c)) {
                continue;
            }
            let mut starts = vec![];
            for &cut in &r.folded {
                if let Cut::At(at) = cut {
                    starts.push(at);
                }
            }
            let [a, b] = starts[..] else { continue };
            let candidates = group
                .iter()
                .filter(|q| {
                    q.domain.window == Window::At
                        && q.domain.view == View::Borrowck
                        && q.folded == r.folded
                        && q.anchors == r.anchors
                })
                .collect::<Vec<_>>();
            let (Some(x), Some(y)) = (
                self.method_visit(&candidates, a),
                self.method_visit(&candidates, b),
            ) else {
                continue;
            };
            if x.split != y.split
                || x.entry == y.entry
                || self.next[&x.split].len() != 2
                || x.loan.source != y.loan.source
                || x.loan.index == y.loan.index
                || [x.loan.index, y.loan.index]
                    .into_iter()
                    .flatten()
                    .any(|k| used.contains(&k))
                || !cuts.iter().all(|&cut| {
                    self.run(x.entry, origin(cut)).is_some()
                        || self.run(y.entry, origin(cut)).is_some()
                })
            {
                continue;
            }
            let pair = BothArms {
                split: x.split,
                second: y.loan.clone(),
                first_method: x.method.clone(),
                second_method: y.method.clone(),
            };
            for (stage, l, r, fact) in [
                (
                    1,
                    x.start,
                    y.start,
                    Fact::Reserve {
                        loan: x.loan.clone(),
                        slice_coercion: false,
                        aggregate: None,
                    },
                ),
                (
                    2,
                    x.end,
                    y.end,
                    Fact::Activate {
                        site: ActivationSite::Call,
                        loan: x.loan.clone(),
                        method: None,
                    },
                ),
                (
                    3,
                    x.end,
                    y.end,
                    Fact::End {
                        loan: x.loan.clone(),
                        returning: None,
                        link: None,
                        possible: None,
                        purpose: None,
                        guard_end: None,
                        secondary: None,
                        operand: None,
                    },
                ),
            ] {
                let mut domain = l.domain.clone();
                domain.witness = MarkWitness::Union(vec![domain.witness, r.domain.witness.clone()]);
                out.push(Proven {
                    execution:Default::default(),
                    node: l.node,
                    domain,
                    order: (stage, 0, 0),
                    route: vec![],
                    arm: None,
                    departure: None,
                    expansion: None,
                    capture: None,
                    cue: None,
                    last_read: None,
                    contrast: None,
                    both: Some(pair.clone()),
                    approach: None,
                    context: cuts.clone(),
                    fact,
                    evidence: format!(
                        "two-phase receivers at {:?}: {:?} {:?} and {:?} {:?}",
                        x.split, x.entry, x.loan, y.entry, y.loan
                    ),
                })
            }
            used.extend([x.loan.index, y.loan.index].into_iter().flatten());
        }
    }
}

impl Compiler<'_, '_> {
    // A guard can start before a test and finish on a drawn leg.
    // Require a unique painted leg, an actual effect past the test,
    // and a single chain of witnesses on each side. In particular,
    // no effect or sample may belong to a different leg or a join.
    // Prefix operations keep their *own* incoming qualifier.
    pub(super) fn approach(
        &self,
        r: &Request,
        at: Location,
    ) -> Option<(usize, Location, Location)> {
        let (split, entry) = r.arm_edge?;
        if r.after_join.is_some()
            || r.departure.is_some()
            || r.terminal_edge.is_some()
            || !self.single_entry(split, entry)
            || self.branch(entry) != Some((split, entry))
            || !matches!(r.question, Question::Change(..) | Question::Caller(..))
        {
            return None;
        }
        // The position is a signed distance along this exact leg.
        // Do not admit a switch edge here. Its arrival has a separate
        // proof in selected().
        let position = |p| {
            if p == split {
                return None;
            }
            let before = self.run(p, split);
            let after = self.run(entry, p);
            match (before, after) {
                (Some(d), None) => Some(-(d as isize)),
                (None, Some(d)) => Some(d as isize + 1),
                _ => None,
            }
        };
        let current = position(at)?;
        let (mut prefix, mut tail, mut order) = (false, false, 0);
        for (i, &cut) in r.folded.iter().chain(&r.anchors).enumerate() {
            if !self.normal(cut) {
                return None;
            }
            let pos = position(origin(cut))?;
            prefix |= pos < 0;
            if i < r.folded.len() {
                tail |= pos > 0;
                order += usize::from(pos < current);
            }
        }
        (prefix && tail).then_some((order, split, entry))
    }
}

impl Compiler<'_, '_> {
    /// All real switch legs must meet at the same first merge. Each
    /// path to it is exclusive, with no side branch or back edge.
    /// Check the incoming set too, including a possible empty arm.
    pub(super) fn merge_after(&self, split: Location) -> Option<Location> {
        if !matches!(self.term(split), Some(TerminatorKind::SwitchInt { .. })) {
            return None;
        }
        let targets = self.next.get(&split)?;
        if targets.len() < 2 {
            return None;
        }
        let mut join = None;
        let mut seen = BTreeSet::from([split]);
        let mut arrivals = BTreeSet::new();
        for &target in targets {
            let (mut a, mut b) = (split, target);
            loop {
                if b == START_BLOCK.start_location() || !self.real_edge(a, b) || seen.contains(&b) {
                    return None;
                }
                if !self.single_entry(a, b) {
                    if join.replace(b).is_some_and(|x| x != b) || !arrivals.insert(a) {
                        return None;
                    }
                    break;
                }
                if seen.len() > 4096 {
                    return None;
                }
                seen.insert(b);
                a = b;
                b = self
                    .next
                    .get(&a)?
                    .iter()
                    .copied()
                    .find(|&z| self.real_edge(a, z))?;
                if !self.only_return(a, b) {
                    return None;
                }
            }
        }
        let join = join?;
        self.prev
            .get(&join)?
            .iter()
            .all(|&a| !self.real_edge(a, join) || arrivals.contains(&a))
            .then_some(join)
    }
}

impl Compiler<'_, '_> {
    // Track the frontier through normal successors, holding a block
    // until every real input has arrived. Several let-chain failures
    // can merge in stages. No segment can traverse a back edge or
    // discard an alternative in order to establish a meeting.
    pub(super) fn first_meet(&self, edges: &[(Location, Location)]) -> Option<Location> {
        let mut open: BTreeSet<_> = edges.iter().copied().collect();
        if open.len() < 2
            || open.iter().any(|&(a, b)| {
                !self.real_edge(a, b)
                    || !matches!(self.term(a), Some(TerminatorKind::SwitchInt { .. }))
            })
        {
            return None;
        }
        let mut seen = BTreeSet::new();
        while let Some(&(_, first)) = open.first() {
            let ready = |p| {
                self.prev.get(&p).is_some_and(|pred| {
                    pred.iter()
                        .all(|&a| !self.real_edge(a, p) || open.contains(&(a, p)))
                })
            };
            if open.len() >= 2 && open.iter().all(|&(_, p)| p == first) && ready(first) {
                return Some(first);
            }
            let &(_, p) = open.iter().find(|&&(_, p)| ready(p))?;
            if !seen.insert(p) {
                return None;
            }
            open.retain(|&(_, x)| x != p);
            let next: Vec<_> = self
                .next
                .get(&p)?
                .iter()
                .copied()
                .filter(|&z| self.real_edge(p, z))
                .collect();
            if next.is_empty() {
                return None;
            }
            for z in next {
                open.insert((p, z));
            }
        }
        None
    }
}

impl Compiler<'_, '_> {
    // Added dots get their own occurrence, so a terminal can share
    // cleanup with another terminal. Starting at the proposed exit,
    // prove its actual continuation all the way to this exact Drop.
    // No new definitions, other decisions or loop trips can intervene.
    pub(super) fn destruction_route(
        &self,
        exit: Option<Location>,
        leg: Option<Location>,
        at: Location,
    ) -> Option<Vec<Location>> {
        let Some(exit) = exit else {
            return (leg.is_none() && self.reachable.contains(&at)).then_some(vec![at]);
        };
        if !self.reachable.contains(&exit) {
            return None;
        }
        let mut route = vec![exit];
        if self.mir[at.block].is_cleanup {
            let TerminatorKind::Call {
                target: None,
                unwind: UnwindAction::Cleanup(first),
                ..
            } = *self.term(exit)?
            else {
                return None;
            };
            if leg != Some(first.start_location()) {
                return None;
            }
            let mut pad = first;
            let mut seen = BTreeSet::new();
            while self.mir[pad].is_cleanup && seen.insert(pad) {
                let x = self.mir.terminator_loc(pad);
                route.push(x);
                if x == at {
                    return Some(route);
                }
                pad = match self.term(x)? {
                    TerminatorKind::Goto { target } | TerminatorKind::Drop { target, .. } => {
                        *target
                    }
                    _ => return None,
                }
            }
            return None;
        }
        if exit == at {
            return leg.is_none().then_some(route);
        }
        let mut cursor = if let Some(next) = leg {
            let selected = match self.term(exit)? {
                TerminatorKind::SwitchInt { .. } => true,
                TerminatorKind::Drop { target, .. } | TerminatorKind::Goto { target } => {
                    target.start_location() == next
                }
                TerminatorKind::FalseEdge { real_target, .. }
                | TerminatorKind::FalseUnwind { real_target, .. } => {
                    real_target.start_location() == next
                }
                _ => false,
            };
            if !selected || !self.real_edge(exit, next) {
                return None;
            }
            next
        } else {
            *self
                .next
                .get(&exit)?
                .iter()
                .find(|&&n| self.real_edge(exit, n) && self.only_return(exit, n))?
        };
        let mut seen = BTreeSet::new();
        while cursor != exit && seen.insert(cursor) {
            route.push(cursor);
            if cursor == at {
                return Some(route);
            }
            if let Some(s) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                if !matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::Nop) {
                    return None;
                }
            } else if !matches!(
                self.term(cursor)?,
                TerminatorKind::Drop { replace: false, .. } | TerminatorKind::Goto { .. }
            ) {
                return None;
            }
            cursor = *self
                .next
                .get(&cursor)?
                .iter()
                .find(|&&n| self.real_edge(cursor, n) && self.only_return(cursor, n))?;
        }
        None
    }
}
