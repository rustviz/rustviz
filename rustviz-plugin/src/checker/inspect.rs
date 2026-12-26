//! Completeness control. This starts from compiler body owners before
//! layout, captions, or any product extraction. The wire format records
//! operand occurrence, move path, concrete successor and projection
//! separately. A second process joins the streams after rendering.
mod c9;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, TwoPhaseActivation};
use rustc_middle::{
    mir::{visit::Visitor, *},
    ty::{self, TyCtxt},
};
use rustc_mir_dataflow::{
    impls::{MaybeInitializedPlaces, MaybeLiveLocals, MaybeUninitializedPlaces},
    move_paths::{LookupResult, MoveData},
    Analysis,
};
use rustc_span::{hygiene::ExpnKind, Span};
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{BufWriter, Write},
};

fn pos(at: Location) -> [u32; 2] {
    [at.block.as_u32(), at.statement_index as u32]
}

/// Preserve the compiler's indices on both sides of each transfer.
/// An operand can account for more than one path (a pattern like
/// `tail @ ..`). StorageDead also gets a MoveOut, without an operand.
fn move_data(b:&Body<'_>, data:&MoveData<'_>) -> Value {
    use rustc_mir_dataflow::move_paths::InitLocation;
    let paths:Vec<_>=data.move_paths.iter().map(|p|
        (p.parent.map(|i|i.index()),slot(p.place))).collect();
    let moves:Vec<_>=data.moves.iter().map(|m|{
        let at=m.source;
        let dead=b[at.block].statements.get(at.statement_index)
            .is_some_and(|stmt|matches!(stmt.kind,StatementKind::StorageDead(_)));
        (pos(at),m.path.index(),dead)
    }).collect();
    let inits:Vec<_>=data.inits.iter().map(|init| {
        let at=match init.location {
            InitLocation::Argument(local)=>json!(local.index()),
            InitLocation::Statement(at)=>json!(pos(at)),
        };
        (at,init.path.index(),format!("{:?}",init.kind))
    }).collect();
    json!({"paths":paths,"moves":moves,"inits":inits})
}

fn slot(p: Place<'_>) -> Value {
    let projection:Vec<_>=p.projection.iter().map(|e|match e{
        ProjectionElem::Deref=>json!("deref"),
        ProjectionElem::Field(f,_)=>json!({"field":f.index()}),
        ProjectionElem::Index(l)=>json!({"index":l.index()}),
        ProjectionElem::Downcast(_,v)=>json!({"downcast":v.index()}),
        ProjectionElem::ConstantIndex{offset,min_length,from_end}=>json!({"constant_index":{"offset":offset,"min_length":min_length,"from_end":from_end}}),
        ProjectionElem::Subslice{from,to,from_end}=>json!({"subslice":{"from":from,"to":to,"from_end":from_end}}),
        ProjectionElem::OpaqueCast(t)=>json!({"opaque_cast":t.to_string()}),
        ProjectionElem::UnwrapUnsafeBinder(t)=>json!({"unwrap_unsafe_binder":t.to_string()}),
    }).collect();
    json!({"local":p.local.index(),"projection":projection})
}

// The diagnostic ledger sometimes observes field drops only on a
// projected column (including behind Box). Keep the actual field
// declarations of the parent types, including the active downcast.
fn fields<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: Place<'tcx>) -> Vec<Option<String>> {
    place.iter_projections().filter_map(|(parent, step)| {
        let ProjectionElem::Field(i, _) = step else { return None };
        let parent = parent.ty(body, tcx);
        Some(match parent.ty.kind() {
            ty::Tuple(_) => Some(i.index().to_string()),
            ty::Adt(def, _) => {
                let index = parent.variant_index.map_or(0, |v| v.index());
                def.variants().iter().nth(index)?.fields.get(i).map(|f| f.name.to_string())
            }
            _ => None,
        })
    }).collect()
}

fn constant_usize<'tcx>(tcx: TyCtxt<'tcx>, op: &Operand<'tcx>) -> Option<u64> {
    let c = op.constant()?;
    if c.const_.ty() != tcx.types.usize { return None }
    u64::try_from(c.const_.try_to_scalar_int()?.to_bits_unchecked()).ok()
}

fn constant_bool(op: &Operand<'_>) -> Option<bool> {
    let Operand::Constant(c) = op else { return None };
    if !c.const_.ty().is_bool() { return None }
    match c.const_.try_to_scalar_int()?.to_bits_unchecked() {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn source(tcx: TyCtxt<'_>, mut span: Span) -> Value {
    let mut macros = vec![];
    let mut lowering = vec![];
    let written = [span.lo().0, span.hi().0];
    while span.from_expansion() {
        let id = span.ctxt().outer_expn();
        let data = id.expn_data();
        match data.kind {
            ExpnKind::Macro(_, name) => macros.push(json!([format!("{id:?}"), name.to_string()])),
            k => lowering.push(format!("{k:?}")),
        }
        if span.ctxt() == data.call_site.ctxt() {
            break;
        }
        span = data.call_site;
    }
    let line = tcx.sess.source_map().lookup_char_pos(span.lo()).line;
    json!({"line":line,"callsite":[span.lo().0,span.hi().0],"span":written,"macros":macros,"lowering":lowering})
}

#[derive(Default)]
struct Operands<'tcx>(Vec<Operand<'tcx>>, BTreeSet<Local>, Vec<Place<'tcx>>);
impl<'tcx> Visitor<'tcx> for Operands<'tcx> {
    fn visit_operand(&mut self, op: &Operand<'tcx>, at: Location) {
        self.0.push(op.clone());
        self.super_operand(op, at);
    }
    fn visit_place(&mut self, p: &Place<'tcx>, ctx: visit::PlaceContext, at: Location) {
        if ctx.is_use()
            && !ctx.is_drop()
            && (!ctx.is_place_assignment() || !p.projection.is_empty())
        {
            self.1.insert(p.local);
        }
        self.2.push(*p);
        self.super_place(p, ctx, at)
    }
}

/// Independent of the list of columns or the rules chosen for them.
/// Include prefixes, because a field can be used only via dereference.
fn targets<'tcx>(tcx:TyCtxt<'tcx>, body:&Body<'tcx>, places:Vec<Place<'tcx>>)->Value {
    use ty::TypeVisitableExt;
    let mut seen=std::collections::HashSet::new();
    let mut results=Vec::new();
    let copies=|t|tcx.type_is_copy_modulo_regions(body.typing_env(tcx),t);
    let mut record=|p:Place<'tcx>| {
        if !seen.insert(p) {return}
        let ty=tcx.erase_and_anonymize_regions(p.ty(body,tcx).ty);
        if ty.has_escaping_bound_vars() {return}
        let target=match *ty.kind() {
            ty::Ref(_,target,m)=>Some((if m.is_mut() {"mut"}else{"shared"},copies(target))),
            _=>None,
        };
        let index=match *ty.peel_refs().kind() {
            ty::Slice(x)=>Some(("slice",copies(x))),
            ty::Array(x,_)=>Some(("array",copies(x))),
            ty::Adt(d,args) if tcx.is_diagnostic_item(rustc_span::sym::Vec,d.did())=>
                Some(("vec",copies(args.type_at(0)))),
            _=>None,
        };
        if target.is_some() || index.is_some() {
            results.push(json!([slot(p),target,index]));
        }
    };
    for l in body.local_decls.indices() {record(Place::from(l));}
    for p in places {
        for (base,_) in p.iter_projections() {record(base.to_place(tcx));}
        record(p);
    }
    Value::Array(results)
}

fn execution_edges(b: &Body<'_>, at: Location) -> Vec<Location> {
    let data = &b[at.block];
    if at.statement_index < data.statements.len() {
        return vec![at.successor_within_block()];
    }
    let term = data.terminator();
    match term.kind {
        TerminatorKind::FalseEdge { real_target, .. }
        | TerminatorKind::FalseUnwind { real_target, .. } => vec![real_target.start_location()],
        _ => term.successors().map(|bb| bb.start_location()).collect(),
    }
}

// Sample each incoming execution edge before merging. A return
// suffix may contain further joins (short-circuit expressions),
// so retain their edges too. This is a replay of rustc's actual
// dataflow transfers including successful return destinations.
fn drop_arrivals(b:&Body<'_>,real:&BTreeSet<BasicBlock>,stop:BasicBlock)->Vec<Vec<BasicBlock>> {
    let mut pending=vec![vec![stop]];
    let mut result=vec![];
    while let Some(route)=pending.pop(){
        let head=route[0];
        for &previous in &b.basic_blocks.predecessors()[head] {
            if !real.contains(&previous) || b[previous].is_cleanup {continue}
            let mut successors=execution_edges(b,b.terminator_loc(previous));
            successors.retain(|p|!b[p.block].is_cleanup);
            if !successors.contains(&head.start_location()){continue}
            let mut path=vec![previous];
            path.extend_from_slice(&route);
            if successors.len()==1 && !route.contains(&previous) {pending.push(path.clone())}
            result.push(path);
        }
    }
    result
}
fn replay_arrival<'tcx,A:Analysis<'tcx>>(
    state:&mut rustc_mir_dataflow::ResultsCursor<'_,'tcx,A>,
    b:&Body<'tcx>,route:&[BasicBlock],
){
    state.seek_after_primary_effect(b.terminator_loc(route[0]));
    for pair in route.windows(2) {
        let prev=pair[0];
        let next=pair[1];
        if let TerminatorEdges::AssignOnReturn{return_,place,..}=b[prev].terminator().edges(){
            if return_.contains(&next){
                state.apply_custom_effect(|a,s|a.apply_call_return_effect(s,prev,place));
            }
        }
        let data=&b[next];
        for (i,statement) in data.statements.iter().enumerate(){
            let at=Location{block:next,statement_index:i};
            state.apply_custom_effect(|a,s|a.apply_primary_statement_effect(s,statement,at));
        }
        if next!=*route.last().unwrap(){
            state.apply_custom_effect(|a,s|{
                let _=a.apply_primary_terminator_effect(s,data.terminator(),b.terminator_loc(next));
            });
        }
    }
}

fn field_type<'tcx>(tcx:TyCtxt<'tcx>, b:&Body<'tcx>, field:&ty::FieldDef,
                    args:ty::GenericArgsRef<'tcx>) -> ty::Ty<'tcx> {
    let value=tcx.type_of(field.did).instantiate(tcx,args);
    tcx.try_normalize_erasing_regions(b.typing_env(tcx),value)
        .unwrap_or_else(|_| value.skip_norm_wip())
}

// Form a covering set of move paths for all destructor-bearing
// parts. Only expand ordinary products without their own destructor.
// A missing child is not evidence of an uninitialized field: retain
// its nearest tracked parent as an obligation in that case.
fn glue_paths<'tcx>(tcx:TyCtxt<'tcx>,body:&Body<'tcx>,moves:&MoveData<'tcx>,p:Place<'tcx>)->Vec<Value>{
    let mut pending=vec![p];
    let mut parts=vec![];
    while let Some(place)=pending.pop(){
        let ty=tcx.erase_and_anonymize_regions(place.ty(body,tcx).ty);
        if !ty.needs_drop(tcx,body.typing_env(tcx)){continue}
        if let ty::Array(_,length)=*ty.kind(){
            if let Some(len)=length.try_to_target_usize(tcx){
                // Expand only if every exact child is present. Bound
                // the work by the available number of move paths.
                if len>0 && len<=moves.move_paths.len() as u64 {
                    let children=(0..len).map(|offset|place.project_deeper(&[
                        ProjectionElem::ConstantIndex{offset,min_length:len,from_end:false}],tcx));
                    let children=children.take_while(|q|matches!(moves.rev_lookup.find(q.as_ref()),LookupResult::Exact(_))).collect::<Vec<_>>();
                    if children.len()==len as usize{
                        pending.extend(children);
                        continue;
                    }
                }
            }
        }
        let fields=match *ty.kind(){
            ty::Tuple(fields)=>fields.iter().collect::<Vec<_>>(),
            ty::Adt(def,args) if def.is_struct() && !def.has_dtor(tcx) =>
                def.non_enum_variant().fields.iter().map(|f|field_type(tcx,body,f,args)).collect(),
            _=>vec![],
        };
        if fields.is_empty() {
            parts.push(slot(place));
            continue;
        }
        for (i,t) in fields.into_iter().enumerate(){
            if !tcx.erase_and_anonymize_regions(t).needs_drop(tcx,body.typing_env(tcx)){continue}
            let child=place.project_deeper(&[ProjectionElem::Field(rustc_abi::FieldIdx::from_usize(i),t)],tcx);
            if matches!(moves.rev_lookup.find(child.as_ref()),LookupResult::Exact(_)){
                pending.push(child)
            }else{
                parts.push(slot(place))
            }
        }
    }
    parts
}

fn reachable(b: &Body<'_>) -> BTreeSet<BasicBlock> {
    let mut reached = BTreeSet::new();
    let mut work = vec![START_BLOCK];
    while let Some(bb) = work.pop() {
        if reached.insert(bb) {
            work.extend(
                execution_edges(b, b.terminator_loc(bb))
                    .into_iter()
                    .map(|l| l.block),
            )
        }
    }
    reached
}

// Retain every cleanup and every borrow-check edge. The independent
// comparison can then distinguish a coercion of a constant, an external
// move in a macro, a fake read, an ordinary edge or a real cleanup.
// Only a written method expression directly discarded by a semicolon
// qualifies. The return value of a shadowing method or a nested call
// is not covered by the map-insertion decision.
fn ignored_insert(tcx:TyCtxt<'_>,b:&Body<'_>,at:Location)->bool{
    use rustc_hir::{intravisit::{self,Visitor},ExprKind,Stmt,StmtKind};
    struct Discard(Span,bool);
    impl<'v> Visitor<'v> for Discard{
        fn visit_stmt(&mut self,s:&'v Stmt<'v>){
            if let StmtKind::Semi(e)=s.kind{
                self.1|=e.span==self.0 && matches!(e.kind,ExprKind::MethodCall(..));
            }
            intravisit::walk_stmt(self,s)
        }
    }
    let span=b.source_info(at).span;
    if span.is_dummy() || span.from_expansion(){return false}
    let Some(h)=b.source.def_id().as_local().and_then(|d|tcx.hir_maybe_body_owned_by(d)) else{return false};
    let mut discard=Discard(span,false);
    discard.visit_expr(h.value);
    discard.1
}
// Diagnostic only. Walk substituted fields as well as type arguments.
// A concrete ADT with no lifetime parameters can still store &'static T
// or a raw pointer. Unknown layouts and type parameters fail closed.
fn plain<'tcx>(tcx: TyCtxt<'tcx>, body:&Body<'tcx>, t: ty::Ty<'tcx>, depth: usize) -> bool {
    use ty::TypeVisitableExt;
    if depth == 0 || t.has_param() || t.has_infer() || t.has_aliases() {
        return false;
    }
    let next = |field| plain(tcx,body,field, depth - 1);
    match *t.kind() {
        ty::Bool | ty::Char | ty::Int(_) | ty::Uint(_) | ty::Float(_) | ty::Never => true,
        ty::Tuple(fields) => fields.iter().all(next),
        ty::Array(elem, _) => next(elem),
        ty::Adt(def, args) => args.iter().all(|a| match a.kind() {
            ty::GenericArgKind::Lifetime(_) => false,
            ty::GenericArgKind::Type(t) => next(t),
            ty::GenericArgKind::Const(_) => true,
        }) && def.all_fields().all(|f| next(field_type(tcx,body,f,args))),
        ty::Closure(_, args) => args.as_closure().upvar_tys().iter().all(next),
        _ => false,
    }
}

/// The parts of a place whose own drop does something, itself included, as
/// far down as they are fields of tuples and structs. (`glue_paths` stops
/// where rustc follows no move.)
fn drop_parts<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, p: Place<'tcx>) -> Vec<Value> {
    let (mut pending, mut parts) = (vec![p], Vec::new());
    while let Some(place) = pending.pop() {
        let ty = tcx.erase_and_anonymize_regions(place.ty(body, tcx).ty);
        if !ty.needs_drop(tcx, body.typing_env(tcx)) { continue }
        parts.push(slot(place));
        let fields = match *ty.kind() {
            ty::Tuple(fields) => fields.iter().collect::<Vec<_>>(),
            ty::Adt(def, args) if def.is_struct() && !def.is_box() => def.non_enum_variant().fields.iter()
                .map(|f| field_type(tcx,body,f,args)).collect(),
            _ => Vec::new(),
        };
        pending.extend(fields.into_iter().enumerate().map(|(i, t)| place.project_deeper(&[ProjectionElem::Field(rustc_abi::FieldIdx::from_usize(i), t)], tcx)));
    }
    parts
}

fn scan<'tcx>(tcx: TyCtxt<'tcx>, raw: &BodyWithBorrowckFacts<'tcx>) -> Value {
    let b = &raw.body;
    let id = b.source.def_id();
    let props = |place: Place<'tcx>| {
        let t = tcx.erase_and_anonymize_regions(place.ty(b,tcx).ty);
        json!({"plain":plain(tcx,b,t,24),"glue":t.needs_drop(tcx,b.typing_env(tcx))})
    };
    let mut events = Vec::new();
    let mut distinct_types = Vec::new();
    // Keep the source receiver available to raw-inventory consumers.
    // A bare receiver and an explicit &*r have different HIR nodes.
    struct Receivers<'v>(Vec<(Span,Span)>,Vec<Span>,TyCtxt<'v>,Vec<(Span,ty::Ty<'v>)>,Option<&'v ty::TypeckResults<'v>>,Vec<Value>);
    impl<'v> rustc_hir::intravisit::Visitor<'v> for Receivers<'v>{
        fn visit_stmt(&mut self,s:&'v rustc_hir::Stmt<'v>){
            if let rustc_hir::StmtKind::Let(l)=s.kind {
                if let Some(e) = l.init.filter(|e| matches!(l.pat.kind,rustc_hir::PatKind::Wild) && !e.span.from_expansion()) {
                    self.1.push(e.span);
                }
            }
            rustc_hir::intravisit::walk_stmt(self,s)
        }
        fn visit_expr(&mut self,e:&'v rustc_hir::Expr<'v>){
            use rustc_hir::ExprKind;
            use ty::adjustment::{Adjust,AutoBorrow};
            // Array lengths in a struct or associated type have an
            // anonymous const body. Never query typeck on that item.
            if let Some(typeck)=self.4.filter(|t|t.hir_owner==e.hir_id.owner) {
            for adj in typeck.expr_adjustments(e) {
                if matches!(adj.kind,Adjust::Borrow(AutoBorrow::Ref(..))) {
                    self.3.push((e.span,self.2.erase_and_anonymize_regions(adj.target)));
                }
            }
            }
            if let ExprKind::Assign(left,_,_) | ExprKind::AssignOp(_,left,_) = e.kind {
                self.5.push(json!({
                    "assign_op":matches!(e.kind,ExprKind::AssignOp(..)),
                    "expr":source(self.2,e.span),
                    "left":source(self.2,left.span),
                }));
            }
            if let ExprKind::MethodCall(_,r,args,_)=e.kind{
                if args.is_empty() && !e.span.from_expansion() && !r.span.from_expansion()
                    && matches!(r.kind,ExprKind::Path(..)){
                    self.0.push((e.span,r.span));
                }
            }
            rustc_hir::intravisit::walk_expr(self,e)
        }
    }
    let typeck=id.as_local().filter(|&d|tcx.has_typeck_results(d)).map(|d|tcx.typeck(d));
    let mut receivers=Receivers(vec![],vec![],tcx,vec![],typeck,vec![]);
    if let Some(h)=id.as_local().and_then(|d|tcx.hir_maybe_body_owned_by(d)){
        rustc_hir::intravisit::Visitor::visit_body(&mut receivers,h);
    }
    let moves = MoveData::gather_moves(b, tcx, |_| true);
    let mut initialized = MaybeInitializedPlaces::new(tcx, b, &moves)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut uninit = MaybeUninitializedPlaces::new(tcx, b, &moves)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut live = MaybeLiveLocals
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let mut borrows = Borrows::new(tcx, b, &raw.region_inference_context, &raw.borrow_set)
        .iterate_to_fixpoint(tcx, b, None)
        .into_results_cursor(b);
    let caller: Vec<_> = b
        .args_iter()
        .filter(|&l| b.local_decls[l].ty.is_ref())
        .collect();
    let reachable = reachable(b);
    let mut sites = BTreeMap::new();
    let mut blocks = vec![];
    let mut loans = vec![];
    // Additional typing evidence for the independent inventory. Keep
    // the occurrence order and identities in events unchanged. A local's
    // type alone cannot tell us what an intervening field dereferences.
    let mut places=b.var_debug_info.iter().filter_map(|v|match v.value {
        VarDebugInfoContents::Place(p)=>Some(p), _=>None,
    }).collect::<Vec<_>>();
    let mut projected_refs = Vec::new();
    let mut const_refs = Vec::new();
    let mut array_coercions = Vec::new();
    let mut unindexed_regions = BTreeSet::new();
    let mut indexed_regions = BTreeSet::new();
    for (k, (&issue, bd)) in raw.borrow_set.location_map().iter().enumerate() {
        let activation = bd.activation_location();
        let mut item = json!({"loan":k,"at":pos(issue),"place":slot(bd.borrowed_place()),"store":slot(bd.assigned_place()),"kind":format!("{:?}",bd.kind())});
        if let TwoPhaseActivation::ActivatedAt(at) = activation {
            item["activate"] = json!(pos(at));
            events.push(
                json!({"k":"Activation","at":pos(at),"loan":k,"place":slot(bd.borrowed_place())}),
            );
        }
        loans.push(item);
    }
    // A cleanup edge can keep a loan live on a normal path even
    // when we never display cleanup effects. Re-solve exactly the
    // same rustc input facts with just those edges removed. Compare
    // only normal points and require the actual NLL loan to be in scope.
    let mut cleanup_keeps = BTreeSet::new();
    let mut drop_live = BTreeSet::new();
    let mut have_live = false;
    if let (Some(input), Some(table)) = (&raw.input_facts, &raw.location_table) {
        if !input.var_dropped_at.is_empty() {
            have_live = true;
            let complete = super::origins::solve(input);
            let locations = || {
                b.basic_blocks.indices().flat_map(|block| {
                    (0..=b[block].statements.len()).map(move |statement_index| Location {
                        block,
                        statement_index,
                    })
                })
            };
            for at in locations() {
                for point in [table.start_index(at), table.mid_index(at)] {
                    if let Some(ls) = complete.var_drop_live_on_entry.get(&point) {
                        drop_live.extend(ls.iter().map(|&l| (at, l)));
                    }
                }
            }
            if !input.drop_of_var_derefs_origin.is_empty()
                && b.basic_blocks.iter().any(|d| d.is_cleanup)
            {
                let mut reduced = input.clone();
                reduced
                    .cfg_edge
                    .retain(|&(_, to)| !b[table.to_location(to).block].is_cleanup);
                let normal = super::origins::solve(&reduced);
                for at in locations() {
                    let point = table.start_index(at);
                    let Some(ls) = complete.loan_live_at.get(&point) else {
                        continue;
                    };
                    if !reachable.contains(&at.block) || b[at.block].is_cleanup {
                        continue;
                    }
                    let lost = ls.iter().filter(|l| {
                        !normal
                            .loan_live_at
                            .get(&point)
                            .is_some_and(|set| set.contains(l))
                    });
                    for &l in lost {
                        borrows.seek_before_primary_effect(at);
                        if borrows.get().contains(l) {
                            cleanup_keeps.insert((l.index(), pos(at)));
                        }
                    }
                }
            }
        }
    }
    let mut debug = BTreeMap::<Local, Vec<_>>::new();
    for v in &b.var_debug_info {
        if let VarDebugInfoContents::Place(p) = v.value {
            debug.entry(p.local).or_default().push(json!({"name":v.name.to_string(),"place":slot(p),"source":source(tcx,v.source_info.span)}))
        }
    }
    if b.is_custom_mir() && b.spread_arg.is_none() {
        let params=tcx.hir_body_owned_by(b.source.def_id().expect_local()).params;
        if b.arg_count==params.len(){
            for l in b.args_iter(){
                let pat=params[l.index()-1].pat;
                let rustc_hir::PatKind::Binding(m,_,ident,None)=pat.kind else{continue};
                if matches!(m.0,rustc_hir::ByRef::No) && b.local_decls[l].source_info.span==ident.span &&
                    !ident.span.from_expansion() && !debug.contains_key(&l){
                    debug.insert(l,vec![json!({"name":ident.name.to_string(),"place":slot(Place::from(l)),
                        "source":source(tcx,ident.span),"custom_input":true})]);
                }
            }
        }
    }
    let file = tcx
        .sess
        .source_map()
        .lookup_source_file(b.span.source_callsite().lo());
    let markers = file
        .src
        .as_deref()
        .map(|s| crate::checker::file::source_markers(s))
        .unwrap_or_default();
    // Keep the provenance of hidden items for the refusal ledger.
    // A hidden item is not a skipped let and does not qualify for C5.
    let mut hidden_owner=None;
    if !markers.is_empty() {
        let mut owner=Some(id);
        while let Some(item)=owner {
            // The crate root can share line 1 with a hidden import.
            if item.is_crate_root(){break}
            use rustc_hir::def::DefKind;
            // Only a marked definition or enclosing item that the
            // source panel actually hides can hide a body. In
            // particular a marker on a module never hides its contents.
            let span=tcx.def_span(item);
            let item_hidden=matches!(tcx.def_kind(item),
                DefKind::Fn|DefKind::AssocFn|DefKind::Impl{..}|DefKind::Trait|
                DefKind::Static{..}|DefKind::Const{..}|DefKind::AssocConst{..});
            let loc=tcx.sess.source_map().lookup_char_pos(span.lo());
            if item_hidden && !span.from_expansion() && loc.file.start_pos==file.start_pos &&
                matches!(markers.get(&loc.line),Some((_,crate::checker::file::SkipKind::Hide))) {
                hidden_owner=Some(loc.line);
                break;
            }
            owner=tcx.opt_parent(item);
        }
    }
    let poll=matches!(tcx.coroutine_kind(id.expect_local()),
        Some(rustc_hir::CoroutineKind::Desugared(rustc_hir::CoroutineDesugaring::Async,_)));
    // A parameter on the parent need not occur in the projected field.
    // Keep the substitutions of tracked product fields for the independent
    // reader. A concrete parent's fields already have no free parameters.
    let mut generic_fields = BTreeMap::<Local, Vec<Value>>::new();
    for path in moves.move_paths.iter() {
        use ty::TypeVisitableExt;
        let p = path.place;
        if p.projection.is_empty()
            || !b.local_decls[p.local].ty.has_param()
            || !p.projection.iter().all(|step| matches!(step, ProjectionElem::Field(..)))
        {
            continue;
        }
        let t = tcx.erase_and_anonymize_regions(p.ty(b, tcx).ty);
        generic_fields.entry(p.local).or_default().push(json!({
            "place": slot(p), "ty": t.to_string(), "has_param": t.has_param(),
            "needs_drop": t.needs_drop(tcx, b.typing_env(tcx))
        }));
    }
    let vars:Vec<_>=b.local_decls.iter_enumerated().map(|(l,d)|{
        use ty::TypeVisitableExt;
        let mut v=json!({"immutable_ref":matches!(d.ty.kind(),ty::Ref(_,_,m) if !m.is_mut()),"user":d.is_user_variable(),"arg":b.args_iter().any(|a|a==l),"ty":tcx.erase_and_anonymize_regions(d.ty).to_string(),
            "needs_drop":tcx.erase_and_anonymize_regions(d.ty).needs_drop(tcx,b.typing_env(tcx)),"source":source(tcx,d.source_info.span)});
        if v["needs_drop"] == true {
            v["has_param"] = json!(d.ty.has_param());
            if let Some(fields) = generic_fields.remove(&l) {
                v["generic_fields"] = Value::Array(fields);
            }
        }
        if l.index()>1 && b.args_iter().any(|a|a==l) &&
            matches!(tcx.def_kind(id),rustc_hir::def::DefKind::Closure) &&
            tcx.hir_maybe_body_owned_by(id.expect_local()).is_some_and(|h|
               h.params.len()+1==b.arg_count &&
               matches!(h.params[l.index()-2].pat.kind,rustc_hir::PatKind::Wild)){
            v["closure_wild"]=json!(l.index()-1);
        }
        if l.index()>1 && b.args_iter().any(|a|a==l) && d.ty.is_unit() &&
            matches!(tcx.def_kind(id),rustc_hir::def::DefKind::Closure) &&
            tcx.hir_maybe_body_owned_by(id.expect_local()).is_some_and(|h|
               h.params.len()+1==b.arg_count &&
               matches!(h.params[l.index()-2].pat.kind,rustc_hir::PatKind::Tuple([],rest) if rest.as_opt_usize().is_none())){
            v["closure_unit"]=json!(l.index()-1);
        }
        if let ty::Coroutine(def,args)=*d.ty.kind() {
            if poll && l.index()==1 && b.args_iter().any(|a|a==l) && def==id {
                let fields=args.as_coroutine().upvar_tys();
                v["frame"]=json!({"body":id.index.as_u32(),"fields":fields.len(),
                    "resources":fields.iter().enumerate().filter_map(|(i,t)|
                        t.needs_drop(tcx,b.typing_env(tcx)).then_some(i)).collect::<Vec<_>>()});
            }
        }
        if poll && l.index()==2 && b.args_iter().any(|a|a==l) {v["resume"]=json!(true)}
        // Distinct fields of these products partition the whole.
        // Exclude unions, variants and arbitrary Deref targets.
        match *d.ty.kind() {
            ty::Tuple(fields)=>v["product_fields"]=json!(fields.len()),
            ty::Adt(adt,_) if adt.is_struct() && !adt.has_dtor(tcx)=>
                v["product_fields"]=json!(adt.non_enum_variant().fields.len()),
            _=>{}
        }
        v["ref"]=json!(d.ty.is_ref());
        v["guard_ref"]=json!(d.is_ref_for_guard());
        v["mutable"]=json!(d.mutability.is_mut());
        // Observe the original capture, independently of the place table.
        // Debug names alone cannot distinguish the reference from its target.
        if l.index()==1 && tcx.is_closure_like(id) {
            let fields=tcx.closure_captures(id.expect_local()).iter().map(|up| {
                let kind = match up.info.capture_kind {
                    ty::UpvarCapture::ByValue => "Value",
                    ty::UpvarCapture::ByUse => "Use",
                    ty::UpvarCapture::ByRef(ty::BorrowKind::Immutable) => "Shared",
                    ty::UpvarCapture::ByRef(ty::BorrowKind::UniqueImmutable) => "Unique",
                    ty::UpvarCapture::ByRef(ty::BorrowKind::Mutable) => "Mutable",
                };
                let path=up.place.projections.iter().enumerate().map(|(i,step)| {
                    use rustc_middle::hir::place::ProjectionKind::*;
                    match step.kind {
                        Field(field,variant) => json!({"field":field.index(),"variant":variant.index()}),
                        Deref if up.place.ty_before_projection(i).is_box() => json!("box"),
                        Deref => json!("deref"),
                        Index => json!("index"),
                        Subslice => json!("subslice"),
                        OpaqueCast => json!("opaque"),
                        UnwrapUnsafeBinder => json!("unwrap"),
                    }
                }).collect::<Vec<_>>();
                json!({"source":source(tcx,up.var_ident.span),"root":up.var_ident.name.as_str(),
                    "path":path,"place":up.to_string(tcx),"mode":kind,
                    "mutable":up.mutability.is_mut(),"reference":up.place.ty().is_ref()})
            }).collect::<Vec<_>>();
            v["captures"]=Value::Array(fields);
        }
        if let ty::Closure(owner,args)=*d.ty.kind(){
            v["closure"]=json!(owner.index.as_u32());
            v["drop_fields"]=json!(args.as_closure().upvar_tys().iter().enumerate()
                .filter_map(|(i,t)|tcx.erase_and_anonymize_regions(t).needs_drop(tcx,b.typing_env(tcx)).then_some(i)).collect::<Vec<_>>());
        }
        if let LocalInfo::User(BindingForm::Var(form))=d.local_info(){
            v["pattern"]=source(tcx,form.pat_span);
            if let Some(root)=d.source_info.scope.lint_root(&b.source_scopes) {
                use rustc_hir::{Node,LocalSource};
                if matches!(tcx.hir_node(root),Node::Pat(_)) && tcx.hir_parent_iter(root).find_map(|(_,n)|
                    match n{Node::LetStmt(s)=>Some(matches!(s.source,LocalSource::AssignDesugar)),_=>None})==Some(true){
                    v["lhs"]=json!(true);
                }
            }
        }
        // A macro can supply the let or match but take a pattern
        // from its invocation. The binding token is then unexpanded.
        if d.is_user_variable() {
            if let Some(root)=d.source_info.scope.lint_root(&b.source_scopes) {
                if matches!(tcx.hir_node(root),rustc_hir::Node::Pat(_)) {
                    if let Some(span)=tcx.hir_parent_iter(root).find_map(|(_,node)|match node{
                        rustc_hir::Node::LetStmt(s)=>Some(s.span),
                        rustc_hir::Node::Arm(a)=>Some(a.span),
                        rustc_hir::Node::Expr(e)=>Some(e.span),
                        _=>None,
                    }){
                        if span.from_expansion(){v["introducer"]=source(tcx,span)}
                    }
                }
            }
        }
        v["copy_type"]=json!(tcx.type_is_copy_modulo_regions(b.typing_env(tcx),tcx.erase_and_anonymize_regions(d.ty)));
        if let LocalInfo::StaticRef{def_id,is_thread_local}=d.local_info(){
            v["thread_local"]=json!(is_thread_local);
            v["item_path"]=json!(tcx.def_path_str(*def_id));
            v["item"]=json!(tcx.item_name(*def_id).as_str());
            v["item_body"]=json!(def_id.as_local().map(|d|d.local_def_index.as_u32()));
        }
        v["static"]=json!(matches!(d.local_info(),LocalInfo::StaticRef{..}));
        if !markers.is_empty() && d.is_user_variable() && !d.source_info.span.from_expansion(){
            if let Some(root)=d.source_info.scope.lint_root(&b.source_scopes) {
                if let rustc_hir::Node::Pat(binding)=tcx.hir_node(root) {
                    if let rustc_hir::PatKind::Binding(_,ident,..)=binding.kind {
                        if let Some(stmt)=tcx.hir_parent_iter(root).find_map(|(_,node)|{
                            if let rustc_hir::Node::LetStmt(s)=node {Some(s)}else{None}
                        }){
                            let line=tcx.sess.source_map().lookup_char_pos(stmt.span.lo()).line;
                            if !stmt.span.from_expansion() && matches!(markers.get(&line),Some((_,crate::checker::file::SkipKind::Skip))){
                                stmt.pat.each_binding(|_,bound,_,_|if bound==ident{v["skip"]=json!(line)});
                            }
                        }
                    }
                }
            }
        }
        if let Some(names)=debug.remove(&l){v["names"]=Value::Array(names)}
        v
    }).collect();
    let named = |l: Local| {
        vars[l.index()]["names"]
            .as_array()
            .is_some_and(|names| names.iter().any(|n| n["place"]["projection"] == json!([])))
    };
    let refs = b
        .local_decls
        .indices()
        .filter(|&l| b.local_decls[l].ty.is_ref() && named(l))
        .collect::<Vec<_>>();
    let entry = START_BLOCK.start_location();
    live.seek_after_primary_effect(entry);
    let unused: Vec<_> = caller
        .iter()
        .filter(|a| !live.get().contains(**a))
        .copied()
        .collect();
    for arg in b.args_iter() {
        events.push(json!({"k":"Parameter","at":pos(entry),"place":slot(Place::from(arg))}));
    }
    let checked: BTreeSet<_> = traversal::preorder(b).map(|(bb, _)| bb).collect();
    let mut resume_points = Vec::new();
    let mut vec_storage = Vec::new();
    let mut constant_inputs = Vec::new();
    let skip_present = vars.iter().any(|v| v.get("skip").is_some());
    for (bb, block) in b.basic_blocks.iter_enumerated() {
        let term = block.terminator();
        let last = b.terminator_loc(bb);
        let mut meta = json!({"real":reachable.contains(&bb),"checked":checked.contains(&bb),"cleanup":block.is_cleanup,
            "diverges":matches!(term.kind,TerminatorKind::Call{target:None,..}|TerminatorKind::Unreachable|
                TerminatorKind::UnwindResume|TerminatorKind::UnwindTerminate(_)|TerminatorKind::CoroutineDrop),
            "cancel":match &term.kind {
                TerminatorKind::Yield{drop,..}|TerminatorKind::Drop{drop,..}=>drop.map(|b|b.index()),
                _=>None,
            },
            "checked_targets":term.successors().map(|bb|pos(bb.start_location())).collect::<Vec<_>>(),
            "end":pos(last),"targets":execution_edges(b,last).into_iter().map(pos).collect::<Vec<_>>()});
        if let TerminatorKind::Assert{expected:false,target,msg,..}=&term.kind{
            if let AssertKind::Overflow(code,..)=**msg{
                meta["overflow"]=json!({"normal":pos(target.start_location()),"op":format!("{code:?}")});
            }
        }
        if let TerminatorKind::Yield { resume, resume_arg, .. } = &term.kind {
            if poll {
                resume_points.push(json!({"at":pos(last),"resume":pos(resume.start_location()),
                    "place":slot(*resume_arg)}));
            }
        }
        if let TerminatorKind::Call{func,call_source,args,..}=&term.kind{
            if skip_present {
                for (i, input) in args.iter().enumerate() {
                    if let Operand::Constant(c) = &input.node {
                        if matches!(c.const_, Const::Val(..)) && c.check_static_ptr(tcx).is_none() {
                            let kind = match c.const_.ty().kind() {
                                ty::Ref(_, inner, m) if !m.is_mut() && matches!(inner.kind(), ty::Str) => Some("&str"),
                                ty::Char => Some("char"),
                                _ => None,
                            };
                            if let Some(kind) = kind {
                                constant_inputs.push(json!({"at":pos(last),"ordinal":i+1,"type":kind}));
                            }
                        }
                    }
                }
            }
            meta["call_source"]=json!(format!("{call_source:?}"));
            meta["arguments"]=json!(args.iter().map(|a|source(tcx,a.span)).collect::<Vec<_>>());
            if let Some((f,_))=func.const_fn_def(){
                meta["callee"]=json!(tcx.def_path_str(f));
                if tcx.is_diagnostic_item(rustc_span::Symbol::intern("box_assume_init_into_vec_unsafe"), f)
                    && term.source_info.span.macro_backtrace().any(|frame| frame.macro_def_id
                        .is_some_and(|d| tcx.is_diagnostic_item(rustc_span::Symbol::intern("vec_macro"), d)))
                {
                    vec_storage.push(json!({"at":pos(last)}));
                }
                if tcx.opt_item_name(f).is_some_and(|s|s.as_str()=="insert") &&
                    tcx.trait_of_assoc(f).is_none() && tcx.opt_associated_item(f).is_some_and(|a|a.is_method()) {
                    if args.len()==3 && matches!(args[0].node.ty(b,tcx).kind(),ty::Ref(_,t,m) if m.is_mut()
                            && t.ty_adt_def().is_some_and(|a|tcx.is_diagnostic_item(rustc_span::Symbol::intern("HashMap"),a.did())))
                            && ignored_insert(tcx,b,last){
                            meta["ignored_map_insert"]=json!(true);
                    }
                }
                if tcx.opt_associated_item(f).is_some_and(|a|a.is_method()){
                    meta["method"]=json!(true);
                    if let Some((_,receiver))=receivers.0.iter().find(|(span,_)|span.source_equal(term.source_info.span)){
                        meta["bare_receiver"]=json!([receiver.lo().0,receiver.hi().0]);
                    }
                }
                let lang = [
                    (rustc_hir::LangItem::IntoIterIntoIter,"IntoIterator"),
                    (rustc_hir::LangItem::IteratorNext,"IteratorNext"),
                    (rustc_hir::LangItem::TryTraitBranch,"TryBranch"),
                    (rustc_hir::LangItem::TryTraitFromResidual,"FromResidual"),
                    (rustc_hir::LangItem::TryTraitFromOutput,"FromOutput"),
                    (rustc_hir::LangItem::ResidualIntoTryType,"ResidualIntoTryType"),
                    (rustc_hir::LangItem::IntoFutureIntoFuture,"IntoFuture"),
                    (rustc_hir::LangItem::FuturePoll,"FuturePoll"),
                ];
                for (item,name) in lang{
                    if tcx.is_lang_item(f,item){meta["lang"]=json!(name)}
                }
            }
        }
        if let TerminatorKind::Call { target: None, func, .. } = &term.kind {
            // Record callee identity separately from expansion provenance.
            // Neither a diverging signature nor a panic! frame is sufficient.
            if let Some((id, _)) = func.const_fn_def() {
                let lang = tcx.lang_items();
                let reason = if lang.panic_fmt() == Some(id) {
                    Some("PanicFmt")
                } else if lang.panic_fn() == Some(id) {
                    Some("Panic")
                } else if lang.panic_display() == Some(id) {
                    Some("PanicDisplay")
                } else if lang.panic_fmt().is_some_and(|p| tcx.parent(id) == tcx.parent(p))
                    && tcx.opt_item_name(id).is_some_and(|n| n.as_str() == "assert_failed")
                {
                    // The assertion reporter is a sibling of the lang item
                    // in core::panicking, with no lang item of its own.
                    Some("AssertFailed")
                } else {
                    None
                };
                if let Some(reason) = reason {
                    meta["panic_target"] = json!(reason);
                }
            }
            // Only the outermost written macro can establish that the
            // line itself is a panic. Assertions have their own input.
            let mut primary = false;
            let mut failure_macro = None;
            for frame in term.source_info.span.macro_backtrace() {
                if let Some(callee) = frame.macro_def_id {
                    // Record compiler identities, including renamed imports.
                    // A user macro with the same spelling is not a check.
                    failure_macro = [
                        "assert_macro",
                        "assert_eq_macro",
                        "assert_ne_macro",
                        "debug_assert_macro",
                        "debug_assert_eq_macro",
                        "debug_assert_ne_macro",
                        "unreachable_macro",
                    ]
                    .into_iter()
                    .find(|s| tcx.is_diagnostic_item(rustc_span::Symbol::intern(s), callee));
                    primary = [
                        "std_panic_macro",
                        "core_panic_macro",
                        "core_panic_2021_macro",
                        "unreachable_macro",
                        "todo_macro",
                        "unimplemented_macro",
                    ]
                    .iter()
                    .any(|s| tcx.is_diagnostic_item(rustc_span::Symbol::intern(s), callee));
                }
            }
            if let Some(item) = failure_macro {
                meta["failure_macro"] = json!(item);
            }
            meta["panic"] = json!(primary);
        }
        if let TerminatorKind::SwitchInt { discr, targets } = &term.kind {
            meta["invalid"] = json!(targets
                .all_targets()
                .iter()
                .filter_map(|&t| {
                    let block = &b[t];
                    (matches!(block.terminator().kind, TerminatorKind::Unreachable)
                        && block.statements.iter().all(|s| {
                            matches!(
                                s.kind,
                                StatementKind::FakeRead(_)
                                    | StatementKind::PlaceMention(_)
                                    | StatementKind::Nop
                            )
                        }))
                    .then_some(t.index())
                })
                .collect::<Vec<_>>());
            meta["switch"] = json!(targets
                .iter()
                .map(|(n, t)| (n.to_string(), t.index()))
                .collect::<Vec<_>>());
            meta["otherwise"] = json!(targets.otherwise().index());
            if let Some(p) = discr.place() {
                meta["tested"] = slot(p)
            } else if let Some(value) = constant_bool(discr) {
                meta["bool"] = json!(value)
            }
        }
        blocks.push(meta);
        for statement_index in 0..=block.statements.len() {
            let at = Location {
                block: bb,
                statement_index,
            };
            let mut ops = Operands::default();
            let mut op = String::new();
            let mut operator = None;
            let mut unsigned = None;
            let mut unsize_slice = false;
            let mut variants = None;
            let mut aggregate = None;
            let mut callable = None;
            let mut actuals = None;
            let mut constant = false;
            let mut static_address = None;
            let mut unsize_ref = false;
            let mut boolean = None;
            let mut referent = None;
            let mut output = None;
            let mut to = None;
            let mut call = None;
            if let Some(s) = block.statements.get(statement_index) {
                ops.visit_statement(s, at);
                match s.kind {
                    StatementKind::StorageDead(l) if named(l) => {
                        events.push(
                            json!({"k":"ScopeEnd","at":pos(at),"place":slot(Place::from(l))}),
                        );
                    }
                    StatementKind::FakeRead(..)
                    | StatementKind::AscribeUserType(..)
                    | StatementKind::PlaceMention(..) => ops.1.clear(),
                    StatementKind::Assign(ref a)
                        if matches!(a.1, Rvalue::Ref(_, BorrowKind::Fake(_), _)) =>
                    {
                        ops.1.clear()
                    }
                    _ => {}
                }
                if let StatementKind::Assign(a) = &s.kind {
                    output = Some(a.0);
                    op = format!("{:?}", a.1)
                        .split([' ', '(', '{'])
                        .next()
                        .unwrap_or("")
                        .into();
                    match a.1 {
                        Rvalue::Ref(region, kind, p) => {
                            let key = raw.borrow_set.location_map().get_index_of(&at);
                            let reservation =
                                raw.borrow_set.location_map().get(&at).is_some_and(|bd| {
                                    !matches!(
                                        bd.activation_location(),
                                        TwoPhaseActivation::NotTwoPhase
                                    )
                                });
                            let k = if matches!(kind, BorrowKind::Fake(_)) {
                                "FakeLoan"
                            } else if reservation {
                                "Reservation"
                            } else {
                                "Borrow"
                            };
                            let vid = if let rustc_middle::ty::ReVar(v) = region.kind() {
                                Some(v.as_u32())
                            } else {
                                None
                            };
                            if k == "Borrow" && key.is_none() {
                                let steps: Vec<_> = p.iter_projections().filter_map(|(prefix, elem)| {
                                    if elem != ProjectionElem::Deref {
                                        return None;
                                    }
                                    let access = match prefix.ty(b, tcx).ty.kind() {
                                        ty::Ref(_, _, m) if !m.is_mut() => "shared",
                                        ty::Ref(..) => "mutable",
                                        _ => "other",
                                    };
                                    Some((prefix.projection.len(), access))
                                }).collect();
                                if !steps.is_empty() {
                                    projected_refs.push(json!({"at":pos(at),"place":slot(p),"region":vid,
                                        "store":slot(a.0),"deref":steps}));
                                }
                                unindexed_regions.extend(vid);
                            } else if key.is_some() {
                                indexed_regions.extend(vid);
                            }
                            events.push(json!({"k":k,"at":pos(at),"fields":fields(tcx,b,p),"region":vid,"loan":key,"place":slot(p),"store":slot(a.0),"kind":format!("{kind:?}")}));
                            op = "Ref".into();
                        }
                        Rvalue::BinaryOp(ref code, ref pair) => {
                            operator=Some(format!("{code:?}"));
                            unsigned = constant_usize(tcx, &pair.1);
                            op = "Operator".into();
                        }
                        Rvalue::UnaryOp(UnOp::PtrMetadata, _) => {
                            operator = Some("PtrMetadata".to_owned());
                            op = "Operator".into();
                        }
                        Rvalue::UnaryOp(..) => op = "Operator".into(),
                        Rvalue::Use(ref operand) => {
                            if let Operand::Constant(c) = operand {
                                if c.const_.ty().is_ref() {
                                    let origin = match c.const_ {
                                        Const::Unevaluated(u, _) if u.promoted.is_some() => "promoted",
                                        Const::Val(..) => "value",
                                        _ => "other",
                                    };
                                    const_refs.push(json!({"at":pos(at),"place":slot(a.0),
                                        "origin":origin,"static":c.check_static_ptr(tcx).is_some()}));
                                }
                            }
                            constant = matches!(operand, Operand::Constant(_));
                            if matches!(b.local_decls[a.0.local].local_info(),LocalInfo::StaticRef{..})
                                && a.0.as_local().is_some() {
                                static_address=operand.constant().and_then(|k|k.check_static_ptr(tcx))
                                    .and_then(|d|d.as_local()).map(|i|i.local_def_index.as_u32());
                            }
                            boolean = constant_bool(operand);
                            unsigned = constant_usize(tcx, operand);
                            op = "Use".into()
                        }
                        Rvalue::Cast(kind,ref input,output) => {
                            op = "Cast".into();
                            if matches!(kind,CastKind::PointerCoercion(ty::adjustment::PointerCoercion::Unsize,_)){
                                if let (ty::Ref(_,src,m),ty::Ref(_,dst,n))=(input.ty(b,tcx).kind(),output.kind()){
                                    if !m.is_mut() && !n.is_mut() && matches!((src.kind(), dst.kind()),
                                        (ty::Array(first, _), ty::Slice(after)) if first == after) {
                                        array_coercions.push(json!({"at":pos(at),
                                            "source":input.place().map(slot),"place":slot(a.0)}));
                                    }
                                    unsize_ref=m==n;
                                    unsize_slice=m.is_mut() && n.is_mut() && matches!((src.kind(),dst.kind()),
                                        (ty::Array(a,_),ty::Slice(b)) if tcx.erase_and_anonymize_regions(*a)==tcx.erase_and_anonymize_regions(*b));
                                }
                            }
                        },
                        Rvalue::Repeat(..) => op = "Repeat".into(),
                        Rvalue::RawPtr(_, p) => {
                            referent = Some(p);
                            op = "RawPtr".into()
                        }
                        Rvalue::CopyForDeref(p) => {
                            referent = Some(p);
                            op = "CopyForDeref".into()
                        }
                        Rvalue::Discriminant(p) => {
                            let enumeration=match *p.ty(b,tcx).ty.kind(){
                                ty::Adt(adt,args) if adt.is_enum()=>Some((adt,args)),
                                _=>None,
                            };
                            if let Some((adt,args))=enumeration {
                                variants=Some(adt.discriminants(tcx).map(|(idx,d)|{
                                    let v=adt.variant(idx);
                                    let parts=v.fields.iter_enumerated().flat_map(|(i,f)|{
                                        let child=p.project_deeper(&[
                                            ProjectionElem::Downcast(Some(v.name),idx),
                                            ProjectionElem::Field(i,field_type(tcx,b,f,args)),
                                        ],tcx);
                                        glue_paths(tcx,b,&moves,child)
                                    }).collect::<Vec<_>>();
                                    json!({"index":idx.as_u32(),"tag":d.val.to_string(),"name":v.name.as_str(),"arity":v.fields.len(),"parts":parts,
                                        "empty":v.fields.is_empty() && !adt.has_dtor(tcx),
                                        "destructor":adt.has_dtor(tcx),
                                        "glue":v.fields.iter_enumerated().filter_map(|(i,f)|{
                                            tcx.erase_and_anonymize_regions(field_type(tcx,b,f,args)).needs_drop(tcx,b.typing_env(tcx)).then_some(i.as_u32())
                                        }).collect::<Vec<_>>()})
                                }).collect::<Vec<_>>());
                            }
                            op = "Discriminant".into();
                            referent = Some(p)
                        }
                        Rvalue::Aggregate(ref kind, ref values) => {
                            op = "Aggregate".into();
                            let arity = values.len();
                            let constants=values.iter().enumerate().filter_map(|(j,val)|
                                matches!(val,Operand::Constant(_)).then_some(j)).collect::<Vec<_>>();
                            aggregate = match &**kind {
                                AggregateKind::Adt(id, tag, args, _, None) => {
                                    let def = tcx.adt_def(*id);
                                    let variant = def.variant(*tag);
                                    let fields: Vec<_> = variant.fields.iter().map(|f| f.name.to_string()).collect();
                                    (!def.is_union() && fields.len() == arity).then(|| json!({
                                        "kind":if def.is_enum(){"enum"}else{"struct"},
                                        "adt":tcx.item_name(*id).to_string(),
                                        "variant":tag.index(),"name":variant.name.to_string(),
                                        "constants":constants,"destructor":def.has_dtor(tcx),
                                    "fields":fields,"arity":arity,
                                    "glue":variant.fields.iter().any(|f| tcx.erase_and_anonymize_regions(field_type(tcx,b,f,args)).needs_drop(tcx,b.typing_env(tcx)))
                                    }))
                                }
                                AggregateKind::Tuple => Some(json!({"kind":"tuple","arity":arity,"constants":constants})),
                                AggregateKind::Array(_) => Some(json!({"kind":"array","arity":arity,"constants":constants})),
                                AggregateKind::Closure(id,..) => Some(json!({
                                    "kind":"closure","arity":arity,"owner":id.index.as_u32()
                                })),
                                _ => None,
                            };
                        }
                        _ => {}
                    }
                }
            } else {
                ops.visit_terminator(term, at);
                match &term.kind {
                    TerminatorKind::Call {
                        func,
                        destination,
                        target,
                        ..
                    } => {
                        call = func.const_fn_def().map(|(f, _)| tcx.def_path_str(f));
                        if let TerminatorKind::Call { args, .. } = &term.kind {
                            actuals = Some(args.len());
                        }
                        if let Some((id, _)) = func.const_fn_def() {
                            let lang = tcx.lang_items();
                            if let Some(owner) = tcx.trait_of_assoc(id) {
                                callable = [(lang.fn_trait(),"Fn"),(lang.fn_mut_trait(),"FnMut"),
                                    (lang.fn_once_trait(),"FnOnce")].into_iter().find_map(|(tr,k)|
                                    (tr==Some(owner)).then_some(k));
                            }
                        }
                        op = "Call".into();
                        if let Some(normal) = target {
                            output = Some(*destination);
                            to = Some(normal.start_location());
                        }
                    }
                    TerminatorKind::Drop { place, replace, target, .. } => {
                        let mut init = vec![];
                        let mut absent = vec![];
                        if checked.contains(&bb) {
                            initialized.seek_before_primary_effect(at);
                            uninit.seek_before_primary_effect(at);
                            if let LookupResult::Exact(root) = moves.rev_lookup.find(place.as_ref())
                            {
                                let mut work = vec![root];
                                while let Some(path) = work.pop() {
                                    if initialized.get().contains(path) {
                                        init.push(slot(moves.move_paths[path].place))
                                    }
                                    if uninit.get().contains(path) {
                                        absent.push(slot(moves.move_paths[path].place))
                                    }
                                    let mut sub = moves.move_paths[path].first_child;
                                    while let Some(child) = sub {
                                        work.push(child);
                                        sub = moves.move_paths[child].next_sibling
                                    }
                                }
                            }
                        }
                        let exact = matches!(
                            moves.rev_lookup.find(place.as_ref()),
                            LookupResult::Exact(_)
                        );
                        let mut arrivals=vec![];
                        if !block.is_cleanup && reachable.contains(&bb) && exact {
                            let LookupResult::Exact(root)=moves.rev_lookup.find(place.as_ref()) else{unreachable!()};
                            for route in drop_arrivals(b,&reachable,bb){
                                replay_arrival(&mut initialized,b,&route);
                                replay_arrival(&mut uninit,b,&route);
                                let mut any=false;
                                let mut whole=true;
                                let mut effects=vec![];
                                let mut walk=vec![root];
                                while let Some(bit)=walk.pop(){
                                    if bit!=root{
                                        effects.push(json!({"place":slot(moves.move_paths[bit].place),
                                            "init":initialized.get().contains(bit),"absent":uninit.get().contains(bit)}));
                                    }
                                    any|=initialized.get().contains(bit);
                                    whole&=initialized.get().contains(bit) && !uninit.get().contains(bit);
                                    let mut sub=moves.move_paths[bit].first_child;
                                    while let Some(next)=sub {
                                        walk.push(next);
                                        sub=moves.move_paths[next].next_sibling;
                                    }
                                }
                                arrivals.push(json!({"via":route.iter().map(|bb|bb.index()).collect::<Vec<_>>(),
                                    "root":initialized.get().contains(root),"absent":uninit.get().contains(root),
                                    "whole":whole,"any":any,"parts":effects}));
                            }
                        }
                        events.push(json!({"k":"DropSite","drop_parts":drop_parts(tcx,b,*place),"glue_paths":glue_paths(tcx,b,&moves,*place),"arrivals":arrivals,"tracked":exact,"replace":replace,"normal":pos(target.start_location()),
                            "drop_origins":raw.input_facts.as_ref().map(|input|input.drop_of_var_derefs_origin.iter()
                                .filter(|(l,_)|*l==place.local).map(|(_,region)|region.index()).collect::<Vec<_>>()),"drop_live":have_live.then_some(drop_live.contains(&(at,place.local))),"at":pos(at),"place":slot(*place),"initialized":init,"absent":absent,
                            "glue":tcx.erase_and_anonymize_regions(place.ty(b,tcx).ty).needs_drop(tcx,b.typing_env(tcx))}));
                    }
                    TerminatorKind::Return => {
                        for l in &unused {
                            events.push(json!({"k":"CallerBoundary","at":pos(at),"unused_entry":true,"place":slot(Place::from(*l))}));
                        }
                    }
                    TerminatorKind::Assert{msg,..}=>{
                        op=match &**msg{
                            AssertKind::Overflow(..)|AssertKind::OverflowNeg(..)|
                            AssertKind::DivisionByZero(..)|AssertKind::RemainderByZero(..)=>"ArithmeticCheck",
                            _=>"Assert",
                        }.into();
                    }
                    TerminatorKind::SwitchInt { .. } => op = "SwitchInt".into(),
                    _ => {}
                }
            }
            if let Some(place) = output {
                let unit = place.ty(b, tcx).ty.is_unit();
                let source_unit = unit
                    && tcx
                        .sess
                        .source_map()
                        .span_to_snippet(b.source_info(at).span)
                        .is_ok_and(|s| s.trim() == "()");
                let autoref=op=="Ref" && receivers.3.iter().any(|&(span,t)|span==b.source_info(at).span &&
                    t==tcx.erase_and_anonymize_regions(place.ty(b,tcx).ty));
                events.push(json!({"auto_ref":autoref,"unit":unit,"unit_literal":source_unit,"repr":props(place),"checked_c9":c9::check(tcx,b,at,place),"ignored_let":receivers.1.contains(&b.source_info(at).span),"k":if to.is_some(){"CallResult"}else{"Assignment"},"at":pos(at),"place":slot(place),
                    "successor":to.map(pos),"op":op,"operator":operator,"bool":boolean,"usize":unsigned,
                    "type":place.ty(b,tcx).ty.to_string(),"fields":fields(tcx,b,place),
                    "unsize_slice":unsize_slice,"variants":variants,"aggregate":aggregate,"callable":callable,"arity":actuals,"constant":constant,"input":referent.map(slot),"callee":call}));
                if let Some(item)=static_address {
                    events.last_mut().unwrap()["static_address"]=json!(item);
                }
                if unsize_ref {
                    events.last_mut().unwrap()["unsize_ref"]=json!(true);
                }
            }
            places.extend(ops.2);
            for (i, operand) in ops.0.iter().enumerate() {
                let Some(p) = operand.place() else { continue };
                let k = match operand {
                    Operand::Move(_) => "Move",
                    Operand::Copy(_) => "Copy",
                    _ => "Operand",
                };
                let move_paths: Vec<_> = moves.loc_map[at]
                    .iter()
                    .filter_map(|&index| {
                        let q = moves.move_paths[moves.moves[index].path].place;
                        // Field projections can carry distinct inferred regions.
                        // Preserve literal equality below and record the compiler's
                        // canonical path separately where the two tests disagree.
                        if q!=p && matches!(operand,Operand::Move(_))
                            && matches!(moves.rev_lookup.find(p.as_ref()),LookupResult::Exact(i) if i==moves.moves[index].path) {
                            distinct_types.push((events.len(),index.index(),q.ty(b,tcx).ty.to_string()));
                        }
                        (q == p).then_some(index.index())
                    })
                    .collect();
                events.push(json!({"k":k,"at":pos(at),"place":slot(p),"ordinal":i,"op":op,"move_out":move_paths,"repr":props(p),"checked_c9":c9::check(tcx,b,at,p),
                    "type":p.ty(b,tcx).ty.to_string(),"fields":fields(tcx,b,p),
                    "copy_type":tcx.type_is_copy_modulo_regions(b.typing_env(tcx),tcx.erase_and_anonymize_regions(p.ty(b,tcx).ty))}));
            }
            if checked.contains(&bb) {
                borrows.seek_before_primary_effect(at);
                let mut active: BTreeSet<_> = borrows.get().iter().map(|x| x.index()).collect();
                borrows.seek_after_primary_effect(at);
                active.extend(borrows.get().iter().map(|x| x.index()));
                // MaybeLiveLocals is a *backward* analysis. Compare
                // entry to entry in execution order. Using live-out
                // here also charges the operation before the final use.
                live.seek_after_primary_effect(at);
                let before = refs
                    .iter()
                    .copied()
                    .filter(|&l| live.get().contains(l))
                    .collect::<Vec<_>>();
                let args: BTreeSet<_> = caller
                    .iter()
                    .copied()
                    .filter(|l| live.get().contains(*l))
                    .collect();
                live.seek_before_primary_effect(at);
                let mut paths = vec![];
                for l in before {
                    let defined = output.is_some_and(|q| q.as_local() == Some(l));
                    if ops.1.contains(&l) && (defined || !live.get().contains(l)) {
                        events.push(json!({"k":"ReferenceLastUse","at":pos(at),"place":slot(Place::from(l)),"also_defines":defined}));
                    } else if live.get().contains(l)
                        && !defined
                        && at == last
                        && matches!(term.kind, TerminatorKind::SwitchInt { .. })
                    {
                        paths.push(l)
                    }
                }
                let edges: BTreeSet<_> = if at == last {
                    term.successors().map(|z| z.start_location()).collect()
                } else {
                    BTreeSet::from([at.successor_within_block()])
                };
                let real = execution_edges(b, at);
                for next in edges {
                    borrows.seek_before_primary_effect(next);
                    let here: BTreeSet<_> = borrows.get().iter().map(|x| x.index()).collect();
                    for &loan in active.difference(&here) {
                        events.push(
                            json!({"k":"LoanEnd","at":pos(at),"successor":pos(next),"loan":loan,
                            "place":loans[loan]["place"],"imaginary":!real.contains(&next)}),
                        );
                    }
                    live.seek_after_primary_effect(next);
                    for &l in &paths {
                        if !live.get().contains(l) {
                            events.push(
                                json!({"k":"ReferenceBranch","at":pos(at),"successor":pos(next),
                                "place":slot(Place::from(l)),"imaginary":!real.contains(&next)}),
                            );
                        }
                    }
                    for &arg in &args {
                        if !live.get().contains(arg) {
                            events.push(
                                json!({"k":"CallerBoundary","at":pos(at),"successor":pos(next),
                                "place":slot(Place::from(arg)),"imaginary":!real.contains(&next)}),
                            );
                        }
                    }
                }
            }
            let mut site=source(tcx,b.source_info(at).span);
            // Retain the exact StorageDead location even for an
            // unnamed compiler-generated assignment-pattern slot.
            if let Some(Statement{kind:StatementKind::StorageDead(l),..})=block.statements.get(statement_index){
                site["ends_slot"]=json!(l.index());
            }
            if let Some(Statement{kind:StatementKind::FakeRead(read),..})=block.statements.get(statement_index){
                if matches!(read.0,FakeReadCause::ForLet(None)){
                    site["bound"]=slot(read.1);
                }
            }
            sites.insert(format!("{bb:?}[{statement_index}]"),site);
        }
    }
    let mut lowered = vec![];
    let mut runtime_graph=Vec::new();
    if b.basic_blocks
        .iter()
        .any(|d| matches!(d.terminator().kind, TerminatorKind::Drop { .. }))
    {
        // A unique source scope tags each input terminator. Several
        // destructors may be elaborated from a single source site.
        let mut runtime = b.clone();
        let mut origins = BTreeMap::new();
        for (bb, block) in runtime
            .basic_blocks
            .as_mut_preserves_cfg()
            .iter_enumerated_mut()
        {
            if !matches!(block.terminator().kind, TerminatorKind::Drop { .. } |
                TerminatorKind::Call{target:None,unwind:UnwindAction::Cleanup(_),..}) {
                continue;
            }
            let info = &mut block.terminator_mut().source_info;
            let mut child = runtime.source_scopes[info.scope].clone();
            child.parent_scope = Some(info.scope);
            info.scope = runtime.source_scopes.push(child);
            origins.insert(info.scope.index(), pos(b.terminator_loc(bb)));
        }
        // Lowering moves suspended locals into state-specific fields.
        // The layout carries LocalDecl.source_info through that remap.
        // Give every candidate its own scope, independently of the
        // terminator tags above. A type or name alone isn't an identity.
        let mut saved_slots=BTreeMap::new();
        if poll {
            for (l,decl) in runtime.local_decls.iter_enumerated_mut() {
                if l.index()<=b.arg_count {continue}
                let info=&mut decl.source_info;
                let mut child=runtime.source_scopes[info.scope].clone();
                child.parent_scope=Some(info.scope);
                info.scope=runtime.source_scopes.push(child);
                saved_slots.insert(info.scope.index(),l);
            }
        }
        rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut runtime);
        // Keep the actual fresh pointer in the event. Also export its
        // defining operations so the comparison can identify a Box
        // owner without equating fresh locals with the input locals.
        let count=b.local_decls.len();
        let mut definitions=BTreeMap::<Local,Vec<Location>>::new();
        for (bb, block) in traversal::preorder(&runtime){
            for (statement_index,s) in block.statements.iter().enumerate(){
                if let StatementKind::Assign(a)=&s.kind {
                    if let Some(l)=a.0.as_local().filter(|l|l.index()>=count){
                        definitions.entry(l).or_default().push(Location{block:bb,statement_index});
                    }
                }
            }
        }
        let pointer_path=|mut at:Location,mut q:Place<'tcx>,scope:SourceScope| -> Option<Value> {
            let mut visited=BTreeSet::new();
            let mut path=Vec::new();
            let ty=q.ty(&runtime,tcx).ty;
            while q.local.index()>=count{
                if !visited.insert(q.local) || !matches!(q.projection.first(),Some(ProjectionElem::Deref)){
                    return None;
                }
                let &[from]=definitions.get(&q.local)?.as_slice() else {return None};
                if from.block==at.block{
                    if from.statement_index>=at.statement_index{return None}
                }else if !runtime.basic_blocks.dominators().dominates(from.block,at.block){
                    return None;
                }
                let s=&runtime[from.block].statements[from.statement_index];
                if s.source_info.scope!=scope{return None}
                let StatementKind::Assign(a)=&s.kind else {return None};
                let (owner,op,raw)=match a.1{
                    Rvalue::Use(Operand::Copy(p)) if p.ty(&runtime,tcx).ty==runtime.local_decls[q.local].ty => (p,"Copy",p),
                    Rvalue::Cast(CastKind::Transmute,Operand::Copy(p),t) => {
                        let [rest @ ..,ProjectionElem::Field(x,_),ProjectionElem::Field(y,_)]=&p.projection[..] else{return None};
                        if x.index()!=0 || y.index()!=0{return None}
                        let parent=Place{local:p.local,projection:tcx.mk_place_elems(rest)};
                        let pointee=parent.ty(&runtime,tcx).ty.boxed_ty()?;
                        if t!=ty::Ty::new_imm_ptr(tcx,pointee) || t!=runtime.local_decls[q.local].ty{return None}
                        (parent,"Box",p)
                    }
                    _=>return None,
                };
                path.push(json!({"at":pos(from),"dest":slot(a.0),"input":slot(raw),"op":op}));
                q=owner.project_deeper(&q.projection[..],tcx);
                at=from;
            }
            (!path.is_empty() && tcx.erase_and_anonymize_regions(ty)==tcx.erase_and_anonymize_regions(q.ty(b,tcx).ty))
                .then(||json!({"path":path,"place":slot(q)}))
        };
        // A variant dispatch can precede a drop flag test or a
        // nested dispatch. Preserve every such switch, separately
        // from the old direct predecessor edge on the drop itself.
        let tag_switch=|pred:BasicBlock|->Option<Value>{
            let test=runtime[pred].terminator();
            let TerminatorKind::SwitchInt{discr,targets}=&test.kind else{return None};
            let flag=discr.place()?.as_local()?;
            let stmt=runtime[pred].statements.last()?;
            let StatementKind::Assign(assign)=&stmt.kind else{return None};
            let Rvalue::Discriminant(subject)=assign.1 else{return None};
            if flag.index()<count || assign.0.as_local()!=Some(flag) ||
                stmt.source_info.scope!=test.source_info.scope{return None}
            let adt=subject.ty(&runtime,tcx).ty.ty_adt_def()?;
            if !adt.is_enum() || adt.has_dtor(tcx){return None}
            let tags=adt.discriminants(tcx).map(|(v,d)|json!({
                "variant":v.as_u32(),"name":adt.variant(v).name.to_string(),
                "tag":d.val.to_string(),"target":targets.target_for_value(d.val).index()
            })).collect::<Vec<_>>();
            Some(json!({"switch":pred.index(),"flag":flag.index(),"subject":slot(subject),"tags":tags}))
        };
        for (bb, data) in traversal::preorder(&runtime) {
            let t = data.terminator();
            // A Box has two operations. A Drop of the projected
            // place can disappear while the call to Drop::drop on
            // the Box survives. Reconstruct its explicit receiver
            // independently of the V2 checker and export the whole
            // control-flow graph for normal and cleanup partitions.
            let allocation=(||{
                let TerminatorKind::Call{ref func,ref args,target:Some(_),..}=t.kind else{return None};
                let (method,_)=func.const_fn_def()?;
                if !tcx.is_lang_item(tcx.trait_of_assoc(method)?,rustc_hir::LangItem::Drop){return None}
                let [arg]=args.as_ref() else{return None};
                let Operand::Move(q)=arg.node else{return None};
                let l=q.as_local()?;
                let &[at]=definitions.get(&l)?.as_slice() else{return None};
                if at.block!=bb || at.statement_index+1!=data.statements.len(){return None}
                let s=&data.statements[at.statement_index];
                let StatementKind::Assign(a)=&s.kind else{return None};
                let Rvalue::Ref(_,BorrowKind::Mut{..},owner)=a.1 else{return None};
                if a.0!=q || !owner.ty(&runtime,tcx).ty.is_box() || s.source_info.scope!=t.source_info.scope{return None}
                let recovered=pointer_path(at,owner,t.source_info.scope);
                Some(json!({"place":slot(owner),"receiver":l.index(),"borrow":pos(at),
                    "pointer":recovered,"method":tcx.def_path_str(method)}))
            })();
            let targets=t.successors().map(|x|x.index()).collect::<Vec<_>>();
            let kind=match t.kind{
                TerminatorKind::Goto{..}=>"goto",
                TerminatorKind::SwitchInt{..}=>"switch",
                TerminatorKind::Drop{..}=>"drop",
                TerminatorKind::Call{..} if allocation.is_some()=>"box",
                TerminatorKind::Call{..}=>"call",
                _=>"other",
            };
            let flag=(|| {
                let TerminatorKind::SwitchInt{discr,targets}=&t.kind else{return None};
                let l=discr.place()?.as_local()?;
                if l.index()<count || !runtime.local_decls[l].ty.is_bool(){return None}
                Some(json!({"local":l.index(),"on":targets.target_for_value(1).index(),
                    "off":targets.target_for_value(0).index()}))
            })();
            // Keep the actual writes and switches, including the tests
            // before a drop ladder. An independent reader can check if
            // an earlier tag choice rules out a later destructor. User
            // booleans are deliberately opaque.
            let mut writes=Vec::new();
            let mut alias=Vec::new();
            for stmt in &data.statements {
                let (dest,bit)=match &stmt.kind {
                    StatementKind::Assign(pair)=>{
                        if let Rvalue::Ref(_,BorrowKind::Mut{..},p)|Rvalue::RawPtr(_,p)=pair.1 {
                            if let Some(l)=p.as_local() {alias.push(l.index());}
                        }
                        let Some(l)=pair.0.as_local() else {continue};
                        let bit=match &pair.1 {
                            Rvalue::Use(op) if l.index()>=count=>constant_bool(op),
                            _=>None,
                        };
                        (l,bit)
                    }
                    StatementKind::StorageLive(l)|StatementKind::StorageDead(l)=>(*l,None),
                    StatementKind::SetDiscriminant{place,..}=>{
                        let Some(l)=place.as_local() else {continue};
                        (l,None)
                    }
                    _=>continue,
                };
                writes.push((dest.index(),bit));
            }
            if let TerminatorKind::Call{destination,..}=t.kind {
                if let Some(l)=destination.as_local() {writes.push((l.index(),None));}
            }
            let select=(|| {
                let TerminatorKind::SwitchInt{discr,targets}=&t.kind else{return None};
                let StatementKind::Assign(pair)=&data.statements.last()?.kind else{return None};
                if Some(pair.0)!=discr.place(){return None}
                let Rvalue::Discriminant(p)=pair.1 else{return None};
                let choices=targets.iter().map(|(v,d)|(v.to_string(),d.index())).collect::<Vec<_>>();
                Some((p.as_local()?.index(),choices,targets.otherwise().index()))
            })();
            runtime_graph.push(json!({"bb":bb.index(),"cleanup":data.is_cleanup,
                "writes":writes,"alias":alias,"select":select,
                "dispatch":tag_switch(bb),"flag":flag,
                "at":origins.get(&t.source_info.scope.index()),"op":kind,"box":allocation,"targets":targets}));
            if let TerminatorKind::Drop { place, .. } = &t.kind {
                let pointer=pointer_path(runtime.terminator_loc(bb),*place,t.source_info.scope);
                // A retained drop in a shared block is conditional
                // only with a real fresh boolean gate on the drop
                // block. The other edge must skip this same call.
                let guard=(||{
                    let &[pred]=runtime.basic_blocks.predecessors()[bb].as_slice() else{return None};
                    let test=runtime[pred].terminator();
                    let TerminatorKind::SwitchInt{discr,targets}=&test.kind else{return None};
                    let flag=discr.place()?.as_local()?;
                    let off=targets.target_for_value(0);
                    if test.source_info.scope!=t.source_info.scope || flag.index()<count ||
                        !runtime.local_decls[flag].ty.is_bool() || targets.target_for_value(1)!=bb ||
                        off==bb{return None}
                    Some(json!({"switch":pred.index(),"flag":flag.index(),"on":bb.index(),"off":off.index()}))
                })();
                // Keep the generated switch separate from a source
                // test. Its unique incoming edge and the discriminant
                // load are what make this particular destructor
                // conditional on a subset of tags.
                let variant_gate=(||{
                    let &[pred]=runtime.basic_blocks.predecessors()[bb].as_slice() else{return None};
                    let test=runtime[pred].terminator();
                    if test.source_info.scope!=t.source_info.scope{return None}
                    tag_switch(pred)
                })();
                let saved=(||{
                    let [ProjectionElem::Deref,ProjectionElem::Downcast(_,state),ProjectionElem::Field(field,ty)]=
                        &place.projection[..] else{return None};
                    let frame=runtime.local_decls[place.local].ty.builtin_deref(true)?;
                    if !matches!(frame.kind(),ty::Coroutine(d,_) if *d==id){return None}
                    let layout=runtime.coroutine.as_ref()?.coroutine_layout.as_ref()?;
                    let idx=*layout.variant_fields.get(*state)?.get(*field)?;
                    let slot=&layout.field_tys[idx];
                    let &l=saved_slots.get(&slot.source_info.scope.index())?;
                    let env=runtime.typing_env(tcx);
                    let original=tcx.try_normalize_erasing_regions(env,ty::Unnormalized::new(b.local_decls[l].ty)).ok()?;
                    if slot.ty!=*ty || original!=tcx.erase_and_anonymize_regions(*ty){return None}
                    Some(json!({"local":l.index(),"field":field.index(),"state":state.index()}))
                })();
                // A reference to the current coroutine can itself be a
                // lowered temporary, distinct from the original argument.
                let environment=(|| {
                    let [ProjectionElem::Deref,ProjectionElem::Field(i,_),..]=&place.projection[..] else {return None};
                    let ty=runtime.local_decls[place.local].ty.builtin_deref(true)?;
                    matches!(ty.kind(),ty::Coroutine(d,_) if *d==id).then_some((id.index.as_u32(),i.index()))
                })();
                lowered.push(json!({"environment":environment,"saved":saved,"variant_gate":variant_gate,"guard":guard,"pointer":pointer,"at":origins.get(&t.source_info.scope.index()),"runtime":pos(runtime.terminator_loc(bb)),
                    "type":place.ty(&runtime,tcx).ty.to_string(),"fields":fields(tcx,&runtime,*place),
                    "cleanup":data.is_cleanup,"place":slot(*place),"glue":tcx.erase_and_anonymize_regions(place.ty(&runtime,tcx).ty).needs_drop(tcx,runtime.typing_env(tcx))}));
            }
        }
    }
    // RegionInferenceContext::region_contains is crate-private in the
    // pinned compiler. Export the compiler's original NLL rows, leaving
    // interpretation and edge enumeration to the independent reader.
    let mut inferred = BTreeMap::new();
    // A loan can go out of scope on a kill inside its inferred region.
    // Retain the actual membership rows separately for attachment checks.
    let mut indexed = BTreeMap::new();
    if !unindexed_regions.is_empty() || !indexed_regions.is_empty() {
        let opts = &tcx.sess.opts.unstable_opts;
        let key = tcx.def_path(id).to_filename_friendly_no_crate();
        let path = std::path::Path::new(&opts.dump_mir_dir).join(format!(
            "{}.{key}.-------.nll.0.mir",
            tcx.crate_name(rustc_hir::def_id::LOCAL_CRATE)
        ));
        if let Ok(dump) = std::fs::read_to_string(path) {
            let rows = dump
                .lines()
                .skip_while(|l| !l.contains("Inferred Region Values"))
                .take_while(|l| !l.contains("Inference Constraints"));
            for row in rows {
                let Some((var, points)) = row.split_once('{') else {
                    continue;
                };
                let Some(vid) = var
                    .trim()
                    .strip_prefix("| '?")
                    .and_then(|s| s.split_whitespace().next()?.parse::<u32>().ok())
                else {
                    continue;
                };
                if unindexed_regions.contains(&vid) {
                    inferred.insert(vid, points.to_owned());
                }
                if indexed_regions.contains(&vid) {
                    indexed.insert(vid, points.to_owned());
                }
            }
        }
    }
    let mut expirations=Vec::new();
    for (at,indices) in rustc_borrowck::consumers::calculate_borrows_out_of_scope_at_location(
        b,&raw.region_inference_context,&raw.borrow_set){
        for loan in indices {expirations.push((pos(at),loan.index()));}
    }
    expirations.sort_unstable();
    let mut record = json!({"runtime_graph":runtime_graph,"region_exits":expirations,"hidden_owner":hidden_owner,"cleanup_keeps":cleanup_keeps,"inferred":inferred,"indexed":indexed,"body":id.index.as_u32(),"name":tcx.def_path_str(id),"kind":format!("{:?}",tcx.def_kind(id)),
        "source":source(tcx,tcx.def_span(id)),"vars":vars,"sites":sites,"blocks":blocks,"loans":loans,"events":events,"runtime":lowered});
    record["move_data"]=move_data(b,&moves);
    record["copy_targets"]=targets(tcx,b,places);
    if !distinct_types.is_empty() {
        record["move_data"]["canonical"]=json!(distinct_types);
    }
    if !resume_points.is_empty() {
        record["resume_points"] = json!(resume_points);
    }
    if !vec_storage.is_empty() {
        record["vec_storage"] = json!(vec_storage);
    }
    if !constant_inputs.is_empty() {
        record["constant_inputs"] = json!(constant_inputs);
    }
    if !receivers.5.is_empty() {
        record["assignments"] = Value::Array(receivers.5);
    }
    if !projected_refs.is_empty() {
        record["projected_refs"] = json!(projected_refs);
    }
    if !const_refs.is_empty() {
        record["const_refs"] = json!(const_refs);
    }
    if !array_coercions.is_empty() {
        record["shared_array_coercions"] = json!(array_coercions);
    }
    if let rustc_hir::def::DefKind::Static { mutability, nested, .. } = tcx.def_kind(id) {
        let node = tcx.hir_node_by_def_id(id.expect_local());
        if let (rustc_hir::Node::Item(item), Some(ident)) = (node, node.ident()) {
            record["static_item"] = json!({
                "name":ident.name.to_string(), "token":source(tcx,ident.span),
                "item":source(tcx,item.span), "mutable":mutability.is_mut(), "nested":nested
            });
        }
    }
    record
}

/// One record per body written in the file.
pub(crate) fn records(tcx: TyCtxt<'_>, in_file: &dyn Fn(Span) -> bool) -> Vec<Value> {
    let written = tcx.hir_body_owners().filter(|&d| in_file(tcx.def_span(d).source_callsite()));
    written.map(|d| scan(tcx, crate::checker::session::facts(tcx, d))).collect()
}

/// `RV3_RUSTC_EVENTS=FILE`: writes them there, one a line.
pub(crate) fn dump(tcx: TyCtxt<'_>, in_file: &dyn Fn(Span) -> bool) {
    let Some(path) = std::env::var_os("RV3_RUSTC_EVENTS") else {
        return;
    };
    let mut sink =
        BufWriter::new(std::fs::File::create(path).expect("create rustc event inventory"));
    for record in records(tcx, in_file) {
        serde_json::to_writer(&mut sink, &record).unwrap();
        writeln!(&mut sink).unwrap();
    }
    sink.flush().unwrap();
}
