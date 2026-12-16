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

type Key = (u32, Location);
#[derive(Default)]
pub(super) struct Classes {
    pub consumed: BTreeSet<(u32,Location,Local)>,
    reservations: BTreeMap<Key, usize>,
    internal: BTreeMap<Key, Value>,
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
    fn origin(&self, c: &Value) -> Option<Key> {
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
    pub(super) fn c1(&self, c: &Value) -> Option<&Value> {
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
