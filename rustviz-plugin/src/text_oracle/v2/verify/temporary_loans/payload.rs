//! The match can copy a reference out of its arm, then format the
//! chosen reference after a join. Qualify that interval at its issue.
//! The other input to the join need never have issued the reborrow.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    fn format_args_call(&self, at: Location) -> bool {
        let Some(TerminatorKind::Call { args, .. }) = self.term(at) else {
            return false;
        };
        args.iter().any(|a| {
            a.node.ty(self.mir, self.tcx).ty_adt_def().is_some_and(|d| {
                self.tcx
                    .is_lang_item(d.did(), rustc_hir::LangItem::FormatArguments)
            })
        })
    }

    pub(super) fn print_after_arm(
        &self,
        p: &Proven,
        issue: Location,
        from: Location,
        mac: &str,
    ) -> Option<()> {
        // Formulae like "the call in println!" cannot distinguish
        // multiple prints in the interval. Require a single formatter.
        if !self.reachable.contains(&issue)
            || !matches!(mac, "print" | "println" | "eprint" | "eprintln")
            || !self.format_args_call(from)
            || p.cue().is_none()
        {
            return None;
        }
        let (split, leg) = p.arm?;
        let Cue::Enum {
            source,
            selected,
            choice: Choice::Variant(_),
            ..
        } = self.single_cue(split, leg)?
        else {
            return None;
        };
        self.run(leg, issue)?;
        let (out, Rvalue::Ref(_, BorrowKind::Shared, payload)) = self.assignment(issue)? else {
            return None;
        };
        let [ProjectionElem::Deref, ProjectionElem::Downcast(_, variant), ProjectionElem::Field(..)] =
            payload.projection.as_slice()
        else {
            return None;
        };
        let input = self.tcx.mk_place_deref(Place::from(payload.local));
        let adt = input.ty(self.mir, self.tcx).ty.ty_adt_def()?;
        if source != PlaceId::new(self.tcx, input)
            || !adt.is_enum()
            || adt.variant(*variant).def_id != selected
            || self.definitions.get(&out.as_local()?)?.as_slice() != [issue]
        {
            return None;
        }
        // The selected arm must actually pass on the reference. A
        // reborrow into a common match result has a separate start
        // on the binding. Keep that start next to the receipt. Only
        // follow a reborrow through a uniquely defined intermediate
        // that is transferred to its holder before the join.
        let mut carried = false;
        let mut at = issue;
        for _ in 0..self.next.len() {
            if at == from {
                return carried.then_some(());
            }
            if self.format_args_call(at) {
                return None;
            }
            let &[to] = self.next.get(&at)?.as_slice() else {
                return None;
            };
            if at != issue
                && self
                    .raw
                    .mir
                    .steps
                    .get(&loc(at))?
                    .uses
                    .contains(&out.local.as_u32())
            {
                if carried {
                    return None;
                }
                let (target, value) = self.assignment(at)?;
                match value {
                    Rvalue::Use(Operand::Copy(src)) if src == out => {}
                    Rvalue::Ref(_, BorrowKind::Shared, src)
                        if src.local == out.local
                            && src.projection.as_slice() == [ProjectionElem::Deref]
                            && self.definitions.get(&target.as_local()?)?.as_slice() == [at] =>
                    {
                        let (holder, Rvalue::Use(Operand::Move(arg))) = self.assignment(to)? else {
                            return None;
                        };
                        if arg != target || self.named(*holder)?.ty != Category::SharedRef {
                            return None;
                        }
                    }
                    _ => return None,
                }
                carried = true;
            }
            if !carried && self.prev.get(&to)?.as_slice() != [at] {
                return None;
            }
            at = to;
        }
        None
    }

    // Reconstruct the selected path backwards. Only the predecessor
    // reached on a straight run from this issue can justify the join.
    // Each visited point must still be inside rustc's inferred region.
    pub(super) fn check_payload_path(&self, p: &Proven, h: &Interval) -> Option<()> {
        let Limit::Payload { mac, .. } = &h.limit else {
            return None;
        };
        if p.domain.witness != MarkWitness::Point(Cut::At(h.issue)) {
            return None;
        }
        self.print_after_arm(p, h.issue, h.from, mac)?;
        let points = self.raw.regions.get(&h.loan.region)?;
        let mut at = h.from;
        let mut merged = false;
        for _ in 0..self.next.len() {
            if !points.contains(&loc(at)) {
                return None;
            }
            if at == h.issue {
                return merged.then_some(());
            }
            let prev = match self.prev.get(&at)?.as_slice() {
                [one] => *one,
                incoming if !merged => {
                    let mut ways = incoming
                        .iter()
                        .copied()
                        .filter(|&x| self.straight(h.issue, x).is_some());
                    let path = ways.next()?;
                    if ways.next().is_some() {
                        return None;
                    }
                    merged = true;
                    path
                }
                _ => return None,
            };
            if self.next.get(&prev)?.as_slice() != [at] || !self.real_edge(prev, at) {
                return None;
            }
            at = prev;
        }
        None
    }
}
