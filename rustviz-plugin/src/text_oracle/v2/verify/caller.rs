//! Caller references have no local BorrowIndex. Prove a local use
//! boundary, never the end of an external loan. In particular we do
//! not infer anything about values returned or stored through aliases.
use super::*;

impl Compiler<'_, '_> {
    // A wildcard argument still has an ABI slot even when rustc
    // emits no label. Name the ordinal only in ordinary functions,
    // never a closure environment or a spread arguments tuple.
    fn unnamed_parameter(&self, l: Local) -> bool {
        use rustc_hir::def::DefKind;
        matches!(
            self.tcx.def_kind(self.mir.source.def_id()),
            DefKind::Fn | DefKind::AssocFn
        ) && self.mir.spread_arg.is_none()
            && self.mir.args_iter().any(|a| a == l)
            && !self.raw.mir.names.contains_key(&l.as_u32())
            && !self
                .raw
                .mir
                .steps
                .values()
                .any(|s| s.uses.contains(&l.as_u32()))
    }

    // A pattern such as ref mut x binds the reference, not the
    // original argument slot it borrows. Establish both identities.
    pub(super) fn ref_pattern(&self, l: Local) -> bool {
        use rustc_hir::{def::DefKind, ByRef, PatKind};
        let def = self.mir.source.def_id();
        matches!(self.tcx.def_kind(def),DefKind::Fn|DefKind::AssocFn)
            && self.mir.spread_arg.is_none() && self.mir.args_iter().any(|x|x==l)
            && !self.raw.mir.names.contains_key(&l.as_u32())
            && self.tcx.hir_maybe_body_owned_by(def.expect_local()).is_some_and(|h|
                h.params.len()==self.mir.arg_count &&
                matches!(h.params[l.index()-1].pat.kind,PatKind::Binding(b,_,_,None) if matches!(b.0,ByRef::Yes(..))))
            && self.mir[START_BLOCK].statements.iter().any(|s|matches!(&s.kind,StatementKind::Assign(a)
                if matches!(a.1,Rvalue::Ref(_,_,q) if q.as_local()==Some(l)) && a.0.as_local().is_some_and(|x|self.mir.local_decls[x].is_user_variable())))
    }
    pub(super) fn parameter(&self, l: Local) -> Option<Named> {
        self.named(Place::from(l)).or_else(|| {
            (self.unnamed_parameter(l) || self.ref_pattern(l)).then(|| Named {
                components: vec![],
                id: PlaceId::local(l),
                name: format!("parameter {}", l.index()),
                ty: self.category(self.mir.local_decls[l].ty),
            })
        })
    }

    fn caller(&self, p: &PlaceId, slot: usize) -> Option<Named> {
        if self.definitions.contains_key(&p.local) {
            return None;
        }
        self.incoming(p, slot)
    }
    pub(super) fn incoming(&self, p: &PlaceId, slot: usize) -> Option<Named> {
        if self.exposed.contains(&p.local) {
            return None;
        }
        self.input_slot(p, slot)
    }

    // Identity alone. Taking the address of a parameter does not
    // change its ABI position. It does bar alias/value inferences.
    pub(super) fn input_slot(&self, p: &PlaceId, slot: usize) -> Option<Named> {
        let l = p.local;
        if !p.projection.is_empty() || !self.mir.args_iter().any(|a| a == l) {
            return None;
        }
        // An unused, unnamed reference still precedes later inputs.
        let offset = self
            .mir
            .args_iter()
            .filter(|&a| {
                self.mir.local_decls[a].ty.is_ref()
                    && ((self.raw.mir.bindings.contains_key(&a.as_u32())
                        && self.raw.mir.names.contains_key(&a.as_u32()))
                        || self.unnamed_parameter(a))
            })
            .position(|a| a == l)?;
        if self.bwf.borrow_set.location_map().len() + offset != slot {
            return None;
        }
        self.parameter(l)
    }

    // A folded HoldEnd on a new binding can refer to a parameter.
    // Require an unmodified, direct copy/move in this very arm. A
    // FakeRead for a let binding is not a source-level "last use".
    pub(super) fn caller_alias(
        &mut self,
        p: &PlaceId,
        q: &PlaceId,
        slot: usize,
        w: &MarkWitness,
    ) -> Option<(Fact, String)> {
        let holder = self.caller(p, slot)?;
        let MarkWitness::Edge(at, to) = *w else {
            return None;
        };
        let &[read] = self.definitions.get(&q.local)?.as_slice() else {
            return None;
        };
        let alias = self.named(Place::from(q.local))?;
        if q != &alias.id
            || p.local == q.local
            || alias.ty != holder.ty
            || self.exposed.contains(&q.local)
            || !self.real_edge(at, to)
        {
            return None;
        }
        let (_, Rvalue::Use(op)) = self.assignment(read)? else {
            return None;
        };
        if op.place()?.as_local() != Some(p.local)
            || !matches!(op, Operand::Copy(_) | Operand::Move(_))
        {
            return None;
        }
        self.straight(read, at)?;
        let binding_read = matches!(self.mir[at.block].statements.get(at.statement_index).map(|s|&s.kind),
            Some(StatementKind::FakeRead(pair)) if pair.1.as_local()==Some(q.local) && at==read.successor_within_block());
        if (!binding_read && !self.direct_use(at, q.local))
            || !self.dead_on_entry(to, q.local)
            || !self.dead_on_entry(to, p.local)
        {
            return None;
        }
        let evidence = format!(
            "{read:?} {}, {:?} and {:?} dead on entry to {to:?}",
            self.raw.mir.steps[&loc(read)].stmt,
            p.local,
            q.local
        );
        Some((
            Fact::CallerBoundary {
                holder,
                slot,
                boundary: Boundary::Alias {
                    read: format!("{read:?}"),
                    alias,
                },
            },
            evidence,
        ))
    }

    // A copied parameter is consumed in a different operation from its
    // direct read. Keep that edge and the read distinct. This proves
    // nothing about other copies, including the callee's result.
    pub(super) fn staged_caller(
        &mut self,
        read: Location,
        p: &PlaceId,
        slot: usize,
    ) -> Option<(Location, Location, Fact, String)> {
        let holder = self.caller(p, slot)?;
        let (tmp, Rvalue::Use(Operand::Copy(source))) = self.assignment(read)? else {
            return None;
        };
        if source.as_local() != Some(p.local) {
            return None;
        }
        let call = self.consumer(read, *tmp)?;
        let TerminatorKind::Call {
            func,
            args,
            target: Some(bb),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let ret = bb.start_location();
        let argument = args
            .iter()
            .position(|a| matches!(a.node,Operand::Move(q) if q==*tmp))?
            + 1;
        let callee = self.callee(call, func)?;
        if !self.real_edge(call, ret) || !self.dead_on_entry(read.successor_within_block(), p.local)
        {
            return None;
        }
        let evidence = format!(
            "{read:?} {}, {call:?} {}, no further direct use of {:?}",
            self.raw.mir.steps[&loc(read)].stmt,
            self.raw.mir.steps[&loc(call)].stmt,
            p.local
        );
        let boundary = Boundary::Staged {
            read: format!("{read:?}"),
            callee,
            argument,
        };
        Some((
            call,
            ret,
            Fact::CallerBoundary {
                holder,
                slot,
                boundary,
            },
            evidence,
        ))
    }

    fn direct_use(&self, at: Location, l: Local) -> bool {
        let step = &self.raw.mir.steps[&loc(at)];
        // The location must actually use the parameter, including
        // projecting through it as the destination of an assignment.
        step.uses.contains(&l.as_u32())
            && !self.raw.fake_reads.contains(&loc(at))
            && (step.inputs.iter().any(|a| a.local == l.as_u32())
                || self
                    .assignment(at)
                    .is_some_and(|(p, _)| p.local == l && p.is_indirect()))
    }

    pub(super) fn dead_on_entry(&mut self, at: Location, l: Local) -> bool {
        // For a backward analysis the state after applying the primary
        // effect includes uses at the instruction itself.
        self.live.seek_after_primary_effect(at);
        !self.live.get().contains(l)
    }

    /// Check every member separately, including the branch that skips
    /// the last read. A direct-use claim cannot be inferred from a join.
    pub(super) fn caller_boundary(
        &mut self,
        p: &PlaceId,
        slot: usize,
        w: &MarkWitness,
    ) -> Option<(Fact, String)> {
        let holder = self.caller(p, slot)?;
        let l = p.local;
        let mut evidence = String::new();
        let boundary = match w {
            MarkWitness::Point(Cut::At(at) | Cut::Before(at))
                if matches!(self.term(*at), Some(TerminatorKind::Return)) =>
            {
                if self
                    .raw
                    .mir
                    .steps
                    .values()
                    .any(|s| s.uses.contains(&l.as_u32()))
                {
                    return None;
                }
                evidence = format!("{l:?} has no var_used_at, return {at:?}");
                Boundary::Unused
            }
            MarkWitness::Union(edges) => {
                let [MarkWitness::Edge(a, b), MarkWitness::Edge(c, d)] = edges.as_slice() else {
                    return None;
                };
                let (test,other)=self.branch(*c)?;
                if test!=*a || other==*b || !self.forces_test(other.block,c.block)
                    || !matches!(self.term(test),Some(TerminatorKind::SwitchInt{targets,..}) if
                        targets.all_targets().iter().all(|&t| t==b.block || t==other.block))
                    || a == c
                    || !self.real_edge(*a, *b)
                    || !self.real_edge(*c, *d)
                    || !self.dead_on_entry(*b, l)
                    || !self.dead_on_entry(*d, l)
                    || !self.direct_use(*c, l)
                    || self.dead_on_entry(*a, l)
                {
                    return None;
                }
                evidence = format!(
                    "{l:?} live before {a:?}, last use {c:?} {}, dead at {b:?} and {d:?}",
                    self.raw.mir.steps[&loc(*c)].stmt
                );
                Boundary::Both
            }
            MarkWitness::Edge(a, b) => {
                if !self.real_edge(*a, *b) || !self.dead_on_entry(*b, l) {
                    return None;
                }
                let s = &self.raw.mir.steps[&loc(*a)];
                let kind = if self.direct_use(*a, l) {
                    Boundary::Direct
                } else if matches!(
                    self.term(*a),
                    Some(TerminatorKind::SwitchInt { .. } | TerminatorKind::FalseEdge { .. })
                ) && !self.dead_on_entry(*a, l)
                {
                    Boundary::Leg
                } else {
                    // A reborrow through this very argument expires on
                    // this edge. Other aliases can still exist. Restrict
                    // the claim to this reborrow and direct local uses.
                    let mut matched = None;
                    for &issue in &self.reachable {
                        let Some((_, Rvalue::Ref(_, _, source))) = self.assignment(issue) else {
                            continue;
                        };
                        if source.local != l
                            || (!source.projection.is_empty()
                                && source.projection.first() != Some(&ProjectionElem::Deref))
                        {
                            continue;
                        }
                        let Some(loan) = self.at_issue(issue) else {
                            continue;
                        };
                        if self.ends(issue, &loan, *a, *b) {
                            matched = Some((issue, loan.region, source.projection.is_empty()));
                            break;
                        }
                    }
                    let (issue, region, slot) = matched?;
                    evidence = format!("borrow at {issue:?}, region '?{region} ends, ");
                    if slot {
                        Boundary::BorrowSlot {
                            issue: format!("{issue:?}"),
                            region,
                        }
                    } else {
                        Boundary::Reborrow {
                            issue: format!("{issue:?}"),
                            region,
                        }
                    }
                };
                evidence.push_str(&format!("{a:?} {} {l:?} dead on entry to {b:?}", s.stmt));
                kind
            }
            _ => return None,
        };
        Some((
            Fact::CallerBoundary {
                holder,
                slot,
                boundary,
            },
            evidence,
        ))
    }
}

// A common dot can compare *both* outcomes at a parameter's last
// direct read. Never attach a stand-alone release on the failure leg.
// Require the same loan on the common input and the marked residual
// edge. On success the region must extend beyond unpacking Continue.
impl Compiler<'_, '_> {
    pub(super) fn try_duration(
        &mut self,
        r: &Request,
        p: &PlaceId,
        requests: &[Request],
    ) -> Option<TryDuration> {
        let MarkWitness::Edge(issue, next) = r.domain.witness else {
            return None;
        };
        if r.ends.len() != 2
            || next != issue.successor_within_block()
            || !r.folded.contains(&Cut::At(issue))
        {
            return None;
        }
        let &(end, after) = r.ends.iter().find(|&&e| e != (issue, next))?;
        if after != end.successor_within_block()
            || !self.real_edge(end, after)
            || !self.dead_on_entry(after, p.local)
        {
            return None;
        }
        let (split, residual) = self.branch(end)?;
        self.run(issue, split)?;
        self.run(residual, end)?;
        let Cue::Enum {
            choice: Choice::Residual,
            source,
            ..
        } = self.cue(split, residual)?
        else {
            return None;
        };
        let mut success = None;
        for &leg in self.next.get(&split)? {
            if leg == residual {
                continue;
            }
            if let Some(Cue::Enum {
                choice: Choice::Continue,
                source: other,
                ..
            }) = self.cue(split, leg)
            {
                if other != source || success.replace(leg).is_some() {
                    return None;
                }
            } else {
                let block = &self.mir[leg.block];
                if !matches!(block.terminator().kind, TerminatorKind::Unreachable)
                    || block
                        .statements
                        .iter()
                        .any(|s| !matches!(s.kind, StatementKind::FakeRead(_) | StatementKind::Nop))
                {
                    return None;
                }
            }
        }
        let success = success?;
        // Verify the corresponding variant field on each side, with
        // no intervening instruction that could replace the scrutinee.
        let extract = |mut at: Location, item| {
            for _ in 0..32 {
                let stmt = self.mir[at.block].statements.get(at.statement_index);
                match stmt.map(|s| &s.kind) {
                    Some(StatementKind::StorageLive(_) | StatementKind::Nop) => {
                        at = at.successor_within_block()
                    }
                    Some(StatementKind::Assign(a)) => {
                        let Rvalue::Use(op) = &a.1 else { return None };
                        let q = op.place()?;
                        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] =
                            &q.projection[..]
                        else {
                            return None;
                        };
                        let ty::Adt(adt, _) = self.mir.local_decls[q.local].ty.kind() else {
                            return None;
                        };
                        return (PlaceId::local(q.local) == source
                            && f.index() == 0
                            && self.tcx.is_lang_item(adt.variant(*v).def_id, item))
                        .then_some(at);
                    }
                    None => match self.term(at)? {
                        TerminatorKind::FalseEdge { real_target, .. } => {
                            at = real_target.start_location()
                        }
                        _ => return None,
                    },
                    _ => return None,
                }
            }
            None
        };
        if extract(residual, rustc_hir::LangItem::ControlFlowBreak)? != end {
            return None;
        }
        let continued =
            extract(success, rustc_hir::LangItem::ControlFlowContinue)?.successor_within_block();
        self.run(success, continued)?;
        let k = requests.iter().find_map(|other| match &other.question {
            Question::Change(place, Some(k), _)
                if place == p
                    && other.node == r.node
                    && other.domain.witness == MarkWitness::Edge(end, after)
                    && k.issue == Some(issue) =>
            {
                Some(*k)
            }
            _ => None,
        })?;
        let (_, reborrow) = self.issued(k)?;
        if reborrow.source.id.local != p.local
            || reborrow.source.id.projection != [crate::facts::EndProjection::Deref]
            || !self.ends(issue, &reborrow, end, after)
            || !self.live_since(issue, reborrow.index, reborrow.region, continued)
        {
            return None;
        }
        Some(TryDuration {
            carrier:None,
            reborrow,
            slot: k.slot,
            split,
            success,
            residual,
            continued,
            end,
            after,
        })
    }
}

impl Compiler<'_, '_> {
    // Whether some path through the region reaches the point with the
    // loan still in force. `live_since` asks for all of them.
    fn may_be_live(&self, issue: Location, k: usize, vid: u32, at: Location) -> bool {
        let Some(region) = self.raw.regions.get(&vid) else {
            return false;
        };
        let mut seen = BTreeSet::new();
        let mut stack = vec![at];
        while let Some(p) = stack.pop() {
            if !region.contains(&loc(p)) || !seen.insert(p) {
                continue;
            }
            for &prev in self.prev.get(&p).into_iter().flatten() {
                if prev == issue {
                    return true;
                }
                if !self.raw.killed.contains(&(k as u32, loc(prev))) {
                    stack.push(prev);
                }
            }
        }
        false
    }

    // One borrow of a place ends, and another can go on. Its end is
    // then no news about the place itself.
    fn beside(&mut self, loan: &Loan, at: Location) -> Option<Beside> {
        let k = loan.index?;
        let bwf = self.bwf;
        let loans = bwf.borrow_set.location_map();
        let mut found = false;
        let mut kept = vec![];
        for (i, (&issue, bd)) in loans.iter().enumerate() {
            let id = PlaceId::new(self.tcx, bd.borrowed_place());
            let vid = bd.region().as_u32();
            if i == k
                || !self.reachable.contains(&issue)
                || !(id.contains(&loan.source.id) || loan.source.id.contains(&id))
                || !self.may_be_live(issue, i, vid, at)
            {
                continue;
            }
            found = true;
            let Some(other) = self.kind(i) else { continue };
            if self.live_since(issue, Some(i), vid, at) {
                let slot = other
                    .receiver
                    .filter(|h| h.id.projection.is_empty())
                    .filter(|h| self.sole_value(h, issue) && !self.dead_on_entry(at, h.id.local));
                kept.push((other.source, slot));
            }
        }
        if !found {
            return None;
        }
        let through = loan.receiver.as_ref().is_some_and(|h| {
            loans.get_index(k).is_some_and(|(&issue, _)| self.sole_value(h, issue))
        });
        // Prefer the borrow of this very place, with a name.
        kept.sort_by_key(|(p, h)| (p.id != loan.source.id, h.is_none()));
        Some(Beside { through, remains: kept.into_iter().next() })
    }

    fn sole_value(&self, h: &Named, issue: Location) -> bool {
        h.id.projection.is_empty()
            && !self.exposed.contains(&h.id.local)
            && self.definitions.get(&h.id.local).map(Vec::as_slice) == Some(&[issue])
    }
}

impl Compiler<'_, '_> {
    // A dot for the boundary at a test might not have an exclusive
    // lane. State the contrast itself only if BOTH outcomes are
    // known. The exact marked edge is still the sole end occurrence.
    pub(super) fn contrast(
        &mut self,
        r: &Request,
        nodes: &[roxmltree::Node<'_, '_>],
    ) -> Option<Proven> {
        let MarkWitness::Edge(split, dead) = r.domain.witness else {
            return None;
        };
        let cut = Cut::OnEdge(split, dead);
        if r.arm_edge.is_some()
            || r.terminal_edge.is_some()
            || r.after_join.is_some()
            || r.departure.is_some()
            || r.domain.window != Window::At
            || !matches!(r.domain.mark, MarkRef::DotEffect(_) | MarkRef::Operand(_))
            || r.folded != [cut]
            || r.anchors
                .iter()
                .any(|&x| x != cut && x != Cut::Before(split))
            || !matches!(self.term(split), Some(TerminatorKind::SwitchInt { .. }))
            || !self.real_edge(split, dead)
        {
            return None;
        }
        // Ignore only a rustc Unreachable sink (e.g. invalid enum
        // discriminant), never a divergent expression or an unwind.
        let sink = |x: Location| {
            let bb = &self.mir[x.block];
            matches!(bb.terminator().kind, TerminatorKind::Unreachable)
                && bb.statements.iter().all(|s| {
                    matches!(
                        s.kind,
                        StatementKind::FakeRead(_)
                            | StatementKind::PlaceMention(_)
                            | StatementKind::Nop
                    )
                })
        };
        let mut rest = self
            .next
            .get(&split)?
            .iter()
            .copied()
            .filter(|&x| x != dead && !sink(x));
        let other = rest.next()?;
        if rest.next().is_some() || sink(dead) || !self.real_edge(split, other) {
            return None;
        }
        let ended = self.cue(split, dead)?;
        let continues = self.cue(split, other)?;
        let supported = |cue: &Cue| {
            matches!(
                cue,
                Cue::Boolean { .. }
                    | Cue::Comparison { .. }
                    | Cue::Enum {
                        choice: Choice::Variant(_)
                            | Choice::Next(_)
                            | Choice::Continue
                            | Choice::Residual,
                        ..
                    }
            )
        };
        if !supported(&ended) || !supported(&continues) || ended == continues {
            return None;
        }
        let mut recipient = None;
        let (fact, slot, use_at, evidence) = match &r.question {
            Question::Change(p, Some(k), _) => {
                let (issue, loan) = self.issued(*k)?;
                if !p.contains(&loan.source.id)
                    || !self.ends(issue, &loan, split, dead)
                    || !self.live_since(issue, loan.index, loan.region, other)
                    || other == issue
                    || self.raw.killed.contains(&(k.slot as u32, loc(split)))
                {
                    return None;
                }
                let why = format!(
                    "region '?{} ends at {split:?} -> {dead:?}, live at {other:?}",
                    loan.region
                );
                (
                    Fact::End {
                        loan,
                        returning: None,
                        possible: None,
                        link: None,
                        purpose: None,
                        guard_end: None,
                        secondary: None,
                        operand: None,
                    },
                    k.slot,
                    None,
                    why,
                )
            }
            Question::Caller(p, slot) => {
                let (
                    fact @ Fact::CallerBoundary {
                        boundary: Boundary::Leg,
                        ..
                    },
                    why,
                ) = self.caller_boundary(p, *slot, &r.domain.witness)?
                else {
                    return None;
                };
                if self.dead_on_entry(other, p.local) {
                    return None;
                }
                let mut cursor = other;
                for _ in 0..64 {
                    if self.direct_use(cursor, p.local) {
                        break;
                    }
                    let &[next] = self.next.get(&cursor)?.as_slice() else {
                        return None;
                    };
                    if self.prev.get(&next)?.as_slice() != [cursor] || next == split {
                        return None;
                    }
                    cursor = next;
                }
                if !self.direct_use(cursor, p.local) {
                    return None;
                }
                // If the arm reads through the parameter to reborrow
                // into another holder, name the actual recipient. A use
                // in this arm need not still be pending at the join.
                if let Some((
                    dest,
                    Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, source),
                )) = self.assignment(cursor)
                {
                    if source.local == p.local
                        && matches!(&source.projection[..], [ProjectionElem::Deref])
                    {
                        recipient = self
                            .named(*dest)
                            .map(|n| (n, format!("{cursor:?}")))
                            .or_else(|| {
                                let at = self.consumer(cursor, *dest)?;
                                let (out, Rvalue::Use(op)) = self.assignment(at)? else {
                                    return None;
                                };
                                (op.place() == Some(*dest)).then_some(())?;
                                Some((self.named(*out)?, format!("{at:?}")))
                            });
                    }
                }
                (
                    fact,
                    *slot,
                    Some(format!("{cursor:?}")),
                    format!("{why}, direct use {cursor:?} via {other:?}"),
                )
            }
            _ => return None,
        };
        let beside = match &fact {
            Fact::End { loan, .. } => self.beside(loan, dead),
            _ => None,
        };
        if beside.is_some() && matches!(&fact, Fact::End { loan, .. } if loan.receiver.is_none()) {
            // Two borrows, and no name for the one that ends.
            if let Fact::End { loan: Loan { index: Some(k), .. }, .. } = &fact {
                self.unnamed_ends.insert((*k, split, dead));
            }
            return None;
        }
        let chain_test_line = match (&fact, &ended, &continues) {
            (Fact::End { .. }, Cue::Enum { choice: Choice::Variant(a), .. },
             Cue::Enum { choice: Choice::Variant(b), .. }) if a == "None" && b == "Some" =>
                self.chain_test_line(split).filter(|&test| {
                    nodes.get(r.node).and_then(|n| n.attribute("data-rv-line")?.parse::<usize>().ok())
                        .is_some_and(|shown| shown != test)
                }),
            _ => None,
        };
        Some(Proven {
            execution:Default::default(),
            node: r.node,
            domain: r.domain.clone(),
            order: (0, 5, slot),
            context: r.folded.iter().chain(&r.anchors).copied().collect(),
            fact,
            evidence,
            arm: None,
            cue: None,
            route: vec![],
            expansion: None,
            capture: None,
            departure: None,
            both: None,
            approach: None,
            last_read: None,
            contrast: Some(Contrast {
                guard: None,
                beside,
                recipient,
                other,
                ended,
                continues,
                chain_test_line,
                use_at,
            }),
        })
    }
}

impl Compiler<'_, '_> {
    // Trace a *particular* use back to the argument by typed definitions.
    // Neither the carrier's local nor the caller's slot is itself a loan.
    // A future redefinition need not keep the incoming reference live.
    fn trace_input(
        &self,
        mut l: Local,
        parameter: Local,
        mut at: Location,
    ) -> Option<Vec<Location>> {
        let mut path = vec![];
        while l != parameter {
            if path.len() >= 16 || self.exposed.contains(&l) || l.index() <= self.mir.arg_count {
                return None;
            }
            let &[def] = self.definitions.get(&l)?.as_slice() else {
                return None;
            };
            let (dst, rhs) = self.assignment(def)?;
            if dst.as_local() != Some(l)
                || !dst.ty(self.mir, self.tcx).ty.is_ref()
                || !self.precedes(def, at)
            {
                return None;
            }
            l = match rhs {
                Rvalue::Use(Operand::Copy(q) | Operand::Move(q)) => q.as_local()?,
                Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, q)
                    if matches!(q.projection.first(), Some(ProjectionElem::Deref)) =>
                {
                    q.local
                }
                _ => return None,
            };
            at = def;
            path.push(def);
        }
        // Every predecessor reaching the read must still carry the
        // incoming value, including loop backedges. An exposed slot
        // could be replaced without writing this MIR local.
        if self.definitions.contains_key(&l) {
            let mut work = vec![at];
            let mut seen = BTreeSet::new();
            while let Some(n) = work.pop() {
                if !seen.insert(n) {
                    continue;
                }
                if self.definitions.get(&l)?.contains(&n) {
                    return None;
                }
                work.extend(self.prev.get(&n).into_iter().flatten().copied());
            }
        }
        path.reverse();
        Some(path)
    }
    fn precedes(&self, a: Location, b: Location) -> bool {
        if a.block == b.block {
            return a.statement_index < b.statement_index;
        }
        self.mir
            .basic_blocks
            .dominators()
            .dominates(a.block, b.block)
    }
    pub(super) fn carried_boundary(
        &mut self,
        p: &PlaceId,
        q: &PlaceId,
        slot: usize,
        w: &MarkWitness,
    ) -> Option<(Fact, String)> {
        let MarkWitness::Edge(at, to) = *w else {
            return None;
        };
        let holder = self.incoming(p, slot)?;
        let via = self.named(Place::from(q.local))?;
        if !q.projection.is_empty() || !self.real_edge(at, to) || !self.dead_on_entry(to, p.local) {
            return None;
        }
        let (trail, region) = if self.direct_use(at, q.local) && self.dead_on_entry(to, q.local) {
            (self.trace_input(q.local, p.local, at)?, None)
        } else {
            let mut through = None;
            for &issue in &self.reachable {
                let Some((_, Rvalue::Ref(_, _, src))) = self.assignment(issue) else {
                    continue;
                };
                if !matches!(src.projection.first(), Some(ProjectionElem::Deref)) {
                    continue;
                }
                if q != p && src.local != q.local {
                    continue;
                }
                let Some(loan) = self.at_issue(issue) else {
                    continue;
                };
                if !self.ends(issue, &loan, at, to) {
                    continue;
                }
                let Some(mut nodes) = self.trace_input(src.local, p.local, issue) else {
                    continue;
                };
                nodes.push(issue);
                if through.replace((nodes, Some(loan.region))).is_some() {
                    return None;
                }
            }
            through?
        };
        let ev = format!(
            "incoming {:?}, via {:?} {trail:?}, region {region:?}, dead on entry to {to:?}",
            p.local, q.local
        );
        let boundary = Boundary::Carried { via, trail, region };
        Some((
            Fact::CallerBoundary {
                holder,
                slot,
                boundary,
            },
            ev,
        ))
    }
}


// A transfer from the Continue payload alone cannot identify whose
// loan is used. Trace a fresh token from this exact reborrow, require
// it in the outer origin of the binding at the final dereference and
// match the independent, successful exit of this same region.
impl Compiler<'_, '_>{
    pub(super) fn success_holders(&self,proofs:&mut [Proven], rows:&marks::Rows){
        use crate::row_space::RowOf;
        for i in 0..proofs.len(){
            let p=&proofs[i];
            let Fact::CallerBoundary{boundary:Boundary::ThroughTry(t),..}=&p.fact else{continue};
            let MarkWitness::Edge(issue,_)=p.domain.witness else{continue};
            let Some(demand)=self.local_demands(Some(issue)) else{continue};
            let arm=Some((t.split,t.success));
            let mut found=proofs.iter().filter_map(|e|{
                let Fact::End{loan,link:None,secondary:None,..}=&e.fact else{return None};
                let MarkWitness::Edge(last,after)=e.domain.witness else{return None};
                if e.arm!=arm || loan!=&t.reborrow || !self.ends(issue,loan,last,after){return None}
                self.run(t.continued,last)?;
                let (_,Rvalue::Use(op))=self.assignment(last)? else{return None};
                let place=op.place()?;
                if place.projection.as_ref()!=[ProjectionElem::Deref]{return None}
                let ty::Ref(r,_,_)=self.mir.local_decls[place.local].ty.kind() else{return None};
                let ty::ReVar(origin)=r.kind() else{return None};
                if !demand.through.contains(&(last,origin.as_u32())){return None}
                let dest=proofs.iter().find_map(|s|{
                    let Fact::Store{dest,stored:Some(st),..}=&s.fact else{return None};
                    let Supply::Payload{question:true,split,leg,..}=&st.source else{return None};
                    (s.arm==arm && (*split,*leg)==(t.split,t.success) &&
                        dest.id==PlaceId::local(place.local) &&
                        s.domain.witness==MarkWitness::Point(Cut::At(t.continued))).then_some(dest)
                })?;
                let span=self.mir.source_info(last).span;
                if span.is_dummy() || span.from_expansion(){return None}
                let line=rows.get(&self.tcx.row_of(span).0)?.0;
                Some((dest.clone(),line))
            });
            let Some(pair)=found.next() else{continue};
            if found.next().is_some(){continue}
            if let Fact::CallerBoundary{boundary:Boundary::ThroughTry(t),..}=&mut proofs[i].fact{
                t.carrier=Some(pair);
            }
        }
    }
}
