//! Negative checks on what a sentence would let a student do. These
//! checks start again at the MIR and the borrow-checker input relations.
//! A rejected proposal loses its proof and fails the audit.
use super::*;
use rustc_middle::mir::visit::{PlaceContext, Visitor};
use rustc_middle::ty::TypeVisitableExt;

struct UseOf(Local, bool);
impl<'tcx> Visitor<'tcx> for UseOf {
    fn visit_local(&mut self, l: Local, context: PlaceContext, _: Location) {
        self.1 |= l == self.0 && context.is_use();
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // binding_mode distinguishes "mut x" from "ref mut x". This is
    // independent of LocalDecl::mutability, used by the classifier.
    fn mutable_binding(&self, l: Local) -> bool {
        matches!(self.mir.local_decls[l].local_info(),
            LocalInfo::User(BindingForm::Var(v)) if v.binding_mode.1 == Mutability::Mut) ||
        matches!(self.mir.local_decls[l].local_info(),
            LocalInfo::User(BindingForm::ImplicitSelf(rustc_hir::ImplicitSelfKind::Mut)))
    }

    // Starting at a proposed insertion, follow all paths in rustc's
    // graph, including imaginary ones. A cancelled implicit Drop is
    // harmless. A later use, including executing the insertion again
    // before the binding is renewed, is a counterexample.
    pub(super) fn move_counterexample(&self, l: Local, start: Location) -> Option<Location> {
        let mut seen = BTreeSet::new();
        let mut work = vec![start];
        while let Some(p) = work.pop() {
            if !seen.insert(p) {
                if p == start {
                    return Some(p);
                }
                continue;
            }
            let bb = &self.mir[p.block];
            let mut used = UseOf(l, false);
            if let Some(s) = bb.statements.get(p.statement_index) {
                if matches!(s.kind, StatementKind::StorageDead(x)|StatementKind::StorageLive(x) if x==l)
                {
                    continue;
                }
                used.visit_statement(s, p);
                if used.1 {
                    return Some(p);
                }
                work.push(p.successor_within_block());
            } else {
                let term = bb.terminator();
                match term.kind {
                    TerminatorKind::Drop {
                        place,
                        replace: false,
                        target,
                        ..
                    } if place.as_local() == Some(l) => work.push(target.start_location()),
                    _ => {
                        used.visit_terminator(term, p);
                        if used.1 {
                            return Some(p);
                        }
                        work.extend(term.successors().map(BasicBlock::start_location));
                    }
                }
            }
        }
        None
    }

    // Reachability of the loan from issuance through the inferred
    // region, stopping at the compiler's kill points. No Borrows cursor
    // or interval classifier is consulted.
    fn free_at(&self, l: Local, points: &[(usize, usize)]) -> Option<bool> {
        let input = self.bwf.input_facts.as_ref()?;
        let table = self.bwf.location_table.as_ref()?;
        for &(region, k, issue) in &input.loan_issued_at {
            let (_, loan) = self.bwf.borrow_set.location_map().get_index(k.index())?;
            if loan.borrowed_place().local != l {
                continue;
            }
            let live = self.raw.regions.get(&region.as_u32())?;
            let mut pending = vec![table.to_location(issue)];
            let mut seen = BTreeSet::new();
            while let Some(p) = pending.pop() {
                if !seen.insert(p) {
                    continue;
                }
                let mut follow = |q: Location| {
                    if !live.contains(&loc(q)) {
                        return true;
                    }
                    if points.contains(&(q.block.index(), q.statement_index)) {
                        return false;
                    }
                    if !input.loan_killed_at.contains(&(k, table.mid_index(q))) {
                        pending.push(q)
                    }
                    true
                };
                let data = &self.mir[p.block];
                let clean = if p.statement_index < data.statements.len() {
                    follow(p.successor_within_block())
                } else {
                    data.terminator()
                        .successors()
                        .map(BasicBlock::start_location)
                        .all(follow)
                };
                if !clean {
                    return Some(false);
                }
            }
        }
        Some(true)
    }

    pub(super) fn check_claims(&self, out: &mut Vec<Proven>, gaps: &mut Vec<Value>) {
        // A missing unwind effect may leave no certificate at all.
        // Audit the complete set of call exits, before filtering claims.
        for (bb,data) in traversal::preorder(self.mir) {
            let term=data.terminator();
            if !matches!(term.kind,TerminatorKind::Call{..}){continue}
            let at=self.mir.terminator_loc(bb);
            for to in term.successors(){
                let expected=term.successors().count()==1 && self.mir[to].is_cleanup
                    && matches!(term.unwind(),Some(UnwindAction::Cleanup(x)) if *x==to);
                if self.diverging(at,to.start_location())!=expected{
                    gaps.push(json!({"reason":"recheck: call cleanup edge","body":self.mir.source.def_id().index.as_u32(),
                        "at":format!("{at:?}"),"to":to.as_u32()}));
                }
            }
        }
        let mut runtime=None;
        out.retain(|p|{
            let reject=|why:&str|json!({"reason":format!("recheck: {why}"),
                "node":p.node,"body":p.domain.body.def_index(),"fact":p.fact,
                "at":format!("{:?}",p.domain.witness)});
            let resource=|l:Local|{
                let ty=Place::from(l).ty(self.mir,self.tcx).ty;
                !ty.has_param() && ty.needs_drop(self.tcx,self.mir.typing_env(self.tcx))
            };
            let why=match &p.fact {
                Fact::Consumed{source,mutable,resource:r,replaced,..}=>{
                    let l=source.id.local;
                    let MarkWitness::Point(Cut::At(at))=p.domain.witness else{
                        gaps.push(reject("no move location"));return false
                    };
                    if !self.reachable.contains(&at){Some("unreachable move")}
                    else if *mutable!=self.mutable_binding(l){Some("binding mode after move")}
                    else if resource(l)!=*r{Some("moved type")}
                    else if *replaced!=matches!(self.mir[at.block].statements.get(at.statement_index).map(|s|&s.kind),
                        Some(StatementKind::Assign(a)) if a.0.as_local()==Some(l)
                        && matches!(a.1,Rvalue::Use(Operand::Move(q)) if q.as_local()==Some(l))){
                        Some("replacement at move")
                    } else{None}
                }
                Fact::Access{place,access:Access::FieldOfReference{root,after_direct_use,entry_read_write},..}=>{
                    let l=place.id.local;
                    let t=self.mir.local_decls[l].ty;
                    let suffix=after_direct_use.is_none_or(|(b,i)|{
                        let block=BasicBlock::from_usize(b);
                        let at=Location{block,statement_index:i};
                        let Some(s)=self.mir[block].statements.get(i) else{return false};
                        let mut read=UseOf(l,false);
                        read.visit_statement(s,at);
                        read.1 && l.index()>0 && l.index()<=self.mir.arg_count &&
                            matches!(self.mir[block].terminator().kind,TerminatorKind::Return) &&
                            self.move_counterexample(l,at.successor_within_block()).is_none()
                    });
                    // Independently require an actual Copy of that
                    // accessible field at entry, before any loan or move.
                    let entry=START_BLOCK.start_location();
                    let primitive_access=!*entry_read_write || (l.index()>0 && l.index()<=self.mir.arg_count &&
                        matches!(t.kind(),ty::Ref(_,_,m) if m.is_mut()) && after_direct_use.is_none() &&
                        place.id.projection.len()==2 && self.uses.operands.get(&entry).is_some_and(|args|
                            args.iter().any(|(slot,moved)|!*moved && slot.as_ref()==Some(&place.id))) &&
                        self.free_at(l,&[(entry.block.index(),entry.statement_index)])==Some(true));
                    (!(primitive_access && suffix && root.id==PlaceId::local(l) && matches!(t.kind(),ty::Ref(_,_,m)
                         if m.is_mut()==(root.ty==Category::MutRef)) &&
                         matches!(p.domain.mark,MarkRef::Stroke{..}|MarkRef::Piece{..}) &&
                         matches!(place.id.projection.first(),Some(crate::facts::EndProjection::Deref)) &&
                         matches!(place.id.projection.last(),Some(crate::facts::EndProjection::Field(_)))))
                         .then_some("reference field projection")
                }
                Fact::Access{place,gap:Some(free),..}=>{
                    let l=place.id.local;
                    if free.writable && !self.mutable_binding(l){Some("immutable binding at write")}
                    else if free.movable && free.cuts.iter().any(|&(b,i)|
                        self.move_counterexample(l,Location{block:BasicBlock::from_usize(b),statement_index:i}).is_some()){
                        Some("later use after inserted move")
                    }else if self.free_at(l,&free.cuts)!=Some(true){Some("loan reaches proposed use")}
                    else{None}
                }
                Fact::Drop{block,flag,decision:DropDecision::Runtime{how,tests,..},..}=>{
                    let MarkWitness::Point(Cut::At(at))=p.domain.witness else{
                        gaps.push(reject("no drop location"));return false
                    };
                    let verified=runtime.get_or_insert_with(||runtime::Replay::new(self))
                        .as_ref().and_then(|rt|rt.check_strength(at,*block,how,tests,*flag));
                    (verified!=Some(true)).then_some("destructor path or flag")
                }
                Fact::Drop{place,scope_resource:Some(r),..} if resource(place.id.local)!=*r=>Some("drop strength"),
                _=>None,
            };
            if let Some(msg)=why{gaps.push(reject(msg));false}else{true}
        });
    }
}
