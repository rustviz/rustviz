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
    // StorageDead spans often point at declarations or the outer
    // brace. Prefer the value that is actually returned on this leg.
    fn retiring_row(&self,at:Location)->Option<usize>{
        let span=self.mir.source_info(at).span;
        if span.is_dummy(){return None}
        let mut row=self.tcx.row_of(span.source_callsite()).0;
        let mut x=at;
        while x.statement_index!=0{
            x.statement_index-=1;
            let stmt=&self.mir[x.block].statements[x.statement_index];
            match &stmt.kind{
                StatementKind::StorageDead(_)|StatementKind::Nop=>continue,
                StatementKind::Assign(a) if a.0.as_local()==Some(RETURN_PLACE) &&
                    !stmt.source_info.span.is_dummy()=>{
                    let returned=self.tcx.row_of(stmt.source_info.span.source_callsite()).0;
                    if returned!=row && self.branch(at).is_some(){row=returned}
                }
                _=>{}
            }
            break
        }
        Some(row)
    }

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
                if self.uses.storage.contains(&(id.local,cursor)){shown.insert((id.local,cursor));break}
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
            let Some(row)=self.retiring_row(at) else{continue};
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
                evidence: format!("{m:?} at {at:?}: non-Copy move of {local:?}, {ty:?}"),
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
