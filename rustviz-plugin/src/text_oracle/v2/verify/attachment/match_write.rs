//! An assignment after a match has the span of its left operand.
//! The write and all the values installed by it belong to the closing
//! dot. Require the very same Init on the dot, including the MIR local.
use super::*;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

impl Compiler<'_, '_> {
    // The route of a handed-off component can end long after its
    // selected operand. Qualify that operand only when the assignment
    // and its selecting match have the same HIR extent.
    pub(in super::super) fn match_selection(&self, p: &Proven, at: Location) -> Option<()> {
        let Fact::Handoff { delivery } = p.fact() else {
            return None;
        };
        if !matches!(&delivery.destination, Recipient::Binding { .. })
            || delivery.selector.and_then(|i| delivery.selection.get(i)) != Some(&at)
            || p.capture.is_some()
            || p.execution.cleanup_only
        {
            return None;
        }
        let write = self.mir.source_info(p.delivery()?).span;
        let operand = self.mir.source_info(at).span.source_callsite();
        if operand.is_dummy() || operand.is_empty() || write.is_dummy() || write.from_expansion() {
            return None;
        }
        only(
            self.extents
                .match_writes
                .iter()
                .filter(|(lhs, rhs)| lhs.source_equal(write) && rhs.contains(operand)),
        )
        .map(|_| ())
    }

    fn match_write_target(
        &self,
        p: &Proven,
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
    ) -> Option<(usize, usize, usize)> {
        let root = match p.fact() {
            Fact::Store { dest, .. } => &dest.id,
            Fact::Handoff { delivery } => match &delivery.destination {
                Recipient::Binding { root, dest } if root.contains(&dest.id) => root,
                _ => return None,
            },
            _ => return None,
        };
        let MarkRef::Operand(store) = p.domain.mark else {
            return None;
        };
        let through = root.projection == [crate::facts::EndProjection::Deref]
            && matches!(
                self.mir.local_decls[root.local].ty.kind(),
                ty::Ref(_, _, Mutability::Mut)
            );
        if !root.projection.is_empty() && !through
            || p.capture.is_some()
            || p.execution.cleanup_only
            || !self.reachable.contains(&store)
            || self.mir[store.block].is_cleanup
            || !matches!(p.domain.witness, MarkWitness::Point(Cut::At(q)) if q==store)
            || p.delivery()? != store
        {
            return None;
        }
        let (dst, Rvalue::Use(Operand::Move(tmp) | Operand::Copy(tmp))) = self.assignment(store)?
        else {
            return None;
        };
        let src = tmp.as_local()?;
        if PlaceId::new(self.tcx, *dst) != *root
            || src == root.local
            || !self.mir.local_decls[root.local].is_user_variable()
            || self.mir.local_decls[src].is_user_variable()
        {
            return None;
        }
        let span = self.mir.source_info(store).span;
        if span.is_dummy() || span.from_expansion() {
            return None;
        }
        let &(lhs, rhs) = only(
            self.extents
                .match_writes
                .iter()
                .filter(|(s, _)| s.source_equal(span)),
        )?;
        let open = extra.rows.get(&self.tcx.row_of(lhs).0)?.0;
        let close = self.tcx.end_row_of(rhs).0;
        let finish = extra.rows.get(&close)?.0;
        let body = p.domain.body.def_index();
        // `written_row` can already have found the closing row, but not
        // necessarily the dot with this very Init.
        let line = extra.source_line(p.node, body)?;
        if finish <= open || line != open && line != finish {
            return None;
        }
        let column = PlaceId::new(self.tcx, Place::from(root.local));
        let effect = format!("Init@{store:?}/{dst:?}");
        let index = only(nodes.iter().enumerate().filter_map(|(i, n)| {
            if n.attribute("data-rv-kind")? != "dot"
                || n.attribute("data-rv-line")?.parse::<usize>().ok()? != finish
                || !n
                    .attribute("data-rv-effect")?
                    .split_whitespace()
                    .any(|e| e == effect)
            {
                return None;
            }
            let events = n
                .attribute("data-rv-event")?
                .split_whitespace()
                .collect::<BTreeSet<_>>();
            let closing = if through {
                "write_through_ref"
            } else {
                "branch_join"
            };
            if !events.contains("acquire") || !events.contains(closing) {
                return None;
            }
            let token = n.attribute("data-rv-mark")?;
            let handle = MarkHandle::parse(token)?;
            if handle.token() != token {
                return None;
            }
            let MarkHandle::Dot {
                body: owner,
                hash,
                row,
                at,
                ..
            } = handle
            else {
                return None;
            };
            let (registered, places) = extra.columns.get(&hash)?;
            (owner == body
                && *registered == body
                && row == close
                && n.attribute("data-hash")?.parse::<u64>().ok()? == hash
                && places.as_slice() == std::slice::from_ref(&column)
                && at.contains(&store))
            .then_some(i)
        }))?;
        Some((index, open, finish))
    }

    pub(in super::super) fn match_writes(
        &self,
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
        proofs: &mut [Proven],
    ) {
        if self.extents.match_writes.is_empty() {
            return;
        }
        for p in proofs {
            if let Some((index, open, close)) = self.match_write_target(p, nodes, extra) {
                p.placed(index);
                p.execution.match_write = Some((open, close));
                p.evidence.push_str(&format!(
                    " | assignment from match on L{open}, Init on closing dot L{close}"
                ));
            }
        }
    }
}
