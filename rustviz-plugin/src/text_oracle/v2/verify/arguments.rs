//! Identify the argument by the callee declaration, not the spelling
//! at the call site. Keep slot numbers in the certificate, including
//! on method calls where Rust inserts the first operand.
use super::*;
impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn name_borrow_inputs(&self,out:&mut [Proven]){
        for p in out{
            let Fact::Borrow{loan,to:slot@None,usage:None,formatting:None}=&mut p.fact else{continue};
            let MarkWitness::Point(Cut::At(start))=p.domain.witness else{continue};
            if p.expansion.is_some() || loan.receiver.is_some() || loan.via.is_some()
                || loan.reborrow_through.is_some() || loan.kind==LoanKind::Unique ||
                !(p.route.is_empty() || p.route==[start]) {continue}
            let Some((stored,Rvalue::Ref(_,_,source)))=self.assignment(start) else{continue};
            if PlaceId::new(self.tcx,*source)!=loan.source.id {continue}
            let Some(at)=self.consumer(start,*stored) else{continue};
            if start.block!=at.block || self.mir.source_info(at).span.from_expansion(){continue}
            let Some(TerminatorKind::Call{args,func,..})=self.term(at) else{continue};
            let Some(i)=args.iter().position(|a|matches!(a.node,Operand::Move(q) if q==*stored)) else{continue};
            let Some(dest@Destination::Call{for_loop:false,..})=self.call_input(at,func,i) else{continue};
            *slot=Some(dest);
            p.route=vec![start,at];
            p.evidence.push_str(&format!("; {stored:?} supplies argument {} at {at:?}",i+1));
        }
    }

    pub(super) fn call_input_name(&self, p: &Proven) -> Option<CallInput> {
        use rustc_hir::{PatKind,def::DefKind};
        let (call, argument, callee) = match p.fact() {
            Fact::Borrow {to:Some(Destination::Call{at,argument,callee,..}),..}
            |Fact::Move {to:Destination::Call{at,argument,callee,..},..}
            |Fact::Copy {to:Destination::Call{at,argument,callee,..},..} => {
                let call=p.delivery()?;
                if &format!("{call:?}")!=at {return None}
                (call,*argument,callee)
            }
            Fact::Relay {receiver,argument,..} => (p.delivery()?,*argument,receiver),
            Fact::Constructed { passed, .. }
            | Fact::Activate { site: ActivationSite::SavedArgument(passed), .. } => {
                let call = p.delivery()?;
                if passed.at != format!("{call:?}") {
                    return None;
                }
                (call, passed.argument, &passed.callee)
            }
            Fact::Result{via:ResultPath::Scratch,..}=>{
                let components_in_call::Transfer::Result{route,argument,receiver,..} =
                    p.execution.component_move.as_ref()? else{return None};
                (*route.last()?,*argument,receiver)
            }
            // The call that *used* the reference can be earlier than
            // the call whose return ends its region. Resolve the slot
            // at its own call, even when both borrow the same local.
            Fact::End {
                link: Some(EndLink::Shared { prepared: Some(input), .. }), ..
            } | Fact::End {
                secondary: Some(SecondaryEnd { prepared: Some(input), .. }), ..
            } => (*input.route.last()?, input.argument, &input.callee),
            Fact::End { operand: Some(EndOperand::Reborrow(input)), .. } =>
                (*input.route.last()?, input.argument, &input.callee),
            Fact::End { operand: Some(EndOperand::Parameter(i)),
                        returning: Some(CallEnd::Named(callee)), .. } => {
                let MarkWitness::Edge(call, _) = p.domain.witness else { return None };
                (call, *i, callee)
            }
            Fact::Signature {call,callee,argument,..} => (*call,*argument,callee),
            Fact::Result {callee,via:ResultPath::WithInputs{first,second:None,..},..} =>
                (match p.domain.witness{MarkWitness::Edge(a,_) if p.route()==[a]=>a,_=>return None},first.argument,callee),
            Fact::Handoff{delivery:d}=>match &d.destination {
                Recipient::Argument{callee,slot} => (p.delivery()?,slot+1,callee),
                _=>return None
            },
            _=>return None
        };
        let TerminatorKind::Call{func,args,..}=self.term(call)? else{return None};
        let (def,_)=func.const_fn_def()?;
        let i=argument.checked_sub(1)?;
        if i>=args.len() || self.callee(call,func).as_ref()!=Some(callee)
            || !matches!(self.tcx.def_kind(def),DefKind::Fn|DefKind::AssocFn) {return None}
        let method=self.tcx.opt_associated_item(def).is_some_and(|a|a.is_method());
        let receiver=method && i==0;
        let distinct=receiver || args.len()==1+usize::from(method);
        // A local binding is the parameter only with a simple pattern.
        // In particular do not name one component of a destructuring
        // pattern as though it were the entire argument.
        // The key and value positions of the standard HashMap method
        // are part of its API. Check the receiver type, not a user method
        // with the same spelling or a local type named HashMap.
        let map=method && args.len()==3 && self.tcx.trait_of_assoc(def).is_none()
            && self.tcx.opt_item_name(def).is_some_and(|s|s.as_str()=="insert")
            && matches!(args[0].node.ty(self.mir,self.tcx).kind(),ty::Ref(_,t,m) if m.is_mut()
                && t.ty_adt_def().is_some_and(|a|self.tcx.is_diagnostic_item(rustc_span::Symbol::intern("HashMap"),a.did())));
        let name=def.as_local().and_then(|id|{
            let body=self.tcx.hir_maybe_body_owned_by(id)?;
            if body.params.len()!=args.len() {return None}
            let pat=body.params[i].pat;
            let PatKind::Binding(mode,_,ident,None)=pat.kind else{return None};
            if !matches!(mode.0,rustc_hir::ByRef::No) || ident.span.from_expansion() || ident.span.is_dummy(){return None}
            let s=self.tcx.sess.source_map().span_to_snippet(ident.span).ok()?;
            (s.strip_prefix("r#").unwrap_or(&s)==ident.name.as_str() && s.len()<=32).then_some(s)
        });
        let name=match (map,i){
            (true,1)=>Some("the key".into()),
            (true,2)=>Some("the value".into()),
            _=>name
        };
        let qualified=if receiver && matches!(p.fact,Fact::Borrow{usage:Some(BorrowUse::Argument{..}),..}) {
            self.written_qualifier(call,def)
        }else{None};
        let written_argument = if method && i > 0 {
            self.method_argument(call, i, def)
        } else {
            None
        };
        Some(CallInput{name,receiver,distinct,qualified,written_argument})
    }

    // A method DefId alone is insufficient. Vec::insert(&mut v, k, x)
    // has three written arguments and v.insert(k, x) has two. Require
    // the exact typed application and the identity of the operand in
    // that application before discounting the implicit receiver.
    pub(super) fn method_argument(
        &self,
        at: Location,
        index: usize,
        def: rustc_hir::def_id::DefId,
    ) -> Option<usize> {
        let TerminatorKind::Call { args, .. } = self.term(at)? else {
            return None;
        };
        let calls = self.applications(at)?;
        let [expr] = calls.as_slice() else { return None };
        let rustc_hir::ExprKind::MethodCall(_, receiver, values, _) = expr.kind else {
            return None;
        };
        let owner = self.mir.source.def_id().as_local()?;
        let value = values.get(index.checked_sub(1)?)?;
        let at_input = |slot: usize, source: rustc_span::Span| {
            let operand = args[slot].span;
            if source.is_dummy() || operand.is_dummy() || !operand.source_equal(source) {
                return false;
            }
            if !source.from_expansion() && !operand.from_expansion() {
                return true;
            }
            // A macro can produce an entire argument. The operand
            // must come from this very expansion and its invocation
            // must be inside the written method call.
            source.ctxt() == operand.ctxt()
                && source.source_callsite().source_equal(operand.source_callsite())
                && expr.span.source_callsite().contains(source.source_callsite())
        };
        (values.len() + 1 == args.len()
            && at_input(0, receiver.span)
            && at_input(index, value.span)
            && self.tcx.typeck(owner).type_dependent_def_id(expr.hir_id) == Some(def))
            .then_some(index)
    }

    // A trait method's DefId alone loses the type written at a
    // fully qualified call. Require both the exact Call span and
    // typeck resolution of the source path to this same definition.
    pub(super) fn written_qualifier(&self, at:Location, def:rustc_hir::def_id::DefId) -> Option<String> {
        let name=self.written_path(at,def)?;
        let (qualifier,method)=name.split_once("::")?;
        if method!=self.tcx.opt_item_name(def)?.as_str() || qualifier.is_empty()
            || name.len()>48 || !qualifier.chars().all(|c|c=='_' || c.is_alphanumeric()){return None}
        Some(name)
    }

    fn applications(&self, at: Location) -> Option<Vec<&'tcx rustc_hir::Expr<'tcx>>> {
        use rustc_hir::{Expr,ExprKind,intravisit::{self,Visitor}};
        let span=self.mir.source_info(at).span;
        if span.is_dummy(){return None}
        struct Calls<'h>(rustc_span::Span,Vec<&'h Expr<'h>>);
        impl<'h> Visitor<'h> for Calls<'h>{
            fn visit_expr(&mut self,e:&'h Expr<'h>){
                if matches!(e.kind, ExprKind::Call(..) | ExprKind::MethodCall(..))
                    && e.span.source_equal(self.0) && e.span.ctxt()==self.0.ctxt() {
                    self.1.push(e);
                }
                intravisit::walk_expr(self,e);
            }
        }
        let owner=self.mir.source.def_id().as_local()?;
        let mut calls=Calls(span,Vec::new());
        calls.visit_body(self.tcx.hir_maybe_body_owned_by(owner)?);
        Some(calls.1)
    }

    fn written_calls(&self, at: Location) -> Option<Vec<&'tcx rustc_hir::Expr<'tcx>>> {
        if self.mir.source_info(at).span.from_expansion() {
            return None;
        }
        Some(self.applications(at)?.into_iter().filter_map(|e| match e.kind {
            rustc_hir::ExprKind::Call(fun, _) if !fun.span.from_expansion() => Some(fun),
            _ => None,
        }).collect())
    }

    pub(super) fn written_function(&self, at: Location) -> Option<&'tcx rustc_hir::Expr<'tcx>> {
        let calls=self.written_calls(at)?;
        let [fun]=calls.as_slice() else{return None};
        Some(*fun)
    }

    pub(super) fn written_path(&self, at:Location, def:rustc_hir::def_id::DefId) -> Option<String> {
        self.resolved_function(self.written_function(at)?,def)
    }

    // Interpolation can duplicate source ranges. A shared name
    // is usable only when every HIR instance agrees with this call.
    pub(super) fn interpolated_function(&self,at:Location,def:rustc_hir::def_id::DefId)->Option<String>{
        let calls=self.written_calls(at)?;
        let (fun,others)=calls.split_first()?;
        let name=self.resolved_function(fun,def)?;
        for candidate in others {
            if !candidate.span.source_equal(fun.span) || self.resolved_function(candidate,def)?!=name {
                return None
            }
        }
        Some(name)
    }

    fn resolved_function(&self,fun:&rustc_hir::Expr<'_>,def:rustc_hir::def_id::DefId)->Option<String>{
        let owner=self.mir.source.def_id().as_local()?;
        let rustc_hir::ExprKind::Path(ref path)=fun.kind else{return None};
        let resolved=self.tcx.typeck(owner).qpath_res(path,fun.hir_id);
        if resolved.opt_def_id()!=Some(def){return None}
        let name=self.tcx.sess.source_map().span_to_snippet(fun.span).ok()?;
        let method=name.rsplit("::").next()?;
        if method!=self.tcx.opt_item_name(def)?.as_str() || name.len()>48 ||
            name.split("::").any(|q|q.is_empty() || !q.chars().all(|c|c=='_' || c.is_alphanumeric())){
            return None
        }
        Some(name)
    }
}

impl Compiler<'_, '_> {
    // A zero-field constructor or a closure with no captures can
    // distinguish two calls without a mark for a compiler temporary.
    pub(super) fn empty_input(&self,p:&Proven)->Option<EmptyInput>{
        let Fact::Result{dest,callee,via:ResultPath::Whole}=p.fact() else{return None};
        let MarkWitness::Edge(at,to)=p.domain.witness else{return None};
        let TerminatorKind::Call{func,args,destination,target:Some(target),..}=self.term(at)? else{return None};
        if p.route()!=[at] || to!=target.start_location() || !self.real_edge(at,to) ||
            self.mir.source_info(at).span.from_expansion() || self.invocation(at,func) ||
            dest.id!=PlaceId::new(self.tcx,*destination) || !dest.components.is_empty() ||
            !self.mir.local_decls[destination.as_local()?].is_user_variable() ||
            &self.callee(at,func)?!=callee {return None}
        let mut candidates=args.iter().enumerate().filter_map(|(i,arg)|{
            let Operand::Move(slot)=arg.node else{return None};
            let [build]=self.definitions.get(&slot.as_local()?)?.as_slice() else{return None};
            let (lhs,Rvalue::Aggregate(k,items))=self.assignment(*build)? else{return None};
            if *lhs!=slot || !items.is_empty() || self.consumer(*build,slot)!=Some(at) ||
                self.mir.source_info(*build).span.from_expansion() ||
                !self.mir.source_info(at).span.contains(self.mir.source_info(*build).span) ||
                self.tcx.erase_and_anonymize_regions(slot.ty(self.mir,self.tcx).ty)
                    .needs_drop(self.tcx,self.mir.typing_env(self.tcx)) {return None}
            let (variant,closure)=match **k{
                AggregateKind::Adt(def,tag,_,_,None) if args.len()==1 && self.tcx.adt_def(def).is_enum()=>{
                    let v=self.tcx.adt_def(def).variant(tag);
                    if !v.fields.is_empty() {return None}
                    (Some((self.tcx.item_name(def).to_string(),tag.index(),v.name.to_string())),None)
                }
                AggregateKind::Closure(def,params) if params.as_closure().upvar_tys().is_empty() &&
                    self.tcx.closure_captures(def.as_local()?).is_empty()=>(None,Some(def.index.as_u32())),
                _=>return None,
            };
            Some(EmptyInput{build:*build,slot:PlaceId::new(self.tcx,slot),argument:i+1,variant,closure})
        });
        let input=candidates.next()?;
        candidates.next().is_none().then_some(input)
    }
}

impl Compiler<'_, '_>{
    // A guard's view is a reference even when its pattern eventually
    // copies a value. Link it to the *same* HIR binding through rustc's
    // RefForGuard local, and check the eventual MIR Copy on success.
    pub(super) fn guard_copies(&self,out:&mut [Proven]){
        let copies=out.iter().filter_map(|p|{
            let Fact::Copy{source,to:Destination::Place(dest),..}=p.fact() else{return None};
            let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
            let (q,Rvalue::Use(Operand::Copy(input)))=self.assignment(at)? else{return None};
            (PlaceId::new(self.tcx,*input)==source.id && PlaceId::new(self.tcx,*q)==dest.id)
                .then_some((source.id.clone(),dest.clone(),at))
        }).collect::<Vec<_>>();
        if copies.is_empty(){return}
        for p in out{
            let Fact::Borrow{loan,usage:Some(BorrowUse::Guard{binding,slot}),..}=&p.fact else{continue};
            if !slot.projection.is_empty() || !loan.source.id.projection.is_empty(){continue}
            let LocalInfo::User(BindingForm::RefForGuard(local))=self.mir.local_decls[slot.local].local_info() else{continue};
            let MarkWitness::Point(Cut::At(start))=p.domain.witness else{continue};
            let Some((dest,Rvalue::Ref(_,BorrowKind::Shared,origin)))=self.assignment(start) else{continue};
            if dest.as_local()!=Some(slot.local) || PlaceId::new(self.tcx,*origin)!=loan.source.id{continue}
            let mut matches=copies.iter().filter(|(src,to,at)|*src==loan.source.id &&
                to.id==PlaceId::local(*local) && to.name==*binding &&
                start.dominates(*at,self.mir.basic_blocks.dominators()) && self.reachable.contains(at) &&
                self.branch(*at).is_some_and(|(test,leg)|start.block==test.block &&
                    matches!(self.term(test),Some(TerminatorKind::SwitchInt{targets,..}) if
                        targets.target_for_value(1)==leg.block && targets.target_for_value(0)!=leg.block)));
            if let (Some((_,_,at)),None)=(matches.next(),matches.next()){
                p.execution.guard_copy=Some(*at);
                p.evidence.push_str(&format!("; guard slot {slot:?} aliases {local:?}, Copy from {origin:?} at {at:?}"));
            }
        }
    }
}
