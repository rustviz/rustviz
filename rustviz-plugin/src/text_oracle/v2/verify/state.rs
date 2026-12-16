use super::*;
use rustc_mir_dataflow::impls::{always_storage_live_locals, MaybeStorageDead};
use rustc_mir_dataflow::move_paths::LookupResult;

pub(super) struct State<'a, 'tcx> {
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
    fn in_scope(&mut self, k: usize, p: Location, after: bool) -> bool {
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
        if !p.contains(&loan.source.id) || !c.real_edge(at, to) || c.ends(issue, &loan, at, to) {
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
                    link: None,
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
    // Rebuild a product projection from the compiler's field types.
    // No fallback to the parent if a field isn't representable.
    pub(super) fn product_place(c: &Compiler<'_, 'tcx>, id: &PlaceId) -> Option<Place<'tcx>> {
        Self::product_fields(c, Place::from(id.local), &id.projection)
    }
    fn product_fields(
        c: &Compiler<'_, 'tcx>,
        mut place: Place<'tcx>,
        fields: &[crate::facts::EndProjection],
    ) -> Option<Place<'tcx>> {
        for e in fields {
            let crate::facts::EndProjection::Field(i) = e else {
                return None;
            };
            let f = rustc_abi::FieldIdx::from_usize(*i);
            let ty = match place.ty(c.mir, c.tcx).ty.kind() {
                ty::Adt(d, args) if d.is_struct() => {
                    d.non_enum_variant().fields.get(f)?.ty(c.tcx, args)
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
            decision = DropDecision::Unwind {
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
                    flag: false,
                    temporary,
                    block,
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
                flag,
                block,
                temporary,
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
        let ty = desc.fields.get(i)?.ty(c.tcx, args);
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
                name: format!("field {label} of this temporary"),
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
            identify(q)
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
        if let (Some(skipped), Some(retained)) = (skipped, identify(field)) {
            Some((
                DropDecision::Partial {
                    parts: OpenProduct { skipped, retained },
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
                    && place.projection.starts_with(parent.projection)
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
        let [ProjectionElem::Field(field, _)] = &p.projection[..] else {
            return None;
        };
        let ty = c.mir.local_decls[p.local].ty;
        match ty.kind() {
            ty::Adt(adt, _)
                if adt.is_struct()
                    && !adt.repr().packed()
                    && adt.non_enum_variant().fields[*field]
                        .vis
                        .is_accessible_from(c.mir.source.def_id(), c.tcx) => {}
            ty::Tuple(..) => {}
            _ => return None,
        }
        // An initialized product can contain an expired reference.
        if ty.walk().any(|a| a.as_region().is_some()) {
            return None;
        }
        let paths = self.field_paths(p)?;
        if paths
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
            if !matches!(q.projection.first(),Some(ProjectionElem::Field(other,_)) if other!=field)
            {
                return None;
            }
        }
        Some(())
    }
    fn sibling(&self, c: &Compiler<'_, 'tcx>, p: Place<'tcx>) -> Option<Named> {
        let [ProjectionElem::Field(field, _)] = &p.projection[..] else {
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
        if !place.projection.is_empty() {
            self.field_readable(c, place)?;
            return Some(Access::Read);
        }
        let l = place.local;
        // This is a static denial of a read, including at a merge
        // where just one predecessor lacks a value. It does not tell
        // the student which route ran or claim the value was moved.
        if self.uninit.get().contains(paths[0]) {
            return Some(Access::Unavailable);
        }
        if !self.init.get().contains(paths[0]) {
            return None;
        }
        if let Some(&child) = paths.iter().find(|&&d| self.uninit.get().contains(d)) {
            if self.init.get().contains(child) {
                return None;
            }
            let p = self.md.move_paths[child].place;
            if !matches!(&p.projection[..], [ProjectionElem::Field(..)]) {
                return None;
            }
            let part = c.named(p)?;
            return Some(Access::Partial {
                missing: part,
                readable: self.sibling(c, p),
            });
        }
        let mut restriction = None;
        for k in self.loans.get().iter() {
            let (_, bd) = c.bwf.borrow_set.location_map().get_index(k.index())?;
            let p = bd.borrowed_place();
            if p.local != l {
                continue;
            }
            match bd.kind() {
                BorrowKind::Shared => {
                    // An outstanding shared field borrow doesn't prohibit
                    // reading the enclosing value.
                    if p.projection.is_empty() && c.continuous(k.index(), at) {
                        restriction = Some(Access::SharedLoan)
                    }
                }
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                } if p.projection.is_empty() && c.continuous(k.index(), at) => {
                    restriction = Some(Access::ExclusiveLoan)
                }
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
                return None;
            }
        }
        Some(restriction.unwrap_or(Access::Read))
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
        let MarkWitness::DrawnSpan {
            from,
            to,
            arms,
            avoid,
        } = w
        else {
            return None;
        };
        let [Cut::Before(stop)] = to.as_slice() else {
            return None;
        };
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
        if start == *stop || !c.reachable.contains(&start) {
            return None;
        }
        let (run, span) = c.interval(*from, start, *stop, avoid, arms)?;
        let mut access = self.sample(c, exact, &paths, start)?;
        // A break leg can end at a merge with a zero-iteration route.
        // The merged state may deny a read solely because of the *other*
        // route. On a selected leg require definite absence throughout.
        let selected = span.filtered || !arms.is_empty() || matches!(from, Cut::OnEdge(..));
        if selected && access == Access::Unavailable && self.init.get().contains(paths[0]) {
            return None;
        }
        for &at in &run {
            if at == start {
                continue;
            }
            let a = self.sample(c, exact, &paths, at)?;
            if selected && a == Access::Unavailable && self.init.get().contains(paths[0]) {
                return None;
            }
            access = match (&access, &a) {
                (Access::SharedLoan, Access::Read) | (Access::Read, Access::SharedLoan) => {
                    Access::Read
                }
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
                (x, y) if x == y => access,
                _ => return None,
            };
        }
        Some((
            Fact::Access {
                place,
                access,
                span,
            },
            format!(
                "rustc initialization and loans {start:?} through {stop:?} ({} locations)",
                run.len()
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
        if !p.projection.is_empty() || at.statement_index != 0 {
            return None;
        }
        let place = c.named(Place::from(p.local))?;
        let paths = self.paths(p.local)?;
        let mut incoming = vec![];
        let mut real = BTreeSet::new();
        for &pred in c.prev.get(&at)? {
            match c.term(pred)? {
                TerminatorKind::Goto { .. }
                | TerminatorKind::SwitchInt { .. }
                | TerminatorKind::FalseEdge { .. } => {}
                TerminatorKind::Call { destination, .. } if destination.local != p.local => {}
                TerminatorKind::Drop { place, .. } if place.local != p.local => {}
                _ => return None,
            }
            self.seek(pred, true);
            let available = self.init.get().contains(paths[0])
                && paths.iter().all(|&i| !self.uninit.get().contains(i));
            let missing = paths
                .iter()
                .any(|&i| self.uninit.get().contains(i) && !self.init.get().contains(i));
            if !available && !missing {
                return None;
            }
            if c.reachable.contains(&pred)
                && !matches!(c.term(pred),Some(TerminatorKind::FalseEdge{real_target,..}) if *real_target!=at.block)
            {
                real.insert(available);
            }
            incoming.push((format!("{pred:?} -> {at:?}"), available));
        }
        if real.len() != 2 {
            return None;
        }
        self.seek(at, false);
        if !paths.iter().any(|&i| self.uninit.get().contains(i)) {
            return None;
        }
        Some((
            Fact::Join { place, incoming },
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
                    *origin = Some(StoreOrigin::StringAgain { assignment })
                }
            }
            _ => {}
        }
    }
}
