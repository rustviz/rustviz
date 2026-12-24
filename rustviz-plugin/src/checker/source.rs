//! Source coordinates for a checked body. Match by span and control edge.
//! A line number alone identifies neither a binding nor a branch.
use super::*;
use rustc_hir::{self as hir, ExprKind as E, MatchSource, PatKind, intravisit::{self,Visitor}};
use rustc_span::DesugaringKind;
use rustviz_words::Case;
mod boundaries;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Written { User, Macro, For, Try, Await, Compiler }
impl Written {
    pub fn at(span: Span) -> Self {
        match span.desugaring_kind() {
            Some(DesugaringKind::ForLoop) => Self::For,
            Some(DesugaringKind::QuestionMark | DesugaringKind::TryBlock | DesugaringKind::YeetExpr) => Self::Try,
            Some(DesugaringKind::Await | DesugaringKind::Async) => Self::Await,
            _ if expansion(span).is_some() => Self::Macro,
            _ if span.from_expansion() || span.is_dummy() => Self::Compiler,
            _ => Self::User,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Jump { Break, Continue, Return, Residual }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Position { Code, ScopeEnd, Meet, Silent }

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Site {
    pub row: usize,
    pub position: Position,
    pub generated: Written,
    pub loop_end: usize,
    pub jump: Option<Jump>,
    /// A local exit leaves only the scopes nested in this target.
    /// Function exits have no enclosing limit within this body.
    #[serde(skip)] pub target:Option<Span>,
    /// From the enclosing arms to the innermost one.
    pub arms: Vec<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Arm {
    #[serde(skip)] pub span: Span,
    #[serde(skip)] decision: Span,
    pub row: usize,
    pub group: usize,
    pub first: usize,
    pub last: usize,
    pub condition: Case,
    pub ambiguous: BTreeSet<usize>,
}
#[derive(Clone, Debug)]
pub(crate) struct Binding {
    pub id: hir::HirId,
    pub span: Span,
    pub let_end: usize,
    pub uninitialized: bool,
    pub name: String,
}

pub(crate) struct BodySource {
    pub span: Span,
    pub first: usize,
    pub last: usize,
    pub closure: bool,
    pub coroutine: bool,
    pub owner: Option<LocalDefId>,
    pub bindings: BTreeMap<Slot,Binding>,
    pub sites: Vec<Site>,
    /// Lexical positions between statements, including a block's
    /// final expression. There need not be a unique MIR destination.
    pub gaps: BTreeSet<usize>,
    pub insertions: BTreeMap<usize,Point>,
    /// Statement boundaries, including consecutive statements on one line.
    pub boundaries: BTreeSet<Point>,
    pub arms: Vec<Arm>,
    pub edges: Vec<Vec<usize>>,
    pub tails: Vec<(Point,Point)>,
}

impl BodySource {
    /// A whole condition is quoted only when the row doesn't identify
    /// the way by its position. The arms themselves stay on every mark.
    pub fn case(&self, arms: &[usize], row: usize) -> Option<Case> {
        arms.iter().rev().map(|&i| &self.arms[i])
            .find(|a| a.ambiguous.contains(&row)).map(|a| a.condition.clone())
    }

    /// A transition can have a place of its own even when the first
    /// instruction at its destination has no mark. An unwritten arm
    /// has only the decision itself as a place to show its events.
    pub fn entrance(&self,g:&Graph,way:Way) -> usize {
        let Edge {from,to,..}=g.edges[way];
        let test=&self.sites[from];
        let target=&self.sites[to];
        let arm=self.edges[way].iter().rev().find(|id|!test.arms.contains(id));
        let Some(&id)=arm else {return test.row};
        let a=&self.arms[id];
        if a.span.is_empty() || !(a.first..=a.last).contains(&target.row) {
            a.row
        } else {target.row}
    }
}

struct Surface<'tcx> {
    tcx: TyCtxt<'tcx>,
    bindings: Vec<Binding>,
    gaps: Vec<boundaries::Gap>,
    arms: Vec<Arm>,
    jumps: Vec<(Span,Jump,Option<Span>)>,
    loops: Vec<Span>,
    /// Which arm is established by each outcome of a *leaf* test.
    /// Negation may be lowered by exchanging destinations, and a
    /// short-circuit operand sometimes establishes no arm yet.
    tests: Vec<(Span,[Option<usize>;2])>,
    let_end: usize,
    uninitialized: bool,
}

fn size(span: Span) -> u32 { span.hi().0.saturating_sub(span.lo().0) }
fn contains(outer: Span, inner: Span) -> bool {
    !inner.is_dummy() && outer.lo() <= inner.lo() && inner.hi() <= outer.hi()
}

impl Surface<'_> {
    fn start(&self, s: Span) -> usize { self.tcx.row_of(s.source_callsite()).0 }
    fn end(&self, s: Span) -> usize { self.tcx.row_of(s.source_callsite().shrink_to_hi()).0 }
    fn code(&self, s: Span) -> String {
        self.tcx.sess.source_map().span_to_snippet(s.source_callsite()).unwrap_or_default().trim().to_owned()
    }
    fn boolean(&mut self, test: &hir::Expr<'_>, out: [Option<usize>;2]) {
        let test=test.peel_drop_temps();
        match test.kind {
            E::Unary(hir::UnOp::Not,a) => self.boolean(a,[out[1],out[0]]),
            E::Binary(op,a,b) if matches!(op.node,hir::BinOpKind::And|hir::BinOpKind::Or) => {
                let mut left=out;
                left[usize::from(op.node==hir::BinOpKind::And)]=None;
                self.boolean(a,left);
                self.boolean(b,out);
            }
            E::Let(_) => {}
            _ => self.tests.push((test.span.source_callsite(),out)),
        }
    }
    fn alternatives(&mut self, decision: Span, options: Vec<(Span,Case)>) {
        let row = self.start(decision);
        let group = self.arms.len();
        let ranges: Vec<_> = options.iter().map(|(s,_)| self.start(*s)..=self.end(*s)).collect();
        let synthetic:Vec<_>=options.iter().map(|(s,_)|s.is_empty()).collect();
        for (i,(span,condition)) in options.into_iter().enumerate() {
            let mut ambiguous = BTreeSet::new();
            ambiguous.insert(row);
            for (j,r) in ranges.iter().enumerate() {
                if i != j && !span.is_empty() && !synthetic[j] {
                    let lo = *r.start().max(ranges[i].start());
                    let hi = *r.end().min(ranges[i].end());
                    ambiguous.extend(lo..=hi);
                }
            }
            if matches!(condition,Case::LastPass | Case::EachPass) {
                ambiguous.retain(|&r| r == row);
            }
            self.arms.push(Arm { group, span: span.source_callsite(), decision: decision.source_callsite(), row,
                condition, first: *ranges[i].start(), last: *ranges[i].end(), ambiguous });
        }
    }
}

impl<'tcx> Visitor<'tcx> for Surface<'tcx> {
    fn visit_block(&mut self, b:&'tcx hir::Block<'tcx>) {
        self.block(b);
        intravisit::walk_block(self,b);
    }
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        let end = self.let_end;
        let prev = self.uninitialized;
        // The successful arm of a refutable binding is the pattern
        // store. It has no block of its own. Its other arm diverges,
        // so the next statement is reached only through this store.
        if let (Some(other), Some(init)) = (l.els.filter(|_|expansion(l.span).is_none()), l.init) {
            let decision = l.span.with_hi(init.span.hi());
            self.alternatives(decision, vec![
                (other.span, Case::Arm("else".into())),
                (l.pat.span, Case::Arm(self.code(l.pat.span))),
            ]);
        }
        self.uninitialized = l.init.is_none();
        self.let_end = self.end(l.span);
        intravisit::walk_local(self,l);
        self.let_end = end;
        self.uninitialized = prev;
    }
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
        if let PatKind::Binding(_,id,ident,_) = p.kind {
            self.bindings.push(Binding { id, name: ident.name.to_string(), span: ident.span,
                uninitialized:self.uninitialized,let_end: self.let_end.max(self.start(ident.span)) });
        }
        intravisit::walk_pat(self,p);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        match e.kind {
            // The span of a test supplied by an expansion quotes the
            // entire invocation. That is not a condition the user
            // wrote. Still visit expressions passed to the expansion.
            E::If(test, yes, no) if expansion(e.span).is_none() => {
                let test = test.peel_drop_temps();
                let code = self.code(test.span);
                let mut options = vec![(yes.span, Case::When { test: code.clone(),yes:true })];
                // The implicit `else { break }` of a while has the
                // *whole loop* as its span. It contains no user code.
                let other = no.map(|n| n.span.source_callsite()).filter(|&s|
                    !contains(s,test.span.source_callsite()) && !contains(s,yes.span.source_callsite()))
                    .unwrap_or_else(|| yes.span.shrink_to_hi());
                options.push((other, Case::When { test: code,yes:false }));
                let id=self.arms.len();
                self.alternatives(test.span,options);
                self.boolean(test,[Some(id+1),Some(id)]);
            }
            E::Binary(op, a, b) if matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or)
                && expansion(e.span).is_none() => {
                let test = self.code(a.span);
                let yes=op.node==hir::BinOpKind::And;
                let id=self.arms.len();
                self.alternatives(a.span,vec![(b.span,Case::When { test,yes })]);
                let mut choices=[None,None];
                choices[usize::from(yes)]=Some(id);
                self.boolean(a,choices);
            }
            E::Match(test, arms, MatchSource::Normal | MatchSource::Postfix) if expansion(e.span).is_none() => {
                let options = arms.iter().filter_map(|a| {
                    let span = a.guard.map_or(a.pat.span, |g| a.pat.span.to(g.span));
                    let name = self.code(span);
                    (!name.is_empty()).then_some((a.span, Case::Arm(name)))
                }).collect();
                self.alternatives(test.span,options);
            }
            E::Match(test, arms, MatchSource::TryDesugar(_)) if arms.len() == 2 => {
                self.alternatives(test.span,vec![(arms[0].span,Case::Early),(arms[1].span,Case::Success)]);
            }
            E::Match(test, arms, MatchSource::ForLoopDesugar) if arms.len() == 2 => {
                self.alternatives(test.span,vec![(arms[0].span,Case::LastPass),(arms[1].span,Case::EachPass)]);
            }
            E::Loop(..) => self.loops.push(e.span.source_callsite()),
            E::Ret(..) => self.jumps.push((e.span.source_callsite(),
                if Written::at(e.span) == Written::Try { Jump::Residual } else { Jump::Return },None)),
            E::Break(dest,_) | E::Continue(dest) if !e.span.from_expansion() => {
                let jump=if matches!(e.kind,E::Break(..)) {Jump::Break} else {Jump::Continue};
                if let Ok(id)=dest.target_id {
                    self.jumps.push((e.span,jump,Some(self.tcx.hir_span(id).source_callsite())));
                }
            }
            _ => {}
        }
        intravisit::walk_expr(self,e)
    }
}

impl Surface<'_> {
    fn site(&self, g: &Graph, steps: &[Step], n: Point) -> Site {
        let q = &g.nodes[n];
        let at = q.span.source_callsite();
        let a = &steps[n];
        let scopes = a.uses.iter().any(|u| u.op == Operation::Close);
        let position = if scopes || matches!(a.form,Form::Return | Form::Destroy) {
            Position::ScopeEnd
        } else if a.form == Form::Check || (a.form == Form::Other &&
                  a.uses.iter().all(|u| u.op == Operation::Begin)) {
            if q.before.len() > 1 { Position::Meet } else { Position::Silent }
        } else { Position::Code };
        let mut arms: Vec<_> = self.arms.iter().enumerate().filter(|(_,a)|
            position == Position::Code && size(a.span)>0 && size(at)>0 && contains(a.span,at) && !matches!(a.condition, Case::Success | Case::Early | Case::LastPass | Case::EachPass)
        ).map(|(id,_)| id).collect();
        arms.sort_by_key(|&i| std::cmp::Reverse(size(self.arms[i].span)));
        let loop_end = self.loops.iter().filter(|&&s| contains(s,at)).min_by_key(|&&s| size(s))
            .map_or(0,|&s| self.end(s));
        let exit = self.jumps.iter().filter(|&&(s,kind,_)| kind != Jump::Residual && contains(s,at) &&
            q.after.iter().any(|&e| {
                let dest = g.edges[e].to;
                !contains(s,g.nodes[dest].span.source_callsite()) || g.edges[e].again
            })).min_by_key(|&&(s,_,_)| size(s));
        let jump=exit.map(|a|a.1);
        let target=exit.and_then(|a|a.2);
        Site { row: q.row, position: if jump.is_some() { Position::Code } else { position },
               generated: Written::at(q.span), loop_end, jump, target, arms }
    }

    /// The arms made by rustc for a try, a loop or an await can have
    /// identical spans. Ask for the enum discriminant tested by SwitchInt.
    fn edge_arm<'tcx>(&self, tcx: TyCtxt<'tcx>, b: &Body<'tcx>, g: &Graph, edge: Edge) -> Option<usize> {
        let block = &b[g.at(edge.from).block];
        let mir::TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else { return None };
        let to = g.at(edge.to).block;
        let at = g.nodes[edge.from].span.source_callsite();
        let into = g.nodes[edge.to].span.source_callsite();
        if into.is_empty() && !into.is_dummy() {
            if let Some((id,_))=self.arms.iter().enumerate().find(|(_,arm)|
                arm.span.is_empty() && arm.span.lo()==into.lo() && contains(arm.decision,at)) {
                return Some(id)
            }
        }
        let select = |f: &dyn Fn(&Case)->bool| {
            self.arms.iter().enumerate().filter(|(_,a)| f(&a.condition) &&
                (contains(a.decision,at) || contains(at,a.decision)))
                .min_by_key(|(_,a)| size(a.decision).abs_diff(size(at))).map(|(i,_)|i)
        };
        if discr.ty(b,tcx).is_bool() {
            let yes = targets.target_for_value(1) == to;
            if targets.target_for_value(0)==targets.target_for_value(1) { return None; }
            return self.tests.iter().filter_map(|&(span,out)| {
                if !contains(span,at) && !contains(at,span) { return None; }
                Some((size(span).abs_diff(size(at)),out[usize::from(yes)]?))
            }).min_by_key(|&(d,_)|d).map(|(_,i)|i);
        }
        let read = discr.place()?;
        let what = block.statements.iter().rev().find_map(|s| {
            let mir::StatementKind::Assign(a) = &s.kind else { return None };
            if a.0 != read { return None; }
            match a.1 { mir::Rvalue::Discriminant(p) => Some(p), _ => None }
        })?;
        let ty::Adt(adt,_) = *what.ty(b,tcx).ty.kind() else { return None };
        if !adt.is_enum() { return None; }
        let mut cases = adt.discriminants(tcx).filter(|(_,d)| targets.target_for_value(d.val)==to);
        let (i,_) = cases.next()?;
        if cases.next().is_some() { return None; }
        let name = adt.variant(i).name;
        select(&|case| matches!((name.as_str(),case), ("Break", Case::Early) | ("Continue", Case::Success) |
            ("Some", Case::EachPass) | ("None", Case::LastPass)))
    }

    fn find_binding(&self, v: &Variable, b: &Body<'_>) -> Option<Binding> {
        let decl = &b.local_decls[v.key.local];
        let mut spans = vec![v.span];
        if let mir::LocalInfo::User(mir::BindingForm::Var(form)) = decl.local_info() {
            spans.extend(form.introductions.iter().map(|i| i.span));
            spans.push(form.pat_span);
        }
        self.bindings.iter().filter(|x| x.name == v.label &&
            spans.iter().any(|&s| contains(s,x.span))).min_by_key(|x| x.span.lo().0.abs_diff(v.span.lo().0)).cloned()
    }
}

pub(super) fn read<'tcx>(tcx: TyCtxt<'tcx>, d: LocalDefId, b: &Body<'tcx>,
                          g: &Graph, vars: &[Variable], steps: &[Step]) -> BodySource {
    let mut syntax = Surface { tcx, gaps:vec![], arms: vec![], jumps: vec![], loops: vec![], tests:vec![], bindings: vec![], let_end: 0, uninitialized:false };
    let body = tcx.hir_body_owned_by(d);
    syntax.visit_body(body);
    let closure = tcx.is_closure_like(d.to_def_id());
    let coroutine = b.coroutine.is_some();
    let owner = closure.then(|| tcx.local_parent(d));
    let span = tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(d)).source_callsite();
    let first = syntax.start(tcx.def_span(d));
    let last = first.max(syntax.end(span)).max(syntax.end(body.value.span));
    let bindings:BTreeMap<_,_> = vars.iter().enumerate().filter(|(_,v)| v.parent.is_none() &&
        matches!(v.storage,Storage::Binding|Storage::Argument|Storage::Generated))
        .filter_map(|(s,v)| Some((s,syntax.find_binding(v,b)?))).collect();
    let mut sites: Vec<_> = (0..steps.len()).map(|n| syntax.site(g,steps,n)).collect();
    for (n,step) in steps.iter().enumerate() {
        for u in &step.uses {
            if u.op==Operation::Begin && bindings.get(&u.slot).is_some_and(|b| b.uninitialized) {
                sites[n].position = Position::Code;
                sites[n].row = vars[u.slot].row;
            }
        }
    }
    let append = |arms: &mut Vec<usize>, id: usize| {
        if let Some(k)=arms.iter().position(|&a| syntax.arms[a].group == syntax.arms[id].group) {
            arms[k]=id;
        } else { arms.push(id); }
    };
    let mut edges: Vec<Vec<usize>> = vec![vec![];g.edges.len()];
    // The first source instruction in each straight segment. Lifetimes
    // and compiler checks can precede it. Their spans can name the
    // declaration in a different arm, so they don't identify the arm.
    let mut entry:Vec<_>=(0..sites.len()).collect();
    for &n in g.order.iter().rev() {
        if sites[n].position==Position::Code {continue}
        if let [e]=g.nodes[n].after[..] {
            let edge=g.edges[e];
            if !edge.again && g.nodes[edge.to].before.len()==1 {entry[n]=entry[edge.to];}
        }
    }
    for &n in &g.order {
        let node = &g.nodes[n];
        let mut incoming = node.before.iter().filter(|&&e| !g.edges[e].again).map(|&e| &edges[e]);
        let mut arms = incoming.next().cloned().unwrap_or_default();
        for other in incoming { arms.retain(|i| other.contains(i)); }
        // Lexical information can distinguish match arms with a common
        // test. An edge of the test can distinguish identical spans.
        // Once the right operand has been evaluated its condition
        // no longer qualifies the result of the whole expression.
        let at=node.span.source_callsite();
        arms.retain(|&a| {
            let arm=&syntax.arms[a];
            !matches!(arm.condition,Case::When { .. }) || !matches!(sites[n].position,Position::Code)
                || syntax.arms.get(arm.group+1).is_some_and(|other| other.group==arm.group)
                || contains(arm.span,at)
        });
        for &id in &sites[n].arms { append(&mut arms,id); }
        if arms.iter().any(|&i| syntax.arms[i].condition == Case::Early) &&
            steps[n].dest() == Some(0) {
            sites[n].jump = Some(Jump::Residual);
        }
        sites[n].arms = arms;
        for &e in &node.after {
            let edge = g.edges[e];
            let mut labels = sites[n].arms.clone();
            if node.after.len() > 1 {
                if let Some(i) = syntax.edge_arm(tcx,b,g,edge) {
                    append(&mut labels,i);
                }
                if !edge.again && g.nodes[edge.to].before.len()==1 {
                    for &id in &sites[entry[edge.to]].arms { append(&mut labels,id); }
                }
            }
            edges[e] = labels;
        }
    }
    let mut tails = Vec::new();
    for (n,site) in sites.iter().enumerate() {
        if site.jump.is_none() { continue; }
        g.visit(g.nodes[n].after.iter().filter(|&&e| !g.edges[e].again).map(|&e| g.edges[e].to),
            Direction::Forward,false,|to| {
                if sites[to].position == Position::Code { return false; }
                // The next real instruction can be the end of an
                // enclosing scope. No written statement is required
                // between the target and that end. Its cleanup must
                // still run *after* reaching the target.
                if let Some(scope)=site.target {
                    if sites[to].position==Position::ScopeEnd &&
                        !contains(scope,g.nodes[to].span.source_callsite()) {return false;}
                }
                tails.push((to,n));
                true
            });
    }
    let (gaps,insertions,boundaries)=boundaries::locate(&syntax.gaps,g,steps,&mut sites,&tails);
    BodySource { span, first, last, gaps, insertions, boundaries, closure, coroutine, owner, bindings, sites, arms: syntax.arms, edges, tails }
}
