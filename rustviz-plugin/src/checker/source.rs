//! Source coordinates for a checked body. Match by span and control edge.
//! A line number alone identifies neither a binding nor a branch.
extern crate rustc_parse;
use super::*;
use rustc_hir::{self as hir, ExprKind as E, MatchSource, PatKind, intravisit::{self,Visitor}};
use rustc_span::DesugaringKind;
use rustviz_words::{Case,ForkKind};
mod destinations;
mod forks;
pub(crate) use forks::{Forks,Trail,Trails};

/// Every compiler span that enters the body is resolved here. Even a
/// detached instruction or a saved coroutine field can have macro ancestry.
pub(super) fn row(tcx:TyCtxt<'_>,span:Span) -> usize {
    let s=span.source_callsite();
    if s.is_dummy() {0} else {tcx.row_of(s).0}
}

pub(crate) fn written_identifier(tcx:TyCtxt<'_>,id:rustc_span::Ident)->bool {
    !id.span.from_expansion() && tcx.sess.source_map().span_to_snippet(id.span)
        .is_ok_and(|code| {
            // HIR has the lexer's normalized symbol. Keep the span of
            // the original spelling for code and highlights.
            let text=code.strip_prefix("r#").unwrap_or(&code);
            rustc_parse::lexer::nfc_normalize(text)==id.name
        })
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

use rustc_span::BytePos;

/// How a geometric piece identifies an entrance. Even if it lost
/// all the incident edges, a unique position can still be shown on
/// a continuing stroke when there is no line on the exact path.
#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord)]
pub(crate) enum Crossing { Direct, Linear, Sole }

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(crate) enum Opening {
    Here(At,Crossing),
    Away,
    Inside,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Written { User, Macro, For, Try, Await, Compiler }
/// Identify compiler-provided syntax once. Only a visible operator or
/// keyword is a callee, and only an actual macro call can supply a bang.
pub(super) enum Spelling { Keyword(&'static str), Operator(&'static str), Macro }

impl Written {
    fn at(span: Span) -> Self { Self::origin(span).0 }

    pub(super) fn origin(span: Span) -> (Self, Option<Spelling>) {
        use DesugaringKind as D;
        use Spelling::*;
        let (kind,spelling)=match span.desugaring_kind() {
            Some(D::ForLoop) => (Self::For, Some(Keyword("for"))),
            Some(D::QuestionMark) => (Self::Try, Some(Operator("?"))),
            Some(D::TryBlock) => (Self::Try, Some(Keyword("try"))),
            Some(D::YeetExpr) => (Self::Try, Some(Keyword("yeet"))),
            Some(D::Await) => (Self::Await, Some(Operator("await"))),
            Some(D::Async) => (Self::Await, Some(Keyword("async"))),
            Some(D::WhileLoop) => (Self::Compiler, Some(Keyword("while"))),
            Some(D::RangeExpr) => (Self::Compiler, Some(Operator(".."))),
            // Type syntax and compiler contracts have no expression
            // callee. A formatting expansion may have an outer macro.
            Some(D::OpaqueTy | D::BoundModifier | D::PatTyRange | D::Contract |
                 D::FormatLiteral { .. }) | None => {
                if span.from_expansion() || span.is_dummy() { (Self::Compiler,None) }
                else { (Self::User,None) }
            }
        };
        // A macro can itself introduce an operator. Only the outer
        // call is written. Keep the lowering kind for the control flow.
        if expansion(span).is_some() {
            (if kind==Self::Compiler {Self::Macro} else {kind},Some(Macro))
        } else {(kind,spelling)}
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
    #[serde(skip)] pub span:Span,
    pub statement:Option<StatementId>,
    #[serde(skip)] invocation:Option<Span>,
    pub row: usize,
    pub position: Position,
    pub generated: Written,
    pub loop_end: usize,
    #[serde(skip)] pub test_of:Option<usize>,
    pub jump: Option<Jump>,
    /// A local exit leaves only the scopes nested in this target.
    /// Function exits have no enclosing limit within this body.
    #[serde(skip)] pub target:Option<Span>,
    /// From the enclosing arms to the innermost one.
    pub arms: Vec<usize>,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Arm {
    #[serde(skip)] pattern:Option<Pattern>,
    #[serde(skip)] pub span: Span,
    #[serde(skip)] pub decision: Span,
    #[serde(skip)] declaration: Option<Span>,
    #[serde(skip)] first_statement: Option<Span>,
    pub row: usize,
    pub group: usize,
    pub first: usize,
    pub last: usize,
    pub lane:Option<Case>,
    /// The last row sharing an introduction with the decision.
    end:usize,
}
/// Evidence distinguishing the binding of a selected arm from
/// a tentative binding used while checking its guard.
#[derive(Clone, Copy, Debug)]
struct Pattern {
    span:Span,
    guard:Option<Span>,
    body:Span,
    direct:bool,
}

impl Arm {
    pub(super) fn selection(&self)->Option<(Span,Option<Span>)> {
        self.pattern.map(|p|(p.span,p.guard))
    }
}

enum Choice { Arm(usize), Body(usize) }

type Selection = BTreeMap<usize,Vec<Way>>;

#[derive(Clone, Debug)]
pub(crate) struct Binding {
    pub id: hir::HirId,
    pub span: Span,
    pattern:Span,
    several:bool,
    pub uninitialized: bool,
    column:Option<Slot>,
    /// A local is outside its own initializer. Its storage can be
    /// filled earlier, e.g. by a block's tail on more than one arm.
    pub visible_from: usize,
    pub name: String,
}

pub(crate) struct Closure {
    pub first:usize,
    pub last:usize,
    pub body:rustviz_words::ClosureBody,
    pub span:Span,
    pub captures:Vec<Capture>,
}

/// A guard operation that has more than one lowering. Disjoint
/// alternatives can share an arrow if both ends already coincide.
/// A retry or common declaration also needs a shared path on the page.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Repeat {
    pub first:Point,
    pub common_path:bool,
}

pub(crate) struct BodySource {
    file:std::sync::Arc<rustc_span::SourceFile>,
    lexemes: file::Lexemes,
    fields:BTreeMap<(BytePos,BytePos,usize),Span>,
    struct_bases:BTreeMap<(BytePos,BytePos),Span>,
    initializers: BTreeMap<BytePos, (Span, Span)>,
    /// Written receivers of non-movable destinations with a column
    /// of their own, e.g. the call returning a mutable reference.
    pub receivers: BTreeMap<Slot, Name>,
    /// Written names for indirect write destinations (e.g. `v[0] = a`)
    /// that do not need a column of their own.
    pub write_targets: BTreeMap<Slot, Name>,
    pub forks:Forks,
    pub(super) tokens:tokens::Tokens,
    pub frame: Option<Closure>,
    pub ops:Operations,
    /// First written gaps on each way, including the end of a block.
    /// An exit without a following gap cannot show a loan ending.
    next:Vec<BTreeSet<At>>,
    pub cleanup:BTreeMap<Point,Entrances>,
    pub span: Span,
    pub first: usize,
    pub last: usize,
    pub bindings: BTreeMap<Slot,Binding>,
    /// Which name each binding instruction initializes when its pattern
    /// succeeds. Multiple instructions can introduce the same name.
    pub matched:BTreeMap<Point,Slot>,
    pub skipped: BTreeSet<Slot>,
    pub parameters: BTreeSet<Point>,
    pub sites: Vec<Site>,
    /// A written jump with no instruction of its own, on an edge
    /// into shared cleanup. Its position follows the MIR positions.
    edge_jumps:Vec<(Way,Site)>,
    /// Lexical positions between statements, including a block's
    /// final expression. There need not be a unique MIR destination.
    pub gaps: BTreeSet<usize>,
    pub insertions: BTreeMap<usize,Point>,
    /// Statement boundaries, including consecutive statements on one line.
    pub boundaries: BTreeSet<Point>,
    pub arms: Vec<Arm>,
    pub evaluations:BTreeMap<Slot,Vec<Slot>>,
    pub retries: BTreeMap<Way,Point>,
    pub repeated:BTreeMap<Point,Repeat>,
    pub edges: Vec<Vec<usize>>,
    pub tails: Vec<(Point,Point)>,
    /// `(arm_id, point)` pairs where `arm_id` is a `Case::EachPass` arm whose
    /// every pass from `selection[arm_id]` must visit `point` before looping
    /// back or leaving the loop (and `point` is not shared with a jump tail).
    each_pass_always: BTreeSet<(usize, Point)>,
}

pub(super) type Entrances = BTreeMap<Option<Point>,BTreeSet<At>>;

/// Propagate the last edges before a shared tail, stopping at source
/// operations. The points on a tail are scope ends and silent checks.
/// Moving the inputs through a merge preserves the jump that took them
/// there, including the distinct fallthrough with no jump.
fn entrances(g:&Graph,source:&BodySource) -> BTreeMap<Point,Entrances> {
    let jumps=source.edge_jumps().map(|(e,j,_)|(e,j)).collect::<BTreeMap<_,_>>();
    let shared=source.tails.iter().map(|&(n,_)|n).collect::<BTreeSet<_>>();
    let mut at=BTreeMap::<Point,Entrances>::new();
    for &n in &g.order {
        if !shared.contains(&n) {continue;}
        let mut ways=Entrances::new();
        for &e in &g.nodes[n].before {
            let edge=g.edges[e];
            if edge.again {continue;}
            if let Some(&j)=jumps.get(&e) {
                ways.entry(Some(j)).or_default().insert(At::Along(e));
            } else if let Some(earlier)=at.get(&edge.from) {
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

/// A source evaluation can cover many instructions and rows. A
/// selected arm, guard and earlier binding test are distinct regions
/// even when none of them has braces. A jump and all the cleanups
/// taken on its way out share a single occurrence.
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub(crate) enum Region {
    Entry,
    Expansion([u32;2]),
    Operation(StatementId,Option<(usize,Phase)>,[u32;2]),
    Jump(Point),
    Closing(u32),
    Outside([u32;2]),
}

#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize)]
pub(crate) enum Phase { Binding, Guard, Body }

impl BodySource {
    /// A guard may contain more decisions, including another match.
    /// Test the enclosing arm that introduced this particular binding.
    pub fn in_guard(&self,binding:Point,n:Point)->bool {
        let site=&self.sites[n];
        site.arms.iter().any(|&i| self.arms[i].pattern.is_some_and(|p|
            contains(p.span,self.sites[binding].span) &&
                p.guard.is_some_and(|g|contains(g,site.span))))
    }

    /// Combine headings after resolving the individual field stores
    /// and destructions. Reusing a column leaves each fact attributed
    /// to the local and field in its own evaluation.
    pub(super) fn share_headings(&mut self,vars:&mut [Variable]) {
        if self.bindings.values().any(|b|b.column.is_some()) {
            // Field projections can be interned in a different order
            // from their roots. Lookup uses the entire projected key.
            let slots:std::collections::HashMap<_,_>=vars.iter().enumerate()
                .map(|(s,v)|(v.key.clone(),s)).collect();
            for (s,v) in vars.iter_mut().enumerate() {
                let Some(original)=self.bindings.get(&v.root()).and_then(|b|b.column) else {continue};
                if v.parent.is_some() && !v.field {continue}
                let mut key=v.key.clone();
                key.local=Local::from_usize(original);
                if let Some(&first)=slots.get(&key) {
                    self.evaluations.entry(first).or_default().push(s);
                    v.written=Some(first);
                }
            }
        }
    }

    fn arm_phase(&self,s:&Site)->Option<(usize,Phase)> {
        s.arms.iter().rev().find_map(|&i| {
            let a=&self.arms[i];
            if a.lane.is_some() {return None}
            let phase=match a.pattern {
                Some(p) if contains(p.span,s.span)=>Phase::Binding,
                Some(p) if p.guard.is_some_and(|g|contains(g,s.span))=>Phase::Guard,
                _=>Phase::Body,
            };
            Some((i,phase))
        })
    }

    pub fn separate_introduction(&self,n:Point)->bool {
        self.matched.get(&n).is_some_and(|s|self.bindings[s].several)
    }

    /// A binding with multiple introductions needs the span of its
    /// particular introduction. Otherwise show the entire pattern.
    /// In a guarded arm the move occurs later than the pattern text.
    pub fn operand(&self,n:Point)->Span {
        let site=&self.sites[n];
        if self.separate_introduction(n) {return site.span}
        match self.arm_phase(site) {
            Some((i,Phase::Binding))=>self.arms[i].pattern.unwrap().span,
            _=>site.span,
        }
    }

    /// In `let p: T = e` the pattern and type are written first.
    /// A loan created in e can last through the store, FakeRead
    /// or type check of p, with the span of p or T.
    /// Its end concerns the whole binding. Keep the exact MIR
    /// point and exclude an unrelated let-else body or arm.
    pub fn release_operand(&self, n: Point, made: Option<Point>) -> Span {
        made.and_then(|m|self.initialization(n,m)).unwrap_or_else(||self.operand(n))
    }

    /// One written binding including its input. A pattern in a
    /// separate arm does not enclose the input to the test.
    fn initialization(&self, write:Point, input:Point)->Option<Span> {
        let at=self.sites[write].span;
        let (_, &(binding, init))=self.initializers.range(..=at.lo()).next_back()?;
        (contains(binding,at) && contains(init,self.sites[input].span)).then(||binding.to(init))
    }

    pub fn introduction(&self,write:Point,input:Point)->Option<rustviz_page::plan::Piece> {
        self.matched.get(&write)?;
        if self.separate_introduction(write) {return None}
        self.piece(self.initialization(write,input)?,false)
    }

    pub fn explicit_input(&self,n:Point,piece:rustviz_page::plan::Piece)->bool {
        let Some([lo,hi])=self.forks.expansion(n) else {return false};
        let base=self.file.start_pos.0 as usize;
        (lo as usize)<base+piece.0 && base+piece.1<(hi as usize)
    }

    pub fn edge_jumps(&self)->impl Iterator<Item=(Way,Point,&Site)> {
        self.edge_jumps.iter().enumerate().map(|(i,(e,s))|(*e,self.sites.len()+i,s))
    }
    pub fn anchor(&self,n:Point)->Option<&Site> {
        self.sites.get(n).or_else(||self.edge_jumps.get(n-self.sites.len()).map(|(_,s)|s))
    }

    /// A written jump may lie *between* two locations. Its
    /// position in the drawing is then not a MIR instruction.
    pub fn jump_path(&self,g:&Graph,jump:Point)->(Point,Point) {
        if jump<self.sites.len() {return (jump,jump)}
        let edge=g.edges[self.edge_jumps[jump-self.sites.len()].0];
        (edge.from,edge.to)
    }

    /// A cleanup can start at the jump itself. Only later instructions
    /// inherit that jump from their predecessor.
    pub fn jump_of(&self,n:Point,incoming:Option<Point>)->Option<Point> {
        incoming.or_else(||self.sites[n].jump.map(|_|n))
    }

    pub fn region(&self,n:Point,jump:Option<Point>)->Region {
        if let Some(j)=self.jump_of(n,jump) {return Region::Jump(j)}
        let s=&self.sites[n];
        // A compiler temporary often ends between operands of
        // the same expression. Such a close is part of that work.
        if s.position==Position::ScopeEnd && s.statement.is_none() {return Region::Closing(s.span.hi().0)}
        let Some(id)=s.statement else {return Region::Outside([s.span.lo().0,s.span.hi().0])};
        // An invisible choice made by a library macro belongs to
        // its invocation. There is no arm a reader can point to.
        if let Some(pos)=self.forks.expansion(n) {
            // A written statement nested in an argument has its own
            // entry. Reaching the invocation need not reach it.
            let span=self.ops.written[id.0].span;
            if !(pos[0]<span.lo().0 && span.hi().0<pos[1]) {return Region::Expansion(pos)}
        }
        let arm=self.arm_phase(s);
        // Each operand is evaluated on its own piece of written
        // source. A result following a nested poll or a guard starts
        // only after control has reached that expression.
        Region::Operation(id,arm,[s.span.lo().0,s.span.hi().0])
    }

    /// Introduce an implicit path only within the operation that made
    /// the choice. The following statement has its own conditions.
    /// Inside a written arm its own source identifies the path.
    /// Only an implicit alternative needs a separate introduction.
    pub fn lane(&self,arms:&[usize],at:Point)->Option<Case> {
        self.lane_arm(arms,at).and_then(|id|self.arms[id].lane)
    }

    /// Different decisions can have the same heading. In f(g(x)?)?,
    /// the inner success still allows the outer call to return early.
    pub fn lane_arm(&self,arms:&[usize],at:Point)->Option<usize> {
        let site=self.anchor(at)?;
        for &i in arms.iter().rev() {
            let a=&self.arms[i];
            let Some(case)=a.lane else {
                if a.span.is_empty() {continue;}
                // An arm written inside a macro argument identifies
                // the way to this operand, but introduces no heading.
                return self.forks.argument(at,a.decision).then_some(i);
            };
            let matches = match case {
                Case::LastPass => {
                    // Only steps belonging to this loop's own exit, never an
                    // enclosing outer loop or block whose span contains it.
                    !site.span.is_dummy() && contains(a.decision, site.span)
                }
                Case::EachPass => {
                    // Only on this loop's own header or closing scope, and only
                    // when the CFG proves every pass from this arm reaches `at`.
                    let on_loop = !site.span.is_dummy() && contains(a.decision, site.span)
                        && (site.statement.is_none()
                            || site.statement.is_some_and(|id| contains(self.ops.written[id.0].span, a.decision)));
                    on_loop && self.each_pass_always.contains(&(i, at))
                }
                Case::Success => {
                    // Only within the same statement as this `?` (never an
                    // enclosing block's closing brace), and never inside the
                    // operand/test of a different undecided `?`.
                    let in_op = site.statement.is_some_and(|id| contains(self.ops.written[id.0].span, a.decision))
                        || (site.statement.is_none() && !site.span.is_dummy() && contains(a.decision, site.span));
                    let in_other_try = !site.span.is_dummy() && self.arms.iter().enumerate().any(|(j, other)| {
                        other.lane == Some(Case::Success)
                            && other.group != a.group
                            && !arms.contains(&j)
                            && contains(other.decision, site.span)
                    });
                    in_op && !in_other_try
                }
                Case::Early => {
                    let direct = contains(site.span, a.decision)
                        || site.statement.is_none() && contains(a.decision, site.span);
                    let same = site.statement.is_some_and(|id| contains(self.ops.written[id.0].span, a.decision));
                    direct || same
                }
            };
            if matches {return Some(i)}
        }
        None
    }

    pub fn piece(&self,span:Span,ending:bool)->Option<rustviz_page::plan::Piece> {
        self.written_piece(span.source_callsite(),ending)
    }

    /// MIR can retain the written operand even inside a macro argument.
    /// Use its exact range only if it is part of this invocation, not
    /// a span in the macro body, and does not include the call sign.
    pub fn input_piece(&self,at:Point,call:&super::calls::WrittenCall,input:Span,precise:bool)
        ->Option<rustviz_page::plan::Piece> {
        let expression=call.expression.source_callsite();
        // An expansion may supply its own operands. A token inside
        // the invocation (for instance in a format string) then
        // names the value, not an independently evaluated use.
        if call.expression.from_expansion() &&
            self.forks.expansion(at)==Some([expression.lo().0,expression.hi().0]) {
            return self.written_piece(expression,false)
        }
        let sign=call.spelling().1.source_callsite();
        let single=call.sole.is_some_and(|sole|sole.lo()==input.lo() && sole.hi()==input.hi());
        if (precise || !single) && !input.is_empty() && contains(expression,input)
            && (input.hi()<=sign.lo() || sign.hi()<=input.lo()) {
            return self.written_piece(input,false)
        }
        self.written_piece(expression,false)
    }

    fn written_piece(&self,span:Span,ending:bool)->Option<rustviz_page::plan::Piece> {
        if span.is_dummy() || !self.file.contains(span.lo()) || !self.file.contains(span.hi()) {
            return None;
        }
        let lo=(span.lo()-self.file.start_pos).0 as usize;
        let hi=(span.hi()-self.file.start_pos).0 as usize;
        let start = if ending || lo==hi {
            let text=self.file.src.as_ref()?;
            text.get(..hi)?.char_indices().next_back()?.0
        } else { lo };
        Some(rustviz_page::plan::Piece(self.lexemes.start(start,hi),hi))
    }

    /// Inclusive 1-based source line span of `span` in this body's file.
    pub fn span_rows(&self,span:Span)->Option<(usize,usize)> {
        let span=span.source_callsite();
        if span.is_dummy() || !self.file.contains(span.lo()) || !self.file.contains(span.hi()) {
            return None;
        }
        let first=self.file.lookup_line(self.file.relative_position(span.lo()))?+1;
        let last=self.file.lookup_line(self.file.relative_position(span.hi()))?+1;
        Some((first,last))
    }

    pub fn component(&self,n:Point,index:usize)->Option<Span> {
        let site=self.sites[n].span;
        self.fields.get(&(site.lo(),site.hi(),index)).copied()
            .or_else(|| self.struct_bases.get(&(site.lo(),site.hi())).copied())
    }

    /// The `..base` span when `index` is an unlisted field filled from the
    /// struct-update base rather than an explicit field initializer.
    pub fn struct_base_field(&self,n:Point,index:usize)->Option<Span> {
        let site=self.sites[n].span;
        if self.fields.contains_key(&(site.lo(),site.hi(),index)) { return None; }
        self.struct_bases.get(&(site.lo(),site.hi())).copied()
    }

    pub fn row(&self,n:Point) -> usize {self.anchor(n).unwrap().row}
    pub fn order(&self,root:&Variable)->(usize,BytePos) {(root.row,root.span.lo())}
    pub fn graph_rows(&self)->impl Iterator<Item=(Point,usize,Position,usize,bool)>+'_ {
        self.sites.iter().enumerate().map(|(n,s)|(n,s.row,s.position,s.loop_end,s.jump.is_some()))
    }
    pub fn column_span(&self,v:&Variable)->Span {
        let base=self.bindings.get(&v.root()).map_or(v.span,|b|b.span);
        self.tokens.selected(base,&v.key.projection)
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
    pub fn occurrence(&self,arms:&mut Vec<usize>,at:Point,jump:Option<Point>)->Option<usize> {
        if let Some(n)=jump {*arms=self.anchor(n).unwrap().arms.clone();}
        self.lane_arm(arms,jump.unwrap_or(at))
    }
    /// The branch that a mark on this row speaks of. An introduction
    /// names one. A written arm below its decision has rows of its own.
    pub fn lane_on(&self,arms:&[usize],at:Point,jump:Option<Point>,row:usize)->Option<usize> {
        let mut arms=arms.to_vec();
        self.occurrence(&mut arms,at,jump).filter(|&a|self.arms[a].lane.is_some()).or_else(||
            arms.into_iter().rev().find(|&a| {
                let a=&self.arms[a];
                a.lane.is_none() && !a.span.is_empty() &&
                    self.span_rows(a.decision).is_some_and(|(_,last)|last<row) &&
                    self.span_rows(a.span).is_some_and(|(first,last)|(first..=last).contains(&row))
            }))
    }
    pub fn following(&self,e:Way) -> &BTreeSet<At> {&self.next[e]}
    pub fn visible(&self,e:Way) -> bool {!self.following(e).is_empty()}
    pub fn release(&self,r:&Release)->bool {r.edge.is_some_and(|e|self.visible(e))}

    /// A transition can have a place of its own even when the first
    /// instruction at its destination has no mark. An unwritten arm
    /// has only the decision itself as a place to show its events.
    pub(super) fn entered_arms(&self,g:&Graph,way:Way)->impl DoubleEndedIterator<Item=usize> + '_ {
        let from=&self.sites[g.edges[way].from].arms;
        self.edges[way].iter().copied().filter(move |id|!from.contains(id))
    }

    pub fn entered_arm(&self, g: &Graph, way: Way) -> Option<usize> {
        self.entered_arms(g,way).next_back()
    }

    fn entered(&self, g: &Graph, way: Way) -> Option<&Arm> {
        self.entered_arm(g,way).map(|id| &self.arms[id])
    }

    pub fn entrance(&self,g:&Graph,way:Way) -> usize {
        let Edge {from,to,..}=g.edges[way];
        let Some(a)=self.entered(g,way) else {return self.sites[from].row};
        let at=g.nodes[to].span.source_callsite();
        if a.span.is_empty() {a.row}
        else if contains(a.span,at) {self.sites[to].row}
        else {a.first}
    }

    /// The destination can be a compiler check with the span of a
    /// subexpression of the condition. A release on the incoming
    /// edge is already effective at the start of the alternative.
    pub fn entrance_piece(&self, g: &Graph, way: Way) -> Option<rustviz_page::plan::Piece> {
        let arm = self.entered(g, way)?;
        if arm.span.is_empty() || arm.lane.is_some() { return None; }
        let to = g.edges[way].to;
        let target = self.operand(to);
        let piece = if contains(arm.span, target) && self.sites[to].position != Position::ScopeEnd {
            target
        } else {
            arm.first_statement.or(arm.pattern.map(|p| p.span)).unwrap_or(arm.span)
        };
        self.piece(piece, false)
    }
}

pub(super) struct Surface<'tcx> {
    pub(super) captures:Vec<Capture>,
    fields:BTreeMap<(BytePos,BytePos,usize),Span>,
    struct_bases:BTreeMap<(BytePos,BytePos),Span>,
    initializers: BTreeMap<BytePos, (Span, Span)>,
    choices:forks::Choices,
    /// Anonymous constants can belong to a struct or enum in the HIR.
    /// The body being drawn owns their type results, not the enclosing item.
    types: &'tcx ty::TypeckResults<'tcx>,
    pub(super) calls:calls::Calls,
    pub(super) tokens:tokens::Tokens,
    named: BTreeMap<Slot,Binding>,
    forwarded:BTreeMap<Slot,Slot>,
    tcx: TyCtxt<'tcx>,
    bindings: Vec<Binding>,
    ops: Operations,
    arms: Vec<Arm>,
    jumps: Vec<(Span,Jump,Option<Span>)>,
    loops: Vec<(Span,Option<Span>)>,
    /// Which arm is established by each outcome of a *leaf* test.
    /// Negation may be lowered by exchanging destinations, and a
    /// short-circuit operand sometimes establishes no arm yet.
    tests: Vec<(Span,[Option<usize>;2])>,
    patterns:Vec<(Span,usize)>,
    lets:Vec<(Span,[Option<usize>;2])>,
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
            E::Let(l) => self.lets.push((l.pat.span.source_callsite(),out)),
            _ => self.tests.push((test.span.source_callsite(),out)),
        }
    }
    fn alternatives(&mut self, decision:Span, options:impl IntoIterator<Item=(Span,Option<Case>)>) {
        let row=self.start(decision);
        let group=self.arms.len();
        for (span,lane) in options {
            self.arms.push(Arm {group,pattern:None,declaration:None,first_statement:None,span:span.source_callsite(),decision:decision.source_callsite(),
                row,first:self.start(span),last:self.end(span),end:self.end(decision),lane});
        }
    }
}

impl<'tcx> Visitor<'tcx> for Surface<'tcx> {
    fn visit_block(&mut self, b:&'tcx hir::Block<'tcx>) {
        self.block(b);
        intravisit::walk_block(self,b);
    }
    fn visit_local(&mut self, l: &'tcx hir::LetStmt<'tcx>) {
        if l.els.is_some() {self.choices.insert(l.span,l.pat.span,ForkKind::LetElse);}
        if let Some(init) = l.init { self.initializer(l.pat.span, init.span); }
        let prev = self.local.replace(l);
        // The successful arm of a refutable binding is the pattern
        // store. It has no block of its own. Its other arm diverges,
        // so the next statement is reached only through this store.
        if let (Some(other), Some(init)) = (l.els.filter(|_|expansion(l.span).is_none()), l.init) {
            let decision = l.span.with_hi(init.span.hi());
            self.patterns.push((l.pat.span.source_callsite(),self.arms.len()));
            let id=self.arms.len();
            self.alternatives(decision,[(other.span,None),(l.pat.span,None)]);
            self.arms[id].declaration=Some(l.span.source_callsite());
        }
        intravisit::walk_local(self,l);
        self.local = prev;
    }
    fn visit_pat(&mut self, p: &'tcx hir::Pat<'tcx>) {
        if let PatKind::Or(_)=p.kind {self.choices.insert(p.span,p.span,ForkKind::OrPattern);}
        if let PatKind::Binding(_,id,ident,_) = p.kind {
            if !written_identifier(self.tcx,ident) {return intravisit::walk_pat(self,p);}
            self.tokens.binding(id,ident);
            let local=self.local.filter(|l| contains(l.pat.span,p.span));
            let init=local.and_then(|l|l.init);
            let visible_from=init.map_or(0,|e| self.end(e.span));
            self.bindings.push(Binding { id, column:None, pattern:p.span, several:false, name: ident.name.to_string(), span: ident.span,
                visible_from, uninitialized:local.is_some() && init.is_none() });
        }
        intravisit::walk_pat(self,p);
    }
    fn visit_expr(&mut self, e: &'tcx hir::Expr<'tcx>) {
        self.choices.expression(e);
        // MIR omits constants from its place operands and writes
        // operands in field order. HIR names the source for each
        // component even with shorthand or reordered fields.
        let expr=e.span.source_callsite();
        let key=|i|(expr.lo(),expr.hi(),i);
        match e.kind {
            E::Let(l) => self.initializer(l.pat.span, l.init.span),
            E::Struct(_,fields,tail)=>{
                for field in fields {
                    if let Some(index)=self.types.opt_field_index(field.hir_id) {
                        self.fields.insert(key(index.index()),field.span.source_callsite());
                    }
                }
                if let hir::StructTailExpr::Base(base)=tail {
                    self.struct_bases.insert((expr.lo(),expr.hi()),base.span.source_callsite());
                }
            }
            E::Tup(fields)=>for (i,field) in fields.iter().enumerate() {
                self.fields.insert(key(i),field.span.source_callsite());
            }
            _=>{}
        }
        self.calls.record(self.tcx,self.types,e);
        self.tokens.expression(self.tcx,self.types,e);
        match e.kind {
            E::If(test, yes, no) if expansion(e.span).is_none() => {
                let test = test.peel_drop_temps();
                // The implicit `else { break }` of a while has the
                // *whole loop* as its span. It contains no user code.
                let other = no.map(|n| n.span.source_callsite()).filter(|&s|
                    !contains(s,test.span.source_callsite()) && !contains(s,yes.span.source_callsite()))
                    .unwrap_or_else(|| yes.span.shrink_to_hi());
                let id=self.arms.len();
                self.alternatives(test.span,[(yes.span,None),(other,None)]);
                self.boolean(test,[Some(id+1),Some(id)]);
            }
            E::Binary(op, a, b) if matches!(op.node, hir::BinOpKind::And | hir::BinOpKind::Or)
                && expansion(e.span).is_none() => {
                let yes=op.node==hir::BinOpKind::And;
                let id=self.arms.len();
                self.alternatives(a.span,[(b.span,None)]);
                let mut choices=[None,None];
                choices[usize::from(yes)]=Some(id);
                self.boolean(a,choices);
            }
            E::Match(test, arms, MatchSource::Normal | MatchSource::Postfix) if expansion(e.span).is_none() => {
                let start=self.arms.len();
                self.alternatives(test.span,arms.iter().map(|a|(a.span,None)));
                for (i,a) in arms.iter().enumerate() {
                    if let Some(g)=a.guard {self.boolean(g,[None,Some(start+i)]);}
                    self.arms[start+i].pattern=Some(Pattern {span:a.pat.span.source_callsite(),
                        guard:a.guard.map(|g|g.span.source_callsite()),body:a.body.span.source_callsite(),
                        direct:matches!(a.body.kind,E::Continue(_)|E::Break(_,None)|E::Ret(None))});
                }
            }
            E::Match(test, arms, MatchSource::TryDesugar(_)) if arms.len() == 2 => {
                self.alternatives(test.span,vec![(arms[0].span,Some(Case::Early)),(arms[1].span,Some(Case::Success))]);
            }
            E::Match(test, arms, MatchSource::ForLoopDesugar) if arms.len() == 2 => {
                self.alternatives(test.span,vec![(arms[0].span,Some(Case::LastPass)),(arms[1].body.span,Some(Case::EachPass))]);
            }
            E::Loop(_,_,kind,test) => {
                let head=matches!(kind,hir::LoopSource::While|hir::LoopSource::ForLoop).then_some(test);
                self.loops.push((e.span.source_callsite(),head));
            }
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
        intravisit::walk_expr(self,e);
    }
}

impl Surface<'_> {
    fn initializer(&mut self, pat: Span, init: Span) {
        let (pat, init) = (pat.source_callsite(), init.source_callsite());
        if pat.hi() <= init.lo() && !pat.is_empty() && !init.is_empty() {
            self.initializers.insert(pat.lo(), (pat.until(init), init));
        }
    }

    fn site(&self,map:&Lowering<'_,'_>,n:Point) -> Site {
        let (g,steps)=(map.graph,map.steps);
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
            position == Position::Code && size(a.span)>0 && size(at)>0 && contains(a.span,at) && a.lane.is_none()
        ).map(|(id,_)| id).collect();
        arms.sort_by_key(|&i| std::cmp::Reverse(size(self.arms[i].span)));
        // The compiler records the whole test, including the
        // pattern. Its last instruction can name a token before
        // the call whose result it examines.
        let scope=self.loops.iter().enumerate().filter(|&(_, &(s,_))|contains(s,at))
            .min_by_key(|(_, (s,_))|size(*s));
        let loop_end=scope.map_or(0,|(_, &(s,_))|self.end(s));
        let test_of=scope.and_then(|(id,&(_,test))|contains(test?,at).then_some(id));
        let exit = self.jumps.iter().filter(|&&(s,kind,_)| kind != Jump::Residual && contains(s,at) &&
            q.after.iter().any(|&e| {
                let dest = g.edges[e].to;
                !contains(s,g.nodes[dest].span.source_callsite()) || g.edges[e].again
            }) && (position==Position::Code || map.entered(&self.arms,s,n))
        ).min_by_key(|&&(s,_,_)| size(s));
        let jump=exit.map(|a|a.1);
        let target=exit.and_then(|a|a.2);
        let generated=Written::at(q.span);
        let invocation=if generated==Written::Macro {Some(at)} else {None};
        Site { span:exit.map_or(at,|j|j.0), statement:None, invocation, row: q.row, position: if jump.is_some() { Position::Code } else { position },
               generated, loop_end, test_of, jump, target, arms }
    }

    fn outcome(&self,at:Span,yes:bool)->Option<usize> {
        self.tests.iter().filter_map(|&(span,out)| {
            if !contains(span,at) && !contains(at,span) { return None; }
            Some((size(span).abs_diff(size(at)),out[usize::from(yes)]?))
        }).min_by_key(|&(d,_)|d).map(|(_,i)|i)
    }

    /// The arms made by rustc for a try, a loop or an await can have
    /// identical spans. Ask for the enum discriminant tested by SwitchInt.
    fn edge_arm<'tcx>(&self, tcx: TyCtxt<'tcx>, b: &Body<'tcx>, g: &Graph, edge: Edge) -> Option<Choice> {
        let block = &b[g.at(edge.from).block];
        let mir::TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else { return None };
        let to = g.at(edge.to).block;
        let at = g.nodes[edge.from].span.source_callsite();
        let into = g.nodes[edge.to].span.source_callsite();
        if into.is_empty() && !into.is_dummy() {
            if let Some((id,_))=self.arms.iter().enumerate().find(|(_,arm)|
                arm.span.is_empty() && arm.span.lo()==into.lo() && contains(arm.decision,at)) {
                return Some(Choice::Arm(id))
            }
        }
        // The failed pattern of a refutable binding can lead directly
        // to the cleanup of an outer scope. Rustc keeps the successful
        // edge at the pattern, even when its other edge has no code.
        if let Some(&(pat,id))=self.patterns.iter().find(|(p,_)|p.lo()==at.lo() && p.hi()==at.hi()) {
            if !contains(self.arms[id].decision,into) && g.nodes[edge.from].after.len()==2 &&
                g.nodes[edge.from].after.iter().any(|&w|contains(pat,g.nodes[g.edges[w].to].span.source_callsite())) {
                return Some(Choice::Arm(id))
            }
        }
        if let Some(&(_,out))=self.lets.iter().find(|(s,_)|at.lo()==s.lo() && at.hi()==s.hi()) {
            // A successful candidate goes through rustc's real
            // pattern edge. The opposite edge skips its bindings.
            let accepts=|dest| {
                let start=g.at(dest).block;
                let s=b[start].terminator().source_info.span.source_callsite();
                contains(at,s) && matches!(b[start].terminator().kind,mir::TerminatorKind::FalseEdge{..})
            };
            if g.nodes[edge.from].after.len()==2 &&
                g.nodes[edge.from].after.iter().any(|&w| accepts(g.edges[w].to)) {
                return out[usize::from(accepts(edge.to))].map(Choice::Body)
            }
        }
        if discr.ty(b,tcx).is_bool() {
            let yes = targets.target_for_value(1) == to;
            if targets.target_for_value(0)==targets.target_for_value(1) { return None; }
            return self.outcome(at,yes).map(|i|
                if self.arms[i].pattern.is_some() {Choice::Body(i)} else {Choice::Arm(i)});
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
            let expected=match (name.as_str(),a.lane) {
                ("Break",Some(Case::Early))|("Continue",Some(Case::Success))=>Written::Try,
                ("Some",Some(Case::EachPass))|("None",Some(Case::LastPass))=>Written::For,
                _=>return false,
            };
            contains(at,a.decision) || source==expected && contains(a.decision,at)
        }).min_by_key(|(_,a)| size(a.decision).abs_diff(size(at))).map(|(i,_)|Choice::Arm(i))
    }

    /// Give each binding one spelling before any projections,
    /// events or captions are made. Equal names in disjoint scopes
    /// may have the same HIR spelling but occupy different columns.
    pub(super) fn headings(&mut self,vars:&mut [Variable],cache:&super::names::BindingNameCache,
                           mut apart:impl FnMut(&[Slot])->bool) {
        use super::names::{display_text,numbered_name,written_name};
        let mut order:Vec<_>=vars.iter().enumerate().filter_map(|(s,v)| {
            let written=self.named.contains_key(&s) || v.static_def.is_some() || v.captured==Some(s);
            written.then_some((v.row,v.span.lo(),s))
        }).collect();
        order.sort_unstable();
        let mut used=BTreeSet::new();
        let mut items=std::collections::HashMap::<_,String>::new();
        let mut families=std::collections::HashMap::<_,Vec<Slot>>::new();
        if self.arms.iter().any(|a|a.pattern.is_some_and(|p|p.guard.is_some())) {
            for (&s,b) in &self.named {families.entry(b.id).or_default().push(s);}
        }
        let mut declarations=std::collections::HashMap::<_,(Slot,String)>::new();
        for (_,_,s) in order {
            let v=&mut vars[s];
            // Each access can have a fresh MIR address. Only a distinct
            // item shadows the name, even for fields of the static.
            if let Some(name)=v.static_def.and_then(|id|items.get(&id)) {
                v.name.text=name.clone();
                continue;
            }
            // One guard body may be lowered more than once. A
            // repeated local names the same HIR declaration. A macro
            // can give two different declarations a single span.
            if let Some(b)=self.named.get_mut(&s) {
                if let Some(&(first,ref name))=declarations.get(&b.id) {
                    v.name.text=name.clone();
                    b.column=Some(first);
                    continue;
                }
            }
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
            if let Some(id)=v.static_def {items.insert(id,spelling.clone());}
            if let Some(b)=self.named.get(&s) {
                if families.remove(&b.id).is_some_and(|group|group.len()>1 &&
                    self.arms.iter().any(|a|a.pattern.and_then(|p|p.guard).is_some_and(|g|contains(g,b.span))) &&
                    !self.bindings.iter().any(|other|other.id!=b.id && other.span==b.span) && apart(&group)) {
                    declarations.insert(b.id,(s,spelling.clone()));
                }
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
        cache:&super::names::BindingNameCache)->Declaration {
        let span=decl.source_info.span;
        let mut spans=vec![span];
        let mut pattern=None;
        let guard_of=match decl.local_info() {
            mir::LocalInfo::User(mir::BindingForm::RefForGuard(bound))=>Some(*bound),
            mir::LocalInfo::User(mir::BindingForm::Var(form))=>{
                spans.extend(form.introductions.iter().map(|i|i.span));
                pattern=Some((form.pat_span,form.introductions.len()>1));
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
        if let Some(b)=binding {
            let mut named=b.clone();
            if let Some((pat,several))=pattern {named.pattern=pat;named.several=several;}
            self.named.insert(local.index(),named);
        }
        let generated=if implicit {
            spans.into_iter().map(Written::at).find(|&s|s!=Written::User).unwrap_or(Written::User)
        } else {Written::User};
        Declaration {row:row(self.tcx,span),generated,implicit,guard_of}
    }
}

pub(super) fn surface(tcx:TyCtxt<'_>,d:LocalDefId)->Surface<'_> {
    let mut syntax=Surface {captures:vec![],fields:Default::default(),struct_bases:Default::default(),initializers:BTreeMap::new(),choices:Default::default(),types:tcx.typeck(d),tokens:Default::default(),calls:Default::default(),tcx,named:BTreeMap::new(),forwarded:BTreeMap::new(),ops:Operations::default(),arms:vec![],
        jumps:vec![],loops:vec![],tests:vec![],patterns:vec![],lets:vec![],bindings:vec![],local:None};
    syntax.visit_body(tcx.hir_body_owned_by(d));
    // A gap reaching from the opening brace to a statement has
    // that statement at its right edge. A selection may lead first
    // to compiler cleanup whose span is still in the condition.
    let starts=syntax.ops.cuts.iter().filter(|c| c.left.is_none())
        .filter_map(|c| Some(((c.block.lo(),c.block.hi()), (c.last, syntax.ops.written[c.right?.0].span))))
        .collect::<BTreeMap<_,_>>();
    for arm in &mut syntax.arms {
        if let Some(&(row, span))=starts.get(&(arm.span.lo(),arm.span.hi())) {
            arm.first = row;
            arm.first_statement = Some(span);
        }
    }
    syntax
}

pub(super) fn read<'tcx>(mut syntax:Surface<'tcx>, d: LocalDefId, b: &Body<'tcx>,
                          g: &Graph, vars: &mut [Variable], steps: &[Step], sources:&Sources<'tcx>) -> BodySource {
    let names=&sources.names;
    let tcx=syntax.tcx;
    let body=tcx.hir_body_owned_by(d);
    let closure = tcx.is_closure_like(d.to_def_id());
    let coroutine = b.coroutine.is_some();
    let span = tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(d)).source_callsite();
    let first = syntax.start(tcx.def_span(d));
    let last = first.max(syntax.end(span)).max(syntax.end(body.value.span));
    let frame=(closure && !coroutine).then(||{
        let at=match body.value.kind {
            hir::ExprKind::Block(block,_)=>block.stmts.first().map(|s|s.span).or(block.expr.map(|e|e.span)),
            _=>Some(body.value.span),
        };
        let begin=if body.params.is_empty() { at.map_or(first,|s|first.max(syntax.start(s))) } else {first};
        let id=tcx.local_def_id_to_hir_id(d);
        use rustviz_words::ClosureBody;
        let owner=match tcx.parent_hir_node(id) {
            hir::Node::LetStmt(l) if l.init.is_some_and(|e|e.hir_id==id)
                && matches!(l.pat.kind,hir::PatKind::Binding(..))=>{
                    let label=names.binding_name(&tcx,l.pat.hir_id);
                    ClosureBody::Named(Name::from(names::display_text(&label)))
                }
            hir::Node::Expr(e)=>calls::recipient(tcx,syntax.types,e,id)
                .map_or(ClosureBody::Anonymous,ClosureBody::Passed),
            _=>ClosureBody::Anonymous,
        };
        Closure {first:begin,last:begin.max(syntax.end(body.value.span)),span:body.value.span,
            body:owner,captures:std::mem::take(&mut syntax.captures)}
    });
    let bindings=std::mem::take(&mut syntax.named);
    let matched=steps.iter().enumerate().filter_map(|(n,step)| {
        let s=step.dest()?;
        let binding=bindings.get(&s)?;
        contains(binding.pattern,g.nodes[n].span).then_some((n,s))
    }).collect();
    let parameters=steps.iter().enumerate().filter_map(|(n,step)| {
        let field=*syntax.forwarded.get(&step.dest()?)?;
        step.inputs().any(|u|u.slot==field && matches!(u.op,Operation::Move|Operation::Copy)).then_some(n)
    }).collect();
    let map=Lowering::new(tcx,b,g,steps,vars,&bindings,&syntax.ops);
    let mut sites: Vec<_> = (0..steps.len()).map(|n| syntax.site(&map,n)).collect();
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
    // A gap can precede several instructions on the very same
    // way. The line may keep any of their edges after contraction.
    // Give every uninterrupted run of edges a common identity.
    syntax.ops.segment=(0..g.edges.len()).collect();
    let mut entry:Vec<_>=(0..sites.len()).collect();
    for &n in g.order.iter().rev() {
        if sites[n].position==Position::Code {continue}
        if let [e]=g.nodes[n].after[..] {
            let edge=g.edges[e];
            if !edge.again && g.nodes[edge.to].before.len()==1 {entry[n]=entry[edge.to];}
        }
    }
    let mut selection=Selection::default();
    for &n in &g.order {
        let node = &g.nodes[n];
        if let ([a],[b])=(&node.before[..],&node.after[..]) {
            if !g.edges[*a].again && !g.edges[*b].again {
                syntax.ops.segment[*b]=syntax.ops.segment[*a];
            }
        }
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
            match arm.lane {
                Some(Case::EachPass | Case::LastPass) => at.is_dummy() || contains(arm.decision, at),
                Some(Case::Early | Case::Success) => true,
                None => !matches!(sites[n].position,Position::Code)
                    || syntax.arms.get(arm.group+1).is_some_and(|other| other.group==arm.group)
                    || contains(arm.span,at),
            }
        });
        for &id in &sites[n].arms { append(&mut arms,id); }
        if arms.iter().any(|&i| syntax.arms[i].lane == Some(Case::Early)) &&
            steps[n].dest() == Some(0) {
            sites[n].jump = Some(Jump::Residual);
        }
        sites[n].arms = arms;
        for &e in &node.after {
            let edge = g.edges[e];
            let mut labels = sites[n].arms.clone();
            if node.after.len() > 1 {
                match syntax.edge_arm(tcx,b,g,edge) {
                    Some(Choice::Arm(i))=>{
                        selection.entry(i).or_default().push(e);
                        append(&mut labels,i);
                    }
                    Some(Choice::Body(i))=>selection.entry(i).or_default().push(e),
                    None=>{}
                }
                if !edge.again && g.nodes[edge.to].before.len()==1 {
                    for &id in &sites[entry[edge.to]].arms { append(&mut labels,id); }
                }
            } else if steps[n].form==Form::Branch {
                // Graph edges describe transfers between different
                // points. Two outcomes can share one such transfer
                // when neither arm needs its own instruction.
                if matches!(&b[node.at.block].terminator().kind,mir::TerminatorKind::SwitchInt{discr,targets}
                    if discr.ty(b,tcx).is_bool() && targets.target_for_value(0)==targets.target_for_value(1)) {
                    for yes in [false,true] {
                        if let Some(id)=syntax.outcome(at,yes) {selection.entry(id).or_default().push(e);}
                    }
                }
            }
            edges[e] = labels;
        }
    }
    let tail=|sites:&[Site],n:Point,site:&Site,ways:&[Way],tails:&mut Vec<(Point,Point)>| {
        g.visit(ways.iter().filter(|&&e| !g.edges[e].again).map(|&e| g.edges[e].to),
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
        if site.jump.is_some() {tail(&sites,n,site,&g.nodes[n].after,&mut tails);}
    }
    syntax.ops.entries(&map,&mut sites,&syntax.arms);
    syntax.ops.block_ends(&map,&mut sites);
    syntax.ops.empty_statements(&map,&sites,&syntax.arms,&edges,&selection,&syntax.jumps,&tails);
    let (gaps,insertions,boundaries)=syntax.ops.index(&map);
    // A direct jump may lower to no instruction at all. Its entry gap
    // points straight at the cleanup. Keep the jump's written position
    // and its own tail, just as for a jump with an instruction.
    let mut transfers=BTreeMap::new();
    let mut record=|n:Point,ways:&BTreeSet<Way>,transfer| {
        for &e in &g.nodes[n].before {
            if ways.contains(&e) {
                transfers.entry(e).and_modify(|x|*x=None).or_insert(Some(transfer));
            }
        }
    };
    // An unbraced arm consisting of a direct jump has no block gap.
    // It has the very same selection and binding boundary as a block.
    for (id,a) in syntax.arms.iter().enumerate() {
        let Some(p)=a.pattern.filter(|p|p.direct) else {continue};
        let Some(&(jump,kind,target))=syntax.jumps.iter().find(|(s,_,_)|*s==p.body) else {continue};
        if sites.iter().any(|s|s.jump==Some(kind) && s.span==jump) {continue}
        let ways=map.body_inputs(id,&syntax.arms,p.body,&edges,&sites,&selection);
        for n in ways.iter().map(|&w|g.edges[w].to).collect::<BTreeSet<_>>() {
            record(n,&ways,(jump,kind,target,Some(id),None));
        }
    }
    for (i,stmt) in syntax.ops.written.iter().enumerate() {
        if !stmt.points.is_empty() {continue;}
        let Some(&(jump,kind,target))=syntax.jumps.iter().find(|(s,_,_)|contains(stmt.span,*s)) else {continue};
        let gap=&syntax.ops.cuts[stmt.before.0];
        for &n in &gap.points {
            record(n,&gap.ways,(jump,kind,target,None,Some(StatementId(i))));
        }
    }
    let mut edge_jumps=Vec::new();
    for (&e,&transfer) in &transfers {
        let Some((jump,kind,target,arm,statement))=transfer else {continue};
        let n=g.edges[e].to;
        if sites[n].jump.is_some() || sites[n].position==Position::Code {continue;}
        // Only a unanimous entry can name the destination. Otherwise
        // the selected edge starts this particular visit to the tail.
        let shared=g.nodes[n].before.iter().any(|w|transfers.get(w)!=Some(&transfer));
        let mut site=sites[n].clone();
        if shared {
            site.statement=statement;
            site.arms=edges[e].clone();
            if let Some(id)=statement {
                for &a in &syntax.ops.written[id.0].arms {append(&mut site.arms,a);}
            }
        }
        if let Some(id)=arm {append(&mut site.arms,id);}
        site.row=syntax.start(jump);
        site.span=jump;
        site.position=Position::Code;
        site.jump=Some(kind);
        site.target=target;
        if shared {
            if g.edges[e].again {continue;}
            let at=sites.len()+edge_jumps.len();
            let before=tails.len();
            tail(&sites,at,&site,&[e],&mut tails);
            if tails.len()>before {edge_jumps.push((e,site));}
        } else {
            sites[n]=site;
            tail(&sites,n,&sites[n],&g.nodes[n].after,&mut tails);
        }
    }
    let next=syntax.ops.first_gaps(g);
    let mut targets=destinations::Targets::default();
    for (n,site) in sites.iter_mut().enumerate() {
        // A call consumes the completed arguments. In a method
        // chain the start of the MIR span can be the receiver of the
        // *first* call. This instruction is the end of its own call.
        if let Some(call)=steps[n].call.as_ref().filter(|c|!c.generated && !c.operator) {
            if let Some(syntax_call)=&call.written {
                if site.position==Position::Code && site.jump.is_none() {
                    site.span=syntax_call.span.source_callsite();
                    site.row=syntax.end(syntax_call.span);
                }
            }
        }
        // A struct update fills its unlisted fields from `..base`, which
        // executes after the explicit fields on `base`'s line.
        if steps[n].form==Form::Aggregate {
            let s=site.span.source_callsite();
            if let Some(&base)=syntax.struct_bases.get(&(s.lo(),s.hi())) {
                site.row=syntax.end(base);
            }
        }
        // A replacement happens after evaluating this assignment's
        // right side. Its enclosing statement may contain other arms
        // and other assignments, each with its own place.
        if steps[n].form==Form::Replace {
            let scope=b.source_info(g.at(n)).scope;
            if let Some((assignment,left))=map.assignment[scope.index()] {
                site.span=assignment;
                site.row=syntax.end(assignment);
                targets.record(&map,n,left);
            }
        } else if steps[n].form==Form::Assign {
            let scope=b.source_info(g.at(n)).scope;
            if let Some((assignment,left))=map.assignment[scope.index()] {
                targets.record_write(&map,n,assignment,left);
            }
        }
        // The span of an enclosing scope can start at the declaration
        // itself. A close is at the far end, unless a jump took us out.
        if site.position==Position::ScopeEnd {
            site.row=syntax.end(map.spans[n]);
        }
        site.row=site.row.clamp(first.max(1),last.max(1));
    }
    let (retries,repeated)=map.retries(&syntax.arms,&bindings);
    let (receivers,write_targets)=targets.name(&syntax,vars,&bindings);
    let file=tcx.sess.source_map().lookup_source_file(span.lo());
    let mut skipped=BTreeSet::new();
    if !names.skip_rows.is_empty() {
        let table=names.body_binding_names(&tcx,d);
        let roots=bindings.iter().map(|(&s,b)|(s,b.id)).chain(syntax.tokens.captured_bindings());
        skipped.extend(roots.filter_map(|(s,id)|table.skipped.contains(&id).then_some(s)));
    }
    let mut source=BodySource {lexemes:sources.lexemes(&file),file,skipped,evaluations:BTreeMap::new(),retries,repeated,receivers,write_targets,fields:syntax.fields,struct_bases:syntax.struct_bases,initializers:syntax.initializers,forks:Forks::new(b,&syntax.choices,g,&sites),tokens:syntax.tokens, frame, ops:syntax.ops, next, cleanup:Default::default(), span, first, last, gaps, insertions, boundaries, bindings, parameters, matched, sites, edge_jumps, arms: syntax.arms, edges, tails, each_pass_always: BTreeSet::new() };
    // Prune `Case::Success` from nodes, edge jumps, and edges outside its
    // statement, so a finished `?` never leaks into subsequent statements
    // or enclosing braces.
    let keeps_success = |source: &BodySource, site: &Site, a: usize| -> bool {
        let arm = &source.arms[a];
        if arm.lane != Some(Case::Success) { return true; }
        site.statement.is_some_and(|id| contains(source.ops.written[id.0].span, arm.decision))
            || (!site.span.is_dummy() && contains(arm.decision, site.span))
    };
    for n in 0..source.sites.len() {
        let kept: Vec<usize> = source.sites[n].arms.iter().copied()
            .filter(|&a| keeps_success(&source, &source.sites[n], a)).collect();
        source.sites[n].arms = kept;
    }
    for i in 0..source.edge_jumps.len() {
        let kept: Vec<usize> = source.edge_jumps[i].1.arms.iter().copied()
            .filter(|&a| keeps_success(&source, &source.edge_jumps[i].1, a)).collect();
        source.edge_jumps[i].1.arms = kept;
    }
    for e in 0..source.edges.len() {
        let from = g.edges[e].from;
        let kept: Vec<usize> = source.edges[e].iter().copied()
            .filter(|&a| keeps_success(&source, &source.sites[from], a)).collect();
        source.edges[e] = kept;
    }
    source.cleanup=entrances(g,&source);
    source.each_pass_always=each_pass_coverage(g,&source,&selection);
    source
}

/// For each `Case::EachPass` arm, compute the exact set of CFG nodes that
/// every pass starting from `selection[arm]` must visit before looping back
/// to the test or leaving the loop (and that are not shared with a jump tail).
fn each_pass_coverage(g: &Graph, source: &BodySource, selection: &Selection) -> BTreeSet<(usize, Point)> {
    let mut covered = BTreeSet::new();
    let n_nodes = g.nodes.len();
    for (arm_id, arm) in source.arms.iter().enumerate() {
        if arm.lane != Some(Case::EachPass) { continue; }
        let Some(starts) = selection.get(&arm_id) else { continue };
        if starts.is_empty() { continue; }
        let heads: BTreeSet<Point> = starts.iter().map(|&e| g.edges[e].from).collect();
        for &h in &heads {
            covered.insert((arm_id, h));
        }
        let is_pass_end = |m: Point| -> bool {
            if heads.contains(&m) || g.nodes[m].after.is_empty() {
                return true;
            }
            let sp = g.nodes[m].span.source_callsite();
            !sp.is_dummy() && !contains(arm.decision, sp)
        };
        for n in 0..n_nodes {
            if heads.contains(&n) || !source.sites[n].arms.contains(&arm_id) {
                continue;
            }
            let site = &source.sites[n];
            let on_loop = !site.span.is_dummy() && contains(arm.decision, site.span)
                && (site.statement.is_none()
                    || site.statement.is_some_and(|id| contains(source.ops.written[id.0].span, arm.decision)));
            if !on_loop { continue; }
            if source.cleanup.get(&n).is_some_and(|m| m.keys().any(|j| j.is_some())) {
                continue;
            }
            // BFS from every entry edge of this arm without crossing `n`.
            // If any pass can return to `heads` or exit the loop without
            // visiting `n`, then `n` does not happen on every pass.
            let mut seen = vec![false; n_nodes];
            let mut queue = std::collections::VecDeque::new();
            let mut bypassed = false;
            for &e in starts {
                let to = g.edges[e].to;
                if to != n && !seen[to] {
                    seen[to] = true;
                    queue.push_back(to);
                }
            }
            while let Some(m) = queue.pop_front() {
                if is_pass_end(m) {
                    bypassed = true;
                    break;
                }
                for &e in &g.nodes[m].after {
                    let to = g.edges[e].to;
                    if to != n && !seen[to] {
                        seen[to] = true;
                        queue.push_back(to);
                    }
                }
            }
            if !bypassed {
                covered.insert((arm_id, n));
            }
        }
    }
    covered
}

// A gap belongs to a written block. The exit of one statement and
// the entry to the next share it, even when their line numbers agree.
// The block of a lowered expression (for example a tuple assignment)
// has no braces in the source and contributes no gaps.

#[derive(Clone,Copy,Debug,PartialEq,Eq,PartialOrd,Ord,Serialize)]
pub(crate) struct StatementId(pub usize);

#[derive(Debug)]
pub(crate) struct Statement {
    pub span:Span,
    pub end:usize,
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
    /// Outermost operation. Its receipt can be supplied by
    /// distinct operands with their own nested operations.
    pub enclosing:Vec<Option<StatementId>>,
    /// Instructions from which every path diverges before the
    /// given statement can finish, including nested operands.
    pub failed:BTreeSet<(StatementId,Point)>,
    pub cuts:Vec<Gap>,
    /// Only the gaps with room for a vertical piece have a row. Others
    /// still participate in lifetimes, routes, and visibility of exits.
    lines:BTreeMap<usize,GapId>,
    /// Incoming edges of written gaps, including gaps with no
    /// space for a stroke in this formatting of the program.
    stops:BTreeSet<Way>,
    /// A release can ask about the same gap on two dots and an arrow.
    connections:std::cell::RefCell<BTreeMap<(At,At),bool>>,
    /// First way since the last decision, join, or back edge.
    segment:Vec<Way>,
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
            self.ops.written.push(Statement {span:region,end:self.end(region),before,after:None,points:vec![],arms:vec![],exits:vec![]});
            self.ops.cuts.push(Gap {block,first:above+1,last,left,right:Some(right),points:BTreeSet::new(),ways:BTreeSet::new(),analysis:vec![],tail:false,result:None});
            above=above.max(self.end(region));
            left=Some(right);
        }
        // A tail supplies the value of this block. A following statement
        // is possible only if the result is unit.
        if let Some(expr)=value {
            if !self.types.expr_ty_adjusted(expr).is_unit() {return}
        }
        let last=self.end(block);
        if let Some(StatementId(i))=left {self.ops.written[i].after=Some(GapId(self.ops.cuts.len()));}
        self.ops.cuts.push(Gap {block,first:above+1,last,left,right:None,points:BTreeSet::new(),ways:BTreeSet::new(),analysis:vec![],tail:tail.is_some(),result});
    }
}

/// A visit is identified by an instruction and what has happened
/// since entry into this evaluation. Revisiting the same instruction
/// before and after a write is significant even on a back edge.
impl Table {
    pub fn exactly_once(&self,id:StatementId,events:&[Point])->bool {
        let op=&self.source.ops.written[id.0];
        let entry=&self.source.ops.cuts[op.before.0].points;
        let inside=|p|op.points.binary_search(&p).is_ok();
        if events.is_empty() || entry.is_empty() || !entry.iter().copied().all(inside) {return false}
        let hits=events.iter().copied().collect::<BTreeSet<_>>();
        if hits.len()!=events.len() {return false}
        let mut work=entry.iter().map(|&n|(n,false)).collect::<Vec<_>>();
        let mut seen=BTreeSet::new();
        let mut exit=false;
        while let Some((n,mut written))=work.pop() {
            if !seen.insert((n,written)) {continue}
            budget::Work::Graph.charge(1);
            if hits.contains(&n) {
                if written {return false}
                written=true;
            }
            let edges=&self.graph.nodes[n].after;
            if edges.is_empty() {
                if !written {return false}
                exit=true;
            }
            for &w in edges {
                let to=self.graph.edges[w].to;
                if inside(to) {work.push((to,written));}
                else {
                    if !written {return false}
                    exit=true;
                }
            }
        }
        exit && hits.iter().all(|&n|seen.contains(&(n,false)))
    }
}

impl Operations {
    pub fn separates(&self,e:Way)->bool {self.stops.contains(&e)}

    /// Can this occurrence reach this entrance of the painted gap?
    /// A loop can finish at its next test. Choosing a different way
    /// out of the same decision on a later visit does not count.
    pub fn reaches(&self,g:&Graph,from:At,gap:At)->bool {
        *self.connections.borrow_mut().entry((from,gap)).or_insert_with(|| {
            let enters=|e:Way|match gap {
                At::Before(n)=>g.edges[e].to==n,
                At::Along(w)=>e==w,
                At::Entering(id,n)=>g.edges[e].to==n && self.cuts[id.0].ways.contains(&e),
            };
            if from==gap || from.way().is_some_and(enters) {return true}
            let mut found=false;
            g.visit([g.point(from)],Direction::Forward,true,|p| {
                if from.way().is_some_and(|e|g.edges[e].from==p) {return false}
                found|=g.nodes[p].after.iter().copied().any(enters);
                !found
            });
            found
        })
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
    pub fn opening(&self,g:&Graph,row:usize,edges:&BTreeSet<Way>,on:&[Interval]) -> Opening {
        let Some(id)=self.lines.get(&row) else {return Opening::Inside};
        let gap=&self.cuts[id.0];
        let through=|n:Point|g.nodes[n].before.iter().any(|e|gap.ways.contains(e) && edges.contains(e));
        // An earlier edge cannot stand in for a continuation
        // beyond the end of this column. A conflict can end a
        // reference even on a straight path with no branch.
        let on_way=|n:Point|g.nodes[n].before.iter().any(|e|gap.ways.contains(e) &&
            on[*e].tenure==Tenure::Within &&
            edges.iter().any(|&k|self.segment.get(k)==Some(&self.segment[*e])));
        // Even a unique insertion point can belong to another
        // arm. A stroke on its sibling must not show a reference
        // that already ended on every way into this gap.
        let here=|n:Point,how| {
            let mut inputs=g.nodes[n].before.iter().filter(|e|gap.ways.contains(e));
            if inputs.clone().next().is_some() && !inputs.any(|&e|on[e].tenure==Tenure::Within) {
                Opening::Away
            } else {Opening::Here(self.at(*id,g,n),how)}
        };
        if let Some(&n)=gap.points.iter().find(|&&n|through(n)) {return here(n,Crossing::Direct);}
        if let Some(&n)=gap.points.iter().find(|&&n|on_way(n)) {return here(n,Crossing::Linear);}
        if gap.points.len()==1 {return here(*gap.points.first().unwrap(),Crossing::Sole);}
        Opening::Away
    }
    pub fn positions<'a>(&'a self,g:&'a Graph) -> impl Iterator<Item=(usize,At)>+'a {
        self.cuts.iter().enumerate().flat_map(move |(i,cut)|
            cut.points.iter().map(move |&n|(i,self.at(GapId(i),g,n))))
    }

    pub fn entrances<'a>(&'a self,g:&'a Graph) -> impl Iterator<Item=At>+'a {
        self.positions(g).map(|(_,at)|at)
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
    candidates:BTreeMap<BytePos,Vec<mir::BasicBlock>>,
    scopes:Vec<Vec<StatementId>>,
    transfer:Vec<Option<(Span,Option<Span>)>>,
    assignment:Vec<Option<(Span,&'tcx hir::Expr<'tcx>)>>,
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
        // A shadowed candidate has no real incoming edge. Its
        // imaginary target still records which candidate comes next.
        let mut candidates=BTreeMap::<_,Vec<_>>::new();
        for data in b.basic_blocks.iter() {
            let term=data.terminator();
            if let mir::TerminatorKind::FalseEdge{imaginary_target,..}=term.kind {
                let at=term.source_info.span.source_callsite().lo();
                candidates.entry(at).or_default().push(imaginary_target);
            }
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
                if let E::Assign(left,..)|E::AssignOp(_,left,_)=e.kind {
                    assignment[scope.index()].get_or_insert((e.span.source_callsite(),left));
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
        Self {tcx,b,graph,steps,vars,spans,index,candidates,scopes,transfer,assignment,own}
    }

    /// After a failed guard, a different candidate for this arm can
    /// evaluate that guard again. Keep this edge in the ordinary
    /// compiler graph, but start a new pass over the written source.
    fn retries(&self, arms:&[Arm], bindings:&BTreeMap<Slot,Binding>)->(BTreeMap<Way,Point>,BTreeMap<Point,Repeat>) {
        let mut result=BTreeMap::new();
        let mut repeated=BTreeMap::new();
        for arm in arms {
            let Some(Pattern {span,guard:Some(guard),..})=arm.pattern else {continue};
            let mut tests=Vec::new();
            let mut candidates=BTreeSet::new();
            for (_,points) in self.index.range(span.lo()..span.hi()) {
                for &n in points {
                    if !contains(span,self.spans[n]) {continue;}
                    let at=self.graph.at(n);
                    let bb=&self.b[at.block];
                    if at.statement_index!=bb.statements.len() {continue;}
                    let mir::TerminatorKind::FalseEdge{real_target,..}=bb.terminator().kind else {continue;};
                    candidates.insert(n);
                    let Some(start)=self.graph.id(Location{block:real_target,statement_index:0}) else {continue};
                    if (start..=start+self.b[real_target].statements.len()).any(|m|contains(guard,self.spans[m])) {
                        tests.push(n);
                    }
                }
            }
            if tests.len()<2 {continue;}
            // Walk back through the pattern tests to the edges that
            // leave a previous attempt. Only the walk forward from a
            // candidate can establish which attempt it was.
            let mut failed=BTreeSet::new();
            self.graph.through(tests.iter().copied(),Direction::Backward,|e| {
                let edge=self.graph.edges[e];
                if edge.again {return false}
                let s=self.spans[edge.from];
                if candidates.contains(&edge.from) || contains(guard,s) {
                    failed.insert(e);
                    false
                } else {contains(span,s) || contains(arm.decision,s) || contains(s,arm.decision)}
            },|_|true);
            let common_path=!failed.is_empty() ||
                bindings.values().any(|b|b.column.is_some() && contains(guard,b.span));
            let mut places=BTreeMap::new();
            for &test in &tests {
                let mut occurrence=BTreeMap::new();
                repeated.insert(test,Repeat { first:tests[0],common_path });
                let first=self.graph.edges[self.graph.nodes[test].after[0]].to;
                self.graph.through([first],Direction::Forward,|e| {
                    if failed.contains(&e) {
                        result.insert(e,test);
                        false
                    } else {!self.graph.edges[e].again}
                },|n| {
                    let at=self.spans[n];
                    if !contains(guard,at) {
                        return self.graph.at(n).block==self.graph.at(first).block ||
                            candidates.contains(&n) && !tests.contains(&n)
                    }
                    // Distinguish repeated uses of the same span in one
                    // lowering. Pair only across candidate evaluations.
                    let key=(at.lo(),at.hi(),self.steps[n].form as u8);
                    let i=occurrence.entry(key).or_insert(0);
                    *i+=1;
                    let id=*places.entry((key,*i)).or_insert(n);
                    repeated.insert(n,Repeat { first:id,common_path });
                    true
                });
            }
        }
        (result,repeated)
    }

    /// Selection is later than the matched candidate for a guarded arm.
    /// rustc puts its guard checks on the successful continuation and
    /// performs the moves for the body only after those checks.
    fn selected(&self,id:usize,arms:&[Arm])->Vec<Way> {
        let arm=&arms[id];
        let Some(pat)=arm.pattern else {return vec![]};
        let mut result=Vec::new();
        let span=pat.guard.unwrap_or(pat.span);
        for (_,points) in self.index.range(span.lo()..span.hi()) {
            for &n in points {
                if !contains(span,self.spans[n]) {continue}
                let at=self.graph.at(n);
                let bb=&self.b[at.block];
                let success=match bb.statements.get(at.statement_index) {
                    Some(s)=>pat.guard.is_some() && self.spans[n].hi()==span.hi()
                        && matches!(&s.kind,mir::StatementKind::FakeRead(x)
                        if matches!(x.0,mir::FakeReadCause::ForMatchGuard|mir::FakeReadCause::ForGuardBinding)),
                    None=>pat.guard.is_none() && matches!(bb.terminator().kind,mir::TerminatorKind::FalseEdge{..}),
                };
                if success {result.extend_from_slice(&self.graph.nodes[n].after);}
            }
        }
        if pat.guard.is_some() || !result.is_empty() || arms.get(id+1).is_some_and(|a|a.group==arm.group) {
            return result
        }
        // Every nonfinal candidate has an imaginary edge pointing
        // to the next candidate. This identifies the last one even if
        // the same variant could first have entered a guard. Never
        // traverse the imaginary edge. Keep only the normal arrivals
        // from testing the scrutinee or rejecting an earlier guard.
        if id==arm.group {
            // A single exhaustive candidate can follow the mention
            // of the scrutinee directly. A test of multiple constructors
            // can still be present, even with just one successor.
            let test=|n:Point| {
                let s=self.spans[n];
                s.hi()==arm.decision.hi() && contains(s,arm.decision) &&
                    (self.steps[n].form==Form::Branch || self.steps[n].uses.iter().any(|u|u.op==Operation::Mention))
            };
            for &n in &self.graph.order {
                if test(n) {
                    result.extend(self.graph.nodes[n].after.iter().copied().filter(|&e|
                        !test(self.graph.edges[e].to) && self.steps[self.graph.edges[e].to].form!=Form::Test));
                }
            }
        } else {
            let earlier=&arms[id-1];
            let span=earlier.pattern.unwrap().span;
            for (_,targets) in self.candidates.range(span.lo()..span.hi()) {
                for &imaginary_target in targets {
                    // Several candidates can belong to one or-pattern.
                    // Only its last candidate points beyond the arm.
                    let next=self.b[imaginary_target].terminator();
                    if matches!(next.kind,mir::TerminatorKind::FalseEdge{..}) &&
                        contains(span,next.source_info.span.source_callsite()) {continue}
                    let Some(dest)=self.graph.id(Location{block:imaginary_target,statement_index:0}) else {continue};
                    for &w in &self.graph.nodes[dest].before {
                        let from=self.graph.edges[w].from;
                        let a=self.graph.at(from);
                        let s=self.spans[from];
                        let term=&self.b[a.block];
                        if a.statement_index!=term.statements.len() {continue}
                        let rejected=arms[arm.group..id].iter().filter_map(|a|a.pattern)
                            .any(|p|p.guard.is_some_and(|guard|contains(guard,s) ||
                                (contains(p.span,s) && matches!(term.terminator().kind,mir::TerminatorKind::FalseEdge{..}))));
                        if self.steps[from].form==Form::Branch || rejected {
                            result.push(w);
                        }
                    }
                }
            }
        }
        result
    }

    // Rustc stamps the cleanup of a failed guard with the last
    // byte of the arm. A closing span can represent a jump in its
    // body only after the guard's successful continuation.
    fn entered(&self,arms:&[Arm],jump:Span,n:Point)->bool {
        arms.iter().enumerate().all(|(id,arm)| {
            let Some(p)=arm.pattern else {return true};
            if p.guard.is_none() || !contains(p.body,jump) {return true}
            let selected=self.selected(id,arms);
            let mut bypass=false;
            self.graph.through([n],Direction::Backward,|e|!selected.contains(&e),|q| {
                bypass|=self.graph.nodes[q].before.is_empty();
                !bypass
            });
            !bypass
        })
    }

    fn body_inputs(&self,id:usize,arms:&[Arm],block:Span,edges:&[Vec<usize>],
                   sites:&[Site],selection:&Selection)->BTreeSet<Way> {
        let (graph,a)=(self.graph,&arms[id]);
        let mut entries=self.selected(id,arms);
        if entries.is_empty() {
            entries.extend(selection.get(&id).into_iter().flatten().copied());
        }
        if entries.is_empty() {
            entries.extend(edges.iter().enumerate().filter_map(|(w,path)| {
                let from=graph.edges[w].from;
                (path.contains(&id) && !sites[from].arms.contains(&id)).then_some(w)
            }));
        }
        // Retire test temporaries and finish binding on each way in.
        // An undecided pattern cannot yet be the entrance to its body.
        let mut result=BTreeSet::new();
        for mut w in entries {
            loop {
                let n=graph.edges[w].to;
                if !self.before_body(a,block,n) {
                    result.insert(w);
                    break
                }
                let [e]=graph.nodes[n].after[..] else {break};
                if graph.edges[e].again {break}
                w=e;
            }
        }
        if result.iter().any(|&w|contains(block,self.spans[graph.edges[w].to])) {
            result.retain(|&w|contains(block,self.spans[graph.edges[w].to]));
        }
        result
    }

    fn before_body(&self,a:&Arm,block:Span,n:Point)->bool {
        let s=self.spans[n];
        let at=self.graph.at(n);
        let bb=&self.b[at.block];
        // A failed binding retires the initializer's temporaries
        // at the end of the declaration before entering its else.
        // The next byte after a block can also be an enclosing brace.
        a.declaration.is_some_and(|d|s.hi()==d.hi() && block.hi()<=s.lo()) ||
            (!contains(s,block) && contains(a.decision,s)) ||
            (contains(a.span,s) && s.hi()<=block.lo()) ||
            (s.lo()==block.lo() && s.hi()==block.hi() && self.steps[n].uses.is_empty()) ||
            (at.statement_index==bb.statements.len() && matches!(bb.terminator().kind,mir::TerminatorKind::Goto {..}) &&
                (s.is_dummy() || (a.pattern.is_some() && contains(s,a.span))))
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
            self.enclosing.push(map.stack(n).last().copied());
            for &StatementId(i) in map.stack(n) {self.written[i].points.push(n);}
        }
        for &n in graph.order.iter().rev() {
            let after=&graph.nodes[n].after;
            for &op in map.stack(n) {
                if map.steps[n].form==Form::Diverge || !after.is_empty() && after.iter().all(|&e| {
                    let edge=graph.edges[e];
                    !edge.again && self.failed.contains(&(op,edge.to))
                }) {self.failed.insert((op,n));}
            }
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
        selection:&Selection,jumps:&[(Span,Jump,Option<Span>)],tails:&[(Point,Point)]) {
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
                if let Some((id,_))=arm {
                    let gap=&mut self.cuts[here];
                    gap.ways=map.body_inputs(id,arms,block,edges,sites,selection);
                    gap.points.extend(gap.ways.iter().map(|&w|graph.edges[w].to));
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
            let selected=!g.ways.is_empty();
            for &n in &g.points {
                for &w in &graph.nodes[n].before {
                    if selected && !g.ways.contains(&w) {continue}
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
            self.stops.extend(&g.ways);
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
