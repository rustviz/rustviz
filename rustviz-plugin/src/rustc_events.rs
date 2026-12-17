//! Completeness control. This starts from compiler body owners before
//! layout, captions, or any product extraction. The wire format records
//! operand occurrence, move path, concrete successor and projection
//! separately. A second process joins the streams after rendering.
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
struct Operands<'tcx>(Vec<Operand<'tcx>>, BTreeSet<Local>);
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
        self.super_place(p, ctx, at)
    }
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
fn scan<'tcx>(tcx: TyCtxt<'tcx>, raw: &BodyWithBorrowckFacts<'tcx>) -> Value {
    let b = &raw.body;
    let id = b.source.def_id();
    let mut events = Vec::new();
    // Keep the source receiver available to raw-inventory consumers.
    // A bare receiver and an explicit &*r have different HIR nodes.
    #[derive(Default)]
    struct Receivers(Vec<(Span,Span)>);
    impl<'v> rustc_hir::intravisit::Visitor<'v> for Receivers{
        fn visit_expr(&mut self,e:&'v rustc_hir::Expr<'v>){
            use rustc_hir::ExprKind;
            if let ExprKind::MethodCall(_,r,args,_)=e.kind{
                if args.is_empty() && !e.span.from_expansion() && !r.span.from_expansion()
                    && matches!(r.kind,ExprKind::Path(..)){
                    self.0.push((e.span,r.span));
                }
            }
            rustc_hir::intravisit::walk_expr(self,e)
        }
    }
    let mut receivers=Receivers::default();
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
    let mut unindexed_regions = BTreeSet::new();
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
        use polonius_engine::{Algorithm, Output};
        if !input.var_dropped_at.is_empty() {
            have_live = true;
            let complete = Output::compute(input, Algorithm::Naive, true);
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
                let normal = Output::compute(&reduced, Algorithm::Naive, true);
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
    let file = tcx
        .sess
        .source_map()
        .lookup_source_file(b.span.source_callsite().lo());
    let markers = file
        .src
        .as_deref()
        .map(|s| crate::utils::source_markers(s))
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
                matches!(markers.get(&loc.line),Some((_,crate::utils::SkipKind::Hide))) {
                hidden_owner=Some(loc.line);
                break;
            }
            owner=tcx.opt_parent(item);
        }
    }
    let poll=matches!(tcx.coroutine_kind(id.expect_local()),
        Some(rustc_hir::CoroutineKind::Desugared(rustc_hir::CoroutineDesugaring::Async,_)));
    let vars:Vec<_>=b.local_decls.iter_enumerated().map(|(l,d)|{
        let mut v=json!({"immutable_ref":matches!(d.ty.kind(),ty::Ref(_,_,m) if !m.is_mut()),"user":d.is_user_variable(),"arg":b.args_iter().any(|a|a==l),"ty":tcx.erase_and_anonymize_regions(d.ty).to_string(),
            "needs_drop":tcx.erase_and_anonymize_regions(d.ty).needs_drop(tcx,b.typing_env(tcx)),"source":source(tcx,d.source_info.span)});
        if poll && l.index()==2 && b.args_iter().any(|a|a==l) {v["resume"]=json!(true)}
        v["ref"]=json!(d.ty.is_ref());
        v["guard_ref"]=json!(d.is_ref_for_guard());
        if let ty::Closure(owner,args)=*d.ty.kind(){
            v["closure"]=json!(owner.index.as_u32());
            v["drop_fields"]=json!(args.as_closure().upvar_tys().iter().enumerate()
                .filter_map(|(i,t)|tcx.erase_and_anonymize_regions(t).needs_drop(tcx,b.typing_env(tcx)).then_some(i)).collect::<Vec<_>>());
        }
        if let LocalInfo::User(BindingForm::Var(form))=d.local_info(){
            v["pattern"]=source(tcx,form.pat_span);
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
        v["static"]=json!(matches!(d.local_info(),LocalInfo::StaticRef{..}));
        if !markers.is_empty() && d.is_user_variable() && !d.source_info.span.from_expansion(){
            if let Some(root)=d.source_info.scope.lint_root(&b.source_scopes) {
                if let rustc_hir::Node::Pat(binding)=tcx.hir_node(root) {
                    if let rustc_hir::PatKind::Binding(_,ident,..)=binding.kind {
                        if let Some(stmt)=tcx.hir_parent_iter(root).find_map(|(_,node)|{
                            if let rustc_hir::Node::LetStmt(s)=node {Some(s)}else{None}
                        }){
                            let line=tcx.sess.source_map().lookup_char_pos(stmt.span.lo()).line;
                            if !stmt.span.from_expansion() && matches!(markers.get(&line),Some((_,crate::utils::SkipKind::Skip))){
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
    for (bb, block) in b.basic_blocks.iter_enumerated() {
        let term = block.terminator();
        let last = b.terminator_loc(bb);
        let mut meta = json!({"real":reachable.contains(&bb),"checked":checked.contains(&bb),"cleanup":block.is_cleanup,
            "checked_targets":term.successors().map(|bb|pos(bb.start_location())).collect::<Vec<_>>(),
            "end":pos(last),"targets":execution_edges(b,last).into_iter().map(pos).collect::<Vec<_>>()});
        if let TerminatorKind::Call{func,call_source,..}=&term.kind{
            meta["call_source"]=json!(format!("{call_source:?}"));
            if let Some((f,args))=func.const_fn_def(){
                // A call through Fn can have a nominal return edge even
                // when the invoked closure has no reachable Return. Keep
                // every edge for borrowck, annotate only that continuation.
                let callee=tcx.trait_of_assoc(f).and_then(|tr| {
                    if ![tcx.lang_items().fn_trait(),tcx.lang_items().fn_mut_trait(),tcx.lang_items().fn_once_trait()].contains(&Some(tr)){return None}
                    let ty::Closure(owner,_) = *args.type_at(0).kind() else{return None};
                    owner.as_local()
                });
                if let (Some(local),TerminatorKind::Call{target:Some(target),..})=(callee,&term.kind) {
                    let inner=&crate::portable::get_body_with_borrowck_facts(tcx,local).body;
                    if !self::reachable(inner).into_iter().any(|z|!inner[z].is_cleanup &&
                        matches!(inner[z].terminator().kind,TerminatorKind::Return)){
                        meta["no_return"]=json!(target.index());
                    }
                }
                if tcx.opt_item_name(f).is_some_and(|s|s.as_str()=="insert") &&
                    tcx.trait_of_assoc(f).is_none() && tcx.opt_associated_item(f).is_some_and(|a|a.is_method()) {
                    if let TerminatorKind::Call{args,..}=&term.kind{
                        if args.len()==3 && matches!(args[0].node.ty(b,tcx).kind(),ty::Ref(_,t,m) if m.is_mut()
                            && t.ty_adt_def().is_some_and(|a|tcx.is_diagnostic_item(rustc_span::Symbol::intern("HashMap"),a.did())))
                            && ignored_insert(tcx,b,last){
                            meta["ignored_map_insert"]=json!(true);
                        }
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
                    (rustc_hir::LangItem::IntoFutureIntoFuture,"IntoFuture"),
                ];
                for (item,name) in lang{
                    if tcx.is_lang_item(f,item){meta["lang"]=json!(name)}
                }
            }
        }
        if matches!(term.kind, TerminatorKind::Call { target: None, .. }) {
            // Only the outermost written macro can establish that the
            // line itself is a panic. Assertions have their own input.
            let mut primary = false;
            for frame in term.source_info.span.macro_backtrace() {
                if let Some(callee) = frame.macro_def_id {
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
            let mut constant = false;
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
                                unindexed_regions.extend(vid);
                            }
                            events.push(json!({"k":k,"at":pos(at),"region":vid,"loan":key,"place":slot(p),"store":slot(a.0),"kind":format!("{kind:?}")}));
                            op = "Ref".into();
                        }
                        Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) => op = "Operator".into(),
                        Rvalue::Use(ref operand) => {
                            constant = matches!(operand, Operand::Constant(_));
                            op = "Use".into()
                        }
                        Rvalue::Cast(..) => op = "Cast".into(),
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
                            op = "Discriminant".into();
                            referent = Some(p)
                        }
                        Rvalue::Aggregate(..) => op = "Aggregate".into(),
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
                        op = "Call".into();
                        if let Some(normal) = target {
                            output = Some(*destination);
                            to = Some(normal.start_location());
                        }
                    }
                    TerminatorKind::Drop { place, .. } => {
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
                        events.push(json!({"k":"DropSite","tracked":exact,"drop_live":have_live.then_some(drop_live.contains(&(at,place.local))),"at":pos(at),"place":slot(*place),"initialized":init,"absent":absent,
                            "glue":tcx.erase_and_anonymize_regions(place.ty(b,tcx).ty).needs_drop(tcx,b.typing_env(tcx))}));
                    }
                    TerminatorKind::Return => {
                        for l in &unused {
                            events.push(json!({"k":"CallerBoundary","at":pos(at),"unused_entry":true,"place":slot(Place::from(*l))}));
                        }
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
                events.push(json!({"unit":unit,"unit_literal":source_unit,"k":if to.is_some(){"CallResult"}else{"Assignment"},"at":pos(at),"place":slot(place),
                    "successor":to.map(pos),"op":op,"constant":constant,"input":referent.map(slot),"callee":call}));
            }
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
                        (q == p).then_some(index.index())
                    })
                    .collect();
                events.push(json!({"k":k,"at":pos(at),"place":slot(p),"ordinal":i,"op":op,"move_out":move_paths,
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
            sites.insert(
                format!("{bb:?}[{statement_index}]"),
                source(tcx, b.source_info(at).span),
            );
        }
    }
    let mut lowered = vec![];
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
            if !matches!(block.terminator().kind, TerminatorKind::Drop { .. }) {
                continue;
            }
            let info = &mut block.terminator_mut().source_info;
            let mut child = runtime.source_scopes[info.scope].clone();
            child.parent_scope = Some(info.scope);
            info.scope = runtime.source_scopes.push(child);
            origins.insert(info.scope.index(), pos(b.terminator_loc(bb)));
        }
        rustc_mir_transform::run_analysis_to_runtime_passes(tcx, &mut runtime);
        for (bb, data) in traversal::preorder(&runtime) {
            let t = data.terminator();
            if let TerminatorKind::Drop { place, .. } = &t.kind {
                lowered.push(json!({"at":origins.get(&t.source_info.scope.index()),"runtime":pos(runtime.terminator_loc(bb)),
                    "cleanup":data.is_cleanup,"place":slot(*place),"glue":tcx.erase_and_anonymize_regions(place.ty(&runtime,tcx).ty).needs_drop(tcx,runtime.typing_env(tcx))}));
            }
        }
    }
    // RegionInferenceContext::region_contains is crate-private in the
    // pinned compiler. Export the compiler's original NLL rows, leaving
    // interpretation and edge enumeration to the independent reader.
    let mut inferred = BTreeMap::new();
    if !unindexed_regions.is_empty() {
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
            }
        }
    }
    json!({"hidden_owner":hidden_owner,"cleanup_keeps":cleanup_keeps,"inferred":inferred,"body":id.index.as_u32(),"name":tcx.def_path_str(id),"kind":format!("{:?}",tcx.def_kind(id)),
        "source":source(tcx,tcx.def_span(id)),"vars":vars,"sites":sites,"blocks":blocks,"loans":loans,"events":events,"runtime":lowered})
}

pub(crate) fn dump(tcx: TyCtxt<'_>, in_file: &dyn Fn(Span) -> bool) {
    let Some(path) = std::env::var_os("RV3_RUSTC_EVENTS") else {
        return;
    };
    let mut sink =
        BufWriter::new(std::fs::File::create(path).expect("create rustc event inventory"));
    for d in tcx.hir_body_owners() {
        if !in_file(tcx.def_span(d).source_callsite()) {
            continue;
        }
        let body = crate::portable::get_body_with_borrowck_facts(tcx, d);
        let record = scan(tcx, body);
        serde_json::to_writer(&mut sink, &record).unwrap();
        writeln!(&mut sink).unwrap();
    }
    sink.flush().unwrap();
}
