//! Stage 2 of `body_facts`: Polonius origin/loan analysis (for tracked and
//! untracked loans), `for`-loop iterator discovery, call relationships, and
//! `holders_any` indexing.

use super::*;
use super::setup::BodyEnv;
use std::rc::Rc;

/// Polonius outputs, origin tables, untracked loans, `for`-loop iterators,
/// call relationships, and per-loan holder sets across the body.
pub(super) struct PoloniusData<'tcx> {
    pub(super) for_loops: Vec<IteratorStorage>,
    pub(super) origins_of: BTreeMap<Local, Vec<Origin>>,
    pub(super) all_origins: BTreeMap<Local, Vec<Origin>>,
    pub(super) base: usize,
    pub(super) untracked: Vec<Untracked<'tcx>>,
    pub(super) pol: Option<Rc<Output<RustcFacts>>>,
    pub(super) spol: Option<Output<RustcFacts>>,
    pub(super) call_relationships: crate::facts::call_relationships::CallRelationships,
    pub(super) holders_any: BTreeMap<BorrowIndex, Vec<(usize, PlaceId)>>,
    /// hfix1: which variables rustc counts as used after each row.
    pub(super) nll_rows: crate::facts::nll_uses::NllRows,
}

impl<'tcx> PoloniusData<'tcx> {
    /// Whether `l` is the hidden storage local of a desugared `for`-loop iterator.
    pub(super) fn for_iter(&self, l: Local) -> bool {
        self.for_loops.iter().any(|it| it.storage == l)
    }

    /// Selects the Polonius output tracking `loan` (main `pol` for borrowck loans,
    /// secondary `spol` for untracked loans).
    pub(super) fn out_for(&self, loan: BorrowIndex) -> Option<&Output<RustcFacts>> {
        if loan.index() >= self.base { self.spol.as_ref() } else { self.pol.as_deref() }
    }

    /// User places whose origin holds `loan` at Polonius point `p`.
    pub(super) fn holders_at(&self, p: Point, loan: BorrowIndex) -> Vec<PlaceId> {
        let out_for = |loan: BorrowIndex| self.out_for(loan);
        let origins_of = &self.origins_of;
    let mut out = Vec::new();
    let Some(pol) = out_for(loan) else { return out };
    let Some(m) = pol.origin_contains_loan_at.get(&p) else { return out };
    for (local, os) in origins_of {
        if os.iter().any(|o| m.get(o).is_some_and(|ls| ls.contains(&loan))) {
            out.push(PlaceId::local(*local));
        }
    }
    out

    }

    /// Last user holders carrying `loan` on CFG paths reaching `loc` (excluding imaginary/cleanup edges).
    pub(super) fn last_holders(&self, env: &BodyEnv<'_, '_, 'tcx>, loc: Location, loan: BorrowIndex) -> Vec<PlaceId> {
        let body = env.body;
        let table = env.bwf.location_table.as_ref();
        let preds_all = crate::facts::graph::Inputs(body);
        let holders_at = |p: Point, loan: BorrowIndex| self.holders_at(p, loan);
    let Some(t) = table else { return Vec::new() };
    let mut seen: BTreeSet<Location> = BTreeSet::new();
    let mut out: Vec<PlaceId> = Vec::new();
    let mut work = vec![loc];
    while let Some(l) = work.pop() {
        if !seen.insert(l) {
            continue;
        }
        if seen.len() > 4096 {
            return Vec::new();
        }
        let mut hs = holders_at(t.mid_index(l), loan);
        if hs.is_empty() {
            hs = holders_at(t.start_index(l), loan);
        }
        if !hs.is_empty() {
            for h in hs {
                if !out.contains(&h) {
                    out.push(h);
                }
            }
            continue;
        }
        if l.statement_index > 0 {
            work.push(Location { block: l.block, statement_index: l.statement_index - 1 });
        } else {
            for p in &preds_all[l.block] {
                let pdata = &body.basic_blocks[*p];
                let imaginary = matches!(&pdata.terminator().kind,
                    TerminatorKind::FalseEdge { imaginary_target, real_target } if *imaginary_target == l.block && *real_target != l.block);
                if !pdata.is_cleanup && !imaginary {
                    work.push(Location { block: *p, statement_index: pdata.statements.len() });
                }
            }
        }
    }
    out.sort();
    out

    }

    /// Untracked loans present in any Polonius origin at point `p` (plus unused caller parameters).
    pub(super) fn untracked_at(&self, unused: &[usize], p: Point) -> BTreeSet<BorrowIndex> {
        let mut out: BTreeSet<BorrowIndex> = unused.iter().map(|l| BorrowIndex::from_usize(*l)).collect();
        if let Some(m) = self.spol.as_ref().and_then(|o| o.origin_contains_loan_at.get(&p)) {
            for ls in m.values() {
                out.extend(ls.iter().copied().filter(|l| l.index() >= self.base));
            }
        }
        out
    }

    /// Loans (tracked and untracked) contained in any of `os` at point `p`.
    pub(super) fn held_in(&self, os: &[Origin], p: Point) -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        for (o, untracked) in [(self.pol.as_deref(), false), (self.spol.as_ref(), true)] {
            let Some(m) = o.and_then(|o| o.origin_contains_loan_at.get(&p)) else { continue };
            for og in os {
                out.extend(m.get(og).into_iter().flatten().map(|l| l.index()).filter(|l| (*l >= self.base) == untracked));
            }
        }
        out
    }

    /// Loans held by any origin of `local` at point `p`.
    pub(super) fn held_by(&self, local: Local, p: Point) -> BTreeSet<usize> {
        self.held_in(self.all_origins.get(&local).map(Vec::as_slice).unwrap_or(&[]), p)
    }

    /// Loans held by the origins of `place`'s own type at point `p`.
    pub(super) fn held_by_place(&self, env: &BodyEnv<'_, '_, 'tcx>, place: Place<'tcx>, p: Point) -> BTreeSet<usize> {
        let os = regions_of(decl_place_ty(env.tcx, env.body, place));
        if place.projection.is_empty() || os.is_empty() {
            return self.held_by(place.local, p);
        }
        self.held_in(&os, p)
    }

    /// Location where `loan` is issued (`None` for caller parameter loans).
    pub(super) fn taken_at(&self, env: &BodyEnv<'_, '_, 'tcx>, loan: usize) -> Option<Location> {
        if loan < self.base {
            env.bwf.borrow_set.location_map().get_index(loan).map(|(l, _)| *l)
        } else {
            self.untracked.get(loan - self.base).and_then(|u| u.at)
        }
    }

    /// Collection place lent by `loan`, if the borrowed place has a recognized collection type.
    pub(super) fn collection_place(&self, env: &BodyEnv<'_, '_, 'tcx>, loan: usize) -> Option<Place<'tcx>> {
        let place = if loan < self.base {
            env.bwf.borrow_set.location_map().get_index(loan)?.1.borrowed_place()
        } else {
            let origin = &self.untracked[loan - self.base];
            origin.place.or_else(|| origin.param.map(|p| env.tcx.mk_place_deref(Place::from(p))))?
        };
        let ty = place.ty(env.body, env.tcx).ty;
        crate::facts::iterators::collection_type(env.tcx, ty, true).then_some(place)
    }
}

/// Intermediate output of Stage 2a before Stage 2b scans `holders_any`.
pub(super) struct PoloniusInit<'tcx> {
    pub(super) for_loops: Vec<IteratorStorage>,
    pub(super) origins_of: BTreeMap<Local, Vec<Origin>>,
    pub(super) all_origins: BTreeMap<Local, Vec<Origin>>,
    pub(super) base: usize,
    pub(super) untracked: Vec<Untracked<'tcx>>,
    pub(super) pol: Option<Rc<Output<RustcFacts>>>,
    pub(super) spol: Option<Output<RustcFacts>>,
}

/// Only the secondary computation for untracked references consumes
/// this copy. We read origin and loan relations, never move diagnostics
/// or the drop-live debug table from this solve. In Polonius, the only
/// path from initialization to origin liveness is
///   var_maybe_partly_initialized_on_exit -> var_drop_live_on_entry
///     -> drop_of_var_derefs_origin -> origin_live_on_entry.
/// No such edge means the second initialization fixed point cannot
/// affect any loan. Preserve even a single possible drop use. The
/// compiler's original input, whole solve and verifier stay untouched.
fn prepare_untracked(g: &mut rustc_borrowck::consumers::PoloniusInput) {
    if g.drop_of_var_derefs_origin.is_empty() {
        g.child_path.clear();
        g.path_is_var.clear();
        g.path_assigned_at_base.clear();
        g.path_moved_at_base.clear();
        g.path_accessed_at_base.clear();
    }
}

#[test]
fn secondary_loan_initialization_only_for_a_possible_drop_read() {
    use rustc_borrowck::consumers::PoloniusInput;
    let [a,b,c] = [0,1,2].map(Point::from_usize);
    let local = Local::from_usize(1);
    let path = MovePathIndex::from_usize(1);
    let loan = BorrowIndex::from_usize(0);
    let origin = Origin::from_usize(0);
    for read in [false, true] {
        for drop_read in [false, true] {
            let mut g = PoloniusInput::default();
            g.cfg_edge.extend([(a,b),(b,c)]);
            g.loan_issued_at.push((origin,loan,a));
            g.path_is_var.push((path,local));
            g.path_assigned_at_base.push((path,a));
            g.var_dropped_at.push((local,c));
            if read {
                g.var_used_at.push((local,c));
                g.use_of_var_derefs_origin.push((local,origin));
            }
            if drop_read {
                g.drop_of_var_derefs_origin.push((local,origin));
            }
            let original = Output::compute(&g,Algorithm::Naive,true);
            prepare_untracked(&mut g);
            assert_eq!(g.path_is_var.is_empty(), !drop_read);
            let projected = Output::compute(&g,Algorithm::Naive,true);
            assert_eq!(projected.loans_in_scope_at(b).contains(&loan), read || drop_read);
            assert_eq!(original.loan_live_at,projected.loan_live_at);
            assert_eq!(original.origin_contains_loan_at,projected.origin_contains_loan_at);
            assert_eq!(original.origin_live_on_entry,projected.origin_live_on_entry);
            assert_eq!(original.subset,projected.subset);
        }
    }
}

/// Stage 2a: runs naive Polonius on borrowck facts, collects `for`-loop iterators
/// and local origins, discovers untracked loans (parameters, constants, shared reborrows),
/// and runs secondary Polonius (`spol`) for untracked loans.
pub(super) fn collect_origins_and_untracked<'tcx>(
    env: &BodyEnv<'_, '_, 'tcx>,
) -> PoloniusInit<'tcx> {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    // ---- Polonius, once ---------------------------------------------------------
    let pfacts = bwf.input_facts.as_ref();
    let table = bwf.location_table.as_ref();
    let pol = pfacts.map(|f| crate::portable::full_polonius(body.source.def_id(), f));
    // The hidden iterator of a `for` loop (`let mut iter =
    // IntoIterator::into_iter(<head>)` in the desugaring).
    let for_loops = crate::facts::iterators::collect(tcx, body, |p| cx.name(p));
    let for_iter = |l: Local| for_loops.iter().any(|it| it.storage == l);
    let mut origins_of: BTreeMap<Local, Vec<Origin>> = BTreeMap::new();
    // Every local's (temporaries' and the return place's too).
    let mut all_origins: BTreeMap<Local, Vec<Origin>> = BTreeMap::new();
    if let Some(f) = pfacts {
        for (local, origin) in f.use_of_var_derefs_origin.iter().chain(f.drop_of_var_derefs_origin.iter()) {
            let os = all_origins.entry(*local).or_default();
            if !os.contains(origin) {
                os.push(*origin);
            }
            if cx.names.locals.contains_key(local) {
                let os = origins_of.entry(*local).or_default();
                if !os.contains(origin) {
                    os.push(*origin);
                }
            }
        }
    }
    // ---- loans borrowck doesn't track ---------------------------------------------
    // What a reference parameter holds (the caller's loan: `self` of `&mut
    // self`), a reference to a constant (`"hi"`, a promoted `&5`), and a
    // borrow borrowck ignores because nothing in the body can conflict with
    // it (a shared reborrow through a shared reference, `&*r` or the auto-ref
    // of `r.len()`; a borrow of an immutable parameter that is never moved).
    // They get the loan ids after borrowck's and a Polonius run of their own,
    // on the body's location-specific subset facts only: rustc relates every
    // parameter's and the return value's region to the fn's universal regions
    // at every point, which would carry one parameter's loan into every
    // other parameter of the same lifetime (`longest<'a>(x: &'a str, y: &'a
    // str)`) and keep it there for the whole body.
    let base = bwf.borrow_set.location_map().len();
    let mut untracked: Vec<Untracked<'tcx>> = Vec::new();
    if let Some(t) = table {
        for p in body.args_iter() {
            let Some(name) = cx.names.locals.get(&p) else { continue };
            let TyKind::Ref(region, _, m) = body.local_decls[p].ty.kind() else { continue };
            let Some(vid) = region_vid(*region) else { continue };
            untracked.push(Untracked {
                source: LoanSource::Caller,
                at: None,
                issue: vec![(Origin::from(vid), t.start_index(Location::START))],
                lender: format!("*{}", name),
                kind: if m.is_mut() { FactBorrowKind::Mut } else { FactBorrowKind::Shared },
                place: None,
                assigned: Place::from(p),
                param: Some(p),
            });
        }
        let lmap = bwf.borrow_set.location_map();
        for (&loc, _) in &cx.rows.row {
            if !runs.contains(&loc.block) {
                continue;
            }
            let Some(st) = body.basic_blocks[loc.block].statements.get(loc.statement_index) else { continue };
            let StatementKind::Assign(asg) = &st.kind else { continue };
            let (lhs, rv) = &**asg;
            match rv {
                Rvalue::Ref(region, bk, place) if !matches!(bk, BorrowKind::Fake(_)) && !lmap.contains_key(&loc) => {
                    // (A deref coercion reborrows through a MIR temporary:
                    // `let s: &String = &gx;` is `&**_t` with `_t = &gx`.)
                    let resolved = resolve_temp_deref(tcx, body, *place);
                    // (Resolved to a place not behind a reference, it borrows
                    // what the temporary's own loan does: no new loan. What a
                    // Box points to is part of the Box's owner (lfT, D75.1):
                    // `let r: &i32 = &b` is `&**_t` with `_t = &b`, a reborrow
                    // of b's contents that holds `_t`'s loan of b, as the
                    // `Deref::deref` result of a `String` coercion does.)
                    if resolved != *place && crate::facts::flow::reference_deref(tcx, body, resolved).is_none() {
                        continue;
                    }
                    let place = &resolved;
                    let (Some(lender), Some(vid)) = (cx.name(*place), region_vid(*region)) else { continue };
                    untracked.push(Untracked {
                        source: LoanSource::Untracked,
                        at: Some(loc),
                        issue: vec![(Origin::from(vid), t.mid_index(loc))],
                        lender,
                        kind: if matches!(bk, BorrowKind::Mut { .. }) { FactBorrowKind::Mut } else { FactBorrowKind::Shared },
                        place: Some(*place),
                        assigned: *lhs,
                        param: None,
                    });
                }
                Rvalue::Use(Operand::Constant(c)) | Rvalue::Cast(_, Operand::Constant(c), _) if c.ty().is_ref() => {
                    // Only a constant some variable keeps (`let s = "hi";`, a
                    // field `h.r = "x"`), not one passed straight to a call.
                    let d = cx.dest_name(*lhs, loc, 0);
                    if d.starts_with('<') || d.ends_with("()") || d.starts_with("closure ") {
                        continue;
                    }
                    // (Into the origins of the place it is stored in: `p.0`'s,
                    // not every origin of `p`.)
                    let os: Vec<Origin> = regions_of(decl_place_ty(tcx, body, *lhs));
                    if os.is_empty() {
                        continue;
                    }
                    let text = tcx.sess.source_map().span_to_snippet(c.span).unwrap_or_default();
                    untracked.push(Untracked {
                        source: LoanSource::Static,
                        at: Some(loc),
                        issue: os.into_iter().map(|o| (o, t.mid_index(loc))).collect(),
                        lender: text.trim_start_matches('&').trim().to_string(),
                        kind: const_kind(c.ty()),
                        place: None,
                        assigned: *lhs,
                        param: None,
                    });
                }
                Rvalue::Aggregate(k, ops) => {
                    // A constant in a struct or tuple literal (`P { text: "x" }`).
                    for (f, o) in ops.iter_enumerated() {
                        let Operand::Constant(c) = o else { continue };
                        if !c.ty().is_ref() {
                            continue;
                        }
                        let Some(slot) = direct_holders::operand_place(tcx, body, *lhs, k, f) else { continue };
                        if !cx.is_user(*lhs) && cx.destination(*lhs, loc, 0).2.is_none() { continue; }
                        // (Into the field's own origins: `"left"` of `("left",
                        // "right")` is held by `p.0` only.)
                        let os = regions_of(decl_place_ty(tcx, body, slot));
                        if os.is_empty() {
                            continue;
                        }
                        let text = tcx.sess.source_map().span_to_snippet(c.span).unwrap_or_default();
                        untracked.push(Untracked {
                            source: LoanSource::Static,
                            at: Some(loc),
                            issue: os.into_iter().map(|o| (o, t.mid_index(loc))).collect(),
                            lender: text.trim_start_matches('&').trim().to_string(),
                            kind: const_kind(c.ty()),
                            place: None,
                            assigned: slot,
                            param: None,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    let spol = pfacts.filter(|_| !untracked.is_empty()).zip(table).map(|(f, t)| {
        let mut g = f.clone();
        g.loan_issued_at.clear();
        g.loan_killed_at.clear();
        g.loan_invalidated_at.clear();
        g.placeholder.clear();
        g.known_placeholder_subset.clear();
        // The regions inside what a reference parameter points to (`'a` of
        // `h: &mut Hold<'a>` or `v: &mut Vec<&'a T>`) are the caller's: a
        // loan stored there (`h.r = t`, `v.push(r)`) goes back with the
        // call and doesn't end in the body. Polonius keeps a universal
        // region live at every point.
        g.universal_region = body
            .args_iter()
            .flat_map(|p| match body.local_decls[p].ty.kind() {
                TyKind::Ref(_, inner, _) => regions_of(*inner),
                _ => Vec::new(),
            })
            .collect();
        // (rustc emits a location-independent constraint at every point.)
        let n = t.all_points().count();
        let mut count: BTreeMap<(Origin, Origin), usize> = BTreeMap::new();
        for (a, b, _) in &g.subset_base {
            *count.entry((*a, *b)).or_default() += 1;
        }
        g.subset_base.retain(|(a, b, _)| n < 2 || count[&(*a, *b)] < n);
        for (i, u) in untracked.iter().enumerate() {
            for (o, p) in &u.issue {
                g.loan_issued_at.push((*o, BorrowIndex::from_usize(base + i), *p));
            }
        }
        prepare_untracked(&mut g);
        Output::compute(&g, Algorithm::Naive, true)
    });

    let _ = for_iter;
    PoloniusInit {
        for_loops,
        origins_of,
        all_origins,
        base,
        untracked,
        pol,
        spol,
    }
}

/// Stage 2b: collects call relationships and indexes every user place whose origin
/// contains each loan at any Polonius point (`holders_any`), ordered by first row.
pub(super) fn collect_loan_holders_any<'tcx>(
    env: &BodyEnv<'_, '_, 'tcx>,
    init: PoloniusInit<'tcx>,
) -> PoloniusData<'tcx> {
    let tcx = env.tcx;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let checked = env.checked;
    let table = env.bwf.location_table.as_ref();
    let PoloniusInit { for_loops, origins_of, all_origins, base, untracked, pol, spol } = init;
    let call_relationships = crate::facts::call_relationships::collect(tcx, body, &cx.names.bindings, &runs, &checked, &cx.rows.event_row);
    // The Polonius output that tracks a loan.
    let out_for = |loan: BorrowIndex| if loan.index() >= base { spol.as_ref() } else { pol.as_deref() };
    let holders_at = |p: Point, loan: BorrowIndex| -> Vec<PlaceId> {
        let mut out = Vec::new();
        let Some(pol) = out_for(loan) else { return out };
        let Some(m) = pol.origin_contains_loan_at.get(&p) else { return out };
        for (local, os) in &origins_of {
            if os.iter().any(|o| m.get(o).is_some_and(|ls| ls.contains(&loan))) {
                out.push(PlaceId::local(*local));
            }
        }
        out
    };
    // Who held the loan last on the way to `loc`: on each way back over the
    // CFG (borrowck's imaginary edges and cleanup excluded), the nearest
    // location where some variable's origin contains it; the union over
    // the ways (two arms can leave it in different variables). Empty when
    // the search can't finish (it decides nothing then).
    let preds_all = crate::facts::graph::Inputs(body);
    let last_holders = |loc: Location, loan: BorrowIndex| -> Vec<PlaceId> {
        let Some(t) = table else { return Vec::new() };
        let mut seen: BTreeSet<Location> = BTreeSet::new();
        let mut out: Vec<PlaceId> = Vec::new();
        let mut work = vec![loc];
        while let Some(l) = work.pop() {
            if !seen.insert(l) {
                continue;
            }
            if seen.len() > 4096 {
                return Vec::new();
            }
            let mut hs = holders_at(t.mid_index(l), loan);
            if hs.is_empty() {
                hs = holders_at(t.start_index(l), loan);
            }
            if !hs.is_empty() {
                for h in hs {
                    if !out.contains(&h) {
                        out.push(h);
                    }
                }
                continue;
            }
            if l.statement_index > 0 {
                work.push(Location { block: l.block, statement_index: l.statement_index - 1 });
            } else {
                for p in &preds_all[l.block] {
                    let pdata = &body.basic_blocks[*p];
                    let imaginary = matches!(&pdata.terminator().kind,
                        TerminatorKind::FalseEdge { imaginary_target, real_target } if *imaginary_target == l.block && *real_target != l.block);
                    if !pdata.is_cleanup && !imaginary {
                        work.push(Location { block: *p, statement_index: pdata.statements.len() });
                    }
                }
            }
        }
        out.sort();
        out
    };
    // Anyone whose type holds the loan at some point, with the first row.
    let mut holders_any: BTreeMap<BorrowIndex, Vec<(usize, PlaceId)>> = BTreeMap::new();
    for (pol, untracked) in [(pol.as_deref(), false), (spol.as_ref(), true)] {
        let (Some(pol), Some(t)) = (pol, table) else { continue };
        #[expect(clippy::disallowed_methods, reason = "sorted below")]
        let mut pts: Vec<(&Point, &BTreeMap<Origin, BTreeSet<BorrowIndex>>)> = pol.origin_contains_loan_at.iter().collect();
        pts.sort_by_key(|(p, _)| **p);
        for (p, m) in pts {
            let row = cx.row_of(t.to_location(*p));
            for (local, os) in &origins_of {
                for o in os {
                    for l in m.get(o).into_iter().flatten() {
                        // (The tracked run's placeholder loans share ids with
                        // the untracked ones.)
                        if (l.index() >= base) != untracked {
                            continue;
                        }
                        let v = holders_any.entry(*l).or_default();
                        let n = PlaceId::local(*local);
                        match v.iter_mut().find(|(_, x)| x == &n) {
                            Some(e) => e.0 = e.0.min(row),
                            None => v.push((row, n.clone())),
                        }
                    }
                }
            }
        }
    }
    for v in holders_any.values_mut() {
        v.sort();
    }

    let _ = (out_for, holders_at, last_holders);
    let nll_rows = crate::facts::nll_uses::NllRows::new(body, env.bwf, &cx.names.locals, &|l| cx.row_of(l));
    PoloniusData {
        nll_rows,
        for_loops,
        origins_of,
        all_origins,
        base,
        untracked,
        pol,
        spol,
        call_relationships,
        holders_any,
    }
}

/// txfix8 item 1: a compiler's shared reborrow `&*r` of all a shared
/// reference `r` points to, made only to pass `r` to a call whose declared
/// parameter isn't a reference (`Box::new(rx)`: `fn new(x: T)`; `v.push(r)`:
/// `value: T`). The call takes the reference itself, by value: a copy of
/// `r`, as `&T` is `Copy`. It borrows nothing of its own (borrowck tracks no
/// loan for it), and the loan the copy carries stays r's, kept for as long
/// as the copy is (the Box, the Vec). `LoanInfo::by_value_argument`: the
/// loan stays in the facts (r's use there is the copy), but no lane of r's
/// pictures it and nothing says the call borrowed, or stopped borrowing,
/// the value r points to.
/// (A parameter declared as a reference, `fn len(&self)`, `fn f(x: &i32)`,
/// is the callee's borrow: kept.)
pub(super) fn reference_passed_by_value<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, assigned: Place<'tcx>, place: Place<'tcx>,
    kind: BorrowKind) -> bool {
    if !matches!(kind, BorrowKind::Shared) || place.projection.as_slice() != [ProjectionElem::Deref] { return false; }
    if !matches!(body.local_decls[place.local].ty.kind(), TyKind::Ref(_, _, rustc_middle::mir::Mutability::Not)) { return false; }
    let Some(temp) = assigned.as_local().filter(|&l| body.local_kind(l) == rustc_middle::mir::LocalKind::Temp && !body.local_decls[l].is_user_variable()) else { return false };
    body.basic_blocks.iter().any(|data| {
        let TerminatorKind::Call { func, args, .. } = &data.terminator().kind else { return false };
        let Some(index) = args.iter().position(|a| matches!(a.node, Operand::Move(p) if p == Place::from(temp))) else { return false };
        let Some((def, _)) = func.const_fn_def() else { return false };
        if crate::facts::call_relationships::kind(tcx, Some(def)).is_callable() { return false; }
        let sig = tcx.fn_sig(def).instantiate_identity().skip_norm_wip();
        sig.skip_binder().inputs().get(index).is_some_and(|ty| !ty.is_ref())
    })
}
