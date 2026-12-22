//! A branch label identifies a path, but cannot establish a permission.
//! Query the exact entry or exit in the compiler for restricted pieces
//! that could not be established from the generic layout span.
use super::*;
use crate::row_space::RowOf;
use roxmltree::Node;
use rustc_hir::{self as hir, ExprKind, LoopSource};
mod closing;
mod temporary;

fn while_test<'tcx>(
    e: &'tcx hir::Expr<'tcx>,
) -> Option<(&'tcx hir::Expr<'tcx>, &'tcx hir::Expr<'tcx>)> {
    let ExprKind::Loop(block, _, LoopSource::While, _) = e.kind else {
        return None;
    };
    let ExprKind::If(test, body, Some(_)) = block.expr?.kind else {
        return None;
    };
    let test = match test.kind {
        ExprKind::DropTemps(t) => t,
        _ => test,
    };
    (!e.span.from_expansion() && e.span.contains(test.span) && e.span.contains(body.span))
        .then_some((test, body))
}

pub(super) struct Restriction {
    pub(super) fact: Fact,
    pub(super) witness: MarkWitness,
    pub(super) evidence: String,
}

impl Restriction {
    pub(super) fn prove(self, node: usize, mut domain: Domain) -> Proven {
        let restriction = self;
        domain.window = if matches!(
            restriction.witness,
            MarkWitness::Point(_) | MarkWitness::Edge(..)
        ) {
            Window::At
        } else {
            Window::Throughout
        };
        domain.witness = restriction.witness;
        Proven {
            node,
            domain,
            fact: restriction.fact,
            evidence: restriction.evidence,
            context: vec![],
            route: vec![],
            execution: Default::default(),
            last_read: None,
            contrast: None,
            both: None,
            approach: None,
            departure: None,
            arm: None,
            cue: None,
            expansion: None,
            capture: None,
            order: (0, 0, 0),
        }
    }
}

impl<'tcx> State<'_, 'tcx> {
    fn conditional_temporary(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
    ) -> Option<Restriction> {
        use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
        let Question::Access(id) = &r.question else {
            return None;
        };
        if !id.projection.is_empty()
            || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-state")? != "full_privilege_uninit"
            || !matches!(n.attribute("data-rv-rule")?, "observed" | "loan_end" | "latch")
            || (n.attribute("data-rv-rule")? == "latch" && !matches!(r.domain.witness, MarkWitness::Point(Cut::Before(_)) | MarkWitness::Union(_)))
            || !matches!(n.attribute("data-rv-kind")?, "line" | "branch_line")
        {
            return None;
        }
        let l = id.local;
        let MarkHandle::Stroke { hash, body, .. } =
            MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        let (owner, ids) = extra.columns.get(&hash)?;
        if *owner != body
            || body != c.mir.source.def_id().index.as_u32()
            // A synthetic header and the MIR column registry can
            // both supply this same local. Reject any other place.
            || ids.is_empty() || ids.iter().any(|place|place!=id)
            || c.mir.local_kind(l) != rustc_middle::mir::LocalKind::Temp
            || c.mir.local_decls[l].is_user_variable()
            || c.names.contains_key(&l)
            || c.iterators.contains(&l)
            || c.mir.local_decls[l].ty.is_ref()
            || self.md.moves.iter().any(|m| {
                // MoveData also kills a local at StorageDead.
                // That instruction ends storage without consuming
                // the value, and terminates our traversal below.
                self.md.move_paths[m.path].place.local == l
                    && !matches!(c.mir[m.source.block].statements.get(m.source.statement_index)
                            .map(|s|&s.kind),Some(StatementKind::StorageDead(q)) if *q==l)
            })
        {
            return None;
        }
        let &[def] = c.definitions.get(&l)?.as_slice() else {
            return None;
        };
        let exact = Place::from(l);
        if !c.assignment(def).is_some_and(|(p, _)| *p == exact)
            && !matches!(c.term(def),Some(TerminatorKind::Call{destination,target:Some(_),..}) if *destination==exact)
        {
            return None;
        }
        let path = *self.field_paths(exact)?.first()?;
        let (run, span) = Self::sampling_points(c, &r.domain.witness)?;
        // Maybe-uninitialized alone cannot distinguish a skipped
        // creation from an earlier use. Demand both histories for
        // every cut. A storage end or a Drop kills this activation.
        let mut todo = vec![(START_BLOCK.start_location(), false)];
        let mut seen = BTreeSet::new();
        while let Some((at, mut created)) = todo.pop() {
            if !seen.insert((at, created)) {
                continue;
            }
            if at == def {
                created = true
            } else if matches!(c.term(at),Some(TerminatorKind::Drop{place,..}) if place.local==l)
                || matches!(c.mir[at.block].statements.get(at.statement_index).map(|s|&s.kind),Some(StatementKind::StorageDead(p)) if *p==l)
            {
                continue;
            }
            for &to in c.next.get(&at).into_iter().flatten() {
                if c.real_edge(at, to) && !c.mir[to.block].is_cleanup {
                    todo.push((to, created))
                }
            }
        }
        if run.is_empty()
            || !run.iter().all(|&at| {
                self.seek(at, false);
                self.dead.seek_before_primary_effect(at);
                self.dead.get().contains(l)
                    && self.init.get().contains(path)
                    && self.uninit.get().contains(path)
                    && seen.contains(&(at, true))
                    && seen.contains(&(at, false))
            })
        {
            return None;
        }
        let place = Named {
            components: vec![],
            id: id.clone(),
            name: "this temporary".into(),
            ty: Category::Value,
        };
        let fact = Fact::Access {
            iterator: false,
            place,
            span,
            access: Access::ConditionalTemporary,
            copy: false,
            holder: None,
            cleanup_holder: None,
            readable_fields: vec![],
            owned_type: None,
            gap: None,
        };
        Some(Restriction{fact,witness:r.domain.witness.clone(),evidence:format!("only definition of {id:?} at {def:?}, no move, live creation and bypass both reach {} cuts",run.len())})
    }

    // The drawn break path occupies the same rows as the rest of the
    // loop. Its first instruction must be this HIR break. Check each
    // normal continuation up to the first post-loop gap in addition
    // to the entire supplied interval. Backedges cannot enter it.
    pub(super) fn denied_break(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        proof: &mut Proven,
        n: Node<'_, '_>,
        boundaries: &[(usize, usize, Location)],
    ) -> Option<()> {
        let Fact::Access {
            place,
            access: denial @ (Access::Moved { possible: true } | Access::Unavailable),
            ..
        } = &proof.fact
        else {
            return None;
        };
        let MarkWitness::DrawnSpan {
            from: Cut::Before(start),
            to,
            ..
        } = &proof.domain.witness
        else {
            return None;
        };
        if n.attribute("data-rv-kind")? != "branch_line"
            || n.attribute("data-rv-rule")? != "loop_exit"
            || proof.arm.is_some()
            || proof.cue.is_some()
        {
            return None;
        }
        let lo = n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi = n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let nodes = &c.tcx.hir_owner_nodes(owner).nodes;
        let span = c.mir.source_info(*start).span;
        let ExprKind::Break(dest, None) = only(nodes.iter().filter_map(|v| {
            let hir::Node::Expr(e) = v.node else {
                return None;
            };
            (e.span == span && matches!(e.kind, ExprKind::Break(..))).then_some(e)
        }))?
        .kind
        else {
            return None;
        };
        let hir::Node::Expr(e) = c.tcx.hir_node(dest.target_id.ok()?) else {
            return None;
        };
        // The entire loop can be inside a selected arm. Its break
        // cannot describe a neighbouring arm or a later shared tail.
        let enclosing = if !n.attribute("data-rv-leg")?.is_empty() {
            let (outer, index) = arrivals::written_branch(c, n)?;
            let arm = arrivals::body_of(outer, index)?.span;
            if arm.is_dummy() || arm.from_expansion() || !arm.contains(e.span) {
                return None;
            }
            Some(arm)
        } else {
            None
        };
        if !matches!(e.kind, ExprKind::Loop(_, _, LoopSource::Loop, _))
            || span.from_expansion()
            || e.span.from_expansion()
            || !e.span.contains(span)
            || c.rows.get(&c.tcx.row_of(span).0)?.0 != lo
            || c.rows.get(&c.tcx.end_row_of(e.span).0)?.0 != hi
        {
            return None;
        }
        let (_, _, head) = only(boundaries.iter().copied().filter(|&(a, b, head)| {
            a <= lo
                && lo < hi
                && b == hi
                && e.span
                    .contains(c.mir.source_info(head).span.source_callsite())
        }))?;
        let (run, _) = Self::sampling_points(c, &proof.domain.witness)?;
        let exact = Self::product_place(c, &place.id)?;
        let paths = self.field_paths(exact)?;
        if !run.contains(start)
            || !run.iter().all(|&at| {
                c.beyond_loop(head, at)
                    && self.sample(c, exact, &paths, at).as_ref() == Some(denial)
            })
        {
            return None;
        }
        // A loop in tail position can jump straight to the enclosing
        // match join. The other arm bypasses this loop. Require the
        // only normal arrival from our arm to be this very break and
        // recheck the same denial on both sides of its inert Goto.
        let (stop, outside) = if let Some(q) = c.after_break(head, &run) {
            (q, q)
        } else {
            let arm = enclosing?;
            let [Cut::Before(q)] = to.as_slice() else {
                return None;
            };
            let TerminatorKind::Goto { target } = c.term(*q)? else {
                return None;
            };
            let z = target.start_location();
            let after = c.mir.source_info(z).span;
            if !run.contains(q)
                || !c.real_edge(*q, z)
                || after.is_dummy()
                || after.from_expansion()
                || after.lo() < arm.hi()
                || Self::arm_ends(c, arm, z)? != BTreeSet::from([*q])
                || self.sample(c, exact, &paths, z).as_ref() != Some(denial)
            {
                return None;
            }
            (*q, z)
        };
        let mut at = *start;
        let mut seen = BTreeSet::new();
        while at != stop {
            if !seen.insert(at) || !run.contains(&at) {
                return None;
            }
            at = only(
                c.next
                    .get(&at)?
                    .iter()
                    .copied()
                    .filter(|&dest| c.real_edge(at, dest) && !c.mir[dest.block].is_cleanup),
            )?;
        }
        proof.cue = Some(Cue::LoopExit {
            repeat: format!("{head:?}"),
            operation: format!("{outside:?}"),
        });
        proof.evidence.push_str(&format!(
            ", explicit break {start:?}, HIR loop {:?}, through {stop:?}",
            e.hir_id
        ));
        if stop != outside {
            proof.evidence.push_str(&format!(" to shared {outside:?}"));
        }
        Some(())
    }

    // Generic access rejects reused source names. Here require one
    // distinct header and independently resolve the HIR declarations
    // of *both* the selected local and its competitors.
    pub(in super::super) fn distinct_column_denial(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        id: &PlaceId,
        r: &Request,
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
    ) -> Option<(Fact, String, MarkWitness)> {
        let node = *nodes.get(r.node)?;
        if !c.shadowed.contains(&id.local)
            || !id.projection.is_empty()
            || !matches!(node.attribute("data-rv-kind"), Some("branch_line" | "line"))
            || node.has_attribute("data-rv-part")
            || node.attribute("data-rv-state")? != "full_privilege_uninit"
            || !matches!(
                node.attribute("data-rv-rule")?,
                "exit" | "observed" | "observed exit"
            )
        {
            return None;
        }
        use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
        let MarkHandle::Stroke { hash, body, .. } =
            MarkHandle::parse(node.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        if body != r.domain.body.def_index()
            || node
                .descendants()
                .filter_map(|e| e.attribute("data-hash"))
                .any(|h| h.parse::<u64>().ok() != Some(hash))
        {
            return None;
        }
        let (body, ids) = extra.columns.get(&hash)?;
        if *body != c.mir.source.def_id().index.as_u32()
            || ids.as_slice() != std::slice::from_ref(id)
        {
            return None;
        }
        let captions::Label::Column { place, .. } = c.column_label(node, hash, id, false)? else {
            return None;
        };
        let exact = Self::product_place(c, id)?;
        let decl = c.declaration(id.local)?;
        let mut peers = vec![];
        for &other in c.names.keys() {
            if other == id.local
                || c.raw.mir.names.get(&other.as_u32()) != c.raw.mir.names.get(&id.local.as_u32())
            {
                continue;
            }
            let peer = c.declaration(other)?;
            if peer.id == decl.id
                || peer.column == decl.column
                || peer.ident.name != decl.ident.name
                || c.names[&other] == place.name && !c.different_headers(id.local, other)
            {
                return None;
            }
            peers.push(peer.id);
        }
        if peers.is_empty() || c.named(exact)? != place {
            return None;
        }
        let mut witness = r.domain.witness.clone();
        // Stop before the side-effect free jump from this arm. The
        // common suffix may include another variant and another move.
        if let MarkWitness::DrawnSpan {
            from,
            to,
            avoid,
            arms,
        } = &r.domain.witness
        {
            let [Cut::Before(z)] = to.as_slice() else {
                return None;
            };
            if c.prev.get(z)?.len() > 1 && node.attribute("data-rv-kind") == Some("branch_line") {
                let a = match from {
                    Cut::OnEdge(a, b) if b == z && c.real_edge(*a, *b) => *a,
                    _ => {
                        let (run, _) = Self::sampling_points(c, &r.domain.witness)?;
                        only(
                            c.prev
                                .get(z)?
                                .iter()
                                .copied()
                                .filter(|&a| c.real_edge(a, *z) && run.contains(&a)),
                        )?
                    }
                };
                if !matches!(c.term(a),Some(TerminatorKind::Goto{target}) if target.start_location()==*z)
                {
                    return None;
                }
                witness = if *from == Cut::OnEdge(a, *z) {
                    MarkWitness::Point(Cut::Before(a))
                } else {
                    MarkWitness::DrawnSpan {
                        from: *from,
                        to: vec![Cut::Before(a)],
                        avoid: avoid.clone(),
                        arms: arms.clone(),
                    }
                };
            }
        }
        let (run, span) = Self::sampling_points(c, &witness)?;
        let paths = self.field_paths(exact)?;
        let access = self.sample(c, exact, &paths, *run.first()?)?;
        if !matches!(
            access,
            Access::Moved { .. } | Access::Partial { .. } | Access::PartMoved { .. }
        ) || !run
            .iter()
            .all(|&at| self.sample(c, exact, &paths, at).as_ref() == Some(&access))
        {
            return None;
        }
        let mut readable_fields = vec![];
        if matches!(access, Access::Partial { .. } | Access::PartMoved { .. }) {
            self.readable_components(c, exact, &run, &mut readable_fields);
        }
        let fact = Fact::Access {
            iterator: false,
            place,
            access,
            span,
            copy: false,
            holder: None,
            cleanup_holder: None,
            owned_type: None,
            readable_fields,
            gap: None,
        };
        Some((fact,format!("header {hash} for {:?}, distinct from {peers:?}, restriction for {id:?} on all {} cuts",decl.id,run.len()),witness))
    }

    // A while-let pattern can reborrow through an existing cursor
    // before any statement in the loop body. Locate the issuing loan in
    // the pattern and follow it to the first statement. Never borrow a
    // neighbouring caption, even if the two strokes meet.
    fn reborrow_on_entry(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        subject: &PlaceId,
        condition: &hir::Expr<'_>,
        body: &hir::Expr<'_>,
        line: usize,
        end: usize,
    ) -> Option<Restriction> {
        let ExprKind::Let(binding) = condition.kind else {
            return None;
        };
        let ExprKind::Block(block, _) = body.kind else {
            return None;
        };
        let first = block
            .stmts
            .first()
            .map(|s| s.span)
            .or_else(|| block.expr.map(|e| e.span))?;
        let place = c.named(Place::from(subject.local))?;
        if place.id != *subject
            || place.ty != Category::MutRef
            || c.shadowed.contains(&subject.local)
            || binding.pat.span.from_expansion()
            || first.from_expansion()
            || c.rows.get(&c.tcx.row_of(first).0)?.0 != end
            || line >= end
        {
            return None;
        }
        let (k, issue, data) = only(
            c.bwf
                .borrow_set
                .location_map()
                .iter()
                .enumerate()
                .filter_map(|(k, (&at, v))| {
                    let q = v.borrowed_place();
                    (q.local == subject.local
                        && matches!(q.projection.first(), Some(ProjectionElem::Deref))
                        && c.reachable.contains(&at)
                        && binding.pat.span.contains(c.mir.source_info(at).span)
                        && matches!(
                            v.kind(),
                            BorrowKind::Mut {
                                kind: MutBorrowKind::Default
                            }
                        )
                        && matches!(v.activation_location(), TwoPhaseActivation::NotTwoPhase))
                    .then_some((k, at, v))
                }),
        )?;
        let target = c.kind(k)?.source;
        let span = c.mir.source_info(issue).span;
        if target.id != PlaceId::new(c.tcx, data.borrowed_place())
            || span.is_dummy()
            || span.from_expansion()
            || c.rows.get(&c.tcx.row_of(span).0)?.0 != line
        {
            return None;
        }
        let start = issue.successor_within_block();
        let mut stop = start;
        while !first.contains(c.mir.source_info(stop).span.source_callsite()) {
            if stop == c.mir.terminator_loc(issue.block) {
                return None;
            }
            stop = stop.successor_within_block();
        }
        let witness = if stop == start {
            MarkWitness::Point(Cut::Before(start))
        } else {
            MarkWitness::Span {
                from: vec![Cut::AfterNormal(issue)],
                to: vec![Cut::Before(stop)],
            }
        };
        let (points, span) = Self::sampling_points(c, &witness)?;
        if points.is_empty()
            || !self.in_scope(k, stop, false)
            || !c.continuous(k, stop)
            || !self.active_at_all(c, k, &points)
        {
            return None;
        }
        let access = Access::Contact {
            target,
            mutable: true,
            line,
            loan: k,
            via: Some(place.clone()),
            reserved: false,
            pattern: false,
            window: (line + 1 == end).then(|| Box::new(ReferenceWindow {
                issue,
                loan: k,
                until_call: false,
                samples: vec![ReferenceGap { row:line, sites:points.into_iter().collect() }],
            })),
        };
        let fact = Fact::Access {
            place,
            access,
            span,
            copy: false,
            owned_type: None,
            holder: None,
            readable_fields: vec![],
            gap: None,
            iterator: false,
            cleanup_holder: None,
        };
        Some(Restriction {
            fact,
            witness,
            evidence: format!("loop pattern bw{k} from {issue:?} live through entry at {stop:?}"),
        })
    }

    // A loop with a break on every body path has no backedge. Its
    // closing brace may be the *beginning* of a drawn interval. Use
    // the actual boolean switch before the body and the two successors,
    // never a backwards walk from the post-loop merge.
    fn while_boundary(
        c: &Compiler<'_, 'tcx>,
        expr: &hir::Expr<'_>,
        index: usize,
        r: &Request,
        n: Node<'_, '_>,
        line: usize,
        end: usize,
    ) -> Option<MarkWitness> {
        let (test, body) = while_test(expr)?;
        let row = |span| Some(c.rows.get(&c.tcx.row_of(span).0)?.0);
        if index > 1
            || end < line
            || row(expr.span)? > line
            || c.rows.get(&c.tcx.end_row_of(expr.span).0)?.0 < end
        {
            return None;
        }
        if let ExprKind::Let(binding) = test.kind {
            let MarkWitness::Span { from, to } = &r.domain.witness else {
                return None;
            };
            let [Cut::Before(stop)] = to.as_slice() else {
                return None;
            };
            let first = stop.block.start_location();
            let span = c.mir.source_info(*stop).span.source_callsite();
            if index != 0
                || !from.is_empty()
                || n.attribute("data-rv-rule") != Some("entry")
                || row(binding.pat.span)? != line
                || row(span)? != end
                || !body.span.contains(span)
                || !c.reachable.contains(&first)
                || !c.prev.get(&first)?.iter().any(|&at| {
                    c.real_edge(at, first) && binding.pat.span.contains(c.mir.source_info(at).span)
                })
            {
                return None;
            }
            return Some(MarkWitness::Span {
                from: vec![Cut::Before(first)],
                to: vec![Cut::Before(*stop)],
            });
        }
        if !matches!(test.kind, ExprKind::Path(_)) || test.span.from_expansion() {
            return None;
        }
        let (split, yes, no) = only(c.mir.basic_blocks.iter_enumerated().filter_map(
            |(bb, block)| {
                let at = c.mir.terminator_loc(bb);
                let TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else {
                    return None;
                };
                if !c.reachable.contains(&at)
                    || block.is_cleanup
                    || c.mir.source_info(at).span != test.span
                    || !discr.ty(c.mir, c.tcx).is_bool()
                    || targets.all_targets().len() != 2
                {
                    return None;
                }
                let yes = targets.target_for_value(1).start_location();
                let no = targets.target_for_value(0).start_location();
                (yes != no && c.real_edge(at, yes) && c.real_edge(at, no)).then_some((at, yes, no))
            },
        ))?;
        let dest = if index == 0 { yes } else { no };
        // A second test inside the body can reach the same break by
        // either arm. Require the complete set of incoming paths to
        // meet at the immediate successor of the false arm.
        let join = c.first_meet(&[(split, yes), (split, no)])?;
        if !c.real_edge(c.mir.terminator_loc(no.block), join)
            || !recheck::must_visit(c.mir, yes.block, join.block)
        {
            return None;
        }
        if index == 0 {
            let MarkWitness::Span { from, to } = &r.domain.witness else {
                return None;
            };
            let [Cut::OnEdge(a, b)] = from.as_slice() else {
                return None;
            };
            if *a != join
                || !c.real_edge(*a, *b)
                || to.as_slice() != [Cut::OnEdge(split, dest)]
                || n.attribute("data-rv-rule") != Some("observed")
                || row(test.span)? != line
                || row(c.mir.source_info(dest).span.source_callsite())? != end
            {
                return None;
            }
        } else if n.attribute("data-rv-rule") != Some("exit")
            || !matches!(r.question, Question::Column(_))
            || !c.real_edge(c.mir.terminator_loc(dest.block), join)
        {
            return None;
        }
        Some(MarkWitness::Edge(split, dest))
    }

    // Zero-length physical intervals (a split or an exit separated by
    // diagram padding) can have the very same edge at both ends. A
    // reverse pair identifies one side-effect free jump, but other
    // completions of the same arm can enter the very same join.
    fn padded_arm(
        c: &Compiler<'_, 'tcx>,
        w: &MarkWitness,
        expr: &hir::Expr<'_>,
        index: usize,
    ) -> Option<MarkWitness> {
        match w {
            MarkWitness::DrawnSpan {
                from: Cut::OnEdge(a, b),
                to,
                arms,
                ..
            } if to.as_slice() == [Cut::OnEdge(*a, *b)]
                && c.real_edge(*a, *b)
                && arms.iter().flatten().any(|x| *x == (*a, *b, true)) =>
            {
                Some(MarkWitness::Edge(*a, *b))
            }
            MarkWitness::Span { from, to } => {
                let [Cut::OnEdge(a, b)] = from.as_slice() else {
                    return None;
                };
                if to.as_slice() != [Cut::Before(*a)] || !c.real_edge(*a, *b) {
                    return None;
                }
                let arm = arrivals::body_of(expr, index)?.span;
                if arm.is_dummy() || arm.from_expansion() {
                    return None;
                }
                let exits = Self::arm_ends(c, arm, *b)?;
                if !exits.contains(a) || !exits.iter().all(|&q| {
                    matches!(c.term(q), Some(TerminatorKind::Goto{target}) if target.start_location()==*b)
                }) {
                    return None;
                }
                let point = |at| MarkWitness::Point(Cut::Before(at));
                Some(if exits.len() == 1 {
                    point(*a)
                } else {
                    MarkWitness::Union(exits.into_iter().map(point).collect())
                })
            }
            _ => None,
        }
    }

    // When a field is readable on some exits, an unconditional denial
    // at any one of the other exits cannot describe the whole stroke.
    // Require an actual move of the same part on every non-reading
    // exit, and rustc's matching conditional restriction at the join.
    fn mixed_completion(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        slot: &PlaceId,
        witness: &MarkWitness,
    ) -> Option<(Fact, String)> {
        let MarkWitness::Union(_) = witness else {
            return None;
        };
        let (entries, _) = Self::sampling_points(c, witness)?;
        let place = Self::product_place(c, slot)?;
        let paths = self.field_paths(place)?;
        let mut join = None;
        let mut taken = BTreeSet::new();
        let mut intact = BTreeSet::new();
        let mut part = None;
        for at in entries {
            let TerminatorKind::Goto { target } = c.term(at)? else {
                return None;
            };
            let to = target.start_location();
            if !c.real_edge(at, to) || *join.get_or_insert(to) != to {
                return None;
            }
            match self.sample(c, place, &paths, at)? {
                Access::Read => {
                    intact.insert(at);
                }
                Access::Partial { missing, .. } => {
                    let key = only(paths.iter().skip(1).copied().filter(|&k| {
                        PlaceId::new(c.tcx, self.md.move_paths[k].place) == missing.id
                    }))?;
                    if !self.moved_in_execution(c, key, at) || part.get_or_insert(missing.clone()) != &missing {
                        return None;
                    }
                    taken.insert(at);
                }
                _ => return None,
            }
        }
        if intact.is_empty() {
            return None;
        }
        let join = join?;
        let fact = self.mixed_part(c, slot, join, witness, &part?)?;
        Some((fact, format!("part moved at {taken:?}, intact at {intact:?} before {join:?}")))
    }

    // A padded outer arm may have several completions, only some of
    // which consumed the entire binding. A move on the other outer
    // arm must not supply the reason for the restriction on this one.
    fn moved_completion(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        slot: &PlaceId,
        witness: &MarkWitness,
    ) -> Option<Restriction> {
        let MarkWitness::Union(ws) = witness else { return None };
        if !slot.projection.is_empty() {
            return None;
        }
        let place = Self::product_place(c, slot)?;
        let paths = self.field_paths(place)?;
        let mut join = None;
        let mut moved = BTreeSet::new();
        let mut intact = BTreeSet::new();
        for w in ws {
            let MarkWitness::Point(Cut::Before(q)) = w else { return None };
            let TerminatorKind::Goto { target } = c.term(*q)? else { return None };
            let to = target.start_location();
            if *join.get_or_insert(to) != to || !c.real_edge(*q, to) {
                return None;
            }
            match self.sample(c, place, &paths, *q)? {
                Access::Moved { possible: true } if self.reaching_move(c, paths[0], *q, true) => {
                    // A nested decision can already have rejoined
                    // before the end of the outer arm. Require a real
                    // reaching move and both borrowck states there.
                    self.seek(*q, false);
                    if !self.init.get().contains(paths[0]) || !self.uninit.get().contains(paths[0]) {
                        return None;
                    }
                    moved.insert(*q);
                    intact.insert(*q);
                }
                Access::Moved { possible: false } if self.moved_in_execution(c, paths[0], *q) => {
                    moved.insert(*q);
                }
                Access::Read => {
                    intact.insert(*q);
                }
                _ => return None,
            }
        }
        if moved.is_empty() || intact.is_empty() {
            return None;
        }
        let witness = MarkWitness::Point(Cut::Before(join?));
        let (fact, proof) = self.access(c, slot, &witness)?;
        if !matches!(fact, Fact::Access { access: Access::Moved { possible: true }, .. }) {
            return None;
        }
        Some(Restriction {
            fact,
            witness,
            evidence: format!("possible move at {moved:?}, intact at {intact:?} before {join:?}, {proof}"),
        })
    }

    // The outgoing leg of a match stops before the common successor.
    // The merge may have a different reason for denying access, or an
    // earlier pass through this arm may have initialized the variable.
    fn match_exit(
        c: &Compiler<'_, 'tcx>,
        e: &hir::Expr<'_>,
        index: usize,
        w: &MarkWitness,
    ) -> Option<MarkWitness> {
        let ExprKind::Match(_, arms, hir::MatchSource::Normal) = e.kind else {
            return None;
        };
        let body = arms.get(index)?.body.span;
        let to = match w {
            MarkWitness::Span { to, .. } | MarkWitness::DrawnSpan { to, .. } => to,
            _ => return None,
        };
        let [Cut::Before(stop)] = to.as_slice() else {
            return None;
        };
        let expanded = body.from_expansion();
        let body = body.source_callsite();
        if body.is_dummy() || body.is_empty() || !e.span.contains(body) || c.prev.get(stop)?.len() < 2 {
            return None;
        }
        if expanded && arms.iter().enumerate().any(|(i, arm)| {
            i != index && arm.body.span.source_callsite().overlaps(body)
        }) {
            return None;
        }
        let at = only(c.prev.get(stop)?.iter().copied().filter(|&at| {
            let span = c.mir.source_info(at).span;
            !span.is_dummy()
                && (!span.from_expansion() || (expanded && c.expansion_site(at).is_some()))
                && body.contains(span.source_callsite())
                && c.real_edge(at, *stop)
        }))?;
        if !matches!(c.term(at),Some(TerminatorKind::Goto{target}) if target.start_location()==*stop)
        {
            return None;
        }
        Some(MarkWitness::Point(Cut::Before(at)))
    }

    // A let-chain condition can move the value on just one path.
    // The slant represents the incoming arm *after* the last test,
    // even if the move and that test occupy a single source row.
    fn chain_entry(
        &self,
        c: &Compiler<'_, 'tcx>,
        e: &hir::Expr<'_>,
        index: usize,
        p: &PlaceId,
        r: &Request,
    ) -> Option<MarkWitness> {
        let ExprKind::If(cond, yes, _) = e.kind else {
            return None;
        };
        let cond = match cond.kind {
            ExprKind::DropTemps(t) => t,
            _ => cond,
        };
        let ExprKind::Binary(op, _, last) = cond.kind else {
            return None;
        };
        let MarkWitness::Span { from, to } = &r.domain.witness else {
            return None;
        };
        let [Cut::Before(at)] = to.as_slice() else {
            return None;
        };
        let exact = Self::product_place(c, p)?;
        if index != 0
            || !from.is_empty()
            || op.node != hir::BinOpKind::And
            || !e.span.contains(yes.span)
            || last.span.from_expansion()
            || !last.span.contains(c.mir.source_info(*at).span)
            || !self.md.loc_map[*at]
                .iter()
                .any(|&m| self.md.move_paths[self.md.moves[m].path].place == exact)
        {
            return None;
        }
        let (split, dest) = only(c.mir.basic_blocks.iter_enumerated().filter_map(
            |(bb, block)| {
                let x = c.mir.terminator_loc(bb);
                let TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else {
                    return None;
                };
                let dest = targets.target_for_value(1).start_location();
                (c.mir.source_info(x).span == last.span
                    && c.real_edge(x, dest)
                    && c.reachable.contains(&x)
                    && targets.all_targets().len() == 2
                    && discr.ty(c.mir, c.tcx).is_bool()
                    && yes
                        .span
                        .contains(c.mir.source_info(dest).span.source_callsite()))
                .then_some((x, dest))
            },
        ))?;
        if !recheck::must_visit(c.mir, at.block, split.block) {
            return None;
        }
        Some(MarkWitness::Edge(split, dest))
    }

    // A residual return may lie on the same row as the incoming
    // value. Locate FromResidual rather than inheriting a label
    // from the nearest track or from the successful continuation.
    fn residual_denial(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
    ) -> Option<Restriction> {
        let Question::MergedAccess(p, edges) = &r.question else {
            return None;
        };
        if !edges.is_empty()
            || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-kind")? != "branch_line"
            || n.attribute("data-rv-rule")? != "fork_cell"
            || n.attribute("data-rv-incoming")? != "true"
            || n.attribute("data-rv-state")? != "full_privilege_uninit"
        {
            return None;
        }
        let (hash, expr, index) = Self::registered(c, extra, n, r, p, false)?;
        let ExprKind::Match(_, arms, hir::MatchSource::TryDesugar(_)) = expr.kind else {
            return None;
        };
        let MarkWitness::Span { from, to } = &r.domain.witness else {
            return None;
        };
        let [Cut::Before(at)] = to.as_slice() else {
            return None;
        };
        let TerminatorKind::Call { func, .. } = c.term(*at)? else {
            return None;
        };
        if !from.is_empty()
            || !matches!(arms.get(index)?.body.kind, ExprKind::Ret(Some(_)))
            || !c
                .tcx
                .is_lang_item(func.const_fn_def()?.0, hir::LangItem::TryTraitFromResidual)
            || !expr
                .span
                .source_callsite()
                .source_equal(c.mir.source_info(*at).span.source_callsite())
            || c.rows
                .get(&c.tcx.end_row_of(expr.span.source_callsite()).0)?
                .0
                != n.attribute("data-rv-line")?.parse::<usize>().ok()?
        {
            return None;
        }
        let captions::Label::Column { place: target, .. } = c.column_label(n, hash, p, false)?
        else {
            return None;
        };
        let first = at.block.start_location();
        let witness = MarkWitness::Span {
            from: vec![Cut::Before(first)],
            to: vec![Cut::Before(*at)],
        };
        let (fact, evidence) = self.access(c, p, &witness)?;
        if !matches!(&fact,Fact::Access{place, access:Access::Moved{..}|Access::Unavailable|Access::PartMoved{..}|Access::Partial{..}|Access::BoxContents{..},..} if *place==target)
        {
            return None;
        }
        Some(Restriction {
            fact,
            witness,
            evidence: format!(
                "residual arm of {:?} through {at:?}, {evidence}",
                expr.hir_id
            ),
        })
    }

    fn arm_restriction(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &Proven,
        n: Node<'_, '_>,
        r: Option<&Request>,
        extra: &marks::Extra<'_>,
    ) -> Option<Restriction> {
        let Fact::Caption {
            label:
                label @ captions::Label::Arm {
                    gray: false,
                    hash,
                    branch,
                    index,
                    subject,
                    ..
                },
        } = &p.fact
        else {
            return None;
        };
        if n.has_attribute("data-rv-part")
            || n.attribute("data-rv-kind") != Some("branch_line")
            || !matches!(
                n.attribute("data-rv-state"),
                Some("revoked_privilege" | "full_privilege_uninit")
            )
            || !c.check_caption(label, START_BLOCK.start_location(), Some(n), extra)
        {
            return None;
        }
        let (body, ids) = extra.columns.get(hash)?;
        if *body != c.mir.source.def_id().index.as_u32()
            || ids.as_slice() != std::slice::from_ref(subject)
        {
            return None;
        }
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let hir::Node::Expr(expr) = c
            .tcx
            .hir_owner_nodes(owner)
            .nodes
            .get(hir::ItemLocalId::from_u32(*branch))?
            .node
        else {
            return None;
        };
        let line = n.attribute("data-rv-line")?.parse().ok()?;
        let end = n
            .attribute("data-rv-line-end")
            .map(|x| x.parse())
            .transpose()
            .ok()?
            .unwrap_or(line);
        if n.attribute("data-rv-state") == Some("revoked_privilege") {
            if *index != 0 || n.attribute("data-rv-rule") != Some("entry") {
                return None;
            }
            let (test, body) = while_test(expr)?;
            return self.reborrow_on_entry(c, subject, test, body, line, end);
        }
        let r = r?;
        if r.domain.body != p.domain.body {
            return None;
        }
        match &r.question {
            Question::Column(ids) if ids.as_slice() == std::slice::from_ref(subject) => (),
            Question::Access(id) | Question::MergedAccess(id, _) if id == subject => (),
            _ => return None,
        }
        // A recorded predecessor of a nested tail match describes
        // only one inner arm. Leave the neutral label for the joined
        // permission proved by alternative_fields on both results.
        if n.attribute("data-rv-rule") == Some("observed")
            && self.inner_result(c, r, n, subject, expr, *index).is_some()
        {
            return None;
        }
        let witness = match n.attribute("data-rv-rule")? {
            "fork_cell" if line == end => self.chain_entry(c, expr, *index, subject, r),
            "observed" | "exit" | "entry" | "observed exit" => {
                Self::while_boundary(c, expr, *index, r, n, line, end)
                    .or_else(|| Self::padded_arm(c, &r.domain.witness, expr, *index))
                    .or_else(|| Self::match_exit(c, expr, *index, &r.domain.witness))
            }
            _ => None,
        }?;
        if let Some(restriction) = self.moved_completion(c, subject, &witness) {
            return Some(restriction);
        }
        let (fact, evidence) = self.access(c, subject, &witness)
            .or_else(|| self.mixed_completion(c, subject, &witness))?;
        if !matches!(
            fact,
            Fact::Access {
                access: Access::Moved { .. }
                    | Access::PartMoved { .. }
                    | Access::Partial { .. }
                    | Access::Unavailable,
                ..
            }
        ) {
            return None;
        }
        Some(Restriction {
            fact,
            witness,
            evidence: format!("branch {branch}.{index} on {subject:?}, {evidence}"),
        })
    }

    pub(in super::super) fn restricted_arms(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        out: &mut Vec<Proven>,
        nodes: &[Node<'_, '_>],
        requests: &[Request],
        extra: &marks::Extra<'_>,
        gaps: &mut Vec<Value>,
    ) {
        let mut by_node = BTreeMap::new();
        for r in requests {
            by_node
                .entry(r.node)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(r));
        }
        let covered = out.iter().map(|p| p.node).collect::<BTreeSet<_>>();
        let mut add = Vec::new();
        let mut cuts = None;
        for (&i, r) in &by_node {
            let Some(r) = *r else { continue };
            let Some(&n) = nodes.get(i) else { continue };
            if covered.contains(&i)
                || r.domain.view != View::Borrowck
                || r.domain.body.def_index() != c.mir.source.def_id().index.as_u32()
            {
                continue;
            }
            if let Some(answer) = self.residual_denial(c, r, n, extra) {
                let mut proof = answer.prove(i, r.domain.clone());
                // A single pattern can take several fields before ?.
                // On this short arm there is no intervening row gap.
                // Group only moves proved together on the residual span.
                if !n.has_attribute("data-rv-line-end") {
                    if let Some(row) = n.attribute("data-rv-line").and_then(|s| s.parse().ok()) {
                        self.field_group(c, &mut proof, row, row, extra.rows, &BTreeMap::new());
                    }
                }
                add.push(proof);
                continue;
            }
            if let Some(answer) = self
                .conditional_temporary(c, r, n, extra)
                .or_else(|| self.temporary_parts(c, r, n, extra))
                .or_else(|| self.closing_restriction(c, r, n, extra, &mut cuts))
            {
                add.push(answer.prove(i, r.domain.clone()));
            }
        }
        self.check_restrictions(c, &mut add, gaps, extra.rows, nodes, requests);
        self.check_permissions(c, &mut add, gaps);
        out.extend(add);
        for p in out {
            let Some(&n) = nodes.get(p.node) else {
                continue;
            };
            let r = by_node.get(&p.node).copied().flatten();
            let Some(restriction) = self.arm_restriction(c, p, n, r, extra) else {
                continue;
            };
            let mut domain = p.domain.clone();
            if let Some(r) = r {
                domain.mark = r.domain.mark.clone()
            }
            let mut checked = vec![restriction.prove(p.node, domain)];
            self.check_restrictions(c, &mut checked, gaps, extra.rows, nodes, requests);
            self.check_permissions(c, &mut checked, gaps);
            if let Some(q) = checked.pop() {
                *p = q
            }
        }
    }
}
