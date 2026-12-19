// Compiled only into the isolated unit-test driver. Challenge actual
// MIR predicates even when a second later filter protects the output.
// Negative cases deliberately substitute a different operand, branch,
// predecessor, iteration or consumer. All come from the input program.
fn challenge_predicates(c:&Compiler<'_, '_>,requests:&[Request]) {
    let id=std::env::var("RV3_PREDICATE").unwrap_or_default();
    if id.is_empty(){return}
    let example=c.tcx.def_path_str(c.mir.source.def_id());
    let emit=|ok:bool,w:String|{
        eprintln!("UNIT {} {} {example} {w}",id,if ok{"passed"}else{"failed"});
    };
    let start=Location::START;
    if id=="M35" {
        // A ref or ref mut binding in the function signature gets a
        // reference. The incoming slot is a separate argument that must
        // resolve even though there is no debug name on its MIR local.
        use rustc_hir::{ByRef, PatKind};
        let Some(owner)=c.mir.source.def_id().as_local() else{return};
        let Some(body)=c.tcx.hir_maybe_body_owned_by(owner) else{return};
        if body.params.len()!=c.mir.arg_count {return}
        for (arg,param) in c.mir.args_iter().zip(body.params) {
            if matches!(param.pat.kind,PatKind::Binding(mode,_,_,None) if matches!(mode.0,ByRef::Yes(..))) {
                let born=c.parameter(arg).is_some_and(|n|n.id==PlaceId::local(arg));
                emit(born,format!("binding {:?}, incoming {arg:?}",param.pat.span));
            }
        }
        return
    }
    let blocks=c.mir.basic_blocks.indices().filter(|&b|c.reachable.contains(&b.start_location())&&!c.mir[b].is_cleanup);
    for b in blocks {
        let x=c.mir.terminator_loc(b);
        let term=c.mir[b].terminator();
        match id.as_str(){
            "M08" if example.ends_with("paths")=>{
                // s is still used in both arms.
                if b==START_BLOCK{emit(!state::State::final_value(c,Local::from_u32(2),&BTreeSet::from([start])),format!("s at {start:?}"))}
            }
            "M17"|"M18" if example.ends_with(if id=="M17"{"escape"}else{"repoint"})=>{
                if let TerminatorKind::Call{func,..}=&term.kind{
                    if func.const_fn_def().is_some_and(|(id,_)|c.tcx.item_name(id).as_str()=="len"){
                        for (&l,name) in &c.names{
                            if name=="p"{
                                emit(c.unique_reference(l,x).is_none(),format!("{l:?} reaches {x:?}"))
                            }
                        }
                    }
                }
            }
            "M19" if example.ends_with("branch_setup")=>{
                // The setup runs only inside one branch, so it cannot
                // explain the first switch in the function.
                if let TerminatorKind::Call{func,..}=&term.kind{
                    if func.const_fn_def().is_some_and(|(id,_)|c.tcx.item_name(id).as_str()=="into_iter"){
                        let first=c.mir.terminator_loc(START_BLOCK);
                        emit(!c.setup_dominates(x,first),format!("{x:?} before {first:?}"))
                    }
                }
            }
            "M26" if example.ends_with("guarded")=>{
                let edges:Vec<_>=c.mir.basic_blocks.predecessors()[b].iter()
                    .map(|&bb|c.mir.terminator_loc(bb)).filter(|&p|c.real_edge(p,b.start_location())).collect();
                if edges.len()>1{
                    emit(!c.single_entry(edges[0],b.start_location()),format!("parents {edges:?} of {b:?}"))
                }
            }
            "M27"|"M29" if example.ends_with("guarded")=>{
                if let TerminatorKind::SwitchInt{targets,..}=&term.kind{
                    let to=targets.otherwise().start_location();
                    let cut=Cut::OnEdge(x,to);
                    if id=="M27"{emit(!c.normal(cut),format!("switch leg {cut:?}"))}
                    else if let Some(q)=requests.iter().find(|r|matches!(r.question,Question::Entry(_))){
                        emit(!c.anchored(q,cut),format!("foreign switch leg {cut:?}"))
                    }
                }
            }
            "M30" if example.ends_with("guarded")=>{
                // A value written before this decision cannot be
                // identified as the unchanged function return.
                for (i,s) in c.mir[b].statements.iter().enumerate(){
                    if let StatementKind::Assign(pair)=&s.kind{
                        if pair.0.as_local().is_some_and(|l|c.names.get(&l).is_some_and(|n|n=="x")){
                            let p=Location{block:b,statement_index:i};
                            emit(!c.returns_intact(p),format!("intervening use after {p:?}"))
                        }
                    }
                }
            }
            "M31" if example.ends_with("branch_setup")=>{
                if let TerminatorKind::Call{func,..}=&term.kind{
                    if func.const_fn_def().is_some_and(|(id,_)|c.tcx.item_name(id).as_str()=="into_iter"){
                        for (&l,name) in &c.names{
                            if name=="source"{
                                for &p in c.uses.touches.get(&l).into_iter().flatten() {
                                    if c.uses.operands.get(&p).is_some_and(|ops|ops.iter().any(|(q,_)|q.as_ref().is_some_and(|v|v.local==l))){
                                        emit(c.direct_use(p,l),format!("caller source {l:?}, {p:?}"))
                                    }
                                }
                            }
                        }
                    }
                }
            }
            "M32" if example.ends_with("paths")=>{
                if let TerminatorKind::SwitchInt{targets,..}=&term.kind{
                    let a=targets.target_for_value(0).start_location();
                    let b=targets.target_for_value(1).start_location();
                    if a!=b{ emit(!c.precedes(a,b),format!("siblings {a:?} and {b:?}")) }
                }
            }
            "M33" if example.ends_with("mixed") && b==START_BLOCK=>{
                for (&p,loan) in c.bwf.borrow_set.location_map(){
                    if let TwoPhaseActivation::ActivatedAt(active)=loan.activation_location(){
                        if matches!(c.term(active),Some(TerminatorKind::Call{..})){
                            emit(!c.activation_in_product(p,loan.assigned_place()),format!("method call {p:?} -> {active:?}"))
                        }
                    }
                }
            }
            "M34" if example.ends_with("paths")=>{
                if let TerminatorKind::Call{func,..}=&term.kind{
                    emit(!c.invocation(x,func),format!("ordinary call {x:?}"))
                }
            }
            _=>()
        }
    }
}
