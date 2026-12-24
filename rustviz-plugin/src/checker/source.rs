//! Source coordinates for a checked body. Match by span and control edge.
//! A line number alone identifies neither a binding nor a branch.
use super::*;
use rustc_hir::{self as hir, ExprKind as E, MatchSource, PatKind, intravisit::{self,Visitor}};
use rustc_span::DesugaringKind;
use rustviz_words::Case;
/// Every compiler span that enters the body is resolved here. Even a
/// detached instruction or a saved coroutine field can have macro ancestry.
pub(super) fn row(tcx:TyCtxt<'_>,span:Span) -> usize {
    let s=span.source_callsite();
    if s.is_dummy() {0} else {tcx.row_of(s).0}
}

pub(crate) fn written_identifier(tcx:TyCtxt<'_>,id:rustc_span::Ident)->bool {
    !id.span.from_expansion() && tcx.sess.source_map().span_to_snippet(id.span)
        .is_ok_and(|code|code.trim_start_matches("r#")==id.name.as_str())
}

pub(crate) fn expansion(span: Span) -> Option<(String, Option<DefId>)> {
    use rustc_span::hygiene::ExpnKind;
    let mut inner = span;
    let mut outer = None;
    while inner.from_expansion() {
        let expn = inner.ctxt().outer_expn_data();
        if let ExpnKind::Macro(rustc_span::MacroKind::Bang, name) = expn.kind {
            outer = Some((format!("{name}!"), expn.macro_def_id));
        }
        if expn.call_site == inner { break; }
        inner = expn.call_site;
    }
    outer
}

pub(super) fn call<'tcx>(tcx: TyCtxt<'tcx>, f: &mir::Operand<'tcx>, span: Span, operator: bool) -> Call {
    let callee = f.const_fn_def().map(|v| v.0);
    let item = callee.and_then(|d| tcx.opt_item_name(d)).map(|n| n.to_string());
    let raw = tcx.sess.source_map().span_to_snippet(span).ok().unwrap_or_default();
    let stem = raw.split(['(', '<', ' ', '\n', '\t']).next().unwrap_or_default().trim_end_matches("::");
    let (invoked, macro_def) = expansion(span).map_or((None, None), |(n, d)| (Some(n), d));
    let path = !stem.is_empty() && stem.chars().all(|c| c.is_alphanumeric() || matches!(c, ':' | '_' | '#'));
    let name = match item {
        Some(n) if path && stem.rsplit("::").next() == Some(n.as_str()) => stem.to_string(),
        Some(n) => n,
        None if path => stem.to_string(),
        None => "the call".into(),
    };
    let signature = callee.map_or_else(Vec::new, |d| signature::read(tcx,d));
    Call { signature, written: invoked.unwrap_or_else(|| name.clone()), name, callee, macro_def, span,
           generated: span.from_expansion(), operator }
}

use rustc_span::BytePos;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Opening {
    Here(At,bool),
    Away,
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Written { User, Macro, For, Try, Await, Compiler }
impl Written {
    fn at(span: Span) -> Self {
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

pub(super) struct Declaration {
    pub row:usize,
    pub generated:Written,
    pub implicit:bool,
    pub guard_of:Option<Local>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Jump { Break, Continue, Return, Residual }

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Position { Code, ScopeEnd, Meet, Silent }

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Site {
    pub statement:Option<StatementId>,
    #[serde(skip)] invocation:Option<Span>,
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
    /// A candidate identifies an outcome within the test. Only the
    /// destination arm supplies a new position in the source.
    pub within_test:bool,
    pub ambiguous: BTreeSet<usize>,
}
#[derive(Clone, Debug)]
pub(crate) struct Binding {
    pub id: hir::HirId,
    pub span: Span,
    pub uninitialized: bool,
    /// A local is outside its own initializer. Its storage can be
    /// filled earlier, e.g. by a block's tail on more than one arm.
    pub visible_from: usize,
    pub name: String,
}

pub(crate) struct BodySource {
    pub ops:Operations,
    /// First written gaps on each way, including the end of a block.
    /// An exit without a following gap cannot show a loan ending.
    next:Vec<BTreeSet<At>>,
    pub cleanup:BTreeMap<Point,Entrances>,
    pub span: Span,
    pub first: usize,
    pub last: usize,
    pub closure: bool,
    pub coroutine: bool,
    pub owner: Option<LocalDefId>,
    pub bindings: BTreeMap<Slot,Binding>,
    pub parameters: BTreeSet<Point>,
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

pub(super) type Entrances = BTreeMap<Option<Point>,BTreeSet<At>>;

/// Propagate the last edges before a shared tail, stopping at source
/// operations. The points on a tail are scope ends and silent checks.
/// Moving the inputs through a merge preserves the jump that took them
/// there, including the distinct fallthrough with no jump.
fn entrances(g:&Graph,source:&BodySource) -> BTreeMap<Point,Entrances> {
    let shared=source.tails.iter().map(|&(n,_)|n).collect::<BTreeSet<_>>();
    let mut at=BTreeMap::<Point,Entrances>::new();
    for &n in &g.order {
        if !shared.contains(&n) {continue;}
        let mut ways=Entrances::new();
        for &e in &g.nodes[n].before {
            let edge=g.edges[e];
            if edge.again {continue;}
            if let Some(earlier)=at.get(&edge.from) {
                for (jump,entries) in earlier {
                    ways.entry(*jump).or_default().extend(entries);
                }
            } else {
                let jump=source.sites[edge.from].jump.map(|_|edge.from);
                ways.entry(jump).or_default().insert(At::Along(e));
            }
        }
        if !ways.is_empty() {at.insert(n,ways);}
    }
    at
}

impl BodySource {
    pub fn row(&self,n:Point) -> usize {self.sites[n].row}
    /// The exit of a repeated test belongs to the closing brace.
    /// Its compiler instruction belongs to the test at the top.
    pub fn limit_end(&self,n:Point)->usize {
        let site=&self.sites[n];
        site.arms.iter().rev().map(|&i|&self.arms[i])
            .find(|a|a.condition==Case::LastPass && a.row==site.row)
            .map_or(site.row,|a|a.last)
    }
    pub fn order(&self,root:&Variable)->(usize,BytePos) {(root.row,root.span.lo())}
    pub fn graph_rows(&self)->impl Iterator<Item=(Point,usize,Position,usize,bool)>+'_ {
        self.sites.iter().enumerate().map(|(n,s)|(n,s.row,s.position,s.loop_end,s.jump.is_some()))
    }
    pub fn heading(&self,v:&Variable)->usize {v.row}
    pub fn visible_from(&self,v:&Variable)->usize {
        self.bindings.get(&v.root()).map_or(0,|b|b.visible_from)
    }
    pub fn loop_call(&self,n:Point) -> bool {self.sites[n].generated==Written::For}
    pub fn residual(&self,n:Point) -> bool {self.sites[n].jump==Some(Jump::Residual)}
    pub fn implicit(&self,n:Point,v:&Variable)->bool {
        [self.sites[n].generated,v.generated].iter().any(|k|matches!(k,Written::For|Written::Try|Written::Await))
    }
    pub fn invocation(&self,n:Point)->Option<Span> {self.sites[n].invocation}
    pub fn together(&self,n:Point,m:Point)->bool {
        n==m || self.invocation(n).is_some() && self.invocation(n)==self.invocation(m)
    }
    pub fn event(&self,n:Point,way:Option<Way>)->(usize,Vec<usize>) {
        let site=&self.sites[n];
        (site.row,way.map_or(&site.arms,|w| &self.edges[w]).clone())
    }
    /// A result needs the call's branch and the receiving pattern.
    /// A store shared after the join cannot erase the way that made it.
    pub fn receipt(&self,arms:&mut Vec<usize>,dest:Point) {
        for &id in &self.sites[dest].arms {
            if !arms.iter().any(|&i|self.arms[i].group==self.arms[id].group) {arms.push(id);}
        }
    }
    pub fn occurrence(&self,arms:&mut Vec<usize>,row:usize,original:usize,jump:Option<Point>)->Option<Case> {
        let previous=if let Some(n)=jump {
            *arms=self.sites[n].arms.clone();
            self.row(n)
        } else {original};
        self.case(arms,row).or_else(||self.case(arms,previous))
    }
    pub fn following(&self,e:Way) -> &BTreeSet<At> {&self.next[e]}
    pub fn visible(&self,e:Way) -> bool {!self.following(e).is_empty()}
    pub fn divides(&self,g:&Graph,at:Point) -> bool {
        g.nodes[at].after.iter().filter(|&&e|self.visible(e)).nth(1).is_some()
    }
    pub fn release(&self,r:&Release)->bool {r.edge.is_some_and(|e|self.visible(e))}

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
        let arm=self.edges[way].iter().rev().find(|&&id|!self.arms[id].within_test && !test.arms.contains(&id));
        let Some(&id)=arm else {return test.row};
        let a=&self.arms[id];
        if a.span.is_empty() || !(a.first..=a.last).contains(&target.row) {
            a.row
        } else {target.row}
    }
}

pub(super) struct Surface<'tcx> {
    named: BTreeMap<Slot,Binding>,
    forwarded:BTreeMap<Slot,Slot>,
    tcx: TyCtxt<'tcx>,
    bindings: Vec<Binding>,
    ops: Operations,
    arms: Vec<Arm>,
    jumps: Vec<(Span,Jump,Option<Span>)>,
    loops: Vec<Span>,
    /// Which arm is established by each outcome of a *leaf* test.
    /// Negation may be lowered by exchanging destinations, and a
    /// short-circuit operand sometimes establishes no arm yet.
    tests: Vec<(Span,[Option<usize>;2])>,
    patterns:Vec<(Span,usize)>,
    tests_with_bindings:Vec<(Span,Span)>,
    local: Option<&'tcx hir::LetStmt<'tcx>>,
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
                // The binding dies once per pass. The iterator instead
                // leaves the loop. They can share its closing brace.
                ambiguous.retain(|&r| r == row);
                ambiguous.insert(self.end(decision));
            }
            self.arms.push(Arm { group, span: span.source_callsite(), decision: decision.source_callsite(), row,
                condition, within_test:false, first: *ranges[i].start(), last: *ranges[i].end(), ambiguous });
        }
    }
}

impl<'tcx> Visitor<'tcx> for Surface<'tcx> {
    fn visit_block(&mut self, b:&'tcx hir::Block<'tcx>) {
        self.block(b);
        intravisit::walk_block(self,b);
    }
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        let prev = self.local.replace(l);
        // The successful arm of a refutable binding is the pattern
        // store. It has no block of its own. Its other arm diverges,
        // so the next statement is reached only through this store.
        if let (Some(other), Some(init)) = (l.els.filter(|_|expansion(l.span).is_none()), l.init) {
            let decision = l.span.with_hi(init.span.hi());
            self.patterns.push((l.pat.span.source_callsite(),self.arms.len()));
            self.alternatives(decision, vec![
                (other.span, Case::Arm("else".into())),
                (l.pat.span, Case::Arm(self.code(l.pat.span))),
            ]);
        }
        intravisit::walk_local(self,l);
        self.local = prev;
    }
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
        if let PatKind::Binding(_,id,ident,_) = p.kind {
            if !written_identifier(self.tcx,ident) {return intravisit::walk_pat(self,p);}
            let local=self.local.filter(|l| contains(l.pat.span,p.span));
            let init=local.and_then(|l|l.init);
            let visible_from=init.map_or(0,|e| self.end(e.span));
            self.bindings.push(Binding { id, name: ident.name.to_string(), span: ident.span,
                visible_from, uninitialized:local.is_some() && init.is_none() });
        }
        intravisit::walk_pat(self,p);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        match e.kind {
            // The span of a test supplied by an expansion quotes the
            // entire invocation. That is not a condition the user
            // wrote. Still visit expressions passed to the expansion.
            E::Let(binding) if expansion(e.span).is_none() => {
                self.tests_with_bindings.push((binding.pat.span.source_callsite(),e.span.source_callsite()));
            }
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
                self.alternatives(test.span,vec![(arms[0].span,Case::LastPass),(arms[1].body.span,Case::EachPass)]);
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
        let generated=Written::at(q.span);
        let invocation=if generated==Written::Macro {Some(at)} else {None};
        Site { statement:None, invocation, row: q.row, position: if jump.is_some() { Position::Code } else { position },
               generated, loop_end, jump, target, arms }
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
        // The failed pattern of a refutable binding can lead directly
        // to the cleanup of an outer scope. Rustc keeps the successful
        // edge at the pattern, even when its other edge has no code.
        if let Some(&(pat,id))=self.patterns.iter().find(|(p,_)|p.lo()==at.lo() && p.hi()==at.hi()) {
            if !contains(self.arms[id].decision,into) && g.nodes[edge.from].after.len()==2 &&
                g.nodes[edge.from].after.iter().any(|&w|contains(pat,g.nodes[g.edges[w].to].span.source_callsite())) {
                return Some(id)
            }
        }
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
        // A desugared test owns its switch. A second test on the same
        // enum inside it must not choose an outcome for its parent.
        let source=Written::at(g.nodes[edge.from].span);
        self.arms.iter().enumerate().filter(|(_,a)| {
            let expected=match (name.as_str(),&a.condition) {
                ("Break",Case::Early)|("Continue",Case::Success)=>Written::Try,
                ("Some",Case::EachPass)|("None",Case::LastPass)=>Written::For,
                _=>return false,
            };
            contains(at,a.decision) || source==expected && contains(a.decision,at)
        }).min_by_key(|(_,a)| size(a.decision).abs_diff(size(at))).map(|(i,_)|i)
    }

    /// Rustc puts a FalseEdge at each successful candidate immediately
    /// before its bindings. Its other successor is imaginary. A switch
    /// that fails to reach any candidate leaves the pattern by the other
    /// outcome. Intermediate tests can still have *both* outcomes.
    ///
    /// Record this at the boundary of the test itself. The body of an
    /// arm has its own identity and, for a chain, a different condition.
    fn binding_outcomes(&mut self,b:&Body<'_>,g:&Graph,sites:&mut [Site],edges:&mut [Vec<usize>]) {
        const NO:u8=1;
        const YES:u8=2;
        if self.tests_with_bindings.is_empty() {return;}
        // Separate patterns in the same condition have disjoint spans.
        // Distribute the points once, in reverse topological order.
        let mut members=std::mem::take(&mut self.tests_with_bindings).into_iter()
            .map(|(pat,test)|(pat.lo(),(pat,test,Vec::new()))).collect::<BTreeMap<_,_>>();
        for &n in g.order.iter().rev() {
            let span=g.nodes[n].span.source_callsite();
            if let Some((_,(pat,_,points)))=members.range_mut(..=span.lo()).next_back() {
                if contains(*pat,span) {points.push(n);}
            }
        }
        let mut possible=vec![NO;g.nodes.len()];
        for (pat,test,points) in members.into_values() {
            let mut accepted=BTreeSet::new();
            let mut outcomes=Vec::new();
            for &n in &points {
                let point=&g.nodes[n];
                let block=&b[point.at.block];
                if point.at.statement_index==block.statements.len() &&
                    matches!(block.terminator().kind,mir::TerminatorKind::FalseEdge{..}) {
                    accepted.insert(n);
                    possible[n]=YES;
                    continue
                }
                let outcome=|e:Way| {
                    let next=g.edges[e];
                    if next.again {NO|YES} else {possible[next.to]}
                };
                let both=point.after.iter().fold(0,|set,&e|set|outcome(e));
                if both==(NO|YES) {
                    for &e in &point.after {
                        match outcome(e) {
                            YES=>outcomes.push((e,true)),
                            NO=>outcomes.push((e,false)),
                            _=>{}
                        }
                    }
                }
                possible[n]=both;
            }
            for &n in &points {possible[n]=NO;}
            if accepted.is_empty() || outcomes.is_empty() {continue;}
            let row=self.start(test);
            let end=self.end(test);
            let text=self.code(test);
            let group=self.arms.len();
            let ids=[false,true].map(|yes| {
                let condition=Case::When{test:text.clone(),yes};
                let id=self.arms.len();
                self.arms.push(Arm {span:pat,decision:test,row,first:row,last:end,group,
                    condition,within_test:true,ambiguous:(row..=end).collect()});
                id
            });
            // The binding itself (and only that pattern's instructions)
            // is behind this edge. At an or-pattern join, every incoming
            // candidate must already have succeeded.
            for &n in points.iter().rev() {
                let before=&g.nodes[n].before;
                if !accepted.contains(&n) {
                    if before.is_empty() || before.iter().any(|&e|!accepted.contains(&g.edges[e].from)) {continue;}
                    accepted.insert(n);
                }
                sites[n].arms.push(ids[1]);
                for &e in &g.nodes[n].after {edges[e].push(ids[1]);}
            }
            for (e,yes) in outcomes {edges[e].push(ids[usize::from(yes)]);}
        }
    }

    /// Give each binding one spelling before any projections,
    /// events or captions are made. Equal names in disjoint scopes
    /// may have the same HIR spelling but occupy different columns.
    pub(super) fn headings(&self,vars:&mut [Variable],cache:&crate::expr_visitor_utils::BindingNameCache) {
        use crate::expr_visitor_utils::{display_text,numbered_name,written_name};
        let mut order:Vec<_>=vars.iter().enumerate().filter_map(|(s,v)| {
            let written=self.named.contains_key(&s) || v.static_def.is_some() || v.captured==Some(s);
            written.then_some((v.row,v.span.lo(),s))
        }).collect();
        order.sort_unstable();
        let mut used=BTreeSet::new();
        for (_,_,s) in order {
            let v=&mut vars[s];
            let base=match self.named.get(&s) {
                Some(b)=>display_text(&cache.binding_name(&self.tcx,b.id)),
                None=>v.name.text.clone(),
            };
            let mut n=1;
            let mut spelling=base.clone();
            while !used.insert(spelling.clone()) {
                n+=1;
                spelling=numbered_name(written_name(&base),n);
            }
            v.name.text=spelling;
        }
    }

    /// Keep the one source parameter at the end of its path
    /// through the generated wrapper and the closure environment.
    pub(super) fn forward(&mut self,field:Slot,id:hir::HirId)->bool {
        let Some((&local,_))=self.named.iter().find(|(_,binding)|binding.id==id) else {return false};
        self.forwarded.insert(local,field);
        true
    }

    /// Debug names belong to compiler locals. To use one in the
    /// drawing we need a binding identifier in the reader's source.
    /// An entire desugared pattern can include a genuine identifier,
    /// and a synthetic binding can have a user expression as its span.
    pub(super) fn declaration(&mut self,local:Local,decl:&mir::LocalDecl<'_>,name:Option<&String>,
        cache:&crate::expr_visitor_utils::BindingNameCache)->Declaration {
        let span=decl.source_info.span;
        let mut spans=vec![span];
        let guard_of=match decl.local_info() {
            mir::LocalInfo::User(mir::BindingForm::RefForGuard(bound))=>Some(*bound),
            mir::LocalInfo::User(mir::BindingForm::Var(form))=>{
                spans.extend(form.introductions.iter().map(|i|i.span));
                spans.push(form.pat_span);
                None
            }
            _=>None,
        };
        let binding=name.filter(|_|guard_of.is_none()).and_then(|name|
            self.bindings.iter().filter(|x| x.name==*name && spans.iter().any(|&s|contains(s,x.span)) &&
                !cache.binding_names(&self.tcx,x.id.owner).forwarded.contains_key(&x.id))
            .min_by_key(|x| x.span.lo().0.abs_diff(span.lo().0)));
        let implicit=binding.is_none();
        if let Some(b)=binding {self.named.insert(local.index(),b.clone());}
        let generated=if implicit {
            spans.into_iter().map(Written::at).find(|&s|s!=Written::User).unwrap_or(Written::User)
        } else {Written::User};
        Declaration {row:row(self.tcx,span),generated,implicit,guard_of}
    }
}

pub(super) fn surface(tcx:TyCtxt<'_>,d:LocalDefId)->Surface<'_> {
    let mut syntax=Surface {tcx,named:BTreeMap::new(),forwarded:BTreeMap::new(),ops:Operations::default(),arms:vec![],
        jumps:vec![],loops:vec![],tests:vec![],patterns:vec![],tests_with_bindings:vec![],bindings:vec![],local:None};
    syntax.visit_body(tcx.hir_body_owned_by(d));
    syntax
}

pub(super) fn read<'tcx>(mut syntax:Surface<'tcx>, d: LocalDefId, b: &Body<'tcx>,
                          g: &Graph, vars: &[Variable], steps: &[Step]) -> BodySource {
    let tcx=syntax.tcx;
    let body=tcx.hir_body_owned_by(d);
    let closure = tcx.is_closure_like(d.to_def_id());
    let coroutine = b.coroutine.is_some();
    let owner = closure.then(|| tcx.local_parent(d));
    let span = tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(d)).source_callsite();
    let first = syntax.start(tcx.def_span(d));
    let last = first.max(syntax.end(span)).max(syntax.end(body.value.span));
    let bindings=std::mem::take(&mut syntax.named);
    let parameters=steps.iter().enumerate().filter_map(|(n,step)| {
        let field=*syntax.forwarded.get(&step.dest()?)?;
        step.inputs().any(|u|u.slot==field && matches!(u.op,Operation::Move|Operation::Copy)).then_some(n)
    }).collect();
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
    syntax.binding_outcomes(b,g,&mut sites,&mut edges);
    let tail=|sites:&[Site],n:Point,tails:&mut Vec<(Point,Point)>| {
        let site=&sites[n];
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
    };
    let mut tails = Vec::new();
    for (n,site) in sites.iter().enumerate() {
        if site.jump.is_some() {tail(&sites,n,&mut tails);}
    }
    let map=Lowering::new(tcx,b,g,steps,vars,&bindings,&syntax.ops);
    syntax.ops.entries(&map,&mut sites,&syntax.arms);
    syntax.ops.block_ends(&map,&mut sites);
    syntax.ops.empty_statements(&map,&sites,&syntax.arms,&edges,&syntax.jumps,&tails);
    let (gaps,insertions,boundaries)=syntax.ops.index(&map);
    // A direct jump may lower to no instruction at all. Its entry gap
    // points straight at the cleanup. Keep the jump's written position
    // and its own tail, just as for a jump with an instruction.
    for stmt in &syntax.ops.written {
        if !stmt.points.is_empty() {continue;}
        let Some(&(jump,kind,target))=syntax.jumps.iter().find(|(s,_,_)|contains(stmt.span,*s)) else {continue};
        for &n in &syntax.ops.cuts[stmt.before.0].points {
            let site=&mut sites[n];
            if site.jump.is_some() || site.position==Position::Code {continue;}
            site.row=syntax.start(jump);
            site.position=Position::Code;
            site.jump=Some(kind);
            site.target=target;
            tail(&sites,n,&mut tails);
        }
    }
    let next=syntax.ops.first_gaps(g);
    for (n,site) in sites.iter_mut().enumerate() {
        // A replacement happens after evaluating this assignment's
        // right side. Its enclosing statement may contain other arms
        // and other assignments, each with its own place.
        if steps[n].form==Form::Replace {
            let scope=b.source_info(g.at(n)).scope;
            if let Some(assignment)=map.assignment[scope.index()] {
                site.row=syntax.end(assignment);
            }
        }
        // The span of an enclosing scope can start at the declaration
        // itself. A close is at the far end, unless a jump took us out.
        if site.position==Position::ScopeEnd {
            site.row=syntax.end(map.spans[n]);
        }
        site.row=site.row.clamp(first.max(1),last.max(1));
    }
    let mut source=BodySource { ops:syntax.ops, next, cleanup:Default::default(), span, first, last, gaps, insertions, boundaries, closure, coroutine, owner, bindings, parameters, sites, arms: syntax.arms, edges, tails };
    source.cleanup=entrances(g,&source);
    source
}

// A gap belongs to a written block. The exit of one statement and
// the entry to the next share it, even when their line numbers agree.
// The block of a lowered expression (for example a tuple assignment)
// has no braces in the source and contributes no gaps.

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub(crate) struct StatementId(pub usize);

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub(crate) struct GapId(pub usize);

#[derive(Debug)]
pub(crate) struct Statement {
    pub span:Span,
    pub before:GapId,
    pub after:Option<GapId>,
    pub points:Vec<Point>,
    pub arms:Vec<usize>,
    pub exits:Vec<Way>,
}

#[derive(Debug)]
pub(crate) struct Gap {
    pub block:Span,
    pub first:usize,
    pub last:usize,
    pub left:Option<StatementId>,
    pub right:Option<StatementId>,
    pub points:BTreeSet<Point>,
    pub ways:BTreeSet<Way>,
    /// MIR predecessors reached only by an analysis edge. They must
    /// contribute to a join but never appear as an arm of the diagram.
    pub analysis:Vec<Location>,
    tail:bool,
    result:Option<hir::HirId>,
}

#[derive(Default)]
pub(crate) struct Operations {
    pub written:Vec<Statement>,
    pub cuts:Vec<Gap>,
    /// Only the gaps with room for a vertical piece have a row. Others
    /// still participate in lifetimes, routes, and visibility of exits.
    lines:BTreeMap<usize,GapId>,
    /// First line which can be a deadline for the whole gap.
    stops:BTreeMap<Way,usize>,
    origins:std::collections::HashMap<hir::HirId,StatementId>,
}

impl Surface<'_> {
    fn block(&mut self, b:&hir::Block<'_>) {
        let block=b.span;
        if block.from_expansion() || size(block)<2 {return}

        let end=block.with_lo(block.hi()-BytePos(1));
        if self.code(end)!="}" {return}
        // A label or the unsafe keyword can precede the opening brace.
        // Statements of a written block are strictly inside its braces.
        if b.expr.is_some_and(|e|contains(e.span.source_callsite(),block)) ||
            b.stmts.iter().any(|s|contains(s.span.source_callsite(),block)) {return}
        let mut above=self.start(block);
        let mut left=None;
        // Some blocks have a compiler-supplied result at their closing
        // brace. Entry to it is the exit of the last written statement.
        let result=b.expr.filter(|e|e.span.source_callsite().lo()==end.lo()).map(|e|e.hir_id);
        // A compiler-inserted conversion around the result is outside
        // the written expression. It has no call syntax of its own.
        let value=b.expr.filter(|_|result.is_none()).map(|e|match e.kind {
            E::Call(_,[arg]) if e.span.desugaring_kind().is_some() &&
                contains(arg.span.source_callsite(),e.span.source_callsite())=>arg,
            _=>e,
        });
        let tail=value.map(|e|(e.hir_id,e.span));
        let first=self.ops.written.len();
        let statements=b.stmts.iter().filter(|s|!matches!(s.kind,hir::StmtKind::Item(_))).map(|s|(s.hir_id,s.span));
        for (id,span) in statements.chain(tail) {
            let region=span.source_callsite();
            if !contains(block,region) || region.is_empty() {continue}
            // Several statements from the same invocation have one position.
            if self.ops.written[first..].last().is_some_and(|s|contains(s.span,region)) {
                self.ops.origins.insert(id,left.unwrap());
                continue
            }
            let last=self.start(region);
            let right=StatementId(self.ops.written.len());
            let before=GapId(self.ops.cuts.len());
            self.ops.origins.insert(id,right);
            if let Some(StatementId(i))=left {self.ops.written[i].after=Some(before);}
            self.ops.written.push(Statement {span:region,before,after:None,points:vec![],arms:vec![],exits:vec![]});
            self.ops.cuts.push(Gap {block,first:above+1,last,left,right:Some(right),points:BTreeSet::new(),ways:BTreeSet::new(),analysis:vec![],tail:false,result:None});
            above=above.max(self.end(region));
            left=Some(right);
        }
        // A tail supplies the value of this block. A following statement
        // is possible only if the result is unit.
        if let Some(expr)=value {
            if !self.tcx.typeck(expr.hir_id.owner).expr_ty_adjusted(expr).is_unit() {return}
        }
        let last=self.end(block);
        if let Some(StatementId(i))=left {self.ops.written[i].after=Some(GapId(self.ops.cuts.len()));}
        self.ops.cuts.push(Gap {block,first:above+1,last,left,right:None,points:BTreeSet::new(),ways:BTreeSet::new(),analysis:vec![],tail:tail.is_some(),result});
    }
}

impl Operations {
    pub fn separates(&self,e:Way)->bool {self.stops.contains_key(&e)}
    pub fn ahead(&self,e:Way,row:usize)->bool {
        row>=self.stops.get(&e).copied().unwrap_or(1)
    }

    /// Stop at the *incoming ways* of a gap. A back edge into
    /// the same instruction can skip the gap before the loop.
    fn first_gaps(&self,g:&Graph)->Vec<BTreeSet<At>> {
        let mut next=vec![BTreeSet::new();g.edges.len()];
        for (i,cut) in self.cuts.iter().enumerate() {
            for &n in &cut.points {
                let at=self.at(GapId(i),g,n);
                let starts=g.nodes[n].before.iter().filter(|e|cut.ways.contains(e))
                    .map(|&e|{next[e].insert(at);g.edges[e].from}).collect::<Vec<_>>();
                g.through(starts,Direction::Backward,|e|!self.separates(e),|p| {
                    for &e in &g.nodes[p].before {
                        if !self.separates(e) {next[e].insert(at);}
                    }
                    true
                });
            }
        }
        next
    }

    /// A written position can be reached by only a subset of the
    /// predecessors of its first instruction. Join just those results,
    /// including a compiler-only exit of the same operation.
    fn at(&self,id:GapId,g:&Graph,n:Point) -> At {
        let gap=&self.cuts[id.0];
        if g.nodes[n].before.iter().all(|e|gap.ways.contains(e)) {return At::Before(n);}
        let mut entries=g.nodes[n].before.iter().filter(|e|gap.ways.contains(e));
        let Some(&e)=entries.next() else {return At::Before(n)};
        if gap.analysis.is_empty() && entries.next().is_none() {return At::Along(e);}
        At::Entering(id,n)
    }

    /// A row only indexes the gap. The edges of the particular piece
    /// identify which entrance it depicts when several are possible.
    pub fn opening(&self,g:&Graph,row:usize,edges:&BTreeSet<Way>) -> Opening {
        let Some(id)=self.lines.get(&row) else {return Opening::Inside};
        let gap=&self.cuts[id.0];
        let through=|n:Point|g.nodes[n].before.iter().any(|e|gap.ways.contains(e) && edges.contains(e));
        match gap.points.iter().copied().find(|&n|through(n)) {
            Some(n)=>Opening::Here(self.at(*id,g,n),true),
            None if gap.points.len()==1=>Opening::Here(self.at(*id,g,*gap.points.first().unwrap()),false),
            None=>Opening::Away,
        }
    }
    pub fn entrances<'a>(&'a self,g:&'a Graph) -> impl Iterator<Item=At>+'a {
        self.cuts.iter().enumerate().flat_map(move |(i,cut)|
            cut.points.iter().map(move |&n|self.at(GapId(i),g,n)))
    }

    pub fn joins<'a>(&'a self,g:&'a Graph) -> impl Iterator<Item=(GapId,Point,&'a Gap)>+'a {
        self.entrances(g).filter_map(|at|match at {
            At::Entering(id,n)=>Some((id,n,&self.cuts[id.0])),
            _=>None,
        })
    }

}

/// Compiler source scopes identify nested expressions more precisely
/// than spans alone. These indexes are needed only to construct the
/// table. The declaration of an uninitialized binding can override its
/// source scope, which otherwise names the containing block.
struct Lowering<'a,'tcx> {
    tcx:TyCtxt<'tcx>,
    b:&'a Body<'tcx>,
    graph:&'a Graph,
    steps:&'a [Step],
    vars:&'a [Variable],
    spans:Vec<Span>,
    index:BTreeMap<BytePos,Vec<Point>>,
    scopes:Vec<Vec<StatementId>>,
    transfer:Vec<Option<(Span,Option<Span>)>>,
    assignment:Vec<Option<Span>>,
    own:Vec<Option<Vec<StatementId>>>,
}
impl<'a,'tcx> Lowering<'a,'tcx> {
    fn new(tcx:TyCtxt<'tcx>,b:&'a Body<'tcx>,graph:&'a Graph,steps:&'a [Step],vars:&'a [Variable],
        bindings:&BTreeMap<Slot,Binding>,ops:&Operations) -> Self {
        let mut index=BTreeMap::<_,Vec<Point>>::new();
        let spans=graph.nodes.iter().map(|q|q.span.source_callsite()).collect::<Vec<_>>();
        for (n,&s) in spans.iter().enumerate() {
            if !s.is_dummy() {index.entry(s.lo()).or_default().push(n);}
        }
        // The scope of each MIR instruction carries the HIR id used for
        // linting that expression. Its ancestors are the written operations
        // being evaluated. A span alone cannot tell the coercion of an
        // entire block from the tail expression inside it.
        let mut scopes=vec![Vec::new();b.source_scopes.len()];
        let mut transfer=vec![None;b.source_scopes.len()];
        let mut assignment=vec![None;b.source_scopes.len()];
        for (scope,_) in b.source_scopes.iter_enumerated() {
            let Some(id)=scope.lint_root(&b.source_scopes) else {continue};
            for h in std::iter::once(id).chain(tcx.hir_parent_id_iter(id)) {
                if let Some(&stmt)=ops.origins.get(&h) {scopes[scope.index()].push(stmt);}
                let hir::Node::Expr(e)=tcx.hir_node(h) else {continue};
                if matches!(e.kind,E::Assign(..)|E::AssignOp(..)) {
                    assignment[scope.index()].get_or_insert(e.span.source_callsite());
                }
                if transfer[scope.index()].is_some(){continue}
                let target=match e.kind {
                    E::Ret(..)=>None,
                    E::Break(d,_)|E::Continue(d)=>d.target_id.ok().map(|x|tcx.hir_span(x).source_callsite()),
                    _=>continue,
                };
                transfer[scope.index()]=Some((e.span.source_callsite(),target));
            }
        }
        // A declaration without an initializer has no evaluating
        // expression. Its StorageLive belongs to the declared pattern.
        let mut own=vec![None;graph.nodes.len()];
        for (n,step) in steps.iter().enumerate() {
            for u in step.uses.iter().filter(|u|u.op==Operation::Begin) {
                if let Some(bind)=bindings.get(&u.slot).filter(|b|b.uninitialized) {
                    own[n]=Some(tcx.hir_parent_id_iter(bind.id).filter_map(|h|ops.origins.get(&h).copied()).collect::<Vec<_>>());
                }
            }
        }
        Self {tcx,b,graph,steps,vars,spans,index,scopes,transfer,assignment,own}
    }

    fn stack(&self,n:Point)->&[StatementId] {
        self.own[n].as_deref().unwrap_or_else(||
            &self.scopes[self.b.source_info(self.graph.at(n)).scope.index()])
    }
}

impl Operations {
    fn entries(&mut self,map:&Lowering<'_,'_>,sites:&mut [Site],arms:&[Arm]) {
        let (graph,b)=(map.graph,map.b);
        for n in 0..graph.nodes.len() {
            sites[n].statement=map.stack(n).first().copied();
            for &StatementId(i) in map.stack(n) {self.written[i].points.push(n);}
        }
        let dom=b.basic_blocks.dominators();
        let dominates=|a,c| {
            let (x,y)=(graph.at(a),graph.at(c));
            if x.block==y.block {x.statement_index<=y.statement_index}
            else {dom.dominates(x.block,y.block)}
        };
        for (i,stmt) in self.written.iter_mut().enumerate() {
            let inside=|n|map.stack(n).contains(&StatementId(i));
            let mut found=vec![];
            for &n in &stmt.points {
                let q=&graph.nodes[n];
                if q.before.iter().all(|&e| {
                    let p=graph.edges[e];
                    p.again || !inside(p.from)
                }) {found.push(n);}
                for &e in &q.after {
                    if !inside(graph.edges[e].to) {stmt.exits.push(e);}
                }
            }
            // Keep the lexical arm even when its statement produced
            // no instructions, and the edge identity for shared spans.
            stmt.arms=arms.iter().enumerate().filter_map(|(id,arm)|
                (contains(arm.span,stmt.span) && (arm.span!=stmt.span ||
                    found.iter().all(|&n|sites[n].arms.contains(&id)))).then_some(id)).collect();
            let gap=&mut self.cuts[stmt.before.0];
            for &n in &found {
                if !found.iter().any(|&m|m!=n && dominates(m,n)) {gap.points.insert(n);}
            }
        }
    }

    fn block_ends(&mut self,map:&Lowering<'_,'_>,sites:&mut [Site]) {
        let (tcx,b,graph,vars,steps)=(map.tcx,map.b,map.graph,map.vars,map.steps);
        let (index,spans,scopes,transfer)=(&map.index,&map.spans,&map.scopes,&map.transfer);
        let unit=|s:Slot|b.local_decls[vars[s].key.local].ty.is_unit();
        for at in 0..self.cuts.len() {
            if self.cuts[at].right.is_some() {continue}
            let entry=self.cuts[at].left.map(|i|self.cuts[self.written[i.0].before.0].points.clone());
            let gap=&mut self.cuts[at];
            if let Some(id)=gap.result {
                let inside=|n|b.source_info(graph.at(n)).scope.lint_root(&b.source_scopes)
                    .is_some_and(|h|h==id || tcx.hir_parent_id_iter(h).any(|x|x==id));
                for &n in index.get(&(gap.block.hi()-BytePos(1))).into_iter().flatten() {
                    if inside(n) && graph.nodes[n].before.iter().all(|&e|!inside(graph.edges[e].from)) {
                        gap.points.insert(n);
                    }
                }
            } else if gap.tail {
                // A final expression completes the block only on ways
                // which supply its result. The destination is live on
                // entry. A return or a break to an outer expression writes
                // *that* destination instead. A break from a loop which is
                // itself the tail really does supply the tail result.
                let Some(id)=gap.left else {continue};
                let stmt=&self.written[id.0];
                let local=stmt.points.iter().flat_map(|&n|&steps[n].uses)
                    .filter(|u|u.op==Operation::Begin).map(|u|u.slot).collect::<BTreeSet<_>>();
                // A result handed to an outer conversion can itself
                // live in an operand slot allocated inside the expression.
                let exported=stmt.exits.iter().flat_map(|&w|steps[graph.edges[w].to].inputs())
                    .map(|u|u.slot).collect::<BTreeSet<_>>();
                let mut reachable=BTreeSet::new();
                let mut result=vec![];
                graph.visit(entry.unwrap(),Direction::Forward,true,|n|{
                    if !map.stack(n).contains(&id) {return false}
                    if let Some((jump,target))=transfer[b.source_info(graph.at(n)).scope.index()] {
                        if contains(stmt.span,jump) && !target.is_some_and(|t|contains(stmt.span,t)) {return false}
                    }
                    if steps[n].dest().is_some_and(|s|unit(s) && (!local.contains(&s) || exported.contains(&s))) {result.push(n);}
                    reachable.insert(n)
                });
                // A value from a previous iteration cannot finish this one.
                let mut finished=BTreeSet::new();
                graph.visit(result,Direction::Forward,false,|n|reachable.contains(&n) && finished.insert(n));
                let exits=stmt.exits.iter().map(|&e|graph.edges[e])
                    .filter(|e|finished.contains(&e.from)).collect::<Vec<_>>();
                for q in &exits {
                    // The final goto can belong to this block or be the
                    // jump from the arm to a shared continuation. The
                    // marker runs before the latter, after the former.
                    // A compiler-only predecessor still makes a join
                    // inside this expression, never an executable way.
                    let from=graph.at(q.from);
                    let to=graph.at(q.to);
                    let block=&b[from.block];
                    let branch=graph.nodes[q.to].before.len()>1 &&
                        from.statement_index==block.statements.len() &&
                        matches!(block.terminator().kind,mir::TerminatorKind::Goto {..}) &&
                        exits.iter().filter(|p|p.to==q.to).count()==1 &&
                        !b.basic_blocks.predecessors()[to.block].iter().any(|&pred|{
                            graph.id(Location{block:pred,statement_index:0}).is_none() &&
                            scopes[b[pred].terminator().source_info.scope.index()].contains(&id)
                        });
                    gap.points.insert(if branch {q.from}else{q.to});
                }
            } else {
                // Without a tail rustc stores () in the block destination
                // after the last statement and before the first cleanup.
                for &n in index.get(&gap.block.lo()).into_iter().flatten() {
                    if spans[n].hi()==gap.block.hi() && steps[n].form==Form::Assign &&
                        steps[n].inputs().next().is_none() {
                        gap.points.insert(n);
                        sites[n].row=gap.last;
                    }
                }
                if gap.left.is_none() && gap.points.is_empty() {
                    // Promotion can fold the block into a constant. The
                    // evaluation of the enclosing expression remains.
                    if let Some(n)=graph.order.iter().copied().find(|&n|
                        spans[n].hi()==gap.block.hi() && contains(spans[n],gap.block) &&
                        steps[n].form==Form::Assign && steps[n].inputs().next().is_none()) {
                        gap.points.insert(n);
                    }
                }
            }
        }
    }

    fn empty_statements(&mut self,map:&Lowering<'_,'_>,sites:&[Site],arms:&[Arm],edges:&[Vec<usize>],
        jumps:&[(Span,Jump,Option<Span>)],tails:&[(Point,Point)]) {
        let (graph,steps,spans)=(map.graph,map.steps,&map.spans);
        let leaving:BTreeSet<_>=tails.iter().map(|t|t.0).collect();
        // An operation without an instruction shares the cut at which
        // the preceding statement finishes, or the next one starts.
        for stmt in self.written.iter().rev() {
            if !stmt.points.is_empty() {continue}
            let here=stmt.before.0;
            if let Some(after)=stmt.after {
                let next=&self.cuts[after.0];
                if !next.points.is_empty() {self.cuts[here].points=next.points.clone();continue}
            }
            let block=self.cuts[here].block;
            let jump=jumps.iter().any(|(s,_,target)|target.is_some() && contains(stmt.span,*s));
            if let Some(left)=self.cuts[here].left {
                let before=&self.written[left.0];
                for &e in &before.exits {
                    let q=graph.edges[e];
                    if q.again || sites[q.from].jump.is_some() || leaving.contains(&q.to) {continue}
                    let mut n=q.to;
                    // Destruction of the previous statement's temporaries
                    // runs in its parent scope, before the next operation.
                    while contains(before.span,spans[n]) && sites[n].position==Position::ScopeEnd {
                        let [e]=graph.nodes[n].after[..] else {break};
                        if graph.edges[e].again {break}
                        n=graph.edges[e].to;
                    }
                    if jump || (contains(spans[n],stmt.span) && steps[n].form==Form::Assign) {
                        self.cuts[here].points.insert(n);
                    }
                }
            } else if jump {
                // A direct transfer can be the first operation of an arm.
                // The edge already carries its identity. The condition's
                // last temporaries are retired before the arm is entered.
                let arm=arms.iter().enumerate().filter(|(_,a)|contains(a.span,block))
                    .min_by_key(|(_,a)|size(a.span));
                if let Some((id,a))=arm {
                    for (w,path) in edges.iter().enumerate() {
                        let edge=graph.edges[w];
                        if !path.contains(&id) || sites[edge.from].arms.contains(&id) {continue}
                        let mut n=edge.to;
                        while (!contains(spans[n],block) && contains(a.decision,spans[n])) ||
                              spans[n].lo()==block.hi() ||
                              (contains(a.span,spans[n]) && spans[n].hi()<=block.lo()) ||
                              (spans[n].lo()==block.lo() && spans[n].hi()==block.hi() && steps[n].uses.is_empty()) {
                            let [e]=graph.nodes[n].after[..] else {break};
                            if graph.edges[e].again {break}
                            n=graph.edges[e].to;
                        }
                        self.cuts[here].points.insert(n);
                    }
                    // An arm can itself be the condition of an enclosing
                    // decision. Keep the entrance on the chosen arm, not
                    // the subsequent evaluation of the guard as a whole.
                    let points=&mut self.cuts[here].points;
                    if points.iter().any(|&n|contains(block,spans[n])) {
                        points.retain(|&n|contains(block,spans[n]));
                    }
                }
            }
        }
    }

    fn index(&mut self,map:&Lowering<'_,'_>) -> (BTreeSet<usize>,BTreeMap<usize,Point>,BTreeSet<Point>) {
        let (graph,b,scopes)=(map.graph,map.b,&map.scopes);
        let mut places=BTreeMap::new();
        let mut rows=BTreeSet::new();
        let mut boundaries=BTreeSet::new();
        let reachable=mir::traversal::reachable_as_bitset(b);
        for (i,g) in self.cuts.iter_mut().enumerate() {
            for &n in &g.points {
                for &w in &graph.nodes[n].before {
                    let e=graph.edges[w];
                    // Repeating a loop does not pass through the gap
                    // before the entire loop a second time.
                    if e.again && g.right.is_some_and(|id| map.stack(e.from).contains(&id)) {continue}
                    // The branch keeps its identity up to a shared join.
                    if g.tail && g.left.is_some_and(|id| !map.stack(e.from).contains(&id)) {continue}
                    g.ways.insert(w);
                }
                let loc=graph.at(n);
                if let Some(id)=g.left.filter(|_|g.tail && loc.statement_index==0) {
                    for &bb in &b.basic_blocks.predecessors()[loc.block] {
                        let at=b.terminator_loc(bb);
                        if graph.id(at).is_some() || !reachable.contains(bb) || b[bb].is_cleanup {continue;}
                        if scopes[b.source_info(at).scope.index()].contains(&id) {
                            g.analysis.push(at);
                        }
                    }
                }
            }
            // A vertical piece ends at or before g.last. An exit
            // between statements on the same line has no such piece
            // but can still carry a limit on its dot.
            let lower=g.first.max(g.last);
            for &e in &g.ways {
                let limit=self.stops.entry(e).or_default();
                *limit=lower.max(*limit);
            }
            for r in g.first..=g.last {self.lines.insert(r,GapId(i));}
            rows.extend(g.first..=g.last);
            boundaries.extend(g.points.iter().copied());
            if g.points.len()==1 {
                let point=*g.points.first().unwrap();
                for r in g.first..=g.last {places.insert(r,point);}
            }
        }
        (rows,places,boundaries)
    }
}
