//! Identify the argument by the callee declaration, not the spelling
//! at the call site. Keep slot numbers in the certificate, including
//! on method calls where Rust inserts the first operand.
use super::*;
impl Compiler<'_, '_> {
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
