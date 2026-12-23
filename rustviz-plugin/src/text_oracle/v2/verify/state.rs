use crate::svg_generator::svg_frontend::timeline_panel::single::contract::MarkHandle;
use super::*;
mod alternatives;
mod arrivals;
pub(super) use arrivals::body_of as arm_body;
mod cleanup;
mod match_return;
mod loans;
mod covered;
mod fields;
mod held;
mod writable;
mod rails;
mod parents;
mod returned;
mod components;
mod condition;
mod empty;
mod bypass;
mod crossing;
mod contact;
mod origin;
mod phase;
pub(super) use phase::Phase;
mod denied;
pub(super) mod iterators;
mod loop_exits;
mod occupancy;
mod pattern_loan;
use rustc_mir_dataflow::impls::{always_storage_live_locals, MaybeStorageDead};
use rustc_mir_dataflow::move_paths::LookupResult;

type Samples = (std::rc::Rc<BTreeSet<Location>>, SpanProof);

pub(super) struct State<'a, 'tcx> {
    // Requests on successive columns often share exactly the same
    // path cuts. Cache only the graph traversal, scoped to this MIR
    // body. No initialization, alias or permission result is shared.
    last_visit: Option<(MarkWitness, Option<Samples>)>,
    // Index the input relation once per body. Missing input is
    // different from an available relation with no uses of l.
    use_origins: Option<Vec<Vec<u32>>>,
    md: &'a MoveData<'tcx>,
    init: ResultsCursor<'a, 'tcx, MaybeInitializedPlaces<'a, 'tcx>>,
    uninit: ResultsCursor<'a, 'tcx, MaybeUninitializedPlaces<'a, 'tcx>>,
    dead: ResultsCursor<'a, 'tcx, MaybeStorageDead<'static>>,
    loans: ResultsCursor<'a, 'tcx, Borrows<'a, 'tcx>>,
}
impl<'a, 'tcx> State<'a, 'tcx> {
    pub fn new(
        tcx: TyCtxt<'tcx>,
        bwf: &'tcx BodyWithBorrowckFacts<'tcx>,
        md: &'a MoveData<'tcx>,
    ) -> Self {
        let b = &bwf.body;
        Self {
            md,
            last_visit: None,
            use_origins: bwf.input_facts.as_ref().map(|input| {
                let mut uses = vec![Vec::new(); b.local_decls.len()];
                for &(l, r) in &input.use_of_var_derefs_origin {
                    uses[l.index()].push(r.as_u32());
                }
                uses
            }),
            init: MaybeInitializedPlaces::new(tcx, b, md)
                .iterate_to_fixpoint(tcx, b, None)
                .into_results_cursor(b),
            uninit: MaybeUninitializedPlaces::new(tcx, b, md)
                .iterate_to_fixpoint(tcx, b, None)
                .into_results_cursor(b),
            dead: MaybeStorageDead::new(std::borrow::Cow::Owned(always_storage_live_locals(b)))
                .iterate_to_fixpoint(tcx, b, None)
                .into_results_cursor(b),
            loans: Borrows::new(tcx, b, &bwf.region_inference_context, &bwf.borrow_set)
                .iterate_to_fixpoint(tcx, b, None)
                .into_results_cursor(b),
        }
    }
    pub(super) fn in_scope(&mut self, k: usize, p: Location, after: bool) -> bool {
        if after {
            self.loans.seek_after_primary_effect(p)
        } else {
            self.loans.seek_before_primary_effect(p)
        }
        self.loans.get().iter().any(|i| i.index() == k)
    }

    // A path-specific borrow never becomes unconditional at a join.
    // Prove a change in rustc's *set of possible loans*: one real
    // predecessor definitely brings the loan, another lacks it, and
    // the merged bit survives along the entire suffix until this cut.
    pub(super) fn split_end(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &PlaceId,
        site: LoanSite,
        at: Location,
        to: Location,
    ) -> Option<(Fact, String)> {
        let (issue, loan) = c.issued(site)?;
        let k = loan.index?;
        let cleanup=c.diverging(at,to);
        if !p.contains(&loan.source.id) || !(c.real_edge(at, to)||cleanup) || c.ends(issue, &loan, at, to) {

            return None;
        }
        let region = c.raw.regions.get(&loan.region)?;
        if region.contains(&loc(to)) || self.in_scope(k, to, false) {
            return None;
        }
        let mut cursor = at;
        let mut seen = BTreeSet::new();
        while seen.insert(cursor) {
            if cursor == issue
                || !region.contains(&loc(cursor))
                || !self.in_scope(k, cursor, false)
                || !self.in_scope(k, cursor, true)
            {
                return None;
            }
            let incoming: Vec<_> = c
                .prev
                .get(&cursor)?
                .iter()
                .copied()
                .filter(|&x| c.real_edge(x, cursor))
                .collect();
            if let &[prev] = incoming.as_slice() {
                cursor = prev;
                continue;
            }
            let &present = incoming.iter().find(|&&x| {
                self.in_scope(k, x, true) && c.live_since(issue, Some(k), loan.region, x)
            })?;
            // A reassignment can kill the tracked path through a
            // reference even though the old pointee remains borrowed.
            // The missing arm must also fail an issue/region walk
            // *without* considering kills.
            let &absent = incoming.iter().find(|&&x| {
                !self.in_scope(k, x, true) && !c.live_since(issue, None, loan.region, x)
            })?;
            let possible = Some(SplitLoan {
                join: format!("{cursor:?}"),
                present: format!("{present:?}"),
                absent: format!("{absent:?}"),
            });
            let evidence=format!("bw{k} in Borrows after {present:?}, absent after {absent:?}, present {cursor:?} through {at:?}, absent at {to:?}");
            return Some((
                Fact::End {
                    loan,
                    returning: None,
                    link: cleanup.then(|| EndLink::Unwind{cleanup:format!("{to:?}")}),
                    possible,
                    purpose: None,
                    guard_end: None,
                    secondary: None,
                    operand: None,
                },
                evidence,
            ));
        }
        None
    }

    fn paths(&self, l: Local) -> Option<Vec<MovePathIndex>> {
        self.descendants(Place::from(l))
    }
    fn descendants(&self, p: Place<'tcx>) -> Option<Vec<MovePathIndex>> {
        let LookupResult::Exact(root) = self.md.rev_lookup.find(p.as_ref()) else {
            return None;
        };
        let mut paths = vec![root];
        let mut i = 0;
        while i < paths.len() {
            let mut child = self.md.move_paths[paths[i]].first_child;
            while let Some(path) = child {
                paths.push(path);
                child = self.md.move_paths[path].next_sibling;
            }
            i += 1;
        }
        Some(paths)
    }
    pub(super) fn whole_incoming(&mut self, place:Place<'tcx>, at: Location)->Option<()> {
        self.seek(at,false);
        self.descendants(place)?.iter().all(|&i|self.init.get().contains(i) && !self.uninit.get().contains(i)).then_some(())
    }
    fn seek(&mut self, at: Location, after: bool) {
        if after {
            self.init.seek_after_primary_effect(at);
            self.uninit.seek_after_primary_effect(at);
            self.loans.seek_after_primary_effect(at);
        } else {
            self.init.seek_before_primary_effect(at);
            self.uninit.seek_before_primary_effect(at);
            self.loans.seek_before_primary_effect(at);
        }
    }
    // Keep the exact typed place whose initialization we checked.
    // The bool describes a return suffix. None leaves the flag test
    // conditional. Work forward from this exit's post-state, not the
    // merged state at Drop. The only intervening operations allowed
    // by destruction_route are gotos, drops, Nops and StorageDead.
    pub(super) fn definite_drop(&mut self,c:&Compiler<'_, 'tcx>,p:&Proven,empty:&mut bool)->Option<(bool, Place<'tcx>)>{
        let Fact::Drop{place,decision,flag,..}=&p.fact else{return None};
        let field=match decision{
            DropDecision::Direct if *flag=>&place.id,
            DropDecision::ConditionalFields{field_flag}=>field_flag,
            _=>return None,
        };
        self.field_drop(c,p,field,empty)
    }
    pub(super) fn field_drop(&mut self,c:&Compiler<'_, 'tcx>,p:&Proven,field:&PlaceId,empty:&mut bool)->Option<(bool, Place<'tcx>)>{
        let Fact::Drop{exit:Some(exit),leg,..}=&p.fact else{return None};
        let MarkWitness::Point(Cut::At(at))=p.domain.witness else{return None};
        let TerminatorKind::Drop{place:root,replace:false,target,..}=*c.term(at)? else{return None};
        if c.mir[at.block].is_cleanup || !PlaceId::new(c.tcx,root).contains(field){return None}
        let checked=if PlaceId::new(c.tcx,root)==*field {root}
            else{Self::product_place(c,field)?};
        let to_loc=|(b,n):(u32,u32)|Location{block:BasicBlock::from_u32(b),statement_index:n as usize};
        let start=to_loc(*exit);
        let route=c.destruction_route(Some(start),leg.map(to_loc),at)?;
        if !p.route.is_empty() && p.route!=route{return None}
        // The exit expression itself can move this value. For a
        // returning call the primary effect already includes argument
        // moves. Exclude the place receiving the return-edge write.
        match c.term(start){
            Some(TerminatorKind::Call{destination,target:Some(success),..})
                if destination.local!=root.local && route.get(1)==Some(&success.start_location())=>{},
            Some(TerminatorKind::Call{..}|TerminatorKind::InlineAsm{..}|TerminatorKind::Yield{..})=>return None,
            _=>{}
        }
        self.seek(start,start!=at);
        for &pt in route.iter().skip(1).take_while(|&&pt|pt!=at){
            if c.uses.storage.contains(&(root.local,pt)) ||
                matches!(c.term(pt),Some(TerminatorKind::Drop{place:q,..}) if q.local==root.local){return None}
        }
        if self.descendants(checked)?.iter().any(|&i|self.uninit.get().contains(i)||!self.init.get().contains(i)){
            *empty=self.descendants(checked)?.iter().all(|&i|self.uninit.get().contains(i)&&!self.init.get().contains(i));
            return None
        }
        // Say “when the function returns” only on the normal suffix
        // leading straight to Return. A break can instead leave a scope.
        let mut next=target;
        let mut seen=BTreeSet::new();
        while seen.insert(next){
            let block=&c.mir[next];
            if block.statements.iter().any(|s|!matches!(s.kind,StatementKind::StorageDead(_)|StatementKind::Nop)){
                break
            }
            match block.terminator().kind {
                TerminatorKind::Return=>return Some((true,checked)),
                TerminatorKind::Drop{target,replace:false,..}|TerminatorKind::Goto{target}=>next=target,
                _=>break,
            }
        }
        Some((false,checked))
    }

    // Rebuild a product projection from the compiler's field types.
    // No fallback to the parent if a field isn't representable.
    pub(super) fn product_place(c: &Compiler<'_, 'tcx>, id: &PlaceId) -> Option<Place<'tcx>> {
        Self::product_fields(c, Place::from(id.local), &id.projection)
    }
    fn product_fields(
        c: &Compiler<'_, 'tcx>,
        place: Place<'tcx>,
        fields: &[crate::facts::EndProjection],
    ) -> Option<Place<'tcx>> {
        Self::typed_fields(c,place,fields,false)
    }

    pub(super) fn typed_fields(c:&Compiler<'_, 'tcx>,mut place:Place<'tcx>,
        fields:&[crate::facts::EndProjection],references:bool)->Option<Place<'tcx>>{
        for e in fields {
            let ty=place.ty(c.mir,c.tcx).ty;
            if matches!(e, crate::facts::EndProjection::Deref) && (ty.is_box() || references && ty.is_ref())
            {
                place = place.project_deeper(&[ProjectionElem::Deref], c.tcx);
                continue;
            }
            let crate::facts::EndProjection::Field(i) = e else {
                return None;
            };
            let f = rustc_abi::FieldIdx::from_usize(*i);
            let ty = match place.ty(c.mir, c.tcx).ty.kind() {
                ty::Adt(d, args) if d.is_struct() => {
                    crate::facts::type_parts::field_ty(c.tcx, c.mir, d.non_enum_variant().fields.get(f)?, args)
                }
                ty::Tuple(fields) => *fields.get(*i)?,
                _ => return None,
            };
            place = place.project_deeper(&[ProjectionElem::Field(f, ty)], c.tcx);
        }
        Some(place)
    }
    pub fn destruction(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &PlaceId,
        at: Location,
        temporary: bool,
        exit: Option<Location>,
        w: &MarkWitness,
    ) -> Option<(Fact, String)> {
        if !matches!(w, MarkWitness::Point(Cut::At(_))) {
            return None;
        }
        let TerminatorKind::Drop { place: root, .. } = *c.term(at)? else {
            return None;
        };
        let s = &c.raw.mir.steps[&loc(at)];
        let mut decision = DropDecision::Direct;
        let (exact, elaborated) = if c.mir[at.block].is_cleanup {
            let call = exit?;
            let &(runtime_call, block) = s.unwind_drops.get(&loc(call))?;
            let TerminatorKind::Call {
                target: None,
                unwind: UnwindAction::Cleanup(first),
                ..
            } = *c.term(call)?
            else {
                return None;
            };
            if root.as_local() != Some(p.local) || !p.projection.is_empty() {
                return None;
            }
            // The first cleanup operation destroys exactly the
            // argument staged before the diverging call. Prove the
            // unique move-in and the absence of an intervening use.
            let staged=temporary.then(||{
                if at!=first.start_location(){return None}
                let def=c.prior(root,call)?;
                let (target,Rvalue::Use(Operand::Move(src)))=c.assignment(def)? else{return None};
                if *target!=root || src.local==root.local || src.as_local().is_none(){return None}
                c.named(*src)
            }).flatten();
            decision = DropDecision::Unwind {
                staged,
                cleanup: Cleanup {
                    entry: loc(first.start_location()),
                    runtime_call,
                },
            };
            (root, Some((block, false)))
        } else if *p == PlaceId::new(c.tcx, root) {
            if let Some(block) = s.box_destructor.filter(|_| {
                s.elaborated.is_none()
                    && root.as_local().is_some()
                    && root.ty(c.mir, c.tcx).ty.is_box()
            }) {
                decision = DropDecision::BoxDestructor;
                (root, Some((block, false)))
            } else if s.elaborated.is_none() && !s.variant_fields.is_empty() {
                let (&(v, i), _) = s.variant_fields.first_key_value()?;
                let (_, proof) = self.variant_drop(c, at, root, v, i)?;
                let block = proof.split;
                decision = DropDecision::Variant { variant: proof };
                (root, Some((block, false)))
            } else {
                (root, s.elaborated)
            }
        } else if let [crate::facts::EndProjection::Downcast(v), crate::facts::EndProjection::Field(i)] =
            &p.projection[..]
        {
            let (field, proof) = self.variant_drop(c, at, root, *v, *i)?;
            if proof.field != *p || temporary {
                return None;
            }
            let block = proof.drop;
            decision = DropDecision::Variant { variant: proof };
            (field, Some((block, true)))
        } else if let [crate::facts::EndProjection::Deref, fields @ ..] = &p.projection[..] {
            if root.as_local() != Some(p.local) || !root.ty(c.mir, c.tcx).ty.is_box() {
                return None;
            }
            let field = Self::product_fields(c, c.tcx.mk_place_deref(root), fields)?;
            let path: Vec<_> = fields
                .iter()
                .filter_map(|e| {
                    if let crate::facts::EndProjection::Field(f) = e {
                        Some(*f)
                    } else {
                        None
                    }
                })
                .collect();
            let &(block, flag, ptr) = s.box_fields.get(&path)?;
            decision = DropDecision::Pointee { box_pointer: ptr };
            (field, Some((block, flag)))
        } else {
            if root.as_local() != Some(p.local) {
                return None;
            }
            let field = Self::product_place(c, p)?;
            let path: Vec<_> = field
                .projection
                .iter()
                .filter_map(|e| match e {
                    ProjectionElem::Field(f, _) => Some(f.index()),
                    _ => None,
                })
                .collect();
            let elaborated = if let Some(&block) = s.guarded_fields.get(&path) {
                (block, true)
            } else {
                (*s.elaborated_fields.get(&path)?, false)
            };
            (field, Some(elaborated))
        };
        let ty = exact.ty(c.mir, c.tcx).ty;
        if !ty.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) {
            return None;
        }
        let place = if temporary && !c.iterators.contains(&p.local) {
            if !p.projection.is_empty()
                || c.mir.local_decls[p.local].is_user_variable()
                || p.local.index() <= c.mir.arg_count
                || c.raw.mir.names.contains_key(&p.local.as_u32())
            {
                return None;
            }
            Named {
                components: vec![],
                id: p.clone(),
                name: "this temporary".to_owned(),
                ty: c.category(ty),
            }
        } else if let Some(local) = exact.as_local() {
            // A wildcard parameter may be dropped here without any
            // debug name or read. Preserve its checked ABI ordinal.
            c.parameter(local)?
        } else {
            c.named(exact)?
        };
        // Every statement requires an operation retained in runtime MIR.
        // An initialized parent alone never certifies a destructor.
        let Some((block, flag)) = elaborated else {
            if !p.projection.is_empty() || c.mir[at.block].is_cleanup {
                return None;
            }
            let (decision, block) = self.product_drop(c, at, root, temporary)?;
            let evidence = format!("{}; open drop in bb{block}: {decision:?}", s.stmt);
            return Some((
                Fact::Drop {
                    place,
                    decision,
                    scope_resource:None,
                    flag: false,
                    temporary,
                    block,
                    leg: None,
                    exit: exit.map(loc),
                },
                evidence,
            ));
        };
        if matches!(
            decision,
            DropDecision::BoxDestructor | DropDecision::Pointee { .. }
        ) {
            // A move through *b need not consume b. Check b's own bit
            // for the destructor and check the exact pointee separately.
            let owner = self.paths(p.local)?[0];
            self.seek(at, false);
            if self.uninit.get().contains(owner) || !self.init.get().contains(owner) {
                return None;
            }
        }
        if !flag
            && !matches!(
                decision,
                DropDecision::BoxDestructor | DropDecision::Variant { .. }
            )
        {
            // A replacement through &mut uses the reference's path.
            // In safe MIR its referent cannot be moved out. For Box
            // (where a move is possible), include every descendant,
            // and require an actual retained drop for either form.
            let paths = if exact == root && exact.projection[..] == [ProjectionElem::Deref] {
                let holder = c.mir.local_decls[exact.local].ty;
                if !matches!(c.term(at), Some(TerminatorKind::Drop { replace: true, .. }))
                    || !(holder.is_box() || matches!(holder.kind(), ty::Ref(_, _, Mutability::Mut)))
                {
                    return None;
                }
                self.paths(exact.local)?
            } else if exact == root
                && matches!(c.term(at), Some(TerminatorKind::Drop { replace: true, .. }))
                && exact
                    .projection
                    .iter()
                    .any(|x| matches!(x, ProjectionElem::Deref | ProjectionElem::Index(_)))
                && exact.iter_projections().all(|(base, elem)| {
                    let ty = base.ty(c.mir, c.tcx).ty;
                    match elem {
                        ProjectionElem::Deref => {
                            matches!(ty.kind(), ty::Ref(_, _, Mutability::Mut))
                        }
                        ProjectionElem::Field(..) => {
                            matches!(ty.kind(), ty::Tuple(..) | ty::Adt(..) | ty::Closure(..))
                                && !ty.ty_adt_def().is_some_and(|adt| adt.is_union())
                        }
                        ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } => {
                            ty.is_array() || ty.is_slice()
                        }
                        _ => false,
                    }
                })
            {
                // Safe MIR cannot move out of &mut or a dynamically
                // indexed element. Check the holder and every move
                // path of an owned array, plus the retained Drop.
                self.paths(exact.local)?
            } else {
                self.field_paths(exact)?
            };
            self.seek(at, false);
            if paths
                .iter()
                .any(|&i| self.uninit.get().contains(i) || !self.init.get().contains(i))
            {
                return None;
            }
        }
        if let TerminatorKind::Drop {
            replace: true,
            target,
            ..
        } = *c.term(at)?
        {
            let next = target.start_location();
            if !flag
                && !temporary
                && matches!(decision, DropDecision::Direct)
                && exact == root
                && c.assignment(next).is_some_and(|(q, _)| *q == exact)
                && c.real_edge(at, next)
            {
                decision = DropDecision::Replacement {
                    replacement: format!("{next:?}"),
                };
            }
        }
        let evidence = format!(
            "{}; needs_drop, elaborated block=bb{block}, flag={flag}, {decision:?}",
            s.stmt
        );
        Some((
            Fact::Drop {
                place,
                decision,
                scope_resource:None,
                flag,
                block,
                temporary,
                leg: None,
                exit: exit.map(loc),
            },
            evidence,
        ))
    }

    fn variant_drop(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        root: Place<'tcx>,
        v: usize,
        i: usize,
    ) -> Option<(Place<'tcx>, VariantDrop)> {
        let local = root.as_local()?;
        let &(split, test, drop) = c.raw.mir.steps[&loc(at)].variant_fields.get(&(v, i))?;
        let ty::Adt(adt, args) = root.ty(c.mir, c.tcx).ty.kind() else {
            return None;
        };
        if !adt.is_enum() || adt.has_dtor(c.tcx) {
            return None;
        }
        // The discriminant is available even when one field moved.
        // If the parent itself may be absent the switch could be skipped.
        let parent = self.paths(local)?[0];
        self.seek(at, false);
        if !self.init.get().contains(parent) || self.uninit.get().contains(parent) {
            return None;
        }
        let v = rustc_abi::VariantIdx::from_usize(v);
        let i = rustc_abi::FieldIdx::from_usize(i);
        let desc = adt.variants().get(v)?;
        let ty = crate::facts::type_parts::field_ty(c.tcx, c.mir, desc.fields.get(i)?, args);
        if !ty.needs_drop(c.tcx, c.mir.typing_env(c.tcx)) {
            return None;
        }
        let field = c
            .tcx
            .mk_place_field(c.tcx.mk_place_downcast(root, *adt, v), i, ty);
        Some((
            field,
            VariantDrop {
                field: PlaceId::new(c.tcx, field),
                variant: desc.name.to_string(),
                split,
                test,
                drop,
            },
        ))
    }

    // A separate field drop is evidence about the open product, not
    // about the state of its siblings. A skipped field needs its own
    // definite absence proof at the same cut.
    fn product_drop(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        root: Place<'tcx>,
        temporary: bool,
    ) -> Option<(DropDecision, u32)> {
        let local = root.as_local()?;
        let ty = root.ty(c.mir, c.tcx).ty;
        if !matches!(ty.kind(),ty::Adt(adt,_) if adt.is_struct() && !adt.has_dtor(c.tcx))
            && !matches!(ty.kind(), ty::Tuple(..))
        {
            return None;
        }
        let step = &c.raw.mir.steps[&loc(at)];
        let project = |path: &[usize]| {
            if path.is_empty() {
                return None;
            }
            let id = PlaceId {
                local,
                projection: path
                    .iter()
                    .copied()
                    .map(crate::facts::EndProjection::Field)
                    .collect(),
            };
            let field = Self::product_place(c, &id)?;
            field
                .ty(c.mir, c.tcx)
                .ty
                .needs_drop(c.tcx, c.mir.typing_env(c.tcx))
                .then_some((id, field))
        };
        let conditional = || {
            step.guarded_fields.iter().find_map(|(path, &block)| {
                let (field_flag, _) = project(path)?;
                Some((DropDecision::ConditionalFields { field_flag }, block))
            })
        };
        if step.elaborated_fields.is_empty() {
            return conditional();
        }
        let identify = |q: Place<'tcx>| {
            if !temporary {
                return c.named(q);
            }
            let [ProjectionElem::Field(index, field)] = q.projection[..] else {
                return None;
            };
            let label = match ty.kind() {
                ty::Tuple(_) => index.index().to_string(),
                ty::Adt(adt, _) => adt.non_enum_variant().fields[index].name.to_string(),
                _ => return None,
            };
            Some(Named {
                components: vec![],
                id: PlaceId::new(c.tcx, q),
                name: component_label(label,"this temporary"),
                ty: c.category(field),
            })
        };
        let mut paths = self.paths(local)?.into_iter();
        let parent = paths.next()?;
        self.seek(at, false);
        if !self.init.get().contains(parent) || self.uninit.get().contains(parent) {
            return conditional();
        }
        let skipped = paths.find_map(|i| {
            let q = self.md.move_paths[i].place;
            let id = PlaceId::new(c.tcx, q);
            let field = Self::product_place(c, &id)?;
            if field != q
                || !field
                    .ty(c.mir, c.tcx)
                    .ty
                    .needs_drop(c.tcx, c.mir.typing_env(c.tcx))
                || !self
                    .descendants(q)?
                    .iter()
                    .all(|&k| self.uninit.get().contains(k) && !self.init.get().contains(k))
            {
                return None;
            }
            let path: Vec<_> = field
                .projection
                .iter()
                .filter_map(|e| {
                    if let ProjectionElem::Field(f, _) = e {
                        Some(f.index())
                    } else {
                        None
                    }
                })
                .collect();
            if step
                .elaborated_fields
                .keys()
                .chain(step.guarded_fields.keys())
                .any(|other| other.starts_with(&path) || path.starts_with(other))
            {
                return None;
            }
            Some((identify(q)?,i))
        });
        let retained = step.elaborated_fields.iter().find_map(|(path, &block)| {
            let (id, field) = project(path)?;
            if step.guarded_fields.contains_key(path)
                || !self
                    .field_paths(field)?
                    .iter()
                    .all(|&k| self.init.get().contains(k) && !self.uninit.get().contains(k))
            {
                return None;
            }
            Some((id, field, block))
        });
        let Some((id, field, block)) = retained else {
            return conditional();
        };
        if let (Some((skipped,index)), Some(retained)) = (skipped, identify(field)) {
            let moved=self.definitely_moved(c,index,at);
            Some((
                DropDecision::Partial {
                    parts: OpenProduct { moved, skipped, retained },
                },
                block,
            ))
        } else {
            conditional().or(Some((DropDecision::Fields { retained: id }, block)))
        }
    }

    // If there is no separate move path for a struct field, it
    // changes initialization only along with its parent. In that case
    // check the parent bit alone, not its unrelated children.
    fn field_paths(&self, place: Place<'tcx>) -> Option<Vec<MovePathIndex>> {
        match self.md.rev_lookup.find(place.as_ref()) {
            LookupResult::Exact(_) => self.descendants(place),
            LookupResult::Parent(Some(i)) => {
                let parent = self.md.move_paths[i].place;
                (parent.local == place.local
                    && parent.projection.len() < place.projection.len()
                    && place.projection.iter().zip(parent.projection.iter()).all(|(a,b)|
                        matches!((a,b),(ProjectionElem::Field(i,_),ProjectionElem::Field(j,_)) if i==j) ||
                        matches!((a,b),(ProjectionElem::Deref,ProjectionElem::Deref)))
                    && place.projection.iter().enumerate().all(|(i, e)| {
                        matches!(e, ProjectionElem::Field(..))
                            || i == 0
                                && matches!(e, ProjectionElem::Deref)
                                && !parent.projection.is_empty()
                    }))
                .then_some(vec![i])
            }
            _ => None,
        }
    }
    fn field_readable(&self, c: &Compiler<'_, 'tcx>, p: Place<'tcx>) -> Option<()> {
        self.readable_paths(c, p, &self.field_paths(p)?)
    }
    fn readable_paths(&self, c: &Compiler<'_, 'tcx>, p: Place<'tcx>, paths:&[MovePathIndex]) -> Option<()> {
        if p.projection.is_empty(){ return None }
        for (parent,step) in p.iter_projections() {
            if step==ProjectionElem::Deref && parent.ty(c.mir,c.tcx).ty.is_box() &&
                parent.projection.len()+1<p.projection.len(){
                let LookupResult::Exact(i)=self.md.rev_lookup.find(parent) else{return None};
                if !self.init.get().contains(i) || self.uninit.get().contains(i){return None}
                continue
            }
            let ProjectionElem::Field(field, _) = step else {return None};
            let ty=parent.ty(c.mir,c.tcx).ty;
            match ty.kind() {
                ty::Adt(adt, _)
                    if adt.is_struct()
                        && !adt.repr().packed()
                        && adt.non_enum_variant().fields[field]
                            .vis
                            .is_accessible_from(c.mir.source.def_id(), c.tcx) => {}
                ty::Tuple(..) => {}
                _ => return None,
            }
            // An initialized product can contain an expired reference.
            if ty.walk().any(|a| a.as_region().is_some()) {
                return None;
            }
        }
        if paths.is_empty() || paths
            .iter()
            .any(|&i| !self.init.get().contains(i) || self.uninit.get().contains(i))
        {
            return None;
        }
        for k in self.loans.get().iter() {
            let (_, data) = c.bwf.borrow_set.location_map().get_index(k.index())?;
            let q = data.borrowed_place();
            if q.local != p.local || matches!(data.kind(), BorrowKind::Shared) {
                continue;
            }
            // Only the first different field of the same product
            // establishes disjointness. A dereference or index at that
            // position cannot be used to justify a later mismatch.
            let difference=p.projection.iter().zip(q.projection.iter())
                .find(|(a,b)|a!=b);
            if !matches!(difference,Some((ProjectionElem::Field(a,_),ProjectionElem::Field(b,_))) if a!=b) {
                return None;
            }
        }
        Some(())
    }
    fn sibling(&self, c: &Compiler<'_, 'tcx>, p: Place<'tcx>) -> Option<Named> {
        let Some(ProjectionElem::Field(field, _)) = p.projection.first() else {
            return None;
        };
        let count = match c.mir.local_decls[p.local].ty.kind() {
            ty::Adt(adt, _) if adt.is_struct() && adt.did().is_local() => {
                adt.non_enum_variant().fields.len()
            }
            ty::Tuple(fs) => fs.len(),
            _ => return None,
        };
        for i in 0..count {
            if field.index() == i {
                continue;
            }
            let id = PlaceId {
                local: p.local,
                projection: vec![crate::facts::EndProjection::Field(i)],
            };
            let sibling = Self::product_place(c, &id)?;
            if self.field_readable(c, sibling).is_some() {
                return c.named(sibling);
            }
        }
        None
    }
    // Missing initialization and a move are distinct claims. In
    // particular, a downcast path can be uninitialized just because the
    // enum holds a different variant. Require a reaching MoveOut of
    // this path without intervening initialization or storage death.
    fn moved_before(&self, c: &Compiler<'_, 'tcx>, path: MovePathIndex, at: Location) -> bool {
        self.reaching_move(c,path,at,false)
    }
    fn reaching_move(&self, c: &Compiler<'_, 'tcx>, path: MovePathIndex, at: Location, real:bool) -> bool {
        let place = self.md.move_paths[path].place;
        let mut seen = BTreeSet::new();
        let mut todo = vec![at];
        while let Some(end) = todo.pop() {
            if !seen.insert(end) {
                continue;
            }
            for &p in c.prev.get(&end).into_iter().flatten() {
                if real && !c.real_edge(p,end) {continue}
                if self.md.init_loc_map[p].iter().any(|&i| {
                    let q = self.md.move_paths[self.md.inits[i].path].place;
                    q.local == place.local && place.projection.starts_with(q.projection)
                }) {
                    continue;
                }
                if c.mir[p.block].statements.get(p.statement_index).is_some_and(|s|
                    matches!(s.kind,StatementKind::StorageLive(l)|StatementKind::StorageDead(l) if l==place.local)){continue}
                if self.md.loc_map[p]
                    .iter()
                    .any(|&m| self.md.moves[m].path == path)
                {
                    return true;
                }
                todo.push(p)
            }
        }
        false
    }
    // Combining the two phases would hide why a read in an argument
    // is legal. Require a single normal path without another loan of
    // this local at reservation and without any use of its storage
    // between reservation and activation, including nested calls.
    pub(super) fn uncontested(&mut self,c:&Compiler<'_, 'tcx>,p:&Proven)->Option<Location>{
        use rustc_middle::mir::visit::{Visitor,PlaceContext};
        struct Uses(Local,bool);
        impl<'t> Visitor<'t> for Uses {
            fn visit_place(&mut self,place:&Place<'t>,_:PlaceContext,_:Location){
                self.1 |= place.local==self.0 ||
                    place.projection.iter().any(|e|matches!(e,ProjectionElem::Index(i) if i==self.0));
            }
        }
        let Fact::Activate{loan,..}=p.fact() else{return None};
        let (&issue,data)=c.bwf.borrow_set.location_map().get_index(loan.index?)?;
        let activation=match p.domain.witness{
            MarkWitness::Edge(at,_)|MarkWitness::Point(Cut::At(at))=>at,
            _=>return None
        };
        let root=data.borrowed_place().local;
        if loan.issue!=format!("{issue:?}") || root!=loan.source.id.local {return None}
        self.seek(issue,false);
        for k in self.loans.get().iter(){
            if c.bwf.borrow_set.location_map().get_index(k.index())?.1.borrowed_place().local==root{
                return None
            }
        }
        let mut use_of=Uses(root,false);
        let mut q=issue;
        for _ in 0..c.straight(issue,activation)?{
            q=c.next.get(&q)?[0];
            if q==activation{return Some(issue)}
            let block=&c.mir[q.block];
            if let Some(s)=block.statements.get(q.statement_index){
                use_of.visit_statement(s,q)
            }else{
                use_of.visit_terminator(block.terminator(),q)
            }
            if use_of.1{return None}
        }
        None
    }
    // At an open drop a field could have been left empty by construction.
    // Walk all predecessors to the most recent move, refusing any way
    // in without a matching MoveOut. Storage changes and overlapping
    // writes reset the proof even when the parent is now initialized.
    fn definitely_moved(&self,c:&Compiler<'_, 'tcx>,path:MovePathIndex,at:Location)->bool{
        self.moved_on_entries(c,path,at,false)
    }
    fn moved_on_entries(&self,c:&Compiler<'_, 'tcx>,path:MovePathIndex,at:Location,allow_none:bool)->bool{
        self.last_move(c,path,at,allow_none,allow_none)
    }
    fn last_move(&self,c:&Compiler<'_, 'tcx>,path:MovePathIndex,at:Location,real:bool,allow_none:bool)->bool{
        let place=self.md.move_paths[path].place;
        let mut seen=BTreeSet::new();
        let mut todo=vec![at];
        let mut found=false;
        while let Some(q)=todo.pop(){
            if !seen.insert(q){continue}
            if q==rustc_middle::mir::START_BLOCK.start_location(){return false}
            let Some(preds)=c.prev.get(&q).filter(|p|!p.is_empty()) else{return false};
            for &p in preds{
                // Only the Option<String> scope-end proof permits an
                // alternate entry without a move. A switch on this
                // exact slot must have selected its fieldless variant.
                // The runtime claim uses real entries. The separate
                // dropck proof and move-path state still include the
                // compiler's imaginary edges.
                if real && !c.real_edge(p,q){continue}
                if allow_none && matches!(c.single_cue(p,q),
                    Some(Cue::Enum{choice:Choice::Variant(v),source,..})
                        if v=="None" && source==PlaceId::local(place.local)){
                    continue
                }
                if self.md.init_loc_map[p].iter().any(|&i|{
                    let dest=self.md.move_paths[self.md.inits[i].path].place;
                    dest.local==place.local && (dest.projection.starts_with(place.projection)
                        || place.projection.starts_with(dest.projection))
                }) || c.mir[p.block].statements.get(p.statement_index).is_some_and(|s|
                    matches!(s.kind,StatementKind::StorageLive(l)|StatementKind::StorageDead(l) if l==place.local)){
                    return false
                }
                if self.md.loc_map[p].iter().any(|&m|self.md.moves[m].path==path){
                    found=true;
                }else{todo.push(p)}
            }
        }
        found
    }

    // MaybeInitialized is false both for a value moved on every arm
    // and for a bare let set and moved on just one arm. Stop at each
    // reaching MoveOut or at this binding's original StorageLive. No
    // intervening initialization, partial write or death is admissible.
    fn late_move(&self, c: &Compiler<'_, 'tcx>, path: MovePathIndex, run: &[Location]) -> Option<Access> {
        let local = self.md.move_paths[path].place.as_local()?;
        if !scope_exit::returns::bare_let(c.tcx, c.mir, local) { return None; }
        let mut moved = BTreeSet::new();
        let mut empty = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut work = run.to_vec();
        while let Some(at) = work.pop() {
            if !seen.insert(at) { continue; }
            if at == START_BLOCK.start_location() { return None; }
            for &p in c.prev.get(&at)? {
                if !c.real_edge(p, at) || c.mir[p.block].is_cleanup { continue; }
                if let Some(s) = c.mir[p.block].statements.get(p.statement_index) {
                    match s.kind {
                        StatementKind::StorageLive(l) if l == local => {
                            empty.insert(p);
                            continue;
                        }
                        StatementKind::StorageDead(l) if l == local => return None,
                        _ => {}
                    }
                }
                if self.md.init_loc_map[p].iter().any(|&i|
                    self.md.move_paths[self.md.inits[i].path].place.local == local) { return None; }
                if self.md.loc_map[p].iter().any(|&m| self.md.moves[m].path == path) {
                    moved.insert(p);
                } else {
                    work.push(p);
                }
            }
        }
        if empty.is_empty() { return None; }
        if moved.is_empty() { return Some(Access::Unavailable); }
        Some(Access::MovedOrUnassigned {
            moved:moved.into_iter().collect(), unassigned:empty.into_iter().collect(),
        })
    }
    // A reservation permits reads until a path carrying that loan
    // reaches activation. A borrow of a field excludes using the whole, and
    // a borrow of the whole excludes using that field. Siblings and
    // dereferences are deliberately outside this rule.
    fn exclusive(c:&Compiler<'_, 'tcx>, k:usize, at:Location, place:Place<'tcx>)->bool {
        let Some((_,b))=c.bwf.borrow_set.location_map().get_index(k) else{return false};
        let target=b.borrowed_place();
        if target.local!=place.local || !matches!(b.kind(),BorrowKind::Mut{..}) ||
            !place.projection.iter().chain(target.projection.iter()).all(|e|matches!(e,ProjectionElem::Field(..))) ||
            !(target.projection.starts_with(&place.projection) || place.projection.starts_with(&target.projection)){
            return false
        }
        c.continuous(k,at) && c.phase_at(k,at).is_some_and(|p| !p.reserved())
    }

    // A Copy operand alone does not show that the student can still
    // name and read its source. Reuse the stroke check on the normal
    // successor, including loans, subpaths and storage liveness.
    pub(super) fn after_copy(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        source: &Named,
        to: &Destination,
        route: &[Location],
    ) -> Option<Location> {
        let place = Self::product_place(c, &source.id)?;
        let l = place.local;
        let declaration = c.declaration(l)?;
        if !place.projection.iter().all(|e| matches!(e, ProjectionElem::Field(..)))
            || c.question_slots.contains(&l) || c.iterators.contains(&l)
            || c.names.get(&l)? != &crate::expr_visitor_utils::display_text(&declaration.column)
            || !matches!(to, Destination::Call { .. } | Destination::Place(_))
            || matches!(to, Destination::Place(dest) if dest.id.local == l)
            || route.iter().any(|p| c.definitions.get(&l).is_some_and(|defs| defs.contains(p)))
        {
            return None;
        }
        let at = *route.last()?;
        let &[after] = c.next.get(&at)?.as_slice() else { return None };
        if !c.real_edge(at, after) || matches!(c.term(after), Some(TerminatorKind::Return)) {
            return None;
        }
        if matches!(c.mir[after.block].statements.get(after.statement_index).map(|s| &s.kind),
            Some(StatementKind::StorageDead(x)) if *x == l)
        {
            return None;
        }
        let paths = self.field_paths(place)?;
        (self.sample(c, place, &paths, after)? == Access::Read).then_some(after)
    }

    /// `id` is `*w`, or a part of it, and w is not in scope at `at` (in its
    /// scope a local has its storage on every path there). A copy of w can
    /// keep the loan of `*w` alive that long. w's column has ended then: the
    /// column of the borrowed value tells what the loan still limits.
    /// Only for a variable of the source: `&gx` coerced to `&str` borrows
    /// through a temporary, whose end says nothing about gx's column.
    pub(super) fn behind_ended(&mut self, id: &PlaceId, at: Location) -> bool {
        self.dead.seek_before_primary_effect(at);
        id.projection.contains(&crate::facts::EndProjection::Deref)
            && self.dead.body().local_decls[id.local].is_user_variable()
            && self.dead.get().contains(id.local)
    }

    fn sample(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        place: Place<'tcx>,
        paths: &[MovePathIndex],
        at: Location,
    ) -> Option<Access> {
        self.seek(at, false);
        self.dead.seek_before_primary_effect(at);
        if self.dead.get().contains(place.local) {
            return None;
        }
        if paths.iter().all(|&k|self.init.get().contains(k) && !self.uninit.get().contains(k)) &&
            self.loans.get().iter().any(|k|Self::exclusive(c,k.index(),at,place)){
            return Some(Access::ExclusiveLoan)
        }
        if !place.projection.is_empty() {
            // If a field has no separate move path, only the closest
            // ancestor's own bit applies. A sibling cannot deny a read.
            let root = paths[0];
            if self.uninit.get().contains(root) {
                let mut cursor = Some(root);
                while let Some(i) = cursor {
                    if self.moved_before(c, i, at) {
                        return Some(Access::Moved {
                            possible: self.init.get().contains(root),
                        });
                    }
                    cursor = self.md.move_paths[i].parent;
                }
                return Some(Access::Unavailable);
            }
            if self.init.get().contains(root) {
                for &path in &paths[1..] {
                    if self.uninit.get().contains(path) && self.moved_before(c, path, at) {
                        let moved = self.md.move_paths[path].place;
                        let missing = c.named(moved);
                        if !self.init.get().contains(path) && self.definitely_moved(c,path,at){
                            if let Some(part)=missing {return Some(Access::Partial{missing:part,readable:None})}
                        }
                        return Some(Access::PartMoved {
                            missing,
                            readable: None,
                        });
                    }
                }
            }
            self.field_readable(c, place)?;
            if !self.use_regions_live(c,place.local,at) { return None; }
            return Some(Access::Read);
        }
        let l = place.local;
        // This is a static denial of a read, including at a merge
        // where just one predecessor lacks a value. It does not tell
        // the student which route ran or claim the value was moved.
        if self.uninit.get().contains(paths[0]) {
            return Some(if self.moved_before(c, paths[0], at) {
                Access::Moved {
                    possible: self.init.get().contains(paths[0]),
                }
            } else {
                Access::Unavailable
            });
        }
        if !self.init.get().contains(paths[0]) {
            return None;
        }
        let mut missing = false;
        for &child in &paths[1..] {
            if !self.uninit.get().contains(child) {
                continue;
            }
            missing = true;
            if !self.moved_before(c, child, at) {
                continue;
            }
            let p = self.md.move_paths[child].place;
            let possible = self.init.get().contains(child);
            if matches!(&p.projection[..], [ProjectionElem::Deref])
                && c.mir.local_decls[l].ty.is_box()
            {
                return Some(Access::BoxContents { possible });
            }
            let readable = self.sibling(c, p);
            let part = c.named(p);
            if !possible && (matches!(&p.projection[..], [ProjectionElem::Field(..)]) ||
                self.definitely_moved(c,child,at) && part.is_some()) {
                return Some(Access::Partial {
                    missing: part?,
                    readable,
                });
            }
            return Some(Access::PartMoved {
                missing: part,
                readable,
            });
        }
        if missing {
            return None;
        }
        let mut restriction = None;
        for k in self.loans.get().iter() {
            let (_, bd) = c.bwf.borrow_set.location_map().get_index(k.index())?;
            let p = bd.borrowed_place();
            if p.local != l {
                continue;
            }
            match bd.kind() {
                BorrowKind::Mut {kind:MutBorrowKind::Default}
                    if matches!(c.mir.local_decls[l].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
                    && p.projection[..]==[ProjectionElem::Deref] && c.continuous(k.index(),at) => {
                    // Reassignment of the reference slot need not revoke
                    // a loan through its old contents. Require the same
                    // incoming reference at each point of the stroke.
                    if !c.mir.args_iter().any(|x|x==l) || c.definitions.contains_key(&l) || c.exposed.contains(&l) {return None}
                    let holder=bd.assigned_place().as_local().filter(|h|c.definitions.get(h).is_some_and(|d|d.len()==1)).and_then(|h|c.named(Place::from(h)));
                    return Some(Access::Reborrowed{holder});
                }
                BorrowKind::Shared => {
                    // An outstanding shared field borrow doesn't prohibit
                    // reading the enclosing value.
                    if p.projection.is_empty() && c.continuous(k.index(), at) {
                        restriction = Some(Access::SharedLoan)
                    }
                }
                // Exclusive access was tested above for the entire
                // initialized path, including activation. A remaining
                // mutable loan must never fall back to a read.
                _ => return None,
            }
        }
        // Reading a dead reference can require extending a region past
        // another conflicting use. Initialization alone is insufficient.
        if c.mir.local_decls[l]
            .ty
            .walk()
            .any(|a| a.as_region().is_some())
        {
            c.live.seek_after_primary_effect(at);
            if !c.live.get().contains(l) {
                return (!c.mir.local_decls[l].ty.is_ref() && restriction.is_none()).then_some(Access::StoredValue);
            }
        }
        if !self.use_regions_live(c, l, at) {
            return (!c.mir.local_decls[l].ty.is_ref() && restriction.is_none()).then_some(Access::StoredValue);
        }
        Some(restriction.unwrap_or(Access::Read))
    }

    // NLL's use-live transfer for a hypothetical use of a local generates
    // every origin in use_of_var_derefs_origin, even where dropck is
    // allowed to ignore one. If the solved regions already include this
    // point, adding those constraints requires no region to grow.
    fn use_regions_live(&self, c: &Compiler<'_, 'tcx>, l: Local, at: Location) -> bool {
        let Some(uses) = &self.use_origins else { return false };
        uses[l.index()].iter().all(|r| {
            c.raw.regions.get(r).is_some_and(|set| set.contains(&loc(at)))
        })
    }

    // Only adjacent extractions from a single pattern. A programmer
    // can take these same fields on different lines, or leave other
    // fields of a larger tuple in place. Neither is a two-field move.
    fn some_pair(c: &Compiler<'_, 'tcx>, at: Location, q: Place<'tcx>) -> Option<[u32; 5]> {
        let [ProjectionElem::Downcast(_, v), ProjectionElem::Field(payload, pair),
            ProjectionElem::Field(k, _)] = &q.projection[..] else { return None };
        let ty::Adt(adt, _) = c.mir.local_decls[q.local].ty.kind() else { return None };
        if !c.tcx.is_lang_item(adt.variant(*v).def_id, rustc_hir::LangItem::OptionSome)
            || payload.index() != 0 || !matches!(pair.kind(), ty::Tuple(fields) if fields.len() == 2)
        {
            return None;
        }
        let bb = &c.mir[at.block].statements;
        let action = |n: usize| !matches!(bb[n].kind, StatementKind::StorageLive(_) | StatementKind::Nop);
        let (first, last) = match k.index() {
            0 => (at.statement_index, (at.statement_index + 1..bb.len()).find(|&x| action(x))?),
            1 => ((0..at.statement_index).rev().find(|&x| action(x))?, at.statement_index),
            _ => return None,
        };
        let pattern = |n, slot| {
            let (dest, Rvalue::Use(Operand::Move(from))) =
                c.assignment(Location { block: at.block, statement_index: n })? else { return None };
            if from.local != q.local || from.projection.len() != 3 ||
                from.projection[..2] != q.projection[..2] ||
                !matches!(from.projection[2], ProjectionElem::Field(i, _) if i.index() == slot) {
                return None;
            }
            let user = &c.mir.local_decls[dest.as_local()?];
            let LocalInfo::User(BindingForm::Var(var)) = user.local_info() else { return None };
            let s = var.pat_span;
            (!s.is_dummy() && !s.from_expansion()).then_some(s)
        };
        let a = pattern(first, 0)?;
        (a == pattern(last, 1)?).then_some([
            a.lo().0, a.hi().0, at.block.as_u32(), first as u32, last as u32,
        ])
    }

    // A whole-product column may end at the last component move.
    // A move of a projected payload does not consume the binding.
    // Prove the resulting hole at the exact normal successor. The
    // original binding and the moved operand each need a name.
    pub(super) fn taken_part(&mut self,c:&Compiler<'_, 'tcx>,root:&PlaceId,part:&PlaceId,
        at:Location)->Option<(Fact,String)>{
        if !root.projection.is_empty() || !root.contains(part){return None}
        // The renderer has only the owning temporary column here.
        // Its id cannot identify a projected operand. Require exactly
        // one Move in the assignment and the same MoveOut below.
        let temporary = if part == root {
            let (_, Rvalue::Use(Operand::Move(q))) = c.assignment(at)? else {return None};
            if q.local!=root.local || q.projection.is_empty(){return None}
            let def=c.prior(*q,at)?;
            let mut owner=c.literal_product(def,Place::from(q.local))
                .or_else(||c.temporary_result(def,q.local).map(|r|r.0))?;
            if owner.ty!=Category::Value{return None}
            owner.name="this temporary".into();
            // Preserve the producing call on a move dot. The adjacent
            // state stroke describes the temporary itself.
            let moved=c.temporary_subject(at,*q).or_else(||c.temporary_member(*q,&owner))?;
            Some((owner,moved))
        } else {None};
        let part=temporary.as_ref().map_or(part,|(_,q)|&q.id);
        let path=self.md.loc_map[at].iter().find_map(|&m|{
            let path=self.md.moves[m].path;
            (PlaceId::new(c.tcx,self.md.move_paths[path].place)==*part).then_some(path)
        })?;
        let q=self.md.move_paths[path].place;
        if q.projection.iter().any(|e|!matches!(e,ProjectionElem::Field(..)|ProjectionElem::Downcast(..))){
            return None
        }
        if c.tcx.type_is_copy_modulo_regions(c.mir.typing_env(c.tcx),c.tcx.erase_and_anonymize_regions(q.ty(c.mir,c.tcx).ty)){return None}
        let anonymous=temporary.is_some();
        let (place,part)=match temporary {
            Some(pair)=>pair,
            None=>(c.named(Place::from(root.local))?,c.named(q)?),
        };
        let &[after]=c.next.get(&at)?.as_slice() else{return None};
        if !c.real_edge(at,after) || c.prev.get(&after)?.as_slice()!=[at]{return None}
        self.seek(after,false);
        self.dead.seek_before_primary_effect(after);
        if self.dead.get().contains(root.local) || self.init.get().contains(path) ||
            !self.uninit.get().contains(path){return None}
        Some((Fact::PartTaken{place,part,temporary:anonymous,some_pair:Self::some_pair(c,at,q)},
          format!("MoveOut {q:?} at {at:?}; {path:?} definitely uninitialized at {after:?} while storage is live")))
    }

    // This fact concerns the state change. The transfers themselves
    // still belong on the precise field arrows.
    pub fn emptied(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        id: &PlaceId,
        at: Location,
    ) -> Option<(Fact, String)> {
        let root = Self::product_place(c, id)?;
        let place = c.named(root)?;
        let ty = root.ty(c.mir, c.tcx).ty;
        let count = match ty.kind() {
            ty::Adt(d, _) if d.is_struct() && !d.has_dtor(c.tcx) => {
                d.non_enum_variant().fields.len()
            }
            ty::Tuple(fs) => fs.len(),
            _ => return None,
        };
        if count == 0
            || !self.md.loc_map[at].iter().any(|&m| {
                let p = self.md.move_paths[self.md.moves[m].path].place;
                p.local == root.local
                    && p.projection.starts_with(root.projection)
                    && p.projection.len() > root.projection.len()
            })
        {
            return None;
        }
        let &[after] = c.next.get(&at)?.as_slice() else {
            return None;
        };
        if !c.real_edge(at, after) || c.prev.get(&after)?.as_slice() != [at] {
            return None;
        }
        self.seek(after, false);
        self.dead.seek_before_primary_effect(after);
        if self.dead.get().contains(root.local) {
            return None;
        }
        let mut paths = Vec::new();
        let mut work = vec![(root, count)];
        while let Some((base, n)) = work.pop() {
            for i in 0..n {
                let p = Self::product_fields(c, base, &[crate::facts::EndProjection::Field(i)])?;
                let LookupResult::Exact(path) = self.md.rev_lookup.find(p.as_ref()) else {
                    return None;
                };
                if self.uninit.get().contains(path)
                    && !self.init.get().contains(path)
                    && self.moved_before(c, path, after)
                {
                    paths.push(PlaceId::new(c.tcx, p));
                } else {
                    let n = match p.ty(c.mir, c.tcx).ty.kind() {
                        ty::Adt(d, _) if d.is_struct() && !d.has_dtor(c.tcx) => {
                            d.non_enum_variant().fields.len()
                        }
                        ty::Tuple(fs) => fs.len(),
                        _ => return None,
                    };
                    if n == 0 {
                        return None;
                    }
                    work.push((p, n));
                }
            }
        }
        Some((
            Fact::FieldsMoved { place, paths },
            format!("MoveOut at {at:?}, all {count} direct field paths uninitialized at {after:?}"),
        ))
    }

    fn reference_slot(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        place: Place<'tcx>,
        paths: &[MovePathIndex],
        at: Location,
    ) -> Option<Access> {
        if !place.ty(c.mir, c.tcx).ty.is_ref() {
            return None;
        }
        self.seek(at, false);
        self.dead.seek_before_primary_effect(at);
        if self.dead.get().contains(place.local)
            || !paths
                .iter()
                .all(|&i| self.init.get().contains(i) && !self.uninit.get().contains(i))
        {
            return None;
        }
        Some(Access::ReferenceSlot)
    }
    fn sampling_points(
        c: &Compiler<'_, 'tcx>,
        w: &MarkWitness,
    ) -> Option<(BTreeSet<Location>, SpanProof)> {
        if matches!(w,MarkWitness::Point(..)|MarkWitness::Edge(..)) {
            return Self::walk_span(c,w);
        }
        if let Some(points)=c.samples.borrow().get(w) {
            return points.clone();
        }
        let points=Self::walk_span(c,w);
        c.samples.borrow_mut().insert(w.clone(),points.clone());
        points
    }

    fn walk_span(
        c: &Compiler<'_, 'tcx>,
        w: &MarkWitness,
    ) -> Option<(BTreeSet<Location>, SpanProof)> {
        let one = |at| {
            c.reachable.contains(&at).then_some((
                BTreeSet::from([at]),
                SpanProof {
                    samples: 1,
                    filtered: false,
                    cyclic: false,
                },
            ))
        };
        match w {
            MarkWitness::Point(Cut::Before(at)) => one(*at),
            MarkWitness::Point(Cut::AfterNormal(at)) => {
                let [next] = c.next.get(at)?.as_slice() else {
                    return None;
                };
                one(*next)
            }
            MarkWitness::Edge(a, b) if c.real_edge(*a, *b) => one(*b),
            MarkWitness::Span { from, to } if !from.is_empty() && !to.is_empty() => {
                let mut witnesses = Vec::new();
                for &start in from {
                    for &stop in to {
                        witnesses.push(MarkWitness::DrawnSpan {
                            from: start,
                            to: vec![stop],
                            avoid: vec![],
                            arms: vec![],
                        })
                    }
                }
                Self::sampling_points(c, &MarkWitness::Union(witnesses))
            }
            MarkWitness::Union(ws) if !ws.is_empty() => {
                let mut points = BTreeSet::new();
                let mut total = SpanProof {
                    samples: 0,
                    filtered: false,
                    cyclic: false,
                };
                let common_join = ws.iter().all(|w| {
                    matches!(
                        w,
                        MarkWitness::DrawnSpan {
                            from: Cut::OnEdge(..),
                            ..
                        }
                    )
                });
                let mut arrivals = Vec::new();
                if common_join {
                    for witness in ws {
                        let MarkWitness::DrawnSpan {
                            from: Cut::OnEdge(a, b),
                            to,
                            avoid,
                            arms,
                        } = witness
                        else {
                            return None;
                        };
                        if !c.next.get(a)?.contains(b) {
                            return None;
                        }
                        arrivals.push((*b, to.clone(), avoid.clone(), arms.clone()));
                        arrivals.dedup();
                    }
                    if arrivals.len() == 1 {
                        let (b, to, avoid, arms) = arrivals.pop()?;
                        if c.prev.get(&b)?.iter().all(|&a|!c.real_edge(a,b) || ws.iter().any(|w|matches!(w,MarkWitness::DrawnSpan{from:Cut::OnEdge(x,y),..} if (*x,*y)==(a,b)))){
                            return Self::sampling_points(c,&MarkWitness::DrawnSpan{from:Cut::Before(b),to,avoid,arms})
                        }
                    }
                }
                for witness in ws {
                    let (samples, span) = Self::sampling_points(c, witness)?;
                    points.extend(samples);
                    total.filtered |= span.filtered;
                    total.cyclic |= span.cyclic;
                }
                total.samples = points.len();
                Some((points, total))
            }
            MarkWitness::DrawnSpan {
                from,
                to,
                arms,
                avoid,
            } => {
                let start = match *from {
                    Cut::Before(at) => at,
                    Cut::OnEdge(a, b) if c.real_edge(a, b) => b,
                    Cut::AfterNormal(at) => {
                        let [next] = c.next.get(&at)?.as_slice() else {
                            return None;
                        };
                        if !c.real_edge(at, *next) {
                            return None;
                        }
                        *next
                    }
                    _ => return None,
                };
                if !c.reachable.contains(&start) {
                    return None;
                }
                let &[end] = to.as_slice() else { return None };
                let stop = match end {
                    Cut::Before(z) => z,
                    Cut::AfterNormal(p) => {
                        let [z] = c.next.get(&p)?.as_slice() else {
                            return None;
                        };
                        *z
                    }
                    Cut::OnEdge(a, b) if c.real_edge(a, b) => {
                        // A back edge may enter the same header as the
                        // selected arrival. Require the predecessor,
                        // then sample the header using rustc's fixed point.
                        if c.prev.get(&b)?.as_slice() != [a] {
                            let (mut points, mut span) = c.interval(*from, start, a, &[], arms)?;
                            points.insert(b);
                            span.samples = points.len();
                            return Some((points, span));
                        }
                        b
                    }
                    _ => return None,
                };
                if let Some(proof) = c.interval(*from, start, stop, avoid, arms) {
                    return Some(proof);
                }
                // Some strokes span an internal merge boundary. Prove
                // a stronger invariant across the entire corridor,
                // including every intervening lane and every visit.
                // A complete arm witness remains obligatory.
                let (run, mut span) = c.interval(*from, start, stop, &[], arms)?;
                span.filtered = true;
                Some((run, span))
            }
            _ => None,
        }
    }

    // A stroke can cross a conditional refill. Prove a restriction
    // specifically up to definite reinitialization. Require the same
    // move path to be unavailable at the entrance and at the join,
    // a write along the corridor and a definitely restored sample.
    fn refill(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        place: Place<'tcx>,
        paths: &[MovePathIndex],
        run: &BTreeSet<Location>,
        w: &MarkWitness,
    ) -> Option<Access> {
        let (start, end) = match w {
            MarkWitness::DrawnSpan { from, to, .. } => (*from, to),
            MarkWitness::Union(ws) => {
                let MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(_, p),
                    to,
                    ..
                } = ws.first()?
                else {
                    return None;
                };
                if !ws.iter().all(|s|matches!(s,MarkWitness::DrawnSpan{from:Cut::OnEdge(_,q),to:t,..} if q==p && to==t)){return None}
                (Cut::Before(*p), to)
            }
            _ => return None,
        };
        let first = match start {
            Cut::Before(p) | Cut::OnEdge(_, p) => p,
            Cut::AfterNormal(p) => *c.next.get(&p)?.first()?,
            _ => return None,
        };
        let last = match end.as_slice() {
            [Cut::Before(l)] => *l,
            [Cut::OnEdge(a, l)] if c.real_edge(*a, *l) && run.contains(a) => *l,
            _ => return None,
        };
        if !run.contains(&first) || !run.contains(&last) {
            return None;
        }
        for &path in paths {
            let p = self.md.move_paths[path].place;
            if ![first, last].iter().all(|&at| {
                self.seek(at, false);
                self.uninit.get().contains(path) && self.moved_before(c, path, at)
            }) {
                continue;
            }
            if let Cut::OnEdge(a, _) = start {
                self.seek(a, true);
                if !self.uninit.get().contains(path) {
                    continue;
                }
            }
            let mut filled = false;
            let mut store = false;
            for &at in run {
                self.dead.seek_before_primary_effect(at);
                if self.dead.get().contains(place.local) {
                    return None;
                }
                self.seek(at, false);
                if self.uninit.get().contains(path) {
                    if !self.moved_before(c, path, at) {
                        // The implicit drop before a refill also
                        // leaves a slot empty until the assignment.
                        let &[pred] = c.prev.get(&at)?.as_slice() else {
                            return None;
                        };
                        if !matches!(c.term(pred),Some(TerminatorKind::Drop{place:q,replace:true,..}) if p==*q)
                            || c.assignment(at).is_none_or(|(dest, _)| *dest != p)
                        {
                            return None;
                        }
                    }
                } else if self.init.get().contains(path) {
                    filled = true
                } else {
                    return None;
                }
                store |= self.md.init_loc_map[at].iter().any(|&i| {
                    let q = self.md.move_paths[self.md.inits[i].path].place;
                    q.local == p.local && p.projection.starts_with(q.projection)
                })
            }
            if filled && store {
                let partial = path != paths[0];
                return Some(Access::Refilled {
                    part: if partial { c.named(p) } else { None },
                    partial,
                });
            }
        }
        None
    }
    // A vertical segment may run past the switch where a reference
    // stops being used on one edge. A proof just on the surviving
    // edge would then authorize a read on the opposite edge too.
    // Take the union of the MIR corridor and normal exits of compiler
    // operations physically covered by the stroke. Geometry can only
    // add obligations, never establish liveness or select a path.
    pub(super) fn visible_cuts(
        c: &Compiler<'_, 'tcx>,
        rows: &marks::Rows,
    ) -> BTreeMap<usize,BTreeSet<Location>> {
        use crate::row_space::RowOf;
        let mut cuts = BTreeMap::<usize,BTreeSet<Location>>::new();
        for &at in &c.reachable {
            if c.mir[at.block].is_cleanup {continue}
            let span = c.mir.source_info(at).span.source_callsite();
            if span.is_dummy() {continue}
            let Some(&(row,_))=rows.get(&c.tcx.end_row_of(span).0) else {continue};
            for &to in c.next.get(&at).into_iter().flatten() {
                if !c.real_edge(at,to) || c.mir[to.block].is_cleanup {continue}
                let next=c.mir.source_info(to).span.source_callsite();
                if next.is_dummy(){continue}
                let Some(&(entry,_))=rows.get(&c.tcx.row_of(next).0) else {continue};
                // Never sample in the middle of evaluating an expression
                // on the same row. Its temporary loans and the old value
                // being replaced do not describe the next source gap.
                if row<entry {
                    cuts.entry(row).or_default().insert(to);
                    cuts.entry(entry-1).or_default().insert(to);
                }
            }
        }
        cuts
    }

    // A block's implicit result belongs to the *whole* block in MIR.
    // The closing brace, however, is after the preceding statement.
    // Only fill a missing gap when it directly precedes this brace
    // and both sides are on the selected visit, in the same block.
    fn closing_cuts(c:&Compiler<'_, 'tcx>, rows:&marks::Rows,
        run:&BTreeSet<Location>,row:usize)->BTreeSet<Location>{
        use crate::row_space::RowOf;
        let mut cuts=BTreeSet::new();
        for &at in run{
            if c.term(at).is_some(){continue}
            let next=at.successor_within_block();
            if !run.contains(&next){continue}
            let prior=c.mir.source_info(at).span.source_callsite();
            let whole=c.mir.source_info(next).span;
            if whole.from_expansion() || prior.is_dummy() || !whole.contains(prior)
                || prior.hi()>=whole.hi(){continue}
            if rows.get(&c.tcx.end_row_of(prior).0).map(|x|x.0)!=Some(row) ||
                rows.get(&c.tcx.end_row_of(whole).0).map(|x|x.0)!=Some(row+1) {
                continue
            }
            // The preceding operation can be a StorageDead on the
            // *name* of a let binding, far from its semicolon. Require
            // the exact HIR block and its last statement when the MIR
            // assigns the implicit unit result of this block.
            let implicit_unit=||{
                let Some((dest,Rvalue::Use(Operand::Constant(_))))=c.assignment(next) else{return false};
                if !dest.ty(c.mir,c.tcx).ty.is_unit(){return false}
                let owner=c.tcx.local_def_id_to_hir_id(c.mir.source.def_id().expect_local()).owner;
                c.tcx.hir_owner_nodes(owner).nodes.iter().any(|h|{
                    let rustc_hir::Node::Block(block)=h.node else{return false};
                    block.span==whole && block.expr.is_none() && block.stmts.last().is_some_and(|s|
                        !s.span.from_expansion() && s.span.contains(prior) &&
                        rows.get(&c.tcx.end_row_of(s.span).0).map(|x|x.0)==Some(row))
                })
            };
            if c.tcx.sess.source_map().span_to_snippet(whole.with_lo(prior.hi()))
                .is_ok_and(|s|s.trim()=="}" || s.trim().strip_prefix(';').is_some_and(|t|t.trim()=="}"))
                || implicit_unit() {
                cuts.insert(next);
            }
        }
        cuts
    }

    // A source-level move would consume the local. Even when it is
    // available now, the insertion fails if later code uses it. Walk
    // all normal successors, accepting only an implicit whole-value
    // drop or the end of this storage lifetime as a last touch.
    fn final_value(c:&Compiler<'_, 'tcx>,l:Local,points:&BTreeSet<Location>)->bool{
        let mut pending:Vec<_>=points.iter().copied().collect();
        let mut seen=BTreeSet::new();
        while let Some(at)=pending.pop(){
            if !seen.insert(at){continue}
            if c.uses.storage.contains(&(l,at)){continue}
            if c.uses.touches.get(&l).is_some_and(|s|s.contains(&at)){
                if matches!(c.term(at),Some(TerminatorKind::Drop{place,..}) if place.as_local()==Some(l)){
                    continue
                }
                return false
            }
            pending.extend(c.next.get(&at).into_iter().flatten().copied()
                .filter(|&to| c.real_edge(at,to) && !c.mir[to.block].is_cleanup));
        }
        true
    }

    // A move cancels the binding's implicit whole-value drop. Recompute
    // rustc liveness with just these terminators bypassed, retaining
    // every actual use, replacement, and imaginary edge. Require that
    // control cannot revisit an insertion in the same storage lifetime.
    fn last_before_drop(c:&Compiler<'_, 'tcx>, l:Local, points:&BTreeSet<Location>)->bool {
        if points.is_empty(){return false}
        for &start in points {
            let mut seen=BTreeSet::new();
            let mut work=vec![start];
            while let Some(at)=work.pop(){
                if !seen.insert(at) || c.uses.storage.contains(&(l,at)){continue}
                for &next in c.next.get(&at).into_iter().flatten(){
                    if next==start{return false}
                    work.push(next);
                }
            }
        }
        let mut body=c.mir.clone();
        let mut drops=0;
        for data in body.basic_blocks_mut().iter_mut(){
            let term=data.terminator_mut();
            if let TerminatorKind::Drop{place,replace:false,target,..}=term.kind {
                if place.as_local()!=Some(l){continue}
                term.kind=TerminatorKind::Goto{target};
                drops+=1;
            }
        }
        if drops==0{return false}
        let mut live=MaybeLiveLocals.iterate_to_fixpoint(c.tcx,&body,None).into_results_cursor(&body);
        points.iter().all(|&point|{
            live.seek_after_primary_effect(point);
            !live.get().contains(l)
        })
    }

    // A static Drop is a separate obligation even when drop
    // elaboration removes the runtime operation. Mention the use
    // only when rustc says a region is needed for dropping this
    // binding. Structural type names are not evidence of dropck.
    pub(super) fn explain_empty_drops(&self,c:&Compiler<'_, 'tcx>,out:&mut [Proven]){
        scope_exit::explain(c,out);
        let (Some(input),Some(t))=(&c.bwf.input_facts,&c.bwf.location_table) else{return};
        let mut pol=None;
        for p in out{
            let local=match &p.fact{
                Fact::CheckedUse{place,..}=>place.id.local,
                Fact::NoPayload{subject,..}=>subject.local,
                _=>continue,
            };
            let MarkWitness::Point(Cut::At(at))=p.domain.witness else{continue};
            let regions=input.drop_of_var_derefs_origin.iter().filter_map(|&(l,r)|
                (l==local).then_some(r.as_u32())).collect::<Vec<_>>();
            if !regions.is_empty() && input.var_dropped_at.iter().any(|&(x,i)|x==local && t.to_location(i)==at){
                let live=pol.get_or_insert_with(||crate::portable::full_polonius(c.mir.source.def_id(),input));
                if live.var_drop_live_on_entry.get(&t.start_index(at)).is_some_and(|ls|ls.contains(&local)){
                    p.execution.drop_regions=regions;
                }
            }
            if !matches!(&p.fact,Fact::NoPayload{subject,boxed:false,variant:None,known:None,..}
                if subject.projection.is_empty()) || c.exposed.contains(&local){continue}
            let ty::Adt(adt,args)=c.mir.local_decls[local].ty.kind() else{continue};
            if Some(adt.did())!=c.tcx.lang_items().option_type() ||
                !args.type_at(0).ty_adt_def().is_some_and(|d|c.tcx.is_lang_item(d.did(),rustc_hir::LangItem::String)){continue}
            let Some(paths)=self.paths(local) else{continue};
            p.execution.moved_string=paths.into_iter().any(|path|{
                let q=self.md.move_paths[path].place;
                matches!(q.projection[..],[ProjectionElem::Downcast(_,v),ProjectionElem::Field(f,_)]
                    if f.index()==0 && adt.variant(v).name.as_str()=="Some") && self.moved_on_entries(c,path,at,true)
            });
        }
    }

    // A loan can outlive a diverging call and the invocation of a
    // destructor during cleanup. Never attach it to the call edge
    // itself. Check BORROWS and the inferred region at both cuts.
    pub(super) fn cleanup_limits(&mut self,c:&Compiler<'_, 'tcx>,out:&mut [Proven]){
        for p in out{
            let Fact::Drop{place,decision:DropDecision::Unwind{cleanup,..},flag:false,..}=p.fact() else{continue};
            let &[call,at]=p.route.as_slice() else{continue};
            if !c.diverging(call,at) || cleanup.entry!=loc(at) || at.statement_index!=0{continue}
            let Some(TerminatorKind::Drop{place:root,replace:false,target,..})=c.term(at) else{continue};
            if place.id!=PlaceId::new(c.tcx,*root) || !c.mir[*target].is_cleanup{continue}
            let after=target.start_location();
            let mut matches=vec![];
            for (k,(&issue,bd)) in c.bwf.borrow_set.location_map().iter().enumerate(){
                if !self.in_scope(k,at,false) || !self.in_scope(k,at,true) || self.in_scope(k,after,false){continue}
                let Some(loan)=c.at_issue(issue) else{continue};
                if loan.index!=Some(k) || !c.continuous(k,call) || loan.region!=bd.region().as_u32()
                    || !loan.source.id.projection.is_empty() || !c.names.contains_key(&loan.source.id.local)
                    || c.raw.killed.contains(&(k as u32,loc(call))) || c.raw.killed.contains(&(k as u32,loc(at)))
                    || !c.raw.regions.get(&loan.region).is_some_and(|r|r.contains(&loc(at)) && !r.contains(&loc(after))){continue}
                matches.push(loan);
            }
            if matches.len()!=1{continue}
            p.execution.cleanup_end=Some((matches.pop().unwrap(),format!("{at:?}"),format!("{after:?}")));
            let (e,b)=templates::render(p);
            if e.split_whitespace().count()>25 || b.split_whitespace().count()>25{
                p.execution.cleanup_end=None
            }else{
                p.evidence.push_str(&format!(" | BORROWS and region end on cleanup {at:?} -> {after:?}"));
            }
        }
    }

    pub(super) fn explain_cleanup(&mut self,c:&Compiler<'_, 'tcx>,out:&mut [Proven]){
        let (Some(input),Some(t))=(&c.bwf.input_facts,&c.bwf.location_table) else{return};
        if input.drop_of_var_derefs_origin.is_empty(){return}
        let holders=input.var_dropped_at.iter().filter_map(|&(l,p)|{
            let at=t.to_location(p);
            (c.mir[at.block].is_cleanup && input.drop_of_var_derefs_origin.iter().any(|(v,_)|*v==l) &&
                c.names.contains_key(&l)).then_some(l)
        }).collect::<BTreeSet<_>>();
        if holders.is_empty(){return}
        let mut full=None;
        let mut solved=BTreeMap::new();
        for proof in out{
            let Fact::Access{access:Access::SharedLoan|Access::ExclusiveLoan,place,cleanup_holder,..}=&mut proof.fact else{continue};
            let MarkWitness::DrawnSpan{to,..}=&proof.domain.witness else{continue};
            let [Cut::Before(at)]=to.as_slice() else{continue};
            let point=t.start_index(*at);
            let pol=full.get_or_insert_with(||crate::portable::full_polonius(c.mir.source.def_id(),input));
            let Some(active)=pol.loan_live_at.get(&point) else{continue};
            for &l in &holders {
                if !pol.var_drop_live_on_entry.get(&point).is_some_and(|live|live.contains(&l)){continue}
                let Some(named)=c.named(Place::from(l)) else{continue};
                for &idx in active{
                    let Some((_,loan))=c.bwf.borrow_set.location_map().get_index(idx.index()) else{continue};
                    if PlaceId::new(c.tcx,loan.borrowed_place())!=place.id ||
                        !self.in_scope(idx.index(),*at,false){continue}
                    let reaches=input.drop_of_var_derefs_origin.iter().any(|(local,origin)| *local==l &&
                        pol.origin_contains_loan_at.get(&point).and_then(|m|m.get(origin)).is_some_and(|s|s.contains(&idx)));
                    if !reaches{continue}
                    let without=solved.entry(l).or_insert_with(||{
                        use polonius_engine::{Algorithm, Output};
                        let mut reduced=crate::loan_flow::in_full(input);
                        reduced.var_dropped_at.retain(|&(v,k)|v!=l || !c.mir[t.to_location(k).block].is_cleanup);
                        Output::compute(&reduced,Algorithm::Naive,true)
                    });
                    if without.loan_live_at.get(&point).is_some_and(|set|set.contains(&idx)){continue}
                    *cleanup_holder=Some(named.clone());
                    proof.evidence.push_str(&format!("; {idx:?} at {at:?} in drop-live {l:?}, absent without its cleanup drops"));
                }
            }
        }
    }

    // A sample gives one unavailable child. Once a second field moves,
    // it may be that second child which the next sample visits first.
    // Intersect the actual MovePaths instead of comparing the two
    // representatives. Include the source cuts outside a filtered run.
    fn common_moved_field(
        &mut self, c:&Compiler<'_, 'tcx>, p:&mut Proven, lo:usize, hi:usize,
        rows:&marks::Rows,cuts:&BTreeMap<usize,BTreeSet<Location>>,
    ) {
        use crate::row_space::RowOf;
        let Fact::Access{place,access:Access::PartMoved{missing,readable},..}=&p.fact else{return};
        let Some(exact)=Self::product_place(c,&place.id) else{return};
        let Some(paths)=self.field_paths(exact) else{return};
        let Some((mut run,_))=Self::sampling_points(c,&p.domain.witness) else{return};
        if run.is_empty(){return}
        // The closing brace is also used by MIR for the implicit else
        // and for drops following an earlier return. An edge that skips
        // this entire source interval is not an extra visit. Never
        // discard a point of the actual selected MIR run.
        for (&row,points) in cuts.range(lo..hi){
            for &at in points {
                if run.contains(&at){continue}
                let later=|x|rows.get(&c.tcx.row_of(c.mir.source_info(x).span.source_callsite()).0)
                    .is_some_and(|&(start,_)|start>=hi);
                let skips=row+1==hi && later(at) && c.prev.get(&at).is_some_and(|ps|
                    ps.iter().all(|&q|!c.real_edge(q,at) ||
                        rows.get(&c.tcx.end_row_of(c.mir.source_info(q).span.source_callsite()).0)
                            .is_some_and(|&(end,_)|end<lo)));
                // A source extent alone cannot exclude a route.
                // Also require MIR disjointness in both directions.
                let connected=|forward:bool|{
                    let mut work=vec![at];
                    let mut seen=BTreeSet::new();
                    while let Some(q)=work.pop(){
                        if run.contains(&q){return true}
                        if !seen.insert(q){continue}
                        if forward{
                            work.extend(c.next.get(&q).into_iter().flatten().copied()
                                .filter(|&z|c.real_edge(q,z) && !c.mir[z.block].is_cleanup))
                        }else{
                            work.extend(c.prev.get(&q).into_iter().flatten().copied()
                                .filter(|&z|c.real_edge(z,q) && !c.mir[z.block].is_cleanup))
                        }
                    }
                    false
                };
                if !skips || connected(true) || connected(false){run.insert(at);}
            }
        }
        // Keep borrowck's own partial-move classification if a
        // false edge contributes or the rendered interval is a strict
        // subset of the trace. The runtime detail is separate.
        let mut candidates=paths[1..].to_vec();
        candidates.sort_by_key(|&k|missing.as_ref().is_none_or(|x|
            PlaceId::new(c.tcx,self.md.move_paths[k].place)!=x.id));
        for k in candidates{
            let field=self.md.move_paths[k].place;
            if !field.projection.starts_with(exact.projection) ||
                field.projection.len()==exact.projection.len() ||
                !Self::component_path(c,field,false){continue}
            let Some(part)=c.named(field) else{continue};
            let on_trace=run.iter().all(|&at|self.moved_in_execution(c,k,at));
            if !on_trace && !self.moved_on_stroke(c,k,&run,lo,hi,rows,cuts){continue}
            if let Fact::Access{readable_fields,..}=&p.fact{
                if readable_fields.iter().any(|r|r.id.contains(&part.id)||part.id.contains(&r.id)){continue}
            }
            if on_trace && run.iter().all(|&at|{
                self.seek(at,false);
                !self.init.get().contains(k) && self.definitely_moved(c,k,at)
            }){
                p.evidence.push_str(&format!("; {field:?} moved on all entries to {} cuts",run.len()));
                let new=Access::Partial{missing:part,readable:readable.clone()};
                if let Fact::Access{access,..}=&mut p.fact{*access=new}
            }else{
                p.evidence.push_str(&format!("; {field:?} moved on all real entries on L{lo}-{hi}, entire trace: {on_trace}"));
                p.execution.real_partial=Some(part);
            }
            return
        }
    }

    // rustc builds a distinct MovePath for each destructured array
    // index. A named singleton selected during sampling does not imply
    // that all other elements remain present. Require a MoveOut on every
    // incoming history and absence on every cut for each name we list.
    fn moved_elements(&mut self,c:&Compiler<'_, 'tcx>,p:&mut Proven){
        use crate::facts::EndProjection::ConstantIndex;
        let Fact::Access{place,access:Access::Partial{missing,..},..}=p.fact() else{return};
        let Some((ConstantIndex{..},parent))=missing.id.projection.split_last() else{return};
        let Some(exact)=Self::product_place(c,&place.id) else{return};
        let Some(paths)=self.field_paths(exact) else{return};
        let Some((run,_))=Self::sampling_points(c,&p.domain.witness) else{return};
        if run.is_empty(){return}
        let mut names=Vec::new();
        for k in paths {
            let raw=self.md.move_paths[k].place;
            let id=PlaceId::new(c.tcx,raw);
            if !matches!(id.projection.split_last(),Some((ConstantIndex{..},rest)) if rest==parent){continue}
            if run.iter().all(|&at|{
                self.seek(at,false);
                self.uninit.get().contains(k) && !self.init.get().contains(k) && self.definitely_moved(c,k,at)
            }){
                if let Some(n)=c.named(raw){names.push(n)}
            }
        }
        names.sort_by(|a,b|a.id.cmp(&b.id));
        names.dedup_by(|a,b|a.id==b.id);
        if names.len()>1 && names.contains(missing){
            p.evidence.push_str(&format!("; definite index moves at every sample: {names:?}"));
            p.execution.moved_elements=names;
        }
    }

    // A branch can lead to a move without forcing it. In that case
    // do not claim a right throughout the entire parent stroke. Prove
    // it at the source transition itself, including all incoming visits.
    fn field_at_gap(&mut self,c:&Compiler<'_, 'tcx>,p:&mut Proven,lo:usize,hi:usize,
        rows:&marks::Rows,cuts:&BTreeMap<usize,BTreeSet<Location>>){
        use crate::row_space::RowOf;
        let Fact::Access{place,readable_fields,..}=p.fact() else{return};
        if !place.id.projection.is_empty() || hi<=lo {return}
        let Some((run,_))=Self::sampling_points(c,&p.domain.witness) else{return};
        let local=place.id.local;
        let count=match c.mir.local_decls[local].ty.kind(){
            ty::Adt(d,_) if d.is_struct() && d.did().is_local()=>d.non_enum_variant().fields.len(),
            ty::Tuple(fields)=>fields.len(),
            _=>return,
        };
        let line=|at:Location|{
            let s=c.mir.source_info(at).span;
            if s.is_dummy() || s.from_expansion(){return None}
            rows.get(&c.tcx.row_of(s).0).map(|r|r.0)
        };
        let mut entry=BTreeSet::new();
        let mut stores=BTreeMap::new();
        for &at in &run{
            if line(at)==Some(lo+1) && c.prev.get(&at).is_some_and(|preds|
                preds.iter().any(|&q|c.real_edge(q,at) && line(q).is_some_and(|x|x<=lo))){
                entry.insert(at);
            }
            if line(at)==Some(lo){
                if let Some((dest,_))=c.assignment(at){
                    if dest.local==local && matches!(dest.projection[..],[ProjectionElem::Field(..)]){
                        let next=at.successor_within_block();
                        if run.contains(&next) && c.normal_step(at,next){
                            stores.entry(PlaceId::new(c.tcx,*dest)).or_insert_with(BTreeSet::new).insert(next);
                        }
                    }
                }
            }
        }
        let ordinary=cuts.get(&lo);
        let mut additions=Vec::new();
        let mut after=false;
        let mut evidence=String::new();
        for i in 0..count{
            let Some(field)=Self::product_fields(c,Place::from(local),&[crate::facts::EndProjection::Field(i)]) else{continue};
            let Some(name)=c.named(field) else{continue};
            if readable_fields.contains(&name){continue}
            let sites=if let Some(s)=stores.get(&name.id){
                if !additions.is_empty() && !after {continue}
                s
            }else{
                if entry.is_empty() || after {continue}
                // The straight, single-cut case has a stronger proof
                // above. Do not substitute the arm proof for that case.
                if hi==lo+1 && ordinary==Some(&entry) &&
                    !run.iter().any(|&q|c.next[&q].iter().filter(|&&z|c.real_edge(q,z)).count()>1){continue}
                &entry
            };
            if sites.iter().all(|&at|{
                self.seek(at,false);
                self.field_readable(c,field).is_some()
            }){
                after=stores.contains_key(&name.id);
                evidence.push_str(&format!("; {} at {:?} (post-store: {after})",name.name,sites));
                additions.push(name);
            }
        }
        if !after && !entry.is_empty() {
            let mut ready=vec![];
            self.readable_components(c,Place::from(local),&entry,&mut ready);
            for named in ready{
                if readable_fields.iter().chain(&additions).any(|x|x.id.contains(&named.id) || named.id.contains(&x.id)){continue}
                if named.id.projection.len()<2 {continue}
                evidence.push_str(&format!("; {} at nested entry {entry:?}",named.name));
                additions.push(named);
            }
        }
        if !additions.is_empty(){
            p.evidence.push_str(&evidence);
            p.execution.field_gap=Some((if after{lo}else{lo+1},after,additions));
        }
    }

    fn readable_before_move(&mut self,c:&Compiler<'_, 'tcx>,p:&mut Proven,lo:usize,hi:usize,
        rows:&marks::Rows,cuts:&BTreeMap<usize,BTreeSet<Location>>){
        use crate::row_space::RowOf;
        let Fact::Access{place,readable_fields,..}=&mut p.fact else{return};
        let Some(root)=Self::product_place(c,&place.id) else{return};
        // A join may supply two traces with the very same continuation.
        // A later MoveOut on that continuation doesn't describe the
        // preceding gap. Recheck the whole gap, including any cycles,
        // before adding a restored field to the readable set.
        if let MarkWitness::Union(legs) = &p.domain.witness {
            let mut join = None;
            for leg in legs {
                let MarkWitness::DrawnSpan { from: Cut::OnEdge(a, b), .. } = leg else { return };
                if !c.real_edge(*a, *b) || join.replace(*b).is_some_and(|q| q != *b) { return }
            }
            let Some((run, _)) = Self::sampling_points(c, &p.domain.witness) else { return };
            let Some(points) = Self::gap_trace(c, &run, lo, hi, rows, cuts) else { return };
            let mut now = Vec::new();
            self.readable_components(c, root, &points, &mut now);
            for field in now {
                if readable_fields.iter().any(|n| n.id.contains(&field.id)) { continue }
                p.evidence.push_str(&format!("; {} readable at {points:?} after join {join:?}", field.name));
                readable_fields.retain(|n| !field.id.contains(&n.id));
                readable_fields.push(field);
            }
            readable_fields.sort_by(|a,b|a.id.cmp(&b.id));
            return;
        }
        let MarkWitness::DrawnSpan{from,..}=&p.domain.witness else{return};
        let start=match *from{
            Cut::Before(at)|Cut::OnEdge(_,at)=>at,
            Cut::AfterNormal(at)=>at.successor_within_block(),
            _=>return,
        };
        let Some((run,_))=Self::sampling_points(c,&p.domain.witness) else{return};
        // A rendered segment can end before the underlying MIR trace
        // ends. Intersect the entire visible range with the trace. Never
        // project a later move backwards over an earlier readable field.
        let mut sites=BTreeSet::new();
        for line in lo..hi {
            let Some(cut)=cuts.get(&line) else{return};
            sites.extend(cut.iter().copied());
        }
        if sites.is_empty(){return}
        for &at in &run{
            let span=c.mir.source_info(at).span;
            if span.from_expansion() || span.is_dummy(){continue}
            let Some(&(move_line,_))=rows.get(&c.tcx.row_of(span).0) else{continue};
            if move_line<hi{continue}
            for &m in &self.md.loc_map[at]{
                let moved=self.md.move_paths[self.md.moves[m].path].place;
                if moved.local!=root.local || !moved.projection.starts_with(root.projection) ||
                   moved.projection.len()<=root.projection.len() || c.run(start,at).is_none(){continue}
                let prefix=run.iter().copied().filter(|&x|c.run(start,x).is_some() && c.run(x,at).is_some()).collect::<BTreeSet<_>>();
                if !sites.is_subset(&prefix) {continue}
                // A move of o.i.y can end an interval on which o.i
                // is already unavailable but o.i.y is still readable.
                let mut available=vec![];
                self.readable_components(c,root,&prefix,&mut available);
                let taken=PlaceId::new(c.tcx,moved);
                for name in available{
                    if !name.id.contains(&taken) || readable_fields.iter().any(|x|x.id.contains(&name.id)){continue}
                    p.evidence.push_str(&format!("; {} readable at {sites:?} before MoveOut {m:?} on L{move_line}",name.name));
                    readable_fields.retain(|x|!name.id.contains(&x.id));
                    readable_fields.push(name);
                }
            }
        }
        readable_fields.sort_by(|a,b|a.id.cmp(&b.id));
    }

    pub(super) fn visible_permissions(
        &mut self, c:&mut Compiler<'_, 'tcx>, proofs:&mut Vec<Proven>,
        nodes:&[roxmltree::Node<'_, '_>], rows:&marks::Rows, gaps:&mut Vec<Value>,
    ) {
        let cuts = Self::visible_cuts(c,rows);
        let loops=c.loop_boundaries(rows);
        let mut solved=None;
        let mut carrier_absent=BTreeMap::new();
        proofs.retain_mut(|p|{
            if let Some(&node)=nodes.get(p.node) {
                if self.resolve_arrival(c,p,node,rows).is_some(){return true}
                if self.denied_break(c,p,node,&loops).is_some(){return true}
            }
            let Fact::Access{place,access,holder:borrower,owned_type,copy,gap,..}=&mut p.fact else{return true};
            let Some(node)=nodes.get(p.node) else{return false};
            let line=|key|node.attribute(key)?.parse::<usize>().ok();
            let (Some(lo),Some(hi))=(line("data-rv-line"),line("data-rv-line-end")) else{return false};
            if let MarkWitness::DrawnSpan{from,to,..}=&p.domain.witness {
                // A folded match inside a loop can leave the *exit*
                // as the only site on the trunk. The last in-loop
                // source gap precedes every ordinary back edge, not
                // the site reached via break. Bind a separate union
                // of latch witnesses for it.
                // The drawn exit can share the latch's rows. On an
                // ordinary stroke require an actual route from the
                // visible gap back to this header. A continue earlier
                // in the body need not visit this gap at all.
                if let Some((_,_,head))=loops.iter().find(|(a,b,head)| {
                    *a<=lo && lo<hi && *b==hi && c.beyond_loop(*head,from.at()) &&
                        to.iter().all(|cut|c.beyond_loop(*head,cut.at())) &&
                        match node.attribute("data-rv-rule") {
                            Some("loop_exit" | "break_port") | None => false,
                            Some(rule) if rule.split_whitespace().any(|word|word=="latch") => true,
                            Some(_) => cuts.get(&lo).is_some_and(|run|run.iter().any(|&q|
                                c.mir.basic_blocks.dominators().dominates(head.block,q.block) &&
                                c.repeats_test(*head,q))),
                        }
                }){
                    let head=*head;
                    let dom=c.mir.basic_blocks.dominators();
                    let backs=c.prev[&head].iter().copied().filter(|&at|c.real_edge(at,head) &&
                        c.reachable.contains(&at) && !c.mir[at.block].is_cleanup &&
                        dom.dominates(head.block,at.block)).collect::<BTreeSet<_>>();
                    let Some(exact)=Self::product_place(c,&place.id) else{return false};
                    let Some(paths)=self.field_paths(exact) else{return false};
                    if backs.is_empty() || !backs.iter().all(|&at|{
                        if !matches!(c.term(at),Some(TerminatorKind::Goto{target}) if *target==head.block){return false}
                        self.seek(at,true);
                        self.dead.seek_after_primary_effect(at);
                        !self.dead.get().contains(exact.local) &&
                            paths.iter().all(|&i|self.init.get().contains(i) && !self.uninit.get().contains(i))
                    }){
                        gaps.push(json!({"reason":"loop latch needs a distinct account","node":p.node,"head":format!("{head:?}")}));
                        return false
                    }
                    p.domain.witness=MarkWitness::Union(backs.iter().map(|&a|MarkWitness::Edge(a,head)).collect());
                    p.evidence=format!("Gotos {backs:?} to {head:?} all leave {:?} and its fields initialized",place.id);
                    *access=Access::LoopBack{head:head.block.index()};
                    if let Fact::Access{span,readable_fields,..}=&mut p.fact{
                        *span=SpanProof{samples:backs.len(),filtered:true,cyclic:true};
                        readable_fields.clear();
                    }
                    return true
                }
                if let Some((_,_,head))=loops.iter().find(|(a,b,head)| {
                    *a<=lo && lo<=*b && *b<hi && c.beyond_loop(*head,from.at()) &&
                        to.iter().all(|cut|c.beyond_loop(*head,cut.at()))
                }) {
                    // The first non-repeating edge can be well inside
                    // the last pass. Require a sample actually reached
                    // through a break of this loop, on the same stroke.
                    let Some(at)=Self::sampling_points(c,&p.domain.witness)
                        .and_then(|(run,_)|c.after_break(*head,&run)) else{
                        gaps.push(json!({"reason":"no proved sample after this loop","node":p.node,"head":format!("{head:?}")}));
                        return false
                    };
                    p.cue=Some(Cue::LoopExit{repeat:format!("{head:?}"),operation:format!("{at:?}")});
                }
            }
            // The same physical stroke can outlast a field's independent
            // MoveOut. At the gap immediately before that operation,
            // retain every field then readable. Require each intervening
            // point on the unique prefix and every alternate row cut.
            if let Access::Refilled{partial:true,part:Some(name)}=access{
                let Some(k)=self.field_paths(Place::from(name.id.local)).and_then(|paths|
                    paths.into_iter().find(|&k|PlaceId::new(c.tcx,self.md.move_paths[k].place)==name.id &&
                        Self::component_path(c,self.md.move_paths[k].place,false))) else{return true};
                let field=self.md.move_paths[k].place;
                if let Some((run,_))=Self::sampling_points(c,&p.domain.witness){
                    if self.moved_on_stroke(c,k,&run,lo,hi,rows,&cuts){
                        p.execution.real_partial=Some(name.clone());
                        p.evidence.push_str(&format!("; {field:?} moved before every L{lo}-{hi} gap ahead of refill"));
                    }
                }
                return true
            }
            if hi>lo && matches!(access,Access::Partial{..}|Access::PartMoved{..}){
                self.common_moved_field(c,p,lo,hi,rows,&cuts);
                let trunk=node.attribute("data-rv-kind")==Some("line") && node.attribute("data-rv-leg").is_none_or(str::is_empty);
                if trunk { self.possible_child(c,p,lo,hi,&cuts); }
                self.moved_elements(c,p);
                self.readable_before_move(c,p,lo,hi,rows,&cuts);
                // A filtered trace can follow the successful let-else
                // edge while the visible row executes in the else block.
                // Check every field promise at the source gaps as well.
                if let Fact::Access{readable_fields,..}=&mut p.fact {
                    readable_fields.retain(|name|{
                        let Some(field)=Self::product_place(c,&name.id) else{return false};
                        cuts.range(lo..hi).all(|(_,points)|points.iter().all(|&at|{
                            self.seek(at,false);
                            self.field_readable(c,field).is_some()
                        }))
                    });
                }
                self.field_at_gap(c,p,lo,hi,rows,&cuts);
                self.field_group(c,p,lo,hi,rows,&cuts);
                if trunk {
                    self.closing_move(c, p, lo, hi, rows);
                    if let Some((mut run,_))=Self::sampling_points(c,&p.domain.witness){
                        // A stroke may have an earlier MIR start
                        // before the conditional. Require every
                        // visit to all gaps and intervening cuts.
                        if let Some(gaps)=Self::gap_trace(c,&run,lo,hi,rows,&cuts) {
                            self.mixed_fields(c,p,&gaps);
                        }else{
                            for (_,points) in cuts.range(lo..hi){run.extend(points)}
                            self.mixed_fields(c,p,&run);
                        }
                    }
                }
                return true
            }
            if !(matches!(access,Access::ReferenceSlot) && place.ty==Category::MutRef) && !matches!(access,Access::Read|Access::SharedLoan|Access::SharedDuring|Access::ExclusiveLoan|Access::Reborrowed{..}) {return true}
            let Some(exact)=Self::product_place(c,&place.id) else{return false};
            let Some(paths)=self.field_paths(exact) else{return false};
            let mut count=0;
            let mut holder=false;
            let mut borrowed=false;
            let mut extra_sites=BTreeSet::new();
            if matches!(access,Access::Read) && place.ty!=Category::Value &&
                cuts.range(lo.min(hi)..lo.max(hi)).next().is_none() {
                holder = true;
            }
            for (_,sites) in cuts.range(lo.min(hi)..lo.max(hi)) {
                for &at in sites {
                    count+=1;
                    extra_sites.insert(at);
                    let sample=self.sample(c,exact,&paths,at);
                    borrowed |= matches!(sample,Some(Access::SharedLoan));
                    if matches!(access,Access::ReferenceSlot) {
                        if self.reference_slot(c,exact,&paths,at).is_none(){return true}
                        continue
                    }
                    if sample.as_ref()==Some(access) || matches!((&*access,&sample),
                        (Access::Read|Access::SharedDuring,Some(Access::Read|Access::SharedLoan))) {continue}
                    if matches!(access,Access::Read) && self.reference_slot(c,exact,&paths,at).is_some() {
                        holder=true;
                        continue;
                    }
                    gaps.push(json!({"reason":"access changes across drawn rows","node":p.node,"at":format!("{at:?}"),"prior":access,"sample":sample}));
                    return false;
                }
            }
            if holder { *access=Access::ReferenceSlot; }
            let l=exact.local;
            p.execution.mutable_owner=place.ty==Category::Value &&
                c.mir.local_decls[l].mutability.is_mut();
            // Borrowing *r does not borrow r's storage. The read proof
            // for r alone therefore cannot describe the restriction on
            // *r. Prove a continuous immutable reborrow of that exact
            // target, in the interval and at all extra row boundaries.
            if exact.projection.is_empty() && matches!(access,Access::Read|Access::ReferenceSlot)
                && matches!(c.mir.local_decls[l].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
                && !c.exposed.contains(&l) {
                if let Some((mut run,_))=Self::sampling_points(c,&p.domain.witness){
                    // For a fork, the physical gap also covers the
                    // opposite leg. Keep its read and region checks.
                    // A more specific restriction needs a whole path
                    // heading and the OTHER target of the very switch.
                    let selection=(||{
                        let MarkWitness::DrawnSpan{from:Cut::OnEdge(a,b),..}=p.domain.witness else{return None};
                        let Some(TerminatorKind::SwitchInt{..})=c.term(a) else{return None};
                        if !c.real_edge(a,b) || c.branch(b)!=Some((a,b)) || p.cue.is_some(){return None}
                        let prior=c.prerequisites(a)?;
                        let cue=c.cue(a,b).and_then(|last|c.full_cue(&prior,(a,b),last))
                            .unwrap_or_else(||Cue::Route{choices:prior.iter().copied().chain([(a,b)])
                                .map(|(x,y)|(format!("{x:?}"),format!("{y:?}"))).collect()});
                        Some((a,b,cue))
                    })();
                    let mut selected=false;
                    for &at in &extra_sites{
                        if !run.contains(&at) && selection.as_ref().is_some_and(|(a,b,_)|
                            c.branch(at).is_some_and(|(test,leg)|test==*a && leg!=*b && c.real_edge(test,leg))){
                            selected=true;
                        }else{
                            run.insert(at);
                        }
                    }
                    if let Some(first)=run.first(){
                        self.loans.seek_before_primary_effect(*first);
                        let keys=self.loans.get().iter().collect::<Vec<_>>();
                        for k in keys{
                            let Some((_,q))=c.bwf.borrow_set.location_map().get_index(k.index()) else{continue};
                            let base=q.borrowed_place();
                            if base.local!=l || base.projection[..]!=[ProjectionElem::Deref] ||
                                !matches!(q.kind(),BorrowKind::Shared){continue}
                            let issue=q.reserve_location();
                            let binding=c.unique_reference(l,issue);
                            let stable=c.mir.args_iter().any(|a|a==l) && !c.definitions.contains_key(&l);
                            if run.iter().all(|&at|{
                                self.loans.seek_before_primary_effect(at);
                                (stable || binding.is_some() && c.unique_reference(l,at)==binding) &&
                                    self.loans.get().contains(k) && c.continuous(k.index(),at)
                            }){
                                if selected{
                                    let Some((a,b,cue))=selection.clone() else{return false};
                                    p.arm=Some((a,b));
                                    p.cue=Some(cue);
                                }
                                p.execution.shared_target=Some(k.index());
                                p.evidence.push_str(&format!("; immutable reborrow bw{} at {issue:?} on {:?}",k.index(),p.arm));
                                break
                            }
                        }
                    }
                    // A later merge can end the restriction. State an
                    // explicitly entry-only fact for this leg when
                    // the continuous proof does not hold.
                    if let Some((a,b,cue))=selection.filter(|(_,b,_)|
                        p.execution.shared_target.is_none() && run.contains(b)
                        && c.mir.args_iter().any(|a|a==l) && !c.definitions.contains_key(&l)){
                        self.loans.seek_before_primary_effect(b);
                        for k in self.loans.get().iter(){
                            let Some((_,q))=c.bwf.borrow_set.location_map().get_index(k.index()) else{continue};
                            let base=q.borrowed_place();
                            if base.local==l && base.projection[..]==[ProjectionElem::Deref] &&
                                matches!(q.kind(),BorrowKind::Shared) && c.continuous(k.index(),b){
                                p.arm=Some((a,b));
                                p.cue=Some(cue);
                                p.execution.shared_target=Some(k.index());
                                p.execution.reborrow_entry=Some(b);
                                p.evidence.push_str(&format!("; bw{} on entry {a:?}->{b:?}",k.index()));
                                break
                            }
                        }
                    }
                }
            }
            if matches!(access,Access::ExclusiveLoan){
                if let Some((mut samples,_))=Self::sampling_points(c,&p.domain.witness){
                    samples.extend(extra_sites.iter().copied());
                    if let Some((k,(&issue,bd)))=c.bwf.borrow_set.location_map().iter().enumerate()
                        .find(|(k,(_,b))|b.borrowed_place().local==l && samples.iter().all(|&at|
                            Self::exclusive(c,*k,at,exact) && self.in_scope(*k,at,false))){
                        p.execution.exclusive=c.named(bd.borrowed_place());
                        p.execution.capture_loan=p.execution.exclusive.as_ref()
                            .and_then(|target|c.captured_borrow(k,target));
                        p.evidence.push_str(&format!("; exclusive bw{k} from {issue:?}, {:?}",bd.activation_location()));
                        if let Some(h)=bd.assigned_place().as_local().filter(|h|
                            c.definitions.get(h).is_some_and(|q|q.as_slice()==[issue]) && !c.exposed.contains(h) &&
                            samples.iter().all(|&at|{c.live.seek_before_primary_effect(at);c.live.get().contains(*h)})){
                            *borrower=c.named(Place::from(h));
                        }
                        // For a reference returned by a method, require a
                        // single path, one definition and the issue token
                        // in its outer origin at every interval point.
                        if borrower.is_none() && !samples.is_empty() && samples.iter().all(|&at|c.run(issue,at).is_some()){
                            if let (Some(input),Some(t))=(&c.bwf.input_facts,&c.bwf.location_table){
                                let mut carried=c.names.keys().filter_map(|&h|{
                                    let ty::Ref(r,_,m)=c.mir.local_decls[h].ty.kind() else{return None};
                                    let ty::ReVar(origin)=r.kind() else{return None};
                                    let &[def]=c.definitions.get(&h)?.as_slice() else{return None};
                                    if !m.is_mut() || c.exposed.contains(&h) || c.run(issue,def).is_none(){return None}
                                    let pol=solved.get_or_insert_with(||crate::portable::full_polonius(c.mir.source.def_id(),input));
                                    samples.iter().all(|&at|c.run(def,at).is_some() && def!=at &&
                                        pol.origin_contains_loan_at.get(&t.start_index(at))
                                        .and_then(|s|s.get(&origin.into())).is_some_and(|tokens|
                                            tokens.iter().any(|token|token.index()==k))).then(||c.named(Place::from(h)))?
                                });
                                let h=carried.next();
                                if carried.next().is_none(){*borrower=h}
                            }
                        }
                    }
                }
            }
            // A use of the result keeps its argument borrowed even when
            // the first reference was unnamed. Require the loan in the
            // live origin of the named value on every visible source cut.
            // Do not infer which input a call actually returned.
            if (matches!(access,Access::SharedLoan) && borrower.is_none() || matches!(access,Access::ExclusiveLoan)) &&
                exact.projection.is_empty() && place.ty==Category::Value && hi>lo &&
                (lo..hi).all(|line|cuts.get(&line).is_some_and(|v|!v.is_empty())) {
                if let (Some(input),Some(table))=(&c.bwf.input_facts,&c.bwf.location_table){
                    let dom=c.mir.basic_blocks.dominators();
                    let mut choices=BTreeMap::new();
                    let shared=matches!(access,Access::SharedLoan);
                    for &(h,origin) in &input.use_of_var_derefs_origin{
                        if h==l || !c.names.contains_key(&h) || !c.mir.local_decls[h].is_user_variable() || c.exposed.contains(&h){continue}
                        let Some(&[def])=c.definitions.get(&h).map(|a|a.as_slice()) else{continue};
                        if !extra_sites.iter().all(|&at|def!=at && def.dominates(at,dom)){continue}
                        let Some(name)=c.named(Place::from(h)) else{continue};
                        let Some(paths)=self.paths(h) else{continue};
                        if !extra_sites.iter().all(|&at|{
                            self.uninit.seek_before_primary_effect(at);
                            c.live.seek_before_primary_effect(at);
                            c.live.get().contains(h) && paths.iter().all(|&i|!self.uninit.get().contains(i))
                        }){continue}
                        for (k,(&issue,bd)) in c.bwf.borrow_set.location_map().iter().enumerate(){
                            if bd.borrowed_place()!=exact ||
                                !matches!((bd.kind(),shared),(BorrowKind::Shared,true)|(BorrowKind::Mut{..},false)) ||
                                !issue.dominates(def,dom) || c.run(issue,def).is_none() ||
                                !extra_sites.iter().all(|&at|self.in_scope(k,at,false)){continue}
                            // After an assertion there is no single straight
                            // run. Prove the issuer reaches every predecessor
                            // without a kill. Definition dominance and the
                            // holder's origin are still required separately.
                            if !extra_sites.iter().all(|&at|c.run(def,at).is_some()) {
                                let Some(absent)=carrier_absent.entry(k).or_insert_with(||c.may_lack(k)).as_ref() else{continue};
                                if !extra_sites.iter().all(|&at|!absent.contains(&at) && c.continuous(k,at)){continue}
                            }
                            let pol=solved.get_or_insert_with(||crate::portable::full_polonius(c.mir.source.def_id(),input));
                            if extra_sites.iter().all(|&at|pol.origin_contains_loan_at.get(&table.start_index(at))
                                .and_then(|map|map.get(&origin)).is_some_and(|set|set.iter().any(|token|token.index()==k))){
                                choices.insert(h,(name.clone(),k,origin,def));
                            }
                        }
                    }
                    // Captured references are fields of the closure
                    // environment. A FnMut call can borrow that entire
                    // environment, but cannot change which local was
                    // captured by its creation expression.
                    if choices.is_empty() && borrower.is_none(){
                        for (k,(&issue,bd)) in c.bwf.borrow_set.location_map().iter().enumerate(){
                            if bd.borrowed_place()!=exact {continue}
                            let kind=match (shared,bd.kind()){
                                (true,BorrowKind::Shared)=>LoanKind::Shared,
                                (false,BorrowKind::Mut{kind:MutBorrowKind::Default})=>LoanKind::Mutable,
                                _=>continue,
                            };
                            let Some((BorrowUse::Environment{closure:Some(name),..},def))=c.capture_slot(issue,&place.id,kind) else{continue};
                            let h=name.id.local;
                            let Some(paths)=self.paths(h) else{continue};
                            if !name.id.projection.is_empty() || !c.definitions.get(&h).is_some_and(|s|s.as_slice()==[def]) ||
                                c.shadowed.contains(&h) || !extra_sites.iter().all(|&at|{
                                    c.live.seek_before_primary_effect(at);
                                    self.uninit.seek_before_primary_effect(at);
                                    def!=at && def.dominates(at,dom) && c.live.get().contains(h) &&
                                        paths.iter().all(|&i|!self.uninit.get().contains(i)) &&
                                        c.continuous(k,at) && self.in_scope(k,at,false)
                                }){continue}
                            p.evidence.push_str(&format!("; closure {} captures bw{k} at {def:?}, live at {extra_sites:?}",name.name));
                            p.execution.carriers.push((name,k));
                            break
                        }
                    }
                    // One or more named static dependencies. For a copied
                    // reference do not imply the first one is the only one.
                    // The surviving holder across a long MIR interval
                    // need not be the only live one at this source gap
                    // (e.g. the two results of split_at_mut).
                    if !choices.is_empty() && choices.len()<=3 &&
                        borrower.as_ref().is_none_or(|h|choices.len()>1 && choices.contains_key(&h.id.local)) {
                        for (_, (name,k,origin,def)) in choices{
                            p.evidence.push_str(&format!("; bw{k} in live origin {origin:?} of {} from {def:?} at every visible cut {extra_sites:?}",name.name));
                            p.execution.carriers.push((name,k));
                        }
                    }
                }
            }
            if exact.projection.is_empty() && place.ty==Category::Value &&
                matches!(access,Access::Read|Access::SharedDuring|Access::SharedLoan) {
                if let Some((mut samples,_))=Self::sampling_points(c,&p.domain.witness) {
                    samples.extend(extra_sites.iter().copied());
                    let mut source=None;
                    let mut unique=true;
                    for &at in &samples {
                        self.loans.seek_before_primary_effect(at);
                        let mut active=false;
                        for i in self.loans.get().iter(){
                            let Some((&issue,bd))=c.bwf.borrow_set.location_map().get_index(i.index()) else{return false};
                            if bd.borrowed_place().local!=l || !matches!(bd.kind(),BorrowKind::Shared){continue}
                            borrowed=true;
                            if bd.borrowed_place()!=exact{continue}
                            active=true;
                            if source.replace(issue).is_some_and(|prev|prev!=issue){unique=false}
                            if let Some(h)=bd.assigned_place().as_local(){
                                c.live.seek_after_primary_effect(at);
                                if !c.live.get().contains(h) || c.exposed.contains(&h) ||
                                    !c.definitions.get(&h).is_some_and(|v|v.as_slice()==[issue]){unique=false}
                            }else{unique=false}
                        }
                        if !active{unique=false}
                    }
                    if matches!(access,Access::SharedLoan) && unique {
                        *borrower=source.and_then(|at|c.assignment(at)).and_then(|(dst,_)|c.named(*dst));
                    }else if borrowed && matches!(access,Access::Read){
                        *access=Access::SharedDuring;
                    }
                }
                if let ty::Adt(def,_)=c.mir.local_decls[l].ty.kind() {
                    if !def.is_union() && c.names.contains_key(&l){
                        *owned_type=Some(c.tcx.item_name(def.did()).to_string());
                        // Distinguish a transient immutable borrow on a row
                        // from one that reaches into a gap. Require exact
                        // coverage, including both sides of every choice.
                        // A return in the other arm can be attributed to
                        // the very same closing brace. Extra global cuts
                        // may disprove a right, but each gap also needs
                        // positive coverage inside this stroke's visit.
                        let mut coverage=false;
                        if hi>lo && !*copy && matches!(p.domain.witness,MarkWitness::DrawnSpan{..}) {
                            if let Some((run,_))=Self::sampling_points(c,&p.domain.witness){
                                coverage=(lo..hi).all(|row|{
                                    if cuts.get(&row).is_some_and(|points|!points.is_disjoint(&run)){return true}
                                    // A statement can also precede an implicit
                                    // block result on an ordinary fallthrough.
                                    // Require a real in-visit closing cut for
                                    // the statement, even for a macro call.
                                    if !matches!(p.domain.witness,MarkWitness::DrawnSpan{from:Cut::OnEdge(..)|Cut::AfterNormal(_),..}){return false}
                                    let ends=Self::closing_cuts(c,rows,&run,row);
                                    if ends.is_empty() || !ends.iter().all(|&at|
                                        matches!(self.sample(c,exact,&paths,at),Some(Access::Read))){return false}
                                    extra_sites.extend(ends);
                                    true
                                });
                            }
                        }
                        // A source row can end in a sibling arm. Its free
                        // exit says nothing about the entry to this arm,
                        // where a destructured reference can keep the
                        // owner's borrow live through the result expression.
                        if let MarkWitness::DrawnSpan{from:Cut::OnEdge(test,arm),..}=p.domain.witness {
                            if matches!(c.term(test),Some(TerminatorKind::SwitchInt{..})){
                                extra_sites.insert(arm);
                            }
                        }
                        if !*copy && matches!(access,Access::Read|Access::SharedDuring)
                            && c.mir.local_decls[l].is_user_variable() && !c.exposed.contains(&l)
                            && !c.mir.local_decls[l].ty.walk().any(|a|a.as_region().is_some())
                            && coverage && !extra_sites.is_empty()
                            && extra_sites.iter().all(|&at|{
                                self.loans.seek_before_primary_effect(at);
                                self.loans.get().iter().all(|id|c.bwf.borrow_set.location_map()
                                    .get_index(id.index()).is_some_and(|(_,b)|b.borrowed_place().local!=l))
                            }){
                            *gap=Some(FreeOwner{
                                movable:Self::final_value(c,l,&extra_sites) &&
                                    (extra_sites.iter().all(|&point|c.dead_on_entry(point,l))
                                        || Self::last_before_drop(c,l,&extra_sites)),
                                writable:c.mir.local_decls[l].mutability.is_mut(),
                                cuts:extra_sites.iter().map(|p|(p.block.index(),p.statement_index)).collect(),
                            });
                        }
                    }
                }
            }
            // A second proof covers mutable owners even when a type
            // contains lifetimes or is Copy. Require every single point
            // in the stroke itself, including all in-scope reservations,
            // as well as the independently located exits. A move would
            // require a different proof about *future* uses.
            if gap.is_none() && p.execution.mutable_owner && hi>lo && exact.projection.is_empty()
                && c.mir.local_decls[l].is_user_variable() && !c.exposed.contains(&l)
                && matches!(access,Access::Read) && !extra_sites.is_empty()
                && matches!(p.domain.witness,MarkWitness::DrawnSpan{..}){
                if let Some((mut run,_))=Self::sampling_points(c,&p.domain.witness){
                    let touches_run=!run.is_disjoint(&extra_sites);
                    run.extend(extra_sites.iter().copied());
                    if touches_run && run.iter().all(|&at|{
                        if self.sample(c,exact,&paths,at)!=Some(Access::Read){return false}
                        self.loans.seek_before_primary_effect(at);
                        !self.loans.get().iter().any(|k|c.bwf.borrow_set.location_map().get_index(k.index())
                            .is_none_or(|(_,b)|b.borrowed_place().local==l)) &&
                        c.bwf.input_facts.as_ref().is_some_and(|input|
                            input.drop_of_var_derefs_origin.iter().chain(input.use_of_var_derefs_origin.iter())
                                .all(|&(local,vid)|local!=l || c.raw.regions.get(&vid.as_u32())
                                     .is_some_and(|s|s.contains(&loc(at)))))
                    }){
                        *gap=Some(FreeOwner{movable:false,writable:true,
                            cuts:run.iter().map(|p|(p.block.index(),p.statement_index)).collect()});
                        p.evidence.push_str("; every sample admits a mutable borrow and replacement, including drop regions");
                    }
                }
            }
            p.evidence.push_str(&format!("; {count} additional compiler exits covered by the stroke"));
            true
        });
    }

    // Rust rejects a conflicting edit even when only *one*
    // predecessor carries the loan. Do not use that to claim
    // the loan was taken on every visit. In addition to rustc's
    // Borrows fixed point require an actual uninterrupted path
    // from this issue in the NLL region, stopping at every kill.
    pub(super) fn conflicts(&mut self,c:&mut Compiler<'_, 'tcx>,requests:&[Request],
        proofs:&mut Vec<Proven>,nodes:&[roxmltree::Node<'_, '_>],rows:&marks::Rows){
        use crate::row_space::RowOf;
        // A true description of the stored type can still omit a
        // live restriction. Prefer a stronger certificate, retaining
        // the original only if that independent proof fails.
        let mut weaker=BTreeSet::new();
        let mut reference_slots=BTreeSet::new();
        let mut covered=BTreeSet::new();
        let cuts=Self::visible_cuts(c,rows);
        for p in proofs.iter(){
            let Fact::Access{place,access,gap,..}=&p.fact else{continue};
            let state=nodes.get(p.node).and_then(|n|n.attribute("data-rv-state"));
            if state==Some("full_privilege") && matches!(access, Access::ReferenceSlot)
                && place.ty==Category::MutRef && place.id.projection.is_empty()
                && p.execution.shared_target.is_none() && p.execution.reborrow_entry.is_none()
                && gap.is_none(){
                // Do not discard a slot that can establish the full
                // set of field restrictions for this arm. Recheck it
                // after binding, using the final stroke and witness.
                if self.active_fields(c, p, nodes[p.node], &cuts, rows).is_some() {
                    covered.insert(p.node);
                    continue
                }
                reference_slots.insert(p.node);
                weaker.insert(p.node);
            }else if matches!(state,Some("revoked_privilege"|"partial_privilege")) &&
                matches!(access,Access::StoredValue|Access::ReferenceSlot|Access::Read|Access::SharedDuring) &&
                p.execution.shared_target.is_none() && p.execution.reborrow_entry.is_none() && gap.is_none() &&
                !(state==Some("partial_privilege") && place.ty==Category::SharedRef){
                weaker.insert(p.node);
            }else{covered.insert(p.node);}
        }
        let original=proofs.len();
        let mut boundaries=Vec::new();
        let mut ranges=BTreeMap::new();
        for r in requests{
            let subject=match &r.question{
                Question::Access(s)|Question::MergedAccess(s,_)=>s,
                Question::Column(group)=>{
                    if group.len()==1{&group[0]}else{
                        let Some((run,_))=Self::sampling_points(c,&r.domain.witness) else{
                            continue
                        };
                        // A label can be shared by disjoint match arms
                        // and successive lets. Only one declaration can
                        // be definitely live over this entire segment.
                        let live=group.iter().filter(|id|c.names.contains_key(&id.local) &&
                            !run.is_empty() && run.iter().all(|&at|{
                                self.dead.seek_before_primary_effect(at);
                                !self.dead.get().contains(id.local)
                            })).collect::<Vec<_>>();
                        let &[id]=live.as_slice() else{
                            continue
                        };
                        id
                    }
                }
                _=>continue
            };
            let shadowed=c.shadowed.contains(&subject.local);
            if covered.contains(&r.node) ||
                subject.projection.iter().any(|p|!matches!(p,crate::facts::EndProjection::Field(_)|crate::facts::EndProjection::Deref)){continue}
            let Some(n)=nodes.get(r.node) else{continue};
            let row=|key|n.attribute(key)?.parse::<usize>().ok();
            let Some(a)=row("data-rv-line") else{continue};
            if n.attribute("data-rv-state").is_some_and(|s|s.ends_with("_gray")){continue}
            // An arm's entry bevel names a row, not a gap.
            let z=row("data-rv-line-end").unwrap_or(a);
            let Some(exact)=Self::product_place(c,subject) else{
                // This column can denote a projection through a reference.
                // It is not owned storage. Use the exact MIR projection
                // behind the loan only for a restriction at this visit.
                if !shadowed && a<=z && matches!(n.attribute("data-rv-state"),Some("partial_privilege"|"revoked_privilege")){
                    if let Some(place)=Self::typed_fields(c,Place::from(subject.local),&subject.projection,true)
                        .and_then(|q|c.named(q)).filter(|n|n.id==*subject){
                        boundaries.push((r,place,a,z));
                    }
                }
                continue
            };
            let Some(place)=c.named(exact).or_else(||{
                if c.names.contains_key(&exact.local) || !subject.projection.is_empty() ||
                    exact.local==RETURN_PLACE || c.mir.local_decls.get(exact.local).is_none(){return None}
                let name=if c.mir.args_iter().any(|i|i==exact.local){
                    // These are descriptions, also used in the middle
                    // of a sentence. The template handles the opening.
                    format!("parameter {}",exact.local.index())
                }else if c.mir.local_decls[exact.local].is_user_variable(){
                    return None
                }else{"this temporary".to_owned()};
                Some(Named{id:subject.clone(),name,ty:c.category(exact.ty(c.mir,c.tcx).ty),components:vec![]})
            }) else{continue};
            let mut domain=r.domain.clone();
            if let (Question::MergedAccess(_,paths),MarkWitness::Span{from,to})=(&r.question,&domain.witness){
                if let Some(join)=c.first_meet(paths).filter(|_|from.is_empty()){
                    domain.witness=MarkWitness::Span{from:vec![Cut::Before(join)],to:to.clone()};
                }
            }
            if n.attribute("data-rv-state")!=Some("revoked_privilege") &&
                place.ty==Category::SharedRef && matches!(exact.ty(c.mir,c.tcx).ty.kind(),ty::Ref(_,_,m) if !m.is_mut()){
                let fact=Fact::ReferenceType{place};
                proofs.push(Proven{execution:Default::default(),last_read:None,contrast:None,both:None,approach:None,
                    node:r.node,domain,departure:None,route:vec![],arm:None,cue:None,expansion:None,capture:None,
                    fact,evidence:format!("declared type of {exact:?}, {:?}",exact.ty(c.mir,c.tcx).ty),
                    order:(0,0,0),context:r.folded.clone()});
                covered.insert(r.node);
                continue
            }
            if a>z{continue}
            // The incoming bevel has no intervening source row. An
            // observation at its actual target may be proved directly,
            // but cannot license a right across a later vertical piece.
            if a==z && n.attribute("data-rv-kind")==Some("branch_line"){
                if let MarkWitness::Span{from,to}=&domain.witness{
                    if let ([],[Cut::Before(at)])=(from.as_slice(),to.as_slice()){
                        if c.reachable.contains(at) && !c.mir[at.block].is_cleanup {
                            domain.witness=MarkWitness::Point(Cut::Before(*at));
                            domain.window=Window::At;
                        }
                    }
                }
            }
            let sites=cuts.range(a..z).flat_map(|(_,s)|s.iter().copied()).collect::<BTreeSet<_>>();
            if !shadowed && matches!(n.attribute("data-rv-state"),Some("partial_privilege"|"revoked_privilege")){
                boundaries.push((r,place.clone(),a,z));
            }
            let samples=Self::sampling_points(c,&domain.witness).or_else(||{
                // A path filter may refer to a later test. A single
                // unbranched prefix needs no such filter. Verify the
                // stronger property on the entire physical prefix.
                if let MarkWitness::DrawnSpan{from,to,avoid,..}=&domain.witness{
                    if let [end]=to.as_slice(){
                        if from.at().block==end.at().block && from.at().statement_index<=end.at().statement_index &&
                            !avoid.iter().any(|q|q.at().block==end.at().block &&
                            (from.at().statement_index..end.at().statement_index).contains(&q.at().statement_index)){
                            let w=MarkWitness::Span{from:vec![*from],to:to.clone()};
                            if let Some(sample)=Self::sampling_points(c,&w){
                                domain.witness=w;
                                return Some(sample)
                            }
                        }
                    }
                }
                // Where lane stops cannot be paired, derive and check
                // every possible source gap independently. Require a
                // crossing on every row, including those of other arms.
                if a>=z || !(a..z).all(|row|cuts.get(&row).is_some_and(|xs|!xs.is_empty())){return None}
                let w=MarkWitness::Union(sites.iter().map(|&q|MarkWitness::Point(Cut::Before(q))).collect());
                let sample=Self::sampling_points(c,&w)?;
                domain.witness=w;
                Some(sample)
            });
            let Some((run,span))=samples else{continue};
            if run.is_empty(){continue}
            // Source rows can straddle two lanes. Remove a cut only
            // when the witness explicitly rejects that edge and the
            // opposite normal successor dominates the cut. Every point
            // of this marked interval must be on the selected arm.
            let sites = if reference_slots.contains(&r.node) {
                let mut visible = sites.clone();
                Self::remove_sibling_cuts(c, &domain.witness, &run, &mut visible);
                if !(a..z).all(|row|cuts.get(&row).is_some_and(|set|
                    set.iter().any(|q|visible.contains(q) && run.contains(q)))) { continue; }
                visible
            } else if a < z && !sites.is_subset(&run)
                && (a..z).all(|row| cuts.get(&row).is_some_and(|s| !s.is_disjoint(&run)))
                && sites.difference(&run).all(|&gap|
                    matches!(c.term(gap), Some(TerminatorKind::Drop { replace: false, .. }))
                    && c.returned_before_retirement(gap, a, rows))
            {
                // Each source gap is witnessed on this continuation.
                // The only other cuts are drops after a proved return.
                sites.intersection(&run).copied().collect()
            } else { sites };
            let mut place=place;
            if shadowed {
                let Some(name)=c.names.get(&subject.local) else{continue};
                let decl=c.mir.local_decls[subject.local].source_info.span;
                if decl.is_dummy() || decl.from_expansion(){continue}
                let Some(&(line,_))=rows.get(&c.tcx.row_of(decl).0) else{continue};
                if c.names.iter().any(|(&l,n)|l!=subject.local && n==name &&
                    rows.get(&c.tcx.row_of(c.mir.local_decls[l].source_info.span.source_callsite()).0)
                        .is_some_and(|&(other,_)|other==line)){continue}
                place.name=format!("{} from L{line}",place.name);
                // Only this declaration was alive; keep the distinct
                // source line throughout the boundary proof too.
                if matches!(n.attribute("data-rv-state"),Some("partial_privilege"|"revoked_privilege")){
                    boundaries.push((r,place.clone(),a,z));
                }
            }
            let mut candidates=BTreeSet::new();
            for &at in sites.iter().chain(&run){
                self.loans.seek_before_primary_effect(at);
                candidates.extend(self.loans.get().iter().map(|id|id.index()));
            }
            let mut candidates = candidates.into_iter().collect::<Vec<_>>();
            if place.ty == Category::MutRef {
                // A read can fail because of a reborrow on one incoming
                // arm even if a shared loan also reaches the merge.
                candidates.sort_by_key(|&k| !c.bwf.borrow_set.location_map().get_index(k)
                    .is_some_and(|(_, d)| matches!(d.kind(), BorrowKind::Mut { .. })
                        && matches!(d.activation_location(), TwoPhaseActivation::NotTwoPhase)));
            }
            for k in candidates{
                let Some((&issue,bd))=c.bwf.borrow_set.location_map().get_index(k) else{continue};
                let q=bd.borrowed_place();
                let through=subject.projection.is_empty() && place.ty==Category::MutRef &&
                    matches!(q.projection.first(), Some(ProjectionElem::Deref)) &&
                    q.iter_projections().all(|(base, component)| match component {
                        ProjectionElem::Deref => {
                            let ty = base.ty(c.mir, c.tcx).ty;
                            ty.is_box() || matches!(ty.kind(), ty::Ref(_, _, Mutability::Mut))
                        }
                        ProjectionElem::Field(..) | ProjectionElem::Index(..) |
                        ProjectionElem::ConstantIndex{..} | ProjectionElem::Subslice{..} => true,
                        _ => false,
                    });
                if q.local!=subject.local{continue}
                if reference_slots.contains(&r.node) && (!through || q.projection.len()<2
                    || !matches!(bd.kind(), BorrowKind::Mut { .. }) || a>=z){continue}
                if !through && !q.iter_projections().all(|(base,s)|match s {
                    ProjectionElem::Field(..)|ProjectionElem::ConstantIndex{..}|ProjectionElem::Index(..)|
                    ProjectionElem::Downcast(..)|ProjectionElem::Subslice{..}=>true,
                    ProjectionElem::Deref=>base.ty(c.mir,c.tcx).ty.is_box(),
                    _=>false
                }){continue}
                if through && (c.exposed.contains(&subject.local) ||
                    !(c.mir.args_iter().any(|l|l==subject.local) && !c.definitions.contains_key(&subject.local)
                        || c.unique_reference(subject.local,issue).is_some_and(|def|
                            run.iter().chain(&sites).all(|&at|c.unique_reference(subject.local,at)==Some(def))))){continue}
                let Some(target)=(q==exact).then(||place.clone()).or_else(||c.named(q)).or_else(||{
                    let id=PlaceId::new(c.tcx,q);
                    if !subject.contains(&id) || subject==&id{return None}
                    Some(Named{id,name:format!("part of {}",place.name),ty:c.category(q.ty(c.mir,c.tcx).ty),components:vec![]})
                }) else{continue};
                if !target.id.contains(subject) && !subject.contains(&target.id){continue}
                let mutable=match bd.kind(){
                    BorrowKind::Shared=>false,
                    BorrowKind::Mut{..}=>true,
                    _=>continue,
                };
                let src=c.mir.source_info(issue).span.source_callsite();
                if src.is_dummy() || !c.reachable.contains(&issue) || c.mir[issue.block].is_cleanup{continue}
                let Some(&(line,_))=rows.get(&c.tcx.row_of(src).0) else{continue};
                if line>z{continue}
                let Some(region)=c.raw.regions.get(&bd.region().as_u32()) else{continue};
                let on_lane=Self::lane_origin(c,&r.domain.witness,k).is_some();
                // The join can contain a sibling arm's loan. It cannot
                // deny access here, but may let us identify a join and
                // sample this arm strictly before it.
                if !on_lane && !(mutable && !through && target==place &&
                    matches!(bd.activation_location(),TwoPhaseActivation::NotTwoPhase) &&
                    n.attribute("data-rv-kind")==Some("branch_line") &&
                    n.attribute("data-rv-state")==Some("full_privilege")){continue}
                let reach=ranges.entry(k).or_insert_with(||{
                    let mut seen=BTreeSet::new();
                    let mut todo=vec![issue.successor_within_block()];
                    while let Some(at)=todo.pop(){
                        if at==issue || !region.contains(&loc(at)) || c.mir[at.block].is_cleanup || !seen.insert(at){continue}
                        if !c.raw.killed.contains(&(k as u32,loc(at))){
                            todo.extend(c.next.get(&at).into_iter().flatten().copied().filter(|&b|c.real_edge(at,b)))
                        }
                    }
                    seen
                });
                // During a two-phase reservation, mutation already
                // conflicts, but the read exclusion has not begun.
                // Require the actual receiver, unique later activation,
                // and a live, uninterrupted reserve on all row cuts.
                if let TwoPhaseActivation::ActivatedAt(active)=bd.activation_location(){
                    if q==exact && q.as_local().is_some() && !shadowed && a<z && line<=a &&
                        c.tcx.end_row_of(c.mir.source_info(active).span).0>=c.tcx.row_of(src).0 {
                        let dom=c.mir.basic_blocks.dominators();
                        let pending=|at:Location|reach.contains(&at) && issue.dominates(at,dom) &&
                            c.phase_at(k,at)==Some(Phase::Reserved) && c.continuous(k,at);
                        let all=run.iter().chain(&sites).all(|&at|pending(at) && self.in_scope(k,at,false));
                        let reserved=run.iter().filter(|&&at|pending(at) && self.in_scope(k,at,false)).copied().collect::<BTreeSet<_>>();
                        let end=rows.get(&c.tcx.end_row_of(c.mir.source_info(active).span).0);
                        let inside=end.is_some_and(|&(last,_)|last>=z) && !reserved.is_empty() &&
                            sites.is_subset(&reserved) && line<=a;
                        if let Some(method)=c.activation_method(issue,active).filter(|_|all || inside){
                            let mut domain=domain.clone();
                            let mut span=span.clone();
                            span.samples=reserved.len();
                            domain.witness=MarkWitness::Union(reserved.iter().map(|&q|MarkWitness::Point(Cut::Before(q))).collect());
                            let callback=c.active_callback(active,exact,rows,(a,z));
                            let access=Access::Pending{method:method.method,line,loan:k,callback};
                            let ty=exact.ty(c.mir,c.tcx).ty;
                            let copy=c.tcx.type_is_copy_modulo_regions(c.mir.typing_env(c.tcx),c.tcx.erase_and_anonymize_regions(ty));
                            let fact=Fact::Access{place,access,span,copy,owned_type:None,holder:None,readable_fields:vec![],
                                gap:None,iterator:false,cleanup_holder:None};
                            proofs.push(Proven{execution:Default::default(),last_read:None,contrast:None,both:None,approach:None,
                                node:r.node,domain,departure:None,route:vec![],arm:None,cue:None,expansion:None,capture:None,
                                fact,evidence:format!("reservation {k} at {issue:?} before {active:?}, {reserved:?}"),
                                order:(0,0,0),context:r.folded.clone()});
                            covered.insert(r.node);
                            break
                        }
                    }
                }
                let mut conflicts=|&at:&Location|reach.contains(&at) && self.in_scope(k,at,false) &&
                    c.phase_at(k,at).is_some_and(|p| !p.reserved());
                let entire=run.iter().all(&mut conflicts);
                let guarded=!sites.iter().all(&mut conflicts);
                // An arm without an event of its own is proved at the test,
                // where the loan can still be open. The stroke is in the
                // arm: some gap it crosses there has to have the loan, or,
                // where it only passes other arms, some point of its own.
                if a<z && n.attribute("data-rv-state")==Some("full_privilege") {
                    let handle=n.attribute("data-rv-mark").and_then(MarkHandle::parse);
                    let leg=match &handle {Some(MarkHandle::Stroke{leg,..})=>leg.0.as_slice(),_=>&[]};
                    let arm=leg.last().and_then(|(branch,i)|rails::selection(c,branch.0,*i));
                    // (With one, an owner is lent down to the mark that ends the
                    // loan. A reference is free on the whole arm, D2.)
                    let ends=format!("/loan{k}");
                    let marked=!c.mir.local_decls[subject.local].ty.is_ref() && nodes.iter().any(|d|d.attribute("data-rv-kind")==Some("dot")
                        && d.attribute("data-hash")==n.attribute("data-hash")
                        && d.attribute("data-rv-line").and_then(|l|l.parse::<usize>().ok()).is_some_and(|l|a<=l&&l<=z)
                        && d.attribute("data-rv-effect").is_some_and(|e|e.split_whitespace()
                            .any(|t|t.starts_with("BorrowEnd@") && t.ends_with(&ends)))
                        && matches!(d.attribute("data-rv-mark").and_then(MarkHandle::parse),
                            Some(MarkHandle::Dot{leg:at,..}) if !at.0.is_empty() && at.0==leg));
                    // (A guard runs on the way in, with the loan in force.)
                    let tested=arm.is_some_and(|(_,guard)|guard);
                    let arm=arm.map(|(span,_)|span);
                    let inside=|at:&&Location|
                        arm.is_none_or(|arm|arm.contains(c.mir.source_info(**at).span.source_callsite()))
                            && !c.returned_before_retirement(**at,z,rows);
                    let mut here=sites.iter().filter(inside).collect::<Vec<_>>();
                    if here.is_empty() && arm.is_some() {here=c.reachable.iter().filter(inside).collect()}
                    // (A loan that starts in another arm only helps to find the join.)
                    let before=here.iter().any(|at|issue.dominates(**at,c.mir.basic_blocks.dominators()));
                    if before && !tested && !marked && !here.is_empty() && !here.into_iter().any(&mut conflicts) {continue}
                }
                if reference_slots.contains(&r.node) && (!entire || guarded) {continue}
                // In a nested diamond one entry may lose the loan
                // before the join. Rust still rejects the edit in a
                // gap before the diamond and after the joined flow.
                // A gap certificate needs every source cut and an
                // in-visit witness for each physical gap, not merely
                // one point common to two pieces of the same stroke.
                let mut domain=domain.clone();
                let mut span=span.clone();
                if !entire{
                    if a==z || guarded || !(a..z).all(|i|cuts.get(&i).is_some_and(|s|
                        !s.is_disjoint(&run) && s.is_subset(&run))){continue}
                    span.samples=sites.len();
                    domain.witness=MarkWitness::Union(sites.iter().map(|&q|MarkWitness::Point(Cut::Before(q))).collect());
                }
                // An opposite arm can have its own valid cut on the
                // row. Never transfer an unconditional denial to it.
                let ty=exact.ty(c.mir,c.tcx).ty;
                let copy=c.tcx.type_is_copy_modulo_regions(c.mir.typing_env(c.tcx),c.tcx.erase_and_anonymize_regions(ty));
                let holder=bd.assigned_place().as_local().filter(|h|
                    c.definitions.get(h).is_some_and(|d|d.as_slice()==[issue]) && !c.exposed.contains(h)
                    && run.iter().all(|&at|c.continuous(k,at))).and_then(|h|c.named(Place::from(h)));
                // A union of post-merge cuts may include a different
                // origin on each incoming edge. A branch stroke must be
                // supported on its own predecessor, before the merge.
                let mut entries=Vec::new();
                Self::loan_entries(&domain.witness,&mut entries);
                if !entries.is_empty() && !entries.iter().any(|&x|x==issue || reach.contains(&x)){continue}
                let specific=Self::specific_restriction(c,k,&entries,&run,a..z,&cuts);
                let lent_through_slot=reference_slots.contains(&r.node);
                if lent_through_slot && (!specific || !on_lane || c.named(q).as_ref()!=Some(&target)){
                    continue
                }
                // A receiver may only have been borrowed on one arm.
                // A conditional proof can identify the call even when
                // a definite restriction cannot name a unique issuer
                // on every arrival. Keep the activated phase throughout.
                if mutable && !specific && matches!(bd.activation_location(),TwoPhaseActivation::ActivatedAt(_)){
                    let candidate=self.crossing(c,r,place.clone(),a..z,rows,&cuts)
                        .or_else(||self.contact(c,r,place.clone(),a..z,rows,&cuts));
                    if let Some(proof)=candidate.filter(|p| matches!(&p.fact,Fact::Access{
                        access:Access::Contact{loan,reserved:false,..}|Access::Crossing{loan,reserved:false,..},..
                    } if *loan==k)){
                        proofs.push(proof);
                        covered.insert(r.node);
                        break
                    }
                }
                let holder=holder.filter(|_|specific);
                let capture_loan=if mutable && specific{c.captured_borrow(k,&target)}else{None};
                let pattern_loan = if mutable && entire && !specific && !guarded && !through && !shadowed {
                    self.pattern_loan(c, exact, k, &run, &sites)
                } else { None };
                // The connector reader also asks for this proof. Require
                // two distinct parts of this same owner, both loans
                // active on all represented cuts, and both issuers on
                // every entry. Never pair mutually exclusive arm loans.
                // A point immediately before a test describes the test
                // itself. It cannot promise a duration on either arm.
                let simultaneous_loan = if a < z && !matches!(domain.witness, MarkWitness::Point(_))
                    && !mutable && specific && entire && !guarded
                    && !through && !shadowed && place.ty == Category::Value
                    && target.id != place.id && place.id.contains(&target.id)
                    && self.active_at_all(c,k,&run)
                {
                    self.other_exclusive(c, subject, &run).and_then(|other| {
                        let shared = c.kind(k)?;
                        let exclusive = c.kind(other)?;
                        let field = &exclusive.source;
                        let (_, loan) = c.bwf.borrow_set.location_map().get_index(other)?;
                        (shared.kind == LoanKind::Shared && shared.source == target
                            && exclusive.kind == LoanKind::Mutable
                            && field.id == PlaceId::new(c.tcx, loan.borrowed_place())
                            && loan.borrowed_place().iter_projections().all(|(base, step)| match step {
                                ProjectionElem::Deref => base.ty(c.mir, c.tcx).ty.is_box(),
                                ProjectionElem::Field(..) | ProjectionElem::Index(..) |
                                ProjectionElem::ConstantIndex{..} | ProjectionElem::Subslice{..} |
                                ProjectionElem::Downcast(..) => true,
                                _ => false,
                            })
                            && field.name != target.name && !field.id.contains(&target.id)
                            && !target.id.contains(&field.id)
                            && Self::specific_restriction(c,other,&entries,&run,a..z,&cuts)
                            && Self::lane_origin(c,&domain.witness,other).is_some()
                            && sites.iter().all(|&at| run.contains(&at)))
                            .then(|| Box::new([shared, exclusive]))
                    })
                } else { None };
                let fact=Fact::Access{place:place.clone(),access:Access::Constraint{target,specific,mutable,line,loan:k,guarded,through,entire},
                    span,copy,owned_type:None,holder,readable_fields:vec![],gap:None,iterator:false,cleanup_holder:None};
                let mut proof=Proven{execution:Execution{capture_loan,pattern_loan,simultaneous_loan,lent_through_slot,..Default::default()},last_read:None,contrast:None,both:None,approach:None,
                    node:r.node,domain,departure:None,route:vec![],arm:None,cue:None,expansion:None,capture:None,
                    fact,evidence:format!("bw{k} at {issue:?}, {:?}, checked borrow on every row cut = {}, every interval point = {entire}, corridor {run:?}, row cuts {sites:?}",bd.activation_location(),!guarded),
                    order:(0,0,0),context:r.folded.clone()};
                if !on_lane {
                    let Some((w,fact,evidence))=self.on_match_arm(c,&proof,proofs,nodes,rows) else{continue};
                    proof.domain.witness=w;
                    proof.fact=fact;
                    proof.evidence=evidence;
                    proof.execution=Execution::default();
                }
                proofs.push(proof);
                covered.insert(r.node);
                break
            }
        }
        for (r,place,a,z) in boundaries{
            if covered.contains(&r.node){continue}
            if let Some(proof)=self.branch_limit(c,r,place.clone(),a,z,rows).or_else(||
                self.checked_limit(c,r,place.clone(),a,z,rows)).or_else(||
                self.crossing(c,r,place.clone(),a..z,rows,&cuts)).or_else(||
                self.contact(c,r,place,a..z,rows,&cuts)){
                covered.insert(r.node);
                proofs.push(proof);
            }
        }
        let mut index=0;
        proofs.retain(|p|{
            index+=1;
            index>original || !weaker.contains(&p.node) || !covered.contains(&p.node)
        });
    }

    // A short leg can cross the instant a loan ends. Neither the
    // predecessor's nor the successor's permission describes the
    // other. Look up the transition itself on the unique incoming
    // path. For a vertical leg a positive entry claim instead needs
    // the actual selected CFG edge and its first live point.
    fn branch_limit(&mut self,c:&Compiler<'_, 'tcx>,r:&Request,place:Named,
        a:usize,z:usize,rows:&marks::Rows)->Option<Proven>{
        use crate::row_space::RowOf;
        let exact=Self::product_place(c,&place.id)?;
        let source_row=|q|rows.get(&c.tcx.row_of(c.mir.source_info(q).span.source_callsite()).0).map(|v|v.0);
        let mut checks=vec![];
        if a==z{
            let MarkWitness::Span{from,to}=&r.domain.witness else{return None};
            let ([],[Cut::Before(stop)])=(from.as_slice(),to.as_slice()) else{return None};
            let mut next=*stop;
            let mut seen=BTreeSet::new();
            while seen.insert(next){
                let incoming=c.prev.get(&next).into_iter().flatten().copied().filter(|&x|c.real_edge(x,next)).collect::<Vec<_>>();
                let [pred]=incoming.as_slice() else{break};
                if c.mir[pred.block].is_cleanup || source_row(*pred)!=Some(a) && source_row(next)!=Some(a){break}
                checks.push((*pred,next,true));
                if !c.only_return(*pred,next){break}
                next=*pred;
            }
        }else if let MarkWitness::DrawnSpan{from:Cut::OnEdge(at,b),arms,..}=&r.domain.witness{
            if c.real_edge(*at,*b) && !c.mir[b.block].is_cleanup &&
                !arms.is_empty() && arms.iter().all(|xs|xs.contains(&(*at,*b,true))) &&
                (source_row(*at)==Some(a) || source_row(*b)==Some(a) || source_row(*b)==Some(z)){
                checks.push((*at,*b,false));
            }
        }
        for (at,to,ending) in checks{
            let point=if ending{at}else{to};
            self.loans.seek_before_primary_effect(point);
            let keys=self.loans.get().iter().map(|k|k.index()).collect::<Vec<_>>();
            for k in keys{
                let (&issue,bd)=c.bwf.borrow_set.location_map().get_index(k)?;
                if bd.borrowed_place()!=exact || bd.activation_location()!=TwoPhaseActivation::NotTwoPhase ||
                    !c.continuous(k,point){continue}
                let Some(loan)=c.at_issue(issue) else{continue};
                if loan.index!=Some(k) || loan.source.id!=place.id || loan.kind==LoanKind::Unique{continue}
                let Some(line)=source_row(issue) else{continue};
                if line>a || ending && (!c.ends(issue,&loan,at,to) || self.in_scope(k,to,false)){continue}
                let mutable=loan.kind==LoanKind::Mutable;
                let ty=exact.ty(c.mir,c.tcx).ty;
                let copy=c.tcx.type_is_copy_modulo_regions(c.mir.typing_env(c.tcx),c.tcx.erase_and_anonymize_regions(ty));
                let access=Access::AtBranch{target:loan.source,line,loan:k,mutable,ending};
                let span=SpanProof{samples:1,filtered:true,cyclic:false};
                let fact=Fact::Access{place,access,span,copy,owned_type:None,holder:None,readable_fields:vec![],
                    gap:None,iterator:false,cleanup_holder:None};
                let mut domain=r.domain.clone();
                domain.window=Window::At;
                domain.witness=MarkWitness::Edge(at,to);
                return Some(Proven{execution:Default::default(),last_read:None,contrast:None,both:None,approach:None,
                    node:r.node,domain,departure:None,route:vec![],arm:None,cue:None,expansion:None,capture:None,
                    fact,evidence:format!("bw{k} at {issue:?}, ending={ending} on {at:?} -> {to:?}"),
                    order:(0,0,0),context:r.folded.clone()})
            }
        }
        None
    }

    // A branch can start with a borrow or reservation on its own
    // row. The rule here refers only to that operation. Separately,
    // a checked pattern can be unreachable by the execution graph
    // and still contribute an in-scope loan at the real arm body.
    fn checked_limit(&mut self,c:&Compiler<'_, 'tcx>,r:&Request,place:Named,
        a:usize,z:usize,rows:&marks::Rows)->Option<Proven>{
        use crate::row_space::RowOf;
        let actual=Self::product_place(c,&place.id)?;
        for (k,(&issue,b)) in c.bwf.borrow_set.location_map().iter().enumerate(){
            let q=b.borrowed_place();
            if q.local!=actual.local || c.mir[issue.block].is_cleanup ||
                !q.projection.iter().all(|p|matches!(p,ProjectionElem::Field(..)|ProjectionElem::Downcast(..))){continue}
            let mutable=match b.kind(){
                BorrowKind::Shared=>false,
                BorrowKind::Mut{..}=>true,
                _=>continue
            };
            let src=c.mir.source_info(issue).span.source_callsite();
            if src.is_dummy(){continue}
            let Some(&(line,_))=rows.get(&c.tcx.row_of(src).0) else{continue};
            let Some(loan)=c.at_issue(issue) else{continue};
            if loan.index!=Some(k) || loan.source.id!=PlaceId::new(c.tcx,q) ||
                !place.id.contains(&loan.source.id) && !loan.source.id.contains(&place.id){continue}
            let target=loan.source;
            if Self::lane_origin(c,&r.domain.witness,k).is_none(){continue}
            let Some(phase)=c.phase_at(k,issue) else{continue};
            let reserved=phase.reserved();
            let pattern=!c.reachable.contains(&issue);
            let mut domain=r.domain.clone();
            let mut route=vec![issue];
            if pattern {
                let Some((run,_))=Self::sampling_points(c,&r.domain.witness) else{continue};
                if run.is_empty() || reserved || !run.iter().all(|&p|self.in_scope(k,p,false)) ||
                    !self.in_scope(k,issue,true) || !c.mir.var_debug_info.iter().any(|v|
                        matches!(v.value,VarDebugInfoContents::Place(dst) if dst==b.assigned_place())){continue}
                // Only a false edge out of pattern testing can reach
                // this binding, and the borrow reaches a real use.
                let mut walk=vec![issue];
                let mut seen=BTreeSet::new();
                let mut matched=false;
                while let Some(at)=walk.pop(){
                    if !seen.insert(at){continue}
                    for &prev in c.prev.get(&at).into_iter().flatten(){
                        if matches!(c.term(prev),Some(TerminatorKind::FalseEdge{imaginary_target,..}) if imaginary_target.start_location()==at){
                            matched=true;
                        }else if !c.reachable.contains(&prev) && !c.mir[prev.block].is_cleanup{walk.push(prev)}
                    }
                }
                if !matched{continue}
                route.extend(run);
            }else{
                if a!=z || a!=line || !self.in_scope(k,issue,true){continue}
                domain.witness=MarkWitness::Point(Cut::At(issue));
                domain.window=Window::At;
            }
            let ty=q.ty(c.mir,c.tcx).ty;
            let copy=c.tcx.type_is_copy_modulo_regions(c.mir.typing_env(c.tcx),c.tcx.erase_and_anonymize_regions(ty));
            let access=Access::CheckedLoan{target,mutable,line,loan:k,pattern,reserved};
            let span=SpanProof{samples:route.len(),filtered:false,cyclic:false};
            let fact=Fact::Access{place,access,span,copy,owned_type:None,holder:None,readable_fields:vec![],
                gap:None,iterator:false,cleanup_holder:None};
            return Some(Proven{execution:Default::default(),last_read:None,contrast:None,both:None,approach:None,
                node:r.node,domain,departure:None,route,arm:None,cue:None,expansion:None,capture:None,
                fact,evidence:format!("bw{k} at {issue:?}, pattern only={pattern}"),
                order:(0,0,0),context:r.folded.clone()})
        }
        None
    }

    // A call can be the arm's last operation. Its primary effect
    // already moves consumed arguments. On the normal edge it then
    // writes its destination, which must be disjoint from this root.
    // Reading the joined block would include the other arms.
    fn owns_on_arrival(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        to: Location,
        root: Local,
        paths: &[MovePathIndex],
    ) -> bool {
        if !c.real_edge(at, to) || c.mir[to.block].is_cleanup {
            return false;
        }
        match c.term(at) {
            Some(TerminatorKind::Goto { target }) if target.start_location() == to => {}
            Some(TerminatorKind::Call { target: Some(target), destination, .. })
                if target.start_location() == to && destination.local != root => {}
            _ => return false,
        }
        self.seek(at, true);
        self.dead.seek_after_primary_effect(at);
        !self.dead.get().contains(root)
            && paths.iter().all(|&k| self.init.get().contains(k) && !self.uninit.get().contains(k))
    }

    // Check the result as a universal statement. Reject uninitialized
    // values and incompatible loans even if the classification pass
    // accidentally chose an affirmative permission. A may-loan alone
    // never proves a *definite* loan on this path.
    pub(super) fn check_permissions(&mut self,c:&mut Compiler<'_, 'tcx>,out:&mut Vec<Proven>,gaps:&mut Vec<Value>){
        let mut absent=BTreeMap::new();
        out.retain(|p|{
            let Fact::Access{access,place,gap,..}=&p.fact else{return true};
            if let Access::ArmValue{..}=access {
                let MarkWitness::Union(edges)=&p.domain.witness else{return false};
                let Some(exact)=Self::product_place(c,&place.id) else{return false};
                let Some(paths)=self.field_paths(exact) else{return false};
                let Some(MarkWitness::Edge(_,common))=edges.first() else{return false};
                return edges.iter().all(|w|{
                    let MarkWitness::Edge(at,to)=*w else{return false};
                    to==*common && self.owns_on_arrival(c,at,to,exact.local,&paths)
                })
            }
            if let Access::LoopBack{head}=access{
                let MarkWitness::Union(edges)=&p.domain.witness else{return false};
                let Some(exact)=Self::product_place(c,&place.id) else{return false};
                let Some(paths)=self.field_paths(exact) else{return false};
                let incoming=BasicBlock::from_usize(*head).start_location();
                return !edges.is_empty() && edges.iter().all(|w|{
                    let MarkWitness::Edge(at,to)=*w else{return false};
                    if to!=incoming || !c.real_edge(at,to){return false}
                    self.seek(at,false);
                    paths.iter().all(|&i|!self.uninit.get().contains(i) && self.init.get().contains(i))
                });
            }
            if p.execution.shared_target.is_none() && !matches!(access,Access::Read|Access::SharedDuring|Access::SharedLoan|Access::ExclusiveLoan|Access::Reborrowed{..}){return true}
            let MarkWitness::DrawnSpan{to,avoid,..}=&p.domain.witness else{return true};
            let Some((run,_))=Self::sampling_points(c,&p.domain.witness) else{return false};
            let deny=|gaps:&mut Vec<Value>,msg:&str,at:Location|{
                gaps.push(json!({"reason":format!("recheck: {msg}"),"body":p.domain.body.def_index(),"node":p.node,
                    "at":format!("{at:?}"),"access":access,"place":place}));
                false
            };
            let l=place.id.local;
            if let Some(free)=gap {
                // Cross-check the claimed loan-free points with each
                // loan's rustc region and issuance, without relying on
                // the painted style or its set of interval endpoints.
                if free.writable && !c.mir.local_decls[l].mutability.is_mut(){return false}
                let mut matched=0;
                for &(bb,statement_index) in &free.cuts {
                    let point=Location{block:BasicBlock::from_usize(bb),statement_index};
                    if !c.reachable.contains(&point){return false}
                    matched+=1;
                    if free.writable && !c.bwf.input_facts.as_ref().is_some_and(|input|{
                        input.use_of_var_derefs_origin.iter().chain(&input.drop_of_var_derefs_origin)
                            .filter(|(arg,_)|*arg==l).all(|&(_,r)|c.raw.regions
                                .get(&r.as_u32()).is_some_and(|s|s.contains(&loc(point))))
                    }){return deny(gaps,"dead region at a claimed write",point)}
                    if free.movable {
                        c.live.seek_after_primary_effect(point);
                        if c.live.get().contains(l) &&
                            !(Self::final_value(c,l,&BTreeSet::from([point])) &&
                              Self::last_before_drop(c,l,&BTreeSet::from([point]))){
                            return deny(gaps,"live after claimed move",point)
                        }
                    }
                    self.loans.seek_before_primary_effect(point);
                    if self.loans.get().iter().any(|k|c.bwf.borrow_set.location_map().get_index(k.index())
                        .is_none_or(|(_,b)|b.borrowed_place().local==l)){
                        return deny(gaps,"outstanding borrow in gap",point)
                    }
                }
                if matched==0 || matched!=free.cuts.len() || !run.iter().any(|q|
                    free.cuts.contains(&(q.block.index(),q.statement_index))){return false}
            }
            for &cut in avoid {
                let at=origin(cut);
                if matches!(cut,Cut::OnEdge(..)) || !run.contains(&at){continue}
                if !matches!(cut,Cut::Before(_)) && to.contains(&Cut::Before(at)){continue}
                return deny(gaps,"crossed a competing mark",at)
            }
            if matches!(access,Access::ExclusiveLoan){
                let Some(exact)=Self::product_place(c,&place.id) else{return false};
                for &at in &run{
                    self.loans.seek_before_primary_effect(at);
                    if !self.loans.get().iter().any(|k|{
                        let Some((_,bd))=c.bwf.borrow_set.location_map().get_index(k.index()) else{return false};
                        let target=PlaceId::new(c.tcx,bd.borrowed_place());
                        matches!(bd.kind(),BorrowKind::Mut{..}) &&
                            (target.contains(&place.id)||place.id.contains(&target)) &&
                            p.execution.exclusive.as_ref().is_none_or(|n|n.id==target) &&
                            target.projection.iter().all(|e|matches!(e,crate::facts::EndProjection::Field(_))) &&
                            exact.projection.iter().all(|e|matches!(e,ProjectionElem::Field(..))) &&
                            Self::replay_active(c,k.index(),at)==Some(true) &&
                            absent.entry(k.index()).or_insert_with(||c.may_lack(k.index()))
                                .as_ref().is_some_and(|s|!s.contains(&at))
                    }){return deny(gaps,"no active exclusion on all incoming edges",at)}
                }
            }
            if !place.id.projection.is_empty(){return true}
            let Some(paths)=self.paths(l) else{return false};
            for &at in &run {
                self.uninit.seek_before_primary_effect(at);
                if paths.iter().any(|&i|self.uninit.get().contains(i)){
                    return deny(gaps,"access to missing component",at)
                }
                self.loans.seek_before_primary_effect(at);
                let mut must=false;
                for k in self.loans.get().iter(){
                    let Some((_,b))=c.bwf.borrow_set.location_map().get_index(k.index()) else{return false};
                    if b.borrowed_place().local!=l{continue}
                    let immutable=matches!(b.kind(),BorrowKind::Shared);
                    if matches!(access,Access::Read|Access::SharedDuring|Access::SharedLoan) && !immutable {
                        return deny(gaps,"read during exclusive loan",at)
                    }
                    if immutable==matches!(access,Access::SharedLoan) &&
                        (b.borrowed_place().projection.is_empty() || matches!(access,Access::Reborrowed{..}) ||
                            matches!(access,Access::ExclusiveLoan) && b.borrowed_place().projection.iter().all(|e|matches!(e,ProjectionElem::Field(..)))) &&
                        absent.entry(k.index()).or_insert_with(||c.may_lack(k.index())).as_ref().is_some_and(|s|!s.contains(&at)) {
                        must=true
                    }
                }
                if let Some(b)=p.execution.reborrow_entry{
                    let MarkWitness::DrawnSpan{from:Cut::OnEdge(a,to),..}=p.domain.witness else{return false};
                    if b!=to || !run.contains(&b) || p.arm!=Some((a,b)) || p.cue.is_none() ||
                        !matches!(c.term(a),Some(TerminatorKind::SwitchInt{..})) || !c.real_edge(a,b) ||
                        !c.mir.args_iter().any(|arg|arg==l) || c.definitions.contains_key(&l){return false}
                }
                if let Some(k)=p.execution.shared_target.filter(|_|p.execution.reborrow_entry.is_none_or(|b|b==at)){
                    let Some((issue,bd))=c.bwf.borrow_set.location_map().get_index(k) else{return false};
                    let Some((_,Rvalue::Ref(_,BorrowKind::Shared,src)))=c.assignment(*issue) else{return false};
                    if !matches!(access,Access::Read|Access::ReferenceSlot) || !matches!(c.mir.local_decls[l].ty.kind(),ty::Ref(_,_,m) if m.is_mut())
                        || src.local!=l || src.projection[..]!=[ProjectionElem::Deref] || bd.borrowed_place()!=*src
                        || !self.loans.get().iter().any(|v|v.index()==k)
                        || !absent.entry(k).or_insert_with(||c.may_lack(k)).as_ref().is_some_and(|s|!s.contains(&at)){
                        return deny(gaps,"missing immutable reborrow of target",at)
                    }
                }
                if !must && matches!(access,Access::SharedLoan|Access::ExclusiveLoan|Access::Reborrowed{..}){
                    return deny(gaps,"restriction missing on a predecessor",at)
                }
            }
            true
        })
    }

    // An outer arm can contain a let-else. Its failing path returns,
    // while the other path continues. The renderer may supply one
    // endpoint on each, so the original corridor need not exist.
    pub(super) fn split_partial(&mut self,c:&mut Compiler<'_, 'tcx>,p:&PlaceId,
        r:&Request,nodes:&[roxmltree::Node<'_, '_>],rows:&marks::Rows)
        ->Option<(Fact,String,MarkWitness)> {
        use crate::row_space::RowOf;
        let MarkWitness::Span{from,to}=&r.domain.witness else{return None};
        let ([Cut::AfterNormal(left)],[Cut::Before(right)])=(from.as_slice(),to.as_slice()) else{return None};
        let n=nodes.get(r.node)?;
        if !p.projection.is_empty() || n.attribute("data-rv-kind")!=Some("branch_line") ||
           n.attribute("data-rv-state")?.ends_with("_gray"){return None}
        let lo=n.attribute("data-rv-line")?.parse::<usize>().ok()?;
        let hi=n.attribute("data-rv-line-end")?.parse::<usize>().ok()?;
        if lo>=hi || c.run(*left,*right).is_some() || c.run(*right,*left).is_some(){return None}
        let owner=c.tcx.local_def_id_to_hir_id(c.mir.source.def_id().expect_local()).owner;
        let dom=c.mir.basic_blocks.dominators();
        let mut candidates=Vec::new();
        for m in &self.md.moves {
            let x=m.source;
            let path=self.md.move_paths[m.path].place;
            if path.local!=p.local || path.projection.is_empty() ||
                !x.dominates(*left,dom) || !x.dominates(*right,dom){continue}
            let span=c.mir.source_info(x).span;
            if span.from_expansion() || span.is_dummy(){continue}
            for h in c.tcx.hir_owner_nodes(owner).nodes.iter(){
                let rustc_hir::Node::LetStmt(s)=h.node else{continue};
                let (Some(init),Some(other))=(s.init,s.els) else{continue};
                let failure=c.mir.source_info(*left).span.source_callsite();
                let success=c.mir.source_info(*right).span.source_callsite();
                // On the failure edge the cleanup of the scrutinee
                // uses the trailing semicolon as its source span.
                if s.span.from_expansion() || !init.span.contains(span) ||
                    !(s.span.contains(failure) && failure.lo()>=other.span.hi()
                      && failure.hi()==s.span.hi() && success.lo()>=s.span.hi()) ||
                    c.tcx.row_of(init.span)!=c.tcx.end_row_of(init.span) ||
                    rows.get(&c.tcx.end_row_of(init.span).0)?.0>lo ||
                    rows.get(&c.tcx.end_row_of(s.span).0)?.0+1<hi{continue}
                candidates.push((x,PlaceId::new(c.tcx,path),s.span));
            }
        }
        let [(at,part,binding)]=candidates.as_slice() else{return None};
        // The closing brace of the then arm and the first expression
        // of its else arm can be on a single row. Exclude a sample only
        // when both the HIR and the two switch successors prove that
        // the sample is inside that sibling and cannot run on this leg.
        let other_leg=|end:Location| {
            let end_span=c.mir.source_info(end).span;
            if end_span.from_expansion() || end_span.is_dummy() ||
                c.run(*at,end).is_some() || c.run(end,*at).is_some(){return false}
            c.tcx.hir_owner_nodes(owner).nodes.iter().any(|h|{
                let rustc_hir::Node::Expr(expr)=h.node else{return false};
                let rustc_hir::ExprKind::If(cond,yes,Some(no))=expr.kind else{return false};
                if expr.span.from_expansion() || !yes.span.contains(*binding) ||
                    !yes.span.contains(c.mir.source_info(*right).span) ||
                    !no.span.contains(end_span) || c.tcx.end_row_of(yes.span)!=c.tcx.row_of(end_span) ||
                    n.attribute("data-rv-leg")!=Some(format!("{}.0",expr.hir_id.local_id.as_u32()).as_str()){
                    return false
                }
                c.reachable.iter().any(|&br|{
                    let Some(TerminatorKind::SwitchInt{targets,..})=c.term(br) else{return false};
                    if c.mir.source_info(br).span!=cond.span || !br.dominates(*at,dom) ||
                       !br.dominates(end,dom){return false}
                    let here=targets.target_for_value(1).start_location();
                    let there=targets.target_for_value(0).start_location();
                    here!=there && here.dominates(*at,dom) && there.dominates(end,dom)
                        && !here.dominates(end,dom) && !there.dominates(*at,dom)
                })
            })
        };
        let mut stops=BTreeSet::from([*left,*right]);
        let cuts=Self::visible_cuts(c,rows);
        for (_,set) in cuts.range(lo..hi){
            for &end in set{
                if other_leg(end){continue}
                if !at.dominates(end,dom){return None}
                stops.insert(end);
            }
        }
        let witness=MarkWitness::Union(stops.iter().map(|&end|MarkWitness::DrawnSpan{
            from:Cut::AfterNormal(*at),to:vec![Cut::Before(end)],avoid:vec![],arms:vec![]
        }).collect());
        let (fact,proof)=self.access(c,p,&witness)?;
        let Fact::Access{access:Access::Partial{missing,..},..}=&fact else{return None};
        if missing.id!=*part{return None}
        Some((fact,format!("let-else after {at:?} through {stops:?}, {proof}"),witness))
    }

    pub fn access(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &PlaceId,
        w: &MarkWitness,
    ) -> Option<(Fact, String)> {
        if c.shadowed.contains(&p.local) {
            return None;
        }
        let exact = Self::product_place(c, p)?;
        let place = c.named(exact)?;
        let paths = self.field_paths(exact)?;
        if self.last_visit.as_ref().is_none_or(|(prior, _)| prior != w) {
            let samples =
                Self::sampling_points(c, w).map(|(run, span)| (std::rc::Rc::new(run), span));
            self.last_visit = Some((w.clone(), samples));
        }
        let (run, span) = self.last_visit.as_ref()?.1.clone()?;
        // A padded segment may reach an exit after the local's
        // StorageDead. Require the same denial throughout the live
        // portion, the exact death, and no intervening StorageLive in
        // the entire corridor. The expired slot remains unreadable.
        if let MarkWitness::Span { from, to } = w {
            if p.projection.is_empty() && from.len() > 1 && to.len() == 1 {
                let change = |at: Location| {
                    c.mir[at.block]
                        .statements
                        .get(at.statement_index)
                        .and_then(|s| match s.kind {
                            StatementKind::StorageLive(l) if l == p.local => Some(true),
                            StatementKind::StorageDead(l) if l == p.local => Some(false),
                            _ => None,
                        })
                };
                let deaths: Vec<_> = run
                    .iter()
                    .copied()
                    .filter(|&at| change(at) == Some(false))
                    .collect();
                if let &[death] = deaths.as_slice() {
                    if run.iter().all(|&at| change(at) != Some(true)) {
                        let mut live = 0;
                        let mut dead = 0;
                        let valid = run.iter().all(|&at| {
                            self.dead.seek_before_primary_effect(at);
                            if self.dead.get().contains(p.local) {
                                dead += 1;
                                self.seek(at, false);
                                return self.uninit.get().contains(paths[0])
                                    && !self.init.get().contains(paths[0]);
                            }
                            live += 1;
                            matches!(
                                self.sample(c, exact, &paths, at),
                                Some(Access::Moved { .. })
                            )
                        });
                        if valid && live>0 && dead>0 && from.iter().all(|s|matches!(s,Cut::OnEdge(_,z) if {
                            self.dead.seek_before_primary_effect(*z); !self.dead.get().contains(p.local)
                        })){
                            return Some((Fact::Access{iterator:false,place,cleanup_holder:None,gap:None,owned_type:None,holder:None,copy:false,access:Access::UntilDead,readable_fields:vec![],span},format!("MoveOut before each of {live} active points to StorageDead at {death:?}; {dead} dead points before stop, no StorageLive")))
                        }
                    }
                }
            }
        }
        let start = *run.first()?;
        let mut access = (|| {
            let mut access = self
                .sample(c, exact, &paths, start)
                .or_else(|| self.reference_slot(c, exact, &paths, start))?;
            for &at in run.iter().skip(1) {
                let a = self
                    .sample(c, exact, &paths, at)
                    .or_else(|| self.reference_slot(c, exact, &paths, at))?;
                access = match (&access, &a) {
                    (
                        Access::ReferenceSlot,
                        Access::Read | Access::SharedLoan | Access::ExclusiveLoan,
                    )
                    | (
                        Access::Read | Access::SharedLoan | Access::ExclusiveLoan,
                        Access::ReferenceSlot,
                    ) => Access::ReferenceSlot,
                    (Access::SharedLoan, Access::Read) | (Access::Read, Access::SharedLoan)
                    | (Access::SharedDuring, Access::SharedLoan | Access::Read) => Access::SharedDuring,
                    (Access::StoredValue,Access::Read) | (Access::Read,Access::StoredValue) => Access::StoredValue,
                    (
                        Access::Partial { missing, readable },
                        Access::Partial {
                            missing: other,
                            readable: r,
                        },
                    ) if missing == other && readable != r => Access::Partial {
                        missing: missing.clone(),
                        readable: None,
                    },
                    (Access::Partial { missing, .. }, Access::Partial { missing: other, .. })
                        if missing != other =>
                    {
                        Access::PartMoved {
                            missing: None,
                            readable: None,
                        }
                    }
                    (
                        Access::Partial { missing, readable },
                        Access::PartMoved {
                            missing: other,
                            readable: r,
                        },
                    )
                    | (
                        Access::PartMoved {
                            missing: other,
                            readable: r,
                        },
                        Access::Partial { missing, readable },
                    ) => Access::PartMoved {
                        missing: other.as_ref().filter(|p| *p == missing).cloned(),
                        readable: if readable == r {
                            readable.clone()
                        } else {
                            None
                        },
                    },
                    (
                        Access::PartMoved { missing, readable },
                        Access::PartMoved {
                            missing: other,
                            readable: r,
                        },
                    ) => Access::PartMoved {
                        missing: if missing == other {
                            missing.clone()
                        } else {
                            None
                        },
                        readable: if readable == r {
                            readable.clone()
                        } else {
                            None
                        },
                    },
                    (Access::Moved { .. }, Access::Moved { .. }) if access != a => {
                        Access::Moved { possible: true }
                    }
                    (Access::BoxContents { .. }, Access::BoxContents { .. }) if access != a => {
                        Access::BoxContents { possible: true }
                    }
                    (x, y) if x == y => access,
                    _ => return None,
                };
            }
            Some(access)
        })()
        .or_else(|| self.refill(c, exact, &paths, &run, w))?;
        // A short or merged interval can include an arm that disagrees
        // with a global positive permission at the boundary. Use these
        // homes only for a denial by static analysis.
        if matches!(
            access,
            Access::Read | Access::SharedLoan | Access::SharedDuring | Access::ExclusiveLoan
        ) {
            let MarkWitness::DrawnSpan {
                from,
                to,
                arms,
                avoid,
            } = w
            else {
                return None;
            };
            let stop = match to.as_slice() {
                [Cut::Before(z)] => z,
                [Cut::OnEdge(a, z)] if c.real_edge(*a, *z) && c.prev.get(z)?.as_slice() == [*a] => {
                    z
                }
                [Cut::OnEdge(_, z)] if place.ty != Category::Value && access == Access::Read => {
                    access = Access::ReferenceSlot;
                    z
                }
                _ => return None,
            };
            let first = match *from {
                Cut::Before(at) | Cut::OnEdge(_, at) => at,
                Cut::AfterNormal(at) => *c.next.get(&at)?.first()?,
                _ => return None,
            };
            if access != Access::ReferenceSlot {
                if first==*stop {return None}
                let (corridor,_)=c.interval(*from,first,*stop,avoid,arms)?;
                // A use after taking the opposite branch can extend a
                // reference beyond the measured interval. A statement
                // that the binding holds a reference remains distinct
                // from permission to extend its loan on that branch.
                if place.ty!=Category::Value && access==Access::Read &&
                    corridor.iter().any(|x|x!=stop && c.next.get(x).into_iter().flatten().any(|z|
                        c.real_edge(*x,*z) && !c.mir[z.block].is_cleanup && !corridor.contains(z))) {
                    access=Access::ReferenceSlot;
                }
            }
        }
        // A selected predecessor reaching a shared suffix has to
        // establish the denial itself. A different arm can be the
        // sole reason for uncertainty at the merge.
        if matches!(
            access,
            Access::Moved { possible: true }
                | Access::BoxContents { possible: true }
                | Access::Unavailable
                | Access::PartMoved { .. }
        ) {
            let pred = match w {
                MarkWitness::Edge(a, b)
                | MarkWitness::DrawnSpan {
                    from: Cut::OnEdge(a, b),
                    ..
                } => Some((*a, *b)),
                _ => None,
            };
            if let Some((a, b)) = pred {
                if c.prev.get(&b)?.len() > 1 {
                    self.seek(a, true);
                    if !paths.iter().any(|&i| self.uninit.get().contains(i)) {
                        return None;
                    }
                }
            }
        }
        if access == (Access::Moved { possible:false }) && p.projection.is_empty()
            && run.iter().any(|&at| !self.last_move(c, paths[0], at, true, false)) {
            if let Some(history) = self.late_move(c, paths[0], &run.iter().copied().collect::<Vec<_>>()) {
                access = history;
            }
        }
        let mut readable_fields=Vec::new();
        if matches!(access,Access::Partial{..}|Access::PartMoved{..}) {
            self.readable_components(c,exact,&run,&mut readable_fields);
        }
        Some((
            Fact::Access {
                iterator: c.iterators.contains(&place.id.local),
                place,
                access,
                readable_fields,
                holder:None,
                cleanup_holder:None,
                owned_type:None,
                gap:None,
                copy:c.tcx.type_is_copy_modulo_regions(c.mir.typing_env(c.tcx),c.tcx.erase_and_anonymize_regions(exact.ty(c.mir,c.tcx).ty)),
                span,
            },
            format!(
                "rustc initialization and loans at {} points, first {start:?}, last {:?}",
                run.len(),
                run.last()?
            ),
        ))
    }

    // Check every incoming edge separately. Only terminators without a
    // success-only local definition admit the simple outgoing snapshot.
    pub fn join(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &PlaceId,
        at: Location,
    ) -> Option<(Fact, String)> {
        if at.statement_index != 0
            || c.prev
                .get(&at)?
                .iter()
                .filter(|&&a| c.real_edge(a, at))
                .count()
                < 2
        {
            return None;
        }
        // A shared epilogue can merge two return paths, or just their
        // cleanup ladders. Require an executable continuation while the
        // binding still exists, before its cleanup or redefinition.
        let mut work = vec![at];
        let mut seen = BTreeSet::new();
        let mut continues = false;
        while let Some(x) = work.pop() {
            if !seen.insert(x) || c.mir[x.block].is_cleanup { continue }
            if let Some(s) = c.mir[x.block].statements.get(x.statement_index) {
                match &s.kind {
                    StatementKind::StorageDead(l) | StatementKind::StorageLive(l) if *l == p.local => continue,
                    StatementKind::Assign(pair) if pair.0.local != RETURN_PLACE => { continues = true; break }
                    _ => {}
                }
            } else {
                match c.term(x)? {
                    TerminatorKind::Drop {place,replace:true,..} if place.local==p.local=>{
                        // A replacement joins before the old value’s
                        // conditional drop, then initializes a new value.
                        continues=true;break
                    }
                    TerminatorKind::Drop { place, .. } if place.local == p.local => continue,
                    TerminatorKind::Call { .. } | TerminatorKind::SwitchInt { .. } | TerminatorKind::Assert { .. } => { continues = true; break }
                    _ => {}
                }
            }
            work.extend(c.next.get(&x)?.iter().copied().filter(|&y| c.real_edge(x,y)));
        }
        if !continues {return None}
        let root = Self::product_place(c, p)?;
        let place = c.named(root)?;
        let paths = self.field_paths(root)?;
        let mut incoming = vec![];
        let mut real = BTreeSet::new();
        // Walk back through a nested merge only if no intervening
        // operation changes the selected path. A predecessor with
        // mixed dataflow bits is never itself counted as an arm.
        let mut work: Vec<_> = c.prev.get(&at)?.iter().map(|&p| (p, at)).collect();
        let mut seen = BTreeSet::new();
        while let Some((pred, end)) = work.pop() {
            if !c.real_edge(pred, end) || !seen.insert((pred, end)) {
                continue;
            }
            if matches!(c.term(pred),Some(TerminatorKind::Call{destination,..}) if destination.local==p.local)
            {
                return None;
            }
            self.seek(pred, true);
            let available = self.init.get().contains(paths[0])
                && paths.iter().all(|&i| !self.uninit.get().contains(i));
            let missing = paths
                .iter()
                .any(|&i| self.uninit.get().contains(i) && !self.init.get().contains(i));
            if available || missing {
                real.insert(available);
                incoming.push((format!("{pred:?} -> {end:?}"), available));
            } else {
                if self.md.loc_map[pred].iter().any(|&i|self.md.move_paths[self.md.moves[i].path].place.local==p.local) ||
                    self.md.init_loc_map[pred].iter().any(|&i|self.md.move_paths[self.md.inits[i].path].place.local==p.local) ||
                    matches!(c.term(pred),Some(TerminatorKind::Drop{place,..}) if place.local==p.local) ||
                    c.mir[pred.block].statements.get(pred.statement_index).is_some_and(|s|
                        matches!(s.kind,StatementKind::StorageLive(l)|StatementKind::StorageDead(l) if l==p.local)){return None}
                work.extend(c.prev.get(&pred)?.iter().map(|&z| (z, pred)));
            }
        }
        if real.len() != 2 {
            return None;
        }
        self.seek(at, false);
        if !paths.iter().any(|&i| self.uninit.get().contains(i)) {
            return None;
        }
        let mut moved = None;
        if self.uninit.get().contains(paths[0]) {
            let mut prefix = Some(paths[0]);
            while let Some(path) = prefix {
                if self.moved_before(c, path, at) {
                    moved = c.named(self.md.move_paths[path].place);
                    break;
                }
                prefix = self.md.move_paths[path].parent
            }
        }
        Some((
            Fact::Join {
                place,
                incoming,
                moved,
            },
            format!("MaybeUninitializedPlaces at {at:?}"),
        ))
    }
}

// The implicit drop before an assignment exists even when the
// old value has already moved. Distinguish a retained replacement
// from reinitializing an empty slot. Handle only direct stores and
// a single uninterrupted chain of prerequisites.
impl<'a, 'tcx> State<'a, 'tcx> {
    fn assigned_again(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        id: &PlaceId,
    ) -> Option<Reassignment> {
        let (p, Rvalue::Use(Operand::Move(_))) = c.assignment(at)? else {
            return None;
        };
        if PlaceId::new(c.tcx, *p) != *id || c.string_origin(p.ty(c.mir, c.tcx).ty).is_none() {
            return None;
        }
        let &[drop] = c.prev.get(&at)?.as_slice() else {
            return None;
        };
        if !matches!(c.term(drop),Some(TerminatorKind::Drop{place,replace:true,target,..})
            if p==place && target.start_location()==at)
        {
            return None;
        }
        if let Some((
            Fact::Drop {
                decision: DropDecision::Replacement { .. },
                flag: false,
                block,
                ..
            },
            _,
        )) = self.destruction(c, id, drop, false, None, &MarkWitness::Point(Cut::At(drop)))
        {
            return Some(Reassignment::Replaced { drop, block });
        }
        let l = p.as_local()?;
        let path = self.paths(l)?[0];
        self.seek(drop, false);
        if self.init.get().contains(path) || !self.uninit.get().contains(path) {
            return None;
        }
        let mut cursor = drop;
        for _ in 0..64 {
            let &[prev] = c.prev.get(&cursor)?.as_slice() else {
                return None;
            };
            if !c.only_return(prev, cursor) || prev == drop {
                return None;
            }
            let step = &c.raw.mir.steps[&loc(prev)];
            if matches!(c.assignment(prev),Some((other,Rvalue::Use(Operand::Move(q)))) if q==p && other.local!=l)
            {
                self.seek(prev, false);
                return (self.init.get().contains(path) && !self.uninit.get().contains(path))
                    .then_some(Reassignment::Restored { moved: prev });
            }
            if step.defs.contains(&l.as_u32())
                || step.uses.contains(&l.as_u32())
                || matches!(c.mir[prev.block].statements.get(prev.statement_index).map(|s|&s.kind),
                    Some(StatementKind::StorageLive(k)|StatementKind::StorageDead(k)) if *k==l)
            {
                return None;
            }
            cursor = prev;
        }
        None
    }
    pub(super) fn reassignment(&mut self, c: &Compiler<'_, 'tcx>, r: &mut Proven) {
        let Some(at) = r.delivery() else { return };
        match &mut r.fact {
            Fact::Result {
                dest,
                via:
                    ResultPath::Staged {
                        copy: false,
                        assignment,
                        ..
                    },
                ..
            } if dest.components.is_empty() => {
                *assignment = self.assigned_again(c, at, &dest.id);
                if let Some(a) = assignment {
                    r.evidence.push_str(&format!("; assignment {a:?}"))
                }
            }
            Fact::Store {
                dest,
                origin: origin @ Some(StoreOrigin::OwnedString),
                ..
            } => {
                if let Some(assignment) = self.assigned_again(c, at, &dest.id) {
                    r.evidence.push_str(&format!("; assignment {assignment:?}"));
                    let needs_mut = c.assignment(at).and_then(|(p, _)| c.mut_binding(*p));
                    *origin = Some(StoreOrigin::StringAgain {
                        assignment,
                        needs_mut,
                    })
                }
            }
            _ => {}
        }
    }
}

impl<'a, 'tcx> State<'a, 'tcx> {
    // A straight walk to a single previous join cannot certify a
    // chain of diamonds, or a loop where the first iteration differs
    // from later iterations. Work backwards from the frontier. A
    // positive history needs the original issue, an unbroken region,
    // and the same bit in Borrows on each step. A negative history
    // must reach entry without the issue, or leave its region. A cycle
    // is never positive evidence for either history.
    pub(super) fn merged_exit(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &PlaceId,
        site: LoanSite,
        at: Location,
        to: Location,
    ) -> Option<(Fact, String)> {
        let (issue, loan) = c.issued(site)?;
        let k = loan.index?;
        let cleanup=if c.diverging(at,to){Some(EndLink::Unwind{cleanup:format!("{to:?}")})}else{None};
        if !p.contains(&loan.source.id)
            || !(c.real_edge(at, to)||cleanup.is_some())
            || !c.reachable.contains(&issue)
            || c.ends(issue, &loan, at, to)
            || self.in_scope(k, to, false)
        {
            return None;
        }
        let region = c.raw.regions.get(&loan.region)?;
        let result = |loan, possible, link| Fact::End {
            loan,
            possible,
            link,
            returning: None,
            purpose: None,
            guard_end: None,
            secondary: None,
            operand: None,
        };
        if region.contains(&loc(to)) {
            if cleanup.is_some(){return None}
            // StorageDead can kill the loan of *r while an outlives
            // constraint carries the inferred region onwards. This is
            // a compiler loan kill. It grants no use of the referent.
            let (l, replaced) = match &c.mir[at.block].statements.get(at.statement_index)?.kind {
                StatementKind::StorageDead(l) => (*l, false),
                StatementKind::Assign(q) if matches!(q.1, Rvalue::Use(_) | Rvalue::Ref(..)) => {
                    (q.0.as_local()?, true)
                }
                _ => return None,
            };
            if !self.in_scope(k, at, false)
                || self.in_scope(k, at, true)
                || !c.raw.killed.contains(&(k as u32, loc(at)))
                || !c.continuous(k, at)
            {
                return None;
            }
            let (_, Rvalue::Ref(_, _, q)) = c.assignment(issue)? else {
                return None;
            };
            if q.local != l
                || !matches!(q.projection.first(), Some(ProjectionElem::Deref))
                || !c.mir.local_decls[l].ty.is_ref()
            {
                return None;
            }
            let base = c.named(Place::from(l))?;
            if replaced {
                let evidence = format!(
                    "bw{k} at {issue:?} killed by {} at {at:?}, region '?{} contains {to:?}",
                    c.raw.mir.steps[&loc(at)].stmt,
                    loan.region
                );
                return Some((
                    result(loan, None, Some(EndLink::Repointed { base })),
                    evidence,
                ));
            }
            let evidence=format!("bw{k} at {issue:?} killed by StorageDead({l:?}) at {at:?}, region '?{} contains {to:?}",loan.region);
            return Some((
                result(loan, None, Some(EndLink::Retired { base })),
                evidence,
            ));
        }
        if !self.in_scope(k, at, false) || !self.in_scope(k, at, true) || !region.contains(&loc(at))
        {
            return None;
        }
        let mut active = None;
        let mut absent = None;
        let mut incomplete = false;
        let mut todo = vec![at];
        let mut seen = BTreeSet::new();
        let mut toward = BTreeMap::new();
        while let Some(n) = todo.pop() {
            if !seen.insert(n) {
                continue;
            }
            if n == issue {
                if !self.in_scope(k, n, true) {
                    return None;
                }
                active = Some(n);
                continue;
            }
            if n == Location::START || !region.contains(&loc(n)) {
                if !self.in_scope(k, n, true) {
                    absent.get_or_insert(n);
                } else {
                    incomplete = true
                }
                continue;
            }
            // A suffix of an arm can already lie in the common
            // inferred region, even though this loan never reaches it.
            // Both Borrows samples must be empty. A later issue cannot
            // occur in the suffix we just walked back through.
            if !self.in_scope(k, n, false) && !self.in_scope(k, n, true) {
                // Repointing a pointer can turn off the bit while
                // keeping its old referent borrowed. Require a
                // separately absent lifetime, independent of kills.
                if !c.live_since(issue, None, loan.region, n) {
                    absent.get_or_insert(n);
                } else {
                    incomplete = true
                }
                continue;
            }
            if c.raw.killed.contains(&(k as u32, loc(n)))
                || !self.in_scope(k, n, false)
                || !self.in_scope(k, n, true)
            {
                incomplete = true;
                continue;
            }
            let mut incoming = false;
            for &pred in c.prev.get(&n)? {
                if c.real_edge(pred, n) {
                    incoming = true;
                    if !seen.contains(&pred) && !toward.contains_key(&pred) {
                        toward.insert(pred, n);
                        todo.push(pred)
                    }
                }
            }
            if !incoming {
                return None;
            }
        }
        let start = active?;
        if let Some(off) = absent {
            let mut suffix = BTreeSet::from([at]);
            let mut a = start;
            while let Some(&b) = toward.get(&a) {
                suffix.insert(b);
                a = b;
            }
            let mut b = off;
            let missing = loop {
                let n = *toward.get(&b)?;
                if suffix.contains(&n) {
                    break b;
                }
                b = n;
            };
            let join = toward[&missing];
            let mut present = start;
            while toward.get(&present) != Some(&join) {
                present = *toward.get(&present)?
            }
            if present == missing {
                return None;
            }
            let possible = SplitLoan {
                join: format!("{join:?}"),
                present: format!("{present:?}"),
                absent: format!("{missing:?}"),
            };
            let evidence=format!("bw{k} issued at {start:?}, absent at {off:?}, histories meet at {join:?}, in scope at {at:?}, absent at {to:?}");
            Some((result(loan, Some(possible), cleanup), evidence))
        } else if !incomplete {
            let evidence=format!("bw{k} continuous from {start:?} on all real predecessors ({} steps) to {at:?}, absent at {to:?}",seen.len());
            Some((result(loan, None, cleanup), evidence))
        } else {
            None
        }
    }
}

impl<'tcx> State<'_, 'tcx> {
    // Replay reachability for one tracked loan. Keep both histories
    // at a join and iterate around loops until neither can grow. The
    // compiler's may-bit alone also incorporates imaginary guard edges.
    // Require a real history bringing the bit, as well as agreement
    // with the compiler at issue, boundary and successor.
    pub(super) fn tracked_cut(
        &mut self,
        c: &mut Compiler<'_, 'tcx>,
        p: &PlaceId,
        site: LoanSite,
        at: Location,
        to: Location,
    ) -> Option<(Fact, String)> {
        let (issue, loan) = c.issued(site)?;
        let k = loan.index?;
        if !p.contains(&loan.source.id)
            || !c.real_edge(at, to)
            || c.ends(issue, &loan, at, to)
            || !c.reachable.contains(&issue)
            || !self.in_scope(k, issue, true)
            || !self.in_scope(k, at, false)
            || self.in_scope(k, to, false)
        {
            return None;
        }
        let region = c.raw.regions.get(&loan.region)?;
        if !region.contains(&loc(at)) {
            return None;
        }
        // A reborrow can cease to be tracked when the *reference*
        // goes out of scope, even while its inferred region continues.
        // Require the kill, both Borrows states and a direct dereference
        // through this exact storage slot. Do not infer a free pointee.
        let mut storage_ended=false;
        let replacement = if region.contains(&loc(to)) {
            if self.in_scope(k, at, true) || !c.raw.killed.contains(&(k as u32, loc(at))) {
                return None;
            }
            let dst=if let Some((d,_))=c.assignment(at){*d}
                else if let StatementKind::StorageDead(local)=c.mir[at.block].statements.get(at.statement_index)?.kind {
                    storage_ended=true;
                    Place::from(local)
                }else{return None};
            let (_, Rvalue::Ref(_, _, q)) = c.assignment(issue)? else {
                return None;
            };
            if !dst.ty(c.mir, c.tcx).ty.is_ref()
                || dst.local != q.local
                || !PlaceId::new(c.tcx, dst).contains(&PlaceId::new(c.tcx, *q))
                || q.projection.get(dst.projection.len()) != Some(&ProjectionElem::Deref)
            {
                return None;
            }
            Some(c.named(dst)?)
        } else {
            if !self.in_scope(k, at, true) {
                return None;
            }
            None
        };
        let mut seen = BTreeSet::new();
        let mut work = vec![(Location::START, false)];
        while let Some((n, before)) = work.pop() {
            if !seen.insert((n, before)) {
                continue;
            }
            let after = n == issue || before && !c.raw.killed.contains(&(k as u32, loc(n)));
            for &z in c.next.get(&n)? {
                if c.real_edge(n, z) {
                    work.push((z, after && region.contains(&loc(z))))
                }
            }
        }
        if !seen.contains(&(at, true)) {
            return None;
        }
        let conditional = seen.contains(&(at, false));
        let states = seen.len();
        let evidence=format!("bw{k} at {issue:?}, {states} real location/state pairs, conditional={conditional}, replacement={replacement:?}, tracked at {at:?}, absent at {to:?}");
        if conditional && replacement.is_none() && c.live_since(issue, None, loan.region, at) {
            // Not an alternative issuance. A kill on one predecessor
            // removed the old access path but the same holding slot
            // survives, with the same region, on *every* predecessor.
            let (_, Rvalue::Ref(_, _, q)) = c.assignment(issue)? else {
                return None;
            };
            if !q.iter_projections().any(|(base, e)| {
                matches!(e, ProjectionElem::Deref) && base.ty(c.mir, c.tcx).ty.is_ref()
            }) {
                return None;
            }
            let holder = loan.receiver.clone()?;
            let local = holder.id.local;
            if !holder.id.projection.is_empty()
                || c.exposed.contains(&local)
                || c.definitions.get(&local)?.as_slice() != [issue]
                || !c.dead_on_entry(at, local)
            {
                return None;
            }
            let evidence=format!("{evidence}; unique {local:?} from {issue:?}, continuous region '?{} without path kills, dead before {at:?}",loan.region);
            return Some((
                Fact::Duration {
                    loan,
                    holder,
                    states,
                },
                evidence,
            ));
        }
        let link = Some(if storage_ended {
            EndLink::StorageKilled{base:replacement?,conditional,states}
        } else {
            // The kill is a write to a specific reference slot. Name the
            // issuing reborrow only when it dereferences that exact slot
            // and there is a single unexpanded source row for the loan.
            let through_line = replacement.as_ref().and_then(|base| {
                use crate::row_space::RowOf;
                let (_, Rvalue::Ref(_, BorrowKind::Mut { kind: MutBorrowKind::Default }, q)) =
                    c.assignment(issue)? else { return None };
                let span = c.mir.source_info(issue).span;
                if conditional || base.id.projection.is_empty()
                    || c.shadowed.contains(&base.id.local)
                    || loan.kind != LoanKind::Mutable
                    || q.projection.len() != base.id.projection.len() + 1
                    || loan.source.id != PlaceId::new(c.tcx, *q)
                    || span.is_dummy() || span.from_expansion() || c.tcx.row_of(span) != c.tcx.end_row_of(span)
                {
                    return None;
                }
                Some(c.rows.get(&c.tcx.row_of(span).0)?.0)
            });
            EndLink::Tracked { replacement, conditional, states, through_line }
        });
        Some((
            Fact::End {
                loan,
                link,
                possible: None,
                returning: None,
                purpose: None,
                guard_end: None,
                secondary: None,
                operand: None,
            },
            evidence,
        ))
    }
}

impl<'tcx> State<'_, 'tcx> {
    // FalseEdge imposes restrictions even when an earlier pattern
    // always wins. Never narrate an execution there. State the
    // compiler bit transition on a reachable boundary, and only if
    // every region-continuous path from the native issue to this
    // boundary traverses an imaginary edge.
    pub(super) fn analysis_only(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        p: &PlaceId,
        site: LoanSite,
        at: Location,
        to: Location,
    ) -> Option<(Fact, String)> {
        let (issue, loan) = c.issued(site)?;
        let k = loan.index?;
        if !p.contains(&loan.source.id)
            || !c.real_edge(at, to)
            || !self.in_scope(k, issue, true)
            || !self.in_scope(k, at, false)
            || !self.in_scope(k, at, true)
            || self.in_scope(k, to, false)
        {
            return None;
        }
        let region = c.raw.regions.get(&loan.region)?;
        if !region.contains(&loc(at)) || region.contains(&loc(to)) {
            return None;
        }
        let mut seen = BTreeSet::new();
        // A skipped pattern can be unreachable *before* the
        // issuance. In that case show an imaginary predecessor
        // between entry and issue too. Its region need not include
        // any of those earlier points.
        let unreachable = !c.reachable.contains(&issue);
        if unreachable && !c.next.contains_key(&issue) {
            return None;
        }
        let mut stack = vec![(at, unreachable)];
        while let Some((n, imaginary)) = stack.pop() {
            if !seen.insert((n, imaginary)) {
                continue;
            }
            if n == issue {
                if !imaginary {
                    return None;
                }
                continue;
            }
            if !region.contains(&loc(n)) {
                continue;
            }
            for &a in c.prev.get(&n)? {
                let false_edge = matches!(c.term(a),Some(TerminatorKind::FalseEdge{real_target,..}|
                    TerminatorKind::FalseUnwind{real_target,..}) if real_target.start_location()!=n);
                stack.push((a, imaginary || false_edge))
            }
        }
        if !seen.contains(&(issue, true)) {
            return None;
        }
        let checked = seen.len();
        let evidence=format!("bw{k} at {issue:?}, unreachable={unreachable}; imaginary edges on all continuous routes ({checked} states); Borrows leaves at {at:?}->{to:?}");
        let link = Some(EndLink::Analysis {
            unreachable,
            checked,
        });
        Some((
            Fact::End {
                loan,
                link,
                possible: None,
                returning: None,
                purpose: None,
                guard_end: None,
                secondary: None,
                operand: None,
            },
            evidence,
        ))
    }
}

impl<'tcx> State<'_, 'tcx> {
    // Explain why this operation can use a definite value. A
    // non-returning call isn't an uninitialized predecessor. Require
    // an actual never-typed call, *every* real leg of one switch,
    // every reaching definition, and rustc's initialization result.
    fn diverging_alternative(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        at: Location,
        loan: &Loan,
    ) -> Option<BorrowUse> {
        let (_, Rvalue::Ref(_, BorrowKind::Shared, p)) = c.assignment(at)? else {
            return None;
        };
        let l = p.as_local()?;
        if c.named(*p)?.id != loan.source.id || loan.source.ty != Category::Value {
            return None;
        }
        let entry = at.block.start_location();
        let incoming = c
            .prev
            .get(&entry)?
            .iter()
            .copied()
            .filter(|&a| c.real_edge(a, entry))
            .collect::<Vec<_>>();
        let mut seen = BTreeSet::new();
        let mut split = None;
        let mut definitions = vec![];
        if incoming.len() >= 2 {
            for &a in &incoming {
                let (test, leg) = c.branch(a)?;
                if split.replace(test).is_some_and(|s| s != test)
                    || !seen.insert(leg)
                    || !matches!(c.term(a),Some(TerminatorKind::Call{destination,target:Some(b),..}) if destination==p && *b==at.block)
                    || c.run(leg, a).is_none()
                {
                    return None;
                }
                definitions.push(a)
            }
        } else if let &[test] = incoming.as_slice() {
            if !matches!(c.term(test), Some(TerminatorKind::SwitchInt { .. })) {
                return None;
            }
            split = Some(test);
            seen.insert(entry);
        } else {
            return None;
        }
        let split = split?;
        if c.mir.source_info(split).span.from_expansion() || !c.prerequisites(split)?.is_empty() {
            return None;
        }
        let choices = c.next.get(&split)?;
        if choices.len() != seen.len() + 1 || !seen.iter().all(|&leg| c.real_edge(split, leg)) {
            return None;
        }
        if seen.iter().any(|&leg| c.passing_assertion(split, leg).is_some()) {
            return None;
        }
        let mut other = *choices.iter().find(|x| !seen.contains(*x))?;
        let mut path = BTreeSet::new();
        let diverges = loop {
            if !path.insert(other.block)
                || !c.reachable.contains(&other)
                || other.block == entry.block
            {
                return None;
            }
            let exit = c.mir.terminator_loc(other.block);
            if matches!(c.term(exit),Some(TerminatorKind::Call{target:None,destination,..}) if destination.ty(c.mir,c.tcx).ty.is_never())
            {
                break exit;
            }
            let mut next = c.next[&exit]
                .iter()
                .copied()
                .filter(|&x| c.real_edge(exit, x));
            other = next.next()?;
            if next.next().is_some() {
                return None;
            }
        };
        let paths = self.paths(l)?;
        if !definitions.is_empty() {
            self.seek(split, false);
            if self.init.get().contains(paths[0]) || !self.uninit.get().contains(paths[0]) {
                return None;
            }
            for i in 0..at.statement_index {
                let loc = Location {
                    block: at.block,
                    statement_index: i,
                };
                if self.md.init_loc_map[loc]
                    .iter()
                    .any(|&n| self.md.move_paths[self.md.inits[n].path].place.local == l)
                {
                    return None;
                }
            }
        }
        self.seek(at, false);
        if !self.init.get().contains(paths[0])
            || paths.iter().any(|&i| self.uninit.get().contains(i))
        {
            return None;
        }
        Some(BorrowUse::AfterDivergence {
            split,
            diverges,
            definitions,
        })
    }
    pub(super) fn explain_use(&mut self, c: &Compiler<'_, 'tcx>, r: &mut Proven) {
        if r.capture.is_some() {
            return;
        }
        let MarkWitness::Point(Cut::At(at)) = r.domain.witness else {
            return;
        };
        match &mut r.fact {
            Fact::Borrow { loan, usage, .. }
                if usage.is_none() && loan.kind == LoanKind::Shared && loan.via.is_none() =>
            {
                if let Some(reason) = self.diverging_alternative(c, at, loan) {
                    r.evidence.push_str(&format!(
                        "; initialized on all arrivals to {at:?}, {reason:?}"
                    ));
                    *usage = Some(reason);
                }
            }
            Fact::Store {
                dest,
                origin,
                stored: None,
                iterator: false,
            } if origin.is_none()
                && dest.ty == Category::Value
                && !dest.id.projection.is_empty() =>
            {
                let Some((p, _)) = c.assignment(at) else {
                    return;
                };
                if PlaceId::new(c.tcx, *p) != dest.id {
                    return;
                }
                let Some(binding) = c.mut_binding(*p) else {
                    return;
                };
                let Some(paths) = self.paths(p.local) else {
                    return;
                };
                // A first field initialization alone cannot prove that
                // mut was necessary. Demand a fully initialized root.
                self.seek(at, false);
                if self.init.get().contains(paths[0])
                    && paths.iter().all(|&i| !self.uninit.get().contains(i))
                {
                    *origin = Some(StoreOrigin::Update { binding });
                    r.evidence.push_str(&format!(
                        "; mutable binding {:?}, whole initialized before {at:?}",
                        p.local
                    ));
                }
            }
            _ => (),
        }
    }
}


// Prove the relation using the HIR scopes and distinct declaration
// sites. Two like spellings or numbered display names do not suffice.
impl Compiler<'_, '_>{
    fn shadow_pair(&self,subject:Local)->Option<(Local,Local)>{
        use rustc_hir::{Node,PatKind};
        let name=self.raw.mir.names.get(&subject.as_u32())?;
        let mut vars=self.names.keys().copied().filter(|l|self.raw.mir.names.get(&l.as_u32())==Some(name));
        let one=vars.next()?;
        let two=vars.next()?;
        if vars.next().is_some() || self.names[&one]==self.names[&two]{return None}
        let binding=|l:Local|{
            let d=&self.mir.local_decls[l];
            let id=d.source_info.scope.lint_root(&self.mir.source_scopes)?;
            let Node::Pat(p)=self.tcx.hir_node(id) else{return None};
            let PatKind::Binding(_,key,ident,None)=p.kind else{return None};
            if key!=id || p.span.from_expansion() || ident.name.as_str()!=name{return None}
            let mut parents=self.tcx.hir_parent_iter(id);
            let (_,Node::LetStmt(s))=parents.next()? else{return None};
            if s.pat.hir_id!=id || s.init.is_none() || s.els.is_some() || s.span.from_expansion(){return None}
            let block=parents.find_map(|(bid,n)|matches!(n,Node::Block(_)).then_some(bid))?;
            Some((l,id,block,s.span))
        };
        let (a,b)=(binding(one)?,binding(two)?);
        let (outer,inner)=if a.3.hi()<=b.3.lo(){(a,b)}else{(b,a)};
        if outer.3.hi()>inner.3.lo() || !self.tcx.hir_parent_iter(inner.1).any(|(id,_)|id==outer.2){return None}
        Some((outer.0,inner.0))
    }
}

impl State<'_, '_>{
    pub(super) fn shadows(&mut self,c:&Compiler<'_, '_>,out:&mut Vec<Proven>){
        let mut add=Vec::new();
        for p in out.iter(){
            let Fact::Store{dest,..}=&p.fact else{continue};
            if !dest.id.projection.is_empty() || !c.shadowed.contains(&dest.id.local) || p.arm.is_some() ||
                !dest.components.is_empty() || p.capture.is_some() || p.cue.is_some() || p.departure.is_some(){continue}
            let MarkWitness::Point(cut)=p.domain.witness else{continue};
            let Some((old,new))=c.shadow_pair(dest.id.local) else{continue};
            if new!=dest.id.local || !c.definitions.get(&new).is_some_and(|d|d.as_slice()==[cut.at()]){continue}
            let Some(prior)=c.named(Place::from(old)) else{continue};
            let Some(paths)=self.paths(old) else{continue};
            let at=match cut{
                Cut::At(x) if c.assignment(x).is_some_and(|(d,_)|d.as_local()==Some(new))=>x.successor_within_block(),
                Cut::AfterNormal(x)=>match c.term(x){
                    Some(TerminatorKind::Call{destination,target:Some(next),..}) if destination.as_local()==Some(new)=>
                        next.start_location(),
                    _=>continue,
                },
                _=>continue,
            };
            self.seek(at,false);
            self.dead.seek_before_primary_effect(at);
            let retained=!self.dead.get().contains(old) && paths.iter().all(|&i|
                self.init.get().contains(i) && !self.uninit.get().contains(i));
            let a=c.mir.local_decls[old].ty;
            let b=c.mir.local_decls[new].ty;
            let different=matches!(a.kind(),ty::Ref(..)) && b.is_integral();
            let evidence=format!("distinct nested let bindings {old:?}: {a:?} and {new:?}: {b:?}, prior initialized at {at:?}: {retained}");
            let fact=Fact::Shadow{dest:dest.clone(),prior,retained,different};
            add.push(Proven{execution:Default::default(),last_read:None,contrast:None,both:None,approach:None,
                node:p.node,domain:p.domain.clone(),departure:None,route:vec![],arm:None,cue:None,expansion:None,capture:None,
                fact,evidence,order:(p.order.0,5,0),context:p.context.clone()});
        }
        out.extend(add)
    }
}

impl<'tcx> State<'_, 'tcx>{
    /// Only a direct reference to a plain, region-free value. Check
    /// every source gap, including all possible predecessors. A shared
    /// descendant can prevent writes through an otherwise live &mut.
    pub(super) fn bracket_access(&mut self,c:&Compiler<'_, 'tcx>,nodes:&[roxmltree::Node<'_, '_>],
        rows:&marks::Rows,out:&mut [Proven]){
        use captions::Label;
        let mut samples=None;
        for p in out{
            let Fact::Caption{label:Label::Column{place,bracket:true,source:Some(source),permission,..}}=&mut p.fact else{continue};
            let l=place.id.local;
            let ty=c.mir.local_decls[source.id.local].ty;
            if !ty.is_primitive_ty() && !matches!(ty.kind(),ty::Adt(d,_) if
                c.tcx.lang_items().string()==Some(d.did())){continue}
            let Some(&[issue])=c.definitions.get(&l).map(Vec::as_slice) else{continue};
            let Some(k)=c.bwf.borrow_set.location_map().get_index_of(&issue) else{continue};
            if !c.kind(k).is_some_and(|loan|loan.source==*source && loan.receiver.as_ref()==Some(place) &&
                (loan.kind==LoanKind::Mutable)==(place.ty==Category::MutRef)){continue}
            let Some(paths)=self.paths(l) else{continue};
            let n=nodes[p.node];
            let line=|key|n.attribute(key)?.parse::<usize>().ok();
            let (Some(start),Some(stop))=(line("data-rv-line"),line("data-rv-line-end")) else{continue};
            if start>=stop{continue}
            let cuts=samples.get_or_insert_with(||Self::visible_cuts(c,rows));
            let mut checked=Vec::new();
            if (start..stop).all(|row|cuts.get(&row).is_some_and(|ps|!ps.is_empty() && ps.iter().all(|&at|{
                if !c.setup_dominates(issue,at) || !self.in_scope(k,at,false) ||
                    self.reference_slot(c,Place::from(l),&paths,at).is_none() || !self.use_regions_live(c,l,at){return false}
                for (other,(_,bd)) in c.bwf.borrow_set.location_map().iter().enumerate(){
                    if other==k || !matches!(bd.borrowed_place().local,x if x==l || x==source.id.local){continue}
                    if (place.ty==Category::MutRef || !matches!(bd.kind(),BorrowKind::Shared))
                        && self.in_scope(other,at,false){return false}
                }
                checked.push(format!("{row} at {at:?}"));
                true
            }))){
                p.evidence.push_str(&format!("; loan {k} live, initialized, no conflict at {checked:?}"));
                *permission=Some(checked);
            }
        }
    }
}

impl<'tcx> State<'_, 'tcx>{
    /// A statement of possession only, never permission to read. The
    /// binding has a whole initializer or arrives whole as an argument.
    /// Exclude every overlapping MoveOut or end of storage before the
    /// end of the interval. Arm exclusions require disjoint HIR arms.
    pub(super) fn held_lines(&self,c:&Compiler<'_, 'tcx>,w:&Unplaced,nodes:&[roxmltree::Node<'_, '_>],
        extra:&marks::Extra<'_>,out:&mut Vec<Proven>){
        use captions::Label;
        use rustc_hir::{ExprKind,PatKind,Node};
        use crate::row_space::RowOf;
        let placed=out.iter().map(|p|p.node).collect::<BTreeSet<_>>();
        let arms=out.iter().enumerate().filter_map(|(j,p)|
            if let Fact::Caption{label:Label::Arm{gray:false,..}}=&p.fact{Some((p.node,j))}else{None}
        ).collect::<BTreeMap<_,_>>();
        let body=c.mir.source.def_id().index.as_u32();
        let owner=c.tcx.local_def_id_to_hir_id(c.mir.source.def_id().expect_local()).owner;
        let hir=&c.tcx.hir_owner_nodes(owner).nodes;
        let loops=c.loop_boundaries(extra.rows);
        let label=|n:roxmltree::Node<'_, '_>,hash:u64,arm:Option<(u32,usize,&String)>|{
            let start=n.attribute("data-rv-line")?.parse::<usize>().ok()?;
            let stop=n.attribute("data-rv-line-end").and_then(|s|s.parse().ok()).unwrap_or(start);
            if stop<start || n.attribute("data-rv-prep").is_some(){return None}
            // The slope from an arm's own mark to the join: a move there
            // has already emptied the place.
            if n.attribute("data-rv-state")==Some("full_privilege_uninit"){return None}
            let (b,ids)=extra.columns.get(&hash)?;
            if *b!=body{return None}
            let place=ids.iter().find_map(|id|match c.column_label(n,hash,id,false)?{
                Label::Column{place,..}=>Some(place),_=>None,
            })?;
            let id=&place.id;
            let l=id.local;
            let q=Self::product_place(c,id)?;
            if q.is_indirect() || c.mir.is_custom_mir(){return None}
            let ty=if place.ty==Category::Value{c.value_label(q)?}else{"reference".to_string()};
            let mut at=START_BLOCK.start_location();
            if !c.mir.args_iter().any(|a|a==l){
                let d=&c.mir.local_decls[l];
                let h=d.source_info.scope.lint_root(&c.mir.source_scopes)?;
                let Node::Pat(p)=c.tcx.hir_node(h) else{return None};
                let PatKind::Binding(_,key,_,None)=p.kind else{return None};
                let (_,Node::LetStmt(s))=c.tcx.hir_parent_iter(h).next()? else{return None};
                if key!=h || s.pat.hir_id!=h || s.span.from_expansion() || s.els.is_some() ||
                    extra.rows.get(&c.tcx.end_row_of(s.init?.span.source_callsite()).0)?.0>start{return None}
                let defs=c.definitions.get(&l)?;
                at=*defs.iter().find(|&&x|c.assignment(x).is_some_and(|(p,_)|p.as_local()==Some(l))
                    || matches!(c.term(x),Some(TerminatorKind::Call{destination,target:Some(_),..}) if destination.as_local()==Some(l)))?;
            }
            let other=|span:rustc_span::Span|{
                let Some((branch,index,_))=arm else{return false};
                let Some(h)=hir.get(rustc_hir::ItemLocalId::from_u32(branch)) else{return false};
                let Node::Expr(e)=h.node else{return false};
                if e.span.from_expansion() || c.tcx.hir_parent_iter(e.hir_id).any(|(_,p)|
                    matches!(p,Node::Expr(x) if matches!(x.kind,ExprKind::Loop(..)))){return false}
                match e.kind{
                    ExprKind::Match(_,arms,rustc_hir::MatchSource::Normal)=>arms.iter().enumerate().any(|(i,a)|
                        i!=index && a.guard.is_none() && a.span.contains(span)),
                    ExprKind::If(_,yes,no)=>if index==0{no.is_some_and(|e|e.span.contains(span))}
                        else{index==1 && yes.span.contains(span)},
                    _=>false,
                }
            };
            let outside=|x:Location|{
                if c.mir[x.block].is_cleanup{return true}
                let span=c.mir.source_info(x).span.source_callsite();
                if span.is_dummy(){return false}
                if other(span){return true}
                // A struct update can move a field directly in the
                // final aggregate operation, after every operand has
                // been evaluated. A staged move is still an earlier cut.
                let row=if matches!(c.assignment(x),Some((_,Rvalue::Aggregate(..)))) && !c.mir.source_info(x).span.from_expansion(){
                    c.tcx.end_row_of(span).0
                }else{c.tcx.row_of(span).0};
                let Some(&(row,_))=extra.rows.get(&row) else{return false};
                // Both endpoints of a one-row branch can be on the
                // move row. There is no open gap before that endpoint.
                row>=stop && row>start && !loops.iter().any(|(lo,hi,_)|*lo<=start && start<=*hi && row<=*hi)
            };
            if self.md.moves.iter().any(|m|{
                let part=self.md.move_paths[m.path].place;
                if part.local!=l || matches!(c.mir[m.source.block].statements.get(m.source.statement_index)
                    .map(|s|&s.kind),Some(StatementKind::StorageLive(_))){return false}
                let q=PlaceId::new(c.tcx,part);
                (id.contains(&q) || q.contains(id)) && !outside(m.source)
            }) || c.uses.storage.iter().any(|&(k,x)|k==l && !outside(x)){return None}
            Some((Label::Holding{place,ty,arm:arm.map(|(_,_,a)|a.clone()),start,stop},at))
        };
        for (node,&n) in nodes.iter().enumerate(){
            let hash=n.attribute("data-hash").or_else(||n.attribute("data-rv-mark")?
                .split(';').find_map(|x|x.strip_prefix("h=")));
            let Some(hash)=hash.and_then(|x|x.parse().ok()) else{continue};
            if let Some(&j)=arms.get(&node){
                let Fact::Caption{label:Label::Arm{branch,index,arm,..}}=&out[j].fact else{continue};
                // The central hit area may carry a stronger Access
                // proof. Keep sides eligible for that proof until replay.
                if n.attribute("data-rv-part").is_some(){continue}
                if let Some((held,at))=label(n,hash,Some((*branch,*index,arm))){
                    out[j]=captions::caption(&w.base,node,held,at);
                }
            }else if n.attribute("data-rv-kind")==Some("line") && !placed.contains(&node) &&
                n.has_attribute("data-tooltip-text") && n.attribute("data-rv-leg").is_none_or(str::is_empty){
                let Some((held,at))=label(n,hash,None) else{continue};
                out.push(captions::caption(&w.base,node,held,at))
            }
        }
    }
}
