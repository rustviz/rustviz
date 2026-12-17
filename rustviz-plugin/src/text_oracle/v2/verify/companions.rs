//! Derive the home for a temporary with no column, starting at a
//! borrow marked on a participant and following the other operands.
//! No name or source row equality participates in this proof.
use super::*;
impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn companion_drops(
        &self,
        requests: &[Request],
        state: &mut state::State<'_, 'tcx>,
        out: &mut Vec<Proven>,
    ) {
        let mut drops = BTreeMap::<Local, Vec<Location>>::new();
        for (bb, block) in self.mir.basic_blocks.iter_enumerated() {
            if let TerminatorKind::Drop {
                place,
                replace: false,
                ..
            } = block.terminator().kind
            {
                let at = self.mir.terminator_loc(bb);
                if place.as_local().is_some()
                    && self.reachable.contains(&at)
                    && !self.names.contains_key(&place.local)
                    && !self.mir.local_decls[place.local].is_user_variable()
                    && place.local.index() > self.mir.arg_count
                {
                    drops.entry(place.local).or_default().push(at);
                }
            }
        }
        if drops.is_empty() {
            return;
        }
        let mut done = BTreeSet::new();
        for r in requests {
            let Question::Change(column, Some(site), _) = &r.question else {
                continue;
            };
            let MarkWitness::Point(Cut::At(start)) = r.domain.witness else {
                continue;
            };
            if !matches!(r.domain.mark, MarkRef::DotEffect(_) | MarkRef::Operand(_))
                || site.issue != Some(start)
                || !done.insert((r.node, start))
            {
                continue;
            }
            let Some((_, source)) = self.issued(*site) else {
                continue;
            };
            if !column.contains(&source.source.id) {
                continue;
            }
            let Some((slot, Rvalue::Ref(..))) = self.assignment(start) else {
                continue;
            };
            let Some(use_at) = self.consumer(start, *slot) else {
                continue;
            };
            let (inputs, call): (Vec<_>, _) = match (self.assignment(use_at), self.term(use_at)) {
                (Some((_, Rvalue::Aggregate(_, ops))), _) => {
                    (ops.iter().map(|o| o.place()).collect(), None)
                }
                (_, Some(TerminatorKind::Call { func, args, .. }))
                    if !self.invocation(use_at, func) =>
                {
                    (
                        args.iter().map(|a| a.node.place()).collect(),
                        self.callee(use_at, func),
                    )
                }
                _ => continue,
            };
            for (i, input) in inputs.into_iter().enumerate() {
                let Some(pointer) = input.filter(|p| *p != *slot) else {
                    continue;
                };
                let Some(&[issue]) = self.definitions.get(&pointer.local).map(Vec::as_slice) else {
                    continue;
                };
                let Some((q, Rvalue::Ref(_, BorrowKind::Shared | BorrowKind::Mut { .. }, p))) =
                    self.assignment(issue)
                else {
                    continue;
                };
                let Some(storage) = p.as_local() else {
                    continue;
                };
                let Some(sites) = drops.get(&storage) else {
                    continue;
                };
                if *q != pointer
                    || self.consumer(issue, pointer) != Some(use_at)
                    || self.exposed.contains(&pointer.local)
                {
                    continue;
                }
                for &at in sites {
                    let selection = self.branch(at);
                    if self.run(use_at, at).is_none()
                        && !selection.is_some_and(|(a, b)| {
                            self.run(use_at, a).is_some() && self.run(b, at).is_some()
                        })
                    {
                        continue;
                    }
                    let mut domain = r.domain.clone();
                    domain.witness = MarkWitness::Point(Cut::At(at));
                    domain.mark = MarkRef::Operand(at);
                    let Some((mut fact, mut evidence)) = state.destruction(
                        self,
                        &PlaceId::local(storage),
                        at,
                        true,
                        None,
                        &domain.witness,
                    ) else {
                        continue;
                    };
                    let Fact::Drop {
                        decision: how @ DropDecision::Direct,
                        flag: false,
                        ..
                    } = &mut fact
                    else {
                        continue;
                    };
                    let assertion = self.assertion(start, &source).and_then(|a| match a {
                        BorrowUse::Assertion { mac, packed, .. } if packed == use_at => Some(mac),
                        _ => None,
                    });
                    *how = DropDecision::Alongside {
                        other: source.source.clone(),
                        call: call.clone(),
                        assertion,
                        index: i + 1,
                        operation: format!("{use_at:?}"),
                    };
                    evidence.push_str(&format!("; {start:?} and {issue:?} lend operands of {use_at:?}, operand {} borrows {storage:?}",i+1));
                    out.push(Proven {
                        execution:Default::default(),
                        last_read: None,
                        contrast: None,
                        both: None,
                        approach: None,
                        node: r.node,
                        route: vec![],
                        domain,
                        fact,
                        order: (r.folded.len() + 2, 8, i),
                        evidence,
                        arm: selection,
                        context: vec![Cut::At(start), Cut::At(issue), Cut::At(use_at)],
                        departure: None,
                        cue: selection.and_then(|(a, b)| self.cue(a, b)),
                        expansion: None,
                        capture: None,
                    });
                }
            }
        }
    }
}
