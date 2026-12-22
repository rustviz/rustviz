//! Some NLL drops open into a decision tree. In particular an enum
//! field can live inside a tuple behind a Box and a drop flag. A
//! parent bit in MoveData cannot tell us which field actually drops.
//! Replay rustc with unique source scopes, retaining the *graph* of
//! operations generated from each specific NLL Drop. Built lazily.
use super::*;
mod aggregate;
mod unwind_flag;

pub(super) struct Replay<'tcx> {
    body: Body<'tcx>,
    groups: BTreeMap<Location, BTreeSet<BasicBlock>>,
    calls: BTreeMap<Location, (BasicBlock, BasicBlock)>,
    copies: BTreeMap<Local, (BasicBlock, Place<'tcx>)>,
    pointers: BTreeMap<Local, (BasicBlock, Place<'tcx>)>,
}

impl<'tcx> Replay<'tcx> {
    pub(super) fn new(c: &Compiler<'_, 'tcx>) -> Option<Self> {
        use rustc_hir::def::DefKind;
        let def = c.mir.source.def_id();
        if !matches!(
            c.tcx.def_kind(def),
            DefKind::Fn | DefKind::AssocFn | DefKind::Closure
        ) {
            return None;
        }
        if c.tcx.is_coroutine(def)
            // Async blocks, like async fn bodies, can be replayed
            // without a suspension point. With no Yield, no local
            // can migrate to saved state across a suspension.
            && (!matches!(c.tcx.coroutine_kind(def.as_local()?),
                    Some(rustc_hir::CoroutineKind::Desugared(
                        rustc_hir::CoroutineDesugaring::Async,
                        rustc_hir::CoroutineSource::Fn | rustc_hir::CoroutineSource::Block)))
                || c.mir
                    .basic_blocks
                    .iter()
                    .any(|bb| matches!(bb.terminator().kind, TerminatorKind::Yield { .. })))
        {
            return None;
        }
        let mut body = c.mir.clone();
        let mut marks = BTreeMap::new();
        for (bb, data) in body
            .basic_blocks
            .as_mut_preserves_cfg()
            .iter_enumerated_mut()
        {
            let t = data.terminator_mut();
            if !matches!(
                t.kind,
                TerminatorKind::Drop { .. }
                    | TerminatorKind::Call {
                        target: None,
                        unwind: UnwindAction::Cleanup(_),
                        ..
                    }
            ) {
                continue;
            }
            let parent = t.source_info.scope;
            let mut scope = body.source_scopes[parent].clone();
            scope.parent_scope = Some(parent);
            t.source_info.scope = body.source_scopes.push(scope);
            marks.insert(t.source_info.scope.index(), c.mir.terminator_loc(bb));
        }
        rustc_mir_transform::run_analysis_to_runtime_passes(c.tcx, &mut body);
        let mut groups = BTreeMap::<_, BTreeSet<_>>::new();
        let mut calls = BTreeMap::new();
        let mut copies = BTreeMap::new();
        let mut pointers = BTreeMap::new();
        let limit = c.mir.local_decls.len();
        for (bb, data) in traversal::preorder(&body) {
            let t = data.terminator();
            if let Some(&at) = marks.get(&t.source_info.scope.index()) {
                if let TerminatorKind::Call {
                    target: None,
                    unwind: UnwindAction::Cleanup(first),
                    ..
                } = t.kind
                {
                    if !data.is_cleanup && calls.insert(at, (bb, first)).is_some() {
                        return None;
                    }
                } else if data.is_cleanup == c.mir[at.block].is_cleanup {
                    groups.entry(at).or_default().insert(bb);
                }
            }
            for s in &data.statements {
                if !marks.contains_key(&s.source_info.scope.index()) {
                    continue;
                }
                let StatementKind::Assign(a) = &s.kind else {
                    continue;
                };
                let Some(l) = a.0.as_local().filter(|x| x.index() >= limit) else {
                    continue;
                };
                match a.1 {
                    Rvalue::Use(Operand::Copy(p))
                        if p.is_indirect() || p.ty(&body, c.tcx).ty.is_box() =>
                    {
                        if copies.insert(l, (bb, p)).is_some() {
                            return None;
                        }
                    }
                    Rvalue::Cast(CastKind::Transmute, Operand::Copy(p), ty) => {
                        let [prefix @ .., ProjectionElem::Field(i, _), ProjectionElem::Field(j, _)] =
                            &p.projection[..]
                        else {
                            continue;
                        };
                        if i.index() != 0 || j.index() != 0 {
                            continue;
                        }
                        let owner = Place {
                            local: p.local,
                            projection: c.tcx.mk_place_elems(prefix),
                        };
                        let Some(inner) = owner.ty(&body, c.tcx).ty.boxed_ty() else {
                            continue;
                        };
                        if ty != ty::Ty::new_imm_ptr(c.tcx, inner) || body.local_decls[l].ty != ty {
                            continue;
                        }
                        if pointers.insert(l, (bb, owner)).is_some() {
                            return None;
                        }
                    }
                    _ => (),
                }
            }
        }
        Some(Self {
            body,
            groups,
            calls,
            copies,
            pointers,
        })
    }

    // Invert only projections that rustc introduced inside this
    // operation. A fresh pointer from a different Box cannot stand
    // in for the value that the original Drop named.
    fn recover(
        &self,
        c: &Compiler<'_, 'tcx>,
        set: &BTreeSet<BasicBlock>,
        bb: BasicBlock,
        mut q: Place<'tcx>,
    ) -> Option<Place<'tcx>> {
        let ty = q.ty(&self.body, c.tcx).ty;
        let mut here = bb;
        let mut visited = BTreeSet::new();
        while q.local.index() >= c.mir.local_decls.len() {
            if !visited.insert(q.local)
                || !matches!(q.projection.first(), Some(ProjectionElem::Deref))
            {
                return None;
            }
            let &(source, p) = self
                .pointers
                .get(&q.local)
                .or_else(|| self.copies.get(&q.local))?;
            if !set.contains(&source)
                || source != here && !self.body.basic_blocks.dominators().dominates(source, here)
            {
                return None;
            }
            q = p.project_deeper(&q.projection[..], c.tcx);
            here = source;
        }
        let erase = |x| c.tcx.erase_and_anonymize_regions(x);
        (erase(q.ty(c.mir, c.tcx).ty) == erase(ty)).then_some(q)
    }

    // A normal store can follow a terminator that was eliminated.
    // Accept only one unconditional destructor for this exact place.
    fn single_drop(&self, at:Location) -> Option<(BasicBlock,Place<'tcx>)> {
        let blocks=self.groups.get(&at)?;
        if blocks.len()!=1{return None}
        let bb=*blocks.first()?;
        let data=&self.body[bb];
        if data.is_cleanup{return None}
        let TerminatorKind::Drop{place:q,..}=data.terminator().kind else{return None};
        Some((bb,q))
    }


    pub(super) fn replacement_block(&self, at:Location, place:Place<'tcx>) -> Option<u32> {
        let (bb,q)=self.single_drop(at)?;
        (q==place).then_some(bb.as_u32())
    }

    pub(super) fn replaced_referent(&self, c:&Compiler<'_, 'tcx>, at:Location, place:Place<'tcx>) -> Option<u32> {
        let (bb,q)=self.single_drop(at)?;
        // DerefSeparator may first copy a pointer out of a mutable
        // reference. Demand a fresh local and invert only copies
        // inside the tagged block, retaining the same dropped type.
        let actual=self.recover(c,self.groups.get(&at)?,bb,q)?;
        (actual==place).then_some(bb.as_u32())
    }

    fn allocation(&self, c: &Compiler<'_, 'tcx>, bb: BasicBlock) -> Option<Place<'tcx>> {
        let data = &self.body[bb];
        let t = data.terminator();
        let TerminatorKind::Call {
            func,
            args,
            target: Some(_),
            ..
        } = &t.kind
        else {
            return None;
        };
        let [arg] = &args[..] else { return None };
        let Operand::Move(receiver) = arg.node else {
            return None;
        };
        let last = data.statements.last()?;
        let StatementKind::Assign(a) = &last.kind else {
            return None;
        };
        let Rvalue::Ref(_, BorrowKind::Mut { .. }, owner) = a.1 else {
            return None;
        };
        let (method, _) = func.const_fn_def()?;
        (c.tcx
            .is_lang_item(c.tcx.trait_of_assoc(method)?, rustc_hir::LangItem::Drop)
            && last.source_info.scope == t.source_info.scope
            && receiver == a.0
            && receiver.as_local()?.index() >= c.mir.local_decls.len()
            && owner.ty(&self.body, c.tcx).ty.is_box())
        .then_some(owner)
    }

    fn label(
        &self,
        c: &Compiler<'_, 'tcx>,
        p: &PlaceId,
        q: Place<'tcx>,
        temp: bool,
    ) -> Option<Named> {
        let place = Place {
            local: q.local,
            projection: c
                .tcx
                .mk_place_elems(q.projection.get(..p.projection.len())?),
        };
        if PlaceId::new(c.tcx, place) != *p
            || !place
                .ty(c.mir, c.tcx)
                .ty
                .needs_drop(c.tcx, c.mir.typing_env(c.tcx))
        {
            return None;
        }
        if let Some((base, ProjectionElem::Downcast(_, v))) = place.iter_projections().last() {
            let ty::Adt(adt, _) = base.ty(c.mir, c.tcx).ty.kind() else {
                return None;
            };
            let root = Place {
                local: base.local,
                projection: c.tcx.mk_place_elems(base.projection),
            };
            let name = c.named(root)?.name;
            if temp || !adt.is_enum() {
                return None;
            }
            return Some(Named {
                id: p.clone(),
                ty: Category::Value,
                components: vec![],
                name: format!("the {} variant of {name}", adt.variant(v).name),
            });
        }
        if temp && !c.iterators.contains(&p.local) {
            if c.mir.local_decls[p.local].is_user_variable()
                || p.local.index() <= c.mir.arg_count
                || c.raw.mir.names.contains_key(&p.local.as_u32())
            {
                return None;
            }
            return c.name_projection(place, 0, "this temporary".into());
        }
        if let Some(l) = place.as_local() {
            c.parameter(l).or_else(||c.product_parameter(l))
        } else {
            c.named(place)
        }
    }

    fn successors(&self, b: BasicBlock) -> Vec<BasicBlock> {
        self.body[b]
            .terminator()
            .successors()
            .filter(|&s| self.body[s].is_cleanup == self.body[b].is_cleanup)
            .collect()
    }

    // Retain only the ordinary continuation of each operation from
    // this one NLL Drop. Unwinding and coroutine cancellation can also
    // lead to destructors, but neither orders the normal operations.
    pub(super) fn normal_parts(
        &self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
    ) -> Option<BTreeMap<u32, drop_order::Part>> {
        let group = self.groups.get(&at)?;
        let TerminatorKind::Drop { place: root, .. } = *c.term(at)? else {
            return None;
        };
        let root = PlaceId::new(c.tcx, root);
        let mut graph = BTreeMap::new();
        for &bb in group {
            let data = &self.body[bb];
            if data.is_cleanup {
                return None;
            }
            let (operation, mut next) = match &data.terminator().kind {
                TerminatorKind::Goto { target } => (None, vec![*target]),
                TerminatorKind::SwitchInt { targets, .. } => (None, targets.all_targets().to_vec()),
                TerminatorKind::Drop { place, target, drop, .. } if Some(*target) != *drop => {
                    (Some((*place, false)), vec![*target])
                }
                TerminatorKind::Call { target: Some(target), .. } => {
                    (Some((self.allocation(c, bb)?, true)), vec![*target])
                }
                _ => return None,
            };
            let action = if let Some((q, allocation)) = operation {
                let original = self.recover(c, group, bb, q)?;
                let id = PlaceId::new(c.tcx, original);
                if !root.contains(&id) {
                    return None;
                }
                Some((id, allocation))
            } else {
                None
            };
            next.retain(|b| group.contains(b));
            let next = next.into_iter().map(|b| b.as_u32()).collect();
            graph.insert(bb.as_u32(), drop_order::Part { action, next });
        }
        Some(graph)
    }

    // The classifier closes predecessors from the destructor. Try
    // instead to leave its elaboration without passing it, starting
    // from every external edge. A cycle avoiding it also refutes
    // an unconditional claim.
    pub(super) fn check_strength(&self,at:Location,block:u32,how:&Lowering,tests:&[u32],flag:bool)->Option<bool>{
        let stop=BasicBlock::from_u32(block);
        let group=self.groups.get(&at)?;
        if !group.contains(&stop){return None}
        // A switch on a payload tag also controls which destructor
        // runs. Only a boolean operand can justify naming a drop flag.
        let mut has_flag=false;
        for &test in tests {
            let b=BasicBlock::from_u32(test);
            if !group.contains(&b){return None}
            let TerminatorKind::SwitchInt{discr,..}=&self.body[b].terminator().kind else{return None};
            has_flag |= self.body.local_decls[discr.place()?.as_local()?].ty.is_bool();
        }
        if has_flag!=flag || matches!(how,Lowering::Flag) && !flag ||
           matches!(how,Lowering::Discriminant) && (flag || tests.is_empty()){return Some(false)}
        let mut stack=vec![];
        for &b in group {
            if b==START_BLOCK || self.body.basic_blocks.predecessors()[b].iter().any(|pred| !group.contains(pred)){
                stack.push((b,false))
            }
        }
        if stack.is_empty(){return None}
        let mut open=BTreeSet::new();
        let mut closed=BTreeSet::new();
        let mut bypass=false;
        while let Some((b,done))=stack.pop(){
            if done{open.remove(&b);closed.insert(b);continue}
            if b==stop || closed.contains(&b){continue}
            if !group.contains(&b) || !open.insert(b){bypass=true;break}
            stack.push((b,true));
            let count=stack.len();
            let data=&self.body[b];
            for next in data.terminator().successors(){
                if self.body[next].is_cleanup==data.is_cleanup{stack.push((next,false))}
            }
            if stack.len()==count {bypass=true;break}
        }
        Some(bypass==matches!(how,Lowering::Flag|Lowering::Discriminant|Lowering::ConditionalParts|Lowering::ConditionalAllocation))
    }

    pub(super) fn drop_at(
        &self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        p: &PlaceId,
        temp: bool,
        exit: Option<Location>,
    ) -> Option<(Fact, String)> {
        let TerminatorKind::Drop { place: base, .. } = *c.term(at)? else {
            return None;
        };
        if !PlaceId::new(c.tcx, base).contains(p) {
            return None;
        }
        let set = self.groups.get(&at)?;
        let cleanup = self.body[*set.first()?].is_cleanup;
        let entries: Vec<_> = set
            .iter()
            .copied()
            .filter(|&b| {
                b == START_BLOCK
                    || self.body.basic_blocks.predecessors()[b]
                        .iter()
                        .any(|x| !set.contains(x))
            })
            .collect();
        let entry = *entries.first()?;
        let unwind = if cleanup {
            let call = exit?;
            let TerminatorKind::Call {
                target: None,
                unwind: UnwindAction::Cleanup(original),
                ..
            } = *c.term(call)?
            else {
                return None;
            };
            let &(runtime_call, start) = self.calls.get(&call)?;
            if entries.len() != 1 || !self.all_cleanup(start, entry) {
                return None;
            }
            Some(Cleanup {
                entry: loc(original.start_location()),
                runtime_call: runtime_call.as_u32(),
            })
        } else {
            None
        };
        let mut candidates = vec![];
        for &b in set {
            let (q, allocation) = match self.body[b].terminator().kind {
                TerminatorKind::Drop { place, .. } => (place, false),
                _ => {
                    if let Some(q) = self.allocation(c, b) {
                        (q, true)
                    } else {
                        continue;
                    }
                }
            };
            let Some(q) = self.recover(c, set, b, q) else {
                continue;
            };
            let id = PlaceId::new(c.tcx, q);
            if p.contains(&id) || !allocation && id.contains(p) && q.as_local().is_some() {
                candidates.push((p != &id, b, q, id, allocation));
            }
        }
        let (parts, block, q, retained, allocation) =
            candidates.into_iter().min_by_key(|e| (e.0, e.1))?;
        // DerefSeparator inserts a copy of the captured &mut. Recover
        // that projection in the tagged block and verify the normal
        // continuation writes precisely the place that was destroyed.
        if let Some(TerminatorKind::Drop{replace:true,target,..})=c.term(at) {
            let next=target.start_location();
            if set.len()==1 && entry==block && !allocation && !parts && !cleanup &&
                q==base && c.environment(base).is_some() && exit.is_none() && !temp &&
                c.assignment(next).is_some_and(|(dst,_)| *dst==base) && c.real_edge(at,next) &&
                base.ty(c.mir,c.tcx).ty.needs_drop(c.tcx,c.mir.typing_env(c.tcx)) {
                return Some((Fact::Drop{scope_resource:None,place:c.named(base)?,decision:DropDecision::Replacement{replacement:format!("{next:?}")},
                    flag:false,block:block.as_u32(),temporary:false,leg:None,exit:None},
                    format!("{at:?} {base:?}, retained in {block:?}, replaced at {next:?}")))
            }
        }
        let (place, parent) = if retained != *p && retained.contains(p) {
            // Whole structural drop glue visits each owned field.
            // Reject variants, unions, ManuallyDrop and custom Drop.
            if temp || q.as_local() != Some(p.local) {
                return None;
            }
            let mut field = q;
            for e in &p.projection {
                let crate::facts::EndProjection::Field(i) = e else {
                    return None;
                };
                let i = rustc_abi::FieldIdx::from_usize(*i);
                let t = match field.ty(c.mir, c.tcx).ty.kind() {
                    ty::Adt(adt, args)
                        if adt.is_struct() && !adt.has_dtor(c.tcx) && !adt.is_manually_drop() =>
                    {
                        crate::facts::type_parts::field_ty(c.tcx, c.mir, adt.non_enum_variant().fields.get(i)?, args)
                    }
                    ty::Tuple(ts) => *ts.get(i.index())?,
                    ty::Closure(id,args) if q.local.index()==1 && *id==c.mir.source.def_id() &&
                        field.as_local()==Some(q.local)=>*args.as_closure().upvar_tys().get(i.index())?,
                    _ => return None,
                };
                field = field.project_deeper(&[ProjectionElem::Field(i, t)], c.tcx);
            }
            {
                let owner=if c.raw.mir.closure_body && q.as_local().is_some_and(|l|l.index()==1) &&
                    matches!(q.ty(c.mir,c.tcx).ty.kind(),ty::Closure(id,_) if *id==c.mir.source.def_id()){
                    let (_,_,_,ty::UpvarCapture::ByValue,_)=c.environment(field)? else{return None};
                    Named{components:vec![],id:PlaceId::new(c.tcx,q),name:"the closure".into(),ty:Category::Value}
                }else{c.named(q)?};
                (self.label(c,p,field,false)?,Some(owner))
            }
        } else {
            (self.label(c, p, q, temp)?, None)
        };
        // Prove postdominance in the generated normal subgraph. Do not
        // count an unwind from an earlier destructor as a normal skip.
        let mut must = BTreeSet::from([block]);
        loop {
            let old = must.len();
            for &b in set {
                let next = self.successors(b);
                if !next.is_empty() && next.iter().all(|n| must.contains(n)) {
                    must.insert(b);
                }
            }
            if must.len() == old {
                break;
            }
        }
        let mut tests = vec![];
        let mut flag = false;
        let mut variant = false;
        let mut work = entries.clone();
        let mut visited = BTreeSet::new();
        while let Some(b) = work.pop() {
            if !set.contains(&b) || !visited.insert(b) || b == block {
                continue;
            }
            let data = &self.body[b];
            match &data.terminator().kind {
                TerminatorKind::Goto { .. } | TerminatorKind::Drop { .. } => (),
                TerminatorKind::Call { .. } => {
                    self.allocation(c, b)?;
                }
                TerminatorKind::SwitchInt { discr, targets, .. } => {
                    let l = discr.place()?.as_local()?;
                    if l.index() < c.mir.local_decls.len() {
                        return None;
                    }
                    let next = targets.all_targets();
                    if !must.contains(&b) && next.iter().any(|n| must.contains(n)) {
                        tests.push(b.as_u32());
                        if self.body.local_decls[l].ty.is_bool()
                            && must.contains(&targets.target_for_value(1))
                            && !must.contains(&targets.target_for_value(0))
                        {
                            flag = true;
                        } else {
                            let StatementKind::Assign(a) = &data.statements.last()?.kind else {
                                return None;
                            };
                            let Rvalue::Discriminant(src) = a.1 else {
                                return None;
                            };
                            let base = self.recover(c, set, b, src)?;
                            let id = PlaceId::new(c.tcx, base);
                            if a.0.as_local() != Some(l) || !id.contains(&retained) {
                                return None;
                            }
                            variant = true;
                        }
                    }
                }
                _ => return None,
            }
            work.extend(self.successors(b));
        }
        if !visited.contains(&block) {
            return None;
        }
        let required = entries.iter().all(|b| must.contains(b));
        if !required && tests.is_empty() {
            return None;
        }
        let how = if let Some(owner) = parent {
            if !required {
                return None;
            }
            Lowering::Member { owner }
        } else if parts {
            if required {
                Lowering::Parts
            } else {
                Lowering::ConditionalParts
            }
        } else if allocation {
            if required {
                Lowering::Allocation
            } else if flag {
                Lowering::ConditionalAllocation
            } else {
                return None;
            }
        } else if required {
            Lowering::Whole
        } else if flag {
            Lowering::Flag
        } else if variant {
            Lowering::Discriminant
        } else {
            return None;
        };
        let evidence = format!(
            "{at:?} {:?}, retained {block:?} {:?}, entries {entries:?} tests {tests:?}, {how:?}",
            c.term(at)?,
            self.body[block].terminator().kind
        );
        let decision = DropDecision::Runtime {
            how,
            retained,
            entry: entry.as_u32(),
            tests,
            cleanup: unwind,
        };
        Some((
            Fact::Drop {
                place,
                decision,
                scope_resource:None,
                block: block.as_u32(),
                flag,
                temporary: temp,
                exit: exit.map(loc),
                leg: None,
            },
            evidence,
        ))
    }
    // A moved payload leaves its Box allocation behind. Require
    // destruction of this owner itself on *every* executable route,
    // regardless of which field flags are set during cleanup.
    pub(super) fn unwind_owner(
        &self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        call: Location,
        id: &PlaceId,
    ) -> Option<BasicBlock> {
        let TerminatorKind::Drop { place, replace: false, .. } = *c.term(at)? else {
            return None;
        };
        if place.as_local() != Some(id.local) || !id.projection.is_empty()
            || !scope_exit::concrete_field(c, id)
        {
            return None;
        }
        let &(_, first) = self.calls.get(&call)?;
        let blocks = self.groups.get(&at)?;
        only(blocks.iter().copied().filter(|&bb| {
            let root = match self.body[bb].terminator().kind {
                TerminatorKind::Drop { place, replace: false, .. } => Some(place),
                _ => self.allocation(c, bb),
            };
            self.body[bb].is_cleanup && root == Some(place) && self.all_cleanup(first, bb)
        }))
    }

    fn all_cleanup(&self, start: BasicBlock, entry: BasicBlock) -> bool {
        let mut must = BTreeSet::from([entry]);
        let mut work = vec![entry];
        while let Some(b) = work.pop() {
            for &prev in &self.body.basic_blocks.predecessors()[b] {
                if self.body[prev].is_cleanup
                    && !must.contains(&prev)
                    && self.successors(prev).iter().all(|s| must.contains(s))
                {
                    must.insert(prev);
                    work.push(prev);
                }
            }
        }
        must.contains(&start)
    }
}

impl<'tcx> Replay<'tcx> {
    // Separate two claims. The borrow checker records a drop at this
    // exact point on an initialized path. The executable ladder has
    // no payload destructor. Neither claim follows from the other.
    // Exposure precludes a value-provenance claim. It has no
    // bearing on these two compiler observations: borrow checking
    // visits this exact drop and the runtime operation is absent.
    pub(super) fn checked_use(&self, c:&Compiler<'_, 'tcx>, at:Location,
        p:&PlaceId, temp:bool) -> Option<(Fact,String)> {
        self.empty_site(c,at,p,temp,None)
    }

    pub(super) fn empty_site(&self,c:&Compiler<'_, 'tcx>,at:Location,
        p:&PlaceId,temp:bool,exit:Option<Location>)->Option<(Fact,String)>{
        let TerminatorKind::Drop{place:base,replace:false,..}=*c.term(at)? else{return None};
        let l=base.as_local()?;
        let table=c.bwf.location_table.as_ref()?;
        let cleanup=if let Some(call)=exit{
            let (entry,_)=c.explicit_unwind(call,at)?;
            let &(bb,_)=self.calls.get(&call)?;
            if !c.mir[at.block].is_cleanup || c.bwf.input_facts.as_ref()?.drop_of_var_derefs_origin.iter().any(|&(x,_)|x==l){return None}
            Some((format!("{call:?}"),format!("{entry:?}"),bb.as_u32()))
        }else{
            if !c.reachable.contains(&at) || c.mir[at.block].is_cleanup{return None}
            None
        };
        if PlaceId::local(l)!=*p ||
            !base.ty(c.mir,c.tcx).ty.needs_drop(c.tcx,c.mir.typing_env(c.tcx)) ||
            !c.bwf.input_facts.as_ref()?.var_dropped_at.iter().any(|&(x,k)|x==l&&table.to_location(k)==at){return None}
        let md=MoveData::gather_moves(c.mir,c.tcx,|_|true);
        let rustc_mir_dataflow::move_paths::LookupResult::Exact(root)=md.rev_lookup.find(base.as_ref()) else{return None};
        let mut init=MaybeInitializedPlaces::new(c.tcx,c.mir,&md)
            .iterate_to_fixpoint(c.tcx,c.mir,None).into_results_cursor(c.mir);
        init.seek_before_primary_effect(at);
        if !init.get().contains(root){return None}
        let mut blocks=vec![];
        for &bb in self.groups.get(&at).into_iter().flatten() {
            if !matches!(self.body[bb].terminator().kind,TerminatorKind::Goto{..}|TerminatorKind::SwitchInt{..}){return None}
            blocks.push(bb.as_u32());
        }
        let moves=md.moves.iter().filter_map(|m|{
            let q=md.move_paths[m.path].place;
            (q.local==l&&q!=base&&c.reachable.contains(&m.source)).then(||format!("{:?} {q:?}",m.source))
        }).collect::<Vec<_>>();
        if moves.is_empty() && cleanup.is_none(){return None}
        let place=c.named(base).or_else(||c.product_parameter(l)).or_else(||{
            if !c.raw.mir.closure_body || l.index()!=1 || cleanup.is_some(){return None}
            let ty::Closure(def,args)=*c.mir.local_decls[l].ty.kind() else{return None};
            let fields=args.as_closure().upvar_tys();
            if def!=c.mir.source.def_id() || fields.len()!=1{return None}
            let q=base.project_deeper(&[ProjectionElem::Field(rustc_abi::FieldIdx::from_usize(0),fields[0])],c.tcx);
            let (_,name,_,ty::UpvarCapture::ByValue,_)=c.environment(q)? else{return None};
            Some(Named{id:p.clone(),components:vec![],name:format!("the captured {name}"),ty:Category::Value})
        }).or_else(||temp.then(||Named{
            id:p.clone(),components:vec![],name:"the temporary".into(),ty:c.category(base.ty(c.mir,c.tcx).ty)
        }))?;
        let evidence=format!("{at:?} {base:?} var_dropped_at, may-init {root:?}, no runtime operation {blocks:?}, {moves:?}");
        Some((Fact::CheckedUse{place,blocks,moves,cleanup},evidence))
    }

    /// The enum at this Drop has a unique constructor. Verify the
    /// constructor against the *original* body, then evaluate its tag
    /// test in the independent replay. Other tags may retain destructors.
    pub(super) fn fixed_variant(&self,c:&Compiler<'_, 'tcx>,at:Location,p:&PlaceId)->Option<(Fact,String)>{
        use crate::facts::EndProjection;
        let TerminatorKind::Drop{place:base,replace:false,..}=*c.term(at)? else{return None};
        let l=base.as_local()?;
        if l!=p.local || c.mir[at.block].is_cleanup ||
            !c.reachable.contains(&at) || c.exposed.contains(&l){return None}
        let t=base.ty(c.mir,c.tcx).ty;
        let ty::Adt(def,_)=t.kind() else{return None};
        if !def.is_enum()||def.has_dtor(c.tcx)||!t.needs_drop(c.tcx,c.mir.typing_env(c.tcx)){return None}
        let table=c.bwf.location_table.as_ref()?;
        if !c.bwf.input_facts.as_ref()?.var_dropped_at.iter().any(|&(x,i)|x==l&&table.to_location(i)==at){return None}
        let mut constructor=None;
        for (bb,data) in c.mir.basic_blocks.iter_enumerated(){
            for (statement_index,s) in data.statements.iter().enumerate(){
                let st=Location{block:bb,statement_index};
                match &s.kind{
                    StatementKind::Assign(a) if a.0.local==l=>{
                        if a.0!=base{return None}
                        let Rvalue::Aggregate(k,_)=&a.1 else{return None};
                        let AggregateKind::Adt(id,v,..)=**k else{return None};
                        if id!=def.did() || constructor.replace((st,v)).is_some(){return None}
                    }
                    StatementKind::SetDiscriminant{place,..} if place.local==l=>return None,
                    StatementKind::Assign(a) if matches!(a.1,Rvalue::RawPtr(_,q)|Rvalue::Ref(_,BorrowKind::Mut{..},q) if q.local==l)=>return None,
                    _=>{}
                }
            }
            if matches!(data.terminator().kind,TerminatorKind::Call{destination,..} if destination.local==l){return None}
        }
        let (src,v)=if l.index()<=c.mir.arg_count {
            if constructor.is_some(){return None}
            // With no assignment or alias, one immutable input tag
            // feeds all tests. Check reachability for each tag.
            let mut possible=vec![];
            for (idx,d) in def.discriminants(c.tcx){
                let mut pending=vec![START_BLOCK];
                let mut seen=BTreeSet::new();
                while let Some(bb)=pending.pop(){
                    if !seen.insert(bb){continue}
                    if bb==at.block{possible.push(idx);break}
                    let block=&c.mir[bb];
                    match &block.terminator().kind {
                        TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..}=>pending.push(*real_target),
                        TerminatorKind::SwitchInt{discr,targets} if block.statements.last().is_some_and(|s|
                            matches!(&s.kind,StatementKind::Assign(a) if discr.place()==Some(a.0) &&
                                matches!(a.1,Rvalue::Discriminant(x) if x==base)))=>pending.push(targets.target_for_value(d.val)),
                        _=>pending.extend(block.terminator().successors().filter(|x|!c.mir[*x].is_cleanup)),
                    }
                }
            }
            let [v]=possible[..] else{return None};
            (START_BLOCK.start_location(),v)
        }else{
            let (src,v)=constructor?;
            if !src.dominates(at,c.mir.basic_blocks.dominators()){return None}
            (src,v)
        };
        let md=MoveData::gather_moves(c.mir,c.tcx,|_|true);
        let rustc_mir_dataflow::move_paths::LookupResult::Exact(root)=md.rev_lookup.find(base.as_ref()) else{return None};
        let mut init=MaybeInitializedPlaces::new(c.tcx,c.mir,&md).iterate_to_fixpoint(c.tcx,c.mir,None).into_results_cursor(c.mir);
        init.seek_before_primary_effect(at);
        if !init.get().contains(root){return None}
        let variant=match &p.projection[..]{
            []=>None,
            [EndProjection::Downcast(j),EndProjection::Field(k)]=>{
                if *j==v.index() && !md.moves.iter().any(|m|
                    PlaceId::new(c.tcx,md.move_paths[m.path].place)==*p && c.reachable.contains(&m.source)){return None}
                let other=def.variants().get(rustc_abi::VariantIdx::from_usize(*j))?;
                let field=other.fields.get(rustc_abi::FieldIdx::from_usize(*k))?;
                Some(format!("{} field {}",other.name,field.name))
            }
            _=>return None
        };
        // A fieldless variant has a second, independent certificate:
        // all input tags but this one were excluded by the real CFG,
        // no destructor is defined on the enum, and the entire body
        // of the elaborated drop is empty of destructive operations.
        // rustc can omit the tag test entirely on this exit.
        if variant.is_none() && def.variant(v).fields.is_empty() &&
            c.mir.args_iter().any(|arg|arg==l) &&
            !md.moves.iter().any(|m|md.move_paths[m.path].place==base) &&
            c.branch(at).is_some_and(|(a,b)|c.real_edge(a,b) &&
                matches!(c.cue(a,b),Some(Cue::Enum{source,choice:Choice::Variant(ref tag),..})
                    if source==*p && tag==def.variant(v).name.as_str())) {
            let group=self.groups.get(&at).into_iter().flatten().copied().collect::<Vec<_>>();
            if group.iter().all(|&x|matches!(self.body[x].terminator().kind,
                    TerminatorKind::Goto{..}|TerminatorKind::SwitchInt{..})){
                let name=def.variant(v).name.to_string();
                let evidence=format!("fieldless {name} input at {at:?}, {base:?} var_dropped_at, {root:?} may init, no drop glue on {group:?}");
                return Some((Fact::NoPayload{subject:p.clone(),place:c.named(base)?,checked:true,boxed:false,
                    known:Some(name),variant:None,blocks:group.iter().map(|b|b.as_u32()).collect(),moves:vec![]},evidence))
            }
        }
        let set=self.groups.get(&at)?;
        let mut work=set.iter().copied().filter(|&b|b==START_BLOCK ||
            self.body.basic_blocks.predecessors()[b].iter().any(|z|!set.contains(z))).collect::<Vec<_>>();
        let mut seen=BTreeSet::new();
        let tag=def.discriminant_for_variant(c.tcx,v).val;
        let mut tests=vec![];
        while let Some(z)=work.pop(){
            if !set.contains(&z)||!seen.insert(z){continue}
            let b=&self.body[z];
            match &b.terminator().kind{
                TerminatorKind::Goto{target}=>work.push(*target),
                TerminatorKind::SwitchInt{discr,targets}=>{
                    let key=discr.place()?;
                    let StatementKind::Assign(a)=&b.statements.last()?.kind else{return None};
                    let Rvalue::Discriminant(q)=a.1 else{return None};
                    if q!=base||a.0!=key{return None}
                    let target=targets.target_for_value(tag);
                    tests.push((z,target));work.push(target)
                }
                _=>return None
            }
        }
        if tests.is_empty(){return None}
        let name=def.variant(v).name.to_string();
        let evidence=format!("{src:?} {name}, {at:?} {base:?} var_dropped_at, {root:?} may init, {tests:?} bypass every payload operation");
        Some((Fact::NoPayload{subject:p.clone(),place:c.named(base)?,checked:true,boxed:false,
            known:Some(name),variant,blocks:seen.into_iter().map(|b|b.as_u32()).collect(),moves:vec![]},evidence))
    }

    pub(super) fn skipped_payload(
        &self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        p: &PlaceId,
    ) -> Option<(Fact, String)> {
        use crate::facts::EndProjection;
        let TerminatorKind::Drop {
            place: base,
            replace: false,
            ..
        } = *c.term(at)?
        else {
            return None;
        };
        let l = base.as_local()?;
        if p.local != l || !c.reachable.contains(&at) {
            return None;
        }
        let empty = BTreeSet::new();
        let set = self.groups.get(&at).unwrap_or(&empty);
        let blocks = set.iter().map(|b| b.as_u32()).collect::<Vec<_>>();
        let table = c.bwf.location_table.as_ref()?;
        let drop_use = c.bwf.input_facts.as_ref()?.var_dropped_at.iter().any(|&(x,point)|
            x == l && table.to_location(point) == at);
        let md = MoveData::gather_moves(c.mir, c.tcx, |_| true);
        let rustc_mir_dataflow::move_paths::LookupResult::Exact(root) = md.rev_lookup.find(base.as_ref()) else { return None };
        let mut init = MaybeInitializedPlaces::new(c.tcx,c.mir,&md)
            .iterate_to_fixpoint(c.tcx,c.mir,None).into_results_cursor(c.mir);
        init.seek_before_primary_effect(at);
        let checked = drop_use && init.get().contains(root);
        if !checked {return None}
        let mut moves = vec![];
        let boxed = matches!(p.projection.first(),Some(EndProjection::Deref));
        let (place, variant) = match &p.projection[..] {
            [] | [EndProjection::Downcast(_)] => {
                let ty = base.ty(c.mir, c.tcx).ty;
                if !ty.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) ||
                    c.exposed.contains(&l) || set.iter().any(|&b| !matches!(
                        self.body[b].terminator().kind,
                        TerminatorKind::SwitchInt { .. } | TerminatorKind::Goto { .. }
                    )) {return None}
                let variant = match (&p.projection[..],ty.kind()) {
                    ([EndProjection::Downcast(v)],ty::Adt(adt,_)) if adt.is_enum() && !adt.has_dtor(c.tcx) =>
                        Some(adt.variants().get(rustc_abi::VariantIdx::from_usize(*v))?.name.to_string()),
                    ([],ty::Adt(adt,_)) if (adt.is_enum() || adt.is_struct()) && !adt.has_dtor(c.tcx) => None,
                    ([],ty::Tuple(_)) => None,
                    _ => return None,
                };
                for m in md.moves.iter() {
                    let q = md.move_paths[m.path].place;
                    if p.contains(&PlaceId::new(c.tcx,q)) && c.reachable.contains(&m.source) {
                        moves.push(format!("{:?} {q:?}",m.source));
                    }
                }
                // Even when a complete variant goes down a different
                // path, this arm needs evidence of a move of its own.
                if moves.is_empty() {return None}
                (c.named(base)?,variant)
            }
            [EndProjection::Deref] => {
                // Only Box::drop is left. This does not imply a heap
                // allocation (e.g. Box of a zero-sized type).
                let inner=base.ty(c.mir,c.tcx).ty.boxed_ty()?;
                if !inner.needs_drop(c.tcx,c.mir.typing_env(c.tcx)){return None}
                let mut alloc=false;
                for &bb in set {
                    match self.body[bb].terminator().kind {
                        TerminatorKind::Call{..} if self.allocation(c,bb)?==base=>alloc=true,
                        TerminatorKind::Goto{..}|TerminatorKind::SwitchInt{..}=>{},
                        _=>return None,
                    }
                }
                if !alloc{return None}
                for m in md.moves.iter() {
                    let q=md.move_paths[m.path].place;
                    if p.contains(&PlaceId::new(c.tcx,q)) && c.reachable.contains(&m.source) {
                        moves.push(format!("{:?} {q:?}",m.source));
                    }
                }
                if moves.is_empty(){return None}
                (c.named(base)?,None)
            }
            [EndProjection::Deref, EndProjection::Downcast(v)] => {
                // An unconditional Box destructor is distinct from
                // dropping its payload. Follow this discriminant's
                // actual target, requiring other variants to take
                // a different route containing the payload drop.
                let inner = base.ty(c.mir, c.tcx).ty.boxed_ty()?;
                let ty::Adt(adt, _) = inner.kind() else {
                    return None;
                };
                if !adt.is_enum() || adt.has_dtor(c.tcx) {
                    return None;
                }
                let i = rustc_abi::VariantIdx::from_usize(*v);
                let name = adt.variants().get(i)?.name.to_string();
                let tag = adt.discriminant_for_variant(c.tcx, i).val;
                let place = base.project_deeper(&[ProjectionElem::Deref], c.tcx);
                let mut selected = None;
                for &b in set {
                    let data = &self.body[b];
                    let TerminatorKind::SwitchInt { discr, targets } = &data.terminator().kind
                    else {
                        continue;
                    };
                    let Some(StatementKind::Assign(a)) = data.statements.last().map(|s| &s.kind)
                    else {
                        continue;
                    };
                    let Rvalue::Discriminant(src) = a.1 else {
                        continue;
                    };
                    if discr.place() != Some(a.0) || self.recover(c, set, b, src)? != place {
                        continue;
                    }
                    let skip = targets.target_for_value(tag);
                    if !set.contains(&skip) || self.allocation(c, skip)? != base {
                        return None;
                    }
                    let other = targets
                        .all_targets()
                        .iter()
                        .copied()
                        .find(|&x| x != skip && set.contains(&x))?;
                    let TerminatorKind::Drop {
                        place: q, target, ..
                    } = self.body[other].terminator().kind
                    else {
                        return None;
                    };
                    if self.recover(c, set, other, q)? != place || target != skip {
                        return None;
                    }
                    if selected.replace((b, skip, other)).is_some() {
                        return None;
                    }
                }
                let (b, skip, other) = selected?;
                // Every incoming route first checks the variant or
                // takes a flag shortcut straight to the allocation.
                let mut safe = BTreeSet::from([b, skip]);
                loop {
                    let old = safe.len();
                    for &n in set {
                        if safe.contains(&n) || n == other {
                            continue;
                        }
                        if !matches!(
                            self.body[n].terminator().kind,
                            TerminatorKind::SwitchInt { .. } | TerminatorKind::Goto { .. }
                        ) {
                            return None;
                        }
                        let successors = self.successors(n);
                        if !successors.is_empty() && successors.iter().all(|x| safe.contains(x)) {
                            safe.insert(n);
                        }
                    }
                    if safe.len() == old {
                        break;
                    }
                }
                if set.iter().any(|&x| x != other && !safe.contains(&x)) {
                    return None;
                }
                if self.body.basic_blocks.predecessors()[other]
                    .iter()
                    .any(|&x| x != b)
                {
                    return None;
                }
                (c.named(place)?, Some(name))
            }
            _ => return None,
        };
        let ops = set
            .iter()
            .map(|&b| format!("{b:?} {:?}", self.body[b].terminator().kind))
            .collect::<Vec<_>>()
            .join(", ");
        let evidence = format!("{at:?} {base:?} var_dropped_at + may-init {root:?}, no payload {variant:?}, {ops}, {moves:?}");
        Some((
            Fact::NoPayload {
                subject:p.clone(), checked, boxed, known:None, place,
                variant,
                blocks,
                moves,
            },
            evidence,
        ))
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // A replacement Drop is a separate terminator. Only the unique
    // normal successor may carry its absence-of-destructor statement.
    // Replay it with a dedicated source scope and reject every retained
    // Drop, deallocation, call or unknown branch in that scope.
    pub(super) fn elided_replacements(&self, proofs:&mut [Proven]) {
        let mut replay=None;
        let mut seen=BTreeSet::new();
        for pass in 0..2 {
            for r in proofs.iter_mut() {
                let (dest,point)=match (&r.fact,&r.domain.witness) {
                    (Fact::Store{dest,..}|Fact::WriteThrough{dest,..},MarkWitness::Point(Cut::At(pt))) if pass==0=>(dest,*pt),
                    (Fact::Handoff{delivery:d},MarkWitness::Point(Cut::At(pt))) if pass==1 && r.delivery()==Some(*pt)=>{
                        let Recipient::Binding{root,dest}=&d.destination else{continue};
                        if d.source_side || dest.id!=*root || !dest.components.is_empty(){continue}
                        (dest,*pt)
                    }
                    _=>continue,
                };
                let Some((base,_))=self.assignment(point) else{continue};
                if seen.contains(&point) || self.mir[point.block].is_cleanup ||
                    !self.names.contains_key(&base.local) || !dest.components.is_empty()
                    || dest.id!=PlaceId::new(self.tcx,*base) {continue}
                let Some(&[at])=self.prev.get(&point).map(Vec::as_slice) else{continue};
                if !matches!(self.term(at),Some(TerminatorKind::Drop{place,target,replace:true,..})
                    if place==base && target.start_location()==point)
                    || !self.real_edge(at,point) || self.mir[at.block].is_cleanup
                    || !self.bwf.input_facts.as_ref().is_some_and(|input|
                        !input.drop_of_var_derefs_origin.iter().any(|&(l,_)|l==base.local)){continue}
                // A first initialization has no old resource. Even
                // rustc can put a replacement Drop before this store.
                // Look for a previous definition on a real incoming
                // path, stopping at the start of this storage lifetime.
                if base.as_local().is_some() && !self.mir.args_iter().any(|a|a==base.local) {
                    let mut queue=vec![at];
                    let mut visited=BTreeSet::new();
                    let mut prior=false;
                    while let Some(loc)=queue.pop(){
                        if !visited.insert(loc) || self.uses.storage.contains(&(base.local,loc)){continue}
                        if self.definitions.get(&base.local).is_some_and(|v|v.contains(&loc)){
                            prior=true;
                            break
                        }
                        queue.extend(self.prev.get(&loc).into_iter().flatten().copied());
                    }
                    if !prior{continue}
                }
                let Some(rt)=replay.get_or_insert_with(||Replay::new(self)).as_ref() else{return};
                // SimplifyCfg folds away empty Drop blocks. Accept an
                // empty group only with a complete inverse map for
                // every surviving normal destructor in this body.
                if traversal::preorder(&rt.body).any(|(bb,data)| !data.is_cleanup &&
                    matches!(data.terminator().kind,TerminatorKind::Drop{..}) &&
                    !rt.groups.values().any(|g|g.contains(&bb))){continue}
                let empty=BTreeSet::new();
                let group=rt.groups.get(&at).unwrap_or(&empty);
                if !group.iter().all(|&bb|matches!(rt.body[bb].terminator().kind,
                    TerminatorKind::Goto{..}|TerminatorKind::SwitchInt{..})){continue}
                let blocks=group.iter().map(|b|b.as_u32()).collect();
                r.execution.refill=Some((format!("{at:?}"),format!("{point:?}"),dest.id.clone(),blocks,dest.name.clone()));
                let (e,b)=templates::render(r);
                if e.split_whitespace().count()>25 || b.split_whitespace().count()>25{
                    r.execution.refill=None;
                    continue
                }
                seen.insert(point);
                r.evidence.push_str(&format!(" | replacement {at:?} -> {point:?} {base:?} no destructor in {group:?}"));
            }
        }
    }
}

impl<'tcx> Compiler<'_, 'tcx>{
    pub(super) fn explicit_unwind(&self,call:Location,at:Location)->Option<(Location,Vec<Location>)>{
        let TerminatorKind::Call{target:None,unwind:UnwindAction::Cleanup(first),..}=*self.term(call)? else{return None};
        if !classify::panic_action(self.tcx,self.mir,call){return None}
        let start=first.start_location();
        Some((start,self.destruction_route(Some(call),Some(start),at)?))
    }

    pub(super) fn product_parameter(&self,l:Local)->Option<Named>{
        use rustc_hir::{def::DefKind,PatKind};
        let def=self.mir.source.def_id();
        if !matches!(self.tcx.def_kind(def),DefKind::Fn|DefKind::AssocFn)
            || self.mir.spread_arg.is_some() || !self.mir.args_iter().any(|a|a==l)
            || self.raw.mir.names.contains_key(&l.as_u32()){return None}
        let params=self.tcx.hir_body_owned_by(def.expect_local()).params;
        if params.len()!=self.mir.arg_count || !matches!(params[l.index()-1].pat.kind,
            PatKind::Tuple(..)|PatKind::TupleStruct(..)|PatKind::Struct(..)|PatKind::Slice(..)){return None}
        Some(Named{id:PlaceId::local(l),name:format!("argument {}",l.index()),
            ty:self.category(self.mir.local_decls[l].ty),components:vec![]})
    }
}

impl<'tcx> Replay<'tcx>{
    // A product pattern only borrows or moves the components it
    // names. Reconstruct the destructor that runs on the argument
    // itself, including a single surviving field or array subslice.
    pub(super) fn pattern_drop(&self,c:&Compiler<'_, 'tcx>,at:Location,id:&PlaceId)->Option<(Fact,String,String)>{
        let Some((fact,evidence))=self.drop_at(c,at,id,false,None) else{
            let (f,e)=self.checked_use(c,at,id,false)?;
            return Some((f,e,String::new()))
        };
        let Fact::Drop{place,decision:DropDecision::Runtime{retained,how:Lowering::Parts|Lowering::Whole,cleanup:None,..},
            block,flag:false,..}=&fact else{return None};
        let set=self.groups.get(&at)?;
        if set.iter().any(|&bb|bb.as_u32()!=*block &&
            !matches!(self.body[bb].terminator().kind,TerminatorKind::Goto{..})){return None}
        let TerminatorKind::Drop{place:q,..}=self.body[BasicBlock::from_u32(*block)].terminator().kind else{return None};
        if q.local!=id.local || PlaceId::new(c.tcx,q)!=*retained ||
            !q.ty(c.mir,c.tcx).ty.needs_drop(c.tcx,c.mir.typing_env(c.tcx)){return None}
        let name=&place.name;
        let text=match q.projection.as_slice(){
            []=>format!("the value in {name}"),
            [ProjectionElem::Field(f,_)]=>{
                let field=match c.mir.local_decls[q.local].ty.kind(){
                    ty::Adt(adt,_) if adt.is_struct()=>adt.non_enum_variant().fields[*f].name.to_string(),
                    ty::Tuple(_)=>f.index().to_string(),
                    _=>return None,
                };
                component_label(field,name)
            }
            [ProjectionElem::Subslice{from,to,from_end:false}] if from<to &&
                c.mir.local_decls[q.local].ty.is_array()=>format!("elements {from}..{to} of {name}"),
            _=>return None,
        };
        Some((fact,evidence,text))
    }
}

impl<'tcx> Replay<'tcx>{
    // Match the tag read, the discriminant value, the field flag
    // and the guarded destructor afresh on elaborated MIR. A switch
    // on the tag alone is insufficient to decide the drop.
    pub(super) fn variant_gate(&self,c:&Compiler<'_, 'tcx>,at:Location,gate:&VariantDrop)->Option<()>{
        let TerminatorKind::Drop{place:base,..}=*c.term(at)? else{return None};
        if base.as_local()!=Some(gate.field.local){return None}
        let adt=base.ty(c.mir,c.tcx).ty.ty_adt_def()?;
        if !adt.is_enum() || adt.has_dtor(c.tcx){return None}
        let [crate::facts::EndProjection::Downcast(v),crate::facts::EndProjection::Field(0)]=gate.field.projection[..] else{return None};
        let v=rustc_abi::VariantIdx::from_usize(v);
        let desc=adt.variants().get(v)?;
        if desc.fields.len()!=1 || desc.name.as_str()!=gate.variant{return None}
        let tag=adt.discriminant_for_variant(c.tcx,v).val;
        let g=self.groups.get(&at)?;
        let [split,test,drop]=[gate.split,gate.test,gate.drop].map(BasicBlock::from_u32);
        if ![split,test,drop].iter().all(|b|g.contains(b)) ||
            !self.check_strength(at,gate.split,&Lowering::Whole,&[],false)?{return None}
        let data=&self.body[split];
        let TerminatorKind::SwitchInt{discr,targets}=&data.terminator().kind else{return None};
        let Some(StatementKind::Assign(a))=data.statements.last().map(|s|&s.kind) else{return None};
        if !matches!(a.1,Rvalue::Discriminant(q) if q==base) || discr.place()!=Some(a.0) ||
            targets.target_for_value(tag)!=test || adt.discriminants(c.tcx).any(|(i,d)|i!=v && targets.target_for_value(d.val)==test){return None}
        let TerminatorKind::SwitchInt{discr,targets}=&self.body[test].terminator().kind else{return None};
        let l=discr.place()?.as_local()?;
        if l.index()<c.mir.local_decls.len() || !self.body.local_decls[l].ty.is_bool() ||
            targets.target_for_value(1)!=drop || targets.target_for_value(0)==drop ||
            self.body.basic_blocks.predecessors()[test].as_slice()!=[split] ||
            self.body.basic_blocks.predecessors()[drop].as_slice()!=[test]{return None}
        let TerminatorKind::Drop{place,..}=self.body[drop].terminator().kind else{return None};
        (PlaceId::new(c.tcx,place)==gate.field).then_some(())
    }

    // Recompute reachability per tag of an unmodified argument or
    // field. Moves out of payloads don't change the discriminant.
    fn input_tag(c:&Compiler<'_, 'tcx>,place:Place<'tcx>,at:Location)->Option<String>{
        let l=place.local;
        if !c.mir.args_iter().any(|a|a==l) || c.exposed.contains(&l) ||
            !place.projection.iter().all(|q|matches!(q,ProjectionElem::Field(..))){return None}
        for data in c.mir.basic_blocks.iter(){
            if matches!(data.terminator().kind,TerminatorKind::Call{destination,..} if destination.local==l)
                || matches!(data.terminator().kind,TerminatorKind::InlineAsm{..}){return None}
            for s in &data.statements{
                if matches!(&s.kind,StatementKind::Assign(a) if a.0.local==l ||
                    matches!(a.1,Rvalue::Ref(_,BorrowKind::Mut{..},q)|Rvalue::RawPtr(_,q) if q.local==l)) ||
                    matches!(&s.kind,StatementKind::SetDiscriminant{place:q,..} if q.local==l){return None}
            }
        }
        let def=place.ty(c.mir,c.tcx).ty.ty_adt_def()?;
        let mut result=None;
        for (index,tag) in def.discriminants(c.tcx){
            let mut pending=vec![START_BLOCK];
            let mut seen=BTreeSet::new();
            while let Some(bb)=pending.pop(){
                if !seen.insert(bb){continue}
                if bb==at.block{
                    if result.replace(def.variant(index).name.to_string()).is_some(){return None}
                    break
                }
                let b=&c.mir[bb];
                match &b.terminator().kind{
                    TerminatorKind::FalseEdge{real_target,..}|TerminatorKind::FalseUnwind{real_target,..}=>pending.push(*real_target),
                    TerminatorKind::SwitchInt{discr,targets} if b.statements.last().is_some_and(|s|
                        matches!(&s.kind,StatementKind::Assign(a) if discr.place()==Some(a.0) &&
                        matches!(a.1,Rvalue::Discriminant(q) if q==place)))=>pending.push(targets.target_for_value(tag.val)),
                    _=>pending.extend(b.terminator().successors()),
                }
            }
        }
        result
    }

    // A match can leave no value, a field, or the entire scrutinee to
    // drop. Follow *each* discriminant to the common normal continuation.
    // A flag test, a write in an arm, or an unaccounted destructor makes
    // this simple description insufficient.
    fn temporary_dispatch(
        &self, c: &Compiler<'_, 'tcx>, at: Location, root: Place<'tcx>,
        group: &BTreeSet<BasicBlock>, test: BasicBlock, targets: &SwitchTargets,
    ) -> Option<TagDispatch> {
        let def = root.ty(c.mir, c.tcx).ty.ty_adt_def()?;
        if !def.is_enum() || def.has_dtor(c.tcx) || c.mir[at.block].is_cleanup {
            return None;
        }
        let mut arms = Vec::new();
        let mut accounted = BTreeSet::from([test]);
        let mut join = None;
        for (idx, tag) in def.discriminants(c.tcx) {
            let variant = def.variant(idx);
            let bb = targets.target_for_value(tag.val);
            let mut end = bb;
            let mut drop = None;
            if group.contains(&bb) {
                let data = &self.body[bb];
                if !data.statements.is_empty() || data.is_cleanup ||
                    self.body.basic_blocks.predecessors()[bb].as_slice() != [test] {
                    return None;
                }
                let TerminatorKind::Drop { place: child, target, replace: false, .. } =
                    data.terminator().kind else { return None };
                if child.local != root.local ||
                    !child.ty(&self.body, c.tcx).ty.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) {
                    return None;
                }
                let label = match child.projection.as_slice() {
                    [] => "this temporary".into(),
                    [ProjectionElem::Downcast(_, v), ProjectionElem::Field(f, _)] if *v == idx => {
                        component_label(variant.fields.get(*f)?.name, "this temporary")
                    }
                    _ => return None,
                };
                accounted.insert(bb);
                drop = Some((PlaceId::new(c.tcx, child), label));
                end = target;
            }
            if group.contains(&end) || self.body[end].is_cleanup ||
                join.replace(end).is_some_and(|old| old != end) {
                return None;
            }
            arms.push(VariantFate { variant: variant.name.to_string(), target: bb.as_u32(), drop });
        }
        if accounted.len() < 2 || group.difference(&accounted).any(|&bb|
            !matches!(self.body[bb].terminator().kind, TerminatorKind::Goto { .. })) {
            return None;
        }
        Some(TagDispatch::All { switch: test.as_u32(), arms })
    }

    pub(super) fn tag_dispatch(&self,c:&Compiler<'_, 'tcx>,p:&Proven)->Option<TagDispatch>{
        let Fact::Drop{place,temporary,..}=&p.fact else{return None};
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
        let TerminatorKind::Drop{place:root,replace:false,..}=*c.term(at)? else{return None};
        if root.as_local()!=Some(place.id.local) || !place.id.projection.is_empty(){return None}
        let g=self.groups.get(&at)?;
        let mut found=None;
        for &test in g{
            let b=&self.body[test];
            let TerminatorKind::SwitchInt{discr,targets}=&b.terminator().kind else{continue};
            let Some(StatementKind::Assign(a))=b.statements.last().map(|s|&s.kind) else{continue};
            let Rvalue::Discriminant(q)=a.1 else{continue};
            if q.local!=root.local || discr.place()!=Some(a.0) ||
                !q.projection.iter().all(|e|matches!(e,ProjectionElem::Field(..))) ||
                !self.check_strength(at,test.as_u32(),&Lowering::Whole,&[],false)?{continue}
            if *temporary {
                if root != q || a.0.as_local()?.index() < c.mir.local_decls.len() {
                    return None;
                }
                return self.temporary_dispatch(c, at, root, g, test, targets);
            }
            let def=q.ty(c.mir,c.tcx).ty.ty_adt_def()?;
            if !def.is_enum() || def.has_dtor(c.tcx){return None}
            for (idx,tag) in def.discriminants(c.tcx){
                let bb=targets.target_for_value(tag.val);
                if !g.contains(&bb) || self.body.basic_blocks.predecessors()[bb].as_slice()!=[test]{continue}
                let TerminatorKind::Drop{place:child,..}=self.body[bb].terminator().kind else{continue};
                if !child.ty(&self.body,c.tcx).ty.needs_drop(c.tcx,c.mir.typing_env(c.tcx)){continue}
                if child!=q && !(child.local==q.local && child.projection.starts_with(q.projection) &&
                    matches!(child.projection[q.projection.len()..],[ProjectionElem::Downcast(_,v),ProjectionElem::Field(..)] if v==idx)){continue}
                if found.is_some(){return None}
                let selected=def.variant(idx).name.to_string();
                // A cleanup block may also be shared by unrelated
                // unwinds. Qualify the particular diverging call that
                // led to this exact cleanup; no writes are allowed by
                // input_tag anywhere in this body.
                let start=if c.mir[at.block].is_cleanup {
                    let call=*p.route.first()?;
                    if p.route.last()!=Some(&at) || p.route.len()<2 || !c.diverging(call,p.route[1]){return None}
                    call
                }else{at};
                let known=Self::input_tag(c,q,start);
                found=Some(TagDispatch::Selected{switch:test.as_u32(),drop:bb.as_u32(),root:c.named(q)?,
                    part:c.named(child)?,selected,known});
            }
        }
        found
    }

    pub(super) fn retained_slice(&self,c:&Compiler<'_, 'tcx>,p:&Proven)->Option<RetainedPart>{
        let Fact::Drop{place,temporary:false,decision,flag,block,..}=&p.fact else{return None};
        let component=match decision {
            DropDecision::Runtime{how:Lowering::Parts|Lowering::ConditionalParts,..}
            |DropDecision::Partial{..}|DropDecision::Fields{..}|DropDecision::ConditionalFields{..}
                if place.id.projection.is_empty()=>None,
            DropDecision::Runtime{how:Lowering::Flag,tests,..} if *flag=>{
                let (crate::facts::EndProjection::ConstantIndex{offset,min_length,from_end:false},head)=
                    place.id.projection.split_last()? else{return None};
                if head.is_empty() {return None}
                Some((head,*offset,*min_length,tests))
            }
            _=>return None,
        };
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
        let TerminatorKind::Drop{place:root,..}=*c.term(at)? else{return None};
        if root.as_local()!=Some(place.id.local) || c.mir[at.block].is_cleanup{return None}
        let group=self.groups.get(&at)?;
        let mut selected=None;
        for &b in group{
            let TerminatorKind::Drop{place:q,..}=self.body[b].terminator().kind else{continue};
            let [head @ ..,ProjectionElem::Subslice{from,to,from_end:false}]=q.projection.as_slice() else{continue};
            if q.local!=root.local || from>=to || selected.is_some() ||
                !q.ty(&self.body,c.tcx).ty.needs_drop(c.tcx,c.mir.typing_env(c.tcx)) ||
                !self.check_strength(at,b.as_u32(),&Lowering::Whole,&[],false)?{return None}
            let mut base=root;
            for &e in head{
                match e{
                    ProjectionElem::ConstantIndex{from_end:false,..}|ProjectionElem::Field(..)=>(),
                    _=>return None,
                }
                base=base.project_deeper(&[e],c.tcx);
            }
            let ty::Array(_,length)=base.ty(c.mir,c.tcx).ty.kind() else{return None};
            if *to>length.try_to_target_usize(c.tcx)?{return None}
            // A field column may carry the guarded destructor of one
            // element. Mention its sibling only on an exact array match
            // and an independent all-path destructor in this same group.
            if let Some((parent,index,bound,tests))=component {
                if PlaceId::new(c.tcx,base).projection!=parent
                    || bound!=length.try_to_target_usize(c.tcx)? || index>=bound
                    || (*from..*to).contains(&index) || to-from!=1
                    || !self.check_strength(at,*block,&Lowering::Flag,tests,true)? {return None}
            }
            let name=c.named(base)?.name;
            let name=if to-from==1{format!("{name}[{from}]")}else{format!("{name}[{from}..{to}]")};
            selected=Some(RetainedPart{name,place:PlaceId::new(c.tcx,q),block:b.as_u32(),guard:None,action:PartAction::Drop});
        }
        selected
    }

    // A projected destructor isn't a statement about its siblings.
    // Enumerate every retained operation in this scope. An unguarded
    // field must occur on all normal paths through the lowering.
    pub(super) fn retained_parts(&self,c:&Compiler<'_, 'tcx>,p:&Proven,state:&mut state::State<'_, 'tcx>)->Option<Vec<RetainedPart>>{
        let Fact::Drop{place,decision,block,..}=&p.fact else{return None};
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
        let TerminatorKind::Drop{place:root,replace:false,..}=*c.term(at)? else{return None};
        if c.mir[at.block].is_cleanup || root.as_local()!=Some(place.id.local) ||
            !place.id.projection.is_empty() || c.named(root)?.id!=place.id{return None}
        let watched=match decision{
            DropDecision::ConditionalFields{field_flag}=>Some(field_flag),
            _=>None,
        };
        let group=self.groups.get(&at)?;
        let mut parts=Vec::new();
        for &bb in group{
            let q=match self.body[bb].terminator().kind{
                TerminatorKind::Drop{place,..}=>self.recover(c,group,bb,place)?,
                TerminatorKind::Goto{..}|TerminatorKind::SwitchInt{..}=>continue,
                TerminatorKind::Call{..}=>{self.allocation(c,bb)?;continue}
                _=>return None,
            };
            if q.local!=root.local || q.projection.is_empty(){return None}
            if !q.ty(c.mir,c.tcx).ty.needs_drop(c.tcx,c.mir.typing_env(c.tcx)){continue}
            let id=PlaceId::new(c.tcx,q);
            let name=match q.projection.as_slice(){
                [head @ ..,ProjectionElem::Subslice{from,to,from_end:false}] if from<to=>{
                    let base=Place{local:q.local,projection:c.tcx.mk_place_elems(head)};
                    if !base.ty(c.mir,c.tcx).ty.is_array(){return None}
                    let base=c.named(base)?.name;
                    if to-from==1{format!("{base}[{from}]")}else{format!("{base}[{from}..{to}]")}
                }
                _=>c.named(q)?.name,
            };
            if q.projection.iter().any(|e|!matches!(e,ProjectionElem::Field(..)|ProjectionElem::ConstantIndex{from_end:false,..}|ProjectionElem::Subslice{..})){return None}
            let (guard,action)=if watched==Some(&id) && bb.as_u32()==*block ||
                    watched.is_some() && !self.check_strength(at,bb.as_u32(),&Lowering::Whole,&[],false)?{
                // Each sibling has its own flag and own move path.
                // Do not reuse the state of the primary field.
                let mut absent=false;
                let present=state.field_drop(c,p,&id,&mut absent).is_some();
                let &[test]=self.body.basic_blocks.predecessors()[bb].as_slice() else{return None};
                let TerminatorKind::SwitchInt{ref discr,ref targets}=self.body[test].terminator().kind else{return None};
                let flag=discr.place()?.as_local()?;
                if flag.index()<c.mir.local_decls.len() || targets.target_for_value(1)!=bb ||
                    targets.target_for_value(0)==bb ||
                    !self.check_strength(at,*block,&Lowering::Flag,&[test.as_u32()],true)? ||
                    !self.check_strength(at,test.as_u32(),&Lowering::Whole,&[],false)?{return None}
                (Some(test.as_u32()),if present{PartAction::Drop}else if absent{PartAction::Skip}else{PartAction::DropIfSet})
            }else{
                if !self.check_strength(at,bb.as_u32(),&Lowering::Whole,&[],false)?{return None}
                (None,PartAction::Drop)
            };
            parts.push(RetainedPart{name,place:id,block:bb.as_u32(),guard,action})
        }
        if !parts.iter().any(|p|p.block==*block && watched.is_none_or(|id|p.place==*id && p.guard.is_some())){return None}
        // Block indices need not follow declaration or execution order.
        // Sort the obligatory operations (including flag tests) in the
        // normal lowering DAG. Fail closed on a repeated visit.
        let mut remaining=group.clone();
        let mut rank=BTreeMap::new();
        while !remaining.is_empty(){
            let leaf=remaining.iter().copied().find(|b|
                self.body.basic_blocks.predecessors()[*b].iter().all(|p| !remaining.contains(p)))?;
            remaining.remove(&leaf);
            rank.insert(leaf.as_u32(),rank.len());
        }
        parts.sort_by_key(|p|rank[&p.guard.unwrap_or(p.block)]);
        Some(parts)
    }
}
