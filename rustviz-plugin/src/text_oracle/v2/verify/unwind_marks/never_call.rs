//! A local helper can finish by panicking without spelling the macro
//! at the call site. Never infer an unwind just from the return type.
//! This proves only paint on an already-drawn, unlabelled arm end.
use super::*;

impl<'tcx> Compiler<'_, 'tcx> {
    // On a branchless column, require the unique normal path in this
    // function to reach the call. A branch or a back edge is ambiguous.
    pub(super) fn only_path_to_helper(&self, call: Location) -> Option<()> {
        let mut bb = START_BLOCK;
        let mut seen = BTreeSet::new();
        while seen.insert(bb) {
            if self.mir.terminator_loc(bb) == call {
                return Some(());
            }
            bb = match self.mir[bb].terminator().kind {
                TerminatorKind::Goto { target }
                | TerminatorKind::Call {
                    target: Some(target),
                    ..
                } => target,
                TerminatorKind::FalseUnwind { real_target, .. } => real_target,
                _ => return None,
            };
        }
        None
    }

    // Recognize a direct panic or its one literal-formatting step.
    // Reject loops, indirect calls, exits, and alternative outcomes.
    fn panic_helper(&self, call: Location) -> Option<Location> {
        let TerminatorKind::Call {
            func,
            target: None,
            unwind: UnwindAction::Cleanup(first),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        let def = func.const_fn_def()?.0.as_local()?;
        let span = self.mir.source_info(call).span;
        if span.is_dummy()
            || span.from_expansion()
            || !self.reachable.contains(&call)
            || !matches!(self.tcx.def_kind(def), hir::def::DefKind::Fn)
                && (!matches!(self.tcx.def_kind(def), hir::def::DefKind::AssocFn)
                    || self.tcx.inherent_impl_of_assoc(def.to_def_id()).is_none())
        {
            return None;
        }
        // An extern declaration also has DefKind::Fn. Its return
        // type cannot tell us that the call unwinds.
        if !crate::portable::has_body(self.tcx, def) {
            return None;
        }
        let body = &crate::portable::get_body_with_borrowck_facts(self.tcx, def).body;
        if !body.return_ty().is_never() {
            return None;
        }
        let start = body.terminator_loc(START_BLOCK);
        let panic = if let TerminatorKind::Call {
            func,
            args,
            destination,
            target: Some(next),
            ..
        } = &body[START_BLOCK].terminator().kind
        {
            let [literal] = args.as_ref() else {
                return None;
            };
            let constructor = func.const_fn_def()?.0;
            let ty = destination.ty(body, self.tcx).ty;
            if !matches!(literal.node, Operand::Constant(_))
                || !self
                    .tcx
                    .is_lang_item(ty.ty_adt_def()?.did(), hir::LangItem::FormatArguments)
                || self.tcx.crate_name(constructor.krate).as_str() != "core"
                || !matches!(
                    self.tcx.item_name(constructor).as_str(),
                    "from_str" | "from_str_nonconst"
                )
            {
                return None;
            }
            body.terminator_loc(*next)
        } else {
            start
        };
        classify::panic_action(self.tcx, body, panic).then(|| first.start_location())
    }

    pub(super) fn helper_owners(
        &self,
        out: &[Proven],
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
        parts: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) -> BTreeSet<usize> {
        let mut selected = BTreeSet::new();
        let mut calls = BTreeMap::<_, Vec<_>>::new();
        for (bb, data) in self.mir.basic_blocks.iter_enumerated() {
            if data.is_cleanup
                || !matches!(
                    data.terminator().kind,
                    TerminatorKind::Call { target: None, .. }
                )
            {
                continue;
            }
            let at = self.mir.terminator_loc(bb);
            if !self.reachable.contains(&at) {
                continue;
            }
            let row = self
                .tcx
                .row_of(self.mir.source_info(at).span.source_callsite())
                .0;
            calls.entry(row).or_default().push(at);
        }
        if calls.is_empty() {
            return selected;
        }
        let owner = self.mir.source.def_id().index.as_u32();
        for (node, &n) in nodes.iter().enumerate() {
            if n.attribute("data-rv-event") != Some("owner_go_out_of_scope")
                || n.has_attribute("data-rv-effect")
                || !n.has_tag_name("circle")
                || out.iter().any(|p| p.node() == node)
            {
                continue;
            }
            let Some(MarkHandle::Dot {
                body, hash, row, ..
            }) = n.attribute("data-rv-mark").and_then(MarkHandle::parse)
            else {
                continue;
            };
            if body != owner {
                continue;
            }
            let Some([call]) = calls.get(&row).map(Vec::as_slice) else {
                continue;
            };
            let Some([id]) = extra
                .columns
                .get(&hash)
                .map(|(_, places)| places.as_slice())
            else {
                continue;
            };
            if !id.projection.is_empty() {
                continue;
            }
            let Some(first) = self.panic_helper(*call) else {
                continue;
            };
            let mut drops = self
                .mir
                .basic_blocks
                .iter_enumerated()
                .filter_map(|(b, block)| {
                    if !block.is_cleanup {
                        return None;
                    }
                    let TerminatorKind::Drop {
                        place,
                        replace: false,
                        ..
                    } = block.terminator().kind
                    else {
                        return None;
                    };
                    if place.as_local() != Some(id.local) {
                        return None;
                    }
                    let at = self.mir.terminator_loc(b);
                    self.destruction_route(Some(*call), Some(first), at)?;
                    Some(at)
                });
            let Some(at) = drops.next() else { continue };
            if drops.next().is_some() || self.unwind_terminal(n, extra, id, at, *call).is_none() {
                continue;
            }
            if parts
                .get_or_insert_with(|| runtime::Replay::new(self))
                .as_ref()
                .is_some_and(|rt| rt.helper_drop(self, at, *call, id).is_some())
            {
                selected.insert(node);
            }
        }
        selected
    }
}
