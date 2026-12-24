//! Where a source operation begins and ends inside a macro expansion.
//! An internal split can end one way in a generated diverging call. It
//! does not give the expression in the source two ways to continue.
use super::*;

#[derive(Default,Debug)]
pub(crate) struct Expansions {
    /// A generated shared reference used to read its input. Retain the
    /// *actual dereference*, even when the reference itself is untracked.
    pub reads:BTreeMap<usize,Input>,
    exits:BTreeSet<Way>,
    internal:BTreeSet<Point>,
}

impl Expansions {
    pub fn terminal(&self,r:&Release) -> bool {
        self.internal.contains(&r.at) || r.edge.is_some_and(|e|self.exits.contains(&e))
    }
    pub fn continues(&self,g:&Graph,n:Point) -> bool {
        g.nodes[n].after.iter().filter(|e|!self.exits.contains(e)).count()==1
    }
}

pub(super) fn analyze(t:&Table) -> Expansions {
    let mut result=Expansions::default();
    let g=&t.graph;
    let site=|n:Point|g.nodes[n].span.source_callsite();
    let generated=|n:Point|t.source.sites[n].generated==Written::Macro;
    let mut terminal=BTreeSet::new();
    for &n in g.order.iter().rev() {
        if !generated(n) { continue; }
        let edges=&g.nodes[n].after;
        let internal=|e:&Way| {
            let next=g.edges[*e].to;
            site(n)==site(next) && terminal.contains(&next)
        };
        if t.steps[n].form==Form::Diverge || !edges.is_empty() && edges.iter().all(internal) {
            terminal.insert(n);
        } else if edges.len()>1 {
            result.exits.extend(edges.iter().filter(|e|internal(e)));
        }
    }
    // Follow only implementation paths with no return to written code.
    for &n in &g.order {
        let before=&g.nodes[n].before;
        if !before.is_empty() && before.iter().all(|&e|
            result.exits.contains(&e) || result.internal.contains(&g.edges[e].from)) {
            result.internal.insert(n);
        }
    }

    let mut contained=BTreeSet::new();
    for r in &t.relations.ends {
        if let Some(n)=g.id(t.borrows[r.loan].made) {
            if generated(n) && site(r.at)==site(n) {contained.insert(r.loan);}
        }
    }
    for r in &t.relations.ends {
        if let Some(n)=g.id(t.borrows[r.loan].made) {
            if site(r.at)!=site(n) {contained.remove(&r.loan);}
        }
    }
    for (n,step) in t.steps.iter().enumerate() {
        if !generated(n) || step.check() || result.internal.contains(&n) {continue;}
        for (index,u) in step.uses.iter().enumerate() {
            if !matches!(u.op,Operation::Copy|Operation::Read) {continue;}
            let v=&t.vars[u.slot];
            let base=&t.vars[v.root()];
            if v.key.projection!=[Part::Deref] || !t.temporaries.hidden(base) {continue;}
            let reached=t.reaching.get(g,At::Before(n));
            for r in reached.contents(&base.key) {
                if !r.definition || r.in_place!=base.key || !contained.contains(&r.loan) {continue;}
                let loan=&t.borrows[r.loan];
                if loan.how!=Some(How::Shared) || loan.source!=Source::Reference ||
                    !t.temporaries.hidden(&t.vars[loan.into]) {continue;}
                let start=g.id(loan.made).unwrap();
                if site(n)!=site(start) || matches!(t.routes.result[start],Some(Sink::Caller|Sink::Place(_))) {continue;}
                if let Some(Sink::Call(f))=t.routes.result[start] {
                    if !result.internal.contains(&f) {continue;}
                }
                result.reads.entry(r.loan).or_insert(Input{at:n,index});
            }
        }
    }
    result
}
