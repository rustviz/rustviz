//! A drawn end of an owner on a diverging branch can have no text.
//! Change only the existing terminal. Require the exact source branch,
//! NLL occurrence and executable destructor on every cleanup route.
use super::*;
use crate::row_space::RowOf;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;
use rustc_hir as hir;

mod never_call;

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn unwind_marks(
        &self,
        out: &[Proven],
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
        parts: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) {
        let body = self.mir.source.def_id().index.as_u32();
        let mut selected = self.helper_owners(out, nodes, extra, parts);
        for ((owner, place), sites) in &extra.scope_sites {
            if *owner != body || !place.projection.is_empty() {
                continue;
            }
            for &(node, o) in sites {
                let (Some(call), Some(entry)) = (o.exit, o.successor) else {
                    continue;
                };
                if !self.mir[o.at.block].is_cleanup
                    || !self.reachable.contains(&call)
                    || out.iter().any(|p| p.node == node)
                {
                    continue;
                }
                let Some((start, _)) = self.explicit_unwind(call, o.at) else {
                    continue;
                };
                let Some(n) = nodes.get(node).copied() else {
                    continue;
                };
                let token = format!("Drop@{:?}~{entry:?}^{call:?}/{:?}", o.at, place.local);
                if start != entry
                    || n.attribute("data-rv-effect") != Some(token.as_str())
                    || self
                        .unwind_terminal(n, extra, place, o.at, call)
                        .is_none()
                {
                    continue;
                }
                if parts
                    .get_or_insert_with(|| runtime::Replay::new(self))
                    .as_ref()
                    .is_some_and(|rt| rt.unwind_owner(self, o.at, call, place).is_some())
                {
                    selected.insert(node);
                }
            }
        }
        extra.alternatives.unwind_owners.extend(selected);
    }

    fn unwind_terminal(
        &self,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
        id: &PlaceId,
        at: Location,
        call: Location,
    ) -> Option<()> {
        let token = n.attribute("data-rv-mark")?;
        let MarkHandle::Dot { body, leg, row, .. } = MarkHandle::parse(token)? else {
            return None;
        };
        let branch = leg.0.last().map(|(split, arm)| (split.0, *arm));
        marks::variants::owns_dot(n, body, id, extra.columns, None, branch)?;
        let def = self.mir.source.def_id();
        let variable = if n.has_attribute("data-rv-effect") {
            n.attribute("data-rv-var")
        } else {
            // Several bodies in the panel can each have a local named s.
            // The signed handle and registered column above supply identity.
            n.attribute("data-rv-label").or_else(|| n.attribute("data-rv-var"))
        };
        if def.index.as_u32() != body
            || n.attribute("data-rv-event")? != "owner_go_out_of_scope"
            || !n.has_tag_name("circle")
            || self.shadowed.contains(&id.local)
            || variable? != self.named(Place::from(id.local))?.name
        {
            return None;
        }
        let block = if let Some((split, arm)) = branch {
            let owner = self.tcx.local_def_id_to_hir_id(def.as_local()?).owner;
            let hir::Node::Expr(expr) = self
                .tcx
                .hir_owner_nodes(owner)
                .nodes
                .get(hir::ItemLocalId::from_u32(split))?
                .node
            else {
                return None;
            };
            state::arm_body(expr, arm)?.span
        } else {
            if n.has_attribute("data-rv-effect") {
                return None;
            }
            self.only_path_to_helper(call)?;
            self.tcx.hir_body_owned_by(def.as_local()?).value.span
        };
        let span = self.mir.source_info(call).span.source_callsite();
        if block.from_expansion()
            || span.is_dummy()
            || !block.contains(span)
            || self.tcx.row_of(span).0 != row
            || self.tcx.end_row_of(span).0 != row
            || extra.rows.get(&row)?.0 != n.attribute("data-rv-line")?.parse::<usize>().ok()?
        {
            return None;
        }
        let table = self.bwf.location_table.as_ref()?;
        self.bwf
            .input_facts
            .as_ref()?
            .var_dropped_at
            .iter()
            .any(|&(local, q)| local == id.local && table.to_location(q) == at)
            .then_some(())
    }
}

// A successful match guard can release a borrow immediately before
// continue. Here the release is the last drawn point on this arm. The
// continuation may share a Drop with arms that selected other tags.
impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn release_terminals(
        &self,
        proofs: &mut [Proven],
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
        state: &mut state::State<'_, 'tcx>,
    ) {
        if self.extents.jumps.is_empty() {
            return;
        }
        for p in proofs {
            if let Some((at, evidence)) = self.release_drop(p, nodes, extra, state) {
                p.execution.terminal_drop = Some(at);
                p.evidence
                    .push_str(&format!(" | release on continue, {evidence}"));
            }
        }
    }

    fn release_drop(
        &self,
        p: &Proven,
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
        state: &mut state::State<'_, 'tcx>,
    ) -> Option<(Location, String)> {
        let Fact::End {
            loan,
            possible: None,
            ..
        } = p.fact()
        else {
            return None;
        };
        let id = &loan.source.id;
        let local = id.local;
        let n = *nodes.get(p.node)?;
        let MarkWitness::Edge(at, after) = p.domain.witness else {
            return None;
        };
        if !id.projection.is_empty()
            || loan.kind != LoanKind::Shared
            || n.attribute("data-rv-event")? != "static_reacquire"
            || n.attribute("data-rv-effect")?
                != format!("BorrowEnd@{at:?}~{after:?}/loan{}", loan.index?)
            || !self.normal_step(at, after)
            || self.mir[at.block].is_cleanup
        {
            return None;
        }
        let branch = only(self.extents.jumps.iter().filter_map(|&jump| {
            let hir::Node::Expr(e) = self.tcx.hir_node(jump) else {
                return None;
            };
            let hir::ExprKind::Continue(dest) = e.kind else {
                return None;
            };
            dest.target_id.ok()?;
            let hir::Node::Arm(a) = self.tcx.parent_hir_node(jump) else {
                return None;
            };
            let guard = a.guard?;
            if a.body.hir_id != jump
                || a.pat.span.from_expansion()
                || guard.span.from_expansion()
                || e.span.from_expansion()
                || self.tcx.end_row_of(guard.span).0 != self.tcx.row_of(e.span).0
            {
                return None;
            }
            let hir::Node::Expr(m) = self.tcx.parent_hir_node(a.hir_id) else {
                return None;
            };
            let hir::ExprKind::Match(_, arms, hir::MatchSource::Normal) = m.kind else {
                return None;
            };
            let k = arms.iter().position(|x| x.hir_id == a.hir_id)?;
            let line = self.tcx.row_of(e.span).0;
            if n.attribute("data-rv-line")?.parse::<usize>().ok()? != self.rows.get(&line)?.0 {
                return None;
            }
            let branch = (m.hir_id.local_id.as_u32(), k);
            marks::variants::owns_dot(
                n,
                p.domain.body.def_index(),
                id,
                extra.columns,
                Some(at),
                Some(branch),
            )?;
            Some(branch)
        }))?;
        let root = Place::from(local);
        state.whole_incoming(root, after)?;
        let tag = scope_exit::owned_variant(self, local, after)?;
        let mut site = after;
        let mut seen = BTreeSet::new();
        while seen.insert(site) {
            if self.mir[site.block].is_cleanup {
                return None;
            }
            if let Some(stmt) = self.mir[site.block].statements.get(site.statement_index) {
                if !(matches!(stmt.kind, StatementKind::StorageDead(l) if l != local)
                    || matches!(stmt.kind, StatementKind::Nop))
                {
                    return None;
                }
            } else {
                match *self.term(site)? {
                    TerminatorKind::Drop {
                        place,
                        replace: false,
                        ..
                    } if place == root => {
                        let (fact, proof) = state.destruction(
                            self,
                            id,
                            site,
                            false,
                            None,
                            &MarkWitness::Point(Cut::At(site)),
                        )?;
                        if !matches!(
                            fact,
                            Fact::Drop {
                                flag: false,
                                decision: DropDecision::Direct,
                                ..
                            }
                        ) {
                            return None;
                        }
                        return Some((
                            site,
                            format!("arm {branch:?} retains {tag} at {after:?}, {proof}"),
                        ));
                    }
                    TerminatorKind::Goto { .. } => (),
                    _ => return None,
                }
            }
            site = self
                .next
                .get(&site)?
                .iter()
                .copied()
                .find(|&q| self.normal_step(site, q))?;
        }
        None
    }
}
