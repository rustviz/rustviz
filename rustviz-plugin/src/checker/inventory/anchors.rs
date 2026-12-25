//! Join a compiler question to a column without resolving a name
//! ourselves. In the probe copy only, `let _ = name;` asks the resolver
//! for a HirId. Wildcard patterns introduce no bindings. Use the ordinal
//! of a binding in its body to relate this HirId to the original program.
//! This is test instrumentation. The drawing never reads the probes.
use super::*;
use rustc_hir::{self as hir, def::Res, intravisit::{self,Visitor}};

#[derive(Default)]
pub(crate) struct Names {
    /// The canonical binding for all alternatives of an or-pattern.
    bindings: std::collections::HashMap<hir::HirId,(String,usize)>,
    references: BTreeMap<(String,usize,String),hir::HirId>,
}
struct Scan<'a,'tcx> {
    tcx:TyCtxt<'tcx>,
    names:&'a mut Names,
    owner:String,
    next:usize,
}

impl<'tcx> Visitor<'tcx> for Scan<'_,'tcx> {
    fn visit_pat(&mut self,p:&'tcx hir::Pat<'tcx>) {
        if let hir::PatKind::Binding(_,id,_,_)=p.kind {
            self.names.bindings.entry(id).or_insert_with(||(self.owner.clone(),self.next));
            self.next+=1;
        }
        intravisit::walk_pat(self,p);
    }
    fn visit_local(&mut self,l:&'tcx hir::LetStmt<'tcx>) {
        let lookup=|| {
            let hir::PatKind::Wild=l.pat.kind else {return None};
            let hir::ExprKind::Path(hir::QPath::Resolved(_,path))=l.init?.peel_drop_temps().kind else {return None};
            let Res::Local(id)=path.res else {return None};
            let [segment]=path.segments else {return None};
            Some((id,segment))
        };
        if let Some((id,segment))=lookup() {
            // The inserted references precede the original source.
            let r=self.tcx.row_of(l.span.source_callsite()).0;
            let key=(self.owner.clone(),r,segment.ident.name.to_string());
            self.names.references.entry(key).or_insert(id);
        }
        intravisit::walk_local(self,l);
    }
}

impl Names {
    pub fn scan(tcx:TyCtxt<'_>)->Self {
        let mut names=Self::default();
        for d in tcx.hir_body_owners() {
            let Some(body)=tcx.hir_maybe_body_owned_by(d) else {continue};
            let owner=tcx.def_path_str(d);
            Scan {tcx,names:&mut names,owner,next:0}.visit_body(body);
        }
        names
    }
    fn root(tcx:TyCtxt<'_>,t:&Table,slot:Slot)->Option<hir::HirId> {
        let v=&t.vars[slot];
        if let Some(captured)=v.captured {
            let fields=tcx.closure_captures(t.def.expect_local());
            return t.vars[captured].key.projection.iter().find_map(|part| match *part {
                Part::Field(i)=>fields.get(i).map(|p|p.get_root_variable()),
                _=>None,
            });
        }
        t.source.bindings.get(&v.root()).map(|binding|binding.id)
    }
    pub fn columns(&self,tcx:TyCtxt<'_>,t:&Table)->BTreeMap<Slot,&(String,usize)> {
        t.vars.iter().enumerate().filter_map(|(s,_)| {
            let id=Self::root(tcx,t,s)?;
            Some((s,self.bindings.get(&id)?))
        }).collect()
    }
    pub fn resolved(&self)->Vec<Json> {
        self.references.iter().map(|((owner,r,name),id)|
            json!([owner,r,name,self.bindings.get(id)])
        ).collect()
    }
}

/// A stable description of an instruction on either side of the marker.
/// A prefix shifts source columns, so measure from the right margin.
pub(crate) fn place(tcx:TyCtxt<'_>, t:&Table, n:Point) -> Json {
    let v=&t.graph.nodes[n];
    let site=&t.source.sites[n];
    let step=&t.steps[n];
    let s=v.span.source_callsite();
    let col=if s.is_dummy() {None} else {
        let loc=tcx.sess.source_map().lookup_char_pos(s.lo());
        loc.file.get_line(loc.line.saturating_sub(1)).map(|line|line.chars().count().saturating_sub(loc.col.0))
    };
    let uses=step.uses.iter().map(|u|(u.op,&t.vars[u.slot].label)).collect::<Vec<_>>();
    json!([site.row,col,step.form,uses])
}

/// The first non-probe instruction(s) in each direction. Markers can
/// follow each other, as on a run of comment lines.
pub(crate) fn neighbours(tcx:TyCtxt<'_>,t:&Table,n:Point)->[Vec<Json>;2] {
    [Direction::Backward, Direction::Forward].map(|direction| {
        let mut out=vec![];
        t.graph.visit([n],direction,false,|p|{
            let node=&t.graph.nodes[p];
            let span=node.span.source_callsite();
            if span.is_dummy() {return true}
            let loc=tcx.sess.source_map().lookup_char_pos(span.lo());
            let inserted=loc.file.get_line(loc.line.saturating_sub(1)).is_some_and(|line|
                line.find("/*rv-cut*/").is_some_and(|at| at>loc.col.0));
            let site=&t.source.sites[p];
            if inserted || matches!(site.position, Position::Silent|Position::Meet) {return true}
            out.push(place(tcx,t,p));
            false
        });
        out
    })
}
