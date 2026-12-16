//! Compiler-derived marks for events that have not been stated on a
//! binding, result arrow or call icon. An unproved request never reserves
//! display space. Source coordinates are for layout only.
use super::*;
use crate::row_space::RowOf;

impl Compiler<'_, '_> {
    pub(super) fn wildcard(&self, l: Local) -> bool {
        use rustc_hir::{def::DefKind, PatKind};
        let def = self.mir.source.def_id();
        matches!(self.tcx.def_kind(def), DefKind::Fn | DefKind::AssocFn)
            && self.mir.spread_arg.is_none()
            && self.mir.args_iter().any(|x| x == l)
            && self
                .tcx
                .hir_maybe_body_owned_by(def.expect_local())
                .is_some_and(|h| {
                    h.params.len() == self.mir.arg_count
                        && matches!(h.params[l.index() - 1].pat.kind, PatKind::Wild)
                })
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A call can return the receiver of a later Deref. Identify the
    // exact consumed place before selecting an associated column.
    pub(super) fn computed_receiver(&self,q:Place<'tcx>,before:Location)->Option<(Named,DerefInput)> {
        let [call]=self.definitions.get(&q.local)?.as_slice() else{return None};
        let TerminatorKind::Call{func,args,destination,target:Some(next),..}=self.term(*call)? else{return None};
        if destination.as_local()!=Some(q.local) || self.mir.local_decls[q.local].is_user_variable(){return None}
        self.straight(next.start_location(),before)?;
        if self.prev.get(&next.start_location())?.as_slice()!=[*call]{return None}
        let callee=self.callee(*call,func)?;
        let tr=func.const_fn_def().and_then(|(id,_)|self.tcx.trait_of_assoc(id));
        let lang=self.tcx.lang_items();
        let index=tr.is_some() && [lang.index_trait(),lang.index_mut_trait()].contains(&tr);
        let (name,through)=if index {
            if q.projection[..]!=[ProjectionElem::Deref] || args.len()!=2{return None}
            let ptr=args[0].node.place()?;
            let [issue]=self.definitions.get(&ptr.as_local()?)?.as_slice() else{return None};
            let (l,Rvalue::Ref(_,_,p))=self.assignment(*issue)? else{return None};
            if *l!=ptr || self.consumer(*issue,ptr)!=Some(*call){return None}
            let base=self.named(*p)?;
            (format!("the indexed element of {}",base.name.trim_start_matches('*')),Some(base))
        }else{
            q.as_local()?;
            let guard=self.guard_route(&PlaceId::local(q.local),before).map(|(_,_,g)|g.input);
            (format!("the result of {callee}"),guard)
        };
        Some((Named{name,id:PlaceId::new(self.tcx,q),ty:self.category(q.ty(self.mir,self.tcx).ty),components:vec![]},
            DerefInput{callee,through,producer:format!("{call:?}")}))
    }

    pub(super) fn missing(
        &mut self,
        w: &Unplaced,
        extra: &mut marks::Extra<'_>,
        state: &mut state::State<'_, 'tcx>,
        out: &mut Vec<Proven>,
    ) -> usize {
        // This prefix already has path proofs. Replacing two old
        // requests for one drop must not shift the first new fact
        // past the path qualification pass.
        let mut first_new=out.len();
        let body = w.base.body.def_index();
        if body != self.mir.source.def_id().index.as_u32() {
            return first_new;
        }
        self.propose(w, extra, state, out);
        self.extra_activations(w, extra, out);
        let entry = START_BLOCK.start_location();
        for p in &w.params {
            if !p.projection.is_empty()
                || !self.mir.args_iter().any(|l| l == p.local)
                || out
                    .iter()
                    .any(|x| matches!(&x.fact,Fact::Parameter{dest,part:None,..} if dest.id==*p))
            {
                continue;
            }
            let wild = self.wildcard(p.local);
            let dest = if wild {
                Named {
                    id: p.clone(),
                    components: vec![],
                    name: format!("parameter {}", p.local.index()),
                    ty: self.category(self.mir.local_decls[p.local].ty),
                }
            } else {
                let Some(d) = self.parameter(p.local) else {
                    continue;
                };
                d
            };
            let Some(node) =
                extra.reserve(body, entry, w.entry, "dot", "parameter", dest.name.clone())
            else {
                continue;
            };
            let mut domain = w.base.clone();
            domain.witness = MarkWitness::Point(Cut::Before(entry));
            let fact = Fact::Parameter {
                dest,
                part: None,
                wild,
            };
            let evidence = format!(
                "ABI argument {:?}: {:?}, wildcard={wild}",
                p.local, self.mir.local_decls[p.local].ty
            );
            out.push(Proven {
                node,
                domain,
                context: vec![Cut::Before(entry)],
                route: vec![],
                arm: None,
                cue: None,
                fact,
                evidence,
                order: (0, 0, p.local.index()),
                both: None,
                expansion: None,
                capture: None,
                departure: None,
                last_read: None,
                approach: None,
                contrast: None,
            });
        }
        self.portions(w, extra, out);
        let spoken = Self::result_calls(out);
        for (&at, uses) in &w.uses {
            if spoken.contains(&at) && uses.len() < 2 {
                continue;
            }
            if !self.reachable.contains(&at) {
                continue;
            }
            let Some(TerminatorKind::Call {
                func, args,
                destination,
                target: Some(target),
                ..
            }) = self.term(at)
            else {
                continue;
            };
            let normal = target.start_location();
            let span = self.mir.source_info(at).span;
            if span.is_dummy() || !self.real_edge(at, normal) {
                continue;
            }
            let Some(callee) = self.result_name(at, func) else {
                continue;
            };
            let mut receipts = vec![];
            let mut present = out
                .iter()
                .filter(|p| {
                    p.domain.witness == MarkWitness::Edge(at, normal)
                        && matches!(p.fact, Fact::Relay { .. } | Fact::Result { .. })
                })
                .filter_map(|p| p.delivery())
                .collect::<BTreeSet<_>>();
            for goal in uses {
                let Some(consumer) = goal.consumer else {
                    continue;
                };
                if present.contains(&consumer) {
                    continue;
                }
                if let Some(proof) = self.result_operand(at, *destination, &callee, goal) {
                    present.insert(consumer);
                    receipts.push(proof);
                }
            }
            if receipts.is_empty() {
                if spoken.contains(&at) {
                    continue;
                }
                let Some(proof) = uses
                    .iter()
                    .find_map(|g| self.receipt(at, *destination, &callee, g))
                    .or_else(|| {
                        // A projected use may still have an independently
                        // provable normal return. Do not infer delivery to
                        // that use from the type of the return value.
                        let autoref=func.const_fn_def().and_then(|(id,_)|self.tcx.trait_of_assoc(id)).is_some_and(|id|
                            self.tcx.is_lang_item(id,rustc_hir::LangItem::DerefMut)
                            || self.tcx.is_lang_item(id,rustc_hir::LangItem::Deref))
                            && destination.ty(self.mir,self.tcx).ty.is_ref();
                        if !(w.calls.contains(&at)||autoref) {
                            return None;
                        }
                        let mut route = vec![at];
                        let (dest, via) = if let Some(d) = self.receiving_place(*destination) {
                            (d, ResultPath::Whole)
                        } else {
                            // A write into this compiler temporary is local
                            // to this normal edge. It makes no claim about
                            // the contents at any later join.
                            let l = destination.as_local()?;
                            if l.index() <= self.mir.arg_count
                                || self.mir.local_decls[l].is_user_variable()
                                || self.raw.mir.names.contains_key(&l.as_u32())
                                || !self.definitions.get(&l)?.contains(&at)
                                || !self.only_return(at, normal)
                            {
                                return None;
                            }
                            let d = Named {
                                id: PlaceId::local(l),
                                name: "a temporary".into(),
                                components: vec![],
                                ty: self.category(destination.ty(self.mir, self.tcx).ty),
                            };
                            let via = if autoref {
                                let [arg] = args.as_ref() else { return None };
                                let value = arg.node.place()?;
                                let origin = self.prior(value,at).and_then(|step|{
                                    let (lhs,Rvalue::Ref(_,_,p))=self.assignment(step)? else{return None};
                                    if *lhs!=value || self.consumer(step,value)!=Some(at){return None}
                                    let mut source=*p;
                                    let mut prev=step;
                                    let mut path=vec![step];
                                    // Autoderef may first reborrow a reference
                                    // to the receiver (possibly a &&T). Cancel
                                    // only compiler scratch &/* pairs with
                                    // one reaching definition on this path.
                                    loop{
                                        if let Some(name)=self.named(source){
                                            return Some((name,path,None))
                                        }
                                        if let Some((name,producer))=self.computed_receiver(source,prev){
                                            return Some((name,path,Some(producer)))
                                        }
                                        let [ProjectionElem::Deref,tail @ ..]=&source.projection[..] else{return None};
                                        if self.mir.local_decls[source.local].is_user_variable(){return None}
                                        let [earlier]=self.definitions.get(&source.local)?.as_slice() else{return None};
                                        if path.contains(earlier) || self.straight(*earlier,prev).is_none(){return None}
                                        let (l,Rvalue::Ref(_,_,q))=self.assignment(*earlier)? else{return None};
                                        if l.as_local()!=Some(source.local){return None}
                                        source=q.project_deeper(tail,self.tcx);
                                        path.push(*earlier);
                                        prev=*earlier;
                                    }
                                });
                                if let Some((_,path,_))=&origin{route.splice(0..0,path.iter().rev().copied());}
                                ResultPath::Deref{
                                    target:self.deref_target(func,*destination),
                                    produced:origin.as_ref().and_then(|(_,_,q)|q.clone()),
                                    borrow:origin.as_ref().map(|(_,p,_)|format!("{:?}",p[0])),
                                    receiver:origin.map(|(r,_,_)|r),
                                }
                            }else{ResultPath::Scratch};
                            (d, via)
                        };
                        (dest.id == PlaceId::new(self.tcx, *destination)).then(|| {
                            (
                                Fact::Result {
                                    dest,
                                    callee: callee.clone(),
                                    via,
                                },
                                route,
                            )
                        })
                    })
                else {
                    continue;
                };
                receipts.push(proof)
            }
            let row = self.tcx.row_of(span.source_callsite()).0;
            let Some(node) = extra.reserve(body, at, row, "fn", "result", callee.clone()) else {
                continue;
            };
            for (fact, route) in receipts {
                let mut domain = w.base.clone();
                domain.mark = MarkRef::Operand(at);
                domain.witness = MarkWitness::Edge(at, normal);
                let arm = self.branch(at);
                let evidence = route
                    .iter()
                    .map(|&x| format!("{x:?} {}", self.raw.mir.steps[&loc(x)].stmt))
                    .collect::<Vec<_>>()
                    .join(" → ");
                out.push(Proven {
                    node,
                    domain,
                    fact,
                    evidence,
                    order: (0, 0, 0),
                    arm,
                    cue: arm.and_then(|(x, y)| self.cue(x, y)),
                    route,
                    context: vec![Cut::At(at), Cut::OnEdge(at, normal)],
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
        let mut runtime = None;
        let mut drops = w.drops.clone();
        for &at in &self.reachable {
            let Some(TerminatorKind::Drop{place,replace:true,..}) = self.term(at) else { continue };
            if self.environment(*place).is_none() { continue }
            let id=PlaceId::new(self.tcx,*place);
            if !drops.iter().any(|(p,t,..)|p==&id && at==*t) {
                let row=self.tcx.row_of(self.mir.source_info(at).span.source_callsite()).0;
                drops.push((id,at,None,false,row,None));
            }
        }
        for (p, at, exit, temp, row, leg) in &drops {
            let at = *at;
            let unwind = self.mir[at.block].is_cleanup;
            let selected = leg.filter(|_| !unwind);
            let mut known=if !unwind && !*temp && exit.is_none() && leg.is_none() && w.detached.is_none() &&
                matches!(self.term(at),Some(TerminatorKind::Drop{place,replace:false,..}) if
                    place.ty(self.mir,self.tcx).ty.ty_adt_def().is_some_and(|d|d.is_enum())){
                runtime.get_or_insert_with(||runtime::Replay::new(self)).as_ref().and_then(|rt|rt.fixed_variant(self,at,p))
            }else{None};
            if known.is_some(){
                let mut replaced=false;
                let mut kept=0;
                out.retain_mut(|x|{
                    let in_prefix=kept<first_new;kept+=1;
                    if !matches!(&x.fact,Fact::Drop{place,exit:None,leg:None,..} if
                        place.id==*p && x.domain.witness==MarkWitness::Point(Cut::At(at))){return true}
                    let Some((fact,evidence))=known.take() else{
                        if in_prefix {first_new-=1;}
                        kept-=1;
                        return false
                    };
                    x.fact=fact;x.evidence=evidence;replaced=true;true
                });
                if replaced{continue}
            }
            if out.iter().any(|x|matches!(&x.fact,Fact::Drop{place,exit:e,leg:b,..} if place.id==*p &&
                    *e==exit.map(loc)&&*b==selected.map(loc) && x.domain.witness==MarkWitness::Point(Cut::At(at)))) {continue}
            let Some(route) = self.destruction_route(*exit, *leg, at) else {
                continue;
            };
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            domain.witness = MarkWitness::Point(Cut::At(at));
            let Some((mut fact, mut evidence)) = (if known.is_some(){None}else{state
                .destruction(self, p, at, *temp, *exit, &domain.witness)
                .or_else(|| {
                    if !w.retained.contains(&(at, p.clone())) &&
                        !matches!(self.term(at),Some(TerminatorKind::Drop{place,replace:true,..}) if
                            self.environment(*place).is_some() && PlaceId::new(self.tcx,*place)==*p) {
                        return None;
                    }
                    runtime
                        .get_or_insert_with(|| runtime::Replay::new(self))
                        .as_ref()?
                        .drop_at(self, at, p, *temp, *exit)
                })})
            else {
                // A static use without a runtime destructor needs a
                // separate certificate for both views of this exact slot.
                if unwind || exit.is_some() || leg.is_some() || w.detached.is_some() {
                    continue;
                }
                runtime.get_or_insert_with(|| runtime::Replay::new(self));
                let Some((fact, evidence)) = known.or_else(||runtime
                    .as_ref()
                    .and_then(Option::as_ref)
                    .and_then(|rt| if *temp{None}else{rt.skipped_payload(self, at, p)}
                        .or_else(||rt.checked_use(self,at,p,*temp))))
                else {
                    continue;
                };
                let (Fact::NoPayload {place,..} | Fact::CheckedUse{place,..}) = &fact else {
                    continue;
                };
                let Some(node) =
                    extra.reserve(body, at, *row, "dot", "cleanup", place.name.clone())
                else {
                    continue;
                };
                let arm = self.branch(at);
                out.push(Proven {
                    node,
                    domain,
                    fact,
                    evidence,
                    order: (route.len(), 2, 1),
                    arm,
                    cue: arm.and_then(|(a, b)| self.cue(a, b)),
                    route,
                    context: vec![Cut::At(at)],
                    both: None,
                    expansion: None,
                    capture: None,
                    departure: None,
                    last_read: None,
                    approach: None,
                    contrast: None,
                });
                continue;
            };
            if let Some(visible) = &w.detached {
                self.detached_drop(w, visible, extra, at, *row, fact, evidence, out);
                continue;
            }
            let Fact::Drop { place, leg: b, .. } = &mut fact else {
                continue;
            };
            *b = selected.map(loc);
            if exit.is_some() {
                evidence.push_str(&format!("; selected cleanup path {route:?}"));
            }
            let (role, label) = if *temp {
                ("temporary_drop", "(temporary)".to_owned())
            } else {
                ("drop", place.name.clone())
            };
            let Some(node) = extra.reserve(body, at, *row, "dot", role, label) else {
                continue;
            };
            let arm = exit
                .zip(selected)
                .filter(|(x, _)| matches!(self.term(*x), Some(TerminatorKind::SwitchInt { .. })))
                .or_else(|| self.branch(at))
                .or_else(|| exit.and_then(|x| self.branch(x)));
            let mut context = vec![Cut::At(at)];
            if let Some(x) = exit {
                context.push(leg.map_or(Cut::Before(*x), |b| Cut::OnEdge(*x, b)));
            }
            out.push(Proven {
                node,
                domain,
                fact,
                evidence,
                order: (route.len(), 2, 0),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                route,
                context,
                both: None,
                expansion: None,
                capture: None,
                departure: *exit,
                last_read: None,
                approach: None,
                contrast: None,
            });
        }
        first_new
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A reservation and a loan end do not delimit the *active*
    // interval. In particular, a method can hand back a reference.
    // Cover activations that have no coincident return boundary.
    fn extra_activations(&self, w: &Unplaced, extra: &mut marks::Extra<'_>, out: &mut Vec<Proven>) {
        let mut reservations = BTreeMap::new();
        let mut active = BTreeSet::new();
        for p in out.iter() {
            if p.capture.is_some() {
                continue;
            }
            match &p.fact {
                Fact::Reserve { loan, .. } => {
                    if let Some(k) = loan.index {
                        reservations.insert(k, loan.clone());
                    }
                }
                Fact::Activate { loan, .. } => {
                    active.extend(loan.index);
                    if let Some(both) = &p.both {
                        active.extend(both.second.index)
                    }
                }
                _ => (),
            }
        }
        for (k, loan) in reservations {
            if active.contains(&k) || loan.kind != LoanKind::Mutable {
                continue;
            }
            let Some((&issue, bd)) = self.bwf.borrow_set.location_map().get_index(k) else {
                continue;
            };
            let TwoPhaseActivation::ActivatedAt(at) = bd.activation_location() else {
                continue;
            };
            if !self.reachable.contains(&at)
                || !self.continuous(k, at)
                || loan.issue != format!("{issue:?}")
                || bd.region().as_u32() != loan.region
                || loan.source.id != PlaceId::new(self.tcx, bd.borrowed_place())
            {
                continue;
            }
            let slot = bd.assigned_place();
            let site = if let Some(TerminatorKind::Call { args, .. }) = self.term(at) {
                if !args.iter().any(|o| o.node.place() == Some(slot)) {
                    continue;
                }
                if bd.borrowed_place().as_local().is_some()
                    && loan.needs_mut.is_some()
                    && loan.source.ty == Category::Value
                {
                    ActivationSite::Direct
                } else {
                    ActivationSite::Call
                }
            } else {
                match self.assignment(at) {
                    Some((_, Rvalue::Aggregate(_, ops)))
                        if ops.iter().any(|op| op.place() == Some(slot)) =>
                    {
                        ActivationSite::Aggregate
                    }
                    Some((_, Rvalue::Cast(CastKind::PointerCoercion(..), op, target)))
                        if op.place() == Some(slot)
                            && matches!(target.kind(),ty::Ref(_,t,m) if m.is_mut() && t.is_slice())
                            && matches!(slot.ty(self.mir,self.tcx).ty.kind(),ty::Ref(_,t,m) if m.is_mut() && t.is_array()) =>
                    {
                        ActivationSite::Slice
                    }
                    _ => continue,
                }
            };
            let span = self.mir.source_info(at).span.source_callsite();
            if span.is_dummy() {
                continue;
            }
            let row = self.tcx.row_of(span).0;
            let Some(node) = extra.reserve(
                w.base.body.def_index(),
                at,
                row,
                "dot",
                "activation",
                loan.source.name.clone(),
            ) else {
                continue;
            };
            let mut domain = w.base.clone();
            domain.mark = MarkRef::Operand(at);
            domain.witness = MarkWitness::Point(Cut::At(at));
            let arm = self.branch(at);
            let evidence = format!(
                "BorrowSet bw{k} {issue:?} assigns {slot:?}, ActivatedAt({at:?}) {}",
                self.raw.mir.steps[&loc(at)].stmt
            );
            let fact = Fact::Activate {
                method: self.activation_method(issue, at),
                loan,
                site,
            };
            out.push(Proven {
                node,
                domain,
                fact,
                evidence,
                order: (0, 1, k),
                arm,
                cue: arm.and_then(|(x, y)| self.cue(x, y)),
                route: vec![issue, at],
                context: vec![Cut::At(at)],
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
