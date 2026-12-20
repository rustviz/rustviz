//! Two ways a new value can cross an old destination's Drop. Only
//! elaborate the *write* proof already paired with that exact drop.
//! Its earlier destruction (even conditional or partial) is independent.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    pub(in super::super) fn replacement_members(
        &self,
        md: &MoveData<'tcx>,
        p: &Proven,
    ) -> Option<(Detail, String)> {
        let dest = match p.fact() {
            Fact::Store {
                dest,
                iterator: false,
                ..
            }
            | Fact::WriteThrough {
                dest,
                closure: None,
            } => dest,
            _ => return None,
        };
        p.execution.overwrite.as_ref()?;
        if p.execution.reassignment.is_some() || !dest.components.is_empty() {
            return None;
        }
        let at = match p.domain.witness {
            MarkWitness::Point(Cut::At(at)) => at,
            MarkWitness::Edge(at, to) if to == at.successor_within_block() => at,
            _ => return None,
        };
        let &[before] = self.prev.get(&at)?.as_slice() else {
            return None;
        };
        let TerminatorKind::Drop {
            place,
            target,
            replace: true,
            ..
        } = self.term(before)?
        else {
            return None;
        };
        let (out, rv) = self.assignment(at)?;
        if *out != *place
            || self.named(*out)?.id != dest.id
            || target.start_location() != at
            || self.run(before, at)? != 1
            || self.mir.source_info(at).span.from_expansion()
            || !self.reachable.contains(&before)
            || self.mir[at.block].is_cleanup
        {
            return None;
        }
        match rv {
            Rvalue::Use(op) if out.as_local().is_some() => {
                // The enum, including its argument, already exists
                // when rustc encounters the old destination's drop.
                let (value, build) = self.prior_member(md, at, op)?;
                let (tmp, Rvalue::Aggregate(k, fields)) = self.assignment(build)? else {
                    return None;
                };
                let Component::Variant {
                    variant_name,
                    arity: 1,
                    ..
                } = self.component(k, 0, fields.len())?
                else {
                    return None;
                };
                let (source, made) = self.prior_member(md, build, fields.iter().next()?)?;
                if *tmp != value
                    || self.mir.source_info(build).span.from_expansion()
                    || self.consumer(made, source) != Some(build)
                    || self.consumer(build, value) != Some(at)
                    || self.run(made, build).is_none()
                    || self.run(build, before).is_none()
                {
                    return None;
                }
                let Source::Constructor(from) = self.written_constructor(made)? else {
                    return None;
                };
                let proof = Detail::ReplacedVariant {
                    from,
                    variant: variant_name,
                    owner: self.value_label(value)?,
                    dest: dest.name.clone(),
                };
                Some((
                    proof,
                    format!(
                        "{made:?} {source:?} -> {build:?} {value:?} = {k:?}(move {source:?}) \
                 before replacement {before:?}, {at:?} {out:?} = {op:?}"
                    ),
                ))
            }
            Rvalue::Aggregate(k, elements)
                if matches!(k.as_ref(), AggregateKind::Array(_))
                    && elements.len() == 2
                    && matches!(&out.projection[..], [ProjectionElem::Deref])
                    && self.mir.local_decls[out.local].ty.is_box() =>
            {
                // The inputs exist first. Only the actual assignment
                // *after* the drop moves them into their array slots.
                let mut members = Members {
                    home: Home::Binding(dest.name.clone()),
                    moves: vec![],
                };
                self.members_at(md, at, at, vec![], false, &mut members);
                let [a, b] = members.moves.as_slice() else {
                    return None;
                };
                let (Source::Constructor(first), Source::Constructor(second)) =
                    (&a.source, &b.source)
                else {
                    return None;
                };
                if a.read != at
                    || b.read != at
                    || (a.operand, b.operand) != (0, 1)
                    || self.run(a.made, b.made).is_none()
                    || self.run(b.made, before).is_none()
                {
                    return None;
                }
                let proof = Detail::ReplacedArray {
                    first: first.clone(),
                    second: second.clone(),
                };
                Some((
                    proof,
                    format!(
                        "{a:?}, {b:?}, replacement {before:?} precedes array write {at:?} to \
                 {out:?}"
                    ),
                ))
            }
            _ => None,
        }
    }
}
