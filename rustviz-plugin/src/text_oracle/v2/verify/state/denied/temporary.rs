//! A temporary can lose a different field on each route into the
//! same arm. A union of maybe-uninitialized fields is insufficient:
//! the other variant might never have contained the field at all.
use super::*;
use crate::facts::table::Init;
use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;

type Taken = BTreeMap<Location, PlaceId>;

impl<'tcx> State<'_, 'tcx> {
    // Prove a non-Copy field move on *every* real path to the cut.
    // Do not cross a store to any part, the end of storage, a whole
    // transfer, or a destructor. An incoming edge at a shared cleanup
    // represents just that predecessor, not all entries to the cleanup.
    fn taken_before(
        &self,
        c: &Compiler<'_, 'tcx>,
        local: Local,
        cut: Location,
        entry: Option<(Location, Location)>,
        seen: &mut BTreeSet<Location>,
        taken: &mut Taken,
    ) -> Option<()> {
        let mut work = vec![cut];
        while let Some(at) = work.pop() {
            if !seen.insert(at) {
                continue;
            }
            if at == START_BLOCK.start_location() || c.mir[at.block].is_cleanup {
                return None;
            }
            let mut reached = false;
            for &prev in c.prev.get(&at)? {
                if !c.real_edge(prev, at)
                    || entry.is_some_and(|(from, to)| at == to && prev != from)
                {
                    continue;
                }
                reached = true;
                if c.mir[prev.block].is_cleanup
                    || self.md.init_loc_map[prev]
                        .iter()
                        .any(|&i| self.md.move_paths[self.md.inits[i].path].place.local == local)
                    || matches!(c.term(prev), Some(TerminatorKind::Drop { place, .. }) if place.local == local)
                    || matches!(c.mir[prev.block].statements.get(prev.statement_index).map(|s| &s.kind),
                        Some(StatementKind::StorageLive(l) | StatementKind::StorageDead(l)) if *l == local)
                {
                    return None;
                }
                let mut moved = false;
                for &i in &self.md.loc_map[prev] {
                    let m = &self.md.moves[i];
                    let q = self.md.move_paths[m.path].place;
                    if q.local != local {
                        continue;
                    }
                    let (_, Rvalue::Use(Operand::Move(src))) = c.assignment(prev)? else {
                        return None;
                    };
                    if m.source != prev
                        || *src != q
                        || !matches!(q.projection.last(), Some(ProjectionElem::Field(..)))
                        || q.projection.iter().any(|e| {
                            !matches!(e, ProjectionElem::Field(..) | ProjectionElem::Downcast(..))
                        })
                        || c.tcx.type_is_copy_modulo_regions(
                            c.mir.typing_env(c.tcx),
                            c.tcx.erase_and_anonymize_regions(q.ty(c.mir, c.tcx).ty),
                        )
                    {
                        return None;
                    }
                    taken.insert(prev, PlaceId::new(c.tcx, q));
                    moved = true;
                }
                if !moved {
                    work.push(prev);
                }
            }
            if !reached {
                return None;
            }
        }
        Some(())
    }

    // A receipt is anchored to the production of the tuple. When the
    // same pattern immediately takes a field, no source gap exists
    // between these two effects. Use the first transfer as the start
    // only after walking the unique normal path on this same row.
    fn destructured_receipt(
        &self,
        c: &Compiler<'_, 'tcx>,
        local: Local,
        original: &MarkWitness,
        lo: usize,
    ) -> Option<MarkWitness> {
        let MarkWitness::Span { from, to } = original else {
            return None;
        };
        let ([Cut::AfterNormal(def)], [Cut::Before(stop)]) = (from.as_slice(), to.as_slice())
        else {
            return None;
        };
        // A tuple can be produced by a call as well as by a literal.
        // Only its normal successor receives the returned value.
        let received = matches!(c.assignment(*def), Some((q, Rvalue::Aggregate(_, _))) if q.as_local() == Some(local))
            || matches!(c.term(*def), Some(TerminatorKind::Call { destination, target: Some(target), .. })
                if destination.as_local() == Some(local) && c.normal_step(*def, target.start_location()));
        if c.definitions.get(&local)?.as_slice() != [*def]
            || !received
            || !matches!(
                c.mir.local_decls[local].ty.kind(),
                rustc_middle::ty::Tuple(_)
            )
        {
            return None;
        }
        let (all, span) = Self::sampling_points(c, original)?;
        if span.cyclic || !all.contains(stop) {
            return None;
        }
        let site = c.mir.source_info(*def).span;
        let row = c.rows.get(&c.tcx.row_of(site).0)?.0;
        if site.is_dummy()
            || site.from_expansion()
            || row > lo
            || c.rows.get(&c.tcx.end_row_of(site).0)?.0 != row
        {
            return None;
        }
        let mut at = *def;
        let mut seen = BTreeSet::new();
        while seen.insert(at) && at != *stop {
            at = only(
                c.next
                    .get(&at)?
                    .iter()
                    .copied()
                    .filter(|&p| c.real_edge(at, p) && !c.mir[p.block].is_cleanup),
            )?;
            if !all.contains(&at) {
                return None;
            }
            let current = c.mir.source_info(at).span;
            if current.is_dummy()
                || current.from_expansion()
                || c.rows.get(&c.tcx.row_of(current).0)?.0 != row
                || c.rows.get(&c.tcx.end_row_of(current).0)?.0 != row
            {
                return None;
            }
            if self.md.loc_map[at].iter().any(|&i| {
                let p = self.md.move_paths[self.md.moves[i].path].place;
                p.local == local && !p.projection.is_empty()
            }) {
                let (_, Rvalue::Use(Operand::Move(src))) = c.assignment(at)? else {
                    return None;
                };
                if src.local != local || src.projection.is_empty() {
                    return None;
                }
                return Some(MarkWitness::Span {
                    from: vec![Cut::AfterNormal(at)],
                    to: to.clone(),
                });
            }
        }
        None
    }

    // The loop exit dot can be anchored to the failed pattern, even
    // though a break reaches the same join on a separate cleanup path.
    // Resolve the written break and trace that path up to the scrutinee
    // drop. Never include the fresh scrutinee from another iteration.
    fn broken_pattern(
        c: &Compiler<'_, 'tcx>,
        local: Local,
        original: &MarkWitness,
        lo: usize,
        hi: usize,
    ) -> Option<MarkWitness> {
        let MarkWitness::DrawnSpan {
            from: Cut::Before(start),
            to,
            arms,
            ..
        } = original
        else {
            return None;
        };
        let [Cut::OnEdge(split, other)] = to.as_slice() else {
            return None;
        };
        let owner = c
            .tcx
            .local_def_id_to_hir_id(c.mir.source.def_id().as_local()?)
            .owner;
        let span = c.mir.source_info(*start).span;
        let jump = only(c.tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|v| {
            let hir::Node::Expr(e) = v.node else {
                return None;
            };
            (e.span == span && matches!(e.kind, ExprKind::Break(..))).then_some(e)
        }))?;
        let ExprKind::Break(dest, None) = jump.kind else {
            return None;
        };
        let hir::Node::Expr(expr) = c.tcx.hir_node(dest.target_id.ok()?) else {
            return None;
        };
        let (test, body) = while_test(expr)?;
        let [def] = c.definitions.get(&local)?.as_slice() else {
            return None;
        };
        if span.is_dummy()
            || span.from_expansion()
            || !body.span.contains(span)
            || c.rows.get(&c.tcx.row_of(span).0)?.0 != lo
            || c.rows.get(&c.tcx.end_row_of(expr.span).0)?.0 != hi
            || !test
                .span
                .contains(c.mir.source_info(*def).span.source_callsite())
            || !matches!(c.term(*split), Some(TerminatorKind::SwitchInt { .. }))
            || !c.real_edge(*split, *other)
            || !arms.iter().flatten().any(|&(a, b, yes)| {
                yes && c.real_edge(a, b)
                    && b.block == start.block
                    && b.statement_index <= start.statement_index
            })
        {
            return None;
        }
        let mut at = *start;
        let mut path = Vec::new();
        while !path.contains(&at) {
            path.push(at);
            if matches!(c.term(at), Some(TerminatorKind::Drop{place,replace:false,..}) if place.as_local()==Some(local))
            {
                // The failed pattern must reach another drop of this
                // very local. Neither incoming edge describes the other.
                if !matches!(c.term(*other), Some(TerminatorKind::Drop{place,replace:false,..}) if place.as_local()==Some(local))
                    || at == *other
                    || path.contains(other)
                {
                    return None;
                }
                return Some(MarkWitness::Union(
                    path.into_iter()
                        .map(|x| MarkWitness::Point(Cut::Before(x)))
                        .collect(),
                ));
            }
            at = only(
                c.next
                    .get(&at)?
                    .iter()
                    .copied()
                    .filter(|&p| c.real_edge(at, p) && !c.mir[p.block].is_cleanup),
            )?;
        }
        None
    }

    pub(super) fn temporary_parts(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        r: &Request,
        n: Node<'_, '_>,
        extra: &marks::Extra<'_>,
    ) -> Option<Restriction> {
        let Question::Access(id) = &r.question else {
            return None;
        };
        let local = id.local;
        let token = n.attribute("data-rv-mark")?;
        let handle = MarkHandle::parse(token)?;
        if handle.token() != token {
            return None;
        }
        let MarkHandle::Stroke {
            hash,
            body,
            row,
            end,
            leg,
            state: Some(state),
            inactive: None,
        } = handle
        else {
            return None;
        };
        let (owner, places) = extra.columns.get(&hash)?;
        let kind = n.attribute("data-rv-kind")?;
        let rule = n.attribute("data-rv-rule")?;
        let jump = kind == "branch_line"
            && rule == "loop_exit"
            && n.attribute("data-rv-jump") == Some("true");
        if !id.projection.is_empty()
            || n.has_attribute("data-rv-part")
            || n.attribute("data-rv-state")? != "full_privilege_uninit"
            || !matches!(kind, "line" | "branch_line")
            || leg.0.is_empty() != (kind == "line" || jump)
            || state.init != Init::Partly
            || !state.partial
            || state.shared
            || state.reserved
            || state.mutable
            || state.reference_live.is_some()
            || extra.rows.get(&row)?.0 != n.attribute("data-rv-line")?.parse::<usize>().ok()?
            || extra.rows.get(&end)?.0 != n.attribute("data-rv-line-end")?.parse::<usize>().ok()?
            || end <= row
            || body != *owner
            || body != c.mir.source.def_id().index.as_u32()
            || places.is_empty()
            || places.iter().any(|p| p != id)
            || c.mir.local_kind(local) != rustc_middle::mir::LocalKind::Temp
            || c.mir.local_decls[local].is_user_variable()
            || c.names.contains_key(&local)
            || c.iterators.contains(&local)
            || c.mir.local_decls[local].ty.is_ref()
        {
            return None;
        }

        let lo = extra.rows.get(&row)?.0;
        let hi = extra.rows.get(&end)?.0;
        let witness = if jump {
            Self::broken_pattern(c, local, &r.domain.witness, lo, hi)?
        } else if rule == "receipt observed" && kind == "line" {
            self.destructured_receipt(c, local, &r.domain.witness, lo)?
        } else {
            r.domain.witness.clone()
        };
        let (run, span) = Self::sampling_points(c, &witness)?;
        if run.is_empty() || span.cyclic {
            return None;
        }
        let entry = match &witness {
            MarkWitness::DrawnSpan {
                from: Cut::OnEdge(a, b),
                ..
            } if run.contains(b) && !run.contains(a) && c.real_edge(*a, *b) => Some((*a, *b)),
            MarkWitness::DrawnSpan {
                from: Cut::OnEdge(..),
                ..
            } => return None,
            _ => None,
        };
        let mut seen = BTreeSet::new();
        let mut taken = Taken::new();
        for &at in &run {
            self.dead.seek_before_primary_effect(at);
            if self.dead.get().contains(local) {
                return None;
            }
            self.taken_before(c, local, at, entry, &mut seen, &mut taken)?;
        }
        if taken.is_empty() {
            return None;
        }
        let moves = taken
            .iter()
            .map(|(at, q)| ((at.block.index(), at.statement_index), q.clone()))
            .collect();
        let place = Named {
            components: vec![],
            id: id.clone(),
            name: "this temporary".into(),
            ty: Category::Value,
        };
        let fact = Fact::Access {
            place,
            span,
            access: Access::TemporaryPartial { moves },
            iterator: false,
            copy: false,
            holder: None,
            cleanup_holder: None,
            readable_fields: vec![],
            owned_type: None,
            gap: None,
        };
        Some(Restriction {
            fact, witness,
            evidence: format!("{local:?}: projected moves {taken:?} on all real paths to {} cuts, entry {entry:?}", run.len()),
        })
    }
}
