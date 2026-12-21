//! The source of a borrow is an existing temporary, not the reference.
//! Verify its construction *before* the borrow. A later mutable call
//! need not leave its contents intact.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    pub(in super::super) fn borrowed_members(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let Fact::Borrow {
            loan,
            formatting: None,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            return None;
        };
        let (_, Rvalue::Ref(_, BorrowKind::Shared, q)) = self.assignment(issue)? else {
            return None;
        };
        if PlaceId::new(self.tcx, *q) != loan.source.id
            || self.mir.source_info(issue).span.from_expansion()
            || !matches!(&q.projection[..], [] | [ProjectionElem::Field(..)])
        {
            return None;
        }
        let root = Place::from(q.local);
        let make = self.prior(root, issue)?;
        self.run(make, issue)?;
        let (build, home) =
            if let Some(StoreOrigin::Vector { normal, .. }) = self.store_origin(make) {
                if !self.real_edge(make, normal) || q.as_local().is_none() {
                    return None;
                }
                let list = self.vector_array(make)?;
                self.run(list.build, make)?;
                (list.build, Home::TemporaryVector)
            } else {
                let (out, Rvalue::Aggregate(kind, fields)) = self.assignment(make)? else {
                    return None;
                };
                if *out != root || self.mir.source_info(make).span.from_expansion() {
                    return None;
                }
                let home = match self.component(kind, 0, fields.len())? {
                    Component::Tuple(_) => Home::TemporaryTuple,
                    Component::Variant { .. } => Home::TemporaryVariant(self.value_label(root)?),
                    _ => return None,
                };
                (make, home)
            };
        let mut m = Members {
            home,
            moves: vec![],
        };
        self.members_at(md, issue, build, vec![], make != build, &mut m);
        if !m
            .moves
            .iter()
            .any(|s| matches!(s.source, Source::Constructor(_) | Source::StringCall(_)))
        {
            return None;
        }
        let (detail, path) = m.finish(issue)?;
        Some((
            detail,
            format!("{path} temporary {root:?} borrowed at {issue:?} as {q:?}"),
        ))
    }

    pub(in super::super) fn discarded_vector(
        &self,
        md: &MoveData<'tcx>,
        drop: Location,
        q: Place<'tcx>,
    ) -> Option<(Detail, String)> {
        let &[make] = self.definitions.get(&q.local)?.as_slice() else {
            return None;
        };
        let StoreOrigin::Vector { normal, .. } = self.store_origin(make)? else {
            return None;
        };
        if !self.real_edge(make, normal) || self.run(make, drop).is_none() {
            return None;
        }
        let list = self.vector_array(make)?;
        self.run(list.build, make)?;
        let (home, anchor, evidence) = if self.prior(q, drop) == Some(make) {
            (
                Home::TemporaryVector,
                drop,
                format!("{q:?} from {make:?} retained drop at {drop:?}"),
            )
        } else {
            // Temporary argument of &mut vec![...]. Follow the actual
            // borrow and its single reborrow to the exact argument
            // position. Claim initial contents only, never that the
            // call preserved an element or its original allocation.
            let mut issue = normal;
            while let Some(s) = self.mir[issue.block].statements.get(issue.statement_index) {
                if !matches!(s.kind,StatementKind::StorageDead(l) if l!=q.local) {
                    break;
                }
                issue.statement_index += 1;
            }
            let (first, Rvalue::Ref(_, BorrowKind::Mut { .. }, base)) = self.assignment(issue)?
            else {
                return None;
            };
            if *base != q || self.prior(q, issue) != Some(make) {
                return None;
            }
            let &[again] = self.next.get(&issue)?.as_slice() else {
                return None;
            };
            let (arg, Rvalue::Ref(_, BorrowKind::Mut { .. }, target)) = self.assignment(again)?
            else {
                return None;
            };
            if target.local != first.as_local()?
                || target.projection[..] != [ProjectionElem::Deref]
                || self.prior(*first, again) != Some(issue)
            {
                return None;
            }
            let call = self.consumer(again, *arg)?;
            let TerminatorKind::Call {
                args,
                func,
                call_source: CallSource::Normal,
                ..
            } = self.term(call)?
            else {
                return None;
            };
            if self.mir.source_info(call).span.from_expansion()
                || self.invocation(call, func)
                || self.prior(*arg, call) != Some(again)
                || self.run(call, drop).is_none()
            {
                return None;
            }
            let (id, _) = func.const_fn_def()?;
            if self
                .tcx
                .opt_associated_item(id)
                .is_some_and(|i| i.is_method())
            {
                return None;
            }
            let mut inputs = args
                .iter()
                .enumerate()
                .filter(|(_, v)| v.node.place() == Some(*arg));
            let (i, _) = inputs.next()?;
            if inputs.next().is_some() {
                return None;
            }
            (
                Home::InitialVector {
                    number: i + 1,
                    callee: self.callee(call, func)?,
                },
                issue,
                format!(
                    "{q:?} from {make:?}, {issue:?} {first:?} -> {again:?} {arg:?}, \
                 {call:?} operand {i}, retained drop at {drop:?}"
                ),
            )
        };
        let mut m = Members {
            home,
            moves: vec![],
        };
        self.members_at(md, anchor, list.build, vec![], true, &mut m);
        let [step] = m.moves.as_slice() else {
            return None;
        };
        if !matches!(step.source, Source::StringCall(_))
            || !matches!(step.into.as_slice(), [Component::Array { .. }])
        {
            return None;
        }
        let (detail, path) = m.finish(anchor)?;
        Some((detail, format!("{path} {evidence}")))
    }
}
