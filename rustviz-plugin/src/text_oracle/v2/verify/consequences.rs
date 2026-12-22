//! A transfer arrow does not say what happened to its source. Prove
//! consumption independently, including moves into compiler temporaries.
use super::*;
use crate::row_space::RowOf;
use rustc_middle::mir::visit::{NonMutatingUseContext, PlaceContext, Visitor};
use rustc_middle::ty::TypeVisitableExt;

#[derive(Default)]
struct Reads(BTreeSet<(Location, Local)>);
impl<'tcx> Visitor<'tcx> for Reads {
    fn visit_place(&mut self, p: &Place<'tcx>, cx: PlaceContext, at: Location) {
        if matches!(
            cx,
            PlaceContext::NonMutatingUse(NonMutatingUseContext::Move)
        ) {
            if let Some(l) = p.as_local() {
                self.0.insert((at, l));
            }
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A macro may move the input into an internal local and
    // immediately lend it to a call. Prove the original move and
    // both reaching definitions. The macro, never the inner helper,
    // is the source-level recipient of the owned value.
    fn expansion_input(&self, at: Location, source: &Named) -> Option<(Delivery, Vec<Location>)> {
        let site = self.expansion_site(at)?;
        let (slot, Rvalue::Use(Operand::Move(q))) = self.assignment(at)? else {
            return None;
        };
        if PlaceId::new(self.tcx, *q) != source.id
            || !self.mir.local_decls[slot.as_local()?]
                .source_info
                .span
                .from_expansion()
        {
            return None;
        }
        let mut found = None;
        for &borrow in self
            .reachable
            .range(at..)
            .take_while(|x| x.block == at.block)
        {
            let Some((ptr, Rvalue::Ref(r, BorrowKind::Shared, from))) = self.assignment(borrow)
            else {
                continue;
            };
            if from != slot
                || !matches!(r.kind(), ty::ReVar(_))
                || self.definitions.get(&from.local)?.as_slice() != [at]
                || self.exposed.contains(&from.local)
                || self.straight(at, borrow).is_none()
                || self.mir[at.block].statements[at.statement_index + 1..borrow.statement_index]
                    .iter()
                    .any(|s| {
                        !matches!(
                            s.kind,
                            StatementKind::FakeRead(_)
                                | StatementKind::StorageLive(_)
                                | StatementKind::Nop
                        )
                    })
                || self.expansion_site(borrow)?.expansion != site.expansion
            {
                continue;
            }
            let call = self.mir.terminator_loc(borrow.block);
            let Some(TerminatorKind::Call { args, .. }) = self.term(call) else {
                continue;
            };
            if self.expansion_site(call)?.expansion != site.expansion
                || self.prior(*ptr, call) != Some(borrow)
            {
                continue;
            }
            for (i, arg) in args
                .iter()
                .enumerate()
                .filter(|(_, a)| a.node.place() == Some(*ptr))
            {
                self.passing(&arg.node)?;
                if found.is_some() {
                    return None;
                }
                found = Some((
                    Delivery {
                        origin: ItemOrigin::Binding {
                            place: source.clone(),
                            mode: Pass::Move,
                        },
                        destination: Recipient::Argument {
                            slot: i,
                            callee: format!("{}!", site.mac),
                        },
                        read: at,
                        operand: Some(0),
                        mode: Pass::Move,
                        input: Some(source.id.clone()),
                        source_side: true,
                        receipt: false,
                        extracted: false,
                        components: vec![],
                        definitions: vec![],
                        parcel: None,
                        selector: None,
                        selection: vec![],
                        binding_read: None,
                        same_arm: false,
                        reborrow: None,
                        or_pattern: None,
                    },
                    vec![at, borrow, call],
                ));
            }
        }
        found
    }

    // An early return can end several slots in succession. Their
    // StorageLive can precede fallible evaluation of the initializer.
    // Stop at the current lifetime on every incoming real path. A
    // previous iteration or an imaginary guard edge cannot bind l.
    pub(super) fn was_bound(&self,l:Local,end:Location)->Option<bool>{
        let mut seen=BTreeSet::new();
        let mut work=vec![end];
        let mut bound=false;
        let mut empty=false;
        while let Some(at)=work.pop(){
            if !seen.insert(at){continue}
            if at==START_BLOCK.start_location(){
                if self.mir.args_iter().any(|x|x==l){bound=true}else{empty=true}
                continue
            }
            for &prev in self.prev.get(&at).into_iter().flatten(){
                if !self.real_edge(prev,at){continue}
                if matches!(self.mir[prev.block].statements.get(prev.statement_index).map(|s|&s.kind),
                    Some(StatementKind::StorageLive(q)) if *q==l){
                    empty=true;
                }else if self.assignment(prev).is_some_and(|(q,_)|q.as_local()==Some(l)) ||
                    matches!(self.term(prev),Some(TerminatorKind::Call{destination,target:Some(t),..})
                        if destination.as_local()==Some(l) && t.start_location()==at){
                    bound=true;
                }else if self.assignment(prev).is_some_and(|(q,_)|q.local==l && !q.is_indirect()) ||
                    self.term(prev).is_some_and(|t|matches!(t,TerminatorKind::InlineAsm{..}|TerminatorKind::Yield{..})){
                    return None
                }else{work.push(prev)}
            }
        }
        (bound!=empty).then_some(bound)
    }

    // Unlike locals, parameters need no StorageDead statement. A
    // returning frame ends their scope. This says nothing about whether
    // a borrowed value or returned reference outlives the frame.
    pub(super) fn argument_scopes(&self,w:&Unplaced,extra:&marks::Extra<'_>,out:&mut Vec<Proven>){
        let body=w.base.body.def_index();
        let span=self.mir.span;
        if span.is_dummy() || span.from_expansion(){return}
        let Some(&(line,_))=extra.rows.get(&self.tcx.row_of(span.shrink_to_hi()).0) else{return};
        let Some(&at)=self.reachable.iter().find(|&&x|matches!(self.term(x),Some(TerminatorKind::Return)) &&
            !self.mir[x.block].is_cleanup) else{return};
        for l in self.mir.args_iter(){
            if !self.names.contains_key(&l) || !self.mir.local_decls[l].is_user_variable(){continue}
            let Some(place)=self.parameter(l) else{continue};
            let Some(&node)=extra.exits.get(&(body,place.id.clone(),line)) else{continue};
            if out.iter().any(|p|p.node==node){continue}
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            out.push(Proven{execution:Default::default(),node,domain,order:(6,2,l.index()),
                fact:Fact::StorageEnd{parameter:true,initialized:Some(true),place},
                evidence:format!("argument {l:?}, normal Return at {at:?}, function end {span:?}"),
                route:vec![at],context:vec![Cut::At(at)],arm:None,cue:None,
                both:None,expansion:None,capture:None,departure:None,last_read:None,approach:None,contrast:None});
        }
    }

    pub(super) fn unstated_ends(&self,w:&Unplaced,extra:&mut marks::Extra<'_>,out:&mut Vec<Proven>){
        let mut shown=BTreeSet::new();
        for proof in out.iter(){
            let MarkWitness::Point(Cut::At(at))=proof.domain.witness else{continue};
            let id=match proof.fact(){
                Fact::StorageEnd{place,..}=>{shown.insert((place.id.local,at));continue},
                Fact::Drop{scope_resource:Some(_),place,..}|
                    Fact::NoPayload{place,variant:None,boxed:false,..}=>&place.id,
                _=>continue,
            };
            let Some(TerminatorKind::Drop{place,target,replace:false,..})=self.term(at) else{continue};
            if place.as_local()!=Some(id.local) || !id.projection.is_empty(){continue}
            let mut cursor=target.start_location();
            for _ in 0..self.next.len(){
                if self.uses.storage.contains(&(id.local,cursor)){
                    // A drop on one arrival does not cover another
                    // return that precedes the binding itself.
                    let mixed = self.retiring_sites(cursor, |l| extra.rows.get(&l).map(|q|q.0))
                        .is_some_and(|sites| sites.len()>1 && self.branch(cursor).is_none()
                            && self.was_bound(id.local,cursor).is_none()
                            && scope_exit::returns::partition(self.tcx,self.mir,id.local,&sites)
                                .is_some_and(|(_,bound)|!bound.is_empty()));
                    // A variant-specific empty payload notice makes no
                    // assertion about the lexical end. Keep the adjacent
                    // end of this same, already bound local.
                    let payload_only = matches!(proof.fact(),
                        Fact::NoPayload{known:Some(_),checked:true,variant:None,boxed:false,subject,..}
                            if subject==id) && cursor==target.start_location()
                        && self.was_bound(id.local,cursor)==Some(true);
                    if !mixed && !payload_only {shown.insert((id.local,cursor));}
                    break
                }
                if self.uses.touches.get(&id.local).is_some_and(|s|s.contains(&cursor)){break}
                let Some([next])=self.next.get(&cursor).map(Vec::as_slice) else{break};
                cursor=*next;
            }
        }
        for &(l,at) in &self.uses.storage{
            if !self.reachable.contains(&at) || self.mir[at.block].is_cleanup || shown.contains(&(l,at)){continue}
            let decl=&self.mir.local_decls[l];
            if !decl.is_user_variable() || decl.is_ref_for_guard() || decl.source_info.span.from_expansion(){continue}
            if !self.mir.var_debug_info.iter().any(|d|!d.source_info.span.from_expansion() &&
                matches!(d.value,VarDebugInfoContents::Place(q) if q.as_local()==Some(l))){continue}
            let Some(place)=self.named(Place::from(l)) else{continue};
            // Keep per-exit proofs, but use one lexical scope dot
            // for multiple StorageDead instructions attributed to the
            // identical closing brace. The early return is a separate
            // path through that scope, not another resource operation.
            let span=self.mir.source_info(at).span;
            let same_scope=out.iter().any(|p|matches!(&p.fact,Fact::StorageEnd{place:q,initialized:Some(true),..} if q.id==place.id)
                && matches!(p.domain.witness,MarkWitness::Point(Cut::At(other)) if
                    self.mir.source_info(other).span.source_equal(span)));
            let Some(row)=self.retiring_row(l,at) else{continue};
            // ForLoop source_callsite covers the whole loop. The MIR
            // statement itself has the exact closing brace as its span.
            let row=if (same_scope && !span.from_expansion() ||
                span.is_desugaring(rustc_span::DesugaringKind::ForLoop)) && !span.is_dummy() &&
                self.tcx.sess.source_map().span_to_snippet(span).is_ok_and(|s|s=="}") &&
                self.was_bound(l,at)==Some(true){self.tcx.row_of(span).0}else{row};
            let Some(node)=extra.reserve(w.base.body.def_index(),at,row,"dot","scope_end",place.name.clone()) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            let arm=self.branch(at);
            out.push(Proven{execution:Default::default(),node,domain,order:(5,2,l.index()),
                fact:Fact::StorageEnd{parameter:false,initialized:self.was_bound(l,at),place},evidence:format!("StorageDead({l:?}) at {at:?}"),
                route:vec![at],context:vec![Cut::At(at)],arm,cue:arm.and_then(|(x,y)|self.cue(x,y)),
                both:None,approach:None,contrast:None,departure:None,expansion:None,capture:None,last_read:None});
        }
    }

    pub(super) fn consequences(
        &self,
        w: &Unplaced,
        md: &MoveData<'tcx>,
        extra: &mut marks::Extra<'_>,
        out: &mut Vec<Proven>,
    ) {
        let mut reads = Reads::default();
        reads.visit_body(self.mir);
        for (at, local) in reads.0 {
            if !self.reachable.contains(&at) || self.mir[at.block].is_cleanup {
                continue;
            }
            let decl = &self.mir.local_decls[local];
            let ty = self.tcx.erase_and_anonymize_regions(decl.ty);
            let typing = self.mir.typing_env(self.tcx);
            if !decl.is_user_variable()
                || decl.source_info.span.from_expansion()
                || self.tcx.type_is_copy_modulo_regions(typing, ty)
            {
                continue;
            }
            if !self.mir.var_debug_info.iter().any(|dbg|!dbg.source_info.span.from_expansion() &&
                matches!(dbg.value,VarDebugInfoContents::Place(p) if p.as_local()==Some(local))) { continue }
            let Some(source) = self.named(Place::from(local)) else {
                continue;
            };
            let Some(&m) = md.loc_map[at]
                .iter()
                .find(|&&i| md.move_paths[md.moves[i].path].place.as_local() == Some(local))
            else {
                continue;
            };
            let span = self.mir.source_info(at).span;
            if span.is_dummy() {
                continue;
            }
            let row = self.tcx.row_of(span.source_callsite()).0;
            let Some(node) = extra.reserve(
                w.base.body.def_index(),
                at,
                row,
                "dot",
                "consumed",
                source.name.clone(),
            ) else {
                continue;
            };
            let dest = self.assignment(at).and_then(|(dst, r)| {
                matches!(r,Rvalue::Use(Operand::Move(p)) if p.as_local()==Some(local))
                    .then_some(dst)
            });
            let replaced = dest.is_some_and(|d| d.as_local() == Some(local));
            let recipient = dest
                .filter(|p| p.local != local)
                .and_then(|p| self.named(*p));
            let macro_name = self.expansion_site(at).map(|m| m.mac);
            let (expansion_input, route) = macro_name
                .as_ref()
                .and_then(|_| self.expansion_input(at, &source))
                .map_or_else(|| (None, vec![at]), |(d, r)| (Some(Box::new(d)), r));
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            domain.witness = MarkWitness::Point(Cut::At(at));
            let arm = self.branch(at);
            out.push(Proven {
                execution:Default::default(),
                node,
                domain,
                arm,
                cue: arm.and_then(|(a, b)| self.cue(a, b)),
                fact: Fact::Consumed {
                    source,
                    recipient,
                    resource: ty.needs_drop(self.tcx, typing) && !ty.has_param(),
                    mutable: decl.mutability.is_mut(),
                    replaced,
                    macro_name,
                    expansion_input,
                },
                order: (0, 1, 1),
                route,
                context: vec![Cut::At(at)],
                evidence: {
                    // The MIR Debug form includes a session-specific crate
                    // hash. A closure's type display can include the path
                    // to lib.rs or main.rs. Identify it by owner instead.
                    let kind = match ty.kind() {
                        ty::Closure(id, args) => {
                            let closure = args.as_closure();
                            format!("closure {} {:?} {} captures {}",
                                self.tcx.def_path_str(*id), closure.kind(),
                                Ty::new_fn_ptr(self.tcx, closure.sig()),
                                closure.tupled_upvars_ty())
                        }
                        _ => format!("{ty:?}"),
                    };
                    format!("{m:?} at {at:?}: non-Copy move of {local:?}, {kind}")
                },
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                last_read: None,
                approach: None,
                contrast: None,
            });
        }
    }
}


// At a folded dot an operand may consume the old value and the
// destination may restore the binding. Sort only a proved linear
// stretch from this exact MoveOut through the first restoring store.
impl Compiler<'_, '_>{
    pub(super) fn order_replacements(&self,out:&mut [Proven]){

        use crate::row_space::RowOf;
        for i in 0..out.len(){
            let p=&out[i];
            let Fact::Consumed{source,replaced:false,..}=&p.fact else{continue};
            let MarkWitness::Point(Cut::At(first))=p.domain.witness else{continue};
            let row=self.tcx.row_of(self.mir.source_info(first).span.source_callsite());
            let Some((last,n))=out.iter().find_map(|r|{
                let Fact::Store{dest,..}=&r.fact else{return None};
                if r.arm!=p.arm || r.cue!=p.cue || dest.id!=source.id{return None}
                let MarkWitness::Point(Cut::At(end))=r.domain.witness else{return None};
                let (lhs,_)=self.assignment(end)?;
                if PlaceId::new(self.tcx,*lhs)!=source.id || first==end ||
                    self.tcx.row_of(self.mir.source_info(end).span.source_callsite())!=row{return None}
                let d=self.run(first,end)?;
                if self.definitions.get(&source.id.local).into_iter().flatten().any(|&x|x!=end &&
                    x!=first && self.run(first,x).is_some() && self.run(x,end).is_some()){return None}
                Some((end,d))
            })else{continue};
            for (j,q) in out.iter_mut().enumerate(){
                let at=match q.domain.witness{
                    MarkWitness::Point(cut)=>cut.at(),
                    MarkWitness::Edge(x,_)=>x,
                    _=>continue,
                };
                if let Some(d)=self.run(first,at).filter(|&d|d<=n){
                    q.execution.chain.push((first,last,2*d+usize::from(i!=j)));
                }
            }
        }
    }
}

// Only after ordinary and added dots have been allocated can we
// know that both statements are in the same tooltip.
pub(in super::super) fn order_dots(out:&mut [Proven]){
    let mut family=BTreeMap::new();
    for (i,p) in out.iter().enumerate(){
        for &(first,last,rank) in &p.execution.chain{
            family.entry((p.domain.body.def_index(),p.node,first,last)).or_insert_with(Vec::new).push((i,rank));
        }
    }
    for ((_,_,first,last),steps) in family{
        let Some(source)=steps.iter().find_map(|&(i,d)|match &out[i].fact{
            Fact::Consumed{source,..} if d==0=>Some(&source.id),_=>None
        })else{continue};
        if !steps.iter().any(|&(i,_)|matches!(&out[i].fact,Fact::Store{dest,..} if &dest.id==source) &&
            out[i].domain.witness==MarkWitness::Point(Cut::At(last))){continue}
        for (i,rank) in steps{
            out[i].execution.assignment_order=Some(rank);
            out[i].evidence.push_str(&format!("; in assignment {first:?} .. {last:?}, position {rank}"));
        }
    }
    if out.iter().any(|p|p.execution.assignment_order.is_some()){
        // Only permute occurrences sharing the very same physical mark.
        let mut groups=BTreeMap::new();
        for (i,p) in out.iter().enumerate(){
            if p.execution.assignment_order.is_some(){
                groups.entry((p.node,p.domain.body.def_index())).or_insert_with(Vec::new).push(i)
            }
        }
        for positions in groups.values(){
            let target=positions[0];
            // Stable insertion before the restoring store. A later
            // drop of that value must stay after the store.
            for &end in positions{
                let mut first=end;
                let order=out[end].execution.assignment_order;
                while first>target && out[first-1].execution.assignment_order.is_none_or(|rank|Some(rank)>order) &&
                    (out[first-1].node==out[end].node || out[first-1].execution.assignment_order.is_none()){
                    first-=1;
                }
                out[first..=end].rotate_right(1);
            }
        }
    }
}


// Relate a permission *before* a statement to that statement's
// transfer. Walk from every certified insertion cut to the first
// use, stopping at any choice or storage change. An identical source
// name elsewhere or a move on only one leg cannot satisfy the test.
impl Compiler<'_, '_> {
    pub(super) fn next_moves(&self,proofs:&mut [Proven], rows:&marks::Rows,
        nodes:&[roxmltree::Node<'_, '_>]){
        use crate::row_space::RowOf;
        let mut transfers=BTreeMap::new();
        for p in proofs.iter(){
            if let Fact::Move{source,to:Destination::Call{callee,argument,at:slot,
                explicit_drop:false,for_loop:false},..}=&p.fact {
                let MarkWitness::Point(Cut::At(start))=p.domain.witness else{continue};
                let Some(&at)=p.route().last() else{continue};
                if !source.id.projection.is_empty() || format!("{at:?}")!=*slot ||
                    callee.split_whitespace().count()!=1 || matches!(callee.as_str(),"deref"|"deref_mut") {continue}
                let Some(TerminatorKind::Call{args,func,..})=self.term(at) else{continue};
                if self.callee(at,func).as_ref()!=Some(callee){continue}
                let Some(Operand::Move(actual))=argument.checked_sub(1).and_then(|i|args.get(i)).map(|a|&a.node) else{continue};
                // Confirm the precise argument and the first consumer
                // of any intermediate slot. No product construction,
                // selected branch or assignment to a name intervenes.
                if start==at {
                    if actual.as_local()!=Some(source.id.local){continue}
                }else{
                    let Some((tmp,Rvalue::Use(Operand::Move(from))))=self.assignment(start) else{continue};
                    if from.as_local()!=Some(source.id.local)||tmp!=actual||self.consumer(start,*tmp)!=Some(at){continue}
                }
                let span=self.mir.source_info(start).span;
                if span.is_dummy() || span.from_expansion(){continue}
                let Some(&(line,_))=rows.get(&self.tcx.row_of(span).0) else{continue};
                let name=if p.execution.addition {"+".to_owned()}else{callee.clone()};
                transfers.insert((source.id.local,start),(line,None,Some((name,format!("{at:?}"))),format!("{start:?}")));
                continue
            }
            let Fact::Consumed{source,recipient:Some(dst),replaced:false,macro_name:None,..}=&p.fact else{continue};
            let MarkWitness::Point(Cut::At(at))=p.domain.witness else{continue};
            if !dst.id.projection.is_empty() || !source.id.projection.is_empty() ||
                self.shadowed.contains(&dst.id.local) || !self.names.contains_key(&dst.id.local){continue}
            let Some((target,Rvalue::Use(Operand::Move(from))))=self.assignment(at) else{continue};
            if from.as_local()!=Some(source.id.local) || target.as_local()!=Some(dst.id.local){continue}
            let span=self.mir.source_info(at).span;
            if span.is_dummy() || span.from_expansion(){continue}
            let Some(&(line,_))=rows.get(&self.tcx.row_of(span).0) else{continue};
            transfers.insert((source.id.local,at),(line,Some(dst.clone()),None,format!("{at:?}")));
        }
        for p in proofs {
            let Fact::Access{place,owned_type:Some(_),gap:Some(free),copy:false,..}=&p.fact else{continue};
            let l=place.id.local;
            if free.movable || !place.id.projection.is_empty() || self.shadowed.contains(&l) || free.cuts.is_empty(){continue}
            let Some(hi)=nodes.get(p.node).and_then(|n|n.attribute("data-rv-line-end")).and_then(|n|n.parse::<usize>().ok()) else{continue};
            let Some(touches)=self.uses.touches.get(&l) else{continue};
            let mut answer=None;
            if free.cuts.iter().all(|&(bb,index)|{
                let mut q=Location{block:BasicBlock::from_usize(bb),statement_index:index};
                let mut seen=BTreeSet::new();
                while !touches.contains(&q){
                    if self.uses.storage.contains(&(l,q)) || !seen.insert(q){return false}
                    // Every cut must reach this move on the same
                    // straight normal continuation. Stop at a branch,
                    // at a non-returning call, or at another use.
                    q=match self.term(q){
                        None=>q.successor_within_block(),
                        Some(TerminatorKind::Call{target:Some(bb),destination,..}) if destination.local!=l=>bb.start_location(),
                        Some(TerminatorKind::Goto{target})=>target.start_location(),
                        _=>return false,
                    };
                }
                let Some(m)=transfers.get(&(l,q)) else{return false};
                m.0==hi && answer.replace(m).is_none_or(|old|old==m)
            }){
                if let Some((line,dst,call,at))=answer{
                    p.execution.next_move=dst.clone().map(|d|(*line,d,at.clone()));
                    p.execution.next_call=call.clone().map(|(name,end)|(*line,name,at.clone(),end));
                }
            }
        }
    }
}

// SwitchInt reads are not operator operands. In particular a literal
// pattern following a guard still inspects its scrutinee on that edge.
impl Compiler<'_, '_> {
    pub(super) fn test_reads(&self, w:&Unplaced, extra:&mut marks::Extra<'_>, out:&mut Vec<Proven>) {
        for (bb,block) in self.mir.basic_blocks.iter_enumerated() {
            let TerminatorKind::SwitchInt{discr:Operand::Copy(place),..}=block.terminator().kind else{continue};
            let at=self.mir.terminator_loc(bb);
            let span=self.mir.source_info(at).span;
            let Some(source)=self.named(place) else{continue};
            if !self.reachable.contains(&at) || block.is_cleanup || span.is_dummy() ||
                self.mir.local_decls[place.local].source_info.span.from_expansion() ||
                !matches!(place.ty(self.mir,self.tcx).ty.kind(),ty::Bool|ty::Int(_)|ty::Uint(_)|ty::Char) ||
                out.iter().any(|p|matches!(&p.fact,Fact::Copy{source:q,..} if q==&source)
                    && p.domain.witness==MarkWitness::Point(Cut::At(at))) {continue}
            let row=self.tcx.row_of(span.source_callsite()).0;
            let Some(node)=extra.reserve(w.base.body.def_index(),at,row,"dot","test_read",source.name.clone()) else{continue};
            let mut domain=w.base.clone();
            domain.mark=MarkRef::Operand(at);
            domain.witness=MarkWitness::Point(Cut::At(at));
            let arm=self.branch(at);
            out.push(Proven{
                execution:Default::default(), node, domain, order:(1,0,0), fact:Fact::TestRead{source},
                route:vec![at], evidence:format!("{at:?} {:?}",block.terminator().kind),
                context:vec![Cut::At(at)], arm, cue:arm.and_then(|(x,y)|self.cue(x,y)),
                both:None, expansion:None, capture:None, departure:None, last_read:None,
                approach:None, contrast:None,
            });
        }
    }
}
