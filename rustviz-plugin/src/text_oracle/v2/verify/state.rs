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
        let mut place = Place::from(id.local);
        for e in &id.projection {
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
        let (exact, elaborated) = if *p == PlaceId::new(c.tcx, root) {
            (root, s.elaborated)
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
                id: p.clone(),
                name: "this temporary".to_owned(),
                ty: c.category(ty),
            }
        } else {
            c.named(exact)?
        };
        // A direct guarded drop or an unconditionally initialized place.
        // ELABORATED without a recognized flag alone does not prove the
        // latter. In particular, parent init does not imply child init.
        let flag = elaborated.is_some_and(|(_, guard)| guard);
        if !flag {
            let paths = self.field_paths(exact)?;
            self.seek(at, false);
            if paths
                .iter()
                .any(|&i| self.uninit.get().contains(i) || !self.init.get().contains(i))
            {
                return None;
            }
            // For a body where drop elaboration could not be replayed,
            // only claim the unconditional drop of a whole concrete
            // product. Exclude open enum and indirect drops.
            if elaborated.is_none()
                && (!p.projection.is_empty()
                    || !matches!(ty.kind(),ty::Adt(d,_) if d.is_struct())
                    || ty.walk().filter_map(|arg| arg.as_type()).any(|t| {
                        matches!(t.kind(), ty::Param(..) | ty::Alias(..) | ty::Dynamic(..))
                    }))
            {
                return None;
            }
        }
        let block = elaborated.map(|(b, _)| b);
        let evidence = format!(
            "{}; needs_drop, elaborated block={block:?}, flag={flag}, definite init required={}",
            s.stmt, !flag
        );
        Some((
            Fact::Drop {
                place,
                flag,
                block,
                temporary,
                exit: exit.map(loc),
            },
            evidence,
        ))
    }

    // If there is no separate move path for a struct field, it
    // changes initialization only along with its parent. In that case
    // check the parent bit alone, not its unrelated children.
    fn field_paths(&self, place: Place<'tcx>) -> Option<Vec<MovePathIndex>> {
        match self.md.rev_lookup.find(place.as_ref()) {
            LookupResult::Exact(_) => self.descendants(place),
            LookupResult::Parent(Some(i))
                if place.projection.len() == 1
                    && self.md.move_paths[i].place.as_local() == Some(place.local) =>
            {
                Some(vec![i])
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

    // Require all continuations (even rustc's imaginary edges) to
    // reach this stop without a cycle, early exit or competing site.
    // A real entrance is required independently. The order of walking
    // alternatives cannot affect the meet of their permissions.
    fn interval(
        c: &Compiler<'_, 'tcx>,
        start: Location,
        stop: Location,
        avoid: &[Cut],
    ) -> Option<BTreeSet<Location>> {
        let mut pending = vec![(start, false)];
        let mut done = BTreeSet::new();
        let mut active = BTreeSet::new();
        let forbidden: BTreeSet<_> = avoid.iter().map(|cut| cut.at()).collect();
        while let Some((at, leaving)) = pending.pop() {
            if done.contains(&at) {
                continue;
            }
            if leaving {
                active.remove(&at);
                done.insert(at);
                continue;
            }
            if forbidden.contains(&at) || done.len() + active.len() >= 8192 {
                return None;
            }
            if at == stop {
                done.insert(stop);
                continue;
            }
            if !active.insert(at) {
                return None;
            }
            let next = c.next.get(&at)?;
            if next.is_empty() {
                return None;
            }
            pending.push((at, true));
            pending.extend(next.iter().map(|&p| (p, false)));
        }
        done.contains(&stop).then_some(done)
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
        let run = Self::interval(c, start, *stop, avoid)?;
        let mut access = self.sample(c, exact, &paths, start)?;
        // A break leg can end at a merge with a zero-iteration route.
        // The merged state may deny a read solely because of the *other*
        // route. On a selected leg require definite absence throughout.
        let selected = !arms.is_empty() || matches!(from, Cut::OnEdge(..));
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
        if !arms.is_empty() && !c.entered(*from, start, *stop, arms) {
            return None;
        }
        Some((
            Fact::Access { place, access },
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
