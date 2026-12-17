//! A closure is a different compiler body. An outer-column note is
//! eligible only for the exact environment field populated from that
//! column, and speaks explicitly about execution *inside* the closure.
use super::*;
use rustc_hir::def_id::LocalDefId;

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn capture(
        &self,
        outer: LocalDefId,
        column: Local,
        loan: LoanSite,
        at: Location,
    ) -> Option<CaptureProof> {
        let owner = self.mir.source.def_id().expect_local();
        if !self.raw.mir.closure_body || self.tcx.local_parent(owner) != outer {
            return None;
        }
        // Conditional body uses need a separate arm home. The outer
        // capture dot must not select any one invocation or inner arm.
        self.straight(START_BLOCK.start_location(), at)?;
        let (_, Rvalue::Ref(_, _, place)) = self.assignment(loan.issue?)? else {
            return None;
        };
        if place.local.index() != 1 {
            return None;
        }
        let env_ty = self.mir.local_decls[place.local].ty;
        let tail = if env_ty.is_ref() {
            let [ProjectionElem::Deref, tail @ ..] = &place.projection[..] else {
                return None;
            };
            tail
        } else {
            &place.projection[..]
        };
        let [ProjectionElem::Field(f, _), rest @ ..] = tail else {
            return None;
        };
        let field = f.index();
        let cap = self.tcx.closure_captures(owner).get(field)?;
        if !cap.place.projections.is_empty() {
            return None;
        }
        let indirect = matches!(cap.info.capture_kind, ty::UpvarCapture::ByRef(_));
        if indirect && rest != [ProjectionElem::Deref] || !indirect && !rest.is_empty() {
            return None;
        }
        self.capture_column(outer,column,*place,field)
    }

    pub(super) fn capture_column(&self, outer:LocalDefId,column:Local,place:Place<'tcx>,field:usize) -> Option<CaptureProof> {
        let owner=self.mir.source.def_id().expect_local();
        if !self.raw.mir.closure_body || self.tcx.local_parent(owner)!=outer || self.environment(place)?.2 != field {
            return None
        }
        let source=Named{
            components:vec![],
            id:PlaceId::new(self.tcx,place),
            name:format!("the captured {}",self.environment(place)?.1),
            ty:self.category(place.ty(self.mir,self.tcx).ty),
        };
        self.trace_environment(owner, column, field, &source)
    }

    fn trace_environment(&self, owner:LocalDefId,column:Local,field:usize,source:&Named) -> Option<CaptureProof>{
        let outer=self.tcx.local_parent(owner);
        let cap=self.tcx.closure_captures(owner).get(field)?;
        // Rustc records projections both in the upvar and in the
        // operand supplying the aggregate field. Check their identity
        // before seeking a column for the field or any ancestor.
        let upper = &crate::portable::get_body_with_borrowck_facts(self.tcx, outer).body;
        let guard=matches!(upper.local_decls.get(column)?.local_info(),LocalInfo::User(BindingForm::RefForGuard(_)));
        // A nested closure can receive a reference through a parent's
        // environment. Prove the exact slot, projection and root HirId at
        // each step, then require the parent aggregate to supply that slot.
        let nested=column.index()==1 && self.tcx.is_closure_like(outer.to_def_id()) &&
            matches!(upper.local_decls[column].ty.peel_refs().kind(),ty::Closure(id,_) if *id==outer.to_def_id());
        let parent_field=|q:Place<'tcx>|->Option<usize>{
            if !nested || q.local!=column || !cap.place.projections.is_empty(){return None}
            let env=upper.local_decls[column].ty;
            let args=match env.peel_refs().kind(){ty::Closure(_,args)=>args,_=>return None};
            let tail=if env.is_ref(){
                let [ProjectionElem::Deref,tail @ ..]=&q.projection[..] else{return None};
                tail
            }else{&q.projection[..]};
            let [ProjectionElem::Field(slot,ty),rest @ ..]=tail else{return None};
            let parent=self.tcx.closure_captures(outer).get(slot.index())?;
            if parent.get_root_variable()!=cap.get_root_variable() || !parent.place.projections.is_empty()
                || self.tcx.erase_and_anonymize_regions(*args.as_closure().upvar_tys().get(slot.index())?)!=self.tcx.erase_and_anonymize_regions(*ty){return None}
            let by_ref=matches!(parent.info.capture_kind,ty::UpvarCapture::ByRef(_));
            if (by_ref && rest!=[ProjectionElem::Deref]) || (!by_ref && !rest.is_empty()){return None}
            upper.var_debug_info.iter().any(|d|d.name==self.tcx.hir_name(cap.get_root_variable()) &&
                matches!(d.value,VarDebugInfoContents::Place(p) if p.local==q.local && self.tcx.erase_and_anonymize_regions(p.projection)==self.tcx.erase_and_anonymize_regions(q.projection))).then_some(slot.index())
        };
        let supplied=|q:Place<'tcx>|{
            use rustc_middle::hir::place::ProjectionKind;
            if nested{return parent_field(q).is_some()}
            let parts=if guard{
                let [ProjectionElem::Deref,suffix @ ..]=&q.projection[..] else{return false};
                suffix
            }else{&q.projection[..]};
            q.local==column && cap.place.projections.len()==parts.len()
            && cap.place.projections.iter().zip(parts.iter().copied()).all(|(a,b)|match (a.kind,b){
                (ProjectionKind::Deref,ProjectionElem::Deref)=>true,
                (ProjectionKind::Field(x,_),ProjectionElem::Field(y,_))=>x==y,
                _=>false,
            })
        };
        let indirect=matches!(cap.info.capture_kind,ty::UpvarCapture::ByRef(_));
        if !guard && !nested && !upper.local_decls.get(column)?.is_user_variable() {
            return None;
        }
        let root = self.tcx.hir_name(cap.get_root_variable());
        // A shadow may repeat the spelling. The aggregate operand
        // identifies one local; check the debug spelling on that local.
        // Rustc records a separate, borrowed local for a match guard.
        if !nested && !upper.var_debug_info.iter().any(|d|d.name==root &&
            matches!(d.value,VarDebugInfoContents::Place(q) if q.as_local()==Some(column))){
            return None;
        }
        let mut cleanup=vec![];
        let mut normal=vec![];
        let mut parent_slot=None;
        let mut entry:Option<CaptureProof> = None;
        for (bb, block) in upper.basic_blocks.iter_enumerated() {
            for (i, stmt) in block.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &stmt.kind else {
                    continue;
                };
                let Rvalue::Aggregate(kind, ops) = &a.1 else {
                    continue;
                };
                let AggregateKind::Closure(id, ..) = **kind else {
                    continue;
                };
                if id != owner.to_def_id() {
                    continue;
                }
                let input = ops.iter().nth(field)?.place()?;
                // Replacement stores can be cloned onto the unwind
                // edge. Such a clone cannot establish a normal capture.
                // Require the same input as a checked normal site.
                if block.is_cleanup {
                    cleanup.push(input);
                    continue;
                }
                normal.push(input);
                let mut from=input;
                let via_ref = if indirect {
                    let operand=input.as_local()?;
                    // Single-stage, fresh scratch. Only other Ref
                    // assignments and storage markers may intervene.
                    if operand.index() <= upper.arg_count
                        || upper.local_decls[operand].is_user_variable()
                    {
                        return None;
                    }
                    let mut found = None;
                    for j in (0..i).rev() {
                        match &block.statements[j].kind {
                            StatementKind::StorageLive(l) | StatementKind::StorageDead(l)
                                if *l != operand => {}
                            StatementKind::Assign(b) if matches!(b.1, Rvalue::Ref(..)) => {
                                let q = b.0.as_local()?;
                                if q == operand {
                                    let Rvalue::Ref(_, _, source) = b.1 else {
                                        return None;
                                    };
                                    from=source;
                                    if !supplied(source) {
                                        return None;
                                    }
                                    found = Some(format!(
                                        "{:?}",
                                        Location {
                                            block: bb,
                                            statement_index: j
                                        }
                                    ));
                                    break;
                                }
                                if q == column {
                                    return None;
                                }
                            }
                            _ => return None,
                        }
                    }
                    Some(found?)
                } else {
                    if !supplied(input) {
                        return None;
                    }
                    None
                };
                let aggregate = format!(
                    "{:?}",
                    Location {
                        block: bb,
                        statement_index: i
                    }
                );
                // Guard alternatives and split initialization can
                // duplicate the aggregate in MIR. The same column must
                // supply this field at every construction of this closure.
                if let Some(first)=&mut entry {
                    if first.column!=PlaceId::new(self.tcx,from){return None}
                    if first.environment != Some(PlaceId::new(self.tcx,a.0)){first.environment=None;}
                    first.other_sites.push((aggregate,via_ref));
                    continue;
                }
                if nested{parent_slot=Some(parent_field(from)?)}
                entry = Some(CaptureProof {
                    through:vec![],
                    other_sites:vec![],
                    outer: outer.local_def_index.as_u32(),
                    column: PlaceId::new(self.tcx,from),
                    environment:Some(PlaceId::new(self.tcx,a.0)),
                    field,
                    aggregate,
                    via_ref,
                    source:source.clone(),
                });
            }
        }
        if !cleanup.iter().all(|p|normal.contains(p)){return None}
        if let Some(slot)=parent_slot{
            let e=entry?;
            let grand=self.tcx.local_parent(outer);
            let body=&crate::portable::get_body_with_borrowck_facts(self.tcx,grand).body;
            let mut result=body.local_decls.indices().find_map(|l|self.trace_environment(outer,l,slot,source))?;
            result.through.push((e.outer,field,e.aggregate,e.via_ref,e.column.clone()));
            for (site,via) in e.other_sites{result.through.push((e.outer,field,site,via,e.column.clone()))}
            return Some(result)
        }
        entry
    }
}
