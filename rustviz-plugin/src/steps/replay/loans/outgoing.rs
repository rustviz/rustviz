//! The exact sequence of returned addresses. Match a saved operand
//! to the instruction that supplied it before checking its lifetime.
use super::*;

impl Evidence {
    // Incoming parameters are MIR locals 1..=arg_count in order.
    // Two of them can have the same universal. Compare their
    // local regions first, before recovering that universal.
    pub(in crate::steps) fn copied_regions(&self, slot: usize) -> Option<(usize, usize)> {
        let (origin, from, to) = self.returned_regions()?;
        (origin == Origin::Parameter(slot)).then_some((from, to))
    }

    // The first region belongs to the supplied value, the second
    // to the declared result. For a call the first one is the
    // instantiated output region at its own terminator.
    pub(in crate::steps) fn returned_regions(&self) -> Option<(Origin, usize, usize)> {
        let [dest, output] = self.promise?;
        let (source, region, _) = self.supplier(0, Some(dest), usize::MAX)?;
        Some((source, region, output))
    }

    // The last component identifies the parameter whose pointee
    // was reborrowed, if there is one. Stop at a call. Its own
    // operands have to be matched to their formal occurrences.
    fn supplier(
        &self,
        mut local: usize,
        expected: Option<usize>,
        before: usize,
    ) -> Option<(Origin, usize, Option<Slot>)> {
        // A choice may install its value before the final copy.
        // Check copies and implicit reborrows in actual instruction
        // order, including every unnamed intermediate region.
        let mut target = expected;
        for Installation {
            pointer: p,
            path: edges,
            through,
        } in self.installations()?.into_iter().rev()
        {
            if p.local != local || p.defined >= before {
                continue;
            }
            let wanted = target.unwrap_or(*edges.last()?);
            match (p.from, edges) {
                (pointers::Source::Borrow(Some(base)), &[from, _, to]) if to == wanted => {
                    let step = through?;
                    let mut issues = self.issues.iter().filter(|(_, w)| w.reserve == step.at);
                    let (&issue, _) = issues.next()?;
                    let &[input, place] = self.single_path(base)? else {
                        return None;
                    };
                    if step.field.is_some()
                        || place != from
                        || issues.next().is_some()
                        || self.instructions.points.get(issue) != Some(&p.defined)
                    {
                        return None;
                    }
                    let slot = base.checked_sub(1)?;
                    return Some((Origin::Issue(issue), input, Some(slot)));
                }
                (pointers::Source::Local(source), &[base, to])
                    if to == wanted && through.is_none() =>
                {
                    local = source;
                    target = Some(base);
                }
                (pointers::Source::Reborrow(source), &[base, _, to]) if to == wanted => {
                    if through?.field.is_some() {
                        return None;
                    }
                    local = source;
                    target = Some(base);
                }
                (pointers::Source::Conversion(source), &[base, _, to]) if to == wanted => {
                    let location = self.instructions.path.get(p.defined.checked_sub(1)?)?;
                    let mut conversions = self.slices.values().filter(|s| s.output == local);
                    let slice = conversions.next()?;
                    if conversions.next().is_some()
                        || slice.input != source
                        || location != &slice.at
                    {
                        return None;
                    }
                    local = source;
                    target = Some(base);
                }
                (pointers::Source::Parameter, &[input, to]) if to == wanted => {
                    let slot = p.slot?;
                    return (local == slot + 1).then_some((Origin::Parameter(slot), input, None));
                }
                (pointers::Source::Literal, &[from, to]) if to == wanted => {
                    return Some((Origin::Literal, from, None));
                }
                (pointers::Source::Element(address), path) if path.last() == Some(&wanted) => {
                    // This edge starts in the *stored* region of the
                    // index result. The outer lifetime ends at the read.
                    let d = &self.instructions;
                    let &(date, slot, _) = d.elements.get(&address)?;
                    if date != p.defined || slot != p.slot {
                        return None;
                    }
                    let pointer = d.pointers.iter().find(|q| q.local == address)?;
                    if !matches!(pointer.from, pointers::Source::Call) || pointer.defined >= date {
                        return None;
                    }
                    let at = d.path.get(pointer.defined.checked_sub(1)?)?;
                    let mut calls = self.instances.iter().filter(|a| &a.at == at);
                    let a = calls.next()?;
                    if calls.next().is_some()
                        || d.points.get(a.call) != Some(&pointer.defined)
                        || pointer.used != Some(date)
                    {
                        return None;
                    }
                    return Some((Origin::Element(a.call), *path.first()?, None));
                }
                (pointers::Source::Call, &[from, to]) if to == wanted => {
                    let at = self.instructions.path.get(p.defined.checked_sub(1)?)?;
                    let mut calls = self.instances.iter().filter(|a| &a.at == at);
                    let a = calls.next()?;
                    if calls.next().is_some()
                        || a.result != Some(from)
                        || self.instructions.points.get(a.call) != Some(&p.defined)
                    {
                        return None;
                    }
                    return Some((Origin::Result(a.call), from, None));
                }
                _ => return None,
            }
        }
        None
    }

    // A signature can send an address straight into the next call.
    // Trace one required input until it reaches the promised result.
    // The call indices increase strictly, so a chain cannot cycle.
    pub(in crate::steps) fn returned_view(&self, slot: Slot, issue: Id, call: Id) -> bool {
        self.path_to_caller(slot, issue, Origin::Result(call))
            .is_some()
    }

    pub(in crate::steps) fn returned_parameter(&self, slot: Slot, issue: Id) -> bool {
        self.path_to_caller(slot, issue, Origin::Issue(issue))
            .is_some()
    }

    fn path_to_caller(&self, slot: Slot, issue: Id, result: Origin) -> Option<()> {
        let [dest, promise] = self.promise?;
        let supplied = self.supplier(0, Some(dest), usize::MAX)?;
        if supplied.0 != result {
            return None;
        }
        let &[parameter, _] = self.single_path(slot.checked_add(1)?)? else {
            return None;
        };
        if !sources(&self.assumptions, promise).contains(&parameter) {
            return None;
        }
        let mut source = (Origin::Issue(issue), parameter, Some(slot));
        let mut input = issue;
        while source.0 != result {
            let &local = self.arguments.get(&input)?;
            let mut formals = self.formals.iter().filter(|p| p.local() == Some(local));
            let formal = formals.next()?;
            let next = formal.call;
            if next <= input || formals.next().is_some() {
                return None;
            }
            let mut calls = self.instances.iter().filter(|a| a.call == next);
            let instance = calls.next()?;
            let at = *self.instructions.points.get(next)?;
            let output = instance.result?;
            if calls.next().is_some()
                || instance.at != formal.at
                || !sources(&instance.outlives, output).contains(&formal.region)
                || sources(&instance.outlives, 0).contains(&formal.region)
                || self.instructions.path.get(at.checked_sub(1)?) != Some(&formal.at)
                || self.supplier(local, None, at)? != source
            {
                return None;
            }
            source = (Origin::Result(next), output, None);
            input = next;
        }
        (source == supplied).then_some(())
    }
}
