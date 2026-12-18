//! Relate a proved MIR observation to the visible source interval.
//! A binding can have a value in MIR well before the source let ends.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
};
use rustc_span::Span;

#[derive(Default)]
struct Extents {
    bindings: Vec<(Span, Span)>,
    labelled: Vec<Span>,
    blocks: Vec<Span>,
    assigns: Vec<(Span, Span)>,
    exits: Vec<(Span,bool)>,
}
impl<'tcx> Visitor<'tcx> for Extents {
    fn visit_stmt(&mut self, s: &'tcx hir::Stmt<'tcx>) {
        if let hir::StmtKind::Let(l) = s.kind {
            if !s.span.from_expansion() {
                self.bindings.push((l.pat.span, s.span));
            }
        }
        intravisit::walk_stmt(self, s)
    }
    fn visit_block(&mut self, b: &'tcx hir::Block<'tcx>) {
        if !b.span.from_expansion() {
            self.blocks.push(b.span);
        }
        intravisit::walk_block(self, b)
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        if matches!(
            e.kind,
            hir::ExprKind::Block(_, Some(_)) | hir::ExprKind::Loop(..)
        ) {
            self.labelled.push(e.span.source_callsite());
        }
        match e.kind{
            hir::ExprKind::Ret(_) if !e.span.from_expansion()=>self.exits.push((e.span,false)),
            hir::ExprKind::Match(_,_,hir::MatchSource::TryDesugar(_))=>
                self.exits.push((e.span.source_callsite(),true)),
            _=>{}
        }
        if let hir::ExprKind::Assign(lhs, _, _) = e.kind {
            self.assigns
                .push((lhs.span.source_callsite(), e.span.source_callsite()));
        }
        intravisit::walk_expr(self, e)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Drop of a field need not end the parent binding. Certify an
    // end only by following the actual normal epilogue to StorageDead
    // (or the return of a parameter), without a new value in between.
    fn scope_after_drop(&self, local:Local, at:Location)->Option<Location>{
        let TerminatorKind::Drop{place,target,replace:false,..}=self.term(at)? else{return None};
        if place.local!=local || self.mir[at.block].is_cleanup{return None}
        let mut q=target.start_location();
        let mut seen=BTreeSet::new();
        while seen.insert(q){
            if let Some(s)=self.mir[q.block].statements.get(q.statement_index){
                match &s.kind {
                    StatementKind::StorageDead(l) if *l==local=>return Some(q),
                    StatementKind::StorageLive(l) if *l==local=>return None,
                    StatementKind::Assign(pair) if pair.0.local==local=>return None,
                    _=>q=q.successor_within_block(),
                }
            }else{
                match self.term(q)?{
                    TerminatorKind::Return if self.mir.args_iter().any(|l|l==local)=>return Some(q),
                    TerminatorKind::Drop{target,replace:false,..}|TerminatorKind::Goto{target}=>q=target.start_location(),
                    _=>return None,
                }
            }
        }
        None
    }

    // A brace on StorageDead is a lexical end. For an early exit,
    // recover the source expression on *each* incoming normal path.
    // A return can merge several preceding arms or question marks.
    // A successful assignment to the function result is essential:
    // an operation inside a return operand may itself have exited.
    fn retiring_sites(&self,at:Location,extents:&Extents,rows:&marks::Rows)
        ->Option<Vec<(usize,bool,Location)>>{
        if extents.exits.is_empty(){return None}
        let mut seen=BTreeSet::new();
        let mut origins=BTreeSet::new();
        let mut work=vec![at];
        while let Some(q)=work.pop(){
            if !seen.insert(q){continue}
            if q==START_BLOCK.start_location(){return None}
            for &p in self.prev.get(&q)?{
                if !self.real_edge(p,q) || !self.reachable.contains(&p) || self.mir[p.block].is_cleanup{continue}
                let span=self.mir.source_info(p).span;
                let residual=match self.term(p){
                    Some(TerminatorKind::Call{func,destination,target:Some(bb),..})
                        if destination.as_local()==Some(RETURN_PLACE) && bb.start_location()==q=>
                        span.is_desugaring(rustc_span::DesugaringKind::QuestionMark) &&
                        self.tcx.is_lang_item(func.const_fn_def()?.0,hir::LangItem::TryTraitFromResidual),
                    Some(TerminatorKind::Goto{..}|TerminatorKind::Drop{replace:false,..}|
                        TerminatorKind::FalseEdge{..}|TerminatorKind::FalseUnwind{..})=>{
                        work.push(p);continue
                    }
                    Some(_)=>return None,
                    None=>match &self.mir[p.block].statements[p.statement_index].kind{
                        StatementKind::StorageDead(_)|StatementKind::Nop=>{work.push(p);continue}
                        StatementKind::Assign(a) if a.0.as_local()==Some(RETURN_PLACE)=>false,
                        _=>return None,
                    }
                };
                let callsite=span.source_callsite();
                if callsite.is_dummy(){return None}
                let &(source,question)=extents.exits.iter()
                    .filter(|(s,is_q)|*is_q==residual && s.contains(callsite))
                    .min_by_key(|(s,_)|s.hi()-s.lo())?;
                let row=if question{self.tcx.end_row_of(source).0}else{self.tcx.row_of(source).0};
                origins.insert((rows.get(&row)?.0,question,p));
            }
        }
        (!origins.is_empty()).then(||origins.into_iter().collect())
    }

    pub(super) fn source_intervals(
        &self,
        facts: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        extra: &marks::Extra<'_>,
    ) {
        let rows=extra.rows;
        let Some(id) = self.mir.source.def_id().as_local() else {
            return;
        };
        let mut extents = Extents::default();
        extents.visit_body(self.tcx.hir_body_owned_by(id));
        let row = |s: Span| rows.get(&self.tcx.row_of(s).0).map(|x| x.0);
        let last = |s: Span| rows.get(&self.tcx.end_row_of(s).0).map(|x| x.0);
        let mut pending = BTreeMap::new();
        let mut ready = BTreeMap::new();
        for (l, d) in self.mir.local_decls.iter_enumerated() {
            if !d.is_user_variable() || d.source_info.span.from_expansion() {
                continue;
            }
            if let Some((_, s)) = extents
                .bindings
                .iter()
                .find(|(pat, _)| pat.contains(d.source_info.span))
            {
                let (Some(lo), Some(hi)) = (row(*s), last(*s)) else {
                    continue;
                };
                ready.insert(l,hi);
                // A projected lane may begin even before a single-line
                // let, e.g. when rustc dates a later borrow at a dummy
                // span. The root has the same lexical boundary.
                pending.insert(l, (lo, hi));
            }
        }
        facts.retain_mut(|p| {
            // Some results have their own existing occurrence slot,
            // whose SVG is serialized after this pass. Its reserved
            // row obeys the same source binding boundary.
            if let Some(dest) = p.fact.receipt() {
                let line=nodes.get(p.node).and_then(|n|n.attribute("data-rv-line")?.parse().ok())
                    .or_else(||extra.source_line(p.node,p.domain.body.def_index()));
                if let (Some(&(lo,hi)),Some(line))=(pending.get(&dest.id.local),line) {
                    if (lo..hi).contains(&line) {
                        p.execution.pending_let=Some(hi);
                        p.evidence.push_str(&format!("; HIR let L{lo}–{hi}, value before binding at L{line}"));
                    }
                }
            }
            if let (Fact::StorageEnd{parameter:false,..}|Fact::NoPayload{..}|
                Fact::Drop{scope_resource:Some(_),..},MarkWitness::Point(Cut::At(at)))=(&p.fact,&p.domain.witness){
                if let Some(mut sites)=self.retiring_sites(*at,&extents,rows){
                    // A tail can serve multiple returns. A proof of
                    // one incoming departure cannot cite another.
                    if let Fact::Drop{exit:Some((block,index)),..}=&p.fact {
                        sites.retain(|&(_,_,q)| q.block.as_u32()==*block && q.statement_index as u32==*index);
                    }
                    if !sites.is_empty() {
                        p.evidence.push_str(&format!("; early return writes before {at:?}: {sites:?}"));
                        let row=nodes.get(p.node).and_then(|n|n.attribute("data-rv-line")?.parse::<usize>().ok())
                            .or_else(||extra.source_line(p.node,p.domain.body.def_index()));
                        p.execution.on_exit_row=sites.iter().all(|s|Some(s.0)==row);
                        p.execution.early_exits=sites;
                    }
                }
            }
            let Some(node) = nodes.get(p.node) else {
                return true;
            };
            let Some(line) = node
                .attribute("data-rv-line")
                .and_then(|x| x.parse::<usize>().ok())
            else {
                return true;
            };
            match &mut p.fact {
                Fact::Access {
                    place, access, gap, holder, ..
                } => {
                    // A loan can enter the origin of a binding before
                    // that binding is in scope, e.g. a loop break value
                    // or a closure with a multiline body. Also rule out
                    // any visible move between the MIR entry and the gap.
                    let end = node.attribute("data-rv-line-end")
                        .and_then(|x|x.parse().ok()).unwrap_or(line);
                    let no_move = |h: Local| {
                        !self.uses.operands.iter().any(|(&at, ops)| {
                            ops.iter().any(|(id, moved)| {
                                *moved && id.as_ref().is_some_and(|id| id.local == h)
                            }) && last(self.mir.source_info(at).span.source_callsite())
                                .is_some_and(|r| (line..end).contains(&r))
                        })
                    };
                    p.execution.carriers.retain(|(name, _)| {
                        let h = name.id.local;
                        ready.get(&h).is_some_and(|&defined| defined <= line) && no_move(h)
                    });
                    // A direct destination of &x can itself be the result
                    // slot of an unfinished loop expression. It is subject
                    // to the same visibility rule as a later carrier.
                    if matches!(access, Access::SharedLoan | Access::ExclusiveLoan)
                        && holder.as_ref().is_some_and(|name| {
                            let h = name.id.local;
                            ready.get(&h).is_some_and(|&defined| defined > line) || !no_move(h)
                        })
                    {
                        *holder = None;
                    }
                    // The environment borrow is in the enclosing MIR.
                    // Inside the closure the same spelling names the
                    // capture. Only its own aggregate can justify this.
                    if let Some((k, _)) = p.execution.capture_loan {
                        let (&at, _) = self.bwf.borrow_set.location_map().get_index(k).unwrap();
                        let span = self.mir.source_info(at).span.source_callsite();
                        if matches!((row(span), last(span)), (Some(a),Some(b)) if a <= line && line < b) {
                            p.evidence.push_str(&format!("; closure capture bw{k} at {at:?}, inside environment source span"));
                        } else {
                            p.execution.capture_loan = None;
                        }
                    }
                    // A point on a switch is before either arm. The next
                    // source gap can be inside an arm that ends the borrow.
                    if let (Access::Constraint{guarded:false,..},MarkWitness::Point(Cut::Before(at))) =
                        (&*access,&p.domain.witness) {
                        let block = &self.mir[at.block];
                        p.execution.test_borrow=at.statement_index==block.statements.len()
                            && matches!(block.terminator().kind,TerminatorKind::SwitchInt{..})
                            && row(self.mir.source_info(*at).span.source_callsite())==Some(line);
                    }
                    let Some(&(lo, hi)) = pending.get(&place.id.local) else {
                        return true;
                    };
                    if matches!(
                        access,
                        Access::Initialized
                            | Access::Read
                            | Access::ReferenceSlot
                            | Access::SharedDuring
                            | Access::FieldOfReference { .. }
                    ) && line < hi
                    {
                        let Some(root) = self.named(Place::from(place.id.local)) else {
                            return false;
                        };
                        *gap = None;
                        *access = Access::BeforeBinding {
                            binding: root.name,
                            first: lo,
                            last: hi,
                        };
                        p.evidence.push_str(&format!(
                            "; HIR let L{lo}–{hi}, name unavailable at L{line}"
                        ));
                    }
                }
                Fact::Drop{place,..}=>{
                    if let MarkWitness::Point(Cut::At(at))=p.domain.witness{
                        p.execution.scope_end=self.scope_after_drop(place.id.local,at);
                    }
                }
                Fact::StorageEnd{..}=>{
                    if let MarkWitness::Point(Cut::At(at))=p.domain.witness{
                        p.execution.scope_end=Some(at);
                    }
                }
                Fact::Join { place, .. } => {
                    let MarkWitness::Point(Cut::Before(at)) = p.domain.witness else {
                        return false;
                    };
                    // The dot may also be an end-of-scope marker.
                    // Even a real earlier merge does not describe a name
                    // in the gap beyond the closing brace of its block.
                    let decl = self.mir.local_decls[place.id.local].source_info.span;
                    if let Some((_, binding)) =
                        extents.bindings.iter().find(|(pat, _)| pat.contains(decl))
                    {
                        if extents.blocks.iter().any(|&b| {
                            b.contains(*binding) && last(b).is_some_and(|end| end <= line)
                        }) {
                            return false;
                        }
                    }
                    // An inner if in tail position can be lowered
                    // directly into the *outer* merge. A proof about
                    // all of its predecessors doesn't apply inside
                    // an arm which some of them never entered.
                    let site = self.mir.source_info(at).span.source_callsite();
                    if row(site).is_some_and(|r|r>line) {
                        let owner=self.tcx.local_def_id_to_hir_id(id).owner;
                        let hir=&self.tcx.hir_owner_nodes(owner).nodes;
                        let legs=node.attribute("data-rv-mark")
                            .and_then(|m|m.split(';').find_map(|s|s.strip_prefix("g="))).unwrap_or("");
                        for key in legs.split('/') {
                            let Some((branch,index))=key.split_once('.') else{continue};
                            let (Ok(branch),Ok(index))=(branch.parse::<u32>(),index.parse::<usize>()) else{continue};
                            let Some(h)=hir.get(hir::ItemLocalId::from_u32(branch)) else{continue};
                            let hir::Node::Expr(e)=h.node else{continue};
                            let arm=match e.kind{
                                hir::ExprKind::If(_,yes,_) if index==0=>yes.span,
                                hir::ExprKind::If(_,_,Some(no)) if index==1=>no.span,
                                hir::ExprKind::Match(_,arms,hir::MatchSource::Normal) if index<arms.len()=>arms[index].body.span,
                                _=>continue,
                            };
                            if !arm.from_expansion() && arm.contains(site) && last(arm).is_some_and(|hi|hi>line)
                                && self.prev[&at].iter().any(|&q|{
                                    let span=self.mir.source_info(q).span.source_callsite();
                                    self.real_edge(q,at) && !span.is_dummy() &&
                                        e.span.contains(span) && !arm.overlaps(span)
                                }) {
                                return false
                            }
                        }
                    }
                    // The target of an early break is shared with the tail.
                    // Both paths arrive at the *end* of the expression. Its
                    // binding span or the whole expression can own the Goto.
                    if extents.labelled.iter().any(|&s| {
                        let (Some(lo), Some(hi)) = (row(s), last(s)) else {
                            return false;
                        };
                        lo <= line
                            && line < hi
                            && (row(site).is_some_and(|r| r <= lo || r == hi)
                                || self.prev[&at].iter().any(|&pred| {
                                    self.mir.source_info(pred).span.source_callsite() == s
                                }))
                    }) {
                        return false;
                    }
                    // A replacement is not a permission at the source gap.
                    // Follow the unique normal path, including Drop::target,
                    // to the first write covering this place. A write in a
                    // single predecessor cannot satisfy this test.
                    let mut z = at;
                    for _ in 0..self.next.len() {
                        if let Some((dest, _)) = self.assignment(z) {
                            if dest.local == place.id.local {
                                let span = self.mir.source_info(z).span.source_callsite();
                                p.execution.join_store = PlaceId::new(self.tcx, *dest)
                                    .contains(&place.id)
                                    && extents.assigns.iter().any(|&(lhs, whole)| {
                                        lhs.contains(span) && last(whole) == Some(line)
                                    });
                                break;
                            }
                        }
                        let Some(&next) = self.next.get(&z).and_then(|ns| {
                            ns.iter()
                                .find(|&&b| self.real_edge(z, b) && !self.mir[b.block].is_cleanup)
                        }) else {
                            break;
                        };
                        if !self.normal_step(z, next)
                            || next == at
                            || self.prev[&next]
                                .iter()
                                .any(|&x| x != z && self.real_edge(x, next))
                        {
                            break;
                        }
                        z = next;
                    }
                }
                _ => (),
            }
            true
        })
    }
}
