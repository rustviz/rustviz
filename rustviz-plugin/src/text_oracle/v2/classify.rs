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
    reservations: BTreeMap<Key, usize>,
    internal: BTreeMap<Key, Value>,
    reports:BTreeMap<(Key,usize),Value>,
    cleanup:BTreeSet<(u32,u32)>,
    primary_panic:BTreeSet<Key>,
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
fn internal_drop(mir:&Body<'_>, decls:&Declarations, uses:&Uses,local:Local, at:Location)->Option<Value>{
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
            return Some(json!({"invocation":format!("{exp:?}"),"declaration":format!("{statement:?}"),
                "macro":format!("{:?}",exp.expn_data().kind),"binding":local.as_u32(),
                "generation":format!("{:?}",generation?),"implicit_drop":format!("{at:?}")}))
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
                if let Some(proof)=internal_drop(mir,&decls,&uses,l,at){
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
        if self.primary_panic.contains(&(body,source)){return None}
        Some(json!({"cleanup":format!("{at:?}"),"successor":block}))
    }
    pub(super) fn report_leg(&self,body:u32,t:&crate::facts::draw_model::transfers::Transfer)->Option<&Value>{
        self.reports.get(&((body,t.proof.final_at?),t.proof.argument?))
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
