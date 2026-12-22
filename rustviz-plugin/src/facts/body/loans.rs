//! Stage 3 of `body_facts`: tracked loans, untracked loans, two-phase activations,
//! CFG-edge borrow ends, and execution ordering.

use super::*;
use super::polonius::PoloniusData;
use super::setup::{BodyEnv, CallAndLenderFlags, ColumnsData, FlowCursors};

/// Collected loans, reference slots, borrow/end events, and activation/end metadata.
pub(super) struct LoansData<'a, 'tcx> {
    pub(super) inline_holder_ends: Vec<(usize, Ev)>,
    pub(super) never_return_drops: BTreeSet<(Location, Local)>,
    pub(super) loans: Vec<LoanInfo>,
    pub(super) closure_captures: BTreeMap<PlaceId, usize>,
    pub(super) closure_capture_list: BTreeMap<PlaceId, Vec<(String, &'static str)>>,
    pub(super) binding_loans: BTreeMap<Local, BTreeMap<Location, Vec<usize>>>,
    pub(super) reference_slots: Vec<(Place<'tcx>, &'a String, ReferenceType)>,
    pub(super) reference_fields: Vec<(Local, &'a String, Vec<Origin>)>,
    pub(super) evs: BTreeMap<usize, Vec<Ev>>,
    pub(super) checked_ends: BTreeSet<(Location, Location, usize)>,
    pub(super) activation: BTreeMap<usize, Location>,
    pub(super) reserved_places: BTreeMap<usize, Place<'tcx>>,
    pub(super) temp_holders: BTreeMap<Local, Vec<String>>,
    pub(super) reborrows: BTreeMap<usize, Vec<(usize, PlaceId)>>,
    pub(super) unused: Vec<usize>,
    pub(super) terminal_ends: BTreeSet<(Location, usize)>,
    pub(super) ended_edges: BTreeSet<(Location, Location, usize)>,
    pub(super) outlives_body: BTreeSet<BorrowIndex>,
    pub(super) exec_order: crate::facts::draw_model::exec::ExecOrder,
}

impl<'a, 'tcx> LoansData<'a, 'tcx> {
    /// Primary user variable holding `l` (`h` for `h.r`), used to name a column's segment.
    pub(super) fn primary_holder(env: &BodyEnv<'_, '_, 'tcx>, pol_data: &PoloniusData<'tcx>, l: &LoanInfo) -> Option<PlaceId> {
        let holders_any = &pol_data.holders_any;
        let holder_label = |place: &PlaceId| env.holder_label(place);
    let shown_whole = |p: &&PlaceId| p.projection.iter()
        .take_while(|step| !matches!(step, EndProjection::Downcast(_)))
        .all(|step| !matches!(step, EndProjection::Field(_)));
    // The set's order is compiler identity, not presentation order. Among
    // proven holders, retain the earliest displayed group and order that
    // group's wording alphabetically, as the former list did. Names never
    // decide whether two holders are the same place.
    let later = holders_any.get(&BorrowIndex::from_usize(l.loan)).into_iter().flatten()
        .filter(|(_, p)| l.holders.contains(p) && shown_whole(&p))
        .min_by_key(|(row, p)| (*row, holder_label(p)));
    l.initial_holder.as_ref().filter(shown_whole)
        .or_else(|| later.map(|(_, p)| p)).or(l.initial_holder.as_ref()).or(l.holders.first()).cloned()

    }

    /// Human-readable holder label for `l`.
    pub(super) fn loan_holder(env: &BodyEnv<'_, '_, 'tcx>, pol_data: &PoloniusData<'tcx>, l: &LoanInfo) -> String {
        let tcx = env.tcx;
        let body = env.body;
        let cx = env.cx;
        let primary_holder = |l: &LoanInfo| Self::primary_holder(env, pol_data, l);
        let holder_label = |place: &PlaceId| env.holder_label(place);
    if let Some(h) = primary_holder(l).as_ref().and_then(|p| {
        if p.projection.iter().any(|step| matches!(step, EndProjection::Downcast(_))) {
            crate::facts::draw_model::mir_place(tcx, body, p).and_then(|p| cx.names.words(tcx, body, p))
        } else { holder_label(p) }
    }) {
        h
    } else if let Some(c) = &l.to_call {
        format!("{}()", c)
    } else {
        "<temp>".into()
    }

    }
}

/// Stage 3a: collects closure capture summaries, reference slot inventories, and every
/// tracked borrowck loan (lender, kind, holders, reborrows, activations, and `Fact::Borrow` events).
#[allow(clippy::too_many_arguments)]
pub(super) fn collect_tracked_loans<'a, 'tcx>(
    env: &BodyEnv<'_, '_, 'tcx>,
    flags: &CallAndLenderFlags,
    cols: &'a ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    cursors: &mut FlowCursors<'_, '_, 'tcx>,
) -> LoansData<'a, 'tcx> {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let def_id = env.def_id;
    let typing_env = env.typing_env;
    let cx = env.cx;
    let bindings = env.bindings;
    let runs = env.runs;
    let columns = &cols.columns;
    let synth = &cols.synth;
    let private_scope_fields = &cols.private_scope_fields;
    let holders_any = &pol_data.holders_any;
    let origins_of = &pol_data.origins_of;
    let pol = &pol_data.pol;
    let outlives_call_loans = &flags.outlives_call_loans;
    let lender_reassigned_while_live = &flags.lender_reassigned_while_live;
    let table = bwf.location_table.as_ref();
    let rt_body = env.rt_body;
    let rt_md = env.rt_md;
    let rt = &mut cursors.rt;
    let storage = &mut cursors.storage;
    let ty_info = |ty: Ty<'tcx>| env.ty_info(ty);
    let executes_at = |block| env.executes_at(block);
    let runtime_locations = |loc: Location| env.runtime_locations(loc);
    let issuance_path = |at: Location| env.issuance_path(&flags.exclusive_edges, at);
    let holders_at = |p: Point, loan: BorrowIndex| pol_data.holders_at(p, loan);
    let _ = (origins_of, pol, private_scope_fields, rt, rt_body, rt_md, ty_info, executes_at, runtime_locations);
    // ---- loans ------------------------------------------------------------------
    let inline_holder_ends = Vec::new();
    let never_return_drops: BTreeSet<(Location, Local)> = BTreeSet::new();
    let holder_label = |place: &PlaceId| crate::facts::draw_model::mir_place(tcx, body, place).and_then(|p| cx.name(p));
    let mut loans: Vec<LoanInfo> = Vec::new();
    // Classify each capture field as we would the captured value. Following
    // moves between bindings would count a restored closure more than once.
    let owner = tcx.local_def_id_to_hir_id(def_id.expect_local()).owner;
    let closure_captures = body.local_decls.iter_enumerated().filter_map(|(local, decl)| {
        let TyKind::Closure(_, args) = decl.ty.kind() else { return None };
        // (txfix18 C079: a resource the type provably owns, as a column's
        // noun: an unconstrained `T` captured by `move || value` may be a
        // `u32`, which needs no drop.)
        // Use the same region-erased query for Copy and resource
        // ownership. A captured Vec<&str> can still contain MIR regions.
        let count = args.as_closure().upvar_tys().iter()
            .filter(|ty| {
                if ty.is_ref() { return false }
                let value = crate::facts::semantics::ValueType::of(tcx, typing_env, *ty);
                !value.copy && value.resource && !crate::expr_visitor_utils::ty_is_plain(tcx, *ty, owner)
            }).count();
        Some((PlaceId::local(local), count))
    }).collect();
    let closure_capture_list = body.local_decls.iter_enumerated().filter_map(|(local, decl)| {
        let TyKind::Closure(id, _) = decl.ty.kind() else { return None };
        let list: Vec<(String, &'static str)> = tcx.closure_captures(id.as_local()?).iter().map(|c| {
            use rustc_middle::ty::{BorrowKind, UpvarCapture};
            let place = if c.place.projections.is_empty() {
                bindings.binding_name(&tcx, c.get_root_variable())
            } else { c.to_string(tcx) };
            (place, match c.info.capture_kind {
                UpvarCapture::ByValue | UpvarCapture::ByUse => "by value",
                UpvarCapture::ByRef(BorrowKind::Immutable) => "by shared reference",
                UpvarCapture::ByRef(BorrowKind::Mutable) => "by mutable reference",
                UpvarCapture::ByRef(BorrowKind::UniqueImmutable) => "by unique borrow",
            })
        }).collect();
        (!list.is_empty()).then(|| (PlaceId::local(local), list))
    }).collect();
    let binding_loans = BTreeMap::new();
    let reference_slots: Vec<_> = columns.iter().chain(synth).filter_map(|(_, slot, name)| {
        let TyKind::Ref(_, referent, mutability) = *slot.ty(body, tcx).ty.kind() else { return None };
        Some((*slot, name, ReferenceType {
            mutable: mutability.is_mut(),
            referent_needs_drop: referent.needs_drop(tcx, typing_env),
        }))
    }).collect();
    let reference_fields: Vec<_> = reference_slots.iter().filter(|(place, _, _)| !place.projection.is_empty())
        .map(|&(place, name, _)| (place.local, name, regions_of(decl_place_ty(tcx, body, place)))).collect();
    let mut evs: BTreeMap<usize, Vec<Ev>> = BTreeMap::new();
    let push = |evs: &mut BTreeMap<usize, Vec<Ev>>, (row, ev): (usize, Ev)| evs.entry(row).or_default().push(ev);
    // Where each two-phase loan is activated.
    let mut activation: BTreeMap<usize, Location> = BTreeMap::new();
    // Each two-phase loan's borrowed place (`reserved_uses`).
    let mut reserved_places: BTreeMap<usize, Place<'tcx>> = BTreeMap::new();
    // Loans of temporaries, for `TempInfo::held_by`.
    let mut temp_holders: BTreeMap<Local, Vec<String>> = BTreeMap::new();
    // A live reborrow can keep its parent loan alive after the parent's
    // last direct use. Match loan identities at the reborrow point.
    let mut reborrows = BTreeMap::<usize, Vec<(usize, PlaceId)>>::new();
    for (idx, (loc, bd)) in bwf.borrow_set.location_map().iter().enumerate() {
        let bi = BorrowIndex::from_usize(idx);
        let (kind, two_phase) = match bd.kind() {
            BorrowKind::Fake(_) => continue,
            BorrowKind::Shared => (FactBorrowKind::Shared, false),
            BorrowKind::Mut { kind: MutBorrowKind::TwoPhaseBorrow } => (FactBorrowKind::Mut, true),
            // MIR also uses ClosureCapture for mutable captures through
            // a dereference. Use the capture field fed by this very loan.
            BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture } => {
                // A capture through *r alone still uniquely borrows
                // the reference binding. A subfield has its own place.
                let mutable = matches!(bd.borrowed_place().projection.last(), Some(ProjectionElem::Field(..)))
                    && pol_data.call_relationships.captures.iter().any(|c|
                        c.issue == Some(*loc) && c.transfer == crate::facts::call_relationships::CaptureTransfer::Mutable);
                (if mutable { FactBorrowKind::Mut } else { FactBorrowKind::Unique }, false)
            },
            BorrowKind::Mut { .. } => (FactBorrowKind::Mut, false),
        };
        let two_phase = two_phase && !matches!(bd.activation_location(), TwoPhaseActivation::NotTwoPhase);
        let raw_bp = bd.borrowed_place();
        // A borrow inside a match guard through the guard's RefForGuard binding
        // (`_8 = &_7; _11 = &(*(*_8))` for `Some(ref x6) if x6.len() > 1`):
        // `*_8` is `_7` (`x6`), so `*(*_8)` borrows `*_7` (`*x6`), not `x6`.
        let bp = if raw_bp.projection.first() == Some(&ProjectionElem::Deref)
            && body.local_decls[raw_bp.local].is_ref_for_guard()
            && raw_bp.projection.len() > 1
        {
            bwf.borrow_set.location_map().values()
                .find(|b| b.assigned_place().as_local() == Some(raw_bp.local))
                .map(|b| b.borrowed_place().project_deeper(&raw_bp.projection[1..], tcx))
                .unwrap_or(raw_bp)
        } else {
            raw_bp
        };
        let (mut direct, direct_elem, direct_place, _, mut direct_dest, direct_raw) = cx.destination_part(bd.assigned_place(), *loc, 0, None, true);
        let written_in = cx.macro_at(*loc);
        let in_macro = macro_taking(body, written_in.clone(), &direct_dest);
        let in_macro_arg = in_macro.is_none() && written_in.is_some();
        if direct_elem && direct == "<temp>" {
            direct = "<temporary Vec>".into();
        }
        if direct.starts_with('<') {
            if let Some(m) = &in_macro {
                direct = format!("{}()", m);
                direct_dest = FactDest::Macro(*loc);
            }
        }
        let initial_holder = direct_place.map(|p| PlaceId::new(tcx, p));
        let mut holders: BTreeSet<PlaceId> = initial_holder.iter().cloned().collect();
        if let Some(t) = table {
            let next = loc.successor_within_block();
            let p = if next.statement_index <= body.basic_blocks[loc.block].statements.len() { t.start_index(next) } else { t.mid_index(*loc) };
            // (bk1 W4: a variable whose storage isn't live after the issue
            // doesn't exist there, so it can't hold the loan as it is taken:
            // `match &opt { Some(s) => … }` binds `s` in its arm, after the
            // match's own temporary borrowed `opt`. It joins the holders
            // where its own store gives it the reference.)
            // (The single renderer's facts only: the default output is 2.x's.)
            // (vfix14b NC15: the issuing statement writes the new reference
            // only into its assigned place. Another place whose origin holds
            // this loan index there holds it from an earlier execution of
            // the same borrow, a previous pass of a loop: `keys.push(key)`
            // of `for line in &lines { … line.split_once('=') … }` keeps
            // last pass's `*line` loan in `keys` while this pass's
            // `line.split_once` borrows `*line` again. It is not who takes
            // this borrow; it joins the holders where its own store gives
            // it the reference.)
            let assigned_local = bd.assigned_place().local;
            storage.seek_after_primary_effect(*loc);
            for h in holders_at(p, bi) {
                if storage.get().contains(h.local) && h.local == assigned_local { holders.insert(h); }
            }
        }
        // Who holds it as it is taken (the Borrow event's holder); later
        // holders (`let s = r;`) join `holders` below.
        let issued_holders = holders.clone();
        let at_issue = if holders.is_empty() { direct.clone() } else { initial_holder.iter().map(|_| direct.trim_start_matches("closure ").to_owned()).chain(holders.iter().filter(|p| Some(*p) != initial_holder.as_ref()).filter_map(&holder_label)).collect::<Vec<_>>().join("|") };
        if let TwoPhaseActivation::ActivatedAt(a) = bd.activation_location() {
            activation.insert(idx, a);
            reserved_places.insert(idx, bp);
        }
        // (#2025: a deref coercion's lender is the place the student wrote,
        // `next` in `cur = next`, never MIR's `**next`.)
        let written = crate::facts::place_wording::coerced_from(tcx, body, bp)
            .filter(|_| cx.borrow_spelling.is_deref_coercion(body, *loc)).unwrap_or(bp);
        let lender_name = cx.name(written).or_else(|| cx.name(bp));
        if let Some(hs) = holders_any.get(&bi) {
            for (_, h) in hs {
                if *h != PlaceId::new(tcx, written) {
                    holders.insert(h.clone());
                }
            }
        }
        let mut source = LoanSource::Borrow;
        let lender = match lender_name {
            Some(l) => l,
            None => {
                // A loan of a MIR temporary (`&mut *_14` for `next()`, or a
                // lifetime-extended `&String::new()`): not a column.
                // (`&make_pair().0` borrows a field of the temporary.)
                temp_holders.entry(bp.local).or_default().extend(holders.iter().filter_map(&holder_label));
                // Listed when a variable keeps it (`let t = &String::from("x");`),
                // named by the temporary's code.
                let kept = cx.destination_part(bd.assigned_place(), *loc, 0, None, true).2.is_some_and(|p| cx.is_user(p)) || !holders.is_empty();
                let decl = &body.local_decls[bp.local];
                if !kept || decl.is_user_variable() || bp.local == RETURN_PLACE || bp.projection.first() == Some(&ProjectionElem::Deref) {
                    continue;
                }
                let sm = tcx.sess.source_map();
                let text = sm.span_to_snippet(decl.source_info.span.source_callsite()).unwrap_or_else(|_| "?".into());
                let text: String = text.chars().take(40).collect();
                source = LoanSource::Temporary;
                // `(make_pair()).0`; a downcast wraps the temporary's code
                // itself: `(make_res() as Ok).0`.
                let n = cx.names.name_in_temp(body, bp, text.clone());
                match n.strip_prefix(text.as_str()) {
                    Some(rest) => format!("({}){}", text, rest),
                    None => n,
                }
            }
        };
        let to_call = direct.strip_suffix("()").filter(|_| holders.is_empty()).map(str::to_owned);
        let holder = at_issue;
        let mut part_of = BTreeSet::new();
        let cols: BTreeSet<PlaceId> = columns
            .iter()
            .chain(synth.iter())
            .filter(|(_, cp, _)| places_conflict(tcx, body, bp, *cp, PlaceConflictBias::Overlap))
            .map(|(_, cp, _)| {
                if borrows_part_of(bp, *cp) {
                    part_of.insert(PlaceId::new(tcx, *cp));
                }
                PlaceId::new(tcx, *cp)
            })
            .collect();
        if let (Some(through), Some(t), Some(pol)) = (cx.names.through(tcx, body, bp), table, &pol) {
            if cx.names.locals.get(&bp.local) == Some(&through) {
                if let Some(at) = pol.origin_contains_loan_at.get(&t.start_index(*loc)) {
                    let parents: BTreeSet<_> = origins_of.get(&bp.local).into_iter().flatten()
                        .filter_map(|origin| at.get(origin)).flatten().collect();
                    for parent in parents {
                        reborrows.entry(parent.index()).or_default().push((idx, PlaceId::local(bp.local)));
                    }
                }
            }
        }
        let whole = columns.iter().chain(synth).filter(|(_, cp, _)| {
            cp.local == bp.local && (cp.projection.starts_with(bp.projection)
                || (bp.projection.starts_with(cp.projection)
                    && bp.projection[cp.projection.len()..].iter().all(|p| *p == ProjectionElem::Deref)
                    && cx.names.through(tcx, body, bp).is_none()))
        }).map(|(_, p, _)| PlaceId::new(tcx, *p)).collect();
        let to_raw_ptr = direct_raw && matches!(direct_dest, FactDest::Call(_));
        if runs.contains(&loc.block) {
            let mut event = cx.place_ev(*loc, bp, Fact::Borrow { loan: idx, lender: lender.clone(), kind, holder });
            event.1.loan_holders = issued_holders;
            event.1.dest = Some(direct_dest);
            push(&mut evs, event);
        }
        let assigned = bd.assigned_place();
        let coerced = body[loc.block].statements.get(loc.statement_index + 1).is_some_and(|st| {
            matches!(&st.kind, StatementKind::Assign(pair) if matches!(pair.1,
                Rvalue::Ref(_, _, p) if p.local == assigned.local
                    && assigned.projection.is_empty() && !body.local_decls[assigned.local].is_user_variable()
                    && p.projection.as_slice() == [ProjectionElem::Deref, ProjectionElem::Deref]))
        });
        let reference_phrase = cx.names.phrase(tcx, body, written);
        let path = issuance_path(*loc);
        let option_tests = path.iter().filter_map(|edge| {
            let block = &body[edge.switch.block];
            let TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else { return None };
            let StatementKind::Assign(tag) = &block.statements.last()?.kind else { return None };
            if discr.place()? != tag.0 { return None; }
            let Rvalue::Discriminant(place) = tag.1 else { return None };
            let [ProjectionElem::Field(field, ty)] = place.projection.as_slice() else { return None };
            let TyKind::Adt(adt, _) = ty.kind() else { return None };
            if place.local != bp.local || !matches!(body.local_decls[bp.local].ty.kind(), TyKind::Tuple(_))
                || Some(adt.did()) != tcx.lang_items().option_type() { return None; }
            let mut selected = adt.variants().iter_enumerated()
                .filter(|(v, _)| targets.target_for_value(adt.discriminant_for_variant(tcx, *v).val) == edge.successor);
            let (_, v) = selected.next()?;
            selected.next().is_none().then_some((field.index(), Some(v.def_id) == tcx.lang_items().option_some_variant()))
        }).collect();
        loans.push(LoanInfo {
            trace: Default::default(),
            place_words: BTreeMap::new(),
            place_phrases: BTreeMap::new(),
            borrowed_type: Some(crate::facts::semantics::ValueType::of(tcx, body.typing_env(tcx), bp.ty(body, tcx).ty)),
            borrow_target: Some(crate::facts::semantics::BorrowTarget::of(tcx, body, bp)),
            issue: Some(*loc),
            issued_on: cx.rows.edge_at(*loc),
            issuance_path: path, option_tests,
            lender_local: Some(bp.local),
            lender_place: Some(PlaceId::new(tcx, written)),
            reference_label: reference_phrase.as_ref().map(crate::facts::place_wording::PlacePhrase::to_plain),
            reference_phrase,
            deref_coercion: written != bp,
            by_value_argument: false,
            reference_drop_holders: BTreeSet::new(),
            inherited_holders: BTreeSet::new(),
            region_holder: None,
            private_fields: private_scope_fields.iter().filter(|(_, field, _)| place_under(*field, bp))
                .map(|(_, p, _)| PlaceId::new(tcx, *p)).collect(),
            part_behind_reference: crate::facts::semantics::part_behind_reference(body, bp),
            reference_targets: reference_slots.iter().filter_map(|(slot, _, _)| {
                let target = if place_under(*slot, bp) {
                    if !place_under(bp, *slot) { ReferenceTarget::Ancestor }
                    else if coerced { ReferenceTarget::Coerced }
                    else { ReferenceTarget::Binding }
                } else if place_under(bp, *slot) {
                    match &bp.projection[slot.projection.len()..] {
                        [ProjectionElem::Deref] => ReferenceTarget::Referent,
                        [ProjectionElem::Deref, rest @ ..] if rest.iter().all(|p| *p == ProjectionElem::Deref)
                            && kind.is_exclusive() => ReferenceTarget::NestedReferent,
                        [ProjectionElem::Deref, ProjectionElem::Downcast(_, variant), ProjectionElem::Field(..)]
                            if slot.ty(body, tcx).ty.builtin_deref(true).and_then(|ty| ty.ty_adt_def())
                                .is_some_and(|adt| adt.variant(*variant).fields.len() == 1) =>
                            ReferenceTarget::VariantPayload,
                        [ProjectionElem::Deref, ..] => ReferenceTarget::Part,
                        _ => return None,
                    }
                } else {
                    return None;
                };
                Some((PlaceId::new(tcx, *slot), target))
            }).collect(),
            loan: idx,
            line: cx.row_of(*loc),
            col: cx.rows.col.get(loc).copied().unwrap_or(0),
            lender,
            box_payload: bp.iter_projections().last().is_some_and(|(base, step)|
                step == ProjectionElem::Deref && base.ty(body, tcx).ty.is_box()),
            projected: cx.names.projected(tcx, body, bp),
            payload: cx.names.payload(tcx, body, bp),
            temp_borrow: bp.as_local().filter(|_| source == LoanSource::Temporary)
                .and_then(|_| bd.assigned_place().as_local()).map(|l| (l, ty_info(bp.ty(body, tcx).ty).1)),
            temp_fields: (source == LoanSource::Temporary && bp.projection.iter().all(|p| matches!(p, ProjectionElem::Field(..))))
                .then(|| cx.names.name_in_temp(body, bp, String::new())),
            columns: cols,
            whole,
            direct_holder: cx.name(bd.assigned_place()).map(|_| PlaceId::new(tcx, bd.assigned_place())),
            runs: runs.contains(&loc.block),
            part_of,
            kind,
            two_phase,
            reserved_uses: None,
            reserved_repoint: None,
            activation: None,
            through_raw: through_raw_pointer(tcx, body, bp),
            to_raw_ptr,
            through: cx.names.through(tcx, body, bp),
            holders,
            initial_holder,
            to_call,
            in_macro,
            in_macro_arg,
            end_lines: Vec::new(),
            source,
            made_through: Vec::new(),
            direct_locals: BTreeSet::new(),
            direct_holders: BTreeSet::new(),
            direct_holder_focus: None,
            holder_stores: Vec::new(),
            via_call: BTreeSet::new(),
            implicit: !cx.borrow_spelling.is_written(tcx, body, *loc),
            outlives_call: outlives_call_loans.contains(&idx),
            lender_reassigned_while_live: lender_reassigned_while_live.contains(&idx),
            guard: crate::facts::draw_model::guard_binding_loan(tcx, body, *loc, assigned),
            guard_unread: crate::facts::draw_model::guard_binding_unread(body, assigned),
        });
    }

    let _ = (holder_label, push, storage);
    LoansData {
        inline_holder_ends,
        never_return_drops,
        loans,
        closure_captures,
        closure_capture_list,
        binding_loans,
        reference_slots,
        reference_fields,
        evs,
        checked_ends: BTreeSet::new(),
        activation,
        reserved_places,
        temp_holders,
        reborrows,
        unused: Vec::new(),
        terminal_ends: BTreeSet::new(),
        ended_edges: BTreeSet::new(),
        outlives_body: BTreeSet::new(),
        exec_order: crate::facts::draw_model::exec::ExecOrder::build_from_body(body),
    }
}

/// Stage 3b: appends untracked loans (reference parameters, constant references, and
/// shared reborrows) into `loans_data` and attaches two-phase activation locations.
pub(super) fn collect_untracked_loans<'tcx>(
    env: &BodyEnv<'_, '_, 'tcx>,
    flags: &CallAndLenderFlags,
    cols: &ColumnsData<'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let columns = &cols.columns;
    let synth = &cols.synth;
    let table = bwf.location_table.as_ref();
    let base = pol_data.base;
    let untracked = &pol_data.untracked;
    let holders_any = &pol_data.holders_any;
    let holders_at = |p: Point, loan: BorrowIndex| pol_data.holders_at(p, loan);
    let holder_label = |place: &PlaceId| env.holder_label(place);
    let issuance_path = |at: Location| env.issuance_path(&flags.exclusive_edges, at);
    let LoansData { loans, evs, activation, reserved_places, .. } = loans_data;
    let _ = (columns, synth, holder_label);
    for (i, u) in untracked.iter().enumerate() {
        let id = base + i;
        let bi = BorrowIndex::from_usize(id);
        let (direct, (in_macro_arg, in_macro), direct_place, direct_dest, direct_raw) = match (u.param, u.at) {
            (Some(p), _) => (cx.names.locals[&p].clone(), (false, None), Some(Place::from(p)), FactDest::Place(PlaceId::local(p)), false),
            (None, Some(loc)) => {
                let (mut name, elem, place, _, fact_dest, raw_ptr) = cx.destination_part(u.assigned, loc, 0, None, false);
                if elem && name == "<temp>" { name = "<temporary Vec>".into(); }
                let written_in = cx.macro_at(loc);
                let in_macro = macro_taking(body, written_in.clone(), &fact_dest);
                (name, (in_macro.is_none() && written_in.is_some(), in_macro), place, fact_dest, raw_ptr)
            }
            (None, None) => continue,
        };
        let initial_holder = direct_place.map(|p| PlaceId::new(tcx, p));
        let mut holders: BTreeSet<PlaceId> = initial_holder.iter().cloned().collect();
        if let (Some(t), Some(loc)) = (table, u.at) {
            // (vfix14b NC15: only the assigned place receives the reference
            // as it is taken; see `collect_tracked_loans`.)
            for h in holders_at(t.mid_index(loc), bi) {
                if h.local == u.assigned.local { holders.insert(h); }
            }
        }
        let issued_holders = holders.clone();
        let at_issue = if holders.is_empty() { direct.clone() } else { initial_holder.iter().map(|_| direct.trim_start_matches("closure ").to_owned()).chain(holders.iter().filter(|p| Some(*p) != initial_holder.as_ref()).filter_map(&holder_label)).collect::<Vec<_>>().join("|") };
        if let Some(hs) = holders_any.get(&bi) {
            for (_, h) in hs {
                if u.place.is_none_or(|p| *h != PlaceId::new(tcx, p)) {
                    holders.insert(h.clone());
                }
            }
        }
        let to_call = direct.strip_suffix("()").filter(|_| holders.is_empty()).map(str::to_owned);
        let to_raw_ptr = direct_raw && matches!(direct_dest, FactDest::Call(_));
        if let (Some(loc), Some(_)) = (u.at, u.place) {
            if runs.contains(&loc.block) {
                let mut event = cx.ev(loc, Fact::Borrow { loan: id, lender: u.lender.clone(), kind: u.kind, holder: at_issue });
                event.1.place = u.place.map(|place| PlaceId::new(tcx, place));
                event.1.loan_holders = issued_holders;
                event.1.dest = Some(direct_dest);
                push(evs, event);
            }
        }
        let (line, col) = match (u.param, u.at) {
            (Some(p), _) => (cx.r.line_lo(body.local_decls[p].source_info.span), 0),
            (_, Some(loc)) => (cx.row_of(loc), cx.rows.col.get(&loc).copied().unwrap_or(0)),
            _ => (0, 0),
        };
        // (txfix8 item 1: `Box::new(rx)`'s implicit `&*rx`: a copy of rx.
        // The MIR borrow's own place, a variable's or parameter's `*rx`:
        // not one resolved through a temporary, the coercion of a written
        // `&*r` or `&r`, whose reference the student made.)
        let by_value_argument = match u.at.filter(|_| u.source == LoanSource::Untracked) {
            Some(loc) => match &body.basic_blocks[loc.block].statements.get(loc.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => match &a.1 {
                    Rvalue::Ref(_, bk, place) => (body.local_decls[place.local].is_user_variable() || body.local_kind(place.local) == rustc_middle::mir::LocalKind::Arg)
                        && super::polonius::reference_passed_by_value(tcx, body, u.assigned, *place, *bk)
                        && !cx.borrow_spelling.is_written(tcx, body, loc),
                    _ => false,
                },
                _ => false,
            },
            None => false,
        };
        let reference_phrase = u.place.and_then(|p| {
            let written = crate::facts::place_wording::coerced_from(tcx, body, p)
                .filter(|_| u.at.is_some_and(|at| cx.borrow_spelling.is_deref_coercion(body, at)))?;
            cx.names.phrase(tcx, body, written)
        });
        loans.push(LoanInfo {
            trace: Default::default(),
            place_words: BTreeMap::new(),
            place_phrases: BTreeMap::new(),
            borrowed_type: u.place.map(|p| crate::facts::semantics::ValueType::of(tcx, body.typing_env(tcx), p.ty(body, tcx).ty)),
            borrow_target: u.place.map(|p| crate::facts::semantics::BorrowTarget::of(tcx, body, p)),
            issue: u.at,
            issued_on: u.at.and_then(|at| cx.rows.edge_at(at)),
            issuance_path: u.at.map(issuance_path).unwrap_or_default(),
            option_tests: Default::default(),
            lender_local: u.place.map(|p| p.local).or(u.param),
            lender_place: u.place.map(|p| PlaceId::new(tcx, p)),
            reference_label: reference_phrase.as_ref().map(crate::facts::place_wording::PlacePhrase::to_plain),
            reference_phrase,
            deref_coercion: u.place.is_some_and(|p| crate::facts::place_wording::coerced_from(tcx, body, p).is_some()
                && u.at.is_some_and(|at| cx.borrow_spelling.is_deref_coercion(body, at))),
            by_value_argument,
            reference_drop_holders: BTreeSet::new(),
            inherited_holders: BTreeSet::new(),
            region_holder: None,
            reference_targets: BTreeMap::new(),
            part_behind_reference: u.place.and_then(|p| crate::facts::semantics::part_behind_reference(body, p)),
            private_fields: BTreeSet::new(),
            loan: id,
            line,
            col,
            lender: u.lender.clone(),
            box_payload: u.place.is_some_and(|p| p.iter_projections().last().is_some_and(|(base, step)|
                step == ProjectionElem::Deref && base.ty(body, tcx).ty.is_box())),
            temp_fields: None, temp_borrow: None,
            projected: u.place.and_then(|p| cx.names.projected(tcx, body, p)),
            payload: u.place.and_then(|p| cx.names.payload(tcx, body, p)),
            // (lfR, R4/R5: the reborrow lane. A shared reborrow of all a
            // reference binding points to, `&*r` (`r.iter()`, `break r`
            // into a `&T` parameter), is a loan of r's referent that can
            // outlive r's own last use: r's column is lent while it lives,
            // as `&mut *r` lends it, so its line reaches the loan's end and
            // the end has a mark there. Only a binding nothing reassigns:
            // a repointed r would picture the old referent as its own. One
            // that ends on its own row is cleared below, with the ends.)
            // (txfix8 item 1: not a copy of r passed by value: no lane.)
            columns: u.place.filter(|p| u.source == LoanSource::Untracked && u.kind == FactBorrowKind::Shared && !by_value_argument
                    && p.projection.as_slice() == [ProjectionElem::Deref]
                    && body.local_decls[p.local].mutability == rustc_middle::mir::Mutability::Not
                    && body.local_decls[p.local].ty.is_ref())
                .and_then(|p| columns.iter().find(|(_, cp, _)| cp.local == p.local && cp.projection.is_empty()))
                .map(|(_, p, _)| BTreeSet::from([PlaceId::new(tcx, *p)])).unwrap_or_default(),
            whole: BTreeSet::new(),
            direct_holder: None,
            runs: u.at.is_none_or(|loc| runs.contains(&loc.block)),
            part_of: BTreeSet::new(),
            kind: u.kind,
            two_phase: false,
            reserved_uses: None,
            reserved_repoint: None,
            activation: None,
            through_raw: u.place.is_some_and(|bp| through_raw_pointer(tcx, body, bp)),
            to_raw_ptr,
            through: u.place.and_then(|bp| cx.names.through(tcx, body, bp)),
            holders,
            initial_holder,
            to_call,
            in_macro,
            in_macro_arg,
            end_lines: Vec::new(),
            source: u.source,
            made_through: Vec::new(),
            direct_locals: BTreeSet::new(),
            direct_holders: BTreeSet::new(),
            direct_holder_focus: None,
            holder_stores: Vec::new(),
            via_call: BTreeSet::new(),
            implicit: u.place.is_some() && u.at.is_some_and(|loc| !cx.borrow_spelling.is_written(tcx, body, loc)),
            outlives_call: false,
            lender_reassigned_while_live: false,
            guard: None,
            guard_unread: false,
        });
    }
    // CR12: where a two-phase borrow's place is used while the borrow is
    // only reserved (after its issue, before its activation).
    reserved_uses(body, &activation, &reserved_places, loans);
    for l in loans.iter_mut() { l.activation = activation.get(&l.loan).copied(); }

    let _ = reserved_places;
}

/// Stage 3c: records `Fact::BorrowEnd` events on every CFG edge where a tracked or
/// untracked loan goes out of scope (plus unused parameter return ends) and annotates
/// loans with `reserved_uses` and `call_only`.
pub(super) fn collect_loan_ends_and_activations<'tcx>(
    env: &BodyEnv<'_, '_, 'tcx>,
    pol_data: &PoloniusData<'tcx>,
    loans_data: &mut LoansData<'_, 'tcx>,
    cursors: &mut FlowCursors<'_, '_, 'tcx>,
) {
    let tcx = env.tcx;
    let bwf = env.bwf;
    let body = env.body;
    let cx = env.cx;
    let runs = env.runs;
    let pfacts = bwf.input_facts.as_ref();
    let table = bwf.location_table.as_ref();
    let base = pol_data.base;
    let untracked = &pol_data.untracked;
    let spol = &pol_data.spol;
    let holders_any = &pol_data.holders_any;
    let inscope = &mut cursors.inscope;
    let holder_label = |place: &PlaceId| env.holder_label(place);
    let holders_at = |p: Point, loan: BorrowIndex| pol_data.holders_at(p, loan);
    let last_holders = |loc: Location, loan: BorrowIndex| pol_data.last_holders(env, loc, loan);
    let LoansData { loans, evs, .. } = loans_data;
    // Preserve all compiler boundaries before filtering to row
    // locations, displayable lenders, and normal paths. Compare
    // before and after each effect to entry on each successor.
    // A loan issued and killed between statements still has an end.
    if !bwf.borrow_set.location_map().is_empty() {
        for (block, data) in rustc_middle::mir::traversal::preorder(body) {
            for statement_index in 0..=data.statements.len() {
                let at = Location { block, statement_index };
                inscope.seek_before_primary_effect(at);
                let mut active: BTreeSet<_> = inscope.get().iter().collect();
                inscope.seek_after_primary_effect(at);
                active.extend(inscope.get().iter());
                if active.is_empty() { continue }
                let mut record = |to| {
                    inscope.seek_before_primary_effect(to);
                    for &loan in &active {
                        if !inscope.get().contains(loan) {
                            loans_data.checked_ends.insert((at, to, loan.index()));
                        }
                    }
                };
                if statement_index == data.statements.len() {
                    for bb in crate::facts::graph::borrow_edges(data.terminator()) {
                        record(bb.start_location());
                    }
                } else {
                    record(at.successor_within_block());
                }
            }
        }
    }
    // Keep the borrowck cursor and Polonius origin membership at MIR
    // points. In particular, do not restrict carriers to named locals.
    // Default last-use wording also needs the carrier trace. Keep the
    // evidence identical whether or not a claim sidecar was requested.
    if let (Some(t), Some(f)) = (table, pfacts) {
        let indices: BTreeMap<_, _> = loans.iter().enumerate().map(|(i, l)| (l.loan, i)).collect();
        for (i, (at, data)) in bwf.borrow_set.location_map().iter().enumerate() {
            let place = data.borrowed_place();
            let Some(&index) = indices.get(&i) else { continue };
            let trace = &mut loans[index].trace;
            trace.place = Some(PlaceId::new(tcx, place));
            trace.parents = pol_data.held_by_place(env, place, t.start_index(*at));
        }
        for (bb, block) in body.basic_blocks.iter_enumerated() {
            for statement_index in 0..=block.statements.len() {
                let at = Location { block: bb, statement_index };
                inscope.seek_before_primary_effect(at);
                for k in inscope.get().iter() {
                    if let Some(&i) = indices.get(&k.index()) { loans[i].trace.live.insert(at); }
                }
            }
        }
        for &(h, p) in &f.var_used_at {
            let at = t.to_location(p);
            for k in pol_data.held_by(h, t.start_index(at)) {
                if let Some(&i) = indices.get(&k) {
                    let l = &mut loans[i];
                    if l.trace.live.contains(&at) {
                        l.trace.uses.entry(at).or_default().insert(h);
                    }
                }
            }
        }
    }
    // The variable holding the loan (`h` for `h.r`): the one a column's
    // segment names. `LoanInfo::holders` keeps the field.
    let primary_holder = |l: &LoanInfo| {
        let shown_whole = |p: &&PlaceId| p.projection.iter()
            .take_while(|step| !matches!(step, EndProjection::Downcast(_)))
            .all(|step| !matches!(step, EndProjection::Field(_)));
        // The set's order is compiler identity, not presentation order. Among
        // proven holders, retain the earliest displayed group and order that
        // group's wording alphabetically, as the former list did. Names never
        // decide whether two holders are the same place.
        let later = holders_any.get(&BorrowIndex::from_usize(l.loan)).into_iter().flatten()
            .filter(|(_, p)| l.holders.contains(p) && shown_whole(&p))
            .min_by_key(|(row, p)| (*row, holder_label(p)));
        l.initial_holder.as_ref().filter(shown_whole)
            .or_else(|| later.map(|(_, p)| p)).or(l.initial_holder.as_ref()).or(l.holders.first()).cloned()
    };
    let loan_holder = |l: &LoanInfo| -> String {
        if let Some(h) = primary_holder(l).as_ref().and_then(|p| {
            if p.projection.iter().any(|step| matches!(step, EndProjection::Downcast(_))) {
                crate::facts::draw_model::mir_place(tcx, body, p).and_then(|p| cx.names.words(tcx, body, p))
            } else { holder_label(p) }
        }) {
            h
        } else if let Some(c) = &l.to_call {
            format!("{}()", c)
        } else {
            "<temp>".into()
        }
    };

    // The untracked loans in use at a point: in some origin there (Polonius
    // keeps a loan in an origin only while the origin is live).
    // A reference parameter the body never uses: its caller's loan is given
    // back when the function returns (an end on each `return`, below).
    let unused: Vec<usize> = untracked
        .iter()
        .enumerate()
        .filter(|(_, u)| u.param.is_some_and(|p| pfacts.is_some_and(|f| !f.var_used_at.iter().any(|(v, _)| *v == p))))
        .map(|(i, _)| base + i)
        .collect();
    let untracked_at = |p: Point| -> BTreeSet<BorrowIndex> {
        let mut out: BTreeSet<BorrowIndex> = unused.iter().map(|l| BorrowIndex::from_usize(*l)).collect();
        if let Some(m) = spol.as_ref().and_then(|o| o.origin_contains_loan_at.get(&p)) {
            for ls in m.values() {
                out.extend(ls.iter().copied().filter(|l| l.index() >= base));
            }
        }
        out
    };
    // (bk1 W5: an untracked loan whose region rustc's borrow checker must
    // make outlive the body, because the loan flows (by its location-free
    // constraints, as NLL counts them) into the return value or a universal
    // region, is in scope at every point after it is taken: `largest =
    // &list[0]` of a `largest` that is returned stays borrowed even where
    // `largest` is overwritten on one path (E0506 in the `&mut` variant).
    // The location-sensitive run above would end it there, as Polonius
    // would; rustc doesn't.)
    // (The single renderer's facts only: the default output is 2.x's.)
    let outlives_body: BTreeSet<BorrowIndex> = pfacts.map(|f| {
        let mut succ: BTreeMap<Origin, BTreeSet<Origin>> = BTreeMap::new();
        for (a, b, _) in &f.subset_base { succ.entry(*a).or_default().insert(*b); }
        let targets: BTreeSet<Origin> = f.universal_region.iter().copied()
            .chain(regions_of(body.local_decls[RETURN_PLACE].ty)).collect();
        // (A constant's loan, `static`, restricts nothing: its holder's last
        // use is still stated where the location-sensitive run ends it.)
        untracked.iter().enumerate().filter(|(_, u)| u.param.is_none() && u.source == LoanSource::Untracked).filter(|(_, u)| {
            let mut seen = BTreeSet::new();
            let mut work: Vec<Origin> = u.issue.iter().map(|(o, _)| *o).collect();
            while let Some(o) = work.pop() {
                if targets.contains(&o) { return true; }
                if !seen.insert(o) { continue; }
                work.extend(succ.get(&o).into_iter().flatten().copied());
            }
            false
        }).map(|(i, _)| BorrowIndex::from_usize(base + i)).collect()
    }).unwrap_or_default();
    // (txfix13 item 3: `lender_reassigned_while_live` for an untracked
    // reborrow, `p = &*q` of a shared q, which borrowck's in-scope set
    // doesn't hold: its base local is given a whole new value, `q = t`,
    // where the loan is in some origin (Polonius's liveness), as the
    // tracked loans' flag says for borrowck's in-scope loans.)
    if let Some(t) = table {
        for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(bb, _)| runs.contains(bb)) {
            let stores = data.statements.iter().enumerate().filter_map(|(i, st)| match &st.kind {
                StatementKind::Assign(a) => Some((i, a.0)),
                _ => None,
            }).chain(match &data.terminator().kind {
                TerminatorKind::Call { destination, .. } => Some((data.statements.len(), *destination)),
                _ => None,
            });
            for (i, dest) in stores {
                let Some(local) = dest.as_local() else { continue };
                let at = Location { block: bb, statement_index: i };
                for b in untracked_at(t.start_index(at)) {
                    let Some(u) = untracked.get(b.index() - base) else { continue };
                    if u.place.is_some_and(|p| p.local == local && p.is_indirect()) {
                        if let Some(l) = loans.iter_mut().find(|l| l.loan == b.index()) { l.lender_reassigned_while_live = true; }
                    }
                }
            }
        }
    }
    let mut terminal_ends = BTreeSet::new();
    // The CFG edges each loan ends on (for `HoldEnd`s below).
    let mut ended_edges: BTreeSet<(Location, Location, usize)> = BTreeSet::new();
    // Borrow ends: a location where a loan is in scope (before or after
    // its effect: a loan taken here and dead before the next location
    // counts) with a successor where it isn't. One per CFG edge, so each
    // arm gets its own end.
    for (&loc, &row) in &cx.rows.row {
        if !runs.contains(&loc.block) {
            continue;
        }
        let data = &body.basic_blocks[loc.block];
        inscope.seek_before_primary_effect(loc);
        let mut here: BTreeSet<BorrowIndex> = inscope.get().iter().collect();
        inscope.seek_after_primary_effect(loc);
        here.extend(inscope.get().iter());
        if let Some(t) = table {
            here.extend(untracked_at(t.start_index(loc)));
            here.extend(untracked_at(t.mid_index(loc)));
        }
        if here.is_empty() {
            continue;
        }
        let diverges = loc.statement_index == data.statements.len()
            && matches!(data.terminator().kind, TerminatorKind::Call { target: None, .. });
        // A missing normal target is not an end. Even a cleanup successor
        // can be fictitious (process termination). Follow the unwind edge
        // with just the loans that entered it at this particular call.
        let mut edges = Vec::new();
        if diverges {
            let TerminatorKind::Call { func, unwind: UnwindAction::Cleanup(start), .. } = &data.terminator().kind else { continue };
            if !tcx.sess.panic_strategy().unwinds() { continue; }
            // An indirect callee may store its argument in caller-owned
            // storage before it panics. Local temporary liveness does not
            // prove that the caller's loan ends on that edge.
            let Some((callee, _)) = func.const_fn_def() else { continue };
            if ["process_exit", "process_abort"].into_iter()
                .any(|item| tcx.is_diagnostic_item(rustc_span::Symbol::intern(item), callee)) { continue; }
            // Caller-origin loans may be passed into a direct callee too.
            // Its signature can let them escape, even when no local holds
            // them on the cleanup edge. A panic entry point only formats
            // the arguments and starts unwinding.
            use rustc_hir::LangItem::{BeginPanic, PanicDisplay, PanicFmt, Panic};
            if ![Panic, PanicFmt, PanicDisplay, BeginPanic].iter().any(|item| tcx.is_lang_item(callee, *item)) {
                here.retain(|b| b.index() < base || untracked[b.index() - base].param.is_none());
            }
            edges.push((loc, start.start_location()));
            for bb in cleanup_path(body, *start) {
                let block = &body[bb];
                for i in 0..block.statements.len() {
                    let at = Location { block: bb, statement_index: i };
                    edges.push((at, at.successor_within_block()));
                }
                if let TerminatorKind::Drop { target, .. } | TerminatorKind::Goto { target } = block.terminator().kind {
                    edges.push((body.terminator_loc(bb), target.start_location()));
                }
            }
        } else {
            edges.extend(cx.r.real_succs(loc).into_iter().filter(|s| runs.contains(&s.block)).map(|s| (loc, s)));
        }
        let call = loc;
        for (loc, successor) in edges {
            let data = &body[loc.block];
            inscope.seek_before_primary_effect(successor);
            let mut there: BTreeSet<_> = inscope.get().iter().collect();
            if let Some(t) = table {
                there.extend(untracked_at(t.start_index(successor)));
            }
            for b in &here {
                if there.contains(b) || outlives_body.contains(b) && !diverges {
                    continue;
                }
                let Some(li) = loans.iter_mut().find(|l| l.loan == b.index()) else { continue };
                // The next row of this path (past a block start that carries
                // the branch's span, past temporaries' drops).
                let to_line = if diverges { 0 } else { cx.r.next_row(&cx.rows, successor, row) };
                let to_col = if diverges { 0 } else { cx.rows.col.get(&successor).copied().unwrap_or(0) };
                // Who holds it as it ends (Polonius, at this location), not
                // whoever held it first.
                let mut now: Vec<PlaceId> = Vec::new();
                if let Some(t) = table {
                    for p in [t.start_index(loc), t.mid_index(loc)] {
                        for h in holders_at(p, *b) {
                            if !now.contains(&h) {
                                now.push(h);
                            }
                        }
                    }
                }
                // Of several holders, the one this row uses last (`s` of
                // `n + s.len()` after `let s = r;`).
                let used: Vec<PlaceId> = used_on_row(body, &cx.rows, loc)
                    .into_iter().map(PlaceId::local)
                    .filter(|n| now.contains(n) || li.holders.contains(n))
                    .collect();
                let first = loan_holder(li);
                // Nobody's origin holds it here (its last holder's last use
                // is behind): who held it last on the way here, not whoever
                // held it first (`vr` after `vr.push(r)`, not the dead `r`).
                let last = if now.is_empty() { last_holders(loc, *b) } else { Vec::new() };
                let holder = if let Some(u) = used.first() {
                    holder_label(u).unwrap_or_default()
                } else if !last.is_empty() {
                    last.iter().filter_map(&holder_label).collect::<Vec<_>>().join("|")
                } else if now.is_empty() || primary_holder(li).as_ref().is_some_and(|h| now.contains(h)) {
                    first
                } else {
                    holder_label(&now[0]).unwrap_or_default()
                };
                // Why, only when it is about a holder of the loan here: the
                // holder is overwritten, goes out of scope or is dropped;
                // else nothing uses the loan any more on this path.
                let holds = |place: Place<'tcx>| {
                    let slot = PlaceId::new(tcx, place);
                    now.iter().any(|h| h.contains(&slot))
                        || (now.is_empty() && last.iter().any(|h| h.contains(&slot)))
                        || (now.is_empty() && last.is_empty() && li.holders.first().is_some_and(|h| h == &slot))
                };
                let mut why = "no further use".to_string();
                {
                    let sdata = &body.basic_blocks[successor.block];
                    match sdata.statements.get(successor.statement_index).map(|st| &st.kind) {
                        Some(StatementKind::Assign(asg)) if holds(asg.0) => {
                            why = "holder overwritten".into()
                        }
                        Some(StatementKind::StorageDead(l)) if holds(Place::from(*l)) => {
                            why = format!("{} out of scope", cx.names.locals[l])
                        }
                        None => {
                            if let TerminatorKind::Drop { place, .. } = &sdata.terminator().kind {
                                if let Some(n) = cx.name(*place).filter(|_| holds(*place)) {
                                    why = format!("{} dropped", n);
                                }
                            }
                        }
                        _ => {}
                    }
                }
                if loc.statement_index == data.statements.len() {
                    if let TerminatorKind::Drop { place, .. } = &data.terminator().kind {
                        if let Some(n) = cx.name(*place).filter(|_| holds(*place)) {
                            why = format!("{} dropped", n);
                        }
                    }
                }
                if !li.end_lines.contains(&row) {
                    li.end_lines.push(row);
                }
                ended_edges.insert((loc, successor, b.index()));
                if diverges && loc == call {
                    terminal_ends.insert((loc, b.index()));
                    why = "non-returning call".into();
                }
                let f = Fact::BorrowEnd { loan: b.index(), lender: li.lender.clone(), holder, why, to_line, to_col };
                let mut event = cx.ev(call, f);
                event.1.loan_holders = if let Some(p) = used.first() { BTreeSet::from([p.clone()]) }
                    else if !last.is_empty() { last.iter().cloned().collect() }
                    else if now.is_empty() || primary_holder(li).as_ref().is_some_and(|h| now.contains(h)) { primary_holder(li).into_iter().collect() }
                    else { now.iter().take(1).cloned().collect() };
                if loc != call {
                    event.1.occurrence = Occurrence { at: loc, exit: Some(call), successor: None };
                    event.1.location = loc;
                    event.1.order = cx.rows.order(loc);
                    event.1.order.2 = 1;
                    event.1.drop_route = DropRoute::Unwind;
                }
                event.1.occurrence.successor = Some(successor);
                push(evs, event);
            }
            if diverges {
                here.retain(|b| there.contains(b));
                if here.is_empty() { break; }
            }
        }
    }
    for &id in &unused {
        let Some(li) = loans.iter_mut().find(|l| l.loan == id) else { continue };
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            if !runs.contains(&bb) || !matches!(data.terminator().kind, TerminatorKind::Return) {
                continue;
            }
            let loc = Location { block: bb, statement_index: data.statements.len() };
            let holder = li.holders.first().and_then(&holder_label).unwrap_or_default();
            let f = Fact::BorrowEnd { loan: id, lender: li.lender.clone(), holder, why: "unused, the function returns".into(), to_line: 0, to_col: 0 };
            // One end per way out: early `return`s that share this
            // `Return` each get theirs on their own row.
            for (r, at) in cx.rows.shared_exits.get(&loc).cloned().unwrap_or_default() {
                let mut ev = cx.ev(loc, f.clone());
                ev.1.loan_holders = li.holders.iter().take(1).cloned().collect();
                ev.0 = r;
                ev.1.col = cx.rows.col.get(&at).copied().unwrap_or(0);
                ev.1.arm = cx.rows.arm_of(at);
                ev.1.location = at;
                ev.1.display_location = at;
                ev.1.occurrence.exit = Some(at);
                if !li.end_lines.contains(&r) {
                    li.end_lines.push(r);
                }
                push(evs, ev);
            }
            if cx.rows.exit_only.contains(&loc) {
                continue;
            }
            let (mut row, mut ev) = cx.ev(loc, f);
            ev.loan_holders = li.holders.iter().take(1).cloned().collect();
            if row == 0 {
                row = cx.r.line_hi(body.span);
            }
            if !li.end_lines.contains(&row) {
                li.end_lines.push(row);
            }
            push(evs, (row, ev));
        }
    }
    let exec_order = crate::facts::draw_model::exec::ExecOrder::build_from_body(body);
    // (The rows each callee, by its item name, is called on.)
    let call_rows = |name: &str| -> BTreeSet<usize> {
        body.basic_blocks.iter_enumerated().filter(|(bb, _)| runs.contains(bb)).filter_map(|(bb, data)| match &data.terminator().kind {
            TerminatorKind::Call { func, .. } => func.const_fn_def()
                .filter(|(def, _)| tcx.item_name(*def).as_str() == name)
                .map(|_| cx.row_of(body.terminator_loc(bb))),
            _ => None,
        }).collect()
    };
    let loan_end_ats = |loan_id: usize| -> Vec<Location> {
        evs.values().flatten().filter_map(|ev| match &ev.fact {
            Fact::BorrowEnd { loan, .. } if *loan == loan_id => Some(ev.occurrence.at),
            _ => None,
        }).collect()
    };
    for l in loans.iter_mut() {
        l.end_lines.sort();
        // (lfR, R5: the reborrow lane is for a reborrow made on an earlier
        // row than the call it is passed to, held by no named place on the
        // way: `look(loop { break r; })` reborrows `*r` on the `break` row
        // and look runs, and the loan ends, on the loop's `});` row. One
        // that ends on its own row, `r.len()`, is that call's; one a
        // call's result carries on, `r.iter()` into a `for` loop, ends
        // where its holder does, and is stated on that holder.)
        if l.source == LoanSource::Untracked && !l.columns.is_empty() {
            let end_ats = loan_end_ats(l.loan);
            let ends_later = match l.issue {
                Some(issue) if !end_ats.is_empty() =>
                    l.end_lines.iter().all(|&e| e != l.line)
                        && end_ats.iter().all(|&end_at| exec_order.strictly_can_reach(issue, end_at)),
                _ => l.end_lines.iter().all(|&e| e > l.line),
            };
            let into_later_call = l.holders.is_empty() && !l.end_lines.is_empty()
                && ends_later
                && l.to_call.as_deref().is_some_and(|c| {
                    let rows = call_rows(c.rsplit("::").next().unwrap_or(c).trim_end_matches("()"));
                    l.end_lines.iter().all(|e| rows.contains(e))
                });
            if !into_later_call { l.columns.clear(); }
        }
    }

    let _ = (primary_holder, loan_holder, untracked_at, loans);
    loans_data.unused = unused;
    loans_data.terminal_ends = terminal_ends;
    loans_data.ended_edges = ended_edges;
    loans_data.outlives_body = outlives_body;
    loans_data.exec_order = exec_order;
}

/// r57k3 B2: the macro a loan is taken in (`LoanInfo::in_macro`), unless the
/// call that receives it is one the user wrote inside the macro's
/// arguments: `different.as_str()` in `assert_eq!((different.as_str(), ..), ..)`
/// lends to `as_str` (the call terminator's span is the user's own code),
/// and the macro only borrows what that call returns.
fn macro_taking(body: &Body<'_>, in_macro: Option<String>, dest: &FactDest) -> Option<String> {
    match dest {
        FactDest::Call(at) if !body.source_info(*at).span.from_expansion() => None,
        _ => in_macro,
    }
}
