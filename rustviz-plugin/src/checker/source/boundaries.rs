//! Find the point at which a statement between two pieces of source
//! would run. The enclosing block, the next statement and the following
//! cleanup have separate spans. In particular the implicit unit assignment
//! has the span of the *whole block* but runs at the very end, before any
//! local cleanup (rustc_mir_build::builder::block::ast_block_stmts).
use super::*;

#[derive(Clone,Copy,Debug)]
enum Side { Before, Unit, After }

#[derive(Clone,Copy,Debug)]
pub(super) struct Gap {
    first:usize,
    last:usize,
    region:Span,
    side:Side,
}

impl Surface<'_> {
    pub(super) fn block(&mut self, b:&hir::Block<'_>) {
        if b.span.from_expansion() || b.span.is_dummy() {return}
        let mut above=self.start(b.span);
        let tail=b.expr.map(|e|e.span);
        for span in b.stmts.iter().map(|s|s.span).chain(tail) {
            let region=span.source_callsite();
            if !contains(b.span,region) {continue;}
            let last=self.start(region);
            // Even adjacent statements on one line have a boundary.
            // Only a nonempty range can receive an insertion probe.
            if above<=last {
                self.gaps.push(Gap {first:above+1,last,region,side:Side::Before});
            }
            above=above.max(self.end(region));
        }
        // A value-producing tail is the result of this block. Putting
        // another statement after it would change that result to ().
        if let Some(expr)=b.expr {
            let types=self.tcx.typeck(expr.hir_id.owner);
            if !types.expr_ty_adjusted(expr).is_unit() {return;}
        }
        let last=self.end(b.span);
        if above<=last {
            let (region,side)=match tail {
                None=>(b.span,Side::Unit),
                // Inserting a statement after a unit-valued tail would
                // turn the tail into a statement. Identify its exit in
                // the unmodified body, before the first cleanup.
                Some(expr)=>(expr.source_callsite(),Side::After),
            };
            self.gaps.push(Gap {first:above+1,last,region,side});
        }
    }
}

/// Take the cut of the graph at each lexical boundary. Several ways can
/// enter one point. If there are multiple distinct destinations (e.g.
/// expansion or inlining), there is no single answer at that boundary.
pub(super) fn locate(gaps:&[Gap],graph:&Graph,steps:&[Step],sites:&mut [Site],tails:&[(Point,Point)])
    -> (BTreeSet<usize>,BTreeMap<usize,Point>,BTreeSet<Point>) {
    // HIR says where an insertion is possible, even if lowering
    // produced several entrances with the span of that statement.
    let rows=gaps.iter().flat_map(|g|g.first..=g.last).collect();
    let mut instructions=BTreeMap::<_,Vec<Point>>::new();
    for (n,node) in graph.nodes.iter().enumerate() {
        let s=node.span.source_callsite();
        if !s.is_dummy() {instructions.entry(s.lo()).or_default().push(n);}
    }
    let leaving:BTreeSet<_>=tails.iter().map(|t|t.0).collect();
    let mut places=BTreeMap::new();
    let mut boundaries=BTreeSet::new();
    for &Gap{first,last,region,side} in gaps {
        if region.is_dummy() || region.is_empty() {continue}
        let span=|n:Point| graph.nodes[n].span.source_callsite();
        let inside=|n| contains(region,span(n));
        let nodes=instructions.range(region.lo()..=region.hi()).flat_map(|(_,nodes)|nodes.iter().copied());
        let mut found=BTreeSet::new();
        for n in nodes.filter(|&n|inside(n)) {
            let node=&graph.nodes[n];
            match side {
                Side::Before => {
                    if node.before.iter().all(|&e| {
                        let edge=graph.edges[e];
                        edge.again || !inside(edge.from)
                    }) {found.insert(n);}
                }
                Side::Unit => {
                    if span(n).lo()==region.lo() && span(n).hi()==region.hi() &&
                        steps[n].form==Form::Assign && steps[n].inputs().next().is_none() {
                        found.insert(n);
                    }
                }
                Side::After => {
                    for &e in &node.after {
                        let q=graph.edges[e];
                        if !q.again && !inside(q.to) && !leaving.contains(&q.to) && sites[n].jump.is_none() {
                            found.insert(q.to);
                        }
                    }
                }
            }
        }
        if matches!(side,Side::After) && found.iter().any(|&q|sites[q].row==last) {
            found.retain(|&q|sites[q].row==last);
        }
        boundaries.extend(&found);
        if found.len()==1 {
            let point=*found.first().unwrap();
            if matches!(side,Side::Unit) {sites[point].row=last;}
            for r in first..=last {places.insert(r,point);}
        }
    }
    (rows,places,boundaries)
}
