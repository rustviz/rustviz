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
                let paths = self.field_paths(field)?;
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
                        self.field_readable(c, field).is_some()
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
            if !matches!(n.attribute("data-rv-state"),Some("full_privilege"|"full_privilege_uninit"))
                || n.has_attribute("data-rv-part")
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

    // One physical column can denote several declarations, e.g. the
    // parameters bound by two disjoint match arms. Never select by
    // lettering. The whole corridor must identify the same live local
    // and the same missing field, including all visible source cuts.
    pub(super) fn column_partial(
        &mut self, c:&mut Compiler<'_, 'tcx>, n:Node<'_, '_>, r:&Request,
        extra:&marks::Extra<'_>, cuts:&BTreeMap<usize,BTreeSet<Location>>
    )->Option<Proven>{
        let Question::Column(group)=&r.question else{return None};
        if group.len()<2 || group.iter().any(|id| !id.projection.is_empty())
            || r.domain.view!=View::Borrowck || n.attribute("data-rv-kind")!=Some("line")
            || n.attribute("data-rv-state")!=Some("full_privilege")
            || n.has_attribute("data-rv-part") || n.has_attribute("transform") {return None}
        let token=n.attribute("data-rv-mark")?;
        let h=MarkHandle::parse(token)?;
        if h.token()!=token {return None}
        let MarkHandle::Stroke{body,hash,row,end,leg,state:Some(s),inactive:None}=h else{return None};
        let &(lo,_)=extra.rows.get(&row)?;
        let &(hi,_)=extra.rows.get(&end)?;
        let (b,registered)=extra.columns.get(&hash)?;
        if lo>=hi || *b!=body || body!=c.mir.source.def_id().index.as_u32() || group!=registered
            || r.domain.body.def_index()!=body || !leg.0.is_empty() || s.init!=Init::Partly || !s.partial
            || s.shared || s.mutable || s.reserved || s.reference_live.is_some(){return None}
        let (run, mut span)=Self::sampling_points(c,&r.domain.witness)?;
        // Two adjacent pieces can share a proposal (the same broad
        // span) even though another field moves at their common dot.
        let visited=Self::gap_trace(c,&run,lo,hi,extra.rows,cuts)?;
        if visited.is_empty() || visited.iter().any(|p| !c.reachable.contains(p) || c.mir[p.block].is_cleanup) {return None}
        let mut selected=None;
        for id in group {
            let mut live=0;
            for &p in &visited {
                self.dead.seek_before_primary_effect(p);
                if !self.dead.get().contains(id.local){live+=1}
            }
            if live>0 && (live!=visited.len() || selected.replace(id).is_some()){return None}
        }
        let id=selected?;
        use rustc_mir_dataflow::impls::MaybeStorageLive;
        let mut storage = MaybeStorageLive::new(std::borrow::Cow::Owned(always_storage_live_locals(c.mir)))
            .iterate_to_fixpoint(c.tcx,c.mir,None).into_results_cursor(c.mir);
        for &at in &visited {
            storage.seek_before_primary_effect(at);
            if group.iter().any(|p|p!=id && storage.get().contains(p.local)){return None}
        }
        let q=Place::from(id.local);
        let place=c.named(q).filter(|v|v.id==*id)?;
        let paths=self.field_paths(q)?;
        let mut same=None;
        for &p in &visited {
            let access=self.sample(c,q,&paths,p)?;
            if !matches!(&access,Access::Partial{..}) || same.as_ref().is_some_and(|a|*a!=access){return None}
            same=Some(access);
        }
        let access=same?;
        let witness=MarkWitness::Union(visited.iter().map(|&at|MarkWitness::Point(Cut::Before(at))).collect());
        span.samples=visited.len();
        let mut readable_fields=vec![];
        self.readable_components(c,q,&visited,&mut readable_fields);
        let fact=Fact::Access{place,access,span,copy:false,owned_type:None,holder:None,
            readable_fields,gap:None,iterator:false,cleanup_holder:None};
        let evidence=format!("{q:?} alone live in {group:?}, same partial move on all {visited:?} cuts of L{lo}..L{hi}");
        let mut p=denied::Restriction{fact,witness,evidence}.prove(r.node,r.domain.clone());
        p.context=r.folded.clone();
        self.field_group(c,&mut p,lo,hi,extra.rows,cuts);
        Some(p)
    }

    // A one-line test can have a separate display row for its join.
    // Its span may point *back* to the other edge. Prove only the
    // outgoing break or the actual entry into a written if-let body.
    pub(super) fn entry_denial(
        &mut self, c:&mut Compiler<'_, 'tcx>, nodes:&[Node<'_, '_>], r:&Request,
        extra:&mut marks::Extra<'_>, cuts:&BTreeMap<usize,BTreeSet<Location>>
    )->Option<Proven>{
        use crate::row_space::RowOf;
        use rustc_hir::{ExprKind, Node as Hir};
        let Question::Access(id)=&r.question else{return None};
        let n=*nodes.get(r.node)?;
        if c.shadowed.contains(&id.local) || !r.folded.is_empty() ||
            n.attribute("data-rv-kind")?!="line" || n.attribute("data-rv-state")?!="full_privilege" ||
            n.attribute("data-rv-rule")?!="observed" || n.has_attribute("transform") {return None}
        let MarkHandle::Stroke{body,hash,row,end,leg,state:Some(s),inactive:None}=MarkHandle::parse(n.attribute("data-rv-mark")?)? else{return None};
        if s.init!=Init::Own || !leg.0.is_empty() || s.partial || s.reserved ||
            s.shared || s.mutable || s.reference_live.is_some() || body!=c.mir.source.def_id().index.as_u32() ||
            body!=r.domain.body.def_index() || r.domain.view!=View::Borrowck ||
            !extra.columns.get(&hash).is_some_and(|(b,v)|*b==body && v.as_slice()==std::slice::from_ref(id)) {return None}
        let lo=c.rows.get(&row)?.0;
        let hi=c.rows.get(&end)?.0;
        if hi!=lo+1{return None}
        let owner=c.tcx.local_def_id_to_hir_id(c.mir.source.def_id().as_local()?).owner;
        let start=|s|c.rows.get(&c.tcx.row_of(s).0).map(|p|p.0);
        let last=|s|c.rows.get(&c.tcx.end_row_of(s).0).map(|p|p.0);
        let exprs=||c.tcx.hir_owner_nodes(owner).nodes.iter().filter_map(|v|match v.node{
             Hir::Expr(e) if !e.span.from_expansion()=>Some(e),_=>None
        });
        let w=match &r.domain.witness{
            MarkWitness::Span{from,to} if id.projection.is_empty() && !cuts.contains_key(&lo)=>{
                let [Cut::OnEdge(a,v)]=from.as_slice() else{return None};
                let [Cut::OnEdge(_,before)]=to.as_slice() else{return None};
                if a.block!=before.block || a.statement_index<before.statement_index || !c.real_edge(*a,*v) ||
                    !matches!(c.term(*a),Some(TerminatorKind::Goto{target}) if target.start_location()==*v){return None}
                // The desugared exhaustion edge and the explicit break
                // must meet here. Neither its test nor the other arm can
                // by itself establish a restriction on the written break.
                let mut exits=c.prev.get(v)?.iter().copied().filter(|p| *p!=*a && c.real_edge(*p,*v));
                let stop=exits.next()?;
                if exits.next().is_some() || !matches!(c.term(stop),Some(TerminatorKind::Goto{target}) if target.start_location()==*v)
                   || !exprs().any(|e|{
                        let ExprKind::Break(dest,None)=e.kind else{return false};
                        let Ok(target)=dest.target_id else{return false};
                        let Hir::Expr(outer)=c.tcx.hir_node(target) else{return false};
                        matches!(outer.kind,ExprKind::Loop(..)) &&
                            start(e.span)==Some(lo) && last(e.span)==Some(lo) &&
                            last(outer.span.source_callsite())==Some(hi) &&
                            c.mir.source_info(stop).span==e.span
                    }){return None}
                MarkWitness::Union(vec![MarkWitness::Point(Cut::Before(stop)),MarkWitness::Point(Cut::Before(*v))])
            }
            MarkWitness::DrawnSpan{to,arms,..} if arms.is_empty() && !id.projection.is_empty()=>{
                let [Cut::OnEdge(test,skip)]=to.as_slice() else{return None};
                let frontier=cuts.get(&lo)?;
                if frontier.len()!=2 || !frontier.contains(skip) || !c.real_edge(*test,*skip) ||
                    !matches!(c.term(*test),Some(TerminatorKind::SwitchInt{..})){return None}
                let &entry=frontier.iter().find(|v|*v!=skip)?;
                let condition=c.mir.source_info(*test).span;
                let first=c.mir.source_info(entry).span.source_callsite();
                let end=c.mir.source_info(*skip).span;
                if start(first)!=Some(hi) || !exprs().any(|e|{
                    let ExprKind::If(cond,yes,None)=e.kind else{return false};
                    matches!(cond.kind,ExprKind::Let(..)) && start(cond.span)==Some(lo) &&
                        last(cond.span)==Some(lo) && cond.span.contains(condition) &&
                        yes.span.contains(first) && end.is_empty() && yes.span.hi()==end.hi()
                }){return None}
                MarkWitness::Point(Cut::Before(entry))
            }
            _=>return None,
        };
        let (fact,evidence)=self.access(c,id,&w)?;
        if !matches!(&fact,Fact::Access{access:Access::Moved{possible:true}|Access::PartMoved{readable:None,..},..}){return None}
        extra.alternatives.owner(nodes,r.node,hash,false)?;
        Some(denied::Restriction{fact,witness:w,evidence}.prove(r.node,r.domain.clone()))
    }
}
