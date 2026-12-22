//! Separate the value arriving on an exit from the other users of
//! the same cleanup code. The spelling of the binding is immaterial.
use super::*;
use crate::row_space::RowOf;
use marks::variants::owns_dot;
use roxmltree::Node;
use rustc_hir as hir;

impl<'tcx> Compiler<'_, 'tcx> {
    // A whole value of a type that needs drop retains its symbol
    // with an unknown tag. An opened parameter can instead have
    // already lost its last field on one of the incoming arms.
    pub(super) fn check_open_variant(&self, p: &mut Proven, extra: &marks::Extra<'_>) {
        let Fact::Drop {
            place,
            decision,
            flag,
            exit: None,
            leg: None,
            temporary,
            ..
        } = &p.fact
        else {
            return;
        };
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return;
        };
        let l = place.id.local;
        if !place.id.projection.is_empty()
            || self.mir[at.block].is_cleanup
            || !self.reachable.contains(&at)
            || !matches!(self.term(at),
                Some(TerminatorKind::Drop{place:q,replace:false,..}) if q.as_local()==Some(l))
        {
            return;
        }
        if matches!(
            decision,
            DropDecision::Runtime {
                how: Lowering::ConditionalParts,
                ..
            }
        ) && l.index() > 0
            && l.index() <= self.mir.arg_count
            && self.definitions.get(&l).is_none_or(Vec::is_empty)
            && matches!(&p.execution.dispatch,Some(TagDispatch::Selected{root,known:None,..}) if root.id==place.id)
        {
            p.execution.open_input = true;
            return;
        }
        if *flag || !matches!(decision, DropDecision::Direct) {
            return;
        }
        let b = p.domain.body.def_index();
        if !*temporary {
            p.execution.terminal_fields = extra
                .columns
                .values()
                .filter(|(body, _)| *body == b)
                .filter_map(|(_, ids)| match ids.as_slice() {
                    [id] if !id.projection.is_empty()
                        && place.id.contains(id)
                        && id
                            .projection
                            .iter()
                            .all(|e| matches!(e, crate::facts::EndProjection::Field(_)))
                        && scope_exit::concrete_field(self, id) =>
                    {
                        Some(id.clone())
                    }
                    _ => None,
                })
                .collect();
        }
    }


    // Replacing *m destroys the old referent, not m. The direct
    // referent proof has already checked the unique loan from this
    // owner and its continuity through the store. Require the exact
    // old value at an unconditional drop in both MIR views.
    fn owner_replacement(
        &self,
        p: &Proven,
        extra: &marks::Extra<'_>,
        parts: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) -> Option<(Location, String)> {
        let Fact::ReferentWrite { target, holder, dest, issue, .. } = p.fact() else { return None };
        let MarkWitness::Point(Cut::At(store)) = p.domain.witness else { return None };
        let row = extra.source_line(p.node, p.domain.body.def_index())?;
        let owner = &target.id;
        if !owner.projection.is_empty() || !holder.id.projection.is_empty()
            || p.arm.is_some() || p.cue.is_some() || p.route.as_slice() != [*issue, store]
            || self.mir[store.block].is_cleanup
            || !scope_exit::concrete_field(self, owner)
        { return None }
        let (lhs, Rvalue::Use(Operand::Move(new))) = self.assignment(store)? else { return None };
        if lhs.local != holder.id.local || lhs.projection.as_slice() != [ProjectionElem::Deref]
            || PlaceId::new(self.tcx, *lhs) != dest.id
            || self.unique_reference(lhs.local, store) != Some(*issue)
            || new.ty(self.mir, self.tcx).ty != lhs.ty(self.mir, self.tcx).ty
        { return None }
        let &[drop] = self.prev.get(&store)?.as_slice() else { return None };
        let TerminatorKind::Drop { place, replace: true, target: next, .. } = self.term(drop)? else {
            return None;
        };
        let span = self.mir.source_info(store).span.source_callsite();
        if place != lhs || next.start_location() != store || !self.normal_step(drop, store)
            || self.mir[drop.block].is_cleanup || span.is_dummy()
            || self.rows.get(&self.tcx.row_of(span).0)?.0 != row
            || self.unique_reference(lhs.local, drop) != Some(*issue)
        { return None }
        let bb = parts.get_or_insert_with(||runtime::Replay::new(self)).as_ref()?
            .replaced_referent(self, drop, *lhs)?;
        Some((drop, format!("replacement of {lhs:?} at {drop:?} before {store:?}, runtime bb{bb}")))
    }
    pub(super) fn terminal_marks(
        &self,
        out: &mut [Proven],
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
        parts: &mut Option<Option<runtime::Replay<'tcx>>>,
    ) {
        let active = out
            .iter()
            .filter(|p| matches!(p.fact(), Fact::Drop { .. }))
            .map(|p| p.node)
            .collect::<BTreeSet<_>>();
        for p in out {
            if active.contains(&p.node) {
                continue;
            }
            if let Some((at, evidence)) = self.owner_replacement(p, extra, parts) {
                p.execution.terminal_drop = Some(at);
                p.evidence.push_str(&format!(" | {evidence}"));
                continue;
            }
            let Some(n) = nodes.get(p.node).copied() else {
                continue;
            };
            let id = match p.fact() {
                Fact::StorageEnd { place, .. } => &place.id,
                f if matches!(f, Fact::Handoff { .. }) => {
                    let Some(field) = f.receipt().filter(|q| !q.id.projection.is_empty()) else {
                        continue;
                    };
                    &field.id
                }
                _ => continue,
            };
            let b = p.domain.body.def_index();
            let Some(sites) = extra.scope_sites.get(&(b, id.clone())) else {
                continue;
            };
            let mut selected=sites.iter().filter(|(node,o)|*node==p.node && o.successor.is_none() &&
                matches!(self.term(o.at),Some(TerminatorKind::Drop{replace:false,place:q,..}) if q.as_local()==Some(id.local)));
            let Some((_, o)) = selected.next() else {
                continue;
            };
            if selected.next().is_some()
                || !self.reachable.contains(&o.at)
                || self.mir[o.at.block].is_cleanup
                || marks::variants::terminal(n, b, id, extra.columns, o.at).is_none()
                || self.destruction_route(o.exit, None, o.at).is_none()
            {
                continue;
            }
            let Some((fact, evidence)) = parts
                .get_or_insert_with(|| runtime::Replay::new(self))
                .as_ref()
                .and_then(|rt| rt.drop_at(self, o.at, id, false, None))
            else {
                continue;
            };
            if !matches!(&fact,Fact::Drop{place:q,flag:false,decision:DropDecision::Runtime{how:Lowering::Whole|Lowering::Member{..},cleanup:None,..},..} if q.id==*id)
                || !scope_exit::concrete_field(self, id)
            {
                continue;
            }
            p.execution.terminal_drop = Some(o.at);
            p.evidence
                .push_str(&format!(" | terminal glyph {evidence}"));
        }
    }
    pub(super) fn continue_payload(
        &self,
        p: &Proven,
        v: &VariantDrop,
        at: Location,
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
        state: &mut state::State<'_, 'tcx>,
    ) -> Option<Location> {
        let TerminatorKind::Drop {
            place,
            replace: false,
            ..
        } = *self.term(at)?
        else {
            return None;
        };
        let l = place.as_local()?;
        let n = *nodes.get(p.node)?;
        if l != v.field.local
            || n.attribute("data-rv-event")? != "exit_path_drop"
            || self.mir[at.block].is_cleanup
            || !self.reachable.contains(&at)
            || !self.mir[at.block].statements.iter().all(|s| {
                matches!(s.kind,StatementKind::StorageDead(x) if x!=l)
                    || matches!(s.kind, StatementKind::Nop)
            })
        {
            return None;
        }
        // A match-arm false edge identifies the exact pattern whose
        // body is a bare continue. Follow only the real successor.
        let mut selected=self.extents.jumps.iter().filter_map(|&jump|{
            let hir::Node::Expr(e)=self.tcx.hir_node(jump) else{return None};
            let hir::ExprKind::Continue(dest)=e.kind else{return None};
            dest.target_id.ok()?;
            let hir::Node::Arm(a)=self.tcx.parent_hir_node(jump) else{return None};
            if a.body.hir_id!=jump || a.guard.is_some() || a.pat.span.from_expansion(){return None}
            let hir::Node::Expr(m)=self.tcx.parent_hir_node(a.hir_id) else{return None};
            let hir::ExprKind::Match(_,arms,hir::MatchSource::Normal)=m.kind else{return None};
            let k=arms.iter().position(|x|x.hir_id==a.hir_id)?;
            owns_dot(n,p.domain.body.def_index(),&PlaceId::local(l),extra.columns,None,Some((m.hir_id.local_id.as_u32(),k)))?;
            let line=self.tcx.row_of(e.span).0;
            if n.attribute("data-rv-line")?.parse::<usize>().ok()?!=self.rows.get(&line)?.0{return None}
            let mut incoming=self.mir.basic_blocks.predecessors()[at.block].iter().filter_map(|&bb|{
                let entry=self.mir.terminator_loc(bb);
                (matches!(self.term(entry),Some(TerminatorKind::FalseEdge{real_target,..}) if *real_target==at.block)
                    && self.mir.source_info(entry).span==a.pat.span && self.reachable.contains(&entry) &&
                    self.real_edge(entry,at.block.start_location())).then_some(entry)
            }).collect::<BTreeSet<_>>();
            (incoming.len()==1).then(||incoming.pop_first()).flatten()
        });
        let via = selected.next()?;
        if selected.next().is_some() {
            return None;
        }
        scope_exit::selected_field(self, &v.field, via)?;
        state.whole_incoming(place, via)?;
        Some(via)
    }

    // An explicit return has its own mark. Its guarded field drops
    // must not also furnish the caption of the ordinary scope end.
    pub(super) fn separate_returns(
        &self,
        out: &mut Vec<Proven>,
        nodes: &[Node<'_, '_>],
        extra: &marks::Extra<'_>,
    ) {
        let mut replay = None;
        let mut redundant = BTreeSet::new();
        for i in 0..out.len() {
            let p = &out[i];
            let Fact::Drop {
                place,
                temporary: false,
                exit: None,
                leg: None,
                decision: DropDecision::ConditionalFields { .. } | DropDecision::Direct,
                ..
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Point(Cut::At(early)) = p.domain.witness else {
                continue;
            };
            let Some(n) = nodes.get(p.node).copied() else {
                continue;
            };
            if n.attribute("data-rv-event") != Some("owner_go_out_of_scope")
                || p.departure.is_some()
            {
                continue;
            }
            let b = p.domain.body.def_index();
            let Some(sites) = extra.scope_sites.get(&(b, place.id.clone())) else {
                continue;
            };
            let mut ordinary = sites.iter().filter(|(node, o)| {
                *node == p.node
                    && o.exit.is_none()
                    && o.successor.is_none()
                    && o.at != early
                    && owns_dot(n, b, &place.id, extra.columns, Some(o.at), None).is_some()
            });
            let Some((_, o)) = ordinary.next() else {
                continue;
            };
            if ordinary.next().is_some() {
                continue;
            }
            let at = o.at;
            if ![early,at].into_iter().all(|s|self.reachable.contains(&s) && !self.mir[s.block].is_cleanup &&
                 matches!(self.term(s),Some(TerminatorKind::Drop{place:q,replace:false,..}) if q.as_local()==Some(place.id.local))){continue}
            let Some(exits) = self.retiring_sites(early, Some) else {
                continue;
            };
            if self.retiring_sites(at,Some).is_some() ||
                !exits.iter().all(|&(_,_,depart)|out.iter().any(|q|q.node!=p.node && q.domain.witness==MarkWitness::Point(Cut::At(early)) &&
                    matches!(q.fact(),Fact::Drop{place:base,exit:Some(exit),..} if (*exit==loc(depart) ||
                        self.next.get(&depart).is_some_and(|next|matches!(next.as_slice(),[to] if loc(*to)==*exit && self.real_edge(depart,*to))))
                        && base.id==PlaceId::local(place.id.local)))){continue}
            let Some(j)=out.iter().position(|q|q.domain.witness==MarkWitness::Point(Cut::At(at)) &&
                matches!(q.fact(),Fact::Drop{place:base,exit:None,flag:false,decision:DropDecision::Direct,..} if base.id==PlaceId::local(place.id.local))) else{continue};
            if place.id.projection.is_empty() {
                if out[j].node == p.node {
                    redundant.insert(i);
                    out[j].execution.stale_drop = Some(early);
                }
                continue;
            }
            let Some((fact, evidence)) = replay
                .get_or_insert_with(|| runtime::Replay::new(self))
                .as_ref()
                .and_then(|rt| rt.drop_at(self, at, &place.id, false, None))
            else {
                continue;
            };
            if !matches!(&fact,Fact::Drop{place:member,flag:false,decision:DropDecision::Runtime{how:Lowering::Member{..},cleanup:None,..},..}if member.id==place.id)
            {
                continue;
            }
            let arm = out[j].arm;
            let cue = out[j].cue.clone();
            let p = &mut out[i];
            p.domain.mark = MarkRef::Operand(at);
            p.domain.witness = MarkWitness::Point(Cut::At(at));
            p.fact = fact;
            p.evidence = format!("{evidence} | separate returns {exits:?} through {early:?}");
            p.context = vec![Cut::At(at)];
            p.route = vec![at];
            p.execution.stale_drop = Some(early);
            p.arm = arm;
            p.cue = cue;
        }
        let mut indices = 0..;
        out.retain(|_| !redundant.contains(&indices.next().unwrap()));
    }
}
