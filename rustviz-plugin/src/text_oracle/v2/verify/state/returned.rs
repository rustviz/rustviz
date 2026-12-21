//! A stroke below a method's closing row can retain the reservation
//! selected for its caption. The caption explains the earlier borrow.
//! Before making the stroke solid, sample the state on the normal
//! successor through the first step on the next displayed row.
use super::*;
use crate::row_space::RowOf;
use roxmltree::Node;

impl<'tcx> State<'_, 'tcx> {
    fn after_method(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &Proven,
        node: Node<'_, '_>,
        rows: &marks::Rows,
    ) -> Option<Location> {
        let done = p.execution.completed_method.as_ref()?;
        let Fact::Access {
            place,
            access:
                Access::Contact {
                    target,
                    mutable: true,
                    via: None,
                    pattern: false,
                    loan: k,
                    ..
                },
            ..
        } = &p.fact
        else {
            return None;
        };
        let l = place.id.local;
        let normal = done.normal;
        let call = done.call;
        let (&issue, data) = c.bwf.borrow_set.location_map().get_index(*k)?;
        let loan = c.kind(*k)?;
        let start = node.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let end = node.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if node.attribute("data-rv-kind") != Some("line")
            || !node.attribute("data-rv-leg").unwrap_or("").is_empty()
            || node.attribute("data-rv-state") != Some("partial_privilege")
            || end <= start
            || p.capture.is_some()
            || p.arm.is_some()
            || place != target
            || place.ty != Category::Value
            || !place.id.projection.is_empty()
            || !c.mir.local_decls[l].mutability.is_mut()
            || !c.names.contains_key(&l)
            || data.borrowed_place().as_local() != Some(l)
            || loan.source.id != place.id
            || !matches!(data.activation_location(),TwoPhaseActivation::ActivatedAt(at) if at==call)
            || !c.real_edge(call, normal)
            || c.mir[normal.block].is_cleanup
            || c.prev.get(&normal)?.as_slice() != [call]
            || !c.ends(issue, &loan, call, normal)
            || !self.in_scope(*k, call, false)
            || self.in_scope(*k, normal, false)
            || rows
                .get(&c.tcx.end_row_of(c.mir.source_info(call).span).0)?
                .0
                != start
        {
            return None;
        }
        let paths = self.paths(l)?;
        let block = &c.mir[normal.block];
        for i in 0..=block.statements.len() {
            let q = Location {
                block: normal.block,
                statement_index: i,
            };
            self.dead.seek_before_primary_effect(q);
            self.seek(q, false);
            if !c.reachable.contains(&q)
                || self.dead.get().contains(l)
                || paths
                    .iter()
                    .any(|&j| !self.init.get().contains(j) || self.uninit.get().contains(j))
                || self.loans.get().iter().any(|j| {
                    c.bwf
                        .borrow_set
                        .location_map()
                        .get_index(j.index())
                        .is_none_or(|(_, data)| data.borrowed_place().local == l)
                })
            {
                return None;
            }
            let site = c.mir.source_info(q).span;
            if site.is_dummy() || site.from_expansion() {
                return None;
            }
            let row = rows.get(&c.tcx.row_of(site).0)?.0;
            if row == end {
                let interval = MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(call, normal),
                    to: vec![Cut::Before(q)],
                    avoid: vec![],
                    arms: vec![],
                };
                let (fact, _) = self.access(c, &place.id, &interval)?;
                return matches!(fact,Fact::Access{place:ref name,access:Access::Read,..} if name==place).then_some(q);
            }
            // Include only the retirement of temporaries and unit
            // returns. A use, new loan, assignment to the owner or
            // intervening terminator needs its own analysis.
            let statement = block.statements.get(i)?;
            match &statement.kind {
                StatementKind::StorageDead(other)
                    if *other != l && !c.mir.local_decls[*other].is_user_variable() => {}
                StatementKind::Assign(assign)
                    if assign.0.as_local() == Some(RETURN_PLACE)
                        && c.mir.return_ty().is_unit()
                        && matches!(assign.1, Rvalue::Use(Operand::Constant(_))) => {}
                _ => return None,
            }
        }
        None
    }

    pub(in super::super) fn returned_owners(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        out: &mut [Proven],
        nodes: &[Node<'_, '_>],
        rows: &marks::Rows,
    ) {
        for p in out {
            if p.execution.completed_method.is_none() {
                continue;
            }
            let Some(&node) = nodes.get(p.node) else {
                continue;
            };
            if let Some(end) = self.after_method(c, p, node, rows) {
                p.execution.owner_after_call = Some(end);
                p.evidence.push_str(&format!("; owner initialized and free of loans from normal return through Before({end:?})"));
            }
        }
    }
}
