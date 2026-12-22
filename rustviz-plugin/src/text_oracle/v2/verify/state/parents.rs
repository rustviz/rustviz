//! A movable field cannot make an otherwise unusable aggregate
//! readable. A different, still initialized, ordinary product field
//! can. Reuse the access proof when it names that field. Otherwise
//! require the move data at the proven cuts, including imaginary edges.
use super::*;
use crate::facts::table::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use roxmltree::Node;

impl<'tcx> State<'_, 'tcx> {
    // A field is unavailable if any of its descendants may be
    // uninitialized. Even then a *nested* product may have a field
    // that remains accessible on every path. Array destructuring,
    // enum downcasts and indexing are not ordinary field selection.
    fn remaining_field(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        owner: Place<'tcx>,
        sites: &BTreeSet<Location>,
    ) -> Option<bool> {
        if sites.is_empty() {
            return None;
        }
        let mut work = vec![owner];
        while let Some(q) = work.pop() {
            let ty = q.ty(c.mir, c.tcx).ty;
            if ty.is_box() {
                let inner = q.project_deeper(&[ProjectionElem::Deref], c.tcx);
                if let LookupResult::Exact(k) = self.md.rev_lookup.find(inner.as_ref()) {
                    if self.md.move_paths[k].first_child.is_some() {
                        work.push(inner)
                    }
                }
                continue;
            }
            let count = match ty.kind() {
                ty::Adt(d, _) if d.is_struct() && !d.repr().packed() => {
                    d.non_enum_variant().fields.len()
                }
                ty::Tuple(fields) => fields.len(),
                _ => continue,
            };
            for i in 0..count {
                let field = Self::product_fields(c, q, &[crate::facts::EndProjection::Field(i)])?;
                // A field behind nested Boxes may have no move path
                // of its own. Use the immediate product's bit only
                // for that exact parent. readable_paths still checks
                // every dereference and the field's visibility.
                let paths = self.field_paths(field).or_else(|| {
                    let LookupResult::Parent(Some(k)) = self.md.rev_lookup.find(field.as_ref())
                    else {
                        return None;
                    };
                    (self.md.move_paths[k].place == q
                        && q.projection
                            .iter()
                            .all(|p| matches!(p, ProjectionElem::Deref))
                        && q.projection.len() > 1)
                        .then_some(vec![k])
                })?;
                let intact = sites.iter().all(|&at| {
                    self.seek(at, false);
                    paths
                        .iter()
                        .all(|&k| self.init.get().contains(k) && !self.uninit.get().contains(k))
                });
                if intact {
                    // An intact reference field may itself be
                    // invalid. Never promote it to a usable sibling
                    // without the separate reference check.
                    if sites.iter().all(|&at| {
                        self.seek(at, false);
                        self.readable_paths(c, field, &paths).is_some()
                    }) {
                        return Some(true);
                    }
                    return None;
                }
                if paths.len() > 1 {
                    work.push(field)
                }
            }
        }
        Some(false)
    }

    fn partial_access(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &Proven,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
        lo: usize,
        hi: usize,
    ) -> Option<bool> {
        let Fact::Access {
            place,
            access,
            readable_fields,
            ..
        } = p.fact()
        else {
            return None;
        };
        match access {
            Access::BoxContents { .. } | Access::Moved { .. } => return Some(false),
            Access::Partial { readable, .. } | Access::PartMoved { readable, .. } => {
                if readable.is_some()
                    || !readable_fields.is_empty()
                    || p.execution
                        .field_gap
                        .as_ref()
                        .is_some_and(|(_, _, extra)| !extra.is_empty())
                {
                    return Some(true);
                }
            }
            Access::Refilled { partial: true, .. } => {}
            _ => return None,
        }
        let root = Self::product_place(c, &place.id)?;
        if let Some((_, _, stop)) = p.execution.closing_move {
            return self.remaining_field(c, root, &BTreeSet::from([stop]));
        }
        let (run, _) = Self::sampling_points(c, &p.domain.witness)?;
        if hi == lo + 1 {
            use crate::row_space::RowOf;
            let written = |q| {
                let span = c.mir.source_info(q).span.source_callsite();
                if span.is_dummy() {
                    return None;
                }
                Some((
                    c.rows.get(&c.tcx.row_of(span).0)?.0,
                    c.rows.get(&c.tcx.end_row_of(span).0)?.0,
                ))
            };
            // An arm may continue well past the *next* visible row.
            // Its other switch successor contributes a cut on the
            // same row but does not visit this leg. Require the
            // selected edge itself to be the only cut on this leg.
            if let MarkWitness::DrawnSpan {
                from: Cut::OnEdge(a, b),
                arms,
                ..
            } = &p.domain.witness
            {
                if matches!(c.term(*a), Some(TerminatorKind::SwitchInt { .. }))
                    && !arms.is_empty()
                    && arms.iter().all(|v| v.contains(&(*a, *b, true)))
                    && c.real_edge(*a, *b)
                    && written(*a) == Some((lo, lo))
                    && written(*b).is_some_and(|(start, _)| start == hi)
                    && cuts
                        .get(&lo)
                        .is_some_and(|s| only(s.intersection(&run)) == Some(b))
                {
                    return self.remaining_field(c, root, &BTreeSet::from([*b]));
                }
            }
            // An implicit unit on the closing brace can leave only
            // the bypass in the row cuts. The stroke from a field
            // transfer must also cover the state just after it. Use
            // the same all-fields proof as the source move dot.
            if matches!(p.domain.witness, MarkWitness::DrawnSpan {
                from: Cut::AfterNormal(_), ref arms, ..
            } if arms.is_empty())
                && run.iter().any(|&at| {
                    !self.md.loc_map[at].is_empty()
                        && written(at) == Some((lo, lo))
                        && run.contains(&at.successor_within_block())
                        && self.emptied(c, &place.id, at).is_some()
                })
            {
                return Some(false);
            }
        }
        let covered = Self::gap_trace(c, &run, lo, hi, c.rows, cuts);
        self.remaining_field(c, root, covered.as_ref().unwrap_or(&run))
    }

    pub(in super::super) fn partly_moved_owners(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proofs: &[Proven],
        nodes: &[Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
    ) {
        let def = c.mir.source.def_id().index.as_u32();
        let mut cuts = None;
        for p in proofs {
            let Fact::Access {
                place,
                access:
                    Access::PartMoved { .. }
                    | Access::Partial { .. }
                    | Access::BoxContents { .. }
                    | Access::Refilled { partial: true, .. }
                    | Access::Moved { .. },
                ..
            } = p.fact()
            else {
                continue;
            };
            let Some(&n) = nodes.get(p.node) else {
                continue;
            };
            if !matches!(
                n.attribute("data-rv-state"),
                Some("full_privilege" | "full_privilege_uninit")
            ) || n.has_attribute("data-rv-part")
                || n.has_attribute("transform")
                || !matches!(n.attribute("data-rv-kind"), Some("line" | "branch_line"))
                || !c.names.contains_key(&place.id.local)
            {
                continue;
            }
            let Some(token) = n.attribute("data-rv-mark") else {
                continue;
            };
            let Some(h) = MarkHandle::parse(token) else {
                continue;
            };
            if token != h.token() {
                continue;
            }
            let MarkHandle::Stroke {
                body,
                hash,
                row,
                end,
                leg,
                state: Some(s),
                inactive: None,
            } = h
            else {
                continue;
            };
            let Some(&(lo, _)) = extra.rows.get(&row) else {
                continue;
            };
            let Some(&(hi, _)) = extra.rows.get(&end) else {
                continue;
            };
            if body != def
                || s.init != Init::Partly
                || !s.partial
                || s.mutable
                || s.shared
                || s.reserved
                || s.reference_live.is_some()
                || hi <= lo
                || leg.0.is_empty() != (n.attribute("data-rv-kind") == Some("line"))
                || !extra
                    .columns
                    .get(&hash)
                    .is_some_and(|(d, v)| *d == body && v.contains(&place.id))
                || !n.has_tag_name("g")
                    && n.attribute("data-hash").and_then(|a| a.parse().ok()) != Some(hash)
                || n.has_tag_name("g")
                    && !n.children().filter(|v| v.is_element()).all(|v| {
                        v.attribute("data-hash").and_then(|a| a.parse().ok()) == Some(hash)
                    })
                || n.attribute("data-rv-line").and_then(|a| a.parse().ok()) != Some(lo)
                || n.attribute("data-rv-line-end").and_then(|a| a.parse().ok()) != Some(hi)
            {
                continue;
            }
            let visible = cuts.get_or_insert_with(|| Self::visible_cuts(c, c.rows));
            if let Some(sibling) = self.partial_access(c, p, visible, lo, hi) {
                let _ = extra.alternatives.owner(nodes, p.node, hash, sibling);
            }
        }
    }

    // Shadowing can bar a textual claim even though the exact binding
    // and its moved component are known. Retain the noninteractive
    // stroke, and prove a readable sibling at every point on it.
    pub(super) fn shadowed_rail(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        nodes: &[Node<'_, '_>],
        r: &Request,
        extra: &mut marks::Extra<'_>,
    ) -> Option<()> {
        let Question::Access(id) = &r.question else {
            return None;
        };
        if !id.projection.is_empty() || !c.shadowed.contains(&id.local) {
            return None;
        }
        let n = *nodes.get(r.node)?;
        if !n.has_tag_name("line")
            || !matches!(n.attribute("class")?, "solid" | "solid tooltip-trigger")
            || n.attribute("data-rv-kind")? != "line"
            || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-state")? != "full_privilege"
        {
            return None;
        }
        let token = n.attribute("data-rv-mark")?;
        let handle = MarkHandle::parse(token)?;
        if handle.token() != token {
            return None;
        }
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            leg,
            state: Some(s),
            inactive: None,
        } = handle
        else {
            return None;
        };
        let (b, ids) = extra.columns.get(&hash)?;
        if body != *b
            || body != c.mir.source.def_id().index.as_u32()
            || body != r.domain.body.def_index()
            || ids.as_slice() != std::slice::from_ref(id)
            || n.attribute("data-hash")?.parse::<u64>().ok()? != hash
            || !leg.0.is_empty()
            || s.init != Init::Partly
            || !s.partial
            || s.shared
            || s.reserved
            || s.mutable
            || s.reference_live.is_some()
            || end != row + 1
            || n.attribute("data-rv-line")?.parse::<usize>().ok()? != extra.rows.get(&row)?.0
            || n.attribute("data-rv-line-end")?.parse::<usize>().ok()? != extra.rows.get(&end)?.0
        {
            return None;
        }
        let MarkWitness::DrawnSpan {
            from: Cut::AfterNormal(at),
            to,
            arms,
            ..
        } = &r.domain.witness
        else {
            return None;
        };
        let [Cut::Before(last)] = to.as_slice() else {
            return None;
        };
        if !arms.is_empty() || last.block != at.block || c.run(*at, *last)? == 0 {
            return None;
        }
        let path = only(self.md.moves.iter().filter_map(|m| {
            let place = self.md.move_paths[m.path].place;
            (m.source == *at
                && place.local == id.local
                && matches!(&place.projection[..], [ProjectionElem::Field(..)]))
            .then_some(m.path)
        }))?;
        let root = Place::from(id.local);
        let (run, span) = Self::sampling_points(c, &r.domain.witness)?;
        if span.cyclic
            || run.is_empty()
            || !run.iter().all(|&q| {
                self.dead.seek_before_primary_effect(q);
                !self.dead.get().contains(id.local) && self.moved_in_execution(c, path, q)
            })
            || !self.remaining_field(c, root, &run)?
        {
            return None;
        }
        extra.alternatives.owner(nodes, r.node, hash, true)
    }

    // One physical column can denote several declarations, e.g. the
    // parameters bound by two disjoint match arms. Never select by
    // lettering. The whole corridor must identify the same live local
    // and the same missing field, including all visible source cuts.
    pub(super) fn column_partial(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        n: Node<'_, '_>,
        r: &Request,
        extra: &marks::Extra<'_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> Option<Proven> {
        let group = match &r.question {
            Question::Column(group) if group.len() > 1 => group.as_slice(),
            Question::Access(id) | Question::MergedAccess(id, _)
                if !c.shadowed.contains(&id.local) =>
            {
                std::slice::from_ref(id)
            }
            _ => return None,
        };
        let branch = n.attribute("data-rv-kind") == Some("branch_line");
        if group.iter().any(|id| !id.projection.is_empty())
            || r.domain.view != View::Borrowck
            || (!branch && n.attribute("data-rv-kind") != Some("line"))
            || n.attribute("data-rv-state") != Some("full_privilege")
            || n.has_attribute("data-rv-part")
            || n.has_attribute("transform")
        {
            return None;
        }
        let token = n.attribute("data-rv-mark")?;
        let h = MarkHandle::parse(token)?;
        if h.token() != token {
            return None;
        }
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            leg,
            state: Some(s),
            inactive: None,
        } = h
        else {
            return None;
        };
        let &(lo, _) = extra.rows.get(&row)?;
        let &(hi, _) = extra.rows.get(&end)?;
        let (b, registered) = extra.columns.get(&hash)?;
        if lo >= hi
            || *b != body
            || body != c.mir.source.def_id().index.as_u32()
            || group != registered.as_slice()
            || r.domain.body.def_index() != body
            || leg.0.is_empty() == branch
            || s.init != Init::Partly
            || !s.partial
            || s.shared
            || s.mutable
            || s.reserved
            || s.reference_live.is_some()
        {
            return None;
        }
        let retained = group.iter().all(|id| {
            let ty = c.mir.local_decls[id.local].ty;
            ty.is_box() || matches!(ty.kind(), ty::Array(..))
        });
        if (branch || group.len() == 1) && !retained {
            return None;
        }
        let sampled = Self::sampling_points(c, &r.domain.witness);
        let padded = sampled.is_none();
        let (run, mut span)=sampled.or_else(|| {
            // An arm ending at the enclosing join has a padded leg
            // from the Goto back to itself. Check the exact HIR arm
            // and its payload move before sampling the outgoing side.
            use crate::row_space::RowOf;
            if !branch || group.len()!=1 || hi!=lo+1 {return None}
            let (test,index)=*leg.0.last()?;
            let owner=c.tcx.local_def_id_to_hir_id(c.mir.source.def_id().as_local()?).owner;
            let rustc_hir::Node::Expr(e)=c.tcx.hir_owner_nodes(owner).nodes
                .get(rustc_hir::ItemLocalId::from_u32(test.0))?.node else{return None};
            let rustc_hir::ExprKind::Match(_,arms,rustc_hir::MatchSource::Normal)=e.kind else{return None};
            let arm=arms.get(index)?;
            let MarkWitness::Span{from,to}=&r.domain.witness else{return None};
            let ([Cut::OnEdge(a,b)],[Cut::Before(end)])=(from.as_slice(),to.as_slice()) else{return None};
            if a!=end || !c.real_edge(*a,*b) || arm.guard.is_some() || arm.span.from_expansion()
                || !matches!(c.term(*a),Some(TerminatorKind::Goto{target}) if target.start_location()==*b)
                || !arm.body.span.contains(c.mir.source_info(*a).span)
                || c.rows.get(&c.tcx.row_of(arm.pat.span).0)?.0!=lo
                || c.rows.get(&c.tcx.end_row_of(arm.body.span).0)?.0!=lo {return None}
            let path=only(self.md.moves.iter().filter_map(|m| {
                let p=self.md.move_paths[m.path].place;
                (p.local==group[0].local && !p.projection.is_empty()
                    && arm.pat.span.contains(c.mir.source_info(m.source).span)).then_some(m.path)
            }))?;
            if !self.moved_in_execution(c,path,*a){return None}
            Self::sampling_points(c,&MarkWitness::Point(Cut::Before(*a)))
        })?;
        // Two adjacent pieces can share a proposal (the same broad
        // span) even though another field moves at their common dot.
        let mut visited = if padded {
            // The only visit is the proven Goto on this arm. Row
            // cuts at the same height also include the other arm.
            run.clone()
        } else {
            Self::gap_trace(c,&run,lo,hi,extra.rows,cuts).or_else(|| {
            // For a genuine branch interval use the entire witnessed
            // path, including the incoming and outgoing points. A
            // zero-length visit may also join the move to its Drop.
            if !retained || span.cyclic { return None }
            if branch && matches!(&r.domain.witness, MarkWitness::DrawnSpan{arms,..} if !arms.is_empty()) {
                return Some(run.clone());
            }
            let MarkWitness::Span { from, to } = &r.domain.witness else {return None};
            let ([Cut::AfterNormal(a)], [Cut::Before(b)]) = (from.as_slice(), to.as_slice()) else {return None};
            if branch && c.run(*a,*b).is_some()
                && run.contains(b) && run.contains(&a.successor_within_block())
                && (self.md.loc_map[*a].iter().any(|&i| {
                    let place=self.md.move_paths[self.md.moves[i].path].place;
                    !place.projection.is_empty() && group.iter().any(|id|id.local==place.local)
                }) || group.iter().any(|id| {
                    let owner=Place::from(id.local);
                    if !owner.ty(c.mir,c.tcx).ty.is_box() {return false}
                    let inner=owner.project_deeper(&[ProjectionElem::Deref],c.tcx);
                    let LookupResult::Exact(k)=self.md.rev_lookup.find(inner.as_ref()) else{return false};
                    self.moved_in_execution(c,k,*b)
                }))
            {return Some(run.clone())}
            // A normal arm can write its unit result between the
            // payload move's temporary ending and the Box destructor.
            // Require every point on that straight interval, including
            // the drop itself. The checks below still require one live
            // registered binding and identical access on every sample.
            if !branch && a.block == b.block && a.statement_index < b.statement_index
                && matches!(c.term(*b), Some(TerminatorKind::Drop { place, replace: false, .. })
                    if place.as_local().is_some_and(|l| c.mir.local_decls[l].ty.is_box()
                        && group.iter().any(|id| id.local == l)))
            {
                let mut point = a.successor_within_block();
                let mut expected = BTreeSet::from([*b]);
                while point != *b {
                    let (slot, Rvalue::Use(Operand::Constant(_))) = c.assignment(point)? else {
                        return None;
                    };
                    if !c.mir.local_decls[slot.as_local()?].ty.is_unit() {
                        return None;
                    }
                    expected.insert(point);
                    point = point.successor_within_block();
                }
                if run == expected {
                    return Some(run.clone());
                }
            }
            (run == BTreeSet::from([*b]) && c.normal_step(*a,*b)
                && matches!(c.term(*b),Some(TerminatorKind::Drop { place, .. })
                    if group.iter().any(|id|place.as_local()==Some(id.local)))).then_some(run.clone())
        })?
        };
        // An empty match arm can end at the common cleanup. Sample
        // the Goto on this leg, never the merged state in its target.
        if let MarkWitness::DrawnSpan {
            from: Cut::OnEdge(split, entry),
            to,
            arms,
            ..
        } = &r.domain.witness
        {
            if let [Cut::Before(join)] = to.as_slice() {
                let end = c.mir.terminator_loc(entry.block);
                if retained
                    && branch
                    && !arms.is_empty()
                    && arms.iter().all(|a| a.contains(&(*split, *entry, true)))
                    && c.real_edge(*split, *entry)
                    && c.real_edge(end, *join)
                    && matches!(c.term(end),Some(TerminatorKind::Goto{target}) if target.start_location()==*join)
                    && run.contains(&end)
                    && c.prev
                        .get(join)?
                        .iter()
                        .any(|&q| q != end && c.real_edge(q, *join))
                    && run.iter().all(|p| p.block == entry.block || p == join)
                {
                    visited = run;
                    visited.remove(join);
                }
            }
        }
        if visited.is_empty()
            || visited
                .iter()
                .any(|p| !c.reachable.contains(p) || c.mir[p.block].is_cleanup)
        {
            return None;
        }
        let mut selected = None;
        for id in group {
            let mut live = 0;
            for &p in &visited {
                self.dead.seek_before_primary_effect(p);
                if !self.dead.get().contains(id.local) {
                    live += 1
                }
            }
            if live > 0 && (live != visited.len() || selected.replace(id).is_some()) {
                return None;
            }
        }
        let id = selected?;
        use rustc_mir_dataflow::impls::MaybeStorageLive;
        let mut storage =
            MaybeStorageLive::new(std::borrow::Cow::Owned(always_storage_live_locals(c.mir)))
                .iterate_to_fixpoint(c.tcx, c.mir, None)
                .into_results_cursor(c.mir);
        for &at in &visited {
            storage.seek_before_primary_effect(at);
            if group
                .iter()
                .any(|p| p != id && storage.get().contains(p.local))
            {
                return None;
            }
        }
        let q = Place::from(id.local);
        let place = c.named(q).filter(|v| v.id == *id)?;
        let paths = self.field_paths(q)?;
        let mut same = None;
        for &p in &visited {
            let access = self.sample(c, q, &paths, p)?;
            if !matches!(&access, Access::Partial { .. })
                && !(retained
                    && matches!(
                        &access,
                        Access::BoxContents { .. } | Access::PartMoved { .. }
                    ))
                || same.as_ref().is_some_and(|a| *a != access)
            {
                return None;
            }
            same = Some(access);
        }
        let access = same?;
        let witness = MarkWitness::Union(
            visited
                .iter()
                .map(|&at| MarkWitness::Point(Cut::Before(at)))
                .collect(),
        );
        span.samples = visited.len();
        let mut readable_fields = vec![];
        if matches!(access, Access::Partial { .. } | Access::PartMoved { .. }) {
            self.readable_components(c, q, &visited, &mut readable_fields);
        }
        let fact = Fact::Access {
            place,
            access,
            span,
            copy: false,
            owned_type: None,
            holder: None,
            readable_fields,
            gap: None,
            iterator: false,
            cleanup_holder: None,
        };
        let evidence=format!("{q:?} alone live in {group:?}, same partial move on all {visited:?} cuts of L{lo}..L{hi}");
        let mut p = denied::Restriction {
            fact,
            witness,
            evidence,
        }
        .prove(r.node, r.domain.clone());
        p.context = r.folded.clone();
        self.field_group(c, &mut p, lo, hi, extra.rows, cuts);
        Some(p)
    }

    // A one-line test can have a separate display row for its join.
    // Its span may point *back* to the other edge. Prove only the
    // outgoing break or the actual entry into a written if-let body.
    pub(super) fn entry_denial(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        nodes: &[Node<'_, '_>],
        r: &Request,
        extra: &mut marks::Extra<'_>,
        cuts: &BTreeMap<usize, BTreeSet<Location>>,
    ) -> Option<Proven> {
        use crate::row_space::RowOf;
        use rustc_hir::{ExprKind, Node as Hir};
        let Question::Access(id) = &r.question else {
            return None;
        };
        let n = *nodes.get(r.node)?;
        let branch = n.attribute("data-rv-kind")? == "branch_line";
        if c.shadowed.contains(&id.local)
            || !r.folded.is_empty()
            || (!branch && n.attribute("data-rv-kind")? != "line")
            || n.attribute("data-rv-state")? != "full_privilege"
            || n.attribute("data-rv-rule")? != "observed"
            || n.has_attribute("transform")
        {
            return None;
        }
        let MarkHandle::Stroke {
            body,
            hash,
            row,
            end,
            leg,
            state: Some(s),
            inactive: None,
        } = MarkHandle::parse(n.attribute("data-rv-mark")?)?
        else {
            return None;
        };
        if s.init != Init::Own
            || leg.0.is_empty() == branch
            || s.partial
            || s.reserved
            || s.shared
            || s.mutable
            || s.reference_live.is_some()
            || body != c.mir.source.def_id().index.as_u32()
            || body != r.domain.body.def_index()
            || r.domain.view != View::Borrowck
            || !extra
                .columns
                .get(&hash)
                .is_some_and(|(b, v)| *b == body && v.as_slice() == std::slice::from_ref(id))
        {
            return None;
        }
        let lo = c.rows.get(&row)?.0;
        let hi = c.rows.get(&end)?.0;
        if hi != lo + 1 {
            return None;
        }
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let start = |s| c.rows.get(&c.tcx.row_of(s).0).map(|p| p.0);
        let last = |s| c.rows.get(&c.tcx.end_row_of(s).0).map(|p| p.0);
        let exprs = || {
            c.tcx
                .hir_owner_nodes(owner)
                .nodes
                .iter()
                .filter_map(|v| match v.node {
                    Hir::Expr(e) if !e.span.from_expansion() => Some(e),
                    _ => None,
                })
        };
        let w = if branch {
            // The stroke inside an if, just after a nested match,
            // can denote a padded exit with its end before the Goto.
            // Require the actual merge of the two payload cases.
            let [(test, 0)] = leg.0.as_slice() else {
                return None;
            };
            if !id.projection.is_empty() || !c.mir.local_decls[id.local].ty.is_box() {
                return None;
            }
            let Hir::Expr(expr) = c
                .tcx
                .hir_owner_nodes(owner)
                .nodes
                .get(rustc_hir::ItemLocalId::from_u32(test.0))?
                .node
            else {
                return None;
            };
            let ExprKind::If(_, yes, None) = expr.kind else {
                return None;
            };
            let MarkWitness::Span { from, to } = &r.domain.witness else {
                return None;
            };
            let [Cut::OnEdge(a, b)] = from.as_slice() else {
                return None;
            };
            if to.as_slice() != [Cut::Before(*a)]
                || !c.real_edge(*a, *b)
                || !matches!(c.term(*a),Some(TerminatorKind::Goto{target}) if target.start_location()==*b)
                || last(yes.span) != Some(hi)
                || yes.span.from_expansion()
            {
                return None;
            }
            let exits = Self::arm_ends(c, yes.span, *b)?;
            if !exits.contains(a) || exits.len() < 2 {
                return None;
            }
            let q = Place::from(id.local);
            let paths = self.field_paths(q)?;
            let mut read = false;
            let mut moved = false;
            for &at in &exits {
                match self.sample(c, q, &paths, at)? {
                    Access::Read => read = true,
                    Access::Partial { .. }
                    | Access::BoxContents { possible: false }
                    | Access::PartMoved { .. }
                        if paths.iter().any(|&k| self.moved_in_execution(c, k, at)) =>
                    {
                        moved = true
                    }
                    _ => return None,
                }
            }
            if !read || !moved {
                return None;
            }
            MarkWitness::Point(Cut::Before(*b))
        } else {
            match &r.domain.witness {
                MarkWitness::Span { from, to }
                    if id.projection.is_empty() && !cuts.contains_key(&lo) =>
                {
                    let [Cut::OnEdge(a, v)] = from.as_slice() else {
                        return None;
                    };
                    let [Cut::OnEdge(_, before)] = to.as_slice() else {
                        return None;
                    };
                    if a.block != before.block
                        || a.statement_index < before.statement_index
                        || !c.real_edge(*a, *v)
                        || !matches!(c.term(*a),Some(TerminatorKind::Goto{target}) if target.start_location()==*v)
                    {
                        return None;
                    }
                    // The desugared exhaustion edge and the explicit break
                    // must meet here. Neither its test nor the other arm can
                    // by itself establish a restriction on the written break.
                    let mut exits = c
                        .prev
                        .get(v)?
                        .iter()
                        .copied()
                        .filter(|p| *p != *a && c.real_edge(*p, *v));
                    let stop = exits.next()?;
                    if exits.next().is_some()
                        || !matches!(c.term(stop),Some(TerminatorKind::Goto{target}) if target.start_location()==*v)
                        || !exprs().any(|e| {
                            let ExprKind::Break(dest, None) = e.kind else {
                                return false;
                            };
                            let Ok(target) = dest.target_id else {
                                return false;
                            };
                            let Hir::Expr(outer) = c.tcx.hir_node(target) else {
                                return false;
                            };
                            matches!(outer.kind, ExprKind::Loop(..))
                                && start(e.span) == Some(lo)
                                && last(e.span) == Some(lo)
                                && last(outer.span.source_callsite()) == Some(hi)
                                && c.mir.source_info(stop).span == e.span
                        })
                    {
                        return None;
                    }
                    MarkWitness::Union(vec![
                        MarkWitness::Point(Cut::Before(stop)),
                        MarkWitness::Point(Cut::Before(*v)),
                    ])
                }
                MarkWitness::DrawnSpan { to, arms, .. }
                    if arms.is_empty() && !id.projection.is_empty() =>
                {
                    let [Cut::OnEdge(test, skip)] = to.as_slice() else {
                        return None;
                    };
                    let frontier = cuts.get(&lo)?;
                    if frontier.len() != 2
                        || !frontier.contains(skip)
                        || !c.real_edge(*test, *skip)
                        || !matches!(c.term(*test), Some(TerminatorKind::SwitchInt { .. }))
                    {
                        return None;
                    }
                    let &entry = frontier.iter().find(|v| *v != skip)?;
                    let condition = c.mir.source_info(*test).span;
                    let first = c.mir.source_info(entry).span.source_callsite();
                    let end = c.mir.source_info(*skip).span;
                    if start(first) != Some(hi)
                        || !exprs().any(|e| {
                            let ExprKind::If(cond, yes, None) = e.kind else {
                                return false;
                            };
                            matches!(cond.kind, ExprKind::Let(..))
                                && start(cond.span) == Some(lo)
                                && last(cond.span) == Some(lo)
                                && cond.span.contains(condition)
                                && yes.span.contains(first)
                                && end.is_empty()
                                && yes.span.hi() == end.hi()
                        })
                    {
                        return None;
                    }
                    MarkWitness::Point(Cut::Before(entry))
                }
                _ => return None,
            }
        };
        let (fact, evidence) = self.access(c, id, &w)?;
        if !matches!(
            &fact,
            Fact::Access {
                access: Access::Moved { possible: true } | Access::PartMoved { readable: None, .. },
                ..
            }
        ) {
            return None;
        }
        extra.alternatives.owner(nodes, r.node, hash, false)?;
        Some(
            denied::Restriction {
                fact,
                witness: w,
                evidence,
            }
            .prove(r.node, r.domain.clone()),
        )
    }
}
