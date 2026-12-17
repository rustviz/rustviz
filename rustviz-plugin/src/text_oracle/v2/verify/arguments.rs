//! Identify the argument by the callee declaration, not the spelling
//! at the call site. Keep slot numbers in the certificate, including
//! on method calls where Rust inserts the first operand.
use super::*;
impl Compiler<'_, '_> {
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
        Some(CallInput{name,receiver,distinct})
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
