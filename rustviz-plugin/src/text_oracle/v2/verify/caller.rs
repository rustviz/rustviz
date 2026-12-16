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

    pub(super) fn parameter(&self, l: Local) -> Option<Named> {
        self.named(Place::from(l)).or_else(|| {
            self.unnamed_parameter(l).then(|| Named {
                components: vec![],
                id: PlaceId::local(l),
                name: format!("parameter {}", l.index()),
                ty: self.category(self.mir.local_decls[l].ty),
            })
        })
    }

    fn caller(&self, p: &PlaceId, slot: usize) -> Option<Named> {
        let l = p.local;
        if !p.projection.is_empty()
            || !self.mir.args_iter().any(|a| a == l)
            || self.definitions.contains_key(&l)
            || self.raw.mir.exposed.contains_key(&l.as_u32())
        {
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
            || self.raw.mir.exposed.contains_key(&q.local.as_u32())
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

    fn dead_on_entry(&mut self, at: Location, l: Local) -> bool {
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
                if a == c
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
    // A dot for the boundary at a test might not have an exclusive
    // lane. State the contrast itself only if BOTH outcomes are
    // known. The exact marked edge is still the sole end occurrence.
    pub(super) fn contrast(&mut self, r: &Request) -> Option<Proven> {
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
                (
                    fact,
                    *slot,
                    Some(format!("{cursor:?}")),
                    format!("{why}, direct use {cursor:?} via {other:?}"),
                )
            }
            _ => return None,
        };
        Some(Proven {
            node: r.node,
            domain: r.domain.clone(),
            order: (0, 5, slot),
            context: r.folded.iter().chain(&r.anchors).copied().collect(),
            fact,
            evidence,
            arm: None,
            cue: None,
            route: vec![],
            capture: None,
            departure: None,
            both: None,
            approach: None,
            contrast: Some(Contrast {
                other,
                ended,
                continues,
                use_at,
            }),
        })
    }
}
