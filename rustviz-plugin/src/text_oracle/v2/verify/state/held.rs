//! At a loop brace the incoming edge of the next iteration and the
//! normal exhaustion edge need not form a connected interval. Upgrade
//! a binding caption only if the entire source gap is independently
//! covered by a single active reborrow of the argument.
use super::*;
use crate::row_space::RowOf;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

impl<'tcx> State<'_, 'tcx> {
    // The StorageDeads at a for-loop brace carry the brace's actual
    // span. Taking the call site of the desugaring alone moves them
    // back to the header, losing the last gap of the written body.
    fn brace_cuts(
        c: &Compiler<'_, 'tcx>,
        rows: &marks::Rows,
        start: usize,
        stop: usize,
    ) -> Option<BTreeSet<Location>> {
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let block = only(c.tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|h| {
            let rustc_hir::Node::Block(b) = h.node else {
                return None;
            };
            let last = match b.expr {
                Some(tail) => tail.span,
                None => b.stmts.last()?.span,
            };
            if last.from_expansion()
                || b.span.from_expansion()
                || rows.get(&c.tcx.end_row_of(last).0)?.0 != start
                || rows.get(&c.tcx.end_row_of(b.span).0)?.0 != stop
                || last.hi() >= b.span.hi()
            {
                return None;
            }
            let end = c
                .tcx
                .sess
                .source_map()
                .span_to_snippet(b.span.with_lo(last.hi()))
                .ok()?;
            (end.trim() == "}").then_some(b.span)
        }))?;
        let mut points = BTreeSet::new();
        for &at in &c.reachable {
            if c.mir[at.block].is_cleanup {
                continue;
            }
            let a = c.mir.source_info(at).span;
            if a.is_dummy() || !block.contains(a) || rows.get(&c.tcx.end_row_of(a).0)?.0 != start {
                continue;
            }
            for &next in c.next.get(&at).into_iter().flatten() {
                if !c.real_edge(at, next) || c.mir[next.block].is_cleanup {
                    continue;
                }
                let b = c.mir.source_info(next).span;
                if b.is_dummy() || rows.get(&c.tcx.row_of(b).0)?.0 != stop {
                    continue;
                }
                if !block.contains(b)
                    || a.hi() > b.lo()
                    || b.hi() != block.hi()
                    || !matches!(
                        c.mir[next.block].statements.get(next.statement_index)?.kind,
                        StatementKind::StorageDead(_)
                    )
                {
                    return None;
                }
                points.insert(next);
            }
        }
        (!points.is_empty()).then_some(points)
    }

    fn held_reborrow(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        n: Node<'_, '_>,
        requests: &[Request],
        extra: &marks::Extra<'_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> Option<Proven> {
        let Fact::Caption {
            label:
                captions::Label::Holding {
                    place,
                    arm: None,
                    start,
                    stop,
                    ..
                },
        } = p.fact()
        else {
            return None;
        };
        let l = place.id.local;
        let exact = Place::from(l);
        let token = n.attribute("data-rv-mark")?;
        let handle = MarkHandle::parse(token)?;
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            ref leg,
            inactive: None,
            state: Some(ref state),
        } = handle
        else {
            return None;
        };
        let (owner, places) = extra.columns.get(&hash)?;
        if body != p.domain.body.def_index()
            || *owner != body
            || handle.token() != token
            || !leg.0.is_empty()
            || !state.mutable
            || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-kind")? != "line"
            || n.attribute("data-rv-rule")? != "observed"
            || *start + 1 != *stop
            || extra.rows.get(&row)?.0 != *start
            || extra.rows.get(&end)?.0 != *stop
            || places.is_empty()
            || places.iter().any(|x| *x != place.id)
            || place.ty != Category::MutRef
            || !place.id.projection.is_empty()
            || c.named(exact)?.ne(place)
            || c.shadowed.contains(&l)
        {
            return None;
        }
        let brace;
        let points = if let Some(s) = cuts.get(start) {
            s
        } else {
            brace = Self::brace_cuts(c, extra.rows, *start, *stop)?;
            &brace
        };
        let paths = self.paths(l)?;
        for &at in points {
            self.reference_slot(c, exact, &paths, at)?;
            if !Self::initial_parameter(c, l, at) {
                return None;
            }
        }
        let root = c.tcx.mk_place_deref(exact);
        let (k, issue) = only(
            c.bwf
                .borrow_set
                .location_map()
                .iter()
                .enumerate()
                .filter_map(|(k, (&issue, loan))| {
                    (loan.borrowed_place() == root
                        && matches!(loan.kind(), BorrowKind::Mut { .. })
                        && self.active_at_all(c, k, points))
                    .then_some((k, issue))
                }),
        )?;
        let span = c.mir.source_info(issue).span;
        let line = extra.rows.get(&c.tcx.row_of(span).0)?.0;
        if !Self::initial_parameter(c, l, issue)
            || span.is_dummy()
            || span.from_expansion()
            || line > *start
            || !points.iter().all(|&at| {
                c.continuous(k, at)
                    && c.phase_at(k, at) == Some(Phase::Active)
                    && Self::replay_active(c, k, at) == Some(true)
            })
            || !Self::specific_restriction(c, k, &[], points, *start..*stop, cuts)
        {
            return None;
        }
        let witness = MarkWitness::Union(
            points
                .iter()
                .map(|&at| MarkWitness::Point(Cut::Before(at)))
                .collect(),
        );
        let (_, interval) = Self::sampling_points(c, &witness)?;
        let mut lanes = requests.iter().filter(|r| r.node == p.node);
        let mut domain = p.domain.clone();
        if let Some(r) = lanes.next() {
            if lanes.next().is_some()
                || r.domain.body != p.domain.body
                || r.domain.view != View::Borrowck
                || !matches!(&r.question,Question::Access(id) if *id==place.id)
                || Self::lane_origin(c, &r.domain.witness, k).is_none()
            {
                return None;
            }
            domain = r.domain.clone();
        } else {
            domain.mark = MarkRef::Operand(issue);
        }
        let fact = Fact::Access {
            place: place.clone(),
            access: Access::Constraint {
                target: c.named(root)?,
                specific: true,
                mutable: true,
                line,
                loan: k,
                guarded: false,
                through: true,
                entire: true,
            },
            span: interval,
            copy: false,
            owned_type: None,
            holder: None,
            readable_fields: vec![],
            gap: None,
            iterator: false,
            cleanup_holder: None,
        };
        let mut proof = denied::Restriction {
            fact,
            witness,
            evidence: format!(
                "{}; bw{k} at {issue:?} reborrows {root:?} at every cut {points:?}",
                p.evidence
            ),
        }
        .prove(p.node, domain);
        proof.execution.lent_through_slot = true;
        Some(proof)
    }

    pub(in super::super) fn held_reborrows(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        out: &mut [Proven],
        nodes: &[Node<'_, '_>],
        requests: &[Request],
        extra: &marks::Extra<'_>,
        gaps: &mut Vec<Value>,
    ) {
        let mut cuts = None;
        let mut candidates = Vec::new();
        for p in out.iter() {
            if !matches!(&p.fact,Fact::Caption{label:captions::Label::Holding{place,arm:None,..}} if place.ty==Category::MutRef)
            {
                continue;
            }
            let Some(&n) = nodes.get(p.node) else {
                continue;
            };
            if n.attribute("data-rv-state") != Some("revoked_privilege") {
                continue;
            }
            let visible = cuts.get_or_insert_with(|| Self::visible_cuts(c, extra.rows));
            if let Some(proof) = self.held_reborrow(c, p, n, requests, extra, visible) {
                candidates.push(proof)
            }
        }
        if candidates.is_empty() {
            return;
        }
        self.check_restrictions(c, &mut candidates, gaps, extra.rows, nodes, requests);
        self.check_permissions(c, &mut candidates, gaps);
        for proof in candidates {
            if let Some(p) = out.iter_mut().find(|p| p.node == proof.node) {
                *p = proof
            }
        }
    }
}
