//! A choice a reader can find in the program. Initialization and move
//! dataflow include imaginary pattern failures. Evidence for an actual
//! transfer must use the same normal edges as the transfer itself.
use super::*;
use rustviz_words::{Fork,ForkKind};

#[derive(Default)]
pub(super) struct Choices(Vec<(Span,Span,ForkKind)>);

// For a user macro the definition contains the actual tokens of
// each condition. Several different splits share the invocation span.
fn original(span:Span)->Span {
    if expansion(span).and_then(|x|x.1).is_some_and(|d|d.is_local()) {
        span
    } else {span.source_callsite()}
}

impl Choices {
    pub(super) fn insert(&mut self,scope:Span,test:Span,kind:ForkKind) {
        // A library expansion has no visible internal if or match.
        // Use its invocation when a written argument is conditional.
        let kind=match expansion(scope) {
            Some((_,def)) if kind!=ForkKind::Guard && def.is_none_or(|d|!d.is_local())=>ForkKind::Macro,
            _=>kind,
        };
        let scope=original(scope);
        let test=original(test);
        // A while is lowered to a loop around an if with the same
        // source. Only the loop is a written choice.
        if kind==ForkKind::If && self.0.iter().any(|&(s,_,k)|k==ForkKind::While && s==scope) {return;}
        if !scope.is_dummy() && !scope.is_empty() {self.0.push((scope,test,kind));}
    }

    pub(super) fn expression(&mut self,e:&hir::Expr<'_>) {
        use ForkKind as F;
        match e.kind {
            E::Match(x,arms,origin) => {
                let kind=match origin {
                    MatchSource::Normal|MatchSource::Postfix=>F::Match,
                    MatchSource::TryDesugar(_)=>F::Question,
                    MatchSource::ForLoopDesugar=>F::For,
                    _=>return,
                };
                self.insert(e.span,x.span,kind);
                for arm in arms {
                    if !contains(e.span,arm.pat.span) {self.insert(e.span,arm.pat.span,kind);}
                    if let Some(g)=arm.guard {
                        self.insert(g.span,g.span,F::Guard);
                        // A pattern match built around the caller's
                        // guard can bypass that entire argument.
                        if e.span.from_expansion() && !g.span.from_expansion() {
                            self.insert(g.span,e.span,F::Guard);
                        }
                    }
                }
            }
            E::If(x,..)=>{
                self.insert(e.span,x.span,F::If);
                // A pattern supplied as a macro argument keeps the
                // caller's span through expansion. Its test points
                // back to the if let in the macro definition.
                if let E::Let(l)=x.kind {self.insert(e.span,l.pat.span,F::If);}
            }
            E::Binary(op,x,_)=>{
                let kind=match op.node {
                    hir::BinOpKind::And=>F::And,
                    hir::BinOpKind::Or=>F::Or,
                    _=>return,
                };
                self.insert(e.span,x.span,kind);
            }
            E::Loop(_,_,source,head)=>{
                let kind=match source {
                    hir::LoopSource::Loop=>F::Loop,
                    hir::LoopSource::While=>F::While,
                    hir::LoopSource::ForLoop=>F::For,
                };
                self.insert(e.span,head,kind);
            }
            _=>{}
        }
    }

    fn loop_at(&self,span:Span)->Option<WrittenFork> {
        let at=original(span);
        let &(scope,_,kind)=self.0.iter().filter(|(scope,_,kind)|
            matches!(kind,ForkKind::For|ForkKind::While|ForkKind::Loop) && contains(*scope,at))
            .min_by_key(|(scope,_,_)|size(*scope))?;
        Some(WrittenFork{kind,source:[scope.lo().0,scope.hi().0],implicit:None})
    }

    fn at(&self,span:Span)->Option<WrittenFork> {
        let at=original(span);
        let &(scope,test,kind)=self.0.iter()
            .filter(|(scope,test,_)|contains(*scope,at) || contains(*test,at) ||
                !at.is_empty() && contains(at,*test))
            .min_by_key(|(scope,test,kind)| {
                let direct=contains(*test,at) || contains(at,*test);
                // A macro can wrap a written choice in a test of
                // its own. Match the actual operand before deciding
                // between two tests on the same tokens.
                (!direct, size(*test).abs_diff(size(at)), *kind==ForkKind::Macro, size(*scope),*kind)
            })?;
        let source=[scope.lo().0,scope.hi().0];
        // A macro may test an argument before reaching the guard
        // written by its caller. The test covers the invocation,
        // while the witness for the choice is the guard itself.
        let implicit=match kind {
            ForkKind::Macro=>Some(source),
            ForkKind::Guard if scope!=test && contains(test,scope)=>Some([test.lo().0,test.hi().0]),
            _=>None,
        };
        Some(WrittenFork {kind,source,implicit})
    }
}

#[derive(Clone,Copy,Debug,Serialize)]
struct WrittenFork {
    kind:ForkKind,source:[u32;2],
    #[serde(skip)]
    implicit:Option<[u32;2]>,
}

#[derive(Clone,Copy,Debug)]
struct Invocation {
    span:[u32;2],
    enclosing:Option<[u32;2]>,
}

/// Both graphs record incoming edges in breadth-first order.
/// Following the first incoming edge backwards gives an entry
/// path in the graph that supplied the question.
#[derive(Debug,Serialize)]
pub(crate) struct Forks {
    pub(crate) incoming:Vec<Vec<usize>>,
    choices:BTreeMap<usize,WrittenFork>,
    loops:BTreeMap<usize,WrittenFork>,
    #[serde(skip)]
    in_macro:BTreeMap<Point,Invocation>,
}

impl Forks {
    pub(super) fn new(body:&Body<'_>,written:&Choices,g:&Graph,sites:&[Site])->Self {
        let size=body.basic_blocks.len();
        let mut incoming=vec![vec![];size];
        let mut choices=BTreeMap::new();
        let mut loops=BTreeMap::new();
        let mut queue=std::collections::VecDeque::from([mir::START_BLOCK]);
        while let Some(bb)=queue.pop_front() {
            let next=super::super::graph::checked(body,bb);
            if next.len()>1 {
                if let Some(test)=written.at(body[bb].terminator().source_info.span) {
                    choices.insert(bb.index(),test);
                }
            }
            if let Some(scope)=written.loop_at(body[bb].terminator().source_info.span) {
                loops.insert(bb.index(),scope);
            }
            for succ in next {
                let prev=&mut incoming[succ.index()];
                if succ!=mir::START_BLOCK && prev.is_empty() {queue.push_back(succ);}
                prev.push(bb.index());
            }
        }
        let mut invocations=BTreeMap::<u32,u32>::new();
        for [lo,hi] in choices.values().filter_map(|t|t.implicit) {
            let end=invocations.entry(lo).or_default();
            *end=hi.max(*end);
        }
        // Nested expansions lie inside the outermost conditional
        // invocation. Keep the disjoint outer ranges.
        let mut high=0;
        invocations.retain(|_,end| {
            if *end<=high {return false}
            high=*end;
            true
        });
        // Only the choice and its successors belong to the implicit
        // alternatives. Operands evaluated before that choice still
        // have their own source, including an arm written in an
        // argument. A choice around the whole argument can skip it.
        let mut in_macro=BTreeMap::<Point,Invocation>::new();
        if !invocations.is_empty() {
            for &n in &g.order {
                let at=sites[n].span;
                let node=&g.nodes[n];
                if at.is_empty() {
                    // A compiler jump between two operands can have
                    // no source. It is still on the incoming way.
                    if let [e]=node.before[..] {
                        let edge=g.edges[e];
                        if !edge.again && sites[n].position==Position::Silent &&
                            sites[n].statement==sites[edge.from].statement {
                            if let Some(inv)=in_macro.get(&edge.from).copied() {
                                in_macro.insert(n,inv);
                            }
                        }
                    }
                    continue;
                }
                let Some((&lo,&hi))=invocations.range(..=at.lo().0).next_back() else {continue};
                if at.hi().0>hi {continue;}
                // Keep the largest gate which still encloses this
                // operand. A choice inside an earlier argument
                // cannot condition the next one.
                let here=choices.get(&node.at.block.index())
                    .filter(|_|node.after.len()>1).and_then(|t|t.implicit);
                let enclosing=node.before.iter().filter_map(|&e|{
                    let edge=g.edges[e];
                    if edge.again {return None}
                    in_macro.get(&edge.from)?.enclosing
                }).chain(here).filter(|&[a,b]|a<=at.lo().0 && at.hi().0<=b)
                    .max_by_key(|[a,b]|b-a);
                in_macro.insert(n,Invocation {span:[lo,hi],enclosing});
            }
        }
        Self {incoming,choices,loops,in_macro}
    }

    pub(super) fn expansion(&self,n:Point)->Option<[u32;2]> {
        Some(self.in_macro.get(&n)?.span)
    }

    pub(super) fn argument(&self,n:Point,decision:Span)->bool {
        self.in_macro.get(&n).is_some_and(|&Invocation{span:[lo,hi],enclosing}|
            enclosing.is_none() && lo<=decision.lo().0 && decision.hi().0<=hi)
    }

    /// A definite input may itself be a join. Choose the nearest
    /// common predecessor of the two opposite inputs. For example
    /// an untouched payload can arrive after a rejected guard or
    /// after matching a different variant. The guard alone suffices.
    fn nearest<I:Iterator<Item=usize>>(&self,left:usize,right:usize,previous:&impl Fn(usize)->I)->Option<Fork> {
        if left==right {return None;}
        let mut next=[BTreeMap::new(),BTreeMap::new()];
        let mut queue=std::collections::VecDeque::from([(left,0usize),(right,1)]);
        while let Some((bb,i))=queue.pop_front() {
            budget::Work::Graph.charge(1);
            for prev in previous(bb) {
                if prev==left || prev==right || next[i].contains_key(&prev) {continue;}
                next[i].insert(prev,bb);
                if let (Some(other),Some(site))=(next[1-i].get(&prev),self.choices.get(&prev)) {
                    if bb!=*other {
                        return Some(Fork {kind:site.kind,source:site.source,at:prev,
                            along:[next[0][&prev],next[1][&prev]],entering:false,failure_only:false});
                    }
                }
                queue.push_back((prev,i));
            }
        }
        None
    }

    pub fn checked(&self,left:&[usize],right:&[usize])->Option<Fork> {
        self.between(left,right,|bb|self.incoming[bb].iter().copied())
    }

    /// Two continuations of a known decision, in yes/no order.
    pub fn taking(&self,g:&Graph,ways:[Way;2])->Option<Fork> {
        let [a,b]=ways.map(|e|g.edges[e]);
        debug_assert_eq!(a.from,b.from);
        let at=g.at(a.from).block.index();
        let site=self.choices.get(&at)?;
        let along=[a,b].map(|e|g.at(e.to).block.index());
        Some(Fork {kind:site.kind,source:site.source,at,along,entering:false,failure_only:false})
    }

    pub fn normal(&self,g:&Graph,left:&[usize],right:&[usize])->Option<Fork> {
        self.between(left,right,|bb|g.previous_blocks(bb))
    }

    /// Both suffixes must be contiguous paths. They are allowed to
    /// make different numbers of passes around the same loop.
    fn between<I:Iterator<Item=usize>>(&self,left:&[usize],right:&[usize],previous:impl Fn(usize)->I)->Option<Fork> {
        let extend=|suffix:&[usize]| {
            let mut at=*suffix.first()?;
            let mut path=vec![at];
            while at!=0 {
                budget::Work::Graph.charge(1);
                at=previous(at).next()?;
                path.push(at);
            }
            path.reverse();
            for &bb in &suffix[1..] {
                let last=*path.last()?;
                if last==bb {continue;}
                if !previous(bb).any(|n|n==last) {return None;}
                path.push(bb);
            }
            Some(path)
        };
        let a=extend(left)?;
        let b=extend(right)?;
        if let Some(proof)=self.nearest(*left.first()?,*right.first()?,&previous) {return Some(proof);}
        if let Some(k)=a.iter().zip(&b).position(|(u,v)|u!=v) {
            let at=a[k-1];
            let site=self.choices.get(&at)?;
            return Some(Fork {kind:site.kind,source:site.source,at,along:[a[k],b[k]],entering:false,failure_only:false});
        }
        // A first visit and a later visit can have the identical
        // prefix. They differ at the loop header, with one arriving
        // from outside and the other along a complete back edge.
        if a.len()==b.len() || a.last()!=b.last() {return None;}
        let tail=a.iter().rev().zip(b.iter().rev()).take_while(|(x,y)|x==y).count();
        let (i,j)=(a.len().checked_sub(tail)?,b.len().checked_sub(tail)?);
        if i==0 || j==0 {return None;}
        let at=a[i];
        let (start,end,cycle)=if i<j {(i,j,&b)} else {(j,i,&a)};
        if cycle[start]!=cycle[end] {return None;}
        let site=cycle[start..end].iter().find_map(|bb|self.loops.get(bb))?;
        Some(Fork {kind:site.kind,source:site.source,at,along:[a[i-1],b[j-1]],entering:true,failure_only:false})
    }
}

/// A path in a shared prefix tree. Extending every path at a
/// successive branch takes one link per visit, even with loops.
#[derive(Clone,Copy,Default)]
pub(crate) struct Trail(Option<usize>);

pub(crate) struct Trails<'a> {
    table:&'a Table,
    links:Vec<(Trail,usize,usize)>,
}

impl<'a> Trails<'a> {
    pub fn new(table:&'a Table)->Self {Self {table,links:vec![]}}

    pub fn cross(&mut self,prev:Trail,e:Way)->Trail {
        let g=&self.table.graph;
        let Some(w)=g.edges.get(e) else {return prev;};
        let (u,v)=(g.at(w.from).block.index(),g.at(w.to).block.index());
        if u==v && prev.0.is_some() {return prev;}
        self.links.push((prev,u,v));
        Trail(Some(self.links.len()-1))
    }

    fn blocks(&self,mut tip:Trail)->Vec<usize> {
        let mut nodes=vec![];
        while let Some(k)=tip.0 {
            let (prev,u,v)=self.links[k];
            nodes.push(v);
            if prev.0.is_none() {nodes.push(u);}
            tip=prev;
        }
        nodes.reverse();
        nodes
    }

    pub fn split(&self,a:Trail,b:Trail)->Option<Fork> {
        self.table.source.forks.normal(&self.table.graph,&self.blocks(a),&self.blocks(b))
    }
}
