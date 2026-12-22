//! Relate a proved MIR observation to the visible source interval.
//! A binding can have a value in MIR well before the source let ends.
use super::*;
use crate::row_space::RowOf;
use rustc_hir::{
    self as hir,
    intravisit::{self, Visitor},
};
use rustc_span::Span;
mod exit_scope;
mod match_write;
mod temporary_join;

#[derive(Default)]
pub(super) struct Extents {
    bindings: Vec<(Span, Span)>,
    initialized: Vec<Span>,
    labelled: Vec<Span>,
    blocks: Vec<Span>,
    assigns: Vec<(Span, Span)>,
    match_writes: Vec<(Span, Span)>,
    exits: Vec<(Span,bool)>,
    pub(super) conjunctions: Vec<hir::HirId>,
    pub(super) chains: Vec<([Span;3],u32)>,
    pub(super) jumps: Vec<hir::HirId>,
}
impl Extents {
    pub(super) fn read(body: &hir::Body<'_>) -> Self {
        let mut result=Self::default();
        result.visit_body(body);
        result
    }
}
impl<'tcx> Visitor<'tcx> for Extents {
    fn visit_stmt(&mut self, s: &'tcx hir::Stmt<'tcx>) {
        if let hir::StmtKind::Let(l) = s.kind {
            if !s.span.from_expansion() {
                self.bindings.push((l.pat.span, s.span));
                if l.init.is_some() && !l.pat.span.from_expansion() {
                    self.initialized.push(l.pat.span);
                }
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
        if let hir::ExprKind::If(condition, ..)=e.kind {
            let condition=match condition.kind {
                hir::ExprKind::DropTemps(x)=>x,
                _=>condition,
            };
            if matches!(condition.kind,hir::ExprKind::Binary(op,..) if op.node==hir::BinOpKind::And) {
                self.conjunctions.push(e.hir_id);
            }
            if let hir::ExprKind::Binary(_,ab,c)=condition.kind {
                if let hir::ExprKind::Binary(_,a,b)=ab.kind {
                    if let (hir::ExprKind::Let(x),hir::ExprKind::Let(y))=(a.kind,b.kind) {
                        self.chains.push(([x.pat.span,y.pat.span,c.span],condition.hir_id.local_id.as_u32()));
                    }
                }
            }
        }
        if matches!(
            e.kind,
            hir::ExprKind::Block(_, Some(_)) | hir::ExprKind::Loop(..)
        ) {
            self.labelled.push(e.span.source_callsite());
        }
        match e.kind{
            hir::ExprKind::Continue(_) | hir::ExprKind::Break(..) if !e.span.from_expansion() =>
                self.jumps.push(e.hir_id),
            hir::ExprKind::Ret(_) if !e.span.from_expansion()=>self.exits.push((e.span,false)),
            hir::ExprKind::Match(_,_,hir::MatchSource::TryDesugar(_))=>
                self.exits.push((e.span.source_callsite(),true)),
            _=>{}
        }
        if let hir::ExprKind::Assign(lhs, value, _) = e.kind {
            if !e.span.from_expansion() && !lhs.span.from_expansion() && !value.span.from_expansion()
                && matches!(lhs.kind, hir::ExprKind::Path(_) | hir::ExprKind::Unary(hir::UnOp::Deref, _))
                && matches!(value.kind, hir::ExprKind::Match(_, _, hir::MatchSource::Normal)) {
                self.match_writes.push((lhs.span,value.span));
            }
            self.assigns
                .push((lhs.span.source_callsite(), e.span.source_callsite()));
        }
        intravisit::walk_expr(self, e)
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    /// Name an assignment only when its written expression contains
    /// this very borrow, carried into that binding by MIR. A let, a
    /// pattern and a call can all put a reference on the same row.
    pub(super) fn borrow_assignment(&self, p: &Proven) -> Option<(String, Vec<Location>)> {
        let Fact::Access {
            access:
                Access::CheckedLoan {
                    target,
                    pattern: false,
                    reserved: false,
                    ..
                },
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(issue)) = p.domain.witness else {
            return None;
        };
        let src = self.mir.source_info(issue).span;
        if src.is_dummy() || src.from_expansion() || !target.id.projection.is_empty() {
            return None;
        }
        let mut found = None;
        for &(lhs, whole) in &self.extents.assigns {
            if !whole.contains(src)
                || lhs.hi() > src.lo()
                || self.tcx.row_of(lhs) != self.tcx.row_of(src)
            {
                continue;
            }
            for (&local, defs) in &self.definitions {
                let decl = &self.mir.local_decls[local];
                if !decl.is_user_variable() || !decl.ty.is_ref() {
                    continue;
                }
                for &at in defs {
                    let span = self.mir.source_info(at).span;
                    if span.from_expansion() || !(span.source_equal(whole) || span.source_equal(lhs)) {
                        continue;
                    }
                    let Some((dest, _)) = self.assignment(at) else {
                        continue;
                    };
                    if dest.as_local() != Some(local) {
                        continue;
                    }
                    let mut path = vec![at];
                    let Some(source) = self.stored_borrow(at, &mut path) else {
                        continue;
                    };
                    if path.last() != Some(&issue) || source.id != target.id {
                        continue;
                    }
                    let name = self.names.get(&local)?.clone();
                    if found.replace((name, path)).is_some() {
                        return None;
                    }
                }
            }
        }
        found
    }

    // 'continue' can have no statement or span in MIR. Prove the
    // selected leg of the written if, its uninterrupted normal path
    // to StorageDead, and the backedge to this particular HIR loop.
    fn continue_path(&self, jump: hir::HirId, scope: Span, end: Location) -> Option<Location> {
        let mut child = jump;
        let mut branch = None;
        for (id, parent) in self.tcx.hir_parent_iter(jump) {
            match parent {
                hir::Node::Stmt(s)
                    if matches!(s.kind, hir::StmtKind::Semi(e) |
                    hir::StmtKind::Expr(e) if e.hir_id == child) => {}
                hir::Node::Block(b)
                    if b.expr
                        .map(|e| e.hir_id)
                        .or_else(|| b.stmts.last().map(|s| s.hir_id))
                        == Some(child) => {}
                hir::Node::Expr(e) => match e.kind {
                    hir::ExprKind::Block(b, None) if b.hir_id == child => {}
                    hir::ExprKind::If(test, yes, no) if !e.span.from_expansion() => {
                        let truth = yes.hir_id == child;
                        if !truth && !no.is_some_and(|n| n.hir_id == child) {
                            return None;
                        }
                        let condition = match test.kind {
                            hir::ExprKind::DropTemps(e) => e,
                            _ => test,
                        };
                        if condition.span.from_expansion() {
                            return None;
                        }
                        // A successful && or a failed || selects
                        // the right operand. Other outcomes need a
                        // union of edges, not just this last switch.
                        branch = Some((condition, truth));
                        break;
                    }
                    _ => return None,
                },
                _ => return None,
            }
            child = id;
        }
        let (condition, truth) = branch?;
        let (test, leg) = self.branch(end).or_else(|| {
            let cuts = self.entering_cuts(end.block)?;
            let &[edge] = cuts.as_slice() else {
                return None;
            };
            self.forces_test(edge.1.block, end.block).then_some(edge)
        })?;
        let TerminatorKind::SwitchInt { discr, targets } = self.term(test)? else {
            return None;
        };
        let mut selected = condition.span;
        if let hir::ExprKind::Binary(op, a, b) = condition.kind {
            if matches!((op.node, truth),
                (hir::BinOpKind::And, true) | (hir::BinOpKind::Or, false))
            {
                let (prior, next) = self.branch(test)?;
                let TerminatorKind::SwitchInt { discr, targets } = self.term(prior)? else {
                    return None;
                };
                if a.span.from_expansion() || b.span.from_expansion()
                    || !a.span.source_equal(self.mir.source_info(prior).span)
                    || !self.mir.local_decls[discr.place()?.as_local()?].ty.is_bool()
                    || targets.target_for_value(u128::from(truth)).start_location() != next
                    || targets.target_for_value(u128::from(!truth)) == next.block
                    || !self.real_edge(prior, next)
                    || !self.forces_test(next.block, test.block)
                {
                    return None;
                }
                selected = b.span;
            }
        }
        if !self.mir.source_info(test).span.source_equal(selected)
            || !self.mir.local_decls[discr.place()?.as_local()?]
                .ty
                .is_bool()
            || targets.target_for_value(u128::from(truth)).start_location() != leg
            || targets.target_for_value(u128::from(!truth)) == leg.block
            || !self.real_edge(test, leg)
            || !self.forces_test(leg.block, end.block)
        {
            return None;
        }
        let dom = self.mir.basic_blocks.dominators();
        let mut cursor = end;
        for _ in 0..=self.next.len() {
            if let Some(s) = self.mir[cursor.block]
                .statements
                .get(cursor.statement_index)
            {
                if !matches!(s.kind, StatementKind::StorageDead(_) | StatementKind::Nop) {
                    return None;
                }
                cursor = cursor.successor_within_block();
            } else {
                let target = match self.term(cursor)? {
                    TerminatorKind::Goto { target }
                    | TerminatorKind::Drop {
                        target,
                        replace: false,
                        ..
                    } => *target,
                    _ => return None,
                };
                let head = target.start_location();
                if !self.normal_step(cursor, head) {
                    return None;
                }
                if dom.dominates(target, cursor.block) {
                    let header = self.mir.source_info(head).span.source_callsite();
                    return (dom.dominates(target, test.block) && scope.source_equal(header))
                        .then_some(test);
                }
                cursor = head;
            }
        }
        None
    }

    fn jump_site(
        &self,
        jump: hir::HirId,
        local: Local,
        end: Location,
    ) -> Option<(Span, &'static str, Location)> {
        let hir::Node::Expr(e) = self.tcx.hir_node(jump) else {
            return None;
        };
        let (dest, value) = match e.kind {
            hir::ExprKind::Break(target, v) => (target, Some(v.map_or(e.span, |q| q.span))),
            hir::ExprKind::Continue(target) => (target, None),
            _ => return None,
        };
        let hir::Node::Expr(target) = self.tcx.hir_node(dest.target_id.ok()?) else {
            return None;
        };
        if !matches!(target.kind, hir::ExprKind::Loop(..)) {
            return None;
        }
        let scope = target.span.source_callsite();
        let binding = self.mir.local_decls[local].source_info.span;
        if !scope.contains(binding)
            || binding.hi() > e.span.lo()
            || !scope.contains(e.span)
            || !scope.contains(self.mir.source_info(end).span)
        {
            return None;
        }
        let origin = if let Some(value) = value {
            // A dot can identify just StorageDead. Unit-valued
            // breaks still assign () at the exact expression span.
            // Never match the assignment to an unrelated operand.
            if value.from_expansion() || value.is_empty() {
                return None;
            }
            let mut writes = self.reachable.iter().copied().filter(|&q| {
                !self.mir[q.block].is_cleanup
                    && self.mir.source_info(q).span.source_equal(value)
                    && self.assignment(q).is_some()
            });
            let start = writes.next()?;
            if writes.next().is_some() || self.run(start, end).is_none() {
                return None;
            }
            start
        } else {
            self.continue_path(jump, scope, end)?
        };
        Some((
            e.span,
            if value.is_some() { "break" } else { "continue" },
            origin,
        ))
    }

    fn unique_jump(&self, local: Local, end: Location) -> Option<(Span, &'static str, Location)> {
        let mut jumps = self.extents.jumps.iter().filter_map(|&jump| self.jump_site(jump, local, end));
        let site = jumps.next()?;
        jumps.next().is_none().then_some(site)
    }

    fn jump_end(
        &self,
        p: &mut Proven,
        nodes: &[roxmltree::Node<'_, '_>],
        extra: &marks::Extra<'_>,
    ) -> Option<()> {
        if self.extents.jumps.is_empty()
            || p.capture.is_some()
            || p.expansion.is_some()
            || p.both.is_some()
            || p.execution.break_values.is_some()
        {
            return None;
        }
        let MarkWitness::Point(Cut::At(at)) = p.domain.witness else {
            return None;
        };
        let (place, end) = match &p.fact {
            Fact::StorageEnd {
                place,
                parameter: false,
                ..
            } => (place, at),
            Fact::Drop {
                place,
                scope_resource: Some(_),
                temporary: false,
                ..
            }
            | Fact::NoPayload { place, .. } => (place, self.scope_after_drop(place.id.local, at)?),
            _ => return None,
        };
        if !place.id.projection.is_empty()
            || self.mir[end.block].is_cleanup
            || !matches!(self.mir[end.block].statements.get(end.statement_index)?.kind,
                StatementKind::StorageDead(l) if l == place.id.local)
        {
            return None;
        }
        let (span, kind, origin) = self.unique_jump(place.id.local, end)?;
        if p.departure.is_some_and(|q| q != origin) {
            return None;
        }
        let row = extra.rows.get(&self.tcx.row_of(span).0)?.0;
        let sites = extra
            .scope_sites
            .get(&(p.domain.body.def_index(), place.id.clone()));
        let mut found = BTreeSet::new();
        for &(i, site) in sites.into_iter().flatten() {
            if site.exit.is_some_and(|q| q != origin)
                || site.at != at
                    && (at != end || self.scope_after_drop(place.id.local, site.at) != Some(end))
            {
                continue;
            }
            let node = nodes.get(i)?;
            if node
                .attribute("data-rv-v2-local")
                .is_some_and(|s| s.parse::<u32>().ok() != Some(place.id.local.as_u32()))
            {
                continue;
            }
            if node.attribute("data-rv-leg").is_some_and(|s| !s.is_empty()) {
                continue;
            }
            if node.attribute("data-rv-line")?.parse::<usize>().ok()? == row {
                found.insert(i);
            }
        }
        if found.len() == 1 {
            let node = *found.first()?;
            if let Some(lexical) = nodes.get(p.node)
                .filter(|n| n.attribute("data-rv-kind") == Some("dot"))
                .and_then(|n| n.attribute("data-rv-line"))
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&l| l != row)
            {
                p.execution.jump_dot = Some((row, kind, lexical));
                for ((owner, child), sites) in &extra.scope_sites {
                    if *owner != p.domain.body.def_index() || child.projection.is_empty()
                        || !place.id.contains(child)
                    {
                        continue;
                    }
                    let mut hits = BTreeSet::new();
                    for &(i, site) in sites {
                        if site.at != at || site.exit.is_some_and(|q| q != origin) {
                            continue;
                        }
                        let n = nodes.get(i)?;
                        if n.attribute("data-rv-line")?.parse::<usize>().ok()? == row
                            && !n.attribute("data-rv-leg").is_some_and(|s| !s.is_empty())
                        {
                            hits.insert(i);
                        }
                    }
                    if hits.len() == 1 {
                        p.execution.jump_fields.push((child.clone(), *hits.first()?));
                    }
                }
            }
            p.placed(node);
            p.evidence
                .push_str(&format!("; jump at {origin:?}, scope dot {node}"));
        } else {
            // Never put one local's end on a different column's dot.
            // A folded terminal can have no mark of its own at all.
            let line = if let Some(node) = nodes.get(p.node) {
                if node.attribute("data-rv-kind") != Some("dot") {
                    return None;
                }
                node.attribute("data-rv-line")?.parse::<usize>().ok()?
            } else {
                extra.source_line(p.node, p.domain.body.def_index())?
            };
            if line != row {
                p.execution.jump = Some((row, kind));
                p.evidence
                    .push_str(&format!("; {kind} at {origin:?}, lexical dot, L{row}"));
            }
        }
        // Do not call a jump "the break at L..." if the same source
        // row has a second jump. The destination, unique jump write
        // and normal path to this local's StorageDead were proved above.
        if p.execution.jump.is_none() && p.execution.jump_dot.is_none()
            && matches!(p.fact(), Fact::Drop { temporary: false, scope_resource: Some(_), .. })
            && self.tcx.row_of(span) == self.tcx.end_row_of(span)
            && nodes.get(p.node).is_some_and(|n| n.attribute("data-rv-kind") == Some("dot")
                && n.attribute("data-rv-line").and_then(|s| s.parse().ok()) == Some(row))
            && self.extents.jumps.iter().filter(|&&id| {
                let site = self.tcx.hir_span(id).source_callsite();
                self.tcx.row_of(site) == self.tcx.row_of(span)
            }).count() == 1
        {
            p.execution.jump_here = Some((row, kind));
        }
        p.execution.jump_origin = Some(origin);
        Some(())
    }

    // Drop of a field need not end the parent binding. Certify an
    // end only by following the actual normal epilogue to StorageDead
    // (or the return of a parameter), without a new value in between.
    pub(super) fn scope_after_drop(&self, local:Local, at:Location)->Option<Location>{
        let TerminatorKind::Drop{place,target,replace:false,..}=self.term(at)? else{return None};
        if place.local!=local || self.mir[at.block].is_cleanup{return None}
        self.normal_scope_end(local, target.start_location())
    }

    fn normal_scope_end(&self, local: Local, mut q: Location) -> Option<Location> {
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

    // A call writes its destination on the normal successor only.
    // A question-mark residual is identified by rustc's lang item and
    // desugaring together, never by its displayed name.
    fn return_origin(&self, p: Location, q: Location) -> Option<(Span, bool)> {
        let span = self.mir.source_info(p).span;
        let residual = match self.term(p) {
            Some(TerminatorKind::Call { func, destination, target: Some(bb), .. })
                if destination.as_local() == Some(RETURN_PLACE) && bb.start_location() == q =>
                span.is_desugaring(rustc_span::DesugaringKind::QuestionMark)
                    && self.tcx.is_lang_item(func.const_fn_def()?.0, hir::LangItem::TryTraitFromResidual),
            None if p.successor_within_block() == q
                && self.assignment(p).is_some_and(|(dst, _)| dst.as_local() == Some(RETURN_PLACE)) => false,
            _ => return None,
        };
        let callsite = span.source_callsite();
        if callsite.is_dummy() { return None; }
        self.extents.exits.iter()
            .filter(|(s, is_q)| *is_q == residual && s.contains(callsite))
            .min_by_key(|(s, _)| s.hi() - s.lo())
            .copied()
    }

    // An early return may retire a local at the lexical brace. That
    // drop or storage end, or the jump behind the last of them, is not
    // an arrival at the statement after the arm. Require the completed return expression on *every*
    // incoming path, strictly above the interval. A residual, a
    // multi-line return still in progress or a shared tail fails closed.
    pub(super) fn returned_before_retirement(&self, at: Location, first: usize, rows: &marks::Rows) -> bool {
        (matches!(self.term(at), Some(TerminatorKind::Drop { replace: false, .. } | TerminatorKind::Goto { .. }))
            || self.mir[at.block].statements.get(at.statement_index)
                .is_some_and(|s| matches!(s.kind, StatementKind::StorageDead(_))))
            && self.retiring_sites(at, Some).is_some_and(|exits| {
                exits.into_iter().all(|(_, residual, origin)| {
                    !residual && self.term(origin).is_none()
                        && self.return_origin(origin, origin.successor_within_block()).is_some_and(|(span, _)| {
                            rows.get(&self.tcx.end_row_of(span).0).is_some_and(|&(end, _)| end < first)
                        })
                })
            })
    }

    // A brace on StorageDead is a lexical end. For an early exit,
    // recover the source expression on *each* incoming normal path.
    // A return can merge several preceding arms or question marks.
    // A successful assignment to the function result is essential:
    // an operation inside a return operand may itself have exited.
    pub(super) fn retiring_sites(&self,at:Location,project:impl Fn(usize)->Option<usize>)
        ->Option<Vec<(usize,bool,Location)>>{
        let extents=&self.extents;
        if extents.exits.is_empty(){return None}
        let mut seen=BTreeSet::new();
        let mut origins=BTreeSet::new();
        let mut work=vec![at];
        while let Some(q)=work.pop(){
            if !seen.insert(q){continue}
            if q==START_BLOCK.start_location(){return None}
            for &p in self.prev.get(&q)?{
                if !self.real_edge(p,q) || !self.reachable.contains(&p) || self.mir[p.block].is_cleanup{continue}
                match self.term(p){
                    Some(TerminatorKind::Goto{..}|TerminatorKind::Drop{replace:false,..}|
                        TerminatorKind::FalseEdge{..}|TerminatorKind::FalseUnwind{..})=>{
                        work.push(p);continue
                    }
                    None if matches!(self.mir[p.block].statements[p.statement_index].kind,
                        StatementKind::StorageDead(_)|StatementKind::Nop)=>{work.push(p);continue}
                    _=>{}
                }
                let (source, question) = self.return_origin(p, q)?;
                let row=if question{self.tcx.end_row_of(source).0}else{self.tcx.row_of(source).0};
                origins.insert((project(row)?,question,p));
            }
        }
        (!origins.is_empty()).then(||origins.into_iter().collect())
    }

    // An assignment to _0 may be the implicit unit result of a
    // whole block. Its first line cannot stand for an exit. Require
    // the same written exit used for the caption, within the
    // straight suffix that actually ends this slot. A break from
    // the tail loop can also write the function result directly.
    pub(super) fn retiring_row(&self,local:Local,at:Location)->Option<usize>{
        let span=self.mir.source_info(at).span;
        if span.is_dummy(){return None}
        if self.branch(at).is_some() {
            if let Some((jump,"break",op))=self.unique_jump(local,at) {
                let row=self.tcx.row_of(jump).0;
                if op.block==at.block && self.rows.contains_key(&row)
                    && self.assignment(op).is_some_and(|a| a.0.as_local()==Some(RETURN_PLACE)) {
                    return Some(row)
                }
            }
            if let Some(sites)=self.retiring_sites(at,Some) {
                if let &[(row,false,op)]=sites.as_slice() {
                    if op.block==at.block && self.rows.contains_key(&row) {
                        return Some(row)
                    }
                }
            }
        }
        Some(self.tcx.row_of(span.source_callsite()).0)
    }

    /// A restriction on an outer place does not forbid the closure
    /// from using its own capture. Require the precise borrow, its
    /// unique transfer into the closure and rustc's field mode.
    pub(super) fn captured_borrow(&self, k: usize, target: &Named) -> Option<(usize, LoanKind)> {
        let (&issue, data) = self.bwf.borrow_set.location_map().get_index(k)?;
        let kind = match data.kind() {
            // ClosureCapture can also store an &mut, including a
            // borrow of a projection through an existing reference.
            // Distinguish these cases by the upvar, not the spelling.
            BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture }
                if self.capture_slot(issue, &target.id, LoanKind::Mutable).is_some() =>
                    return Some((k, LoanKind::Mutable)),
            BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture } => LoanKind::Unique,
            BorrowKind::Mut { kind: MutBorrowKind::Default } => LoanKind::Mutable,
            _ => return None,
        };
        self.capture_slot(issue, &target.id, kind)?;
        Some((k, kind))
    }

    /// A point during evaluation can border the gap *after* the entire
    /// call. Certify the activation and the normal NLL end separately.
    /// The route to the activation may split inside the arguments.
    fn completed_method(
        &self,
        k: usize,
        point: &MarkWitness,
        target: &Named,
    ) -> Option<CompletedMethod> {
        let (&issue, data) = self.bwf.borrow_set.location_map().get_index(k)?;
        let TwoPhaseActivation::ActivatedAt(call) = data.activation_location() else {
            return None;
        };
        if !matches!(point, MarkWitness::Point(Cut::At(x)) if *x == issue)
            && !matches!(point, MarkWitness::Point(Cut::Before(x)) if *x == call) {
            return None;
        }
        let loan = self.kind(k)?;
        let TerminatorKind::Call { func, args, target: Some(block), .. } = self.term(call)? else {
            return None;
        };
        let (id, _) = func.const_fn_def()?;
        let normal = block.start_location();
        let receiver = data.assigned_place();
        let temp = receiver.as_local()?;
        if loan.source.id != target.id || loan.kind != LoanKind::Mutable
            || !self.tcx.opt_associated_item(id)?.is_method() || self.invocation(call, func)
            || self.mir.source_info(call).span.from_expansion()
            || self.mir.source_info(issue).span.from_expansion()
            || self.mir.local_decls[temp].is_user_variable() || self.exposed.contains(&temp)
            || self.definitions.get(&temp)?.as_slice() != [issue]
            || !matches!(args.first()?.node, Operand::Move(p) if p == receiver)
            || !self.real_edge(call, normal) || !self.ends(issue, &loan, call, normal) {
            return None;
        }
        Some(CompletedMethod { method: self.tcx.opt_item_name(id)?.to_string(), call, normal })
    }

    // Source binding and painted availability share exactly the same
    // lexical boundary, including when the initializer returns early.
    pub(super) fn binding_interval(&self, local: Local) -> Option<(Span, bool)> {
        let d = &self.mir.local_decls[local];
        let span = d.source_info.span;
        if !d.is_user_variable() || span.from_expansion() {
            return None;
        }
        let &(_, stmt) = self.extents.bindings.iter().find(|(pat, _)| pat.contains(span))?;
        Some((stmt, self.extents.initialized.iter().any(|pat| pat.contains(span))))
    }

    pub(super) fn source_intervals(
        &self,
        facts: &mut Vec<Proven>,
        nodes: &[roxmltree::Node<'_, '_>],
        extra: &mut marks::Extra<'_>,
    ) {
        let rows=extra.rows;
        let Some(id) = self.mir.source.def_id().as_local() else {
            return;
        };
        let extents = &self.extents;
        let row = |s: Span| rows.get(&self.tcx.row_of(s).0).map(|x| x.0);
        let last = |s: Span| rows.get(&self.tcx.end_row_of(s).0).map(|x| x.0);
        let mut pending = BTreeMap::new();
        let mut ready = BTreeMap::new();
        for (l, d) in self.mir.local_decls.iter_enumerated() {
            if let Some((s, initialized)) = self.binding_interval(l) {
                let (Some(lo), Some(hi)) = (row(s), last(s)) else {
                    continue;
                };
                ready.insert(l,hi);
                // A projected lane may begin even before a single-line
                // let, e.g. when rustc dates a later borrow at a dummy
                // span. The root has the same lexical boundary.
                pending.insert(l, (lo, hi));
                if lo < hi && initialized {
                    extra.alternatives.initializer(
                        (id.local_def_index.as_u32(), l),
                        (lo, hi),
                        self.tcx.end_row_of(s).0,
                        matches!(d.ty.kind(), ty::Closure(..)),
                    );
                }
            }
        }
        facts.retain_mut(|p| {
            self.jump_end(p, nodes, extra);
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
                if let Some(mut sites)=self.retiring_sites(*at,|row|rows.get(&row).map(|p|p.0)){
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
                        // Collapse the two headings only for a single
                        // return through this very Try::branch expression.
                        if let (Some(Cue::Question { call, success: false, .. }),
                                &[(_, true, ret)]) = (&p.cue, sites.as_slice()) {
                            p.execution.question_exit = self.mir.source_info(*call).span
                                .source_callsite().source_equal(self.mir.source_info(ret).span.source_callsite());
                        }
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
                Fact::ReferenceType { place } => {
                    // This is a type fact for the destination of a let.
                    // Until its initializer completes the name cannot
                    // denote this binding, even on an arm that stored it.
                    let l = place.id.local;
                    let Some(&(first, last)) = pending.get(&l) else { return true };
                    let end = node.attribute("data-rv-line-end")
                        .and_then(|x|x.parse().ok()).unwrap_or(line);
                    let decl = &self.mir.local_decls[l];
                    if (first..last).contains(&line) && (line..=last).contains(&end)
                        && place.id.projection.is_empty()
                        && self.named(Place::from(l)).as_ref() == Some(place)
                        && extents.initialized.iter().any(|s|s.contains(decl.source_info.span))
                    {
                        if let ty::Ref(_, inner, mutability) = decl.ty.kind() {
                            if !mutability.is_mut() {
                                let str_slice = matches!(inner.kind(), ty::Str);
                                p.execution.pending_reference =
                                    Some(Box::new(PendingReference { first, last, str_slice }));
                                p.evidence.push_str(&format!(
                                    "; HIR let L{first}–{last}, binding unavailable across L{line}–{end}"
                                ));
                            }
                        }
                    }
                }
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
                    if let Access::Contact {
                        loan, target, mutable: true, reserved: false, pattern: false, ..
                    } = &*access {
                        p.execution.capture_loan = self.captured_borrow(*loan, target);
                    }
                    if let Some((k, _)) = p.execution.capture_loan {
                        let (&at, _) = self.bwf.borrow_set.location_map().get_index(k).unwrap();
                        let span = self.mir.source_info(at).span.source_callsite();
                        if matches!((row(span), last(span)), (Some(a),Some(b)) if a < end && line < b) {
                            p.evidence.push_str(&format!("; closure capture bw{k} at {at:?}, overlaps environment source span"));
                        } else {
                            p.execution.capture_loan = None;
                        }
                    }
                    if let Access::Contact { loan, target, mutable: true, via: None,
                        pattern: false, line: from, .. } = &*access
                    {
                        let completed = self.completed_method(*loan, &p.domain.witness, target);
                        if let Some(done) = completed.filter(|done| {
                            let call = self.mir.source_info(done.call).span;
                            line < end && *from <= line && row(call) == Some(*from) && last(call) == Some(line)
                        }) {
                            p.evidence.push_str(&format!("; bw{loan} ends on {:?} -> {:?}, before the gap", done.call, done.normal));
                            p.execution.completed_method = Some(done);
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
                        p.execution.crosses_binding = lo <= line && hi < end
                            && place.id.projection.is_empty()
                            && matches!(self.mir.local_decls[place.id.local].ty.kind(), ty::Closure(..))
                            && extents.initialized.iter().any(|pat| {
                                pat.contains(self.mir.local_decls[place.id.local].source_info.span)
                            });
                        // A pending let can introduce a name for the first time.
                        // Reuse the header's checks on compiler scopes and identities.
                        if let Some((prior, _, _)) = self.header_shadow(place.id.local) {
                            p.execution.shadows_binding = true;
                            p.evidence.push_str(&format!("; new binding shadows {:?}",prior.id));
                        }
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
