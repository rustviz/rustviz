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

    // Stop at a public issue or a call. The last component
    // identifies the base local of a public reborrow. Its region
    // must meet the preceding installation in that local.
    fn supplier(
        &self,
        mut local: usize,
        expected: Option<usize>,
        before: usize,
    ) -> Option<(Origin, usize, Option<usize>)> {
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
                    if step.field.is_some()
                        || issues.next().is_some()
                        || self.instructions.points.get(issue) != Some(&p.defined)
                    {
                        return None;
                    }
                    return Some((Origin::Issue(issue), from, Some(base)));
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

    // One selected installation, in contrast to the obligations
    // collected from all transfers. The instruction bound falls on
    // every step, including when a source local was assigned twice.
    pub(in crate::steps) fn returned_issues(&self, expected: Origin) -> Option<BTreeMap<Id, Slot>> {
        let [dest, promise] = self.promise?;
        let head = self.supplier(0, Some(dest), usize::MAX)?;
        if head.0 != expected {
            return None;
        }
        let mut pending = vec![(head, usize::MAX)];
        let mut issues = BTreeMap::new();
        let mut seen = BTreeSet::new();
        let d = &self.instructions;
        while let Some(((origin, from, base), before)) = pending.pop() {
            match origin {
                Origin::Parameter(_) => {
                    if !sources(&self.assumptions, promise).contains(&from)
                        && !sources(&self.assumptions, 0).contains(&from)
                    {
                        return None;
                    }
                }
                Origin::Literal | Origin::Element(_) => {}
                Origin::Issue(k) => {
                    let local = base?;
                    let at = *d.points.get(k)?;
                    let (&slot, _) = d.named.iter().find(|&(_, &l)| l == local)?;
                    if at >= before || issues.insert(k, slot).is_some_and(|old| old != slot) {
                        return None;
                    }
                    pending.push((self.supplier(local, Some(from), at)?, at));
                }
                Origin::Result(call) => {
                    let at = *d.points.get(call)?;
                    if at >= before {
                        return None;
                    }
                    if !seen.insert(call) {
                        continue;
                    }
                    let mut calls = self.instances.iter().filter(|a| a.call == call);
                    let instance = calls.next()?;
                    if calls.next().is_some()
                        || instance.result != Some(from)
                        || d.path.get(at.checked_sub(1)?) != Some(&instance.at)
                    {
                        return None;
                    }
                    let required = sources(&instance.outlives, from);
                    let fixed = sources(&instance.outlives, 0);
                    for formal in self.formals.iter().filter(|p| p.call == call) {
                        if !required.contains(&formal.region) || fixed.contains(&formal.region) {
                            continue;
                        }
                        let Some(local) = formal.local() else {
                            continue;
                        };
                        if formal.at != instance.at {
                            return None;
                        }
                        let source = self.supplier(local, None, at)?;
                        // Every input has a formal. Only a public
                        // loan needs an entry in the waiting set.
                        let mut operands = self.arguments.iter().filter(|&(_, &l)| l == local);
                        if let Some((&operand, _)) = operands.next() {
                            if operands.next().is_some()
                                || operand >= call
                                || *d.points.get(operand)? >= at
                            {
                                return None;
                            }
                        } else if matches!(source.0, Origin::Issue(_)) {
                            return None;
                        }
                        pending.push((source, at));
                    }
                }
            }
        }
        Some(issues)
    }

    #[cfg(test)]
    pub(super) fn returned_view(&self, slot: Slot, issue: Id, call: Id) -> bool {
        self.returned_issues(Origin::Result(call))
            .is_some_and(|v| v.get(&issue) == Some(&slot))
    }

    pub(in crate::steps) fn returned_parameter(&self, slot: Slot, issue: Id) -> bool {
        self.returned_issues(Origin::Issue(issue))
            .is_some_and(|v| v.get(&issue) == Some(&slot))
    }
}
