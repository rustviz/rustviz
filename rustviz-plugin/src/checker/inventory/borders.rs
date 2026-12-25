//! Test input for the independent operation-boundary check. The census is
//! read from the parsed crate, before expansion or lowering. On a marked
//! copy read the original locations and statements, never the table's gaps.
use super::*;
use rustc_ast::{self as ast, visit::{self,Visitor},StmtKind};
use rustc_hir as hir;

fn area(s:Span)->[u32;2] {
    let p=s.source_callsite();
    [p.lo().0,p.hi().0]
}

#[derive(Default)]
struct Scan(Vec<Json>);

impl<'a> Visitor<'a> for Scan {
    fn visit_block(&mut self, b:&'a ast::Block) {
        if b.span.from_expansion() || b.span.is_dummy() {
            visit::walk_block(self,b);
            return
        }
        let stmts=b.stmts.iter().map(|s| {
            let k=match s.kind {
                StmtKind::Item(_)=>"item", StmtKind::Empty=>"empty", StmtKind::Let(_)=>"let",
                StmtKind::Expr(ref e) if !ast::util::classify::expr_requires_semi_to_be_stmt(e)=>"block expr",
                StmtKind::Expr(_)=>"expression", StmtKind::Semi(_)=>"statement",
                StmtKind::MacCall(_)=>if s.has_trailing_semicolon() {"statement"}else{"macro"},
            };
            // Outer attributes belong to the statement they qualify. A
            // marker inserted between them would steal the attribute.
            let attrs=match &s.kind {
                StmtKind::Let(l)=>&l.attrs[..],
                StmtKind::Expr(e)|StmtKind::Semi(e)=>&e.attrs[..],
                StmtKind::MacCall(m)=>&m.attrs[..],
                _=>&[],
            };
            let start=attrs.first().map(|a|a.span.lo().min(s.span.lo())).unwrap_or(s.span.lo());
            (area(s.span.with_lo(start)),k)
        }).collect::<Vec<_>>();
        self.0.push(json!([area(b.span),stmts]));
        visit::walk_block(self,b);
    }
}

pub(crate) fn syntax(c:&ast::Crate)->Vec<Json> {
    let mut v=Scan::default();
    v.visit_crate(c);
    v.0
}

// Only the type of the expression matters for instrumenting a tail.
// A following statement necessarily changes a value result into unit.
struct Results<'tcx>(TyCtxt<'tcx>,Vec<Json>);

impl<'tcx> hir::intravisit::Visitor<'tcx> for Results<'tcx> {
    fn visit_block(&mut self,b:&'tcx hir::Block<'tcx>) {
        if let Some(e)=b.expr {
            let value=match e.kind {
                hir::ExprKind::Call(f,[arg]) if matches!(self.0.typeck(e.hir_id.owner).expr_ty(f).kind(),
                    ty::FnDef(id,_) if self.0.is_lang_item(*id,hir::LangItem::TryTraitFromOutput))=>arg,
                _=>e,
            };
            let ty=self.0.typeck(e.hir_id.owner).expr_ty_adjusted(value);
            self.1.push(json!([area(b.span),area(e.span),ty.is_unit(),ty.is_never()]));
        }
        hir::intravisit::walk_block(self,b);
    }
}

// The marker following a value-producing tail either fails type
// checking or leaves the block with a different result. Inspect the
// altered block itself, without consulting written operations.
pub(crate) fn typed_blocks(tcx:TyCtxt<'_>)->Json {
    struct Types<'tcx>(TyCtxt<'tcx>,Vec<Json>);
    impl<'tcx> hir::intravisit::Visitor<'tcx> for Types<'tcx> {
        fn visit_block(&mut self,b:&'tcx hir::Block<'tcx>) {
            let ty=self.0.typeck(b.hir_id.owner).node_type_opt(b.hir_id);
            self.1.push(json!([area(b.span),b.expr.is_none(),ty.map(|t|t.is_unit()),ty.map(|t|t.is_never())]));
            hir::intravisit::walk_block(self,b);
        }
    }
    let mut v=Types(tcx,vec![]);
    let mut spans=vec![];
    for d in owners(tcx) {
        if session::left_out(tcx,d).is_none() {
            hir::intravisit::Visitor::visit_body(&mut v,tcx.hir_body_owned_by(d));
            let body=&session::facts(tcx,d).body;
            let graph=Graph::new(tcx,body);
            spans.extend(graph.nodes.iter().map(|q|area(q.span)));
        }
    }
    json!({"blocks":v.1,"points":spans})
}

pub(crate) fn dump(tcx:TyCtxt<'_>,verbose:bool,table:bool)->Json {
    let mut out=vec![];
    let sources=Sources::default();
    for d in owners(tcx) {
        if session::left_out(tcx,d).is_some(){continue;}
        let raw=session::facts(tcx,d);
        let body=&raw.body;
        let graph=Graph::new(tcx,body);
        let mut surface=source::surface(tcx,d);
        let mut p=Places::new(tcx,body,&mut surface,&sources);
        let (steps,_,_)=events::read(tcx,raw,&graph,&mut p,&surface.calls,&sources.writes);
        let points=graph.nodes.iter().enumerate().map(|(n,q)| {
            let step=&steps[n];
            let info=body.source_info(q.at);
            let root=info.scope.lint_root(&body.source_scopes);
            let uses=step.uses.iter().map(|u|u.op).collect::<Vec<_>>();
            let mut ways=q.after.iter().map(|&e|graph.edges[e].to).collect::<Vec<_>>();
            // Keep SwitchInt outcomes in value order. Inserting a marker
            // can change basic block numbers and the order of the walk.
            let term=body[q.at.block].terminator();
            if q.at.statement_index==body[q.at.block].statements.len() &&
                matches!(term.kind,mir::TerminatorKind::SwitchInt{..}) {
                // Keep *both* outcomes when they reach the same block.
                // A marker on one arm can split such an edge in two.
                let by_target=ways.iter().map(|&p|(graph.at(p).block,p)).collect::<BTreeMap<_,_>>();
                ways=term.successors().filter_map(|bb|by_target.get(&bb).copied()).collect();
            } else if ways.len()>1 {
                ways.sort_by_key(|&to|term.successors().position(|bb|bb==graph.at(to).block));
            }
            let mut record=json!([area(q.span),step.form,uses,ways]);
            if verbose {
                let ancestry=root.map(|id|std::iter::once((id,tcx.hir_node(id))).chain(tcx.hir_parent_iter(id)).map(|(h,node)| {
                    let kind=match node {
                        hir::Node::Block(_)=>"block",hir::Node::Expr(_)=>"expr",
                        hir::Node::Stmt(_)=>"stmt",hir::Node::LetStmt(_)=>"let",
                        hir::Node::Pat(_)=>"pat",hir::Node::Arm(_)=>"arm",
                        _=>"other",
                    };
                    (h.local_id.as_u32(),kind,area(tcx.hir_span(h)))
                }).take(10).collect::<Vec<_>>());
                let names=step.uses.iter().map(|u|&p.vars[u.slot].label).collect::<Vec<_>>();
                let extra=json!([q.at.block.index(),q.at.statement_index,ancestry,names]);
                record.as_array_mut().unwrap().push(extra);
            }
            record
        }).collect::<Vec<_>>();
        let gotos:Vec<_>=graph.nodes.iter().enumerate().filter(|(_,q)|{
            let b=&body[q.at.block];
            q.at.statement_index==b.statements.len() && matches!(b.terminator().kind,mir::TerminatorKind::Goto{..})
        }).map(|(n,_)|n).collect();
        let mut evidence=Json::Null;
        let written=table.then(|| {
            let src=source::read(surface,d,body,&graph,&mut p.vars,&steps,&sources.names);
            let region=|i:source::StatementId|area(src.ops.written[i.0].span);
            let statements=src.ops.written.iter().map(|s| {
                let exits=s.exits.iter().map(|&e| {
                    let w=graph.edges[e];
                    [w.from,w.to,w.again as usize]
                }).collect::<Vec<_>>();
                json!([area(s.span),s.before,s.after,s.points,exits])
            }).collect::<Vec<_>>();
            let jumps=src.sites.iter().enumerate().filter_map(|(n,s)|
                s.jump.map(|j|json!([n,j,s.target.map(area)]))).collect::<Vec<_>>();
            let incoming=src.ops.cuts.iter().map(|g|g.ways.iter().map(|&e|{
                let q=graph.edges[e];
                [q.from,q.to]
            }).collect::<Vec<_>>()).collect::<Vec<_>>();
            evidence=json!({"incoming":incoming,"statements":statements,"jumps":jumps,"tails":src.tails});
            src.ops.cuts.iter().map(|g| json!([area(g.block),g.left.map(region),g.right.map(region),g.points]))
                .collect::<Vec<_>>()
        });
        let mut results=Results(tcx,vec![]);
        if table {
            hir::intravisit::Visitor::visit_body(&mut results,tcx.hir_body_owned_by(d));
        }
        let units=steps.iter().enumerate().filter_map(|(n,q)|{
            let [u]=q.uses[..] else {return None};
            let local=p.vars[u.slot].key.local;
            (body.local_decls[local].ty.is_unit() || body.local_decls[local].ty.is_never()).then_some((n,local.index()))
        }).collect::<Vec<_>>();
        let calls=steps.iter().enumerate().filter_map(|(n,q)|{
            let c=q.invocation()?;
            let [i]=q.inputs().collect::<Vec<_>>()[..] else {return None};
            let local=p.vars[i.slot].key.local;
            body.local_decls[local].ty.is_unit().then(||(n,c.name.clone(),local.index()))
        }).collect::<Vec<_>>();
        out.push(json!({"calls":calls,"ops":evidence,"units":units,"results":results.1,"name":tcx.def_path_str(d),"body":d.local_def_index.as_u32(),
                        "source":area(tcx.def_span(d)),"points":points,"gotos":gotos,"cuts":written}));
    }
    Json::Array(out)
}
