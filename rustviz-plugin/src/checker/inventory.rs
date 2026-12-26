//! A compiler-only entry for the outside corpus and point probes.
//! No graph is contracted, no entry is hidden, no SVG is built.
use super::*;
pub(crate) mod anchors;
pub(crate) mod borders;
use crate::checker::session;
use serde_json::{json, Value as Json};

#[derive(Default, Serialize)]
pub(crate) struct Inventory {
    counts: BTreeMap<String,usize>,
    unknown: Vec<(String,String)>,
    missing: BTreeMap<String,usize>,
    skipped: Vec<String>,
    #[serde(skip_serializing_if="Vec::is_empty")]
    bodies: Vec<Json>,
}

impl Inventory {
    fn many(&mut self, key: &str, n: usize) { *self.counts.entry(key.into()).or_default() += n; }
    fn one(&mut self, key: &str) { self.many(key,1); }

    fn instruction(&mut self, a: &Step, side: &str) {
        self.one(&format!("points.{side}"));
        self.one(&format!("form.{:?}",a.form));
        if let Some(reason) = a.unlisted { *self.missing.entry(format!("{reason:?}")).or_default() += 1; }
        for u in &a.uses {
            self.one(&format!("access.{:?}",u.op));
            self.one(&format!("operands.{side}"));
        }
    }

    pub(crate) fn add(&mut self, t: &Table, b: &Body<'_>, full: bool) {
        self.one("bodies");
        self.many("places",t.vars.len());
        self.many("edges",t.graph.edges.len());
        let locations: usize = b.basic_blocks.iter().map(|block| block.statements.len()+1).sum();
        if t.steps.len()+t.detached.len()!=locations || t.steps.len()!=t.graph.nodes.len() {
            self.unknown.push((t.name.clone(),"instruction missing".into()));
        }
        for a in &t.steps { self.instruction(a,"normal"); }
        for d in &t.detached { self.instruction(&d.step, if d.cleanup { "cleanup" } else { "check" }); }
        for l in &t.borrows {
            self.one(match l.source {
                Source::Parameter => "origins.parameter",
                Source::Constant => "origins.constant",
                Source::Reference if l.guard.is_some() => "loan.guard",
                Source::Reference if !l.tracked => "origins.untracked",
                Source::Reference if l.unique => "loan.closure",
                Source::Reference if l.two_phase => "loan.two_phase",
                Source::Reference if l.how == Some(How::Mutable) => "loan.mutable",
                Source::Reference => "loan.shared",
            });
        }
        self.many("ends",t.relations.ends.len());
        self.many("chains",t.relations.chains.len());
        self.many("chains.empty",t.relations.chains.iter().filter(|s| s.via.is_empty()).count());
        for d in t.destruction.values() { self.one(&format!("drop.{:?}",d.frequency)); }
        for s in &t.saved {
            self.one("saved");
            self.one(&format!("saved.{:?}",s.origin));
            self.one(&format!("suspend.{:?}",s.suspension));
            if s.suspension == Suspension::Unknown || s.origin == SavedOrigin::Unknown {
                self.unknown.push((t.name.clone(),format!("saved field {} of variant {}",s.field,s.variant)));
            }
        }
        let mut values = Vec::new();
        for (place,v) in t.vars.iter().enumerate().filter(|(_,v)| v.parent.is_none() && !v.temporary()) {
            self.one(&format!("local.{:?}",v.storage));
            for (e,edge) in t.graph.edges.iter().enumerate() {
                // Compare the outgoing state to the point's incoming join.
                let prev = t.flow.certainty(&t.graph,place,At::Before(edge.from));
                let next = t.flow.certainty(&t.graph,place,At::Along(e));
                if prev != next { self.one("value_changes"); }
                if full && (prev.stored || next.stored) {
                    values.push(json!([place,e,t.state(place,At::Along(e))]));
                }
            }
        }
        if full {
            let locations: Vec<_> = t.graph.nodes.iter().map(|q| [q.at.block.index(), q.at.statement_index]).collect();
            let edges: Vec<_> = t.graph.edges.iter().map(|e| (e.from,e.to,e.again)).collect();
            let routes: Vec<_> = t.routes.paths.iter().collect();
            self.bodies.push(json!({
                "routes":routes,"sinks":(0..t.steps.len()).map(|n|t.routes.result(n)).collect::<Vec<_>>(),
                "name":t.name,"body":t.def.index.as_u32(),"places":t.vars,"locations":locations,"edges":edges,
                "steps":t.steps,"off_graph":t.detached,"sites":t.source.sites,"arms":t.source.arms,"ways":t.source.edges,
                "loans":t.borrows,"force":t.flow.borrows,"along":t.flow.along,"kept":t.relations.kept,
                "chains":t.relations.chains,"signature":t.signature,"ends":t.relations.ends,"last":t.limits.ends,
                "invalidates":t.relations.invalidates,"kills":t.relations.kills,"assigned":t.relations.assigned,
                "drops":t.destruction,"saved":t.saved,"values":values,
            }));
        }
    }
}

/// The same set of owners is used by the page and by compiler-only counts.
pub(crate) fn owners(tcx: TyCtxt<'_>) -> Vec<LocalDefId> {
    let mut defs = Vec::new();
    for d in tcx.hir_body_owners() {
        if session::has_body(tcx,d) && session::captured(d) { defs.push(d); }
    }
    defs.sort_by_key(|d| (tcx.def_span(*d).source_callsite().lo(), d.local_def_index.as_u32()));
    defs
}

/// Functions written inside a local `macro_rules!` expansion in the target file.
/// Their code lives in the macro definition rather than on the page, so they
/// are omitted from drawing and named in a note below the page instead.
/// A function passed as an argument to a macro keeps its user-written span and
/// is drawn normally.
pub(crate) fn target_bodies(
    tcx: TyCtxt<'_>,
    in_target: &dyn Fn(Span) -> bool,
) -> (Vec<LocalDefId>, Vec<(usize, String)>) {
    use rustc_hir::def::DefKind;
    use rustc_span::hygiene::{ExpnKind, MacroKind};
    let own_macro = |s: Span| {
        s.macro_backtrace().any(|m| {
            matches!(m.kind, ExpnKind::Macro(MacroKind::Bang, _))
                && m.macro_def_id.is_some_and(|d| d.is_local())
        })
    };
    let mut made: Vec<_> = tcx
        .hir_body_owners()
        .filter(|d| matches!(tcx.def_kind(*d), DefKind::Fn | DefKind::AssocFn))
        .filter_map(|d| {
            let span = tcx.def_span(d);
            if !own_macro(span) { return None; }
            let call = span.source_callsite();
            in_target(call).then_some((d, call))
        })
        .collect();
    made.sort_by_key(|(d, call)| (call.lo(), d.local_def_index.as_u32()));
    let skipped: std::collections::HashSet<_> = made.iter().map(|(d, _)| *d).collect();
    let owners = owners(tcx)
        .into_iter()
        .filter(|&d| {
            if !in_target(tcx.def_span(d).source_callsite()) { return false; }
            let root = tcx.typeck_root_def_id(d.to_def_id()).expect_local();
            !skipped.contains(&d) && !skipped.contains(&root)
        })
        .collect();
    let notes = made
        .into_iter()
        .map(|(d, call)| (tcx.row_of(call).0, tcx.def_path_str(d.to_def_id())))
        .collect();
    (owners, notes)
}

pub(crate) fn collect(tcx: TyCtxt<'_>, full: bool) -> Inventory {
    let mut report = Inventory::default();
    report.many("owners",tcx.hir_body_owners().count());
    report.skipped = tables(tcx, |d,t| report.add(t,&session::facts(tcx,d).body,full));
    report
}

/// Both inspectors visit precisely the tables admitted by the driver.
fn tables(tcx: TyCtxt<'_>, mut visit: impl FnMut(LocalDefId, &Table)) -> Vec<String> {
    let mut skipped = Vec::new();
    for d in owners(tcx) {
        if let Some(reason) = session::begin(tcx,d) {
            skipped.push(format!("{} {reason:?}",tcx.def_path_str(d)));
        } else {
            visit(d, &read(tcx,d));
        }
    }
    super::budget::finish();
    skipped
}

/// Written locations for independent checks on the full drawing.
pub(crate) struct Anchors<'a> {
    pub source: Option<&'a str>,
    pub bindings: BTreeMap<Slot, &'a (String, usize)>,
    pub instructions: Vec<Json>,
}

pub(crate) fn projections(
    tcx: TyCtxt<'_>, full: bool, mut visit: impl FnMut(&Table, Option<Anchors<'_>>),
) -> Vec<String> {
    let names = full.then(|| anchors::Names::scan(tcx));
    tables(tcx, |_,t| {
        if let Some(names) = &names {
            let file = tcx.sess.source_map().lookup_source_file(t.source.span.lo());
            visit(t, Some(Anchors {
                source: file.src.as_ref().map(|src| src.as_str()),
                bindings: names.columns(tcx,t),
                instructions: (0..t.steps.len()).map(|n| anchors::place(tcx,t,n)).collect(),
            }));
        } else {
            visit(t, None);
        }
    })
}

/// Test adapter for copies of programs with an argument-free marker
/// call at each insertion site. Its statement boundary is unambiguous
/// even at joins or when a brace is alone on its line. Reads the same
/// table as the uninstrumented page, never an answer file.
pub(crate) fn survey(tcx: TyCtxt<'_>) -> Vec<Json> {
    let mut report=vec![];
    let names=anchors::Names::scan(tcx);
    let with_ids=std::env::var("RV3_SURVEY").as_deref()==Ok("anchors");
    for d in owners(tcx) {
        let omitted=session::begin(tcx,d);
        if omitted.is_some() { continue; }
        let t=read(tcx,d);
        let ids=names.columns(tcx,&t);
        for (n,step) in t.steps.iter().enumerate() {
            if !step.invocation().is_some_and(|c| c.name.label()=="__rustviz_boundary") { continue; }
            let site=&t.source.sites[n];
            let mut vars=vec![];
            for (s,v) in t.vars.iter().enumerate() {
                if !matches!(v.storage,Storage::Argument|Storage::Binding|Storage::Capture)
                    || !(v.parent.is_none() || v.field || v.captured==Some(s)) { continue; }
                let a=t.state(s,At::Before(n));
                if !a.value.stored { continue; }
                let flags=[a.readable,a.writable,a.movable,a.assignable];
                let loans:Vec<_>=a.limits.iter().map(|l| (l.mode,t.vars[t.borrows[l.loan].place].name.text.clone())).collect();
                let taken:Vec<_>=a.lost.iter().map(|u| u.row).collect();
                vars.push(json!([v.label,v.row,s,flags,a.value,v.writable,v.can_move_out,v.ty.copy,loans,taken,a.blocked,v.storage]));
            }
            if with_ids {
                let nearby=anchors::neighbours(tcx,&t,n);
                report.push(json!([site.row,t.name,n,vars,ids,site.arms,nearby]));
            } else {report.push(json!([site.row,t.name,n,vars]));}
        }
    }
    crate::checker::budget::finish();
    report
}

/// The coordinates needed to test a rendered claim against the separate
/// compiler dump. A release key indexes the loan and its individual edge,
/// including the case where another predecessor brings a loan into a join.
pub(crate) fn witnesses(t:&Table) -> Json {
    // A drawing position on an edge has the MIR coordinate of its
    // departure. The cut identifies the exact outgoing edge. The
    // instruction inventory above remains one entry per MIR point.
    let positions=||t.source.sites.iter().enumerate().chain(
        t.source.edge_jumps().map(|(e,_,s)|(t.graph.edges[e].from,s)));
    let locations=positions().map(|(n,_)| {
        let at=t.graph.at(n);
        (at.block.as_u32(),at.statement_index)
    }).collect::<Vec<_>>();
    let mut releases=Vec::new();
    let mut arriving=Vec::new();
    for (i,r) in t.relations.ends.iter().enumerate() {
        let alive=|at| t.flow.loans(at).iter().any(|x|x.id==r.loan);
        let dest=r.edge.map(|e|t.graph.edges[e].to);
        let before=alive(At::Before(r.at));
        let during=t.steps[r.at].loan==Some(r.loan);
        let after=r.edge.is_some_and(|e|alive(At::Along(e)));
        let joined=dest.is_some_and(|n|alive(At::Before(n)));
        let surviving=t.graph.nodes[r.at].after.iter().filter(|&&e|alive(At::Along(e))).count();
        // Which named holders still reach this choice in MIR?
        // Keep the actual carriers, including those with no column.
        if surviving>0 && r.edge.is_some() {
            let carriers=t.relations.reasons(r.at).filter(|k|k.loan==r.loan)
                .map(|k|(k.by,t.vars[k.by].label.as_str(),k.for_drop)).collect::<Vec<_>>();
            for &s in &t.limits.ends[i].last {
                let present=t.flow.local_live(s,r.at);
                let adjacent=t.graph.nodes[r.at].before.iter().map(|&e| {
                    let n=t.graph.edges[e].from;
                    (n,t.flow.local_live(s,n),t.steps[n].uses.iter().any(|u|u.slot==s))
                }).collect::<Vec<_>>();
                arriving.push(json!([i,s,present,adjacent,carriers]));
            }
        }
        releases.push(json!({
            "loan":r.loan, "from":r.at, "to":dest, "edge":r.edge,
            "before":before, "during":during, "after":after, "joined":joined,
            "surviving":surviving, "step":t.steps[r.at].form,
            "last":r.last, "cause":t.limits.ends[i],
        }));
    }
    let temporaries=t.vars.iter().enumerate().filter(|(_,v)|v.parent.is_none() && v.temporary())
        .map(|(s,v)| {
            let a=&t.routes.uses[s];
            (s,(v.storage,v.row,a.inputs.len(),a.drops.len(),t.single(s)))
        }).collect::<BTreeMap<_,_>>();
    let lifetimes=t.temporaries.life.iter().map(|(&s,l)| {
        let proof=match *l {
            Lifetime::Drop {at}=>json!([t.vars[s].ty.needs_drop,t.destruction[&at]]),
            Lifetime::Keeper {at,loan,chain}=>json!([t.source.boundaries.contains(&at),
                t.flow.loans(At::Before(at)),t.relations.holders(at,loan).collect::<Vec<_>>(),
                t.relations.chains[chain]]),
        };
        (s,(l,proof))
    }).collect::<BTreeMap<_,_>>();
    let discriminants=t.cleanup.iter().enumerate().filter(|(_,c)|!c.tested.is_empty())
        .map(|(i,c)|(i,c.tested.iter().map(|(s,v,set)|(t.vars[*s].key.source(),v,set)).collect::<Vec<_>>()))
        .collect::<BTreeMap<_,_>>();
    let fields=t.field_ends.iter().map(|f| {
        let c=&t.cleanup[f.cleanup];
        json!({"end":f,"place":t.vars[f.slot].key.source(),"needs_drop":t.vars[f.slot].ty.needs_drop,
            "inputs":c.inputs.iter().map(|&at|t.flow.certainty(&t.graph,f.slot,at)).collect::<Vec<_>>()})
    }).collect::<Vec<_>>();
    let cleanup=t.cleanup.iter().map(|c| {
        let d=&t.destruction[&c.at];
        let part=d.destructors.get(&c.instruction).or_else(||d.parts.get(&c.instruction));
        let before=c.inputs.iter().map(|&at|(at,t.flow.certainty(&t.graph,c.place,at))).collect::<Vec<_>>();
        let owner=c.owner.map_or(t.vars[d.place].root(),|x|x.0);
        let mut row=json!({"place":t.vars[c.place].key.source(),"whole":t.vars[d.place].key.source(),
            "inputs":before,"jump":c.jump,"at":c.at,"destructor":d.destructors.contains_key(&c.place),
            "replaced":d.replaced,"frequency":c.frequency,"ladder":d.frequency,
            "member":c.member,"in_parts":c.in_parts,
            "owner_inputs":c.inputs.iter().map(|&at|t.flow.certainty(&t.graph,owner,at)).collect::<Vec<_>>(),
            "owner":c.owner.map(|(s,f)|(t.vars[s].key.source(),f)),"variants":c.variants,"guarded":c.guarded,
            "original":part.map_or(d.frequency,|p|p.frequency),
            "moves":c.lost.iter().map(|m|([m.at.block.index(),m.at.statement_index],m.row)).collect::<Vec<_>>(),
            "blocks":part.map_or(&d.blocks,|p|&p.blocks)});
        if let Some(cover)=c.cover {row["cover"]=json!(cover);}
        if c.instruction!=c.place {
            row["instruction"]=json!(t.vars[c.instruction].key.source());
        }
        if let Some(value)=c.contents_of(c.place) {
            row["contents"]=json!({"place":t.vars[value.slot].key.source(),
                "frequency":value.frequency,"outcome":c.outcome,
                "inputs":c.inputs.iter().map(|&at|(at,t.flow.certainty(&t.graph,value.slot,at))).collect::<Vec<_>>(),
                "moves":value.moved.iter().map(|m|([m.at.block.index(),m.at.statement_index],m.row)).collect::<Vec<_>>()});
        }
        if let Some(s)=c.intact {
            row["intact"]=json!({"place":t.vars[s].key.source(),
                "inputs":c.inputs.iter().map(|&at|(at,t.flow.certainty(&t.graph,s,at))).collect::<Vec<_>>()});
        }
        row
    }).collect::<Vec<_>>();
    // The page audit independently walks the normal edges from each
    // release, and checks the frontier of every multi-step operand route.
    let edges=t.graph.edges.iter().map(|e|[e.from,e.to]).collect::<Vec<_>>();
    let checked_inputs=t.source.ops.cuts.iter().enumerate().filter(|(_,c)|!c.analysis.is_empty())
        .map(|(i,c)|(i,c.analysis.iter().map(|l|[l.block.index(),l.statement_index]).collect::<Vec<_>>()))
        .collect::<BTreeMap<_,_>>();
    let cuts=t.source.ops.cuts.iter().map(|c|json!([c.first,c.last,c.points,c.ways,c.analysis.len()])).collect::<Vec<_>>();
    let routes=t.routes.paths.values().flatten().filter(|r|r.via.len()>1)
        .map(|r|r.via.iter().map(|q|q.at).collect::<Vec<_>>()).collect::<Vec<_>>();
    let pending=t.routes.pending.iter().flat_map(|(&n,es)|es.iter().map(move |&e| {
        let slot=t.steps[n].dest().unwrap();
        let value=t.flow.certainty(&t.graph,slot,At::Along(e));
        json!([n,e,slot,value,t.flow.local_live(slot,t.graph.edges[e].to)])
    })).collect::<Vec<_>>();
    let expression_ends=t.source.ops.written.iter().map(|s|s.end).collect::<Vec<_>>();
    let offsets=|s:Span|[s.lo().0,s.hi().0];
    let places=positions().map(|(n,q)|
        (offsets(q.span),q.statement,q.position,q.jump,offsets(t.graph.nodes[n].span.source_callsite()))).collect::<Vec<_>>();
    let tests=t.source.arms.iter().map(|a|(offsets(a.decision),offsets(a.span),a.selection().map(|(span,guard)|(offsets(span),guard.map(offsets))))).collect::<Vec<_>>();
    let ranges=t.source.ops.written.iter().map(|op|offsets(op.span)).collect::<Vec<_>>();
    let regions=(0..t.steps.len()).map(|n|t.source.region(n,None))
        .chain(t.source.edge_jumps().map(|(_,j,_)|source::Region::Jump(j))).collect::<Vec<_>>();
    let operations=t.source.ops.written.iter().map(|s|json!([s.before,s.after,s.arms,s.points,s.exits])).collect::<Vec<_>>();
    let ties=t.relations.tied.iter().enumerate().flat_map(|(n,row)|row.iter().map(move |k|
        (n,k.loan,k.by,k.for_drop,&t.relations.chains[k.chain].via))).collect::<Vec<_>>();
    let active=t.flow.along.iter().map(|loans|loans.iter().map(|l|l.id).collect::<Vec<_>>()).collect::<Vec<_>>();
    let decisions=positions().map(|(_,s)|(s.row,&s.arms)).collect::<Vec<_>>();
    // Some references (e.g. through shared input references) have
    // a place and endpoints but no rustc BorrowIndex. Expose their
    // internal identities only in the evidence, just as in releases.
    let issues=t.steps.iter().enumerate().filter_map(|(n,s)|s.loan.map(|id|(n,id))).collect::<Vec<_>>();
    json!({"body":t.def.index.as_u32(),"issues":issues,"reborrowed":t.routes.reborrowed,
        "decisions":decisions,"locations":locations,"releases":releases,"arriving":arriving,"ties":ties,"active":active,
        "arms":t.source.arms,"cuts":cuts,"checked_inputs":checked_inputs,"edges":edges,"operations":operations,"expression_ends":expression_ends,"regions":regions,"edge_arms":t.source.edges,"tests":tests,"places":places,"ranges":ranges,"routes":routes,"pending":pending,
        "field_ends":fields,"cleanup":cleanup,"discriminants":discriminants,"gaps":t.source.gaps,"insertions":t.source.insertions,
        "forks":t.source.forks,"temporaries":temporaries,"lifetimes":lifetimes})
}
