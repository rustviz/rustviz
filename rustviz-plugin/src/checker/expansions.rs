//! Where a source operation begins and ends inside a macro expansion.
//! An internal split can end one way in a generated diverging call. It
//! does not give the expression in the source two ways to continue.
use super::*;

#[derive(Default,Debug)]
pub(crate) struct Expansions {
    /// A generated shared reference used to read its input. Retain the
    /// *actual dereference*, even when the reference itself is untracked.
    pub reads:BTreeMap<usize,Input>,
}

pub(super) fn analyze(t:&Table) -> Expansions {
    let mut result=Expansions::default();
    let g=&t.graph;
    let source=&t.source;
    let mut contained=BTreeSet::new();
    for r in &t.relations.ends {
        if let Some(n)=g.id(t.borrows[r.loan].made) {
            if source.invocation(n).is_some() && source.together(r.at,n) {contained.insert(r.loan);}
        }
    }
    for r in &t.relations.ends {
        if let Some(n)=g.id(t.borrows[r.loan].made) {
            if !source.together(r.at,n) {contained.remove(&r.loan);}
        }
    }
    for (n,step) in t.steps.iter().enumerate() {
        if source.invocation(n).is_none() || step.check() || !g.nodes[n].after.iter().any(|&w|source.visible(w)) {continue;}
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
                if !source.together(n,start) || matches!(t.routes.result[start],Some(Sink::Caller|Sink::Place(_))) {continue;}
                if let Some(Sink::Call(f))=t.routes.result[start] {
                    if g.nodes[f].after.iter().any(|&w|source.visible(w)) {continue;}
                }
                result.reads.entry(r.loan).or_insert(Input{at:n,index});
            }
        }
    }
    result
}
