//! Classify the original teaching obligations before looking at
//! coverage. Nothing here can authorize printable text.
use super::*;
use rustc_borrowck::consumers::TwoPhaseActivation;
use rustc_middle::mir::{
    visit::{PlaceContext, Visitor},
    BasicBlock, Body, BorrowKind, Local, LocalKind, MutBorrowKind, Place, Rvalue, StatementKind,
    TerminatorKind,
};
use rustc_span::{
    hygiene::{ExpnId, ExpnKind},
    Span,
};

mod skipped;
type Key = (u32, Location);
#[derive(Default)]
pub(super) struct Classes {
    skips:BTreeMap<u32,skipped::Skips>,
    pub consumed: BTreeSet<(u32,Location,Local)>,
    shared_deref:BTreeMap<(u32,String),Value>,
    iterator_autorefs:BTreeMap<(u32,String,Location),Value>,
    reservations: BTreeMap<Key, usize>,
    internal: BTreeMap<Key, Value>,
    reports:BTreeMap<(Key,usize),Value>,
    cleanup:BTreeSet<(u32,u32)>,
    primary_panic:BTreeSet<Key>,
    internal_stores:BTreeMap<(Key,u32),Value>,
    internal_drops:BTreeMap<(Key,u32),Value>,
    arrows: BTreeMap<(u32, usize), Location>,
}

#[derive(Default)]
struct Uses(BTreeMap<Local, Vec<(Location, PlaceContext)>>);
impl<'tcx> Visitor<'tcx> for Uses {
    fn visit_place(&mut self, p: &Place<'tcx>, context: PlaceContext, at: Location) {
        if context.is_use() {
            self.0.entry(p.local).or_default().push((at, context));
        }
        self.super_place(p, context, at);
    }
}

// Follow *invocations*, not paths or DefIds. Two expansions of the
// same macro are different scopes. Compiler desugarings aren't macros.
fn invocations(mut span: Span) -> Vec<ExpnId> {
    let mut out = Vec::new();
    while span.from_expansion() {
        let exp = span.ctxt().outer_expn();
        let data = exp.expn_data();
        if matches!(data.kind, ExpnKind::Macro(..)) {
            out.push(exp)
        }
        if data.call_site.ctxt() == span.ctxt() {
            break;
        }
        span = data.call_site;
    }
    out
}

fn internal_result(mir: &Body<'_>, uses: &Uses, at: Location) -> Option<Value> {
    let term = mir[at.block].terminator();
    let TerminatorKind::Call {
        destination,
        fn_span,
        target: Some(_),
        ..
    } = &term.kind
    else {
        return None;
    };
    let local = destination.as_local()?;
    // A direct binding, user field or return slot receives an
    // externally visible result even if the callee came from a macro.
    let mut common = invocations(*fn_span);
    let internal = |l:Local,scope:ExpnId| {
        matches!(mir.local_kind(l),LocalKind::Temp) &&
            (!mir.local_decls[l].is_user_variable() ||
                invocations(mir.local_decls[l].source_info.span).contains(&scope))
    };
    common.retain(|&x|internal(local,x));
    if common.is_empty() {
        return None;
    }
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    for &(site, ctx) in uses.0.get(&local)? {
        if ctx.is_place_assignment() {
            writes.push(site);
            continue;
        }
        let span = mir.source_info(site).span;
        let within = invocations(span);
        common.retain(|x| within.contains(x));
        if common.is_empty() {
            return None;
        }
        if let Some(stmt) = mir[site.block].statements.get(site.statement_index) {
            if let StatementKind::Assign(a) = &stmt.kind {
                common.retain(|&x|internal(a.0.local,x));
                if common.is_empty() || a.0.is_indirect() {
                    return None;
                }
            }
        }
        reads.push(format!("{site:?} {ctx:?}"));
    }
    if reads.is_empty() || writes != [at] {
        return None;
    }
    let mac = *common.first()?;
    let data = mac.expn_data();
    Some(
        json!({"producer":format!("{at:?}"),"temporary":local.as_u32(),
        "invocation":format!("{mac:?}"),"macro":format!("{:?}",data.kind),
        "site":format!("{:?}",data.call_site),"consumers":reads}),
    )
}

// A macro can introduce a pattern token supplied by its caller.
// The pattern span alone is therefore not evidence of an external
// declaration. Bind the MIR pattern AND its initializer to a unique
// expanded let. A source let with a macro on its RHS stays external.
#[derive(Default)]
struct Declarations(Vec<(Span,Span,Span)>);
impl<'v> rustc_hir::intravisit::Visitor<'v> for Declarations{
    fn visit_local(&mut self,l:&'v rustc_hir::LetStmt<'v>){
        if let Some(init)=l.init{self.0.push((l.pat.span,init.span,l.span))}
        rustc_hir::intravisit::walk_local(self,l);
    }
}
fn internal_drop(mir:&Body<'_>, decls:&Declarations, uses:&Uses,local:Local, at:Location)->Option<(Location,Value)>{
    use rustc_middle::mir::{LocalInfo,BindingForm,visit::MutatingUseContext};
    let LocalInfo::User(BindingForm::Var(v))=mir.local_decls[local].local_info() else{return None};
    let (_,source)=v.opt_match_place?;
    let mut candidates=decls.0.iter().filter(|(pattern,init,_)|
        pattern.with_parent(None)==v.pat_span.with_parent(None)
            && init.with_parent(None)==source.with_parent(None));
    let &(_,_,statement)=candidates.next()?;
    if candidates.next().is_some(){return None}
    for exp in invocations(statement){
        if !invocations(source).contains(&exp){continue}
        let mut generation=None;
        let mut good=true;
        for &(op,ctx) in uses.0.get(&local)?{
            if matches!(ctx,PlaceContext::MutatingUse(MutatingUseContext::Drop))
                && matches!(&mir[op.block].terminator().kind,TerminatorKind::Drop{place,..} if place.as_local()==Some(local)){
                continue
            }
            // A ForLet fake read carries the pattern's context,
            // which can be the interpolated identifier from the caller.
            if mir[op.block].statements.get(op.statement_index).is_some_and(|s|
                matches!(&s.kind,StatementKind::FakeRead(r) if matches!(r.0,rustc_middle::mir::FakeReadCause::ForLet(_))
                    && r.1.as_local()==Some(local)
                    && s.source_info.span.with_parent(None)==v.pat_span.with_parent(None))) {
                continue
            }
            if !invocations(mir.source_info(op).span).contains(&exp){good=false;break}
            if ctx.is_place_assignment(){
                if generation.replace(op).is_some(){good=false;break}
            }
        }
        if good && generation.is_some(){
            return Some((generation?,json!({"invocation":format!("{exp:?}"),"declaration":format!("{statement:?}"),
                "macro":format!("{:?}",exp.expn_data().kind),"binding":local.as_u32(),
                "generation":format!("{:?}",generation?),"implicit_drop":format!("{at:?}")})))
        }
    }
    None
}

impl Classes {
    pub(super) fn collect(tcx: TyCtxt<'_>, bodies: &[SingleBody]) -> Self {
        let mut classes = Self::default();
        for b in bodies {
            let id = b.function.body.expect_local();
            let index = id.local_def_index.as_u32();
            for (i, a) in b.model.arrow_records.iter().enumerate() {
                if let Some(origin) = &a.call_result {
                    classes.arrows.insert((index, i), origin.at);
                }
            }
            let bwf = crate::portable::get_body_with_borrowck_facts(tcx, id);
            let mir = &bwf.body;
            for (bb,block) in mir.basic_blocks.iter_enumerated(){
                if block.is_cleanup {classes.cleanup.insert((index,bb.as_u32()));}
                let at=mir.terminator_loc(bb);
                if panic_action(tcx,mir,at){classes.primary_panic.insert((index,at));}
                let TerminatorKind::Call{args,target:None,..}=&block.terminator().kind else{continue};
                for (arg,input) in args.iter().enumerate(){
                    let Some(p)=input.node.place() else{continue};
                    if let Some(certificate)=assertion_detail(tcx,mir,at,arg,p){
                        classes.reports.insert(((index,at),arg),certificate);
                    }
                }
            }
            // The obligation inventory uses actual non-Copy operand reads.
            // The independent checker requires a rustc MoveOut at the site.
            let runs=crate::facts::draw_model::running_blocks(tcx,mir);
            for (bb, block) in mir.basic_blocks.iter_enumerated() {
                if !runs.contains(&bb) || block.is_cleanup {continue}
                let mut reads=MoveReads::default();
                reads.visit_basic_block_data(bb,block);
                for (at,l) in reads.0 {
                    let d=&mir.local_decls[l];
                    if d.is_user_variable() && !d.source_info.span.from_expansion() &&
                        mir.var_debug_info.iter().any(|dbg|!dbg.source_info.span.from_expansion() &&
                            matches!(dbg.value,rustc_middle::mir::VarDebugInfoContents::Place(p) if p.as_local()==Some(l))) &&
                        !tcx.type_is_copy_modulo_regions(mir.typing_env(tcx),tcx.erase_and_anonymize_regions(d.ty)) {
                        classes.consumed.insert((index,at,l));
                    }
                }
            }
            for (k, (&at, loan)) in bwf.borrow_set.location_map().iter().enumerate() {
                if !matches!(loan.activation_location(), TwoPhaseActivation::NotTwoPhase)
                    && matches!(mir[at.block].statements.get(at.statement_index).map(|s|&s.kind),
                        Some(StatementKind::Assign(a)) if matches!(a.1,Rvalue::Ref(_,BorrowKind::Mut{kind:MutBorrowKind::TwoPhaseBorrow},_)))
                {
                    classes.reservations.insert((index, at), k);
                }
            }
            let mut uses = Uses::default();
            uses.visit_body(mir);
            for (point,cert) in shared_inputs(mir){
                if !bwf.borrow_set.location_map().contains_key(&point){
                    classes.shared_deref.insert((index,format!("{point:?}")),cert);
                }
            }
            for (issue,(span,certificate)) in iterator_autorefs(tcx,mir,&uses){
                if !bwf.borrow_set.location_map().contains_key(&issue){
                    for (block,data) in mir.basic_blocks.iter_enumerated(){
                        for statement_index in 0..=data.statements.len(){
                            let at=Location{block,statement_index};
                            if inside_loop(mir,span,at){
                                classes.iterator_autorefs.insert((index,format!("{issue:?}"),at),certificate.clone());
                            }
                        }
                    }
                }
            }
            if let Some(skips)=skipped::Skips::collect(tcx,bwf,&uses){
                classes.skips.insert(index,skips);
            }
            let mut decls=Declarations::default();
            if let Some(body)=tcx.hir_maybe_body_owned_by(id){
                rustc_hir::intravisit::Visitor::visit_body(&mut decls,body);
            }
            for (bb,block) in mir.basic_blocks.iter_enumerated(){
                let TerminatorKind::Drop{place,..}=&block.terminator().kind else{continue};
                let Some(l)=place.as_local() else{continue};
                if block.is_cleanup{continue}
                let at=mir.terminator_loc(bb);
                if let Some((write,proof))=internal_drop(mir,&decls,&uses,l,at){
                    if matches!(mir[write.block].terminator().kind,TerminatorKind::Call{destination,..}
                        if write==mir.terminator_loc(write.block) && destination.as_local()==Some(l)){
                        classes.internal.insert((index,write),proof.clone());
                        classes.internal_stores.insert(((index,write),l.as_u32()),proof.clone());
                    }
                    classes.internal_drops.insert(((index,at),l.as_u32()),proof);
                }
            }
            for (bb, d) in mir.basic_blocks.iter_enumerated() {
                if !d.is_cleanup && matches!(d.terminator().kind, TerminatorKind::Call { .. }) {
                    let at = mir.terminator_loc(bb);
                    if let Some(proof) = internal_result(mir, &uses, at) {
                        classes.internal.insert((index, at), proof);
                    }
                }
            }
        }
        classes
    }
    pub(super) fn origin(&self, c: &Value) -> Option<Key> {
        let arrow = &c["result_arrow"];
        if let Some(i) = arrow[0].as_u64() {
            let key = (i as u32, arrow[1].as_u64()? as usize);
            return Some((key.0, *self.arrows.get(&key)?));
        }
        let body = c["stmt"].as_str()?.split_once('#')?.0.parse().ok()?;
        let at = &c["effect"]["occurrence"]["at"];
        Some((
            body,
            Location {
                block: BasicBlock::from_u32(at[0].as_u64()? as u32),
                statement_index: at[1].as_u64()? as usize,
            },
        ))
    }
    pub(super) fn consumed_skip(&self,body:u32,at:Location,local:Local)->Option<Value>{
        self.skips.get(&body)?.consumed(at,local)
    }
    pub(super) fn c8(&self,c:&Value,issues:&BTreeMap<(u32,u64),String>)->Option<Value>{
        let slot=&c["effect"]["slot"]["Loan"];
        if c["effect"]["role"]!="BorrowEnd" || slot["origin"]!="borrowck"{return None}
        let (body,at)=self.origin(c)?;
        let issue=issues.get(&(body,slot["loan"].as_u64()?))?;
        self.iterator_autorefs.get(&(body,issue.clone(),at)).cloned()
            .or_else(||self.shared_deref.get(&(body,issue.clone())).cloned())
    }
    pub(super) fn c6(&self,c:&Value)->Option<Value>{
        let (body,at)=self.origin(c)?;
        let occ=&c["effect"]["occurrence"];
        let block=occ["successor"][0].as_u64().map(|b|b as u32);
        if !self.cleanup.contains(&(body,at.block.as_u32())) &&
             !block.is_some_and(|b|self.cleanup.contains(&(body,b))){return None}
        let mut source=at;
        if let Some(bb)=occ["exit"][0].as_u64(){
            source=Location{block:BasicBlock::from_u32(bb as u32),statement_index:occ["exit"][1].as_u64()? as usize};
        }
        Some(json!({"cleanup":format!("{at:?}"),"successor":block,
            "explicit_panic":self.primary_panic.contains(&(body,source))}))
    }
    pub(super) fn report_leg(&self,body:u32,t:&crate::facts::draw_model::transfers::Transfer)->Option<&Value>{
        let at=t.proof.final_at?;
        if t.proof.producer==Some(at) && t.proof.read.is_none() && t.proof.source.is_none() &&
            t.proof.argument.is_none() && t.proof.effects.is_empty(){
            let slot=t.proof.store.as_ref()?;
            if slot.projection.is_empty(){
                return self.internal_stores.get(&((body,at),slot.local.as_u32()))
            }
        }
        self.reports.get(&((body,at),t.proof.argument?))
    }
    pub(super) fn c5(&self,c:&Value)->Option<Value>{
        let (body,at)=self.origin(c)?;
        self.skips.get(&body)?.event(at,&c["effect"])
    }
    pub(super) fn hidden_transfer(&self,b:u32,t:&crate::facts::draw_model::transfers::Transfer)->Option<Value>{
        self.skips.get(&b)?.transfer(t)
    }
    pub(super) fn c1(&self, c: &Value) -> Option<&Value> {
        if c["rule"]=="CENSUS.DROP" && c["effect"]["role"]=="Drop" {
            let slot=&c["effect"]["slot"]["Place"];
            if !slot["projection"].as_array()?.is_empty(){return None}
            return self.internal_drops.get(&(self.origin(c)?,slot["local"].as_u64()? as u32))
        }
        if c["rule"] != "CENSUS.RESULT" {
            return None;
        }
        self.internal.get(&self.origin(c)?)
    }
    pub(super) fn role(&self, c: &Value) -> Value {
        let e = &c["effect"];
        if c["rule"] == "CENSUS.RESULT" {
            json!("Result")
        } else if !c["argument"].is_null() {
            json!("Parameter")
        } else if c["stmt"].as_str().is_some_and(|s| s.contains("#wild:")) {
            json!("WildcardParameter")
        } else if e["role"] == "BorrowEnd" && e["slot"]["Loan"]["origin"] == "caller" {
            json!("CallerBoundary")
        } else if e["role"] == "Borrow"
            && self
                .origin(c)
                .and_then(|k| self.reservations.get(&k))
                .is_some_and(|&i| e["slot"]["Loan"]["loan"] == json!(i))
        {
            json!("Reservation")
        } else {
            e["role"].clone()
        }
    }
}

#[derive(Default)]
struct MoveReads(Vec<(Location, Local)>);
impl<'tcx> Visitor<'tcx> for MoveReads {
    fn visit_operand(&mut self,op:&rustc_middle::mir::Operand<'tcx>,at:Location){
        if let rustc_middle::mir::Operand::Move(p)=op{
            if let Some(l)=p.as_local(){self.0.push((at,l))}
        }
    }
}

// A call which the student spells panic! is itself the lesson. A
// hidden panic in assert! or a potentially unwinding call is not.
pub(super) fn panic_action(tcx:TyCtxt<'_>,mir:&Body<'_>,at:Location)->bool {
    let b=&mir[at.block];
    if at.statement_index!=b.statements.len() ||
        !matches!(b.terminator().kind,TerminatorKind::Call{target:None,..}){return false}
    let span=b.terminator().source_info.span;
    let Some(m)=invocations(span).last().copied() else{return false};
    m.expn_data().macro_def_id.is_some_and(|d|["std_panic_macro","core_panic_macro","core_panic_2021_macro",
        "unreachable_macro","todo_macro","unimplemented_macro"].iter()
        .any(|s|tcx.is_diagnostic_item(rustc_span::Symbol::intern(s),d)))
}

// The two references passed to the failure reporter are fresh inputs
// internal to the assertion. This does not classify the assertion's
// initial borrow of either operand or a message argument on failure.
fn assertion_detail(tcx:TyCtxt<'_>,mir:&Body<'_>,at:Location,arg:usize,passed:Place<'_>)->Option<Value>{
    if !matches!(arg,1|2){return None}
    let term=mir[at.block].terminator();
    let TerminatorKind::Call{func,target:None,..}=&term.kind else{return None};
    let id=func.const_fn_def()?.0;
    if tcx.crate_name(id.krate).as_str()!="core" || tcx.item_name(id).as_str()!="assert_failed"{return None}
    let local=passed.as_local()?;
    let exp=term.source_info.span.ctxt().outer_expn();
    let mac=exp.expn_data().macro_def_id?;
    if ![rustc_span::sym::assert_eq_macro,rustc_span::sym::assert_ne_macro].iter().any(|&s|tcx.is_diagnostic_item(s,mac)) ||
        mir.local_decls[local].source_info.span.ctxt().outer_expn()!=exp{return None}
    let mut writes=mir[at.block].statements.iter().enumerate().filter_map(|(i,s)|{
        let StatementKind::Assign(a)=&s.kind else{return None};
        (a.0.as_local()==Some(local)).then_some((i,s,a))
    });
    let (i,st,a)=writes.next()?;
    if writes.next().is_some() || st.source_info.span.ctxt().outer_expn()!=exp ||
        !matches!(a.1,Rvalue::Ref(_,BorrowKind::Shared,q) if q.is_indirect() &&
          mir.local_decls[q.local].source_info.span.ctxt().outer_expn()==exp){return None}
    Some(json!({"expansion":format!("{exp:?}"),"call":format!("{at:?}"),"reborrow":i,"operand":arg,"passed":local.as_u32()}))
}


// This decision can suppress a tooltip, never authorize one. Keep
// operand effects, even when the result of the call is private.
pub(super) fn omit_private_receipts(tcx:TyCtxt<'_>,mir:&Body<'_>,proofs:&mut Vec<verify::Proven>){
    let mut decls=Declarations::default();
    let Some(id)=mir.source.def_id().as_local() else{return};
    let Some(body)=tcx.hir_maybe_body_owned_by(id) else{return};
    rustc_hir::intravisit::Visitor::visit_body(&mut decls,body);
    if !decls.0.iter().any(|(_,_,stmt)|stmt.from_expansion()){return}
    let mut uses=Uses::default();
    uses.visit_body(mir);
    proofs.retain(|p|{
        let Fact::Result{dest,via:ResultPath::Whole,..}=p.fact() else{return true};
        if !dest.id.projection.is_empty(){return true}
        let l=dest.id.local;
        !mir.basic_blocks.iter_enumerated().any(|(bb,block)|!block.is_cleanup &&
            matches!(block.terminator().kind,TerminatorKind::Drop{place,..} if place.as_local()==Some(l)) &&
            internal_drop(mir,&decls,&uses,l,mir.terminator_loc(bb)).is_some_and(|(write,_)|
                write==mir.terminator_loc(write.block) && p.route().contains(&write) &&
                matches!(mir[write.block].terminator().kind,TerminatorKind::Call{destination,..} if destination.as_local()==Some(l))))
    })
}


// C8 for the end of a hidden iterator's automatic reborrow. This
// never waives the actual method input, the final reference use, or
// the borrow of the underlying owner. A written &*x, a mutable
// reference, a named iterator or even a second user of the temporary
// prevents this certificate.
fn iterator_autorefs(tcx:TyCtxt<'_>,mir:&Body<'_>,uses:&Uses)->BTreeMap<Location,(Span,Value)>{
    use rustc_hir::{Expr,ExprKind,LangItem,intravisit::{self,Visitor}};
    use rustc_middle::{mir::{ProjectionElem,VarDebugInfoContents},ty};
    #[derive(Default)]
    struct Methods(Vec<(Span,Span)>);
    impl<'v> Visitor<'v> for Methods{
        fn visit_expr(&mut self,e:&'v Expr<'v>){
            if let ExprKind::MethodCall(_,recv,[],_)=e.kind{
                if !e.span.from_expansion() && matches!(recv.kind,ExprKind::Path(..)){
                    self.0.push((recv.span,e.span));
                }
            }
            intravisit::walk_expr(self,e)
        }
    }
    let mut calls=Methods::default();
    let mut certs=BTreeMap::new();
    if !mir.basic_blocks.iter().any(|b|b.terminator().source_info.span.is_desugaring(rustc_span::DesugaringKind::ForLoop)){
        return certs
    }
    if let Some(body)=mir.source.def_id().as_local().and_then(|id|tcx.hir_maybe_body_owned_by(id)){
        calls.visit_body(body);
    }
    for (block,data) in mir.basic_blocks.iter_enumerated(){
        for (statement_index,stmt) in data.statements.iter().enumerate(){
            let StatementKind::Assign(pair)=&stmt.kind else{continue};
            let (dst,Rvalue::Ref(_,BorrowKind::Shared,base))=&**pair else{continue};
            if base.projection[..]!=[ProjectionElem::Deref] ||
                !matches!(mir.local_decls[base.local].ty.kind(),ty::Ref(_,_,m) if !m.is_mut()){continue}
            let issue=Location{block,statement_index};
            let mut at=issue;
            let mut arg=*dst;
            let mut path=vec![];
            let mut seen=BTreeSet::new();
            while let Some(tmp)=arg.as_local(){
                if !seen.insert(tmp) || !matches!(mir.local_kind(tmp),LocalKind::Temp) ||
                    mir.local_decls[tmp].is_user_variable() || mir.var_debug_info.iter().any(|d|
                        matches!(d.value,VarDebugInfoContents::Place(q) if q.local==tmp)){break}
                let Some(points)=uses.0.get(&tmp) else{break};
                let mut rest=points.iter().map(|&(q,_)|q).filter(|&q|q!=at);
                let Some(q)=rest.next() else{break};
                if rest.next().is_some() || q!=mir.terminator_loc(q.block){break}
                let term=mir[q.block].terminator();
                let TerminatorKind::Call{func,args,destination,target:Some(_),..}=&term.kind else{break};
                if args.len()!=1 || args[0].node.place()!=Some(arg){break}
                let Some((id,_))=func.const_fn_def() else{break};
                if at==issue && !calls.0.iter().any(|(recv,call)|recv.source_equal(stmt.source_info.span) &&
                    call.source_equal(term.source_info.span)){break}
                path.push(format!("{q:?}"));
                if tcx.is_lang_item(id,LangItem::IntoIterIntoIter) &&
                    term.source_info.span.is_desugaring(rustc_span::DesugaringKind::ForLoop){
                    certs.insert(issue,(term.source_info.span.source_callsite(),json!({"issue":format!("{issue:?}"),"calls":path,"local":base.local.as_u32(),
                        "reason":"hidden iterator reborrow through an immutable reference"})));
                    break
                }
                if !tcx.opt_associated_item(id).is_some_and(|a|a.is_method()){break}
                at=q;
                arg=*destination;
            }
        }
    }
    certs
}

// A reference retained in a named collection may outlive the
// iterator. Its end at the later use is not a hidden loop event.
fn inside_loop(mir:&Body<'_>,span:Span,at:Location)->bool{
    let here=mir.source_info(at).span.source_callsite();
    !span.is_dummy() && !here.is_dummy() && span.contains(here) && !mir[at.block].is_cleanup
}
pub(super) fn omit_iterator_ends(tcx:TyCtxt<'_>,mir:&Body<'_>,proofs:&mut Vec<verify::Proven>){
    let candidate=|p:&verify::Proven|matches!(p.fact(),Fact::End{loan,possible:None,secondary:None,..}
        if loan.index.is_none() && loan.kind==LoanKind::Shared &&
        loan.reborrow_through.as_ref().is_some_and(|n|n.ty==Category::SharedRef)) &&
        p.both.is_none() && p.contrast.is_none();
    if !proofs.iter().any(candidate){return}
    let mut uses=Uses::default();
    uses.visit_body(mir);
    let skip=iterator_autorefs(tcx,mir,&uses).into_iter()
        .map(|(q,(span,_))|(format!("{q:?}"),span)).collect::<BTreeMap<_,_>>();
    proofs.retain(|p|{
        let MarkWitness::Edge(at,_)=p.domain().witness else{return true};
        !candidate(p) || !matches!(p.fact(),Fact::End{loan,..} if
            skip.get(&loan.issue).is_some_and(|&span|inside_loop(mir,span,at)))
    });
}

// The end of an unindexed &*r through r: &T cannot lift any
// restriction on r. This does not cover the borrow of r’s storage,
// formation or delivery of the reference, last use, caller demand,
// the loan of the underlying owner, or any access through &mut T.
fn shared_inputs(mir:&Body<'_>)->BTreeMap<Location,Value>{
    use rustc_middle::{mir::ProjectionElem,ty};
    let mut out=BTreeMap::new();
    for (block,bb) in mir.basic_blocks.iter_enumerated(){
        for (statement_index,s) in bb.statements.iter().enumerate(){
            let StatementKind::Assign(a)=&s.kind else{continue};
            let Rvalue::Ref(region,BorrowKind::Shared,base)=a.1 else{continue};
            let ty::ReVar(vid)=region.kind() else{continue};
            if base.projection[..]!=[ProjectionElem::Deref] ||
                !matches!(mir.local_decls[base.local].ty.kind(),ty::Ref(_,_,m) if !m.is_mut()){continue}
            let issue=Location{block,statement_index};
            out.insert(issue,json!({"issue":format!("{issue:?}"),"input":base.local.index(),
                "region":vid.as_u32(),"unindexed_shared":true}));
        }
    }
    out
}
