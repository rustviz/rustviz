//! Stage 5 of `body_facts`: per-holder `HoldEnd` events, call-operand/aggregate
//! and variant-construction holder tracking, and `DropCtx` (partial/field/variant
//! drop elaboration helpers).

use super::*;
use super::holders::{compute_end_provenance, HoldersData};
use super::loans::LoansData;
use super::polonius::PoloniusData;
use super::setup::{BodyEnv, ColumnsData, FlowCursors};

/// Output of Stage 5b: returned operand loans and variant constructions containing references.
pub(super) struct HolderEndsData {
    pub(super) returned_operand_loans: BTreeSet<usize>,
    pub(super) variant_constructions: Vec<VariantConstruction>,
}

/// Reusable drop-elaboration analysis context (Stages 5c) shared by event scanning
/// and per-row state evaluation.
pub(super) struct DropCtx<'a, 'bwf, 'tcx> {
    env: &'a BodyEnv<'a, 'bwf, 'tcx>,
    cols: &'a ColumnsData<'tcx>,
    tested_flags: std::cell::OnceCell<BTreeMap<Location, Vec<Place<'tcx>>>>,
}

impl<'a, 'bwf, 'tcx> DropCtx<'a, 'bwf, 'tcx> {
    /// Creates a `DropCtx` borrowing `env` and `cols` with a lazily populated drop-flag cache.
    pub(super) fn new(env: &'a BodyEnv<'a, 'bwf, 'tcx>, cols: &'a ColumnsData<'tcx>) -> Self {
        Self { env, cols, tested_flags: std::cell::OnceCell::new() }
    }

    /// Stage 5c1: computes the individual fields (and inner `Box` allocations) of `top`
    /// that drop elaboration drops on their own when some part was moved out.
    #[allow(clippy::type_complexity)]
    pub(super) fn field_drops(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        top: MovePathIndex,
    ) -> Vec<(Vec<usize>, std::cmp::Reverse<usize>, String, DropHow, Place<'tcx>)> {
        let tcx = self.env.tcx;
        let body = self.env.body;
        let cx = self.env.cx;
        let columns = &self.cols.columns;
        let synth = &self.cols.synth;
        let ty_info = |ty: Ty<'tcx>| self.env.ty_info(ty);
        let _ = columns;
    let key = |p: &Place<'tcx>| -> Vec<usize> {
        p.projection.iter().filter_map(|e| match e {
            ProjectionElem::Field(f, _) => Some(f.index()),
            _ => None,
        }).collect()
    };
    let mut out = Vec::new();
    let mut work = vec![top];
    while let Some(m) = work.pop() {
        let st = rt.state(at, after, m);
        if st.sub_moved.is_empty() && st.sub_maybe.is_empty() {
            continue;
        }
        let mut c = rt.md.move_paths[m].first_child;
        while let Some(ch) = c {
            let cp = rt.md.move_paths[ch].place;
            c = rt.md.move_paths[ch].next_sibling;
            if !ty_info(cp.ty(&body.local_decls, tcx).ty).1 {
                continue;
            }
            let cst = rt.state(at, after, ch);
            let inner = !cst.sub_moved.is_empty() || !cst.sub_maybe.is_empty();
            // (A part some of whose own parts were moved: those, inside;
            // a Box among them still frees its allocation.)
            if inner {
                work.push(ch);
            }
            if !inner || cp.ty(&body.local_decls, tcx).ty.is_box() {
                if let Some(n) = cx.name(cp) {
                    // (After its own contents.)
                    let mut k = key(&cp);
                    if inner {
                        k.push(usize::MAX);
                    }
                    out.push((k, std::cmp::Reverse(cp.projection.len()), n, drop_how(&cst), cp));
                }
            }
        }
        let parent_how = match (st.may_init, st.may_uninit) {
            (true, false) => Some(DropHow::Drops),
            (true, true) => Some(DropHow::DropsIfInit),
            _ => None,
        };
        // (Its own fields: not a field's fields, nor fields behind a
        // reference, nor another scope's variable of the same name.)
        let mplace = rt.md.move_paths[m].place;
        for (_, fp, n) in synth {
            let direct = fp.local == mplace.local
                && fp.projection.len() == mplace.projection.len() + 1
                && fp.projection[..mplace.projection.len()] == mplace.projection[..];
            if direct && ty_info(fp.ty(&body.local_decls, tcx).ty).1 {
                if let Some(h) = parent_how {
                    out.push((key(fp), std::cmp::Reverse(fp.projection.len()), n.clone(), h, *fp));
                }
            }
        }
    }
    out.sort_by(|a, b| (&a.0, &a.1, &a.2, &a.3).cmp(&(&b.0, &b.1, &b.2, &b.3)));
    out

    }

    /// Stage 5c2: determines what a `Drop` of `top` does at `at` (`Drops`, `DropsRest`,
    /// `DropFlag`, or `None`), descending through fields when partially moved.
    pub(super) fn remaining(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        top: MovePathIndex,
        drop_only: bool,
    ) -> DropHow {
        let tcx = self.env.tcx;
        let body = self.env.body;
        let rt_body = self.env.rt_body;
        let rt_md = self.env.rt_md;
        let rt_must_moved_entry = self.env.rt_must_moved_entry;
        let ty_info = |ty: Ty<'tcx>| self.env.ty_info(ty);
    let top_state = rt.state(at, after, top);
    let how = drop_how(&top_state);
    // (nfix1: a struct or tuple moved whole on some paths and taken
    // apart on the others, `Err(self)` in one arm and `self.title`,
    // `self.tags` moved in the other: drop elaboration opens it and
    // drops each part by that part's own state, so where every part
    // that needs drop is gone on every path, no drop and no flag test
    // runs. Its fields decide, as for a partly moved one.)
    let top_ty = rt.md.move_paths[top].place.ty(&body.local_decls, tcx).ty;
    let opened = how == DropHow::DropsIfInit && drop_only
        && (!top_state.sub_moved.is_empty() || !top_state.sub_maybe.is_empty())
        && match top_ty.kind() {
            TyKind::Tuple(_) => true,
            TyKind::Adt(def, _) => def.is_struct() && !top_ty.is_box() && !def.has_dtor(tcx),
            _ => false,
        };
    if how != DropHow::DropsRest && !opened {
        return how;
    }
    let mut work = vec![top];
    while let Some(m) = work.pop() {
        let mty = rt.md.move_paths[m].place.ty(&body.local_decls, tcx).ty;
        if drop_only && !ty_info(mty).1 {
            continue;
        }
        let st = rt.state(at, after, m);
        match (st.may_init, st.may_uninit) {
            // Moved out on every path: nothing in it left.
            (false, _) => continue,
            // (The opened top: its parts decide, below.)
            (true, true) if opened && m == top => {}
            // Moved on some paths only: dropped behind a flag.
            (true, true) => return how,
            (true, false) => {}
        }
        if st.sub_moved.is_empty() && st.sub_maybe.is_empty() {
            return how;
        }
        let enum_ty = match mty.kind() {
            TyKind::Adt(def, args) if def.is_enum() => Some((def, args)),
            _ => None,
        };
        if let Some((def, args)) = enum_ty {
            // Moving a payload does not empty the enum's tag.
            if !drop_only { return how; }
            // Visit every field needing drop. A missing payload path
            // may still hold a value (e.g. the wildcard in Both(s, _)).
            let root = rt.md.move_paths[m].place;
            // (txfix4 follow-up: a variant a part of which was moved out
            // on every path is the active one on every path, and the
            // others hold nothing: after `let Ok(n) = r`, nothing of r
            // is left to drop. Only moves count: an inactive variant's
            // payload is uninitialized too, but was never moved.)
            let gone = at.iter().map(|&l| if rt_must_moved_entry.contains_key(&l.block) {
                may_after(&rt_must_moved_entry, &|set, l| moved_transfer(&rt_md, &rt_body, set, l), l, after)
            } else { BTreeSet::new() }).reduce(|a, b| a.intersection(&b).copied().collect()).unwrap_or_default();
            let active = st.sub_moved.iter().filter(|g| gone.contains(g)).find_map(|&g|
                match rt.md.move_paths[g].place.projection.get(root.projection.len()) {
                    Some(ProjectionElem::Downcast(_, index)) => Some(*index),
                    _ => None,
                });
            for (variant, v) in def.variants().iter_enumerated() {
                if active.is_some_and(|a| a != variant) { continue; }
                for (f, field) in v.fields.iter_enumerated() {
                    let ty = field.ty(tcx, args);
                    if !ty_info(ty).1 { continue; }
                    let path = descendants(rt.md, m).into_iter().find(|&path| {
                        let p = rt.md.move_paths[path].place;
                        matches!(&p.projection[root.projection.len()..],
                            [ProjectionElem::Downcast(_, index), ProjectionElem::Field(field, _)]
                            if *index == variant && *field == f)
                    });
                    let Some(path) = path else { return how };
                    work.push(path);
                }
            }
            continue;
        }
        if let TyKind::Array(_, len) = mty.kind() {
            let Some(len) = len.try_to_target_usize(tcx) else { return how };
            // Untracked elements may still be initialized. Prove
            // that moved move paths cover the entire array.
            let mut moved = Vec::new();
            let mut child = rt.md.move_paths[m].first_child;
            while let Some(path) = child {
                child = rt.md.move_paths[path].next_sibling;
                if rt.state(at, after, path).may_init { continue; }
                let range = match *rt.md.move_paths[path].place.projection.last().unwrap() {
                    ProjectionElem::ConstantIndex { offset, from_end, .. } => {
                        let index = if from_end { len - offset } else { offset };
                        (index, index + 1)
                    }
                    ProjectionElem::Subslice { from, to, from_end } =>
                        (from, if from_end { len - to } else { to }),
                    _ => continue,
                };
                moved.push(range);
            }
            moved.sort_unstable();
            let mut covered = 0;
            for (start, end) in moved {
                if start > covered { return how; }
                covered = covered.max(end);
            }
            if covered < len { return how; }
            continue;
        }
        // A Box frees its allocation even after all payload moves.
        let fields: Vec<rustc_middle::ty::Ty<'tcx>> = match mty.kind() {
            TyKind::Tuple(tys) => tys.iter().collect(),
            TyKind::Adt(def, args) if def.is_struct() && !mty.is_box() => def.non_enum_variant().fields.iter().map(|fd| fd.ty(tcx, args)).collect(),
            _ => return how,
        };
        let mut child: BTreeMap<usize, MovePathIndex> = BTreeMap::new();
        let mut c = rt.md.move_paths[m].first_child;
        while let Some(ch) = c {
            match rt.md.move_paths[ch].place.projection.last() {
                Some(ProjectionElem::Field(f, _)) => {
                    child.insert(f.index(), ch);
                }
                _ => return how,
            }
            c = rt.md.move_paths[ch].next_sibling;
        }
        for (i, fty) in fields.iter().enumerate() {
            match child.get(&i) {
                Some(ch) => work.push(*ch),
                // (No move path: it holds a value wherever its parent does.)
                None if !drop_only || ty_info(*fty).1 => return how,
                None => {}
            }
        }
    }
    DropHow::NothingToDrop

    }

    /// Whether a part of `top` that needs drop and is uninitialized at `at` was moved out
    /// on a path reaching `at` (distinguishing real moves from inactive enum variants).
    pub(super) fn parts_moved(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        top: MovePathIndex,
    ) -> Option<bool> {
        let tcx = self.env.tcx;
        let body = self.env.body;
        let rt_body = self.env.rt_body;
        let rt_md = self.env.rt_md;
        let rt_moved_entry = self.env.rt_moved_entry;
        if !at.iter().all(|l| rt_moved_entry.contains_key(&l.block)) { return None; }
        let st = rt.state(at, after, top);
        let missing: BTreeSet<_> = st.sub_moved.iter().chain(&st.sub_maybe).copied()
            .filter(|&p| self.env.ty_info(rt_md.move_paths[p].place.ty(&body.local_decls, tcx).ty).1).collect();
        Some(!missing.is_empty() && at.iter().any(|&l|
            !may_after(rt_moved_entry, &|set, l| moved_transfer(rt_md, rt_body, set, l), l, after).is_disjoint(&missing)))
    }

    /// What a `Drop` of `top` does at `at`, distinguishing "the rest" only where a
    /// drop-needing part was moved out on a reaching path.
    pub(super) fn rest_how(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        top: MovePathIndex,
    ) -> DropHow {
        let how = self.remaining(rt, at, after, top, true);
        if how == DropHow::DropsRest && self.parts_moved(rt, at, after, top) == Some(false) { DropHow::Drops } else { how }
    }

    /// Whether `place` is a `Box` whose contents (`*b`) were moved out on every path to `at`.
    pub(super) fn emptied_box(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        place: Place<'tcx>,
        how: DropHow,
    ) -> bool {
        let tcx = self.env.tcx;
        let body = self.env.body;
        let rt_md = self.env.rt_md;
        how == DropHow::DropsRest && place.ty(&body.local_decls, tcx).ty.is_box()
            && matches!(rt_md.rev_lookup.find(tcx.mk_place_deref(place).as_ref()),
                LookupResult::Exact(p) if !rt.state(at, after, p).may_init)
    }

    /// Stage 5c3: walks backward on `rt_body` to find the last effect on each field in `paths`.
    pub(super) fn field_origins(&self, paths: &[MovePathIndex], at: &[Location], after: bool) -> Option<BTreeSet<(u8, u8)>> {
        let body = self.env.body;
        let rt_body = self.env.rt_body;
        let rt_md = self.env.rt_md;
        let executes = self.env.executes;
    // A bit records fields whose most recent effect still needs
    // finding. The other masks record initialized fields and refills.
    let all = (1u8 << paths.len()) - 1;
    let mut work: Vec<_> = at.iter().map(|&loc| (loc, after, all, 0u8, 0u8)).collect();
    let mut seen = BTreeSet::new();
    let mut outcomes = BTreeSet::new();
    let covers = |a: MovePathIndex, b: MovePathIndex| {
        let a = rt_md.move_paths[a].place;
        let b = rt_md.move_paths[b].place;
        a.local == b.local && b.projection.starts_with(a.projection)
    };
    while let Some((loc, inclusive, mut pending, mut held, mut refilled)) = work.pop() {
        if !seen.insert((loc, inclusive, pending, held, refilled)) { continue; }
        if seen.len() > 4096 { return None; }
        if inclusive {
            for (i, &path) in paths.iter().enumerate() {
                let bit = 1 << i;
                if pending & bit == 0 { continue; }
                if let Some(init) = rt_md.init_loc_map[loc].iter().map(|&i| rt_md.inits[i].path).find(|&p| covers(p, path)) {
                    pending &= !bit;
                    held |= bit;
                    if init == path { refilled |= bit; }
                } else if rt_md.loc_map[loc].iter().any(|&m| covers(rt_md.moves[m].path, path)) {
                    pending &= !bit;
                }
            }
        }
        if pending == 0 {
            outcomes.insert((held, refilled));
        } else if loc.statement_index > 0 {
            work.push((Location { statement_index: loc.statement_index - 1, ..loc }, true, pending, held, refilled));
        } else if loc == Location::START {
            // Any unresolved field of an argument was initialized by the caller.
            for (i, &path) in paths.iter().enumerate() {
                let bit = 1 << i;
                if pending & bit != 0 && rt_md.move_paths[path].place.local.index() <= body.arg_count {
                    held |= bit;
                }
            }
            outcomes.insert((held, refilled));
        } else {
            work.extend(rt_body.basic_blocks.predecessors()[loc.block].iter()
                .filter(|p| executes.contains(p) && !rt_body.basic_blocks[**p].is_cleanup)
                .map(|&p| (rt_body.terminator_loc(p), true, pending, held, refilled)));
        }
    }
    (!outcomes.is_empty()).then_some(outcomes)

    }

    /// Whether `Box<T>` allocates on the heap (non-ZST payload).
    pub(super) fn box_has_allocation(&self, ty: Ty<'tcx>) -> bool {
        box_allocates(self.env.tcx, self.env.typing_env, ty)
    }

    /// Places whose drop at `loc` is guarded by a tested drop flag in rustc's drop elaboration.
    pub(super) fn guarded_places(&self, loc: Location) -> Option<&Vec<Place<'tcx>>> {
        self.tested_flags.get_or_init(|| tested_drop_flags(self.env.tcx, self.env.body)).get(&loc)
    }

    /// Whether `loc` tests a drop flag for `place` or any place under/above it.
    pub(super) fn tests_flag(&self, loc: Location, place: Place<'tcx>) -> bool {
        self.guarded_places(loc).is_some_and(|guarded| {
            matches!(self.env.body[loc.block].terminator().kind, TerminatorKind::Drop { place: root, .. } if same_place(root, place))
                || guarded.iter().any(|&p| place_under(p, place) || place_under(place, p))
        })
    }

    /// Stage 5c4: checks whether a scope end for `place` at `loc` tests a runtime drop flag.
    pub(super) fn scope_tests_flag(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        loc: Location,
        place: Place<'tcx>,
    ) -> bool {
        let tcx = self.env.tcx;
        let body = self.env.body;
        let rt_md = self.env.rt_md;
        let guarded_places = |loc: Location| self.guarded_places(loc);
        let _ = (tcx, body);
    guarded_places(loc).is_some_and(|guarded| guarded.iter().any(|&part| {
        if !place_under(part, place) && !place_under(place, part) { return false; }
        // An open enum drop branches on the discriminant before
        // checking a payload's flag. An initialized discriminant
        // can rule out that variant even when the drop is shared
        // with exits where the variant is possible.
        !part.iter_projections().any(|(base, elem)| {
            let ProjectionElem::Downcast(..) = elem else { return false; };
            let variant = base.project_deeper(&[elem], tcx);
            let LookupResult::Exact(root) = rt_md.rev_lookup.find(base) else { return false; };
            let LookupResult::Exact(variant) = rt_md.rev_lookup.find(variant.as_ref()) else { return false; };
            let state = rt.state(at, after, root);
            state.may_init && !state.may_uninit && !rt.state(at, after, variant).may_init
        })
    }))

    }

    /// Stage 5c5: collects per-variant partial drop details for enum `root` at `at`.
    pub(super) fn variant_drops(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        drop_at: Option<Location>,
        root: MovePathIndex,
        name: &str,
    ) -> Vec<VariantDrop> {
        let tcx = self.env.tcx;
        let body = self.env.body;
        let rt_body = self.env.rt_body;
        let rt_md = self.env.rt_md;
        let rt_moved_entry = self.env.rt_moved_entry;
        let rt_must_moved_entry = self.env.rt_must_moved_entry;
        let ty_info = |ty: Ty<'tcx>| self.env.ty_info(ty);
        let runtime_locations = |loc: Location| self.env.runtime_locations(loc);
        let tests_flag = |loc: Location, place: Place<'tcx>| self.tests_flag(loc, place);
        let _ = (rt_must_moved_entry, runtime_locations);
    let place = rt_md.move_paths[root].place;
    let ty = place.ty(&body.local_decls, tcx).ty;
    let TyKind::Adt(def, args) = *ty.kind() else { return Vec::new() };
    if !def.is_enum() || !ty_info(ty).1 { return Vec::new(); }
    let moved: BTreeSet<_> = at.iter().flat_map(|&loc|
        may_after(&rt_moved_entry, &|st, l| moved_transfer(&rt_md, &rt_body, st, l), loc, after)).collect();
    let state = rt.state(at, after, root);
    if !state.may_init || state.may_uninit { return Vec::new(); }
    // Like ElaborateDrops::collect_drop_flags, use the paths which
    // are both maybe initialized and maybe uninitialized at the
    // actual Drop, including enum downcasts. An exit sharing that
    // Drop can still know more about what reaches it.
    let drops: Vec<_> = drop_at.into_iter().flat_map(runtime_locations).collect();
    let flagged = rt.state(&drops, false, root).sub_maybe;
    let downcasts: BTreeMap<_, _> = descendants(&rt_md, root).into_iter().filter_map(|path| {
        match &rt_md.move_paths[path].place.projection[place.projection.len()..] {
            [ProjectionElem::Downcast(_, variant)] => Some((*variant, path)),
            _ => None,
        }
    }).collect();
    // If a downcast is always initialized, that is the only variant
    // reaching this exit. A known inactive variant has no move to report.
    let active = downcasts.iter().find_map(|(&variant, &path)| {
        let st = rt.state(at, after, path);
        (st.may_init && !st.may_uninit).then_some(variant)
    });
    def.variants().iter_enumerated().filter_map(|(variant, data)| {
        if active.is_some_and(|active| active != variant) { return None; }
        let downcast = downcasts.get(&variant).copied();
        let payload = match data.fields.raw.as_slice() {
            [] => VariantPayload::Empty,
            [field] => {
                let ty = field.ty(tcx, args);
                let (copy, needs_drop, _) = ty_info(ty);
                if copy && ty.is_primitive() {
                    VariantPayload::Copy(ty.to_string())
                } else {
                    if !needs_drop { return None; }
                    let downcast = downcast?;
                    let path = rt_md.move_paths[downcast].first_child?;
                    if !moved.contains(&path) { return None; }
                    let st = rt.state(at, after, path);
                    let TyKind::Adt(def, _) = ty.kind() else { return None; };
                    let ty = tcx.item_name(def.did()).to_string();
                    if !st.may_init {
                        VariantPayload::Moved(ty)
                    } else if flagged.contains(&path) && st.may_uninit && st.sub_moved.is_empty() && st.sub_maybe.is_empty() {
                        VariantPayload::Conditional(ty)
                    } else {
                        return None;
                    }
                }
            }
            _ => return None,
        };
        let tracks_variant_init = matches!(payload, VariantPayload::Moved(_)) && downcast.is_some_and(|path| {
            flagged.contains(&path) && state.sub_maybe.contains(&path) && drop_at.is_some_and(|loc| tests_flag(loc, rt_md.move_paths[path].place))
        });
        let payload_flag = downcast.is_some_and(|path| drop_at.is_some_and(|loc| tests_flag(loc, rt_md.move_paths[path].place)));
        Some(VariantDrop { column: name.to_owned(), variant: data.name.to_string(), payload, tracks_variant_init, payload_flag })
    }).collect()

    }

    /// Collects constant array index range under `place` that matches `part`.
    pub(super) fn array_indices(&self, place: Place<'tcx>, part: Place<'tcx>, len: usize) -> Option<std::ops::Range<usize>> {
    if part.local != place.local || !part.projection.starts_with(place.projection) {
        return None;
    }
    match part.projection[place.projection.len()..] {
        [ProjectionElem::ConstantIndex { offset, from_end, .. }] => {
            let i = if from_end { len - offset as usize } else { offset as usize };
            Some(i..i + 1)
        }
        [ProjectionElem::Subslice { from, to, from_end }] =>
            Some(from as usize..if from_end { len - to as usize } else { to as usize }),
        _ => None,
    }

    }

    /// Stage 5c6: builds `PartialDrop` summaries for every enclosing aggregate of `top`
    /// at `at` (including nested fields, `Box` allocations, arrays, and enum variants).
    pub(super) fn partial_drops(
        &self,
        rt: &mut Flow<'_, '_, 'tcx>,
        at: &[Location],
        after: bool,
        drop_at: Option<Location>,
        top: MovePathIndex,
        early_exit: bool,
    ) -> Vec<(PlaceId, PartialDrop)> {
        let tcx = self.env.tcx;
        let body = self.env.body;
        let cx = self.env.cx;
        let rt_body = self.env.rt_body;
        let rt_md = self.env.rt_md;
        let rt_doms = rt_body.basic_blocks.dominators();
        let rt_moved_entry = self.env.rt_moved_entry;
        let executes = self.env.executes;
        let columns = &self.cols.columns;
        let synth = &self.cols.synth;
        let column_info = &self.cols.column_info;
        let ty_info = |ty: Ty<'tcx>| self.env.ty_info(ty);
        let array_len = |place: Place<'tcx>| self.env.array_len(place);
        let tests_flag = |loc: Location, place: Place<'tcx>| self.tests_flag(loc, place);
        let scope_tests_flag = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, loc: Location, place: Place<'tcx>| {
            self.scope_tests_flag(rt, at, after, loc, place)
        };
        let rest_how = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| {
            self.rest_how(rt, at, after, top)
        };
        let field_drops = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, top: MovePathIndex| {
            self.field_drops(rt, at, after, top)
        };
        let field_origins = |paths: &[MovePathIndex], at: &[Location], after: bool| self.field_origins(paths, at, after);
        let variant_drops = |rt: &mut Flow<'_, '_, 'tcx>, at: &[Location], after: bool, drop_at: Option<Location>, root: MovePathIndex, name: &str| {
            self.variant_drops(rt, at, after, drop_at, root, name)
        };
        let array_indices = |place: Place<'tcx>, part: Place<'tcx>, len: usize| self.array_indices(place, part, len);
        let runtime_locations = |loc: Location| self.env.runtime_locations(loc);
        let _ = (executes, column_info, scope_tests_flag, rest_how, field_drops, runtime_locations);
    let state = rt.state(at, after, top);
    if !state.ever_init || (state.may_init && state.sub_moved.is_empty() && state.sub_maybe.is_empty()) {
        return Vec::new();
    }
    let move_paths = &rt_md.move_paths;
    let field_key = |m: MovePathIndex| -> Vec<_> {
        move_paths[m].place.projection.iter().filter_map(|p| match p {
            ProjectionElem::Field(f, _) => Some(f.index()),
            _ => None,
        }).collect()
    };
    let mut out = Vec::new();
    for m in descendants(&rt_md, top) {
        let place = move_paths[m].place;
        let ty = place.ty(&body.local_decls, tcx).ty;
        let (copy, needs_drop, _) = ty_info(ty);
        if let Some(len) = array_len(place).filter(|&len| early_exit && needs_drop && len <= crate::facts::schema::MAX_NAMED_ARRAY_LEN) {
            let Some((_, _, name)) = columns.iter().find(|(_, p, _)| *p == place) else { continue };
            let st = rt.state(at, after, m);
            if !st.sub_moved.is_empty() && st.sub_maybe.is_empty() && st.may_init && !st.may_uninit {
                let moved: Option<Vec<_>> = st.sub_moved.iter()
                    .map(|&part| array_indices(place, move_paths[part].place, len)).collect();
                if let Some(moved) = moved {
                    let moved: BTreeSet<_> = moved.into_iter().flatten().collect();
                    let dropped: Vec<_> = (0..len).filter(|i| !moved.contains(i))
                        .map(|i| format!("{name}[{i}]")).collect();
                    let split = PartialDrop {
                        moved: moved.into_iter().map(|i| format!("{name}[{i}]")).collect(),
                        drops_resource: !dropped.is_empty(),
                        dropped,
                        ..PartialDrop::default()
                    };
                    out.push((PlaceId::new(tcx, place), split));
                }
            }
            continue;
        }
        if copy || !(ty.is_box() || matches!(ty.kind(), TyKind::Tuple(_))
            || matches!(ty.kind(), TyKind::Adt(def, _) if def.is_struct() || def.is_enum()))
        {
            continue;
        }
        let Some((_, _, name)) = columns.iter().find(|(_, p, _)| *p == place) else { continue };
        let st = rt.state(at, after, m);
        // Moving the entire Box transfers its allocation as well.
        if ty.is_box() && !st.may_init {
            continue;
        }
        let moved_tuple = !st.may_init && matches!(ty.kind(), TyKind::Tuple(_));
        if !st.ever_init || st.may_init && st.may_uninit
            || !moved_tuple && st.sub_moved.is_empty() && st.sub_maybe.is_empty()
        {
            continue;
        }
        // (nfix1: a struct moved as a whole, `consume_record(rec)` after
        // `rec.name` was moved and refilled: its split would name only
        // the parts with move paths of their own (`rec.name`) as why
        // nothing is dropped. Unless every part that needs drop is one
        // of them, the whole move is why: no split.)
        if !st.may_init {
            if let TyKind::Adt(def, args) = ty.kind() {
                if def.is_struct() && !ty.is_box() {
                    let covered = |i: usize| st.sub_moved.iter().any(|&ch| move_paths[ch].parent == Some(m)
                        && matches!(move_paths[ch].place.projection.last(), Some(ProjectionElem::Field(f, _)) if f.index() == i));
                    if def.non_enum_variant().fields.iter().enumerate()
                        .any(|(i, fd)| ty_info(fd.ty(tcx, args)).1 && !covered(i)) {
                        continue;
                    }
                }
            }
        }
        let definitely_moved: BTreeSet<_> = st.sub_moved.iter().copied().collect();
        let unavailable: BTreeSet<_> = st.sub_moved.iter().chain(&st.sub_maybe).copied().collect();
        let fields = field_drops(rt, at, after, m);
        let hidden = column_info.iter().any(|col| col.hidden_fields
            && columns.iter().any(|(_, p, n)| *n == col.name && p.local == place.local
                && p.projection.starts_with(place.projection)));
        let drops_resource = needs_drop && rest_how(rt, at, after, m) != DropHow::NothingToDrop;
        let mut split = PartialDrop { flag: drop_at.is_some_and(|loc| scope_tests_flag(rt, at, after, loc, place)), drops_resource, incomplete: hidden && drops_resource, ..PartialDrop::default() };
        let mut flagged_fields = Vec::new();
        let mut observed_enums = BTreeSet::new();
        let mut empty_places = BTreeMap::new();
        // (A move of path `ch` that runs and precedes this scope end on
        // every path to it, MIR dominance.)
        let moved_before_every = |ch| rt_md.moves.iter().any(|mv| {
            if mv.path != ch || !executes.contains(&mv.source.block) { return false; }
            let precedes = at.iter().all(|&at| {
                if mv.source.block == at.block {
                    mv.source.statement_index < at.statement_index || after && mv.source == at
                } else {
                    rt_doms.dominates(mv.source.block, at.block)
                }
            });
            precedes && matches!(rt_body.basic_blocks[mv.source.block].statements.get(mv.source.statement_index).map(|st| &st.kind),
                Some(StatementKind::Assign(asg)) if matches!(asg.1, Rvalue::Use(Operand::Move(_))))
        });
        for (paths, conditional) in [(st.sub_moved, false), (st.sub_maybe, true)] {
            let mut paths = paths;
            paths.sort_by_key(|&ch| field_key(ch));
            for ch in paths {
                let field = move_paths[ch].place;
                if !matches!(field.projection.last(), Some(ProjectionElem::Field(..)))
                    || ancestors(&rt_md, ch).into_iter().any(|p| p != ch && (definitely_moved.contains(&p) || conditional && unavailable.contains(&p))
                        && matches!(move_paths[p].place.projection.last(), Some(ProjectionElem::Field(..))))
                {
                    continue;
                }
                let field_needs_drop = ty_info(field.ty(&body.local_decls, tcx).ty).1;
                if !field_needs_drop && needs_drop && (conditional || ty.is_box()) {
                    continue;
                }
                let column = columns.iter().find(|(_, p, _)| *p == field);
                if let Some((_, _, name)) = column {
                    let names = if conditional { &mut split.conditional } else { &mut split.moved };
                    names.push(name.clone());
                    if conditional && field_needs_drop && move_paths[ch].first_child.is_none() {
                        flagged_fields.push(ch);
                    }
                } else if field.projection.iter().any(|p| matches!(p, ProjectionElem::Downcast(..))) {
                    // The enum field can still hold its discriminant. Use
                    // its named parent for the moved payload explanation.
                    if let Some((_, parent, name)) = columns.iter()
                        .filter(|(_, p, _)| p.local == field.local && field.projection.starts_with(p.projection)
                            && p.projection.len() >= place.projection.len())
                        .max_by_key(|(_, p, _)| p.projection.len())
                    {
                        let parent = match rt_md.rev_lookup.find(parent.as_ref()) {
                            LookupResult::Exact(path) => Some(path),
                            LookupResult::Parent(_) => None,
                        };
                        if let Some(parent) = parent {
                            observed_enums.insert((parent, name));
                        }
                        if parent.is_some_and(|p| rest_how(rt, at, after, p) == DropHow::NothingToDrop) {
                            let empty_place = move_paths[parent.unwrap()].place;
                            empty_places.insert(PlaceId::new(tcx, empty_place), (empty_place, name.clone()));
                            if !split.payloads_empty.contains(name) {
                                split.payloads_empty.push(name.clone());
                            }
                            // Inactive variants appear uninitialized too.
                            // Retain a definite move explanation only if
                            // a real transfer precedes this scope end.
                            if moved_before_every(ch) && !split.payloads_moved.contains(name) {
                                split.payloads_moved.push(name.clone());
                            }
                        } else if conditional || at.iter().any(|&l| may_after(&rt_moved_entry, &|set, l| moved_transfer(&rt_md, &rt_body, set, l), l, after).contains(&ch)) {
                            // (txfix27 C083: a payload the borrow checker
                            // sees as gone on every path, because the
                            // other paths left another variant active, was
                            // moved out only where a move of it precedes
                            // this scope end on every path: `match message
                            // { Write { body, .. } => drop(body), Pair(..)
                            // => {} }` moves it on one arm only.)
                            let some_paths = !conditional && !moved_before_every(ch);
                            if some_paths && !split.payloads_moved_on_some_paths.contains(name) {
                                split.payloads_moved_on_some_paths.push(name.clone());
                            }
                            let names = if conditional || some_paths { &mut split.payloads_conditional } else { &mut split.payloads_moved };
                            if !names.contains(name) {
                                names.push(name.clone());
                            }
                            split.incomplete = true;
                        }
                        // (txfix4 follow-up: else an inactive variant's
                        // payload, uninitialized on every path but never
                        // moved: the `else` of `let W { r: Ok(n), t } =
                        // w`, where w.r is Err and dropped whole. Not
                        // "a value inside w.r was moved out earlier". A
                        // maybe-moved one keeps "may have been moved out
                        // above" and its drop-flag sentence.)
                    } else {
                        split.incomplete = true;
                    }
                }
            }
        }
        for (_, _, name, how, _) in fields {
            if how == DropHow::Drops && columns.iter().chain(synth).any(|(_, p, n)| p.local == place.local && *n == name) {
                if !split.dropped.contains(&name) {
                    split.dropped.push(name);
                }
            } else if how != DropHow::NothingToDrop {
                split.incomplete |= !split.conditional.contains(&name);
            }
        }
        if drops_resource && !ty.is_box() && split.dropped.is_empty() && split.conditional.is_empty()
            && split.payloads_conditional.is_empty()
        {
            // A partially moved enum can retain a payload with no column
            // or move path. A missing field name says nothing about its drop.
            split.incomplete = true;
        }
        if moved_tuple {
            // Moving the tuple as a whole transfers every owned field.
            split.moved = ty.tuple_fields().iter().enumerate().filter(|(_, ty)| !ty_info(*ty).0)
                .map(|(i, _)| format!("{name}.{i}")).collect();
        }
        if (1..=2).contains(&flagged_fields.len()) {
            if let Some(outcomes) = field_origins(&flagged_fields, at, after) {
                split.one_of_two = flagged_fields.len() == 2 && split.conditional.len() == 2
                    && outcomes.iter().all(|(held, _)| held.count_ones() == 1)
                    && outcomes.iter().any(|(held, _)| *held == 1)
                    && outcomes.iter().any(|(held, _)| *held == 2);
                for (i, &field) in flagged_fields.iter().enumerate() {
                    let bit = 1 << i;
                    if outcomes.iter().any(|(held, _)| held & bit != 0)
                        && outcomes.iter().all(|(held, refill)| held & bit == refill & bit)
                    {
                        split.refilled.extend(cx.name(move_paths[field].place));
                    }
                }
            }
        }
        for (root, name) in observed_enums {
            split.variant_drops.extend(variant_drops(rt, at, after, drop_at, root, name));
        }
        if split.moved.is_empty() && split.conditional.is_empty()
            && split.payloads_moved.is_empty() && split.payloads_conditional.is_empty()
            && split.payloads_empty.is_empty() && !split.incomplete
        {
            continue;
        }
        for (empty_id, (empty_place, empty)) in empty_places.iter().filter(|(_, (p, _))| *p != place) {
            out.push((empty_id.clone(), PartialDrop {
                flag: drop_at.is_some_and(|loc| tests_flag(loc, *empty_place)),
                payloads_empty: vec![empty.clone()],
                payloads_moved: split.payloads_moved.iter().filter(|name| *name == empty).cloned().collect(),
                variant_drops: split.variant_drops.iter().filter(|drop| drop.column == *empty).cloned().collect(),
                ..PartialDrop::default()
            }));
        }
        out.push((PlaceId::new(tcx, place), split));
    }
    out

    }
}

/// Stage 5a: emits `Fact::HoldEnd` events where an individual direct or via-call holder
/// stops holding a loan that remains in scope elsewhere.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_per_holder_ends<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    source_slots: &'a crate::facts::holder_path::HolderPath<'a, 'tcx>,
    stores: &'a crate::facts::repoints::IncomingStores<'a, 'tcx>,
    direct: &DirectHolders<'a, 'tcx>,
    holders_data: &HoldersData<'tcx>,
    cursors: &mut FlowCursors<'_, 'bwf, 'tcx>,
) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let columns = &cols.columns;
    let synth = &cols.synth;
    let move_data = env.move_data;
    let pfacts = bwf.input_facts.as_ref();
    let table = bwf.location_table.as_ref();
    let base = pol_data.base;
    let for_loops = &pol_data.for_loops;
    let out_for = |loan: BorrowIndex| pol_data.out_for(loan);
    let untracked_at = |p: Point| pol_data.untracked_at(&loans_data.unused, p);
    let held_by = |local: Local, p: Point| pol_data.held_by(local, p);
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let collection_place = |loan: usize| pol_data.collection_place(env, loan);
    let executed_successors = |loc: Location| env.executed_successors(loc);
    let mut flow = &mut cursors.flow;
    let inscope = &mut cursors.inscope;
    let mut evs = std::mem::take(&mut loans_data.evs);
    let mut inline_holder_ends = std::mem::take(&mut loans_data.inline_holder_ends);
    let loans = &loans_data.loans;
    let unused = &loans_data.unused;
    let ended_edges = &loans_data.ended_edges;
    let terminal_ends = &loans_data.terminal_ends;
    let holder_columns = &holders_data.holder_columns;
    let end_provenance = |flow: &mut Flow<'_, '_, 'tcx>, loc: Location, bi: BorrowIndex, li: &LoanInfo, only: Option<Place<'tcx>>, repoint: bool| {
        compute_end_provenance(env, cols, pol_data, loans_data, source_slots, stores, direct, holders_data, flow, loc, bi, li, only, repoint)
    };
    let _ = (move_data, pfacts, for_loops, untracked_at, held_by, executed_successors, unused);
    // ---- per-holder ends ---------------------------------------------------------
    // Where a direct or via-call holder stops holding a loan that goes on.
    // (rgap2: built only for a holder end drawn beside a row's named end.)
    let mut holder_live: Option<crate::facts::liveness::Liveness<'_, 'tcx>> = None;
    if let Some(t) = table {
        let killed: BTreeSet<_> = pfacts.into_iter().flat_map(|f| f.loan_killed_at.iter().copied()).collect();
        let succs_of = |loc: Location| -> Vec<Location> {
            let data = &body.basic_blocks[loc.block];
            if loc.statement_index < data.statements.len() {
                return vec![loc.successor_within_block()];
            }
            data.terminator()
                .successors()
                .filter(|s| !body.basic_blocks[*s].is_cleanup && !is_unreachable(body, *s) && runs.contains(s))
                .filter(|s| match &data.terminator().kind {
                    TerminatorKind::FalseEdge { real_target, .. } => s == real_target,
                    _ => true,
                })
                .map(|s| Location { block: s, statement_index: 0 })
                .collect()
        };
        // Every way on from `s` ends the loan before it leaves `row` (a
        // temporary carried it to the row's end; the `BorrowEnd` says it).
        // A way that leaves the row with the loan going on (the loop-back
        // edge beside a `break` on one row) needs the holder's own end.
        let ends_on_row = |s: Location, row: usize, loan: usize| -> bool {
            let mut seen: BTreeSet<Location> = BTreeSet::new();
            let mut work = vec![s];
            while let Some(x) = work.pop() {
                if !seen.insert(x) {
                    continue;
                }
                if seen.len() > 1024 || cx.rows.row.get(&x).is_some_and(|r| *r != row) {
                    return false;
                }
                let next = succs_of(x);
                if next.is_empty() {
                    if terminal_ends.contains(&(x, loan)) { continue; }
                    return false;
                }
                for y in next {
                    if !ended_edges.contains(&(x, y, loan)) {
                        work.push(y);
                    }
                }
            }
            true
        };
        for l in loans {
            if unused.contains(&l.loan) {
                continue;
            }
            let bi = BorrowIndex::from_usize(l.loan);
            let collection_loan = !for_loops.is_empty() && collection_place(l.loan).is_some();
            let mut holders = holder_columns.get(&l.loan).cloned().unwrap_or_default();
            for (_, p, name) in columns.iter().chain(synth) {
                if l.via_call.contains(&PlaceId::new(tcx, *p)) && !holders.iter().any(|(_, slot, _)| slot == p) {
                    holders.push((*p, *p, name.clone()));
                }
            }
            let refs: Vec<_> = holders.iter().filter(|(p, _, _)| decl_place_ty(tcx, body, *p).is_ref()).collect();
            for (hp, held_slot, h) in &holders {
                let hp = *hp;
                let mut item_iterators = for_loops.iter().filter(|it| collection_loan && hp.projection.is_empty()
                    && decl_place_ty(tcx, body, hp).is_ref()
                    && it.bindings.iter().any(|b| b.local == hp.local && held_by(hp.local, t.mid_index(b.at)).contains(&l.loan)));
                let iterator = item_iterators.next().filter(|_| item_iterators.next().is_none())
                    .and_then(|it| Some((it.storage, move_data.rev_lookup.find_local(it.storage)?)));
                for (&loc, &row) in &cx.rows.row {
                    if !runs.contains(&loc.block) {
                        continue;
                    }
                    let held_here = held_by_place(hp, t.start_index(loc)).contains(&l.loan)
                        || held_by_place(hp, t.mid_index(loc)).contains(&l.loan);
                    if !held_here {
                        continue;
                    }
                    let succs = succs_of(loc);
                    let executable = executed_successors(loc);
                    for s in succs {
                        if held_by_place(hp, t.start_index(s)).contains(&l.loan) {
                            continue;
                        }
                        // (The loan itself ends here: its `BorrowEnd` says so.)
                        let goes_on = if l.loan >= base {
                            untracked_at(t.start_index(s)).contains(&bi)
                        } else {
                            inscope.seek_before_primary_effect(s);
                            inscope.get().contains(bi)
                        };
                        if !goes_on {
                            continue;
                        }
                        let to_line = cx.r.next_row(&cx.rows, s, row);
                        let to_col = cx.rows.col.get(&s).copied().unwrap_or(0);
                        let mut f = cx.ev(loc, Fact::HoldEnd { loan: l.loan, holder: h.clone(), to_line, to_col });
                        f.1.occurrence.successor = Some(s);
                        f.1.loan_holders.insert(PlaceId::new(tcx, *held_slot));
                        let (_, paths, _, _, _, proofs, _, _) = end_provenance(&mut flow, loc, bi, l, Some(hp), false);
                        // This boundary ends the containing column's use. Keep the
                        // stored reference's exact identity in loan_holders separately.
                        f.1.end_places.push(EndPlace::new(tcx, hp, h.clone()));
                        f.1.holder_proofs = proofs;
                        if executable.contains(&s) && decl_place_ty(tcx, body, hp).is_ref()
                            && held_by_place(hp, t.start_index(s)).is_empty()
                        {
                            inscope.seek_before_primary_effect(s);
                            if !inscope.get().iter().any(|loan| {
                                let borrowed = bwf.borrow_set[loan].borrowed_place();
                                place_under(borrowed, hp) || place_under(hp, borrowed)
                            }) {
                                f.1.stopped_references.insert(PlaceId::new(tcx, hp));
                            }
                        }
                        if executable.contains(&s) {
                            if let Some((storage, path)) = iterator {
                                if held_by(storage, t.mid_index(loc)).contains(&l.loan)
                                    && held_by(storage, t.start_index(s)).contains(&l.loan)
                                    && flow.state(&[loc], true, path).word() == "own"
                                {
                                    f.1.continuing_iterator = Some(storage);
                                }
                            }
                        }
                        // Propagation across this edge requires the same live
                        // reference origin on both ends. The successor alone
                        // can contain a loan introduced by another predecessor.
                        f.1.continuing_places = refs.iter().filter(|_| executable.contains(&s)).filter_map(|(p, _, n)| {
                            let TyKind::Ref(region, ..) = *decl_place_ty(tcx, body, *p).kind() else { return None };
                            let origin = Origin::from(region_vid(region)?);
                            let out = out_for(bi)?;
                            let carries = |at| out.origin_contains_loan_at.get(&at)?.get(&origin);
                            if !carries(t.mid_index(loc))?.contains(&bi) || !carries(t.start_index(s))?.contains(&bi)
                                || killed.contains(&(bi, t.mid_index(loc))) { return None; }
                            // A Copy field may have no move path of its own.
                            // Its nearest tracked ancestor's initialization
                            // bit excludes whole moves but ignores sibling moves.
                            let mpi = match move_data.rev_lookup.find(p.as_ref()) {
                                LookupResult::Exact(m) | LookupResult::Parent(Some(m)) => m,
                                LookupResult::Parent(None) => return None,
                            };
                            let state = flow.state(&[loc], true, mpi);
                            (state.may_init && !state.may_uninit).then(|| EndPlace::new(tcx, *p, n.clone()))
                        }).collect::<BTreeSet<_>>().into_iter().collect();
                        f.1.transfer_paths = paths;
                        f.1.order.2 = 1;
                        // rgap2 (#1249): the reference binding the loan was
                        // stored in, whose own last use is on the row where
                        // the loan ends, beside a holder that has it only
                        // through a call that tied their lifetimes, which
                        // the row's `BorrowEnd` names (`r3` of `println!("{}
                        // {}", r3, r4)` after `copy_over(&mut r3, &mut r4)`:
                        // both hold c's loan into the row, E0502 on `c.push`
                        // before it, and the end names r4). r3's own end is
                        // drawn, as the holder end it is. (Not a holder of it
                        // through a reference to it, `c = &b` after `b = &a`:
                        // the row's end names the outermost; nor a hand-off,
                        // a holder whose value is copied or moved on into
                        // another place here, `Some(third) => …`; nor beside
                        // an end on a path a call that never returns takes,
                        // `assert_eq!`'s failing one.)
                        let beside_named_end = hp.projection.is_empty() && decl_place_ty(tcx, body, hp).is_ref()
                            && l.direct_holders.contains(&PlaceId::new(tcx, hp))
                            && evs.get(&row).is_some_and(|row_evs| row_evs.iter().any(|e| matches!(&e.fact,
                                Fact::BorrowEnd { loan, why, .. } if *loan == l.loan && !e.loan_holders.contains(&PlaceId::new(tcx, hp)) && why != "non-returning call"
                                    && e.loan_holders.iter().any(|p| l.via_call.contains(p) && !l.direct_holders.contains(p)))))
                            && !body[loc.block].statements.get(loc.statement_index).is_some_and(|st| matches!(&st.kind,
                                StatementKind::Assign(a) if matches!(&a.1, Rvalue::Use(Operand::Copy(p) | Operand::Move(p)) if p.local == hp.local)))
                            // (Its own last use: nothing reads it later, not a
                            // holder whose reference is swapped out here and
                            // that is read again with another one.)
                            && !holder_live.get_or_insert_with(|| crate::facts::liveness::Liveness::new(tcx, body, bwf))
                                .read_later(hp.local, &[], true, Some(s));
                        if ends_on_row(s, row, l.loan) && !beside_named_end {
                            inline_holder_ends.push(f);
                        } else {
                            push(&mut evs, f);
                        }
                    }
                }
            }
        }
    }

    let _ = &mut flow;
    loans_data.evs = evs;
    loans_data.inline_holder_ends = inline_holder_ends;
}

/// Stage 5b: scans aggregate/variant constructions and call operands to record
/// `returned_operand_loans`, `variant_constructions`, and operand-aggregate holder links.
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_call_operand_and_variant_holders<'a, 'bwf, 'tcx>(
    env: &BodyEnv<'a, 'bwf, 'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &LoansData<'_, 'tcx>,
    direct: &DirectHolders<'a, 'tcx>,
    holders_data: &mut HoldersData<'tcx>,
) -> HolderEndsData {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let table = bwf.location_table.as_ref();
    let loans = &loans_data.loans;
    let array_offsets = &holders_data.array_offsets;
    let holder_columns = &holders_data.holder_columns;
    let installations = &holders_data.installations;
    let call_holders = &mut holders_data.call_holders;
    let held_by_place = |place: Place<'tcx>, p: Point| pol_data.held_by_place(env, place, p);
    let taken_at = |loan: usize| pol_data.taken_at(env, loan);
    let opaque = |place: Place<'tcx>| {
        let ty = decl_place_ty(tcx, body, place);
        !ty.is_ref() && !regions_of(ty).is_empty()
    };
    let _ = (array_offsets, holder_columns);
    let projected_stores: BTreeMap<_, _> = installations.iter().filter_map(|install| {
        let at = install.occurrence.at;
        let StatementKind::Assign(write) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
        (!write.0.projection.is_empty() && write.0.projection.len() == install.place.projection.len())
            .then_some((at, install))
    }).collect();
    let issued: BTreeMap<_, _> = loans.iter().filter_map(|l| Some((taken_at(l.loan)?, l.loan))).collect();
    let doms = body.basic_blocks.dominators();
    let mut returned_operand_loans = BTreeSet::new();
    let mut operand_aggregates = BTreeMap::new();
    let mut variant_constructions = Vec::new();
    // A literal stores what its fields' operands hold (`(a, a)` puts a's
    // loan in `h.0` and `h.1`; `R { r: s }` s's).
    if let Some(t) = table {
        for (&loc, _) in &cx.rows.row {
            let Some(st) = body.basic_blocks[loc.block].statements.get(loc.statement_index) else { continue };
            let StatementKind::Assign(asg) = &st.kind else { continue };
            let (operands, array) = match &asg.1 {
                Rvalue::Aggregate(k, ops) if matches!(&**k, AggregateKind::Adt(..) | AggregateKind::Tuple | AggregateKind::Array(_)) =>
                    (ops.raw.as_slice(), matches!(&**k, AggregateKind::Array(_))),
                Rvalue::Repeat(o, _) => (std::slice::from_ref(o), true),
                _ => continue,
            };
            if runs.contains(&loc.block) {
                let mut ids: Vec<AggregateLoan> = Vec::new();
                let variant = match &asg.1 {
                    Rvalue::Aggregate(kind, _) => match &**kind {
                        AggregateKind::Adt(def, index, ..) if tcx.adt_def(*def).is_enum() =>
                            Some((*index, tcx.adt_def(*def).variant(*index))),
                        _ => None,
                    },
                    _ => None,
                };
                let carried = |p, at| {
                    let held = held_by_place(p, t.start_index(at));
                    let name = cx.name(p);
                    // A whole operand can carry its fields' loans. Compare MIR
                    // projections before resolving a holder to its published column.
                    let in_operand = |h: &PlaceId| PlaceId::new(tcx, p).contains(h);
                    let mut slots = Vec::new();
                    direct_holders::reference_slots(tcx, body, p, &array_offsets, &mut slots);
                    let direct_value = !slots.is_empty() && !opaque(p);
                    let exact: BTreeSet<_> = slots.into_iter().flat_map(|p| direct.before(at, p).loans).collect();
                    loans.iter().filter(|l| l.runs && held.contains(&l.loan)
                        && (exact.contains(&l.loan) || l.via_call.iter().any(in_operand)
                            || name.is_none() || (!direct_value && holder_columns.get(&l.loan).is_some_and(|hs|
                                hs.iter().any(|(slot, _, _)| place_under(*slot, p)))))
                        && !loans.iter().any(|child| held.contains(&child.loan) && child.made_through.contains(&l.loan)))
                        .map(|l| l.loan).collect()
                };
                let selected = |loan: &mut AggregateLoan| {
                    loan.conditional |= taken_at(loan.loan).is_some_and(|at| !doms.dominates(at.block, loc.block));
                };
                let field_loans: Vec<_> = if variant.is_some() {
                    operands.iter().map(|operand| {
                        let mut loans = Vec::new();
                        cx.operand_loans(operand, loc, &issued, &runs, &carried, &mut loans);
                        for loan in &mut loans {
                            selected(loan);
                            if let Some(existing) = ids.iter_mut().find(|prior| prior.loan == loan.loan && prior.issued == loan.issued) {
                                existing.conditional &= loan.conditional;
                            } else {
                                ids.push(*loan);
                            }
                        }
                        loans
                    }).collect()
                } else {
                    for operand in operands {
                        cx.operand_loans(operand, loc, &issued, &runs, &carried, &mut ids);
                    }
                    ids.iter_mut().for_each(selected);
                    Vec::new()
                };
                let span = st.source_info.span;
                let vec_call = array.then(|| cx.vec_results.get(&span.ctxt().outer_expn())).flatten();
                if asg.0.as_local() == Some(RETURN_PLACE) {
                    returned_operand_loans.extend(ids.iter().filter(|b| b.issued).map(|b| b.loan));
                }
                if let Some((index, variant)) = variant {
                    let base = asg.0.project_deeper(&[ProjectionElem::Downcast(Some(variant.name), index)], tcx);
                    let fields = variant.fields.iter_enumerated().zip(operands).zip(field_loans).filter_map(|(((field, _), operand), loans)| {
                        let ty = operand.ty(&body.local_decls, tcx);
                        let place = tcx.mk_place_field(base, field, ty);
                        (!loans.is_empty()).then(|| VariantField {
                            place: EndPlace::new(tcx, place, cx.name(place).unwrap_or_default()),
                            loans,
                        })
                    }).collect();
                    variant_constructions.push(VariantConstruction {
                        location: loc,
                        destination: EndPlace::new(tcx, asg.0, cx.name(asg.0).unwrap_or_default()),
                        variant: index.index(),
                        fields,
                    });
                }
                let definition = vec_call.map_or(loc, |(call, _)| *call);
                operand_aggregates.entry(definition).or_insert_with(Vec::new).extend(ids);
            }
        }
    }
    variant_constructions.sort_by_key(|construction| construction.location);
    for (&at, holders) in call_holders.iter_mut() {
        let Some(receiver) = &mut holders.receiver else { continue };
        let TerminatorKind::Call { args, .. } = &body[at.block].terminator().kind else { continue };
        let retained: BTreeSet<_> = receiver.loans.iter().filter(|loan| loan.signature_tied).map(|loan| loan.argument).collect();
        for index in retained {
            let Some(place) = args[index].node.place() else { continue };
            if let Some(at) = operand_construction(body, &runs, at, place) {
                receiver.operands.extend(operand_aggregates.get(&at).into_iter().flatten().copied());
            }
        }
    }

    let _ = projected_stores;
    HolderEndsData {
        returned_operand_loans,
        variant_constructions,
    }
}
