//! Staged dot-clause generation for `Ctx::dot` in `single.rs`.
//!
//! Splits `Ctx::dot` into typed stages: boundary/drop setup, structural marks,
//! pre-effect transfer/construction flags, per-`EffectKind` handlers (Init, Move,
//! Copy, Borrow with 5 sub-stages, BorrowEnd/HoldEnd with 5 sub-stages, Drop),
//! normal scope-end clauses, part-move and exit-condition notes, early-exit/diverging
//! clauses, and fallbacks/finalization.

use super::*;
use crate::svg_generator::svg_frontend::text_claims::Point as BorrowPoint;
use crate::facts::claims::fam1::P as BorrowClaim;
use crate::facts::draw_model::release_ends::{EndEndpoint, EndReason, EndWhy};
use crate::facts::table::{Init, Why};
use crate::svg_generator::hover_messages as hm;

/// Helper: checks whether any rendered line in `lines`/`metas` equals `want`.
fn has_rendered(lines: &[String], metas: &[LineMeta], want: &str) -> bool {
    lines.iter().enumerate().any(|(i, l)| rendered_line(l, metas.get(i).unwrap_or(&LineMeta::default())) == want)
}

/// Helper: pushes `line` with `meta`, padding `metas` with defaults to keep indices aligned.
fn push_meta(lines: &mut Vec<String>, metas: &mut Vec<LineMeta>, line: String, meta: LineMeta) {
    metas.resize(lines.len(), LineMeta::default());
    lines.push(line);
    metas.push(meta);
}

/// Read-only inputs and precomputed flags for one `Ctx::dot` invocation.
struct DotInput<'a> {
    b: &'a ModelBoundary,
    starts: bool,
    before: Option<&'a Permission>,
    continues: bool,
    continues_on_drawing: bool,
    exit_continues: bool,
    reassigned: bool,
    leaves_undivided: bool,
    name: &'a String,
    n: String,
    res: &'static str,
    reference_store: bool,
    reference_receipt: bool,
    whole_copy: bool,
    component_copy: bool,
    assigned_none: bool,
    temp_creator: Option<&'a str>,
    is_temp: bool,
    own_key: Option<LineKey>,
    loop_long: BTreeSet<usize>,
    loop_end: BTreeSet<usize>,
    after_obs: Option<ObservedCell<'a>>,
    before_cell: Option<&'a crate::facts::table::Cell>,
    after_cell: Option<&'a crate::facts::table::Cell>,
    drop_local: Option<rustc_middle::mir::Local>,
    scope_end: Option<crate::facts::ScopeEnd>,
    drop_how: Option<DropHow>,
    local: Option<rustc_middle::mir::Local>,
    generic_drop: bool,
    destination_copy: bool,
    closure_end: bool,
    never_path: bool,
    closure_mark: bool,
    // Populated by Stage 3 (`prepare_dot_effect_flags`):
    proj_moves: Vec<(PlacePhrase, Option<String>, Option<crate::facts::semantics::ValueType>, bool, Option<PlacePhrase>)>,
    projected_move: bool,
    moved_in: bool,
    moved_here: bool,
    has_whole_move_out: bool,
    assigned_here: bool,
    deref_write_here: bool,
    drop_reassigns: bool,
    reassigned_val: bool,
    construction: Option<&'a crate::facts::draw_model::transfers::Construction>,
    resource: bool,
    constructed: Option<(String, LineMeta)>,
    temporary: Option<&'a crate::facts::draw_model::TempPlaceModel>,
    stores_nothing: bool,
    let_else: bool,
    staged_result: bool,
    joined_store: bool,
    exit_cond: Option<ExitCond>,
}

/// Mutable accumulators threaded through every stage of `Ctx::dot`.
struct DotState {
    events: Vec<&'static str>,
    lines: Vec<String>,
    metas: Vec<LineMeta>,
    path_placed: BTreeSet<usize>,
    panic_placed: BTreeSet<usize>,
    draw_drop: bool,
    reassign_clause: Option<usize>,
    checkpoints: Vec<(usize, Option<LineKey>)>,
}

/// Output of `collect_borrow_lends_and_holds`: collected lends, holds, staged labels,
/// and part context for a single `Fx::Borrow` effect.
struct BorrowScan {
    part: Option<String>,
    part_phrase_ref: Option<PlacePhrase>,
    lends: Vec<(Endpoint, LoanKind, BorrowTarget, Option<crate::facts::semantics::ValueType>, Option<LineKey>, BTreeSet<usize>)>,
    holds: Vec<(&'static str, Option<Vec<String>>, Option<crate::facts::semantics::ValueType>, Option<LineKey>, Option<(usize, String)>)>,
}

/// Output of `dot_borrow_lend_special` passed to `dot_borrow_lend_resolve_by`.
struct LendSpecialOut {
    mutable: bool,
    through: bool,
    held_by_iterator: bool,
    iterated: Option<String>,
}

/// Output of `dot_borrow_lend_resolve_by` passed to `dot_borrow_lend_primary_clause` and `dot_borrow_lend_notes`.
struct LendByOut<'a> {
    lend_anns: Vec<&'a BodyAnnotation>,
    by: PlacePhrase,
    said_iterator: bool,
    copied: Option<(String, rustc_middle::mir::Local, rustc_middle::mir::Local)>,
    guard: Option<(String, Option<String>)>,
    keeper_via: Option<(String, String)>,
    stored_through: Option<String>,
}

/// One reason logged for a loan ending on this dot (`dot_borrow_end_reconcile_reasons`).
struct ReasonEntry {
    loan: usize,
    why: EndWhy,
    index: usize,
    text: String,
    kind: StmtKind,
    lu_holder: Option<String>,
    /// Holder (or region owner) named by the underlying `EndWhy`, if any.
    why_holder: Option<String>,
}

/// Shared per-`Fx::BorrowEnd | Fx::HoldEnd` context across all `b.ends` entries.
struct BorrowEndCtx {
    holder_kinds: BTreeSet<LoanKind>,
    stated: usize,
    reason_log: Vec<ReasonEntry>,
    placed_reasons: Vec<(usize, usize, usize, String, StmtKind, Option<String>)>,
    line_arrives: bool,
}

/// Per-end working state passed across holder-side, lender-side, and finalization stages.
struct EndItemState<'a> {
    index: usize,
    end: &'a crate::facts::draw_model::EndOccurrence,
    end_lines: Vec<(String, LineMeta)>,
    holder: Option<&'a crate::facts::draw_model::EndHolder>,
    field_through: bool,
    lender_side: bool,
    kind: LoanKind,
    mutable: bool,
    info: Option<&'a crate::facts::LoanInfo>,
}

/// Output of Stage 6a (`dot_post_effect_and_exit_setup`) consumed by Stages 6b, 7, 8, and 9.
struct ExitSetup<'a> {
    early_exit: bool,
    exit_ends: Vec<&'a crate::facts::ScopeEnd>,
    panic_exit: Option<Location>,
    never_exit: Option<Location>,
    ends: bool,
}

impl LineMeta {
    // The primary lend/end clause precedes its explanatory clauses.
    pub(super) fn loan_token(&mut self, token: String) {
        if let Some(main) = self.clauses.first_mut() {
            main.tokens.0.push(token);
        } else {
            self.tokens.push(token);
        }
    }
}

impl<'a> Ctx<'a> {
    fn last_holder_use(&self, meta: &mut LineMeta, h: &crate::facts::draw_model::EndHolder, issue: Option<Location>) {
        let place = h.place.id();
        if let Some(at) = h.last_at.filter(|_| place.projection.is_empty() && self.column_key().places == std::slice::from_ref(&place)) {
            meta.loan_token(text_claims::Binding::Last(at, issue).token(self.body, place.local, self.rap.name()));
        }
    }

    /// Entry point for `Ctx::dot`: orchestrates all dot-clause stages and returns
    /// `(events, lines, draw_drop, keys, metas)` for the given boundary `b`.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dot(
        &self,
        b: &'a ModelBoundary,
        starts: bool,
        before: Option<&'a Permission>,
        continues: bool,
        continues_on_drawing: bool,
        exit_continues: bool,
        reassigned: bool,
        leaves_undivided: bool,
    ) -> (Vec<&'static str>, Vec<String>, bool, Vec<Option<LineKey>>, Vec<LineMeta>) {
        if b.unbound { return (Vec::new(), Vec::new(), false, Vec::new(), Vec::new()); }
        let (mut di, mut ds) = self.prepare_dot_input(
            b, starts, before, continues, continues_on_drawing, exit_continues, reassigned, leaves_undivided,
        );
        self.dot_structural_boundary(&di, &mut ds);
        self.prepare_dot_effect_flags(&mut di, &mut ds);
        self.dot_effects(&di, &mut ds);
        let exit_setup = self.dot_post_effect_and_exit_setup(&di, &mut ds);
        self.dot_normal_scope_end_clause(&di, &mut ds, &exit_setup);
        let temporary_exit = self.dot_parts_and_exit_notes(&di, &mut ds, &exit_setup);
        self.dot_exit_ends_and_diverging(&di, &mut ds, &exit_setup, temporary_exit);
        self.dot_fallbacks_and_finalize(&di, ds, &exit_setup, temporary_exit)
    }

    /// Computes a `LineKey` `(block, statement, phase)` from a MIR location using the body's `ExecOrder`.
    fn key_at(&self, at: rustc_middle::mir::Location, phase: u8) -> LineKey {
        let (block, statement) = self.body.model.exec_key(at);
        (block, statement, phase)
    }

    fn lend_part(&self, row: usize, part: Option<&str>, name: &String, holder: &Endpoint, kind: LoanKind) -> Option<PlacePhrase> {
        let lends_here = |lender: &Endpoint| match part {
            Some(p) => self.body.model.endpoint_wording(lender) == p,
            None => self.body.model.endpoint_is(lender, self.place)
                || self.body.model.endpoint_is_deref_of(lender, self.place)
                || matches!(lender, Endpoint::Static(_)) && endpoint_shown(&self.body.model, lender).as_deref() == Some(name.as_str()),
        };
        let labels: BTreeSet<PlacePhrase> = self.body.model.arrow_records.iter().filter(|r| matches!(&r.arrow,
                Arrow::Borrow { lender, holder: h, kind: k, row: r_row } if *r_row == row && lends_here(lender) && h == holder && LoanKind::from_fact(k) == kind))
            .map(|r| r.payload_label.clone().or_else(|| r.place_words.clone()))
            .collect::<Option<BTreeSet<_>>>()?;
        (labels.len() == 1).then(|| labels.into_iter().next()).flatten()
    }

    fn staged_branch_result(&self, a: &Arrow) -> Option<&crate::facts::draw_model::ArrowRecord> {
        self.body.model.arrow_records.iter().find(|r| r.arrow == *a
            && (r.staged_branch_result || r.staged_binding.is_some_and(|sb| sb.init == crate::facts::draw_model::LetInit::Branch)))
    }

    fn is_projected_move_arrow(&self, a: &Arrow) -> bool {
        self.body.model.arrow_records.iter().any(|r| {
            r.arrow == *a && self.body.model.source_is_part(r, self.column_key().places).unwrap_or(r.projected)
        })
    }

    fn place_source(&self, a: &Arrow) -> bool {
        self.body.model.records_of(a).any(|r| r.from_call.is_none())
    }

    fn mine_arrow(&self, a: &Arrow) -> bool {
        self.place_source(a) && match a {
            Arrow::Move { from, .. } if self.body.model.endpoint_is(from, self.place) && !self.is_projected_move_arrow(a) => true,
            Arrow::Copy { from, .. } | Arrow::Return { from, .. } if self.body.model.endpoint_is(from, self.place) => true,
            _ => false,
        }
    }

    /// Stage 1: initializes `DotInput` and `DotState` from boundary/cell/drop/closure
    /// metadata, recording any stored-projection notes and `last_uses` entries.
    #[allow(clippy::too_many_arguments)]
    fn prepare_dot_input(
        &self,
        b: &'a ModelBoundary,
        starts: bool,
        before: Option<&'a Permission>,
        continues: bool,
        continues_on_drawing: bool,
        exit_continues: bool,
        reassigned: bool,
        leaves_undivided: bool,
    ) -> (DotInput<'a>, DotState) {
        let name = self.rap.name();
        let reference_store = self.body.writes.iter().any(|(w, _)|
            Some(w.site.at) == b.at && w.column == *name && self.place.locals.contains(&w.local));
        let reference_receipt = b.at.is_some_and(|at| self.body.writes.iter().any(|(w, _)|
            w.inputs.contains(&at) && w.column == *name && self.place.locals.contains(&w.local)));
        let whole_copy = b.at.is_some_and(|at| self.place.locals.iter().any(|local|
            self.body.whole_copies.contains(&(at, *local, name.clone()))));
        let component_copy = b.at.is_some_and(|at| self.place.locals.iter().any(|local|
            self.body.aggregate_copies.contains(&(at, *local, name.clone()))));
        let n = styled_name_html(name);
        let res = noun(self.rap);
        let assigned_none = self.column_key().places.iter().any(|p| self.table.assigned_none(self.body.function, p, b.row));
        let temp_creator = self.place.locals.iter().find_map(|l| self.body.temp_sources.get(l)).map(String::as_str);
        let is_temp = hm::is_temporary_name(name);
        let mut events = Vec::new();
        let mut lines = Vec::new();
        let mut metas: Vec<LineMeta> = Vec::new();
        for (_, _, text) in self.body.stored_projection_notes.iter().filter(|(at, holder, _)|
            b.at == Some(*at) && self.column_key().places.contains(&holder.id())) {
            if !lines.contains(text) { lines.push(text.clone()); }
        }
        // (The lines an end's own path qualifier already places, G3: an
        // exit's condition doesn't qualify them again.)
        let path_placed: BTreeSet<usize> = BTreeSet::new();
        let panic_placed: BTreeSet<usize> = BTreeSet::new();
        let draw_drop = false;
        // (REASSIGN.R2's clause for a store that drops nothing: said with
        // the new value it acquires, below.)
        let reassign_clause: Option<usize> = None;
        // G6: where each clause's effect runs (`LineKey`), as the first line
        // index it covers: the boundary's own sample for what isn't one
        // effect's, each effect's MIR occurrence for its clauses.
        let own_key = b.at.map(|at| self.key_at(at, 0));
        // (BORROW: the loans a `for` loop's hidden iterator holds until it
        // releases them on its loop's `None` edge.)
        let loop_long = self.table.loop_long_loans(self.body.function);
        let loop_end = self.table.loop_end_loans(self.body.function);
        let checkpoints: Vec<(usize, Option<LineKey>)> = vec![(0, own_key)];
        if !b.last_uses.is_empty() {
            events.push("last_use");
            for &index in &b.last_uses {
                let end = &self.body.model.ends[index];
                // A read before a fork can be the last use on only one
                // successor. Name that route even on the undivided dot.
                // (txfix14: by the end's own path, as its other statements
                // name it, `end_path_qualifier`: a leg through a `let …
                // else` names that path too, "On the If path, if the
                // pattern doesn't match"; never the arm labels with an
                // unlabelled branch's arm left out.)
                let what = if self.rap.is_ref() { "reference" } else { "value" };
                // (Else the leg's own arms, where every one has a label:
                // an unlabelled one left out would name a wider path.)
                let labelled = || leg_arms(&end.leg).iter().all(|(branch, arm)| self.body.path_labels.get(branch).is_some_and(|l| l.get(*arm).is_some()));
                // (txfix25 C001: an end on one edge of a macro's own test,
                // `debug_assert_eq!`'s `cfg!(debug_assertions)` false edge,
                // shares the dot's leg (a macro's branch is never drawn), but
                // the holder is used again on the other edge: the read is the
                // last use on that one edge only.)
                let macro_edge = end.leg == b.leg && end.conditional && in_macro(end);
                let qualifier = (end.leg != b.leg || macro_edge).then(|| end_path_qualifier(self.body, end, b.row)
                    .or_else(|| (!macro_edge && labelled()).then(|| path_qualifier(self.body, &end.leg)).flatten())).flatten();
                // (r57k2 B1: a read the holder's value is read again after
                // on another path, `let r = &*m;` before `if c { drop(m);
                // return; }`: its last use on some paths from here only.)
                let other_paths = qualifier.is_none() && end.holders.iter()
                    .any(|h| !h.live && h.last_at.is_some() && h.last_at == b.at && h.read_on_other_paths);
                // (sp2 C1113: or the qualifier's path reads the holder again,
                // `if c { let Some(x) = o else { println!("{}", s); return; };
                // … }` after `let m = &mut *s;`: an end on the `if`'s path
                // after the let-else's join names a path its `else` is on.)
                let on_leg = |path: &Vec<(BranchId, usize)>| leg_arms(&end.leg).iter()
                    .all(|(branch, arm)| path.iter().find(|(b, _)| b == branch).is_none_or(|(_, a)| a == arm));
                // (Only a qualifier its leg's arms state: a let chain's part,
                // "If flag is false", is a test no arm records.)
                let leg_named = end.path.as_ref().is_none_or(|p| matches!(p.kind, crate::facts::draw_model::PathKind::Arm
                    | crate::facts::draw_model::PathKind::LetElseMatches | crate::facts::draw_model::PathKind::LetElseFails));
                let other_paths = other_paths || qualifier.is_some() && leg_named && end.holders.iter()
                    .any(|h| !h.live && h.last_at.is_some() && h.last_at == b.at && h.read_on_other_paths
                        && h.later_read_arms.as_ref().is_some_and(|paths| paths.iter().any(on_leg)));
                let template;
                if other_paths && (end.leg == b.leg || qualifier.is_some()) && !macro_edge {
                    template=ClaimTemplate::SomeLastUse;
                    push_meta(&mut lines, &mut metas,
                        format!("On some paths from here, this is the last use of this {what} in {n}."),
                        LineMeta::kind(StmtKind::Plain));
                } else if (end.leg == b.leg && !macro_edge) || qualifier.is_some() {
                    template=ClaimTemplate::LastUse;
                    let mut meta = LineMeta::kind(StmtKind::LastUseIn { holder: name.clone(), is_ref: self.rap.is_ref() });
                    meta.qualifiers.extend(qualifier);
                    // A borrow of the binding or one of its projections can
                    // still be used through a different carrier. Only commit
                    // to the direct read in that case.
                    let direct = self.rap.is_ref() && self.column_key().local().is_some_and(|local|
                        end.holders.iter().filter(|h| h.place.id().local == local).filter_map(|h| h.last_at).any(|read|
                            self.table.loans(self.body.function).any(|(_, loan)|
                                loan.trace.place.as_ref().is_some_and(|p| p.local == local)
                                && loan.issue != Some(read) && loan.trace.live.contains(&read)
                                && loan.trace.uses.keys().any(|&at| self.body.model.exec_order.strictly_acyclic_reaches(read, at)))));
                    if direct {
                        // This narrower statement makes no LastUse claim about
                        // aliases, and cannot be upgraded by computed LastUse.
                        push_meta(&mut lines, &mut metas, format!("This is the last use of this reference directly through {n} on this path."), meta);
                        continue;
                    }
                    push_meta(&mut lines, &mut metas, format!("This is the last use of this {what} in {n} on this path."), meta);
                } else {
                    template=ClaimTemplate::OneLastUse;
                    push_meta(&mut lines, &mut metas,
                        format!("This is the last use of this {what} in {n} on one control-flow path."),
                        LineMeta::kind(StmtKind::Plain));
                }
                if let (Some(reg), Some(local), Some(meta)) =
                    (&self.body.claims, self.column_key().local(), metas.last_mut())
                {
                    if self.column_key().places.iter().all(|p| p.projection.is_empty()) {
                        let label = (!meta.qualifiers.is_empty() && leg_named && labelled())
                            .then(|| render_qualifiers_head(&meta.qualifiers));
                        meta.tokens.push(reg.last_use(&self.body.model, local, end, template, &n, label, SourceUse::Direct(end.loan)));
                    }
                }

            }
        }

        let before_obs = self.cell_before_at(&b.leg, b.row, self.body.model.boundary_pos(b));
        let after_obs = self.cell_after_at(&b.leg, b.row);
        let before_cell = before_obs.and_then(|o| o.cell.ok());
        let after_cell = after_obs.and_then(|o| o.cell.ok());
        let drop_local = self.column_key().local();
        let scope_end = self.body.drops.end(drop_local, name, b.at);
        let drop_how = self.body.drops.how(drop_local, name, b).or_else(|| scope_end.as_ref().and_then(|end| {
            use crate::facts::schema::ScopeDrop;
            match end.effect {
                ScopeDrop::Empty => Some(DropHow::NothingToDrop),
                ScopeDrop::Whole => Some(DropHow::Drops),
                ScopeDrop::Conditional => Some(DropHow::DropsIfInit),
                ScopeDrop::Remaining => Some(DropHow::DropsRest),
                _ => None,
            }
        }));
        let local = after_cell.or(before_cell).and_then(|c| c.local)
            .or_else(|| (self.place.locals.len() == 1).then(|| *self.place.locals.first().unwrap()));
        // (A field whose own type provably owns a resource, `z: String` of
        // a generic `P<F>`, needs no "if its concrete type needs drop".)
        let generic_drop = self.body.drops.generic(drop_local)
            && !(name.contains('.') && self.value_type(local).is_some_and(|t| t.resource));
        let destination_copy = self.value_type(local).is_some_and(|t| t.copy);
        // (A path that ends at a local closure's call that never returns:
        // no scope ends there; its mark says why the line does. Where the
        // line goes on for another path, it ends nothing, as at any call
        // that never returns.)
        // (rgap2, D29: or the end of an arm's path at a `-> !` call the
        // place departs by, `Routes::never_departures`: the model gives it
        // the call.)
        let closure_end = b.structure == "fn_exit" && b.never_returns.is_some();
        // (rgap2, D29: such a path on a row the place's line goes on past,
        // a one-row arm, `let Some(n) = o else { fail() };`: the line can't
        // divide there, so its mark says which path ends at the call.)
        let never_path = closure_end && exit_continues
            && b.never_returns.is_some_and(|(at, _)| !self.body.model.never_returning.calls.contains(&at));
        let closure_mark = closure_end && (!exit_continues || never_path);
        let di = DotInput {
            b, starts, before, continues, continues_on_drawing, exit_continues, reassigned, leaves_undivided,
            name, n, res, reference_store, reference_receipt, whole_copy, component_copy,
            assigned_none, temp_creator, is_temp, own_key, loop_long, loop_end,
            after_obs, before_cell, after_cell, drop_local, scope_end, drop_how,
            local, generic_drop, destination_copy, closure_end, never_path, closure_mark,
            proj_moves: Vec::new(), projected_move: false, moved_in: false, moved_here: false, has_whole_move_out: false,
            assigned_here: false, deref_write_here: false, drop_reassigns: false, reassigned_val: false,
            construction: None, resource: false, constructed: None, temporary: None,
            stores_nothing: false, let_else: false, staged_result: false, joined_store: false,
            exit_cond: None,
        };
        let ds = DotState {
            events, lines, metas, path_placed, panic_placed, draw_drop, reassign_clause, checkpoints,
        };
        (di, ds)
    }

    /// Stage 2: emits structural boundary clauses (`fork`, `join`, `break_jump`,
    /// `loop_exit`, `guard_fail`, `never_returns`, `cond_fall`, etc.) into `ds`.
    fn dot_structural_boundary(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let before = di.before;
        let leaves_undivided = di.leaves_undivided;
        let name = di.name;
        let n = &di.n;
        let res = di.res;
        let after_obs = di.after_obs.as_ref();
        let after_cell = di.after_cell;
        let local = di.local;
        let closure_mark = di.closure_mark;
        let never_path = di.never_path;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let draw_drop = ds.draw_drop;
        match if closure_mark { "never_returns" } else { b.structure } {
            "fork" => {
                events.push("branch");
                let mut meta = LineMeta::default();
                if let (Some(branch), [p]) = (b.branch, self.column_key().places) {
                    if let Some(fields) = text_claims::Binding::fields(p) {
                        meta.loan_token(text_claims::Binding::Fork(branch, fields).token(self.body, p.local, name));
                    }
                }
                push_meta(lines, metas, format!("{n} has a separate timeline path for each branch of this conditional"), meta);
            }
            "join" => {
                events.push("branch_join");
                // The model supplies the branch identity. Several nested
                // joins can share a printed row, so the row is not a key.
                let branch = b.branch.as_ref().and_then(|key| self.body.branch_hirs.get(key).copied())
                    .or_else(|| match self.place.cell_after.get(&(b.leg.clone(), b.row)) {
                        Some(CellRef::Join(branch)) => Some(*branch),
                        _ => None,
                    });
                // (A loop entered without the value, given one on its way
                // round: a later time round comes back holding it.)
                let text = if let Some(sb) = b.staged {
                    // S2: a nested branch's join inside the initializer.
                    hm::staged_binding_value(name, staged_pattern(self.body, sb), self.binding_value(local).0, sb.init, self.column_key().places.iter().any(|p| !p.projection.is_empty()))
                } else if b.changed && b.branch.is_none() && b.looped.is_some() {
                    // (geo7d: a part moved round to a place entered whole: what
                    // may have been moved out, and what it still owns, as its
                    // line from the head says.)
                    let head_cell = after_cell.filter(|c| c.init == Init::Partly || titles::has_partial_move(c));
                    let parts = head_cell.zip(after_obs.as_ref()).and_then(|(cell, obs)| titles::partly_moved_cell_title(self.rap, self.table, self.body.function, b.row, cell, &|n| obs.related(n)));
                    if let Some(parts) = parts.filter(|_| before.is_some_and(|p| p.has_value() && !p.partial)) {
                        format!("{} {parts}", hm::event_dot_loop_head_part_moved(name))
                    } else if before.is_some_and(|p| !p.has_value()) { hm::event_dot_loop_head_maybe_given(name) } else { hm::event_dot_loop_head_maybe_moved(name) }
                } else if b.merge || b.branch.is_none() && self.place.boundaries.iter().any(|o| o.structure == "break_jump" && o.jumps_to == Some(b.row))
                    // (intG2, D37.2: a loop test's own join where the loop's
                    // exits meet, with no join cell: the merged state there.)
                    || b.looped_exit.is_some() && branch.is_none_or(|br| self.table.join_cell(self.body.function.body, br, self.column_key().places).is_none()) {
                    // geoM (M1): a break target where the routes meet in
                    // different states: the merged cell, and the `break`s
                    // whose paths arrive here beside the code they skip.
                    let cell = b.point.and_then(|p| self.table.row_plan_cell(self.body.function, self.column_key(), p)).and_then(|o| o.cell.ok());
                    self.merge_title(cell, b, before)
                } else if branch.is_none() && b.point.is_some() && !self.body.conditional_ends.contains(&b.row) {
                    // (A merge mark no conditional of the place's owns, on a
                    // row where no `if` or `match` ends: an or-pattern's
                    // alternatives meeting, an arm entered from more than one
                    // place, a loop's exits. "The conditional above ends
                    // here" would be false: the merged cell at the mark's
                    // point says what the place holds and why. Where an `if`
                    // or `match` does end on the row the sentence is true and
                    // stays.)
                    // (Where that point still holds the value whole, the
                    // change the mark stands for is the borrow checker's, on
                    // the leg's next cell: `let ((y, _) | (_, y)) = u;` holds
                    // u.1 at runtime, which the checker counts as maybe moved
                    // from here on. That cell says so.)
                    use crate::facts::table::Init;
                    let cell = b.point.and_then(|p| self.table.row_plan_cell(self.body.function, self.column_key(), p)).and_then(|o| o.cell.ok());
                    let points = self.place.observations.get(&b.leg).map(Vec::as_slice).unwrap_or(&[]);
                    let b_pos = self.body.model.boundary_pos(b);
                    let whole = points.iter().filter(|o| o.state.is_some() && match (b_pos, self.body.model.observation_pos(o)) {
                            (Some(bp), Some(op)) => self.body.model.exec_order.strictly_acyclic_reaches(op, bp)
                                || (op == bp && o.row <= b.row),
                            _ => o.row <= b.row,
                        }).max_by_key(|o| (self.body.model.observation_pos(o).map(|p| self.body.model.exec_order.key(p)), o.row))
                        .and_then(|o| o.state.as_ref()).is_some_and(|s| s.init == "own" && !s.partial);
                    let next = whole.then(|| points.iter().filter(|o| o.state.is_some() && match (b_pos, self.body.model.observation_pos(o)) {
                            (Some(bp), Some(op)) => o.row != b.row && self.body.model.exec_order.acyclic_reaches(bp, op),
                            _ => o.row > b.row,
                        }).min_by_key(|o| (self.body.model.observation_pos(o).map_or(crate::facts::draw_model::exec::ExecKey::MAX, |p| self.body.model.exec_order.key(p)), o.row)))
                        .flatten().and_then(|o| self.table.row_plan_cell(self.body.function, self.column_key(), SegmentPoint::Before(o.at?)))
                        .and_then(|o| o.cell.ok());
                    match next {
                        Some(c) if c.init == Init::Maybe => crate::svg_generator::hover_messages::state_maybe_init(name, c),
                        _ => self.merge_title(cell, b, before),
                    }
                } else {
                    self.join_title(branch, b.row, before)
                };
                let at = b
                    .branch
                    .as_ref()
                    .and_then(|k| self.body.model.branch_joins.get(k).copied());
                let text = if self.place.boundaries.iter().any(|o| {
                    o.row == b.row && o.leg == b.leg && o.drops.iter().any(|d| d.at_reassign)
                }) && text.contains(" may be partially moved")
                {
                    if self.body.selection.replaced.iter().any(|&(loc,l)|self.place.locals.contains(&l) && at.is_some_and(|a| a.block==loc.block && a.statement_index<=loc.statement_index)) {
                        format!("Each arm moves one field of {n}, leaving it partially moved. Rust drops the other before replacement")
                    } else {format!("Before replacement, {text}")}
                } else {
                    text
                };
                push_meta(lines, metas, text, self.join_meta(at));
                // (A loan that ended on an incoming path and is lent again
                // here, because another incoming path still carries it.)
                if let Some(key) = &b.branch {
                    for end in self.body.model.ends.iter().filter(|end| end.reason == crate::facts::draw_model::EndReason::LoanEnds
                        && (matches!(&end.lender, Some(Lender::Column(l) | Lender::Deref(l)) if self.body.model.endpoint_is(l, self.place)) || end.lent_columns.contains(name))) {
                        for _ in end.rejoins.iter().filter(|r| r.branch.as_ref() == Some(key) && end.row != b.row) {
                            if let Some(text) = rejoin_restriction(end, name, true) {
                                if !lines.contains(&text) { lines.push(text); }
                            }
                        }
                    }
                }
            }
            // A loop's closing brace, where the place's line goes round
            // again, or (in a loop nothing breaks out of) runs on: the code
            // after the loop never runs, so nothing is dropped here (#1057).
            // A call that never returns, where the place's line ends: the
            // code after it never runs, and whether anything is dropped
            // depends on how the call leaves (a panic unwinds and drops it).
            "never_returns" => if let Some(call) = &b.call {
                events.push(if never_path { "exit_path_scope_end" } else if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });

                let call = styled_name_html(call);
                // TEMP: a temporary's line ends with the call; its cleanup
                // drop is the call's own unwind record, if it has one.
                if let Some(t) = self.temporary() {
                    let mut text = format!("The timeline for {n} ends here because this call never returns.");
                    if t.extended { text.push_str(" A let binding kept this temporary alive past the end of its statement."); }
                    // (A closure call's cleanup is an unwind note, D41, and
                    // without it nothing is said of a drop.)
                    let closure = b.never_returns.is_some_and(|(at, _)| self.body.model.never_returning.calls.contains(&at));
                    let panics = b.never_returns.is_some_and(|(_, panics)| panics);
                    let cleanup: Vec<_> = b.never_returns
                        .map(|(at, _)| self.body.model.drop_records.iter().filter(|d| d.temporary
                        && d.route == crate::facts::schema::DropRoute::Unwind && d.how != DropHow::NothingToDrop
                        && d.place.local.index() == t.local && d.id.occurrence.exit == Some(at)).collect()).unwrap_or_default();
                    // (D41: a call's cleanup is an unwind note unless the call
                    // starts a panic, `panic!`; a closure's always is.)
                    let stated = !cleanup.is_empty() && (unwind_notes() || panics && !closure);
                    // (The cleanup's own margin note states each drop record.)
                    if stated {
                        text.push_str(if panics { " As the panic unwinds, the temporary is dropped during cleanup." }
                            else { " If the call unwinds, the temporary is dropped during cleanup." });
                    } else if let (false, Some(kind)) = (cleanup.is_empty(), b.never_returns.and_then(|(at, _)| self.body.never_kinds.get(&at))) {
                        // (agg4, NEVER-FN: the called body says how it leaves.)
                        text.push_str(&format!(" The call {}, so the temporary is never dropped.", never_kind_words(*kind)));
                    } else if !cleanup.is_empty() && !closure {
                        text.push_str(" If the call never ends, or ends the program without unwinding (as `std::process::exit` does), the temporary is never dropped.");
                    } else if t.needs_drop && before.is_some_and(has_value) && !closure {
                        text.push_str(" Whatever it holds is never dropped.");
                    }
                    push_meta(lines, metas, text, LineMeta { unwind_note: stated && !panics, ..Default::default() });
                } else {
                // (What its cleanup drops of the place: the call's own
                // unwind drop records, which know a part already moved.)
                let (at, panics) = b.never_returns.map_or((None, false), |(at, panics)| (Some(at), panics));
                // (A local closure whose MIR has no return, `NeverReturning`:
                // MIR goes on past its call, but nothing after it runs. What
                // its cleanup drops is an unwind note, D41.)
                let closure = at.is_some_and(|at| self.body.model.never_returning.calls.contains(&at));
                // (D41: so is a `-> !` call's that may panic, `quit()`; only a
                // panic it starts, `panic!`, is the path's way on.)
                let drops = at.filter(|_| (panics && !closure) || unwind_notes()).map_or_else(Vec::new, |at| self.cleanup_drops_at(at));
                let stated: Vec<CleanupClause> = drops.iter().map(|d| self.cleanup_drop_clause(d)).collect();
                let whole = stated.iter().all(|c| c.whole);
                for d in &drops {
                    self.stated_effects.borrow_mut().push(d.id.clone());
                    self.stated_cleanup.borrow_mut().insert(d.id.clone());
                }
                let called = if b.call.as_deref().is_some_and(|c| !c.is_empty()) { format!("The call {}", styled_name_html(&format!("{}()", b.call.as_deref().unwrap_or_default()))) }
                    else { "This closure call".to_owned() };
                let closure_text = format!("{called} never returns: no path through the closure's body returns, so the code after the call never runs");
                // (rgap, D69.4: a call that ends the process runs no
                // destructor; "if it never ends or ends the program" would
                // hedge what is certain.)
                let exit_call = at.and_then(|at| process_exit_call(self.body, at));
                // (rgap, #1884: what the panic's unwinding releases of this
                // column before its own drop: a holder's destructor runs first.)
                let releases = at.filter(|_| panics && !closure).map_or_else(Vec::new, |at| self.unwind_releases_at(at));
                // (agg4, NEVER-FN: a call whose body loops forever or ends the
                // process drops nothing: said definitely, by the body's MIR.)
                let known = at.and_then(|at| self.body.never_kinds.get(&at)).zip(b.call.as_deref().filter(|c| !c.is_empty()));
                let mut never_unwind = false;
                let line = if let Some(exit) = &exit_call {
                    let owned = before.is_some_and(|p| p.init == "own" && !p.partial);
                    if self.rap.is_ref() || self.rap.drops_nothing() {
                        format!("`{exit}` ends the program here. {n} holds no resource to drop")
                    } else if owned {
                        format!("`{exit}` ends the program here without running any destructor, so {n}'s {res} is never dropped")
                    } else {
                        format!("`{exit}` ends the program here without running any destructor, so whatever {n} still holds is never dropped")
                    }
                } else if let Some((kind, written)) = known {
                    let owned = before.is_some_and(|p| p.init == "own" && !p.partial);
                    never_kind_text(written, *kind, &n, (!self.rap.is_ref() && !self.rap.drops_nothing()).then_some((res, owned)))
                } else if closure && (self.rap.is_ref() || self.rap.drops_nothing()) {
                    format!("{closure_text}. {n} holds no resource to drop")
                } else if closure && drops.is_empty() {
                    format!("{closure_text}, and {n}'s timeline ends here")
                } else if closure {
                    never_unwind = true;
                    let rest = if whole { "it is never dropped".to_owned() } else { format!("whatever {n} still holds is never dropped") };
                    format!("{closure_text}. If it panics, {} as the panic unwinds; if it never ends or ends the program, {rest}", CleanupClause::join_bare(&stated))
                } else if self.rap.is_ref() || self.rap.drops_nothing() {
                    format!("{call} doesn't return here, so the code after it never runs. {n} holds no resource to drop")
                } else {
                    // (Without a record of its own (a cleanup shared with an
                    // earlier call's), say only what the place's state shows.)
                    let owned = before.is_some_and(|p| p.init == "own" && !p.partial);
                    let (clauses_here, clauses, whole) = if !stated.is_empty() { (CleanupClause::join_here(&stated), CleanupClause::join_bare(&stated), whole) }
                        else if owned { (format!("{n}'s {res} is dropped here"), format!("{n}'s {res} is dropped"), true) }
                        else { (format!("whatever {n} still holds is dropped here"), format!("whatever {n} still holds is dropped"), false) };
                    if panics && !releases.is_empty() {
                        format!("{call} doesn't return here, so the code after it never runs: it starts a panic. As the panic unwinds, {}. Then {clauses_here}", releases.join("; "))
                    } else if panics {
                        format!("{call} doesn't return here, so the code after it never runs: it starts a panic. As the panic unwinds, {clauses_here}")
                    } else {
                        let rest = if whole { "it is never dropped".to_owned() } else { format!("whatever {n} still holds is never dropped") };
                        // (D41: the panic case is an unwind note; the program
                        // ending, or the call never ending, is not.)
                        if unwind_notes() {
                            never_unwind = true;
                            format!("{call} doesn't return here, so the code after it never runs. If it panics, {clauses} as the panic unwinds; if it never ends or ends the program, {rest}")
                        } else {
                            let rest = if whole { format!("{n}'s {res} is never dropped") } else { rest };
                            // (r57k4 C4: a panic also ends the program, but
                            // unwinding drops what is held; only an end
                            // without unwinding drops nothing.)
                            format!("{call} doesn't return here, so the code after it never runs. If it never ends, or ends the program without unwinding (as `std::process::exit` does), {rest}")
                        }
                    }
                };
                push_meta(lines, metas, line, LineMeta { unwind_note: never_unwind, ..Default::default() });
                // (rgap2: a one-row arm's path, beside the one that goes on.)
                if never_path {
                    if let Some(last) = lines.last_mut() {
                        *last = format!("On the path that calls {} at L{}: {last}", styled_name_html(&format!("{}()", b.call.as_deref().unwrap_or_default())), crate::row_space::shown_line(b.row));
                    }
                }
                }
            }
            // Where a loop's exits meet and the place holds its value on
            // every one of them (`draw_model`'s loop exit).
            // geoM (M1): a `break` whose path goes on beside the code it
            // skips, to the join where the block or loop ends.
            "break_jump" => if let Some(to) = b.jumps_to {
                events.push("break_jump");
                let cond = match self.body.exits.get(&b.row).map(Vec::as_slice) {
                    Some([exit @ (Exit::BreakBlock | Exit::BreakLoop)]) => self.body.exit_condition(*exit, b.row, b.route.as_ref().and_then(|r| r.written), b.row, &self.boundary_locals(b)),
                    _ => ExitCond { text: format!("On the path through the `break` at L{}", crate::row_space::shown_line(b.row)), loop_exit: None },
                };
                // (A loop's head: the path where its condition is false.)
                let head = b.looped.is_some_and(|lp| lp.head == b.row);
                let what = if self.rap.is_ref() { "reference" } else { res };
                // (txp1 item 8: a place this row drops on the same path, a
                // `while let` scrutinee temporary dropped as the `break` leaves
                // the loop (MIR drops it before the jump), holds nothing on
                // that path: its drop clause says so, no "still holds".)
                let dropped_here = self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg
                    && o.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::TempDrop)));
                let mut took=None;
                let holds = match before.map(|p| (p.init, p.partial)) {
                    _ if dropped_here => String::new(),
                    Some((_, true) | ("partly", _)) if self.place.local.is_some_and(|l| self.body.model.temporaries.contains_key(&l)) =>
                        {
                            let moved=self.place.locals.iter().find_map(|l|self.body.selection.removed.get(l)).filter(|(loc,_)|{
                                let breaks=self.body.model.exit_points.iter().filter(|e| e.kind==crate::facts::draw_model::ExitKind::Break);
                                let points=breaks.flat_map(|e| e.departure.iter().map(|(from,_)|*from)).collect::<Vec<_>>();
                                !points.is_empty() && points.iter().all(|&at|self.body.model.exec_order.dominates(*loc,at))
                            });
                            if let Some(who)=moved.and_then(|(_,l)|examples::name(self.body,*l)){
                                took=Some(who); String::new()
                            } else {format!("any unmoved parts of {n} stay behind when a value moves out")}
                        },
                    Some(("maybe", _)) => format!("{n} may hold its {what}"),
                    Some((_, true)) | Some(("partly", _)) => format!("{n} still holds what is left of its {what}"),
                    _ => format!("{n} still holds its {what}"),
                };
                // (The renderer qualifies a dot on a leaving path with its
                // exit's condition, D10; elsewhere the sentence names it.)
                let prefixed = leaves_undivided && matches!(self.body.exits.get(&b.row).map(Vec::as_slice), Some([_]));
                // (G6: no later row is named; the jump's stroke shows where.)
                let _ = to;
                let target = if b.looped.is_some() || matches!(self.body.exits.get(&b.row).map(Vec::as_slice), Some([Exit::BreakLoop])) { "where the loop ends" } else { "where the block ends" };
                let explicit_break = took.is_some();
                let line = if let Some(who)=took {
                    format!("{who} took the only payload before the break at L{}. Execution continues {target}", crate::row_space::shown_line(b.row))
                } else if holds.is_empty() { String::new() }
                    else if head { format!("On the path that leaves the loop at its head, {holds}: that path skips the loop's body and goes on where the loop ends") }
                    else if self.rap.conditional_payload() && prefixed { format!("{holds}. That path continues {target}") }
                    else if self.rap.conditional_payload() { format!("{}, {holds}. That path continues {target}", cond.text) }
                    else if prefixed { format!("{holds}: that path skips the code below and goes on {target}") }
                    else { format!("{}, {holds}: that path skips the code below and goes on {target}", cond.text) };
                metas.resize(lines.len(), LineMeta::default());
                let meta = if explicit_break {
                    LineMeta { explicit_break, loop_exit: cond.loop_exit, exit_core: Some(line.clone()), ..Default::default() }
                } else if !head && !prefixed && cond.loop_exit.is_some() {
                    LineMeta { loop_exit: cond.loop_exit, exit_core: Some(line.clone()), ..Default::default() }
                } else { LineMeta::default() };
                if !line.is_empty() {
                    lines.push(line);
                    metas.push(meta);
                }
            }
            "loop_exit" => if let Some(lp) = b.looped {
                events.push("loop_exit_kept");
                // (A recorded note for this exit, which knows whether every
                // `break` comes after a new value, says it instead.)
                let noted = self.annotations(b.row, AnnKind::Note).iter().any(|a| a.ingredients.iter()
                    .any(|i| matches!(i, Ingredient::Note(BodyNote::LoopExitKept { .. }))));
                let way = if lp.bare { "the code after the loop is reached only through a `break`, and it holds one at every `break`" }
                    else { "it holds one on every way out of the loop" };
                if !noted {
                    lines.push(if self.rap.is_ref() { format!("{n} holds a reference here: {way}") }
                        else if lp.bare { hm::event_dot_loop_exit_kept(name, false, self.rap.holds_value()) }
                        else { format!("{n} owns a {res} here: it owns one on every way out of the loop") });
                }
            }
            // (lfQ: the failed-guard note's own mark; the row's `Note`
            // annotations below state it.)
            // (D82.3: a mark of its own where a test's false path goes on;
            // nothing to say, no mark.)
            "guard_fail" => {
                let why = self.cond_why_lines(b);
                let has_note_use = b.cond_why.as_ref().is_some_and(|cw| !cw.uses.is_empty())
                    && self.annotations(b.row, AnnKind::Note).iter().any(|a| a.ingredients.iter()
                        .any(|i| matches!(i, Ingredient::Note(BodyNote::ChainFailUse { .. }))));
                if !why.is_empty() || has_note_use {
                    events.push("guard_fail");
                    lines.extend(why);
                }
            }
            "loop_end" => if let Some(lp) = b.looped {
                if lp.ends {
                    events.push("loop_end");
                    let what = if self.rap.is_ref() { "reference" } else { res };
                    if b.pass_scope {
                        // D31: a binding of the loop body goes out of scope
                        // every pass; say what that drops.
                        let dropped = if self.rap.is_ref() || self.rap.drops_nothing() { "nothing is dropped".to_owned() }
                            else { format!("its {what} is dropped here") };
                        // (D33: not every pass creates it, past a guard.)
                        let pass = if self.boundary_locals(b).iter().any(|l| self.body.model.pass_locals_partial.contains(l)) { "each pass that gets this far" } else { "each pass" };
                        lines.push(format!("{n} goes out of scope at the end of {pass}; {dropped}"));
                    } else {
                        lines.push(format!("{n} still holds its {what} where the loop goes back to its start"));
                    }
                } else {
                    use crate::svg_generator::data::LoopExits;
                    events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
                    let owns = !self.rap.is_ref() && !self.rap.drops_nothing();
                    let moved = self.place.boundaries.iter().any(|o| o.effects.contains(&Fx::Move)
                        && match (lp.head_at, self.body.model.boundary_pos(o)) {
                            (Some(head), Some(pos)) => self.body.model.exec_order.in_loop(head.block, pos),
                            _ => o.row >= lp.head && o.row <= lp.end,
                        });
                    // (lfQ: an empty `loop {}` has no exit of any kind.)
                    let exits = if lp.returns { LoopExits::Dropping } else if lp.empty { LoopExits::None } else { LoopExits::Other };
                    // (r57k4 C1911: an assignment in the loop's body drops
                    // what the place held, `lt = String::new();` on a later
                    // pass: not only the exits drop it.)
                    let overwritten = owns && self.place.boundaries.iter().any(|o| o.drops.iter().any(|d| d.at_reassign && d.how != DropHow::NothingToDrop
                            && d.route == crate::facts::schema::DropRoute::Normal)
                        && match (lp.head_at, self.body.model.boundary_pos(o)) {
                            (Some(head), Some(pos)) => self.body.model.exec_order.in_loop(head.block, pos),
                            _ => o.row >= lp.head && o.row <= lp.end,
                        });
                    push_meta(lines, metas, hm::event_dot_loop_runs_on(name, owns, exits, moved, overwritten),
                        LineMeta { loop_back: true, ..LineMeta::default() });
                }
            }
            _ => {}
        }
        ds.draw_drop = draw_drop;
    }

    /// Stage 3: handles dead-join `maybe` and `b.binds` notes, and computes
    /// move/assign/deref-write/construction/staging flags on `di`.
    fn prepare_dot_effect_flags(&self, di: &mut DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let before = di.before;
        let continues = di.continues;
        let reassigned = di.reassigned;
        let leaves_undivided = di.leaves_undivided;
        let name = di.name;
        let before_cell = di.before_cell;
        let after_cell = di.after_cell;
        let local = di.local;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        // agg3 (DEAD-JOIN, D46.2/D62): a join on this row that only the
        // borrow checker's imaginary path (a dead `else`'s move, which it
        // still checks) makes "maybe", with no join mark of the place's
        // own: the runtime value and the checker's view go on this mark,
        // as a join mark says them (`state_maybe`).
        // (Only the first mark from the row the "maybe" starts on, with no
        // join mark of the place since: a later one is the same state.)
        let b_pos = self.body.model.boundary_pos(b);
        let maybe_from = self.place.observations.get(&b.leg).and_then(|obs| {
            let maybe = |o: &&crate::facts::draw_model::Observation| o.state.as_ref().is_some_and(|p| p.init == "maybe");
            let mut before_obs: Vec<_> = obs.iter().filter(|o| match (b_pos, self.body.model.observation_pos(o)) {
                (Some(bp), Some(op)) => o.row != b.row && self.body.model.exec_order.strictly_acyclic_reaches(op, bp),
                _ => o.row < b.row,
            }).collect();
            before_obs.sort_by_key(|o| (self.body.model.observation_pos(o).map_or(crate::facts::draw_model::exec::ExecKey::MAX, |p| self.body.model.exec_order.key(p)), o.row));
            let mut from: Option<(usize, Option<crate::facts::draw_model::exec::ExecPos>)> = None;
            for o in before_obs {
                if !maybe(&o) { from = None; } else if from.is_none() { from = Some((o.row, self.body.model.observation_pos(o))); }
            }
            // (On the mark's own row, the join comes first: what follows
            // it there is the mark's own effect.)
            from.or_else(|| obs.iter().filter(|o| o.row == b.row).find(maybe).map(|o| (o.row, self.body.model.observation_pos(o))))
        });
        if b.structure != "join" && !self.rap.is_ref()
            && before_cell.is_some_and(|c| c.init == crate::facts::table::Init::Maybe && c.cause == Some("imaginary"))
            && maybe_from.is_some_and(|(from_row, from_pos)| !self.place.boundaries.iter().any(|o| {
                let between = match (from_pos, b_pos, self.body.model.boundary_pos(o)) {
                    (Some(fp), Some(bp), Some(op)) => o.row != b.row
                        && self.body.model.exec_order.acyclic_reaches(SegmentPoint::Before(fp.at), op)
                        && self.body.model.exec_order.strictly_acyclic_reaches(op, bp),
                    _ => o.row >= from_row && o.row < b.row,
                };
                between || o.row == b.row && o.structure == "join"
            }))
        {
            let text = hm::state_maybe(name, Some("imaginary"));
            if !lines.contains(&text) { lines.push(text); }
        }

        // S2: the binding comes into existence here, where its `let`
        // finishes (`BindingCompletion`): before the row's other effects,
        // and before a join's account of the branches.
        if b.binds.is_some() {
            if b.structure != "join" { events.push("acquire"); }
            lines.insert(0, format!("{} here, where its `let` finishes", self.binding_value(local).1));
            // (cn2w3 W2.0b: a block's or loop's value names its source on
            // each path that gives it, a `break`'s or the block's tail's.)
            let mut tokens = Vec::new();
            if let Some(sources) = self.staged_let_sources(b.row, local, &mut tokens) {
                lines.insert(1, sources);
                ds.metas.resize(lines.len(), LineMeta::default());
                ds.metas[1].tokens.extend(tokens);
            }
        }

        let is_projected_move_arrow = |a: &Arrow| -> bool {
            self.body.model.arrow_records.iter().any(|r| {
                r.arrow == *a && self.body.model.source_is_part(r, self.column_key().places).unwrap_or(r.projected)
            })
        };
        let place_source = |a: &Arrow| self.body.model.records_of(a).any(|r| r.from_call.is_none());
        let mine = |a: &&Arrow| place_source(a) && match a {
            Arrow::Move { from, .. } if self.body.model.endpoint_is(from, self.place) && !is_projected_move_arrow(a) => true,
            Arrow::Copy { from, .. } | Arrow::Return { from, .. } if self.body.model.endpoint_is(from, self.place) => true,
            _ => false,
        };
        let deref_write_here = self.arrows_at(b.row).any(|a| matches!(a,
            Arrow::Move { to, .. } | Arrow::Copy { to, .. } if self.body.model.endpoint_is_deref_of(to, self.place)))
            || self.body.deref_writes.contains_key(&(name.clone(), b.row))
                && self.table.is_box(self.body.function, self.column_key().places)
                && before.is_some_and(has_value)
                && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if self.body.model.endpoint_is(to, self.place)));
        let arrow_on_other_arm = |a: &Arrow| !b.leg.is_empty() && {
            let mut legs = self.body.model.records_of(a)
                .filter_map(|r| r.at)
                .flat_map(|at| self.body.model.transfers.iter().filter(move |t| t.at == at && t.row == b.row && !t.leg.is_empty()))
                .map(|t| &t.leg)
                .peekable();
            legs.peek().is_some() && legs.all(|l| l.0.iter().any(|(br, a)| b.leg.0.iter().any(|(br2, a2)| br == br2 && a != a2)))
        };
        // Never turn a move out (whole or projected: `*b`, `arr[0]`, `(opt as Some).0`)
        // into an acquisition of ownership! Only treat `Fx::Move` as `Fx::Init` when
        // there is no outgoing move and the place actually received a value here.
        // (cx-rv3-lfC N8: every move the boundary carries is of another
        // place's value, by its MIR effect: this place is where it goes,
        // `n` for `let n = loop { … break if d { a } else { b } }`.)
        let receives_only = b.occurrences.iter().any(|o| o.id.role == Fx::Move)
            && b.occurrences.iter().filter(|o| o.id.role == Fx::Move).all(|o| matches!(&o.id.slot,
                crate::facts::draw_model::EffectSlot::Place(p) if !self.place.locals.contains(&p.local)));
        let proj_moves = self.projected_moves_at(b, after_cell);
        let has_whole_move_out = self.arrows_at(b.row).any(|a| !(receives_only && arrow_on_other_arm(a)) && mine(&a))
            || before.is_some_and(has_value) && after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Moved { .. })));
        // (#2029: a compiler temporary's own move record, `TempInfo::moves`,
        // at this boundary's MIR location is a move out of it, whatever the
        // arm's first cell says: `if let Ok(s) = make_res()` moves the
        // payload out on the fork's row.)
        let temp_move_out = self.temporary().is_some_and(|t| b.occurrences.iter()
            .any(|o| o.id.role == Fx::Move && t.moves.iter().any(|m| m.at == o.id.occurrence.at)));
        let has_move_out = has_whole_move_out || !proj_moves.is_empty() || temp_move_out;
        // Checked-only moves have an effect but no runtime arrow. Parent
        // attachment boundaries can instead carry the child's arrow at the
        // same compiler occurrence. Both identify the projected source.
        let projected_move = b.occurrences.iter().any(|occurrence| {
            let crate::facts::draw_model::EffectSlot::Place(source) = &occurrence.id.slot else { return false };
            occurrence.id.role == Fx::Move && !self.column_key().places.contains(source) && self.column_key().places.iter().any(|p| p.contains(source))
        }) || self.body.model.arrow_records.iter().any(|record| record.effect.as_ref()
            .is_some_and(|effect| b.at == Some(effect.occurrence.at))
            && matches!(&record.arrow, Arrow::Move { .. } | Arrow::Return { .. })
            && self.body.model.source_is_part(record, self.column_key().places) == Some(true));
        if self.table.is_box(self.body.function, self.column_key().places)
            && projected_move {
            lines.push("Moving the contents does not move the Box; any allocation it still owns is freed when the Box is dropped".to_owned());
        }
        let assigned_here = after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { .. })))
            || self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if self.body.model.endpoint_is(to, self.place)));
        let gains_value = self.place.legs.iter()
            .filter(|(l, _)| **l == b.leg || l.is_empty() || b.leg.starts_with(l))
            .any(|(_, ivs)| ivs.iter().any(|iv| iv.from == b.row && iv.to > b.row && has_value(&iv.state)));
        // Moving the contents leaves the Box itself in place.
        let moved_in = !has_move_out && !deref_write_here
            && !(projected_move && self.table.is_box(self.body.function, self.column_key().places))
            && ((!before.is_some_and(has_value) && (gains_value || leaves_undivided))
                || assigned_here || receives_only);

        // A scope end on the row of an exit the leg goes on past (the model
        // puts a returning arm the place isn't divided at on the leg it
        // leaves): the place's scope can't end on the path that goes on,
        // so it ends on the exit's path (D10).
        let exit_scope_end = continues && !b.effects.is_empty()
            && b.effects.iter().all(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
            && self.place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.structure == "fn_exit");
        let leaves_undivided = leaves_undivided || exit_scope_end;
        // (vfix14a2, NC5: a boundary in a `break`'s value, its store into
        // the loop's value, is on that `break`'s path: its written
        // position tells it from another `break` on the row, and a test
        // inside the value that reaches it is part of its path.)
        let break_value = b.at.and_then(|at| self.body.break_values.get(&at));
        let exit_cond = leaves_undivided.then(|| match self.body.exits.get(&b.row).map(Vec::as_slice) {
            Some([exit]) => {
                let mut cond = self.body.exit_condition(*exit, b.row,
                    b.route.as_ref().and_then(|r| r.written).or_else(|| break_value.map(|v| v.written)), b.row, &self.boundary_locals(b));
                if let Some((test, value)) = break_value.filter(|_| matches!(exit, Exit::BreakLoop | Exit::BreakBlock)).and_then(|v| v.test.as_ref()) {
                    cond.text = format!("{} when {} is {value}", cond.text, styled_name_html(test));
                }
                Some(cond)
            }
            _ => None,
        }).flatten();
        let reassigned_val = (reassigned || gains_value && before.is_some_and(has_value)
            || after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { reassign: true, .. }))))
            && exit_cond.is_none();
        // Task C: whether this boundary's drop is a reassignment's is the
        // compiler's: the drop of the old value at the store
        // (`Drop.at_reassign`) or the store's own `Init(reassign)`; never a
        // value the place's intervals keep past the row (`reassigned_val`
        // still words the new value's arrival).
        let drop_reassigns = b.drops.iter().any(|d| d.at_reassign) || b.reassigned_value;
        let moved_here = (b.effects.contains(&Fx::Move) && !moved_in && has_whole_move_out)
            || has_whole_move_out
            || (b.effects.contains(&Fx::Move) && !moved_in && proj_moves.is_empty())
            || ((before.is_some_and(has_value) || has_whole_move_out)
                && self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Move))
                && proj_moves.is_empty() && !moved_in);
        // INIT.R2: a binding given a newly built aggregate says what was
        // built and what it holds (`Construction`), not just "a resource".
        // (A reassignment keeps its account of the old value.)
        let construction = b.at.filter(|_| !(reassigned_val && before.is_some_and(has_value)))
            .and_then(|at| self.body.model.constructions.iter().find(|c| c.at == at && c.column == *name && self.place.locals.contains(&c.local)));
        let resource = self.value_type(local).is_some_and(|t| t.resource);
        let constructed: Option<(String, LineMeta)> = construction.filter(|_| b.staged.is_none()).map(|c| {
            let line = construction_title(name, resource, c);
            // (vfix1, NC1: a binding of one or-pattern alternative gets this
            // value only on that alternative's path.)
            let mut meta = LineMeta::default();
            if let Some(alternative) = b.at.and_then(|at| self.body.alternative_of(at)) {
                meta.qualifiers.push(PathQualifier::from_arm_label(&alternative, styled_name_html));
            }
            (line, meta)
        });
        let temporary = self.temporary();
        // K17 (D18): a receipt (an init, a value moved or copied in, a
        // borrow it holds) on a boundary whose own MIR sample leaves the
        // place with no value, no cell yet or still unassigned: the value
        // went somewhere else first (an arm's result temporary, a scrutinee
        // tuple, the reference a `let … else` tests), and the place
        // acquires nothing here. Its binding or assignment says where it
        // gets the value. (An arm's value that an assignment stores in the
        // place after the branches join says so here.)
        // (Nor anywhere on its row: a value stored later on the row, on any
        // leg, is the place's: `items = [&a, &b]` after its borrows, a
        // one-line `v = if c { f } else { g };` at its join.)
        let stores_nothing = temporary.is_none() && b.staged.is_none() && !before.is_some_and(has_value)
            && !after_cell.is_some_and(|c| c.init.has_value())
            && !self.place.legs.values().flatten().any(|iv| iv.from == b.row && has_value(&iv.state))
            && b.point.is_some_and(|p| self.table.row_plan_cell(self.body.function, self.column_key(), p)
                .and_then(|o| o.cell.ok()).is_none_or(|c| !c.init.has_value()));
        // (A value moved in, an arm's value, or what a `let … else` tests:
        // a reference or a copy a match's scrutinee hands its arm's binding
        // is still drawn on the scrutinee's row.)
        let let_else = self.body.let_else_stores.iter().any(|s| self.place.locals.contains(&s.local));
        let staged_result = stores_nothing && self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if self.body.model.endpoint_is(to, self.place))
            && self.body.model.arrow_records.iter().any(|r| r.arrow == *a && r.staged_branch_result));
        // (A borrow into the arm's value says what it borrows itself, below.)
        if staged_result && !b.effects.contains(&Fx::Borrow) && b.effects.iter().any(|e| matches!(e, Fx::Init | Fx::Move | Fx::Copy)) {
            events.push("branch_result");
            lines.push(hm::staged_binding_value(name, None, self.binding_value(local).0, crate::facts::draw_model::LetInit::Branch, self.column_key().places.iter().any(|p| !p.projection.is_empty())));
        }
        // (1962 remainder, lfK: a conditional written on the store's own
        // row, `inner: if c { One { a: &n1 } } else { … }` in a literal,
        // has no arm rows to say where its value goes. The store's dot says
        // it: MIR stores whichever branch's value after the branches join.)
        // (Not where a borrow on the dot states each branch's value and
        // where it is stored, "This branch's value immutably borrows t; it
        // is stored in r after the branches join".)
        let joined_store = !stores_nothing && b.staged.is_none() && b.effects.contains(&Fx::Init) && !b.effects.contains(&Fx::Borrow) && {
            // (Only a moved value: a staged borrow or copy on the row has its
            // own "This branch's value … is stored in … after the branches
            // join" clause.)
            let staged: Vec<&Arrow> = self.arrows_at(b.row).filter(|a| matches!(a, Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } if self.body.model.endpoint_is(to, self.place))
                && self.body.model.arrow_records.iter().any(|r| r.arrow == **a && r.staged_branch_result)).collect();
            !staged.is_empty() && staged.iter().all(|a| matches!(a, Arrow::Move { .. }))
        };
        di.leaves_undivided = leaves_undivided;
        di.proj_moves = proj_moves;
        di.projected_move = projected_move;
        di.moved_in = moved_in;
        di.moved_here = moved_here;
        di.has_whole_move_out = has_whole_move_out;
        di.assigned_here = assigned_here;
        di.deref_write_here = deref_write_here;
        di.drop_reassigns = drop_reassigns;
        di.reassigned_val = reassigned_val;
        di.construction = construction;
        di.resource = resource;
        di.constructed = constructed;
        di.temporary = temporary;
        di.stores_nothing = stores_nothing;
        di.let_else = let_else;
        di.staged_result = staged_result;
        di.joined_store = joined_store;
        di.exit_cond = exit_cond;
    }

    /// Stage 4: iterates the boundary's filtered effects, pushes per-effect
    /// `LineKey` checkpoints, and dispatches each `EffectKind` to its stage method.
    fn dot_effects(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let own_key = di.own_key;
        let after_cell = di.after_cell;
        let local = di.local;
        let construction = di.construction;
        let resource = di.resource;
        let moved_in = di.moved_in;
        let temporary = di.temporary;
        let stores_nothing = di.stores_nothing;
        let let_else = di.let_else;
        let staged_result = di.staged_result;
        let exit_cond = &di.exit_cond;
        let effects = b.effects.iter().filter(|e| !(**e == Fx::Move && moved_in && b.effects.contains(&Fx::Init)))
            .map(|e| if *e == Fx::Move && moved_in { &Fx::Init } else { e })
            .filter(|e| !(stores_nothing && (**e == Fx::Init || staged_result && **e == Fx::Copy || let_else && matches!(e, Fx::Copy | Fx::Borrow))));

        for effect in effects {
            let effect_key = if matches!(effect, Fx::BorrowEnd | Fx::HoldEnd) {
                // (txp2: not by an end stated only as the lender's containing
                // column, `lender_ends`: those keep their own point, and the
                // mark's other ends where they were.)
                b.ends.iter().filter(|i| !b.lender_ends.contains(i)).map(|&i| self.key_at(self.body.model.ends[i].occurrence.at, 1)).min()
                    .or_else(|| b.ends.iter().map(|&i| self.key_at(self.body.model.ends[i].occurrence.at, 1)).min())
                    .or(own_key.map(|(x, y, _)| (x, y, 1)))
            } else {
                b.occurrences.iter().find(|o| o.id.role == *effect).map(|o| self.key_at(o.id.occurrence.at, 0)).or(own_key)
            };
            ds.checkpoints.push((ds.lines.len(), effect_key));
            if *effect == Fx::Init { ds.lines.extend(self.param_arrival_line(b)); }
            match effect {
                Fx::Borrow | Fx::BorrowEnd if !b.loans.is_empty() && b.loans.iter().all(|&l| self.table.loan(self.body.function, l)
                    .is_some_and(|i| i.through_raw && i.lender_local.is_some_and(|x| self.place.locals.contains(&x)))) => {
                    for info in b.loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)) {
                        let mutable = LoanKind::from(info.kind).exclusive();
                        let lender = styled_name_html(&info.lender);
                        let call = info.to_call.as_deref().map(|c| styled_name_html(c.rsplit("::").next().unwrap_or(c)));
                        let text = if *effect == Fx::Borrow {
                            let how = if mutable { "mutably" } else { "immutably" };
                            let by = call.as_ref().map_or(String::new(), |c| format!(" by {c}"));
                            format!("{lender} is {how} borrowed{by} through the raw pointer {n}; {n} itself isn't borrowed")
                        } else {
                            format!("The borrow of {lender} ends here")
                        };
                        let event = match (*effect == Fx::Borrow, mutable) {
                            (true, true) => "mutable_lend", (true, false) => "static_lend",
                            (false, true) => "mutable_reacquire", (false, false) => "static_reacquire",
                        };
                        if !ds.events.contains(&event) { ds.events.push(event); }
                        if !ds.lines.contains(&text) { ds.lines.push(text); }
                        // (Why it ends here: the call returned, the holder's
                        // last use, REL.C3's clauses.)
                        if *effect == Fx::BorrowEnd {
                            for end in b.ends.iter().map(|&i| &self.body.model.ends[i]).filter(|e| e.loan == info.loan) {
                                for why in &end.why {
                                    if let Some((line, kind)) = end_why_stmt(self.body, self.table, why, end, &self.body.model.sites.places[self.place.place_ix.0 as usize].typed, b.row) {
                                        if !ds.lines.contains(&line) {
                                            push_meta(&mut ds.lines, &mut ds.metas, line, LineMeta::kind(kind));
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                // TEMP: a compiler temporary's own place, from its MIR facts:
                // its creation, the moves out of it, its destructor.
                Fx::Init if temporary.is_some() => {
                    ds.events.push("acquire");
                    ds.lines.push(self.temporary_init_line(temporary.expect("guarded")));
                }
                Fx::Move if temporary.is_some() => {
                    let moved = self.temporary_move_lines(temporary.expect("guarded"), b);
                    if !moved.is_empty() { ds.events.push("move"); }
                    ds.lines.extend(moved);
                }
                Fx::TempDrop if temporary.is_some() => {
                    // (Its exit's condition qualifies the dot's lines below.)
                    if let Some(dropped) = self.temporary_drop_lines(b, exit_cond.is_some()) {
                        ds.events.push("temporary_drop");
                        // D42: a temporary that holds a resource needing drop gets
                        // the drop marker, as rv3 drew it.
                        if !dropped.is_empty() && self.value_type(self.column_key().local()).is_some_and(|t| t.needs_drop) { ds.draw_drop = true; }
                        if dropped.is_empty() { ds.lines.push("The temporary value is dropped here".to_owned()); }
                        for line in dropped {
                            push_meta(&mut ds.lines, &mut ds.metas, line, LineMeta { temp_dropped_by_creator: true, ..Default::default() });
                        }
                    }
                }
                // S2: a store into the binding's slot before its `let`
                // finishes: the initializer's value, not yet the binding's.
                // (Before the binding exists nothing moves or copies out of
                // it: a copy or move here is the staged value's receipt too.)
                Fx::Init | Fx::Copy | Fx::Move if b.staged.is_some() => {
                    if ds.events.contains(&"staged_init") { continue; }
                    let staged = b.staged.expect("guarded");
                    ds.events.push("staged_init");
                    // (A reference says what the staged value borrows.)
                    // (The closure called, as written: the result record's
                    // callable at this store.)
                    // (Only a store of the call's own result is that result:
                    // `Some(c())` stored is a Some value, not what c returns.)
                    let result = b.at.and_then(|at| self.closure_result_at(at, name));
                    let call = result.and_then(|r| r.callable.clone()).map_or_else(|| "the closure call".to_owned(), |c| styled_name_html(&c));
                    // (A new aggregate whose every operand is named says
                    // what it holds itself.)
                    let built = construction.filter(|c| c.parts.iter().all(crate::facts::draw_model::transfers::Part::named))
                        .map(|c| if resource { format!("owns a resource: {}", construction_value(resource, c)) }
                            else { format!("is {}", construction_value(resource, c)) });
                    let holds = built.or_else(|| staged_holds(self.table, self.body.function, self.rap, after_cell,
                        construction.is_none() && stored_only_when_present(self.place, &b.leg, b.row)))
                        .or_else(|| result.is_some().then(||
                            if self.binding_value(local).0 == Some("owns a resource") { format!("is the resource {call} returns") }
                            else { format!("is the value {call} returns") }));
                    // (A reference with no borrow here, a literal's: what it refers to.)
                    let refers = reference_lenders_at(self.body, self.table, self.place, self.rap, &b.leg, b.row, self.cols).filter(|_| self.rap.is_ref())
                        .map(|ls| format!("is a {} reference to {}", if self.rap.is_mutref() { "mutable" } else { "shared" }, ls.into_iter().collect::<Vec<_>>().join(" or ")));
                    let what = refers.as_deref().or(holds.as_deref()).or(self.binding_value(local).0);
                    let component = self.column_key().places.iter().any(|p| !p.projection.is_empty());
                    if let Some(description) = what.filter(|_| self.rap.conditional_payload()
                        && staged.init == crate::facts::draw_model::LetInit::Loop && !component
                        && staged_pattern(self.body, staged).is_none() && construction.is_some())
                    {
                        ds.lines.push(format!("The loop's value {description}. {n} is initialized with it when the loop ends"));
                    } else {
                        ds.lines.push(self.staged_ref_line(b, staged).filter(|_| self.rap.is_ref())
                            .unwrap_or_else(|| hm::staged_binding_value(name, staged_pattern(self.body, staged), what, staged.init, component)));
                    }
                }
                // D13: a value the desugaring hands over (the loop's next
                // item, a closure call's result) is stated as the written
                // construct's.
                Fx::Init if matches!(self.init_protocol(b.row), Some(Protocol::ForLoop | Protocol::Call))
                    || b.structure == "fn_entry" || b.structure == "fn_entry_field" || self.rap.is_closure() => {
                    self.dot_effect_init_special(di, ds);
                }
                Fx::Init => {
                    let first = ds.lines.len();
                    self.dot_effect_init_value(di, ds);
                    let subject = match self.column_key().places {
                        [place] => text_claims::Binding::fields(place).map(|path| (place.local, path)),
                        _ => None,
                    };
                    if let (Some(at), Some((l, path))) = (b.at, subject) {
                        let (_, wording) = self.binding_value(Some(l));
                        for i in first..ds.lines.len() {
                            if !self.rap.is_ref() && (ds.lines[i] == wording
                                || b.reassigned_value && ds.lines[i] == hm::event_dot_copyable_assign(di.name)) {
                                ds.metas.resize_with(ds.metas.len().max(i + 1), LineMeta::default);
                                ds.metas[i].loan_token(text_claims::Binding::Install(at, path.clone()).token(self.body, l, di.name));
                            }
                        }
                    }
                }
                Fx::Move => {
                    let first = ds.lines.len();
                    self.dot_effect_move(di, ds);
                    self.tag_transfer(di, ds, first, false);
                }
                Fx::Copy => {
                    let first = ds.lines.len();
                    self.dot_effect_copy(di, ds);
                    self.tag_transfer(di, ds, first, true);
                }
                Fx::Borrow => self.dot_effect_borrow(di, ds),
                Fx::BorrowEnd | Fx::HoldEnd => self.dot_effect_borrow_end(di, ds, effect),
                Fx::Repoint => {
                    ds.events.push("acquire");
                    let same_loan = di.before_cell.zip(di.after_cell).is_some_and(|(old, new)|
                        !old.holds.is_empty() && old.holds == new.holds);
                    if ds.lines.contains(&format!("{n} is assigned a new reference")) { continue; }
                    ds.lines.push(if !same_loan && di.before.is_some_and(|p| p.init == "own") {
                        format!("{n} is given another reference")
                    } else {
                        format!("{n} is assigned a reference")
                    });
                }
                Fx::Drop => self.dot_effect_drop(di, ds),
                Fx::ScopeEnd | Fx::StorageDead => {}
                Fx::ValueTransfer => { ds.events.push("value_transfer"); }
                Fx::TempDrop => { ds.events.push("temporary_drop"); ds.lines.push("The temporary value is dropped here".to_owned()); }
            }
        }
    }

    /// Stage 4a: handles `Fx::Init` for protocol initializers (`for`-loop, call),
    /// function entry parameters/fields, and closures.
    fn dot_effect_init_special(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let local = di.local;
        let after_cell = di.after_cell;
        let destination_copy = di.destination_copy;
        let constructed = &di.constructed;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        match Fx::Init {
            Fx::Init if matches!(self.init_protocol(b.row), Some(Protocol::ForLoop | Protocol::Call)) => {
                events.push("acquire");
                let resource = self.value_type(local).is_some_and(|ty| ty.resource);
                // (The closure called, as written: the result record's
                // callable at this store.)
                // (Only a store of the call's own result is that result:
                // `Some(c())` stored is a Some value, not what c returns.)
                let result = b.at.and_then(|at| self.closure_result_at(at, name));
                // (A value built around the call's result is not that
                // result: st2's construction sentence says what it holds.)
                if let Some((line, meta)) = constructed.clone().filter(|_| result.is_none() && self.init_protocol(b.row) == Some(Protocol::Call)) {
                    push_meta(lines, metas, line, meta);
                    return;
                }
                match (self.init_protocol(b.row), result) {
                    (Some(Protocol::ForLoop), _) => {
                        lines.push(format!("Each pass of the `for` loop gives {n} the iterator's next item"));
                        if resource {
                            push_meta(lines, metas, hm::event_dot_acquire(name), LineMeta::acquire(AcquireKind::Plain { subject: name.to_owned() }));
                        }
                    }
                    (_, Some(result)) => {
                        let call = result.callable.as_ref().map_or_else(|| "the closure call".to_owned(), |c| styled_name_html(c));
                        lines.push(if resource { format!("{n} acquires ownership of the resource {call} returns") }
                            else { format!("{n} is given the value {call} returns") });
                    }
                    _ => {
                        let (bv_kind, bv_line) = self.binding_value(local);
                        if bv_kind == Some("owns a resource") {
                            push_meta(lines, metas, bv_line, LineMeta::acquire(AcquireKind::Plain { subject: name.to_owned() }));
                        } else {
                            lines.push(bv_line);
                        }
                        // (A part of the new value is the call's result:
                        // `Some((|| 7)())`.)
                        let at = b.at;
                        if let Some(r) = self.body.model.arrow_records.iter().find(|r| r.from_protocol == Some("closure-call") && r.destination_part.is_some()
                            && at.is_some() && (r.at == at || r.result_store == at)
                            && matches!(&r.arrow, Arrow::Move { to, .. } | Arrow::Copy { to, .. } if self.body.model.endpoint_is(to, self.place))) {
                            let call = r.callable.as_ref().map_or_else(|| "the closure call".to_owned(), |c| styled_name_html(c));
                            let how = if r.copy_value == Some(true) { "copied" } else { "moved" };
                            let dest_html = r.destination_part.as_ref().map_or_else(String::new, PlacePhrase::to_html);
                            lines.push(format!("The value {call} returns is {how} into {dest_html}"));
                        }
                    }
                }
            }
            Fx::Init if b.structure == "fn_entry" => {
                events.push("init_ref_param");
                if let Some(l) = local {
                    let token = if self.rap.is_ref() {
                        BorrowPoint::Parameter.token(self.body, l, name, Location::START)
                    } else {
                        text_claims::Binding::Argument.token(self.body, l, name)
                    };
                    metas.resize(lines.len() + 1, LineMeta::default());
                    metas[lines.len()].loan_token(token);
                    metas[lines.len()].signature_note = true;
                }
                lines.push(if self.rap.is_ref() {
                    hm::event_dot_ref_init_from_caller(name, self.rap.is_mutref())
                } else if destination_copy {
                    hm::event_dot_copy_init_from_caller(name)
                } else if self.rap.holds_value() {
                    hm::event_dot_owner_init_from_caller_value(name)
                } else {
                    hm::event_dot_owner_init_from_caller(name)
                });
            }
            Fx::Init if b.structure == "fn_entry_field" => {
                events.push("acquire");
                let param = self.column_key().places.iter().find_map(|p| self.body.model.params.get(p));
                lines.push(if self.rap.is_ref() {
                    hm::event_dot_ref_init_from_caller(name, self.rap.is_mutref())
                } else if let Some(part) = param.filter(|p| !p.whole && !p.copy) {
                    hm::event_dot_param_part_moved_in(name, &part.arg)
                } else if param.is_some_and(|p| p.copy) {
                    hm::event_dot_copy_init_from_caller(name)
                } else {
                    // No argument classification: retain only the known origin.
                    format!("{n} comes from the caller")
                });
            }
            Fx::Init if self.rap.is_closure() => {
                events.push("acquire");
                let from_call_result = |a: &Arrow| matches!(a, Arrow::Move { .. } | Arrow::Copy { .. })
                    && self.body.model.records_of(a).any(|r| r.from_call.is_some() || r.call_result.is_some());
                let mut captures: Vec<(String, &'static str)> = Vec::new();
                for a in self.arrows_at(b.row) {
                    // (lfJ, K16: a call whose result the closure is,
                    // `let g = keep(|| s.len())`, is no capture: the
                    // closure captures only what its body uses.)
                    let call_result = from_call_result(a);
                    let capture = self.body.model.records_of(a).any(|r| r.transfer == "capture");
                    let cap = match a {
                        Arrow::Move { from, to, .. } if self.body.model.endpoint_is(to, self.place) && capture && !call_result => endpoint_shown(&self.body.model, from).map(|f| (f, "moved")),
                        Arrow::Copy { from, to, .. } if self.body.model.endpoint_is(to, self.place) && capture && !call_result => endpoint_shown(&self.body.model, from).map(|f| (f, "copied")),
                        Arrow::Borrow { lender, holder, kind, .. } if self.body.model.endpoint_is(holder, self.place) => {
                            let how = match LoanKind::from_fact(kind) {
                                LoanKind::Mutable => "mutably borrowed",
                                LoanKind::Unique => "uniquely borrowed",
                                _ => "immutably borrowed",
                            };
                            // (lfP: a capture through a reference column,
                            // `|| r.len()`, captures the place `*r`: a
                            // reborrow of what r points to, not r itself.)
                            let lender_word = self.body.model.endpoint_wording(lender);
                            let through = self.body.model.records_of(a).any(|r| r.place_label.as_deref()
                                .is_some_and(|l| l.strip_prefix('*') == Some(lender_word)));
                            if through {
                                let how = match LoanKind::from_fact(kind) {
                                    LoanKind::Mutable => "mutably reborrowed",
                                    LoanKind::Unique => "uniquely borrowed",
                                    _ => "immutably reborrowed",
                                };
                                endpoint_shown(&self.body.model, lender).map(|f| (format!("*{f}"), how))
                            } else {
                                endpoint_shown(&self.body.model, lender).map(|f| (f, how))
                            }
                        }
                        _ => None,
                    };
                    if let Some(c) = cap {
                        if !captures.contains(&c) { captures.push(c); }
                    }
                }
                if self.value_type(local).is_some_and(|ty| ty.resource) {
                    push_meta(lines, metas, hm::event_dot_acquire(name), LineMeta::acquire(AcquireKind::Plain { subject: name.to_owned() }));
                }
                // (lfJ, K16: a closure a call returns, `let g =
                // keep(|| …)`, borrows what the closure passed to that
                // call captured: the loans g holds from here, by lender.)
                let from_call = self.arrows_at(b.row).find_map(|a| match a {
                    Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if self.body.model.endpoint_is(to, self.place) && from_call_result(a) =>
                        endpoint_shown(&self.body.model, from),
                    _ => None,
                });
                let borrows: Vec<String> = after_cell.filter(|_| captures.is_empty() && from_call.is_some())
                    .map(|c| c.holds.iter().filter_map(|&l| self.table.loan(self.body.function, l)).map(|i| {
                        let lender = i.columns.first().and_then(|p| i.place_wording(p)).unwrap_or(&i.lender);
                        let how = match i.kind { FactBorrowKind::Mut => "mutably", FactBorrowKind::Unique => "uniquely", FactBorrowKind::Shared => "immutably" };
                        format!("{} ({how})", styled_name_html(&lender))
                    }).fold(Vec::new(), |mut v, w| { if !v.contains(&w) { v.push(w); } v })).unwrap_or_default();
                match from_call.filter(|_| !borrows.is_empty()) {
                    Some(call) => lines.push(format!("{n} is bound to the closure {} returned, which borrows: {}", styled_name_html(&call), borrows.join(", "))),
                    None => {
                        // (An existing closure value moved or copied in:
                        // a record into this column's places, not a capture.)
                        let places = self.column_key().places;
                        let existing = captures.is_empty() && self.arrows_at(b.row).any(|a|
                            matches!(a, Arrow::Move { .. } | Arrow::Copy { .. })
                                && self.body.model.records_of(a).any(|r| r.transfer != "capture"
                                    && r.to_places.iter().any(|p| places.contains(p))));
                        let retained = self.table.closure_capture_list(self.body.function, places);
                        if existing && !retained.is_empty() {
                            let parts: Vec<_> = retained.iter().map(|(place, how)| format!("{} ({how})", styled_name_html(place))).collect();
                            lines.push(format!("Closure {n} is bound. It retains its captures: {}", parts.join(", ")));
                        } else {
                            lines.push(hm::event_dot_closure_bind_with_captures(name, &captures));
                        }
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    /// Stage 4b: handles `Fx::Init` for reference stores, references, primitives,
    /// copy/plain values, deref writes, and general ownership acquisition/reassignment.
    fn dot_effect_init_value(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let before = di.before;
        let name = di.name;
        let n = &di.n;
        let reference_store = di.reference_store;
        let whole_copy = di.whole_copy;
        let assigned_none = di.assigned_none;
        let before_cell = di.before_cell;
        let after_cell = di.after_cell;
        let assigned_here = di.assigned_here;
        let mut draw_drop = ds.draw_drop;
        let local = di.local;
        let destination_copy = di.destination_copy;
        let deref_write_here = di.deref_write_here;
        let reassigned_val = di.reassigned_val;
        let constructed = &di.constructed;
        let events = &mut ds.events;
        let mut lines = &mut ds.lines;
        let mut metas = &mut ds.metas;
        match Fx::Init {
            Fx::Init if reference_store => { events.push("acquire"); }
            Fx::Init if self.rap.is_ref() => {
                events.push("acquire");
                if b.reassigned_value && before.is_some_and(has_value) {
                    let same_loan = before_cell.zip(after_cell).is_some_and(|(old, new)|
                        !old.holds.is_empty() && old.holds == new.holds);
                    lines.push(if same_loan { format!("{n} is assigned a reference") }
                        else { format!("{n} is assigned a new reference") });
                }
                if !b.effects.contains(&Fx::Borrow) && (!reassigned_val || !before.is_some_and(has_value)) {
                    let pointee_value = self.value_type(local).and_then(|t| t.referent_resource).map(|r| !r);
                    // (A reference to a constant, `"hi"` or a promoted
                    // `&5`, borrows nothing: no loan of a place.)
                    let constant = after_cell.is_some_and(|c| !c.holds.is_empty() && c.holds.iter()
                        .all(|&l| self.table.loan(self.body.function, l).is_some_and(|i| i.is_constant())));
                    // (lfP: a shared reference made from a mutable loan,
                    // `downgrade(&mut s)`'s result: it doesn't immutably
                    // borrow anything; the mutable borrow it relies on
                    // stays live while it is in use, E0502 on reading s.)
                    // (Only where every loan it holds is mutable: a shared
                    // reborrow through a `&mut`, `&r[0]`, does immutably
                    // borrow what r points to.)
                    let downgraded = !self.rap.is_mutref() && after_cell.is_some_and(|c| {
                        let held: Vec<_> = c.holds.iter().filter(|&&l| !self.table.static_data(self.body.function, l))
                            .filter_map(|&l| self.table.loan(self.body.function, l)).collect();
                        !held.is_empty() && held.iter().all(|i| i.kind == FactBorrowKind::Mut)
                    });
                    // (agg3, D83: a reference into a static isn't one to
                    // a constant; the static's own statement on this row
                    // says what it holds, `static_statements`.)
                    let into_static = b.at.is_some_and(|at| self.body.static_reference_stores.contains_key(&at));
                    if constant && into_static { return; }
                    let (line, kind) = match pointee_value {
                        _ if constant => (format!("{n} holds a {} reference to a constant; no variable is borrowed",
                            if self.rap.is_mutref() { "mutable" } else { "shared" }), StmtKind::Plain),
                        _ if downgraded => (format!("{n} holds a shared reference that relies on a mutable borrow; the borrow checker keeps that mutable borrow live while {n} is in use"),
                            StmtKind::Plain),
                        Some(value) if self.rap.is_mutref() => (hm::event_dot_mut_borrow(name, value),
                            StmtKind::RefBorrows { holder: name.clone(), mutable: true, target_plain: if value { "a value" } else { "a resource" }.to_owned(), generic: true }),
                        Some(value) => (hm::event_dot_static_borrow(name, value),
                            StmtKind::RefBorrows { holder: name.clone(), mutable: false, target_plain: if value { "a value" } else { "a resource" }.to_owned(), generic: true }),
                        None => (format!("{n} holds a reference"), StmtKind::Plain),
                    };
                    let mut meta = LineMeta::kind(kind);
                    if matches!(meta.kind, StmtKind::RefBorrows { generic: true, .. }) {
                        if let (Some(l), Some(cell)) = (local, after_cell) {
                            if cell.holds.len() == 1 {
                                let k = *cell.holds.iter().next().unwrap();
                                if let Some(at) = self.table.loan(self.body.function, k).and_then(|i| i.issue) {
                                    meta.loan_token(BorrowPoint::Issue(k).token(self.body, l, name, at));
                                }
                            }
                        }
                    }
                    push_meta(lines, metas, line, meta);
                }
            }
            Fx::Init if after_cell.is_some_and(|c| c.holder_type != Some(crate::facts::schema::HolderType::Primitive)
                && (self.rap.holds_borrow() || c.option_ref_copy().is_some())) => {
                events.push("acquire");
                if let Some(cell) = after_cell {
                    if b.reassigned_value {
                        lines.push(format!("{n} is assigned a new value"));
                    }
                    if let Some((line, meta)) = constructed.clone() {
                        push_meta(lines, metas, line, meta);
                    }
                    lines.push(titles::model_holder_title(
                        self.rap,
                        self.table,
                        self.body.function,
                        cell,
                        self.cols,
                        false,
                    ));
                }
            }
            Fx::Init if destination_copy || self.rap.holds_value() => {
                events.push("acquire");
                let from = self.arrows_at(b.row).find_map(|a| match a {
                    Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } if self.body.model.endpoint_is(to, self.place) => {
                        let f = endpoint_shown(&self.body.model, from)?;
                        self.body.model.records_of(a).any(|r| r.from_places.iter().any(|p| self.body.model.place_at(p).is_some())).then_some(f)
                    }
                    _ => None,
                });
                // (A store into a part of the place, `grid[1][0] = 7` or
                // `*p = 2`, gives that part a new value, not the place.)
                let union_write = b.at.is_some_and(|at| self.body.model.union_writes.contains(&at));
                if let Some(part) = b.assigned_part.as_deref().filter(|_| !b.reassigned_value && before.is_some_and(has_value)) {
                    lines.push(if union_write { union_field_assigned_title(name, part) } else { part_assigned_title(name, part) });
                } else if reassigned_val && before.is_some_and(has_value) && (self.rap.is_copy_owner() || assigned_here || b.reassigned_value) {
                    let text = match from {
                        Some(f) if destination_copy && whole_copy => hm::event_dot_copyable_assign_copy(name, &f),
                        _ => hm::event_dot_copyable_assign(name),
                    };
                    let meta = if self.rap.drops_nothing() { LineMeta::default() }
                        else { LineMeta::acquire(AcquireKind::Plain { subject: name.to_owned() }) };
                    push_meta(lines, metas, text, meta);
                } else if let Some((line, meta)) = constructed.clone() {
                    push_meta(lines, metas, line, meta);
                } else {
                    let copyable = destination_copy;
                    let line = if copyable { hm::event_dot_acquire_copyable(name) } else { hm::event_dot_acquire_value(name) };
                    match self.parent_receipt(b) {
                        Some(source) => lines.push(format!("{line}, part of {source}")),
                        None => push_meta(lines, metas, line, LineMeta::kind(if copyable { StmtKind::BoundCopyable { holder: name.clone() } } else { StmtKind::Plain })),
                    }
                }
            }
            Fx::Init if deref_write_here => {
                events.push("acquire");
                let star = format!("*{name}");
                let maybe = before_cell.and_then(|c| {
                    let p = c.parts.as_ref()?;
                    if p.moved.contains(&star) {
                        None
                    } else if p.maybe.contains(&star) {
                        Some((false, true))
                    } else {
                        None
                    }
                });
                let was_empty = before_cell.is_some_and(|c| {
                    c.parts.as_ref().is_some_and(|p| p.moved.contains(&star) || p.maybe.contains(&star))
                });
                // (What the store drops is what drop elaboration drops
                // there, its at-reassign drop records: nothing, where
                // the parts that need it were moved out.)
                let reassign_drops: Vec<_> = self.place.boundaries.iter().filter(|o| o.row == b.row && o.leg == b.leg)
                    .flat_map(|o| &o.drops).filter(|d| d.at_reassign && d.how != DropHow::NothingToDrop).collect();
                let moved_parts: Vec<String> = before_cell.and_then(|c| c.parts.as_ref())
                    .map(|p| p.moved.iter().filter(|m| m.trim_start_matches('*').starts_with(name.as_str()) && m.trim_start_matches('*') != name.as_str())
                        .map(|m| m.trim_start_matches('*').to_owned()).collect()).unwrap_or_default();
                if was_empty {
                    lines.push(hm::event_dot_box_contents_write_after_move(&star, None, maybe));
                } else if reassign_drops.is_empty() && !moved_parts.is_empty() {
                    events.push("reassign_no_drop");
                    let moved: Vec<String> = moved_parts.iter().map(|m| styled_name_html(m)).collect();
                    lines.push(format!("{} is given a new value. Its previous {} {} moved out earlier. The previous value needs no further drop at this store",
                        styled_name_html(&star), moved.join(" and "), if moved.len() > 1 { "were" } else { "was" }));
                } else if reassign_drops.iter().any(|d| matches!(d.how, DropHow::DropsRest | DropHow::DropsIfInit)) {
                    // lfJ (K15): parts of the old value may have been
                    // moved out on a path into the store (drop
                    // elaboration drops the rest, or a flag decides): only
                    // the initialized parts are dropped, never "the old
                    // value" as a whole.
                    events.push("owner_drop_at_reassign");
                    let flag = if reassign_drops.iter().any(|d| d.flag || d.how == DropHow::DropsIfInit) {
                        " A runtime drop flag tracks which parts still need to be dropped."
                    } else { "" };
                    let written = self.body.deref_writes.get(&(name.to_owned(), b.row)).cloned().unwrap_or_else(|| star.clone());
                    let (lead, _) = hm::reassign_lead(&written, assigned_none);
                    push_meta(&mut lines, &mut metas,
                        format!("{lead}. Rust drops the initialized parts of its previous value.{flag}"),
                        LineMeta::acquire(AcquireKind::Reassign { subject: written }));
                } else if reassign_drops.is_empty() {
                    // (lfN, R8: the store drops nothing, drop elaboration's
                    // records say, though the contents were there before
                    // the row: they were moved out on it first, `*b = *b`.
                    // agg1: only where a move out of *b is drawn on the
                    // row; `*b += 1` on a Box<i32> copies the old value,
                    // and an i32 needs no drop.)
                    let written = styled_name_html(&self.body.deref_writes.get(&(name.to_owned(), b.row)).cloned().unwrap_or_else(|| star.clone()));
                    let moved_out = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { from, .. } if self.body.model.endpoint_is_deref_of(from, self.place)));
                    lines.push(if moved_out {
                        format!("A value is stored at {written}. Its previous contents were moved out first on this row, so nothing is dropped")
                    } else {
                        format!("A value is stored at {written}. Its old value needs no drop, so nothing is dropped")
                    });
                } else {
                    events.push("owner_drop_at_reassign");
                    if before.is_some_and(|p| p.init == "own" && !p.partial) { draw_drop = true; }
                    lines.push(self.box_payload_overwrite(name, b.row));
                }
            }
            Fx::Init => {
                events.push("acquire");
                // agg5 (#1253): a staged transfer into a place that held a
                // value before the row, `(x, n) = 'blk: { … (t, 2) }`: the
                // value being prepared takes it here; the place itself
                // is assigned only where its statement finishes, its own
                // later store (never "x acquires ownership" here).
                // Match the staged transfer to this boundary's MIR location/leg
                // so two arms on one row (`if c { break a; } else { break b; }`)
                // each name their own source rather than merging onto the first.
                let base_staged = |t: &&crate::facts::draw_model::transfers::Transfer| {
                    t.staged && t.row == b.row && matches!(t.how, "move" | "copy")
                        // (Its final store is into this column's place.)
                        && t.proof.store.as_ref().is_some_and(|p| self.column_key().places.contains(p))
                };
                let staged_from = self.body.model.transfers.iter()
                    .find(|t| base_staged(t) && (b.leg.is_empty() || t.leg == b.leg)
                        && (b.at.is_some_and(|at| t.at == at || t.proof.read == Some(at))
                            || b.occurrences.iter().any(|o| t.at == o.id.occurrence.at || t.proof.read == Some(o.id.occurrence.at))))
                    .or_else(|| self.body.model.transfers.iter().find(|t| base_staged(t) && (b.leg.is_empty() || t.leg == b.leg)))
                    .or_else(|| self.body.model.transfers.iter().find(base_staged))
                    .filter(|_| before.is_some_and(has_value));
                // (The place's next own store, where the statement
                // finishes; none of this where that is on this row.)
                let assigned_at = self.place.boundaries.iter().filter(|o| o.effects.contains(&Fx::Init) && o.staged.is_none()
                        && match (self.body.model.boundary_pos(b), self.body.model.boundary_pos(o)) {
                            (Some(bp), Some(op)) => self.body.model.exec_order.can_reach(bp, op),
                            _ => o.row >= b.row,
                        })
                    .min_by_key(|o| (self.body.model.boundary_pos(o).map_or(crate::facts::draw_model::exec::ExecKey::MAX, |p| self.body.model.exec_order.key(p)), o.row))
                    .map(|o| o.row)
                    .filter(|&at| at != b.row);
                if let (Some(t), Some(_)) = (staged_from, assigned_at) {
                    // (A described source, "field 0 of the value returned
                    // by pair", is named as is; a place by its value.)
                    // (`t.source` is already as the student writes it, S1.)
                    let source = t.source.clone();
                    let what = if source.contains(' ') { styled_name_html(&source) }
                        else { format!("{}'s {}", styled_name_html(&source), if t.how == "copy" { "value" } else { "resource" }) };
                    lines.push(format!("The value being prepared for {n} takes {what}; {n} is assigned it when the assignment finishes"));
                    return;
                }
                // (txfix14: a store into a union's field gives the union
                // no new resource: it overwrites its contents in place.)
                if let Some(part) = b.assigned_part.as_deref().filter(|_| !b.reassigned_value && before.is_some_and(has_value)
                    && b.at.is_some_and(|at| self.body.model.union_writes.contains(&at))) {
                    lines.push(union_field_assigned_title(name, part));
                } else if let Some((line, meta)) = constructed.clone() {
                    push_meta(lines, metas, line, meta);
                } else if let Some(t) = self.body.model.transfer_inventory.iter().find(|t| t.runs && t.how == "move"
                    && t.to == *name && t.from.starts_with('(')
                    && matches!(&t.id.slot, crate::facts::draw_model::EffectSlot::Place(p)
                        if self.body.model.place_wording(&PlaceId::local(p.local)).is_none())
                    && self.body.let_else_stores.iter().any(|s| self.place.locals.contains(&s.local)
                        && s.at == t.id.occurrence.at && s.row == b.row))
                    .and_then(|t| temporary_lender_words(&t.from)) {
                    lines.push(format!("{} moved from {t}", hm::event_dot_acquire(name)));
                } else if let Some(source) = self.parent_receipt(b) {
                    lines.push(format!("{}, part of {source}", hm::event_dot_acquire(name)));
                } else {
                    push_meta(lines, metas, hm::event_dot_acquire(name), LineMeta::acquire(AcquireKind::Plain { subject: name.to_owned() }));
                }
            }
            // A receipt attached to a reference store changes its
            // referent. It does not move the reference itself.
            _ => unreachable!(),
        }
        ds.draw_drop = draw_drop;
    }

    /// Stage 4c: handles `Fx::Move` (part moves, whole moves, deref/box/projected moves,
    /// and move-to-call / move-to-return clauses).
    fn tag_transfer(&self, di: &DotInput<'a>, ds: &mut DotState, first: usize, copy: bool) {
        let (Some(l), Some(at)) = (di.local, di.b.at) else {
            return;
        };
        let flow = &self.body.flow;
        let m=&self.body.model;
        for i in first..ds.lines.len() {
            let line=&ds.lines[i];
            let n=&di.n;
            // Keep the value, recipient and any claim of destruction
            // together. The operand checker must prove all of them.
            if !copy && !self.rap.is_ref()
                && (line.starts_with(&format!("{n}'s {} is moved ", di.res)) || line.starts_with(&format!("Part of {n}'s ")))
                && matches!(self.column_key().places, [p] if p.local == l && p.projection.is_empty())
            {
                ds.metas.resize_with(ds.metas.len().max(i + 1), LineMeta::default);
                ds.metas[i].loan_token(text_claims::Binding::Consume(at).token(self.body, l, di.name));
            }
            let mut marks=vec![at];
            let pred = if copy && line == &hm::event_dot_copy_to(di.name) {
                let mut places=self.column_key().places.iter().filter(|p|p.local==l);
                let Some(from)=places.next() else {continue};
                if places.next().is_some() {continue}
                let from=if from.projection.is_empty() {
                    if let Some(read)=flow.projected_copy(at,l) {
                        ds.lines[i]=format!("A value reached through {n} is copied");
                        read
                    } else {from}
                } else {from};
                // On a row with several exits, a later test need
                // not execute. Its dominating switch edge decides.
                if let Some(leg) = self.body.required_arms.get(&at.block)
                    .filter(|_| di.b.leg.is_empty() && self.body.exits.contains_key(&di.b.row)) {
                    let same_row = Leg(leg.0.iter().filter(|(branch, _)|
                        m.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(di.b.row))).cloned().collect());
                    if let Some(q) = path_qualifier(self.body, &same_row) {
                        ds.metas.resize(ds.metas.len().max(i + 1), LineMeta::default());
                        ds.metas[i].qualifiers.push(q);
                    }
                }
                FlowClaim::Copied {from:from.clone(), to:None, callee:None}
            } else if !copy {
                let mut records = m.arrow_records.iter().filter(|r| r.at==Some(at) &&
                    matches!(&r.arrow,Arrow::Move{from,..} if from.place().is_some_and(|p| p.local==l)));
                let Some(r)=records.next() else {continue};
                let Arrow::Move{from,to,..}=&r.arrow else {continue};
                let Some(src)=from.place() else {continue};
                if line.ends_with(" is moved into the `for` loop's iterator") {
                    let Some(call)=to.call_at() else {continue};
                    if flow.local_iter.contains(&call) {
                        ds.lines[i]=format!("{n}'s {} is moved into the call to `into_iter` for the `for` loop",di.res);
                    }
                    marks=vec![call];
                    FlowClaim::IteratorInput{call:flow_point(call)}
                } else if line.starts_with(&format!("Part of {n}'s ")) && line.contains(" is moved to ") {
                    let Some(call)=to.call_at() else {continue};
                    let aggregate=flow.aggregate_move(at,src);
                    if aggregate {
                        let Some((part,_))=line.split_once(" is moved to ") else {continue};
                        ds.lines[i]=format!("{part} is moved out to build an argument");
                    } else {marks=vec![call];}
                    FlowClaim::Moved{from:src.clone(),to:None,part:true,callee:(!aggregate).then(||flow_point(call))}
                } else if line.starts_with(&format!("{n}'s ")) && line.contains(" is moved to ") {
                    let Some(place)=to.place().filter(|p|!p.projection.is_empty()) else {continue};
                    marks=flow.defs(place.local).collect();
                    if marks.len()!=1 {marks=r.destination_stores.clone();}
                    let reborrow=matches!(marks.as_slice(),[store] if flow.payload_reborrow(*store,src));
                    if reborrow {
                        let Some((_,dest))=line.split_once(" is moved to ") else {continue};
                        let dest=dest.split_once(" (not the ").map_or(dest,|x|x.0);
                        ds.lines[i]=payload_move(n, dest);
                    }
                    FlowClaim::StoredInto{from:src.clone(),place:place.clone(),copy:false,reborrow}
                } else {continue}
            } else {continue};
            let Some(reg)=&self.body.claims else {continue};
            ds.metas.resize(ds.lines.len(),LineMeta::default());
            ds.metas[i].loan_token(reg.flow(m,pred,l,marks,di.n.clone(),&di.b.leg));
        }
    }

    fn dot_effect_move(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let res = di.res;
        let reference_receipt = di.reference_receipt;
        let after_cell = di.after_cell;
        let proj_moves = &di.proj_moves[..];
        let projected_move = di.projected_move;
        let has_whole_move_out = di.has_whole_move_out;
        let is_projected_move_arrow = |a: &Arrow| self.is_projected_move_arrow(a);
        let mine = |a: &&Arrow| self.mine_arrow(a);
        let exit_cond = &di.exit_cond;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        match Fx::Move {
            Fx::Move if reference_receipt => {}
            // (tr3: a part with no column of its own moved out,
            // `drop(b.inner.y)`: named as the source writes it.)
            Fx::Move if self.part.borrow().is_some() => {
                let (part, part_phrase) = self.part.borrow().clone().unwrap();
                let moved = self.arrows_at(b.row).filter(|a| matches!(a, Arrow::Move { from, .. } if self.body.model.endpoint_wording(from) == part)).collect::<Vec<_>>();
                let Some(Arrow::Move { from, to, .. }) = moved.first() else { return };
                events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" });
                // (Its column keeps the rest: never worded as the whole moved.)
                let what = format!("Part of {n}'s {res} ({})", part_phrase.to_html());
                let called_as_fn = protocol_of_endpoint(self.body, to) == Some(Protocol::Call)
                    && to.call_at().and_then(|cat| self.body.model.calls.get(&cat))
                        .and_then(|c| c.callable_place.as_ref())
                        .is_some_and(|cp| from.place() == Some(cp));
                let argument = self.body.model.records_of(moved[0]).find_map(|r| self.argument_part(r));
                lines.push(if let Some(dest) = argument {
                    format!("{what} is moved to {}", dest.to_html())
                } else if called_as_fn {
                    format!("{what} is moved into the call {} and consumed", styled_name_html(&format!("{}()", part_phrase.to_plain())))
                } else {
                    match endpoint_destination(&self.body.model, to).as_deref() {
                        Some("drop") | Some("std::mem::drop") => format!("{what} is moved into drop, which drops it"),
                        // (D22: not `into_iter`, the call the loop makes;
                        // except for a local `IntoIterator` impl whose body may
                        // drop `self` rather than storing it in the iterator.)
                        Some(_) if self.into_loop_endpoint(b.row, to) => {
                            let local_iter = to.call_at().is_some_and(|c| self.body.flow.local_iter.contains(&c))
                                || self.body.model.records_of(moved[0]).any(|r| r.at.is_some_and(|c| self.body.flow.local_iter.contains(&c)));
                            if local_iter {
                                format!("{what} is moved into the call to `into_iter` for the `for` loop")
                            } else {
                                format!("{what} is moved into {}", hm::LOOP_ITERATOR_HOLDER)
                            }
                        }
                        Some(t) if self.body.model.records_of(moved[0]).any(|r| r.preparing) =>
                            format!("{what} is moved into the value being prepared for {}", styled_name_html(t)),
                        Some(t) => format!("{what} is moved to {}", styled_name_html(t)),
                        None => format!("{what} is moved out"),
                    }
                });
            }
            Fx::Move => {
                events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" });
                // A copied sibling is not a whole-value move. Keep this
                // distinction local to the transfer wording: a row's
                // coalesced transfers do not decide drops on other exits.
                let moves_whole = self.arrows_at(b.row).any(|a|
                    matches!(a, Arrow::Move { from, .. } | Arrow::Return { from, .. } if self.body.model.endpoint_is(from, self.place))
                        && !is_projected_move_arrow(a));
                if let Some((raw_dest, passed, dropped)) = self.body.teaching.captures.get(&(name.clone(), b.row)) {
                    let dest = styled_name_html(raw_dest);
                    let dest = if *passed { format!("the closure passed to {dest}") }
                        else if raw_dest.starts_with('(') { format!("the closure {dest}") }
                        else { format!("closure {dest}") };
                    // (bkfix3, c13_04: every drop is stated. The closure
                    // owns the value now, and drops it.)
                    use crate::facts::teaching::CapturedDrop;
                    let drop = match dropped {
                        _ if self.rap.is_ref() => String::new(),
                        Some(CapturedDrop::OnSpawnedThread) => format!(". The closure owns it now: {} runs the closure on a new thread, where {n}'s {res} is dropped when the closure finishes", styled_name_html(raw_dest)),
                        Some(CapturedDrop::WithClosure) => format!(". The closure owns it now, so {n}'s {res} is dropped when the closure is dropped"),
                        None => String::new(),
                    };
                    lines.push(if self.rap.is_ref() {
                        let how = if self.rap.is_mutref() { "mutable" } else { "shared" };
                        format!("{n}'s {how} reference is moved into {dest}; the data it points to is not moved")
                    } else { format!("{n}'s {res} is moved into {dest}{drop}") });
                } else if let Some((fates, timing)) = self.body.teaching.calls.get(&(name.clone(), b.row)) {
                    lines.push(hm::event_dot_closure_call_once(name, Some(fates), *timing));
                } else if self.body.teaching.never_calls.contains(&(name.clone(), b.row)) {
                    lines.push(hm::event_dot_closure_call_once(name, None, crate::svg_generator::data::CallTiming::Never));
                } else if !proj_moves.is_empty() && !moves_whole {
                    for (field, dest, ty, called_as_fn, argument_part) in proj_moves {
                        let f_html = field.to_html();
                        let field_plain = field.to_plain();
                        // (The parent's noun names the whole; the moved
                        // part's own MIR type, when it has a column, says
                        // whether dropping it frees nothing.)
                        let part_value = ty.is_some_and(|t| !t.resource);
                        let part = format!("Part of {n}'s {res} ({f_html})");
                        // (G1: an element MIR names exactly, `a[0][0]`, is
                        // named as the moved value.)
                        let element = !field.is_prose() && field_plain.contains('[') && !field_plain.contains("[_]");
                        let line = if *called_as_fn {
                            format!("{part} is moved into the call {} and consumed", styled_name_html(&format!("{field_plain}()")))
                        } else if let Some(argument) = argument_part {
                            format!("{part} is moved to {}", argument.to_html())
                        } else {
                            match dest.as_deref() {
                                Some(to) if element && !matches!(to, "drop" | "std::mem::drop" | "<return>") => {
                                    let noun = if part_value { "value" } else { "resource" };
                                    format!("{f_html}'s {noun} is moved to {} (part of {n}'s {res})", styled_name_html(to))
                                }
                                Some("drop") | Some("std::mem::drop") => hm::event_dot_move_to_drop(&field_plain, &"drop".to_owned(), part_value, &hm::DropNote::default()),
                                Some("<return>") => format!("{part} is moved to the caller"),
                                Some(to) => format!("{part} is moved to {}", styled_name_html(to)),
                                _ => format!("{part} is moved out"),
                            }
                        };
                        lines.push(self.with_move_condition(b, &field_plain, line));
                    }
                } else {
                    let exact_transfer = b.at.and_then(|at| {
                        self.body.model.arrow_records.iter().find(|r| r.at.as_ref() == Some(&at)
                            && matches!(&r.arrow, Arrow::Move { from, .. } | Arrow::Return { from, .. } if self.body.model.endpoint_is(from, self.place)))
                    });
                    let fact_move = self.fact_move(b);
                    // (Moved whole with the place it is part of, `drop(value)`
                    // for `value.0.0`: that place and where it went.)
                    let with_parent = fact_move.filter(|i| exact_transfer.is_none() && i.from != *name && i.runs).and_then(|i| {
                        let parent = self.body.model.arrow_records.iter().find(|r| r.effect.as_ref() == Some(&i.id)
                            && matches!(&r.arrow, Arrow::Move { from, .. } | Arrow::Return { from, .. } if self.body.model.endpoint_wording(from) == i.from));
                        // (Where the parent's own dot says it went: into a method
                        // call as written, into an aggregate (`a tuple`), or its
                        // record's destination; else the fact's, where it names a
                        // call or a drawn place.)
                        // (D19: an operator's operand, into the expression as written.)
                        let operator = self.body.operator_moves.get(&i.id.occurrence.at)
                            .or_else(|| parent.and_then(|r| r.at.as_ref()).and_then(|at| self.body.operator_moves.get(at)));
                        let to = match (receiver_call(self.body, parent, &i.from).or_else(|| operator.cloned()), parent) {
                            (Some(call), _) => Some(format!("into {}", styled_name_html(&call))),
                            (None, Some(r)) if r.destination_label.is_some() => r.destination_label.as_ref().map(|p| format!("to {}", p.to_html())),
                            (None, Some(r)) => match &r.arrow {
                                Arrow::Return { .. } => Some("the caller".to_owned()),
                                Arrow::Move { to, .. } => endpoint_destination(&self.body.model, to),
                                _ => None,
                            },
                            (None, None) => self.fact_destination(i),
                        }?;
                        Some((i.from.clone(), match to.as_str() {
                            "the caller" => to,
                            "drop" | "std::mem::drop" if parent.is_some_and(|r| matches!(&r.arrow, Arrow::Move { to, .. }
                                if to.call_at().is_some_and(|at| self.body.flow.mem_drop.contains(&at)))) => to,
                            _ if to.starts_with("into ") || to.starts_with("to ") => to,
                            _ => format!("to {}", styled_name_html(&to)),
                        }))
                    });
                    let aggregate_phrase = exact_transfer.and_then(|r| r.destination_label.clone());
                    let aggregate = aggregate_phrase.as_ref().map(PlacePhrase::to_plain);
                    let exact_destination_phrase = exact_transfer.and_then(|r| match &r.arrow {
                        Arrow::Return { .. } => Some(PlacePhrase::plain("the caller")),
                        Arrow::Move { to, .. } => aggregate_phrase.clone().or_else(|| endpoint_destination_phrase(&self.body.model, to)),
                        _ => None,
                    });
                    let exact_destination = exact_destination_phrase.as_ref().map(PlacePhrase::to_plain);
                    // (The move this boundary makes, at its own MIR
                    // location, first: `take(s)` and `drop(s)` in two arms
                    // of one row are two moves, N5.)
                    let row_to = self.arrows_at(b.row).filter(mine).find_map(|a| match a {
                        Arrow::Return { .. } => Some("<return>".to_owned()),
                        Arrow::Move { to, .. } => endpoint_destination(&self.body.model, to),
                        _ => None,
                    });
                    let to = exact_transfer.and_then(|r| match &r.arrow {
                        Arrow::Return { .. } => Some("<return>".to_owned()),
                        Arrow::Move { to, .. } => endpoint_destination(&self.body.model, to),
                        _ => None,
                    }).or_else(|| row_to.clone()).or_else(|| after_cell.and_then(|c| c.why.iter().find_map(|w| match w {
                        Why::Moved { to } => shown(to),
                        _ => None,
                    }))).or(aggregate).or_else(|| fact_move.filter(|i| i.from == *name).and_then(|i| self.fact_destination(i)))
                        .or_else(|| self.macro_or_callee(b.row, AnnKind::Move).map(|(c, _)| c));
                    // (CR48: the destination's call by the occurrence the
                    // move's records reach: the exact transfer's, else the
                    // row's move's.)
                    let exact_to_ep = exact_transfer.and_then(|r| match &r.arrow { Arrow::Move { to, .. } => Some(to), _ => None });
                    let row_to_ep = self.arrows_at(b.row).filter(mine).find_map(|a| match a { Arrow::Move { to, .. } => Some(to), _ => None });
                    let folded_ep = exact_to_ep.or(row_to_ep);
                    let mem_drop = exact_to_ep.and_then(|ep| ep.call_at()).or(b.at)
                        .is_some_and(|at| self.body.flow.mem_drop.contains(&at));
                    let folded = folded_ep.and_then(|ep| protocol_of_endpoint(self.body, ep))
                        .filter(|p| *p != Protocol::Deref
                            && (*p != Protocol::Call || folded_ep.is_some_and(|ep| {
                                match ep.call_at().and_then(|at| self.body.model.calls.get(&at)).and_then(|c| c.callable_place.as_ref()) {
                                    Some(cp) => self.column_key().places.contains(cp),
                                    None => self.body.model.endpoint_wording(ep) == name.as_str(),
                                }
                            })));
                    // (T2: a payload moved out of the place, `(opt as Some).0`,
                    // and where it went.)
                    // (Or a part returned to the caller, `*b` of a Box: the
                    // Box itself stays, so `b` isn't moved, F024.)
                    let partial_move = (!has_whole_move_out || !moves_whole && projected_move).then(|| self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                        Arrow::Move { from, to, row } if self.body.model.source_is_part(r, self.column_key().places) == Some(true)
                            && r.at == b.at && b.at.is_some()
                            && *row == b.row && self.body.model.endpoint_is(from, self.place) => Some((r, endpoint_destination(&self.body.model, to))),
                        Arrow::Return { from, row } if self.body.model.source_is_part(r, self.column_key().places) == Some(true)
                            && r.at == b.at && b.at.is_some()
                            && *row == b.row && (self.body.model.endpoint_is(from, self.place) || self.body.model.endpoint_is_deref_of(from, self.place)) => Some((r, Some("the caller".to_owned()))),
                        _ => None,
                    })).flatten();
                    let via = to.as_deref().map(|to| format!(" ({})", styled_name_html(to))).unwrap_or_default();
                    let to_caller = to.as_deref() == Some("<return>") || to.as_deref() == Some("the caller");
                    // (A moved `&mut` is a reference, never a resource.)
                    let res = if self.rap.is_ref() { "reference" } else { res };
                    // (S2: moved into an initializer's value a `let` binding
                    // gets only where its `let` finishes.)
                    let staged_of = |source: &str| self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                        Arrow::Move { from, to, row } if (if source == name.as_str() { self.body.model.endpoint_is(from, self.place) } else { self.body.model.endpoint_wording(from) == source }) && *row == b.row =>
                            r.staged_binding.and_then(|sb| {
                                let target = endpoint_shown(&self.body.model, to).map(|to| {
                                    // (A part in a `let`'s value, `Some(..)` or a
                                    // tuple: the binding is what gets the value.)
                                    let base = crate::facts::draw_model::payload_base(&to);
                                    if base.len() == to.len() { to } else { base.split(['.', '[']).next().unwrap_or(base).to_owned() }
                                }).or_else(|| (sb.pattern.is_some() && r.at.is_some_and(|at|
                                    self.body.model.transfers.iter().any(|t| t.at == at && t.staged
                                        && from.place().is_some_and(|p| p.local == t.local))
                                )).then(String::new))?;
                                Some((sb, target))
                            }),
                        _ => None,
                    });
                    let staged_to = staged_of(name);
                    // (txfix28 C003: `u = if c { let x = a; x } else { b };`
                    // assigns a `let u;` declared earlier: MIR moves x into
                    // the branch result, a temporary, and stores that in u
                    // after the branches join (the model's
                    // `staged_branch_result` record), where x is gone.)
                    let staged_assign = self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                        Arrow::Move { from, to, row } if *row == b.row && r.staged_branch_result && r.staged_binding.is_none()
                            && to.place().is_some_and(|p| p.projection.is_empty())
                            && self.body.model.endpoint_is(from, self.place) => endpoint_shown(&self.body.model, to),
                        _ => None,
                    });
                    // (One destination: a `match`'s scrutinee built from
                    // parts, `match (&mut x, y)`, gives y to each arm's own
                    // binding; its move is "to a tuple", below.)
                    let staged_parts: Vec<_> = b.at.map(|at| self.body.model.transfers.iter().filter(|t| t.at == at && t.staged && t.source_side
                        && t.how == "move" && self.place.locals.contains(&t.local)).collect()).unwrap_or_default();
                    // (Only where the binding it is stored in has no value
                    // yet, its `let` unfinished; `o.inner = other;` moves
                    // other to o.inner, which exists.)
                    let unbound_root = |p: &crate::facts::PlaceId| self.body.model.place_at(&crate::facts::PlaceId::local(p.local))
                        .is_some_and(|p| super::unbound_yet(p, b.row));
                    let into_unbound = exact_transfer.and_then(|r| match &r.arrow { Arrow::Move { to, .. } => to.place(), _ => None }).is_some_and(unbound_root);
                    let staged_part = match staged_parts.as_slice() {
                        [t] if t.proof.argument.is_none() && self.body.model.later_store(t) =>
                            Some(t.destination_phrase.to_html()),
                        [t] if !t.proof.destination_component.is_empty() && (into_unbound || t.proof.store.as_ref().is_some_and(unbound_root)) =>
                            Some(t.destination_phrase.to_html()),
                        _ => None,
                    };
                    // (D19: an operand an overloaded operator takes by value
                    // goes into the expression as written, `s1 + &s2`, not to
                    // the trait's method.)
                    let operator_into = b.at.and_then(|at| self.body.operator_moves.get(&at))
                        .filter(|_| exact_transfer.is_some_and(|r| matches!(&r.arrow, Arrow::Move { to, .. }
                                if to.call_at().and_then(|at| self.body.model.calls.get(&at)).is_some_and(|c| c.operator)))
                            || exact_destination.as_deref().is_some_and(|d| crate::facts::draw_model::operator_symbol(d).is_some()
                                || matches!(d, "eq" | "ne" | "lt" | "le" | "gt" | "ge")))
                        .cloned();
                    let pointee = || format!("(not the {} it points to)", if self.rap.points_to_copy() { "value" } else { "resource" });
                    let reference = if self.rap.is_mutref() { "mutable reference" } else { "immutable reference" };
                    // (r57k1 A1: moved into an aggregate MIR builds for a
                    // call's argument, `take((h, 1))`, `drop((x, guard))`,
                    // `take_opt(Some(if c { g } else { h }))`: by the
                    // source-side transfer at this move, the value goes into
                    // that aggregate, never to the call itself; its transfer
                    // line names the component.)
                    let into_argument_part = b.at.and_then(|at| self.body.model.transfers.iter().find(|t| t.at == at && t.source_side
                        && t.how == "move" && t.proof.argument.is_some() && self.place.locals.contains(&t.local)
                        && !t.proof.destination_component.is_empty()))
                        .and_then(|t| crate::facts::draw_model::transfers::Built::innermost(&t.proof.destination_component))
                        .map(|built| built.noun_phrase().to_html());
                    let into_part_of_argument = aggregate_phrase.as_ref().map(PlacePhrase::to_html).or_else(|| into_argument_part.clone())
                        .filter(|_| !b.at.is_some_and(|at| self.body.drops.whole_argument(at)));
                    lines.push(match (to.as_deref(), folded) {
                        // (D46.2: a move in code that never runs, past a
                        // constant switch: the borrow checker still checks
                        // it, but nothing is moved.)
                        _ if fact_move.is_some_and(|i| !i.runs) && exact_transfer.is_none() => {
                            let what = if self.rap.is_ref() { reference } else { res };
                            let into = fact_move.and_then(|i| self.fact_destination(i)).map(|t| format!(" to {}", styled_name_html(&t))).unwrap_or_default();
                            format!("{n}'s {what} would be moved{into} here, but this code never runs; the borrow checker still checks it as if it could run")
                        }
                        // (A part moved with its whole into a `let`'s
                        // staged value, `let (a, b) = loop { .. break p; }`:
                        // where the whole goes, the loop's value, and which
                        // bindings get it, never one of them alone.)
                        (_, None) if with_parent.as_ref().is_some_and(|(parent, _)| staged_of(parent).is_some()) => {
                            let (parent, _) = with_parent.clone().expect("guarded");
                            let (sb, to) = staged_of(&parent).expect("guarded");
                            let what = format!("{n}'s {res} is moved with {} into", styled_name_html(&parent));
                            hm::staged_binding_move(&what, &to, staged_pattern(self.body, sb), sb.init)
                        }
                        (_, None) if with_parent.is_some() => {
                            let (parent, to) = with_parent.clone().expect("guarded");
                            let parent = styled_name_html(&parent);
                            match to.as_str() {
                                "drop" | "std::mem::drop" if !self.rap.is_ref() => format!("{n}'s {res} is moved into drop with {parent}, which drops it"),
                                "drop" | "std::mem::drop" => format!("{n}'s {reference} is moved into drop with {parent} {}", pointee()),
                                "the caller" if self.rap.is_ref() => format!("{n}'s {reference} is moved to the caller with {parent} {}", pointee()),
                                "the caller" => format!("{n}'s {res} is moved to the caller with {parent}"),
                                _ if self.rap.is_ref() => format!("{n}'s {reference} is moved {to} with {parent} {}", pointee()),
                                _ => format!("{n}'s {res} is moved {to} with {parent}"),
                            }
                        }
                        // (D22: not `into_iter` or `branch`, the calls the desugaring makes.)
                        (_, Some(Protocol::ForLoop)) => format!("{n}'s {res} is moved into the `for` loop's iterator"),
                        (_, Some(Protocol::Try)) => format!("{n}'s {res} is moved into the `?` operator"),
                        (_, Some(Protocol::Call)) => format!("{n} is moved into the call {}: a closure called by value (`FnOnce`) is used up by the call", styled_name_html(&format!("{name}()"))),
                        (_, Some(Protocol::Index)) => format!("{n}'s {res} is moved into the indexing{via}"),
                        (_, Some(Protocol::Pattern)) => format!("{n}'s {res} is moved into the pattern comparison"),
                        (_, Some(Protocol::Deref)) => unreachable!("filtered above"),
                        // (txfix28: a reference moved into a `let`'s staged
                        // value, `chosen` as the arm's value of `let edit =
                        // if … { …; chosen } else { … };`: edit doesn't exist
                        // yet.)
                        (_, None) if self.rap.is_ref() && !to_caller && staged_to.is_some() => {
                            let (sb, to) = staged_to.clone().expect("guarded");
                            hm::staged_binding_move(&format!("{n}'s {reference} (not the {} it points to) is moved into", if self.rap.points_to_copy() { "value" } else { "resource" }),
                                &to, staged_pattern(self.body, sb), sb.init)
                        }
                        (_, None) if into_argument_part.is_some() && aggregate_phrase.is_none() && partial_move.is_none() && staged_to.is_none() => {
                            let into = into_argument_part.clone().expect("guarded");
                            if self.rap.is_ref() { format!("{n}'s {reference} is moved to {into} {}", pointee()) } else { format!("{n}'s {res} is moved to {into}") }
                        }
                        // (Where the reference went, when an arrow record or
                        // its move fact says.)
                        (Some(t), None) if self.rap.is_ref() && !to_caller && (exact_destination.is_some() || fact_move.is_some_and(|i| i.from == *name)) =>
                            match receiver_call(self.body, exact_transfer, name).or_else(|| operator_into.clone()) {
                                Some(call) => format!("{n}'s {reference} is moved into {} {}", styled_name_html(&call), pointee()),
                                None => format!("{n}'s {reference} is moved to {} {}",
                                    aggregate_phrase.as_ref().or(exact_destination_phrase.as_ref())
                                        .map_or_else(|| styled_name_html(exact_destination.as_deref().unwrap_or(t)), PlacePhrase::to_html),
                                    pointee()),
                            },
                        _ if self.rap.is_ref() => hm::event_dot_ref_moved(name, to_caller, self.rap.points_to_copy(), self.rap.is_mutref()),
                        // (r57k1 A1: into an aggregate passed to drop,
                        // `drop((x, guard))`: drop gets the tuple, and x is
                        // moved to it, said below; the tuple's transfer line
                        // names the component.)
                        (Some("drop") | Some("std::mem::drop"), None) if mem_drop && into_part_of_argument.is_some() =>
                            hm::event_dot_move_into_part_dropped(name, into_part_of_argument.as_deref().expect("guarded"), self.rap.holds_value(), &self.rap.drop_note()),
                        // A single row may contain both a whole move and
                        // a partial move on distinct arms. State the whole
                        // operand only on the arm taking it.
                        (Some("drop") | Some("std::mem::drop"), None) if mem_drop && !b.leg.0.is_empty()
                            && self.body.model.transfer_inventory.iter().any(|i| i.how == "move" && i.row == b.row
                                && i.from.starts_with(&format!("{name}."))) =>
                            format!("This arm moves all of {n} into drop, which drops it"),
                        (Some("drop") | Some("std::mem::drop"), None) if mem_drop => hm::event_dot_move_to_drop(name, &"drop".to_owned(), self.rap.holds_value(), &self.rap.drop_note()),
                        (_, None) if (!to_caller || !moves_whole) && partial_move.is_some() => {
                            let (record, to) = partial_move.unwrap();
                            let source_phrase = payload_source_phrase(self.body, &record.arrow)
                                .or_else(|| record.place_words.clone());
                            let what = source_phrase.as_ref().map(PlacePhrase::to_html).unwrap_or_else(|| format!("the value inside {n}"));
                            // (What a Box held, `*b`, leaving it: "*b's resource is
                            // moved", as for `drop(*b)`.)
                            let noun = if record.value_type.is_some_and(|t| t.resource) { "resource" } else { "value" };
                            match to { Some(to) if to == "the caller" && source_phrase.as_ref().is_some_and(|l| l.to_plain().starts_with('*')) =>
                                    format!("{what}'s {noun} is moved to the caller"),
                                Some(to) if to == "the caller" => format!("Move from {what} to the caller"),
                                Some(to) => format!("Move from {what} to {}", styled_name_html(&to)),
                                None => format!("{what} is moved out") }
                        },
                        (_, None) if to_caller => format!("{n}'s {res} is moved to the caller"),
                        (_, None) if staged_to.is_some() => {
                            let (sb, to) = staged_to.expect("guarded");
                            let what = format!("{n}'s {res} is moved into");
                            let field = sb.pattern.is_none() && exact_transfer.is_some_and(|r| matches!(
                                &r.arrow, Arrow::Move { to, .. } if to.place().is_some_and(|p|
                                    matches!(p.projection.first(), Some(crate::facts::schema::EndProjection::Field(_))))));
                            let text = if field && sb.init == crate::facts::draw_model::LetInit::Loop {
                                format!("{what} the loop's value; {} receives that part when the loop ends", styled_name_html(&to))
                            } else if field {
                                format!("{what} the value being prepared for {}", styled_name_html(&to))
                            } else {
                                hm::staged_binding_move(&what, &to, staged_pattern(self.body, sb), sb.init)
                            };
                            // (Into a binding of the same name: that one, told apart.)
                            if crate::expr_visitor_utils::display_text(&to) == crate::expr_visitor_utils::display_text(name) {
                                let other = told_apart(self.body, &to, None, &self.place.locals);
                                match text.rfind(&styled_name_html(&to)) {
                                    Some(i) => format!("{}{other}{}", &text[..i], &text[i + styled_name_html(&to).len()..]),
                                    None => text,
                                }
                            } else { text }
                        }
                        (_, None) if staged_assign.is_some() && partial_move.is_none() => format!("{n}'s {res} is moved into the branch result. The assignment to {} takes place after the branches join",
                            styled_name_html(staged_assign.as_deref().expect("guarded"))),
                        // (txfix29 C095: into a value still being built for
                        // a part of a binding whose `let` hasn't finished,
                        // `let w = W { s: if c { e } else { .. } };`: the
                        // model's staged transfer, as the move's own line
                        // says, never `w.s`, which doesn't exist yet.)
                        (_, None) if partial_move.is_none() && staged_part.is_some() && aggregate_phrase.is_none() =>
                            format!("{n}'s {res} is moved into the value being prepared for {}", staged_part.as_ref().expect("guarded")),
                        (_, None) if operator_into.is_some() && partial_move.is_none() =>
                            format!("{n}'s {res} is moved into {}", styled_name_html(operator_into.as_deref().expect("guarded"))),
                        // (D17: moved in as a method call's receiver: into
                        // that call as written, `shoes.into_iter()`.)
                        (_, None) if receiver_call(self.body, exact_transfer, name).is_some() =>
                            format!("{n}'s {res} is moved into {}", styled_name_html(&receiver_call(self.body, exact_transfer, name).unwrap_or_default())),
                        // (txfix20: into a call's argument that a path drops
                        // before the call starts, `take(s, bar()?)`'s early
                        // return: the call gets it only if it starts.)
                        (Some(t), None) if !to_caller && partial_move.is_none() && b.at.is_some_and(|at| self.body.drops.call_may_not_start(at)) => {
                            let call = styled_name_html(exact_destination.as_deref().unwrap_or(t));
                            format!("{n}'s {res} is moved out for the call {call}; on a path where {call} never starts, the value is dropped instead")
                        }
                        (_, None) if exact_destination.is_some() => {
                            let to = exact_destination.as_ref().unwrap();
                            let to = if crate::expr_visitor_utils::display_text(to) == crate::expr_visitor_utils::display_text(name) {
                                told_apart(self.body, to, None, &self.place.locals)
                            } else {
                                exact_destination_phrase.as_ref().map_or_else(|| styled_name_html(to), PlacePhrase::to_html)
                            };
                            format!("{n}'s {res} is moved to {to}")
                        }
                        // (No arrow record: the move fact's destination.)
                        (Some(t), None) if fact_move.is_some_and(|i| i.from == *name && self.fact_destination(i).as_deref() == Some(t)) =>
                            format!("{n}'s {res} is moved to {}", styled_name_html(t)),
                        // (D53: into a static or an aggregate, by the MIR use
                        // of the temporary the fact layer names.)
                        _ if self.consumer_phrase(b, Fx::Move).is_some() => {
                            let into = self.consumer_phrase(b, Fx::Move).unwrap().to_html();
                            if self.rap.is_ref() { format!("{n}'s {reference} is moved into {into} {}", pointee()) } else { format!("{n}'s {res} is moved into {into}") }
                        }
                        // (txp1 class 4: a Box's contents moved out, `take(*b)`:
                        // what moves is `*b`, never b's resource, which the
                        // clause above says stays in b, PART.F1.)
                        _ if !self.rap.is_ref() && projected_move && self.table.is_box(self.body.function, self.column_key().places) => {
                            let contents = styled_name_html(&format!("*{name}"));
                            match to.as_deref().filter(|t| !t.starts_with('<')) {
                                Some(t) => format!("{contents}'s value is moved to {}", styled_name_html(t)),
                                None => format!("{contents}'s value is moved out"),
                            }
                        }
                        _ => hm::event_dot_move_to(name, self.rap.holds_value()),
                    });
                    // (G3: a move on one alternative of an or-pattern, `(true,
                    // (x, _), y) | (false, y, (x, _))`, happens only when its
                    // test says so.)
                    if let Some(line) = lines.pop() { lines.push(self.with_move_condition(b, name, line)); }
                }
            }
            _ => unreachable!(),
        }
    }

    /// The operator receiving this copy when its result goes to the
    /// caller. The result clause lives on the operator logo (D46). Follow
    /// the copy effect to its call, even across another operand's calls.
    fn returned_operator_for_copy(&self, b: &ModelBoundary) -> Option<&str> {
        let model = &self.body.model;
        let mut calls = model.arrow_records.iter().filter_map(|r| {
            let Arrow::Copy { from, to, .. } = &r.arrow else { return None };
            if !model.endpoint_is(from, self.place) || !b.occurrences.iter().any(|o| Some(&o.id) == r.effect.as_ref()) {
                return None;
            }
            let at = to.call_at()?;
            (model.calls.get(&at)?.operator
                && model.arrows.iter().any(|a| matches!(a, Arrow::Return { from, .. } if from == to)))
                .then_some(at)
        });
        let at = calls.next()?;
        if calls.any(|other| other != at) { return None; }
        crate::facts::draw_model::operator_written(model.written_calls.get(&at)?)
    }

    /// Stage 4d: handles `Fx::Copy` (whole and component/projected copies).
    fn dot_effect_copy(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let whole_copy = di.whole_copy;
        let before = di.before;
        let after_cell = di.after_cell;
        let component_copy = di.component_copy;
        let destination_copy = di.destination_copy;
        let reassigned_val = di.reassigned_val;
        let constructed = &di.constructed;
        let place_source = |a: &Arrow| self.place_source(a);
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        match Fx::Copy {
            Fx::Copy if self.body.model.transfers.iter().any(|t| t.source_side && t.how == "copy"
                && b.at == Some(t.at) && self.place.locals.contains(&t.local) && t.column == *name) => {
                // The exact source/component clause below replaces the
                // generic whole-column copy sentence, especially for *r.f.
                events.push("duplicate");
            }
            Fx::Copy => {
                let is_proj_of = |label: &str| {
                    label == format!("*{name}")
                        || label.starts_with(&format!("{name}["))
                        || label.starts_with(&format!("{name}."))
                };
                let proj_copy_label = self.body.model.arrow_records.iter().find_map(|r| {
                    if arrow_row(&r.arrow) != b.row { return None; }
                    let (Arrow::Copy { ref from, .. } | Arrow::Return { ref from, .. }) = r.arrow else { return None };
                    if r.at == b.at && b.at.is_some() && r.from_columns.contains(name) {
                        if let Some(label) = payload_source_phrase(self.body, &r.arrow) { return Some(label); }
                    }
                    if let Some(l) = r.place_label.as_deref().filter(|l| is_proj_of(l)) {
                        return Some(PlacePhrase::code(l.to_owned()));
                    }
                    let from_word = self.body.model.endpoint_wording(from);
                    if is_proj_of(from_word) { return Some(self.body.model.endpoint_phrase(from)); }
                    None
                });
                let deref_copy = before.is_some_and(has_value) && proj_copy_label.is_some();
                // (The places this boundary's copies read, by MIR.)
                let copied: Vec<&crate::facts::schema::PlaceId> = b.occurrences.iter().filter(|o| o.id.role == Fx::Copy)
                    .filter_map(|o| match &o.id.slot { crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local) => Some(p), _ => None }).collect();
                let source = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { from, .. } | Arrow::Return { from, .. } if self.body.model.endpoint_is(from, self.place)));
                let incoming_copy = self.arrows_at(b.row).any(|a| matches!(a, Arrow::Copy { to, .. } if self.body.model.endpoint_is(to, self.place)))
                    || after_cell.is_some_and(|c| c.why.iter().any(|w| matches!(w, Why::Assigned { .. })))
                    || !before.is_some_and(has_value);
                let to_caller = self.arrows_at(b.row).any(|a| place_source(a) && matches!(a, Arrow::Return { from, .. } if self.body.model.endpoint_is(from, self.place)));
                // fx9: a copy into an aggregate (`push((r, &c))`): the
                // aggregate as written (`a tuple`) and the call it feeds.
                let aggregate_copy = self.arrows_at(b.row).find_map(|a| match a {
                    Arrow::Copy { from, to, .. } if self.body.model.endpoint_is(from, self.place) && to.is_call() && !endpoint_is_macro(&self.body.model, to) => {
                        let recs: Vec<_> = self.body.model.records_of(a).collect();
                        (!recs.is_empty() && recs.iter().all(|r| r.call.is_none() && r.protocol.is_none() && r.from_protocol.is_none() && r.operand_of.is_empty())
                            && recs.iter().all(|r| r.destination_label.as_ref().is_none_or(|l| !l.to_plain().contains("returned to the caller"))))
                            // (txfix19: through a conversion, `Ok(bound as i32)`,
                            // what goes into the aggregate is the converted
                            // copy: only that the copy ends up in the argument.)
                            .then(|| (recs.iter().find_map(|r| r.destination_label.as_ref().filter(|_| !r.destination_converted).map(PlacePhrase::to_plain)), endpoint_shown(&self.body.model, to).unwrap_or_default()))
                    }
                    _ => None,
                });
                // (r57k1 F10: what the copies read, by MIR: data behind
                // the reference, `ps[0].y` for `ps: &[P]`, or a part of the
                // column's value, `xs[0]`, never the whole column.)
                let through_deref = !copied.is_empty() && copied.iter().all(|p| p.projection.first() == Some(&crate::facts::schema::EndProjection::Deref));
                let part_copied = !copied.is_empty() && copied.iter().all(|p| !p.projection.is_empty());
                // (Its transfers to the caller on this row: a value read
                // through the reference, `ps[0].y`, not a reference.)
                let returned_here: Vec<_> = self.body.model.transfers.iter().filter(|t| t.source_side && t.returned && t.row == b.row
                    && self.place.locals.contains(&t.local)).collect();
                let value_returned = !returned_here.is_empty() && returned_here.iter().all(|t| !t.reference && t.how == "copy");
                if source || deref_copy {
                    events.push("duplicate");
                    if let Some(label) = proj_copy_label.filter(|_| deref_copy) {
                        // (txp2: and where it goes, an aggregate the MIR
                        // builds from it, `(*first, *second)`: "into a tuple".)
                        let into = self.consumer_phrase(b, Fx::Copy).filter(|_| !to_caller).map(|into| format!(" into {}", into.to_html())).unwrap_or_default();
                        lines.push(format!("{}'s value is copied{into}", label.to_html()));
                    } else if let Some((dest, passed)) = self.body.teaching.copy_captures.get(&(name.clone(), b.row)) {
                        // (A Copy value a `move` closure captures: the copy
                        // is the closure's, T089.)
                        let dest = styled_name_html(dest);
                        let dest = if *passed { format!("the closure passed to {dest}") } else { format!("closure {dest}") };
                        lines.push(format!("{n}'s value is copied into {dest}; {n} can still be used"));
                    } else if self.rap.is_ref() && to_caller && (through_deref || value_returned) {
                        // (r57k1 F10: what the reference points to is copied
                        // and returned, `ps[0].y` for `ps: &[P]`, not a
                        // reference.)
                        lines.push(format!("A value {n} points to is copied to the caller"));
                    } else if self.rap.is_ref() && to_caller {
                        push_meta(lines, metas, hm::event_dot_copy_ref_to_caller(name), LineMeta::kind(StmtKind::RefReturnedFrom { holder: name.clone() }));
                    } else if let Some(into) = self.body.model.arrow_records.iter().filter(|r| b.at.is_some() && r.at == b.at)
                        // (The copy's own destination is the desugared call,
                        // `into_iter`, `index`: not a read inside the loop.)
                        .filter(|r| matches!(&r.arrow, Arrow::Copy { to, .. } if protocol_of_endpoint(self.body, to).is_some()))
                        .find_map(|r| match (&r.arrow, r.protocol) {
                            (Arrow::Copy { from, .. }, Some("for-loop")) if self.body.model.endpoint_is(from, self.place) => Some("the `for` loop's iterator"),
                            (Arrow::Copy { from, .. }, Some("index")) if self.body.model.endpoint_is(from, self.place) => Some("the indexing"),
                            _ => None,
                        }) {
                        // (D13, G4: a copy into a desugared protocol, folded
                        // into this dot: where it goes, as the student wrote.)
                        lines.push(with_code_spans(&if self.rap.is_ref() {
                            format!("{n}'s reference is copied into {into} (not the {} it points to)", if self.rap.points_to_copy() { "value" } else { "resource" })
                        } else { format!("{n}'s value is copied into {into}") }));
                    } else if let Some((aggregate, callee)) = aggregate_copy.filter(|_| !to_caller) {
                        // (fx9: the copy goes into an aggregate the call's
                        // operand is built from; the aggregate has no
                        // column, so the source's dot says so.)
                        lines.push(hm::event_dot_copy_into_aggregate(name, self.rap.is_ref().then(|| self.rap.points_to_copy()), aggregate.as_deref(), &callee));
                    } else if self.rap.is_ref() && !copied.is_empty() && copied.iter().all(|p| p.projection.first() == Some(&crate::facts::schema::EndProjection::Deref)) {
                        // (N1: the copy MIR makes is of what the reference
                        // points to, `copy (*r)`, not of the reference.)
                        let into = self.consumer_phrase(b, Fx::Copy).filter(|_| !to_caller).map(|into| format!(" into {}", into.to_html())).unwrap_or_default();
                        // (txfix20: through two references, `**x % 2` for
                        // `x: &&mut i32`, the copy is of `**x`: what x
                        // points to directly is a reference, not the value.)
                        let derefs = copied.first().map(|p| p.projection.len()).filter(|&k| copied.iter().all(|p| p.projection.len() == k
                            && p.projection.iter().all(|e| *e == crate::facts::schema::EndProjection::Deref)));
                        lines.push(match derefs {
                            Some(k) => format!("{}'s value is copied{into}", styled_name_html(&format!("{}{name}", "*".repeat(k)))),
                            None => format!("A value {n} points to is copied{into}"),
                        });
                    } else if let Some(into) = self.consumer_phrase(b, Fx::Copy).filter(|_| !to_caller).map(|into| into.to_html()) {
                        // (D53: into a static or an aggregate, by the MIR use
                        // of the temporary the fact layer names.)
                        lines.push(if self.rap.is_ref() {
                            format!("{n}'s reference is copied into {into} (not the {} it points to)", if self.rap.points_to_copy() { "value" } else { "resource" })
                        } else { format!("{n}'s value is copied into {into}") });
                    } else {
                        let metadata = b.at.and_then(|at| self.body.metadata_copies.get(&at))
                            .filter(|(l, _)| self.rap.is_ref() && self.place.locals.contains(l));
                        lines.push(if let Some((_, slice)) = metadata {
                            if *slice { format!("Rust copies {n}'s slice reference to check its length without copying elements") }
                            else { format!("Rust copies {n}'s reference to read its metadata without copying the data") }
                        } else if self.rap.is_ref() {
                            hm::event_dot_ref_copied(name, self.rap.points_to_copy())
                        } else if to_caller && part_copied {
                            format!("Part of {n}'s value is copied")
                        } else if to_caller {
                            hm::event_dot_copy_to_caller(name)
                        } else {
                            hm::event_dot_copy_to(name)
                        });
                        if let Some(expr) = self.returned_operator_for_copy(b) {
                            lines.push(format!("The copy is used in {}", styled_name_html(expr)));
                        }
                    }
                } else if incoming_copy {
                    // A propagated Copy effect alone does not identify
                    // a value arriving in this column (e.g. a pattern's
                    // discriminant read). Retain only certified receipts.
                    if !destination_copy && !whole_copy && !component_copy { return; }
                    events.push("copy");
                    let from = self.arrows_at(b.row).find_map(|a| match a {
                        Arrow::Copy { from, to, .. } if self.body.model.endpoint_is(to, self.place) => {
                            let f = endpoint_shown(&self.body.model, from)?;
                            self.body.model.records_of(a).any(|r| r.from_places.iter().any(|p| self.body.model.place_at(p).is_some())).then_some(f)
                        }
                        _ => None,
                    });
                    if let Some((line, meta)) = constructed.clone().filter(|_| component_copy) {
                        push_meta(lines, metas, line, meta);
                    } else if component_copy {
                        if destination_copy && !(reassigned_val && before.is_some_and(has_value)) {
                            push_meta(lines, metas, hm::event_dot_acquire_copyable(name), LineMeta::kind(StmtKind::BoundCopyable { holder: name.clone() }));
                        }
                        lines.push(format!("A value is copied for a component of {n}"));
                    } else if destination_copy {
                        if reassigned_val && before.is_some_and(has_value) {
                            lines.push(match from {
                                Some(f) if whole_copy => hm::event_dot_copyable_assign_copy(name, &f),
                                _ => hm::event_dot_copyable_assign(name),
                            });
                        } else {
                            push_meta(lines, metas, hm::event_dot_acquire_copyable(name), LineMeta::kind(StmtKind::BoundCopyable { holder: name.clone() }));
                        }
                    } else {
                        // MIR can use Copy while transferring a reference
                        // that isn't language-level Copy. State the receipt.
                        lines.push(format!("{n} is given a value"));
                    }
                }
            }
            _ => unreachable!(),
        }
    }

    // An or-pattern can initialize the same binding from different
    // fields of one scrutinee. Both alternatives match the pattern.
    fn alternate_projection(&self, k: usize) -> bool {
        let Some(i) = self.table.loan(self.body.function, k) else { return false };
        !i.issuance_path.is_empty() && !i.direct_holders.is_empty()
            && self.table.loans(self.body.function).any(|(_, alt)|
                i.lender_local.is_some() && i.lender_local == alt.lender_local && i.lender_place != alt.lender_place
                    && !i.direct_holders.is_disjoint(&alt.direct_holders)
                    && i.issuance_path.iter().any(|a| alt.issuance_path.iter().any(|b|
                        a.switch == b.switch && a.successor != b.successor)))
    }

    fn projection_condition(&self, k: usize) -> String {
        let Some(i) = self.table.loan(self.body.function, k) else { return String::new() };
        let tests: Vec<_> = i.option_tests.iter().map(|(field, some)|
            format!("field {field} is {}", if *some { "Some" } else { "None" })).collect();
        if tests.is_empty() { " in this alternative".to_owned() } else { format!(" when {}", tests.join(" and ")) }
    }

    /// Stage 4e: handles `Fx::Borrow` by scanning row borrows/holds, emitting each
    /// lend's clauses via four sub-stages, and emitting held-borrow/fallback clauses.
    fn dot_effect_borrow(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let Some(scan) = self.collect_borrow_lends_and_holds(di, ds) else { return };
        for (holder, kind, target, value_type, lend_key, lend_loans) in scan.lends.iter().cloned() {
            let Some(spec) = self.dot_borrow_lend_special(di, ds, &scan, &holder, kind, target, value_type, lend_key, &lend_loans) else { continue };
            let Some(by_out) = self.dot_borrow_lend_resolve_by(di, ds, &scan, &holder, kind, &lend_loans, &spec) else { continue };
            let first = ds.lines.len();
            self.dot_borrow_lend_primary_clause(di, ds, &scan, &holder, kind, target, value_type, &lend_loans, &spec, &by_out);
            if ds.lines.len() > first && self.rap.is_mutref() && kind.exclusive()
                && value_type.is_some_and(|ty| ty.needs_drop && !ty.resource)
            {
                ds.metas.resize(ds.lines.len(), LineMeta::default());
                ds.metas[first].compact_arm = true;
            }
            if ds.lines.len() > first && lend_loans.len() == 1 && lend_loans.iter().any(|&k| self.alternate_projection(k)) {
                let condition = self.projection_condition(*lend_loans.iter().next().unwrap());
                let labelled = leg_arms(&di.b.leg).iter().any(|(branch, arm)| self.body.path_labels.get(branch)
                    .and_then(|labels| labels.get(*arm)).is_some_and(|label| matches!(label.as_str(), "If" | "Else")));
                let condition = if labelled && condition == " in this alternative" { String::new() } else { condition };
                // These clauses already contain XML character references.
                // Never split at the semicolon in e.g. &lt;/span&gt;.
                let line = &ds.lines[first];
                if let Some((i, _)) = line.match_indices("; ").find(|(i, _)| {
                    let prefix = &line[..*i];
                    !prefix.rsplit_once('&').is_some_and(|(_, tail)| {
                        !tail.is_empty() && tail.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'#')
                    })
                }) {
                    let (subject, effect) = (&line[..i], &line[i+2..]);
                    ds.lines[first] = if self.rap.conditional_payload() && !condition.is_empty() {
                        format!("{subject}{condition}. {effect}")
                    } else {
                        format!("{subject}{condition}; {effect}")
                    };
                } else {
                    ds.lines[first].push_str(&condition);
                }
                ds.metas.resize(ds.lines.len(), LineMeta::default());
                ds.metas[first].kind = StmtKind::Plain;
            }
            if ds.lines.len() > first
                && !lend_loans.is_empty()
                && !self.place.boundaries.iter().any(|o| o.row == di.b.row && o.effects.contains(&Fx::Init))
                && !lend_loans.iter().any(|&k| self.alternate_projection(k))
            {
                ds.metas.resize(ds.lines.len(), LineMeta::default());
                if !ds.metas[first].qualifiers.iter().any(PathQualifier::is_arm) {
                    let mut same_row_legs: BTreeSet<Leg> = BTreeSet::new();
                    let mut all_in_arm = true;
                    for &k in &lend_loans {
                        if let Some(issue) = self.table.loan(self.body.function, k).and_then(|i| i.issue) {
                            if let Some(leg) = self.body.required_arms.get(&issue.block) {
                                let same_row = Leg(leg.0.iter().filter(|(branch, _)| {
                                    let on_row = self.body.branches.get(branch).is_some_and(|(fork, _)| *fork == Some(di.b.row))
                                        || self.body.model.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(di.b.row));
                                    let no_else = self.body.arm_labels.get(branch)
                                        .is_some_and(|v| v.iter().any(|l| crate::svg_generator::data::no_else_case(l).is_some()));
                                    on_row && no_else
                                }).cloned().collect());
                                if same_row.0.is_empty() {
                                    all_in_arm = false;
                                    break;
                                }
                                same_row_legs.insert(same_row);
                            } else {
                                all_in_arm = false;
                                break;
                            }
                        } else {
                            all_in_arm = false;
                            break;
                        }
                    }
                    if all_in_arm && same_row_legs.len() == 1 {
                        let leg = same_row_legs.into_iter().next().unwrap();
                        if let Some(q) = path_qualifier(self.body, &leg) {
                            if !ds.metas[first].qualifiers.contains(&q) {
                                ds.metas[first].qualifiers.push(q);
                            }
                        }
                    }
                }
                if ds.metas[first].qualifiers.is_empty() {
                    let chain_words: Option<BTreeSet<&String>> = lend_loans
                        .iter()
                        .map(|&k| {
                            let issue = self.table.loan(self.body.function, k)?.issue?;
                            self.body.chain_parts.get(&issue).or_else(|| self.body.condition_parts.get(&issue))
                        })
                        .collect();
                    if let Some(words) = chain_words.filter(|w| w.len() == 1).and_then(|w| w.into_iter().next()) {
                        ds.metas[first].qualifiers.push(cond_part_qual(words));
                    }
                }
            }
            if let (Some(reg), Some(l)) = (&self.body.claims, di.local) {
                if ds.lines.len() > first {
                    ds.metas.resize(ds.lines.len(), LineMeta::default());
                    if matches!(holder, Endpoint::Caller) && lend_loans.is_empty() {
                        if let Some(at) = di.b.at {
                            ds.metas[first]
                                .loan_token(BorrowPoint::Caller.token(self.body, l, di.name, at));
                        }
                    }
                    for &k in &lend_loans {
                        ds.metas[first].loan_token(reg.loan(&self.body.model, di.b, None, k, BorrowClaim::Origin, l, &di.n));
                    }
                }
            }
            self.dot_borrow_lend_notes(di, ds, &scan, &holder, kind, &lend_loans, &spec, by_out);
            if ds.lines.len() > first && !lend_loans.is_empty() {
                ds.metas.resize(ds.lines.len(), LineMeta::default());
                let chain_words: Option<BTreeSet<&String>> = lend_loans
                    .iter()
                    .map(|&k| {
                        let issue = self.table.loan(self.body.function, k)?.issue?;
                        self.body.chain_parts.get(&issue).or_else(|| self.body.condition_parts.get(&issue))
                    })
                    .collect();
                if let Some(words) = chain_words.filter(|w| w.len() == 1).and_then(|w| w.into_iter().next()) {
                    let q = cond_part_qual(words);
                    for m in &mut ds.metas[first..] {
                        if m.qualifiers.is_empty() {
                            m.qualifiers.push(q.clone());
                        }
                    }
                }
            }
        }
        self.dot_borrow_holds_and_fallback(di, ds, &scan);
    }

    /// Stage 4e1: collects all lends, staged values, and holds for this place on `b.row`,
    /// filtering out coercion-input borrows and sibling-block borrows.
    fn collect_borrow_lends_and_holds(&self, di: &DotInput<'a>, ds: &mut DotState) -> Option<BorrowScan> {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let loop_long = &di.loop_long;
        let assigned_here = di.assigned_here;
        let lines = &mut ds.lines;
        let part_pair = self.part.borrow().clone();
        let part = part_pair.as_ref().map(|(s, _)| s.clone());
        let part_phrase_ref = part_pair.as_ref().map(|(_, ph)| ph.clone());
        let lends_here = |lender: &Endpoint| match part.as_deref() {
            Some(part) => self.body.model.endpoint_wording(lender) == part,
            None => self.body.model.endpoint_is(lender, self.place)
                || self.body.model.endpoint_is_deref_of(lender, self.place)
                || matches!(lender, Endpoint::Static(_)) && endpoint_shown(&self.body.model, lender).as_deref() == Some(name.as_str()),
        };
        let coercion_inputs: Vec<&crate::facts::draw_model::ArrowRecord> = self.body.model.arrow_records.iter().filter(|r| r.coercion_input
            && r.at == b.at && b.at.is_some()
            && self.body.model.source_is_part(r, self.column_key().places) == Some(false)).collect();
        if !coercion_inputs.is_empty() {
            // (txfix12: `&gx` with gx a `&String` is reborrowed as `&**tmp`
            // with gx's own lifetime, and the borrow of gx ends on this row;
            // `&gm` with gm a `&mut String` reborrows through a shared
            // reference to gm, so gm stays borrowed as long as the result is
            // used (moving gm before t's last use is E0505). The loan's ends
            // decide.)
            let later: BTreeSet<String> = coercion_inputs.iter()
                .filter(|r| r.loan.is_some_and(|l| self.body.model.ends.iter().any(|e| e.loan == l && e.row != b.row)))
                .filter_map(|r| match &r.arrow {
                    Arrow::Borrow { holder: h @ Endpoint::Place(_), .. } => Some(styled_name_html(self.body.model.endpoint_wording(h))),
                    _ => None,
                }).collect();
            let lasts = coercion_inputs.iter().any(|r| r.loan.is_some_and(|l| self.body.model.ends.iter().any(|e| e.loan == l && e.row != b.row)));
            // (`&mut gm` coerced to `&mut String` borrows gm mutably.)
            let how = if coercion_inputs.iter().any(|r| matches!(&r.arrow, Arrow::Borrow { kind, .. } if *kind != "shared")) { "mutably" } else { "immutably" };
            if !lasts {
                lines.push(format!("The reference stored in {n} is borrowed briefly to form the coerced reborrow"));
            } else if later.is_empty() {
                lines.push(format!("{n} itself is {how} borrowed to form the coerced reborrow, and stays borrowed as long as that reborrow is in use"));
            } else {
                lines.push(format!("{n} itself is {how} borrowed to form the coerced reborrow, and stays borrowed while {} is in use",
                    later.into_iter().collect::<Vec<_>>().join(" or ")));
            }
        }
        #[allow(clippy::type_complexity)]
        let mut lends: Vec<(Endpoint, LoanKind, BorrowTarget, Option<crate::facts::semantics::ValueType>, Option<LineKey>, BTreeSet<usize>)> = Vec::new();
        // (G6: each row arrow's clauses at its own MIR effect.)
        let arrow_key = |a: &Arrow| self.body.model.arrow_records.iter().filter(|r| r.arrow == *a)
            .filter_map(|r| r.effect.as_ref()).map(|e| self.key_at(e.occurrence.at, 0)).min();
        // (A written call names the borrower before an implicit
        // deref, `deref` for `c.to_lowercase()`, which has no
        // wording of its own.)
        // (G3, G6: not an arrow whose every MIR effect is another
        // borrow boundary of this place on the row, the call in an
        // `if`'s condition or a sibling arm's borrow, `if t.len() >
        // 0 { &mut t } else { m }` on one line: that boundary states
        // it, on its own path.)
        let own_at = b.at;
        // (lfM, R2: or in a basic block only another arm's
        // boundaries on this row sit in, `if c { q = r; } else {
        // println!("{}", q); }`: the macro's second loan, at
        // `bb4[13]`, is no boundary's own location, but its block
        // is the `else` block's, never the `if` arm's. So too for
        // the boundary before the fork, `if let Some(x) =
        // v.get(0) { v.last_mut() }`: the arm's loan isn't the
        // scrutinee's.)
        let block = |at: &Location| at.block;
        // (Any place's boundaries: a store the arm makes, `let m2
        // = v.last_mut().unwrap()`, is sampled on m2's column.)
        let all_boundaries = || self.body.model.places.values().chain(self.body.model.places_by_local.values()).flat_map(|p| p.boundaries.iter());
        // (`borrow`: and this place has a borrow boundary on that
        // other leg on this row, which states the lend.)
        let sibling_block = |at: &Location, borrow: bool| {
            let blk = block(at);
            let in_block = |o: &&crate::facts::draw_model::ModelBoundary| o.at.is_some_and(|l| block(&l) == blk);
            let legs: BTreeSet<&Leg> = all_boundaries().filter(|o| o.row == b.row && o.leg != b.leg).filter(in_block).map(|o| &o.leg).collect();
            !legs.is_empty() && !all_boundaries().filter(|o| o.leg == b.leg).any(|o| in_block(&o))
                && (!borrow || self.place.boundaries.iter().any(|o| o.row == b.row && legs.contains(&o.leg) && o.effects.contains(&Fx::Borrow)))
        };
        let other_borrow_block = |at: &Location| own_at.is_some_and(|oa| at.block != oa.block
            && self.body.chain_parts.get(at) != self.body.chain_parts.get(&oa))
            && self.place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Borrow)
                && o.at.is_some_and(|l| l.block == at.block));
        let elsewhere = |a: &&Arrow| own_at.is_some() && {
            let ats: Vec<&Location> = self.body.model.arrow_records.iter().filter(|r| r.arrow == **a).filter_map(|r| r.at.as_ref()).collect();
            let other = |at: &Location, borrow: bool| self.place.boundaries.iter().any(|o|
                (!borrow || o.effects.contains(&Fx::Borrow)) && o.at.is_some_and(|l| l == *at));
            !ats.is_empty() && ats.iter().all(|at| Some(*at) != own_at.as_ref() && (other(at, false) || sibling_block(at, false) || other_borrow_block(at)))
                && ats.iter().any(|at| other(at, true) || sibling_block(at, true) || other_borrow_block(at))
        };
        let mut row_arrows: Vec<&Arrow> = self.arrows_at(b.row).filter(|a| !elsewhere(a)).collect();
        // (tr3: a part's loan is first said as lent to the call it
        // is passed to, then the place that keeps the result. Also demote a
        // `via`-only stored-place arrow when a different direct call on the
        // row took the borrow — e.g. `nested.push(pick(&mut p, &q, flag))`
        // attributes p/q's borrow to `pick`, not `push` — without disturbing
        // `let mut it = v.iter_mut()` or stored closure captures.)
        let row_arrows_for_via = row_arrows.clone();
        let demote_via = |a: &Arrow| -> bool {
            let Arrow::Borrow { lender, holder: Endpoint::Place(_), kind, .. } = a else { return false };
            let mut recs = self.body.model.arrow_records.iter().filter(|r| r.arrow == *a).peekable();
            if recs.peek().is_none() || !recs.all(|r| r.via.is_some()) { return false; }
            let vias: BTreeSet<&str> = self.body.model.arrow_records.iter()
                .filter(|r| r.arrow == *a)
                .filter_map(|r| r.via.as_deref())
                .map(|v| v.trim_end_matches("()").rsplit(['.', ':']).next().unwrap_or(v))
                .collect();
            row_arrows_for_via.iter().any(|other| match other {
                Arrow::Borrow { lender: ol, holder: oh @ Endpoint::Call(_), kind: ok, .. }
                    if ol == lender && ok == kind
                        && protocol_of_endpoint(self.body, oh) != Some(Protocol::Deref) =>
                {
                    endpoint_shown(&self.body.model, oh).is_some_and(|callee| {
                        let c = callee.trim_end_matches("()").rsplit(['.', ':']).next().unwrap_or(&callee);
                        !vias.contains(c)
                    })
                }
                _ => false,
            })
        };
        row_arrows.sort_by_key(|a| {
            (matches!(a, Arrow::Borrow { holder, .. } if protocol_of_endpoint(self.body, holder) == Some(Protocol::Deref)),
                demote_via(a),
                part.is_some() && !matches!(a, Arrow::Borrow { holder, .. } if holder.is_call()))
        });
        for a in row_arrows {
            if let Arrow::Borrow { lender, holder, kind, .. } = a {
                // (Also a field reached through this reference,
                // `self.items`, that the `for` loop's iterator keeps
                // borrowed: stated on the reference's column.)
                let field_through = part.is_none() && self.rap.is_ref()
                    && lender.place().is_some_and(|p| self.column_key().places.iter().any(|parent| parent != p && parent.contains(p)
                        && matches!(p.projection.get(parent.projection.len()), Some(crate::facts::schema::EndProjection::Field(_)))))
                    && { let loans: BTreeSet<usize> = self.body.model.arrow_records.iter().filter(|r| r.arrow == *a).filter_map(|r| r.loan).collect();
                         !loans.is_empty() && loans.iter().all(|l| loop_long.contains(l)) };
                if lends_here(lender) || field_through {
                    let (target, value_type) = arrow_borrow_facts(self.body, self.table, a,
                        self.column_key().places);
                    let kind = LoanKind::from_fact(kind);
                    // (Two loans on the row, two calls' receivers, are each
                    // stated: G6. Arrows of one loan, and the implicit
                    // deref, fold into the first one's clause.)
                    let deref = protocol_of_endpoint(self.body, holder) == Some(Protocol::Deref);
                    // (One drawn arrow can stand for several loans to
                    // calls of one function, `r.len(); … r.len()`:
                    // each loan, at its own effect, is a lend.)
                    let mut per_loan: BTreeMap<Option<usize>, Option<LineKey>> = BTreeMap::new();
                    for r in self.body.model.arrow_records.iter().filter(|r| r.arrow == *a) {
                        let key = r.effect.as_ref().map(|e| self.key_at(e.occurrence.at, 0));
                        let slot = per_loan.entry(r.loan).or_insert(key);
                        *slot = (*slot).min(key).or(key);
                    }
                    if per_loan.is_empty() { per_loan.insert(None, arrow_key(a)); }
                    if per_loan.len() > 1 { per_loan.remove(&None); }
                    for (loan, key) in per_loan {
                        let loans: BTreeSet<usize> = loan.into_iter().collect();
                        // (tr3: a part's loan a `for` loop's iterator keeps is
                        // stated by the column's own lend, `field_through`.)
                        if part.is_some() && !loans.is_empty() && loans.is_subset(&loop_long)
                            && self.place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Borrow)) { continue; }
                        // (txfix8 item 1: a copy of this reference passed by
                        // value, `Box::new(rx)`'s implicit `&*rx`: the call
                        // borrows nothing; what it gets is a copy of the
                        // reference, and the call icon says what is passed.)
                        if !loans.is_empty() && loans.iter().all(|&l| self.table.loan(self.body.function, l).is_some_and(|i| i.by_value_argument)) {
                            let copied = hm::event_dot_ref_copied(name, self.rap.points_to_copy());
                            if !lines.contains(&copied) { lines.push(copied); }
                            if !ds.events.contains(&"duplicate") { ds.events.push("duplicate"); }
                            continue;
                        }
                        if !lends.iter().any(|(h, k, t, _, _, l)| *k == kind && *t == target
                            && (deref || ((loans.is_empty() || l.is_empty()) && h == holder) || !l.is_disjoint(&loans))) {
                            lends.push((holder.clone(), kind, target, value_type, key, loans));
                        }
                    }
                }
            }
        }
        if lends.is_empty() {
            for a in self.arrows_at(b.row) {
                if let Arrow::Return { from, .. } = a {
                    if self.body.model.endpoint_is(from, self.place) || self.body.model.endpoint_is_deref_of(from, self.place) {
                        let kinds: BTreeSet<_> = self.body.model.arrow_records.iter()
                            .filter(|r| r.arrow == *a).filter_map(|r| match r.transfer_kind() {
                                TransferKind::Borrow(kind) => Some(kind), _ => None,
                            }).collect();
                        if let Some(&kind) = kinds.first().filter(|_| kinds.len() == 1) {
                            let (target, ty) = arrow_borrow_facts(self.body, self.table, a, self.column_key().places);
                            if !lends.iter().any(|(_, k, _, _, _, _)| *k == kind)
                                && (self.rap.is_ref() || target == BorrowTarget::Value) {
                                lends.push((Endpoint::Caller, kind, target, ty, arrow_key(a), BTreeSet::new()));
                            }
                        }
                    }
                }
            }
        }
        // D1: a loan into an arm's value whose destination gets it
        // only at the join (the model's `staged_branch_result` record).
        // (S2: or an arm's value a `let` binding gets at the join.)
        let staged_branch_result = |a: &Arrow| self.body.model.arrow_records.iter().find(|r| r.arrow == *a
            && (r.staged_branch_result || r.staged_binding.is_some_and(|sb| sb.init == crate::facts::draw_model::LetInit::Branch)));
        // (Every arm's lender, when the arms share the row: `(if c
        // { &x } else { &s }, 1)`.)
        // (S2: or the value of a block or loop a `let` binding
        // gets where its `let` finishes.)
        let staged_value = |a: &Arrow| staged_branch_result(a).or_else(|| self.body.model.arrow_records.iter()
            .find(|r| r.arrow == *a && r.staged_binding.is_some()));
        let mut staged: Vec<String> = Vec::new();
        for a in self.arrows_at(b.row).filter(|a| !elsewhere(a)) {
            if let (Arrow::Borrow { holder, lender, .. }, Some(r)) = (a, staged_value(a)) {
                let label = r.place_label.clone().filter(|_| r.projected).unwrap_or_else(|| self.body.model.endpoint_wording(lender).to_owned());
                if self.body.model.endpoint_is(holder, self.place) && !staged.contains(&label) { staged.push(label); }
            }
        }
        // (A reborrow through this place that the place doesn't
        // receive, `*s` returned as `s`'s holder when s isn't
        // assigned on the row, isn't a loan it holds.)
        let receives = assigned_here || self.place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Init));
        // (Two loans into the place on one row, `r = &mut a; r = &b;`
        // or `v.push((&p.0, &mut p.1))`: each boundary holds the
        // borrow of its own loans.)
        let own_loan = |a: &Arrow| self.body.model.arrow_records.iter()
            .any(|r| r.arrow == *a && r.loan.is_some_and(|l| b.loans.contains(&l)));
        let has_holder_loan = b.loans.iter().any(|&l| self.table.loan(self.body.function, l)
            .is_some_and(|i| !i.lender_local.is_some_and(|loc| self.place.locals.contains(&loc))));
        let other_loan = |a: &Arrow| has_holder_loan && {
            let mut loans = self.body.model.arrow_records.iter().filter(|r| r.arrow == *a).filter_map(|r| r.loan).peekable();
            loans.peek().is_some() && !loans.any(|l| b.loans.contains(&l))
        };
        let held_here: Vec<&Arrow> = self.arrows_at(b.row).filter(|a| !elsewhere(a) && !other_loan(a)).filter(|a| matches!(a, Arrow::Borrow { holder, lender, .. }
            if self.body.model.endpoint_is(holder, self.place) && (receives || !(self.body.model.endpoint_is(lender, self.place) || self.body.model.endpoint_is_deref_of(lender, self.place))))).collect();
        let own: Vec<&Arrow> = held_here.iter().copied().filter(|a| own_loan(a)).collect();
        let (mut holds, mut kinds) = (Vec::new(), Vec::new());
        for a in if own.is_empty() { held_here } else { own } {
            let Arrow::Borrow { kind, .. } = a else { continue };
            if kinds.contains(kind) { continue; }
            kinds.push(*kind);
            let temporary = self.body.model.arrow_records.iter().filter(|r| r.arrow == *a).filter_map(|r| r.loan)
                .filter_map(|l| self.table.loan(self.body.function, l)).find(|info| info.source == LoanSource::Temporary)
                .and_then(|info| argument_lender_words(self.body, info).or_else(|| temporary_lender_words(&info.lender)).map(|s| (info.loan, s)));
            holds.push((*kind, staged_value(a).map(|_| staged.clone()).or_else(|| b.staged.map(|_| Vec::new())),
                arrow_borrow_facts(self.body, self.table, a, &[]).1, arrow_key(a), temporary));
        }
        // (bkfix 6: a projected lend's part, from its loan records'
        // labels: a variant payload, `the Write payload of *self`,
        // or an element at an index MIR doesn't fix, `(*list)[_]`.)
        Some(BorrowScan { part, part_phrase_ref, lends, holds })
    }

    /// Stage 4e2: handles special-case lends (raw-pointer coercion, part-lends,
    /// unique captures, protocol/for-loop lends) and iterator-held borrow detection.
    #[allow(clippy::too_many_arguments)]
    fn dot_borrow_lend_special(
        &self,
        di: &DotInput<'a>,
        ds: &mut DotState,
        scan: &BorrowScan,
        holder: &Endpoint,
        kind: LoanKind,
        target: BorrowTarget,
        value_type: Option<crate::facts::semantics::ValueType>,
        lend_key: Option<LineKey>,
        lend_loans: &BTreeSet<usize>,
    ) -> Option<LendSpecialOut> {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let res = di.res;
        let after_cell = di.after_cell;
        let loop_long = &di.loop_long;
        let loop_end = &di.loop_end;
        let holder = holder.clone();
        let part = &scan.part;
        let part_phrase_ref = &scan.part_phrase_ref;
        let lends = &scan.lends[..];
        let lend_part = |h: &Endpoint, k: LoanKind| self.lend_part(b.row, part.as_deref(), name, h, k);
        let staged_branch_result = |a: &Arrow| self.staged_branch_result(a);
        let lends_here = |lender: &Endpoint| match part.as_deref() {
            Some(p) => self.body.model.endpoint_wording(lender) == p,
            None => self.body.model.endpoint_is(lender, self.place)
                || self.body.model.endpoint_is_deref_of(lender, self.place)
                || matches!(lender, Endpoint::Static(_)) && endpoint_shown(&self.body.model, lender).as_deref() == Some(name.as_str()),
        };
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let checkpoints = &mut ds.checkpoints;
        let holder_word = self.body.model.endpoint_wording(&holder);
        // (lfN, R8: a lend of the reference itself that no
        // loan fact backs, beside a loan of this kind the
        // facts make through it on this row, `&*p` for
        // `println!("{}", *p)`: the call borrows what p points
        // to, which that loan's clauses state; p itself is
        // only read.)
        if self.rap.is_ref() && lend_loans.is_empty() && !matches!(target, BorrowTarget::Referent | BorrowTarget::Projected)
            && lends.iter().any(|(_, k, t, _, _, loans)| *k == kind && matches!(*t, BorrowTarget::Referent | BorrowTarget::Projected) && !loans.is_empty()) { return None; }
        if lend_key.is_some() { checkpoints.push((lines.len(), lend_key)); }
        let mutable = kind.exclusive();
        let through = target == BorrowTarget::Referent;
        events.push(if mutable { "mutable_lend" } else { "static_lend" });
        // Class 2: reference coerced to a raw pointer (`*const T` / `*mut T`)
        // for a call parameter. Do not claim the place stays borrowed or
        // read-only while the call runs.
        if !lend_loans.is_empty() && lend_loans.iter().all(|&l| self.table.loan(self.body.function, l).is_some_and(|i| i.to_raw_ptr)) {
            let target = part.as_deref()
                .or_else(|| lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)).find_map(|i| {
                    let w = i.lender_place.as_ref().and_then(|p| i.place_wording(p)).unwrap_or(&i.lender);
                    (w.starts_with('*') || w.contains('[')).then_some(w)
                }))
                .unwrap_or(name.as_str());
            let callee = styled_name_html(endpoint_callee(&self.body.model, &holder).unwrap_or(holder_word));
            let addr = if target.starts_with('*') || target.contains('[') {
                format!("The address of {}", styled_name_html(target))
            } else {
                format!("{}'s address", styled_name_html(target))
            };
            let line = format!("{addr} is passed to {callee} as a raw pointer");
            if !lines.contains(&line) { lines.push(line); }
            return None;
        }
        // (tr3: a part with no column of its own is lent to
        // its own holder, never to the row's other calls:
        // `self.n` captured by `map`'s closure beside
        // `self.items.iter()`. Its call icon says how it is
        // passed.)
        // (The call it is passed to, when there is one: a
        // place that keeps the reference the call returns,
        // `l` of `let l = pick(&self.items, …)`, holds it
        // after the call, as its own dot and the strokes say.)
        if let Some(part) = part.as_deref() {
            let call = |h: &Endpoint, loans: &BTreeSet<usize>| h.is_call()
                && self.lend_protocol(b.row, h, loans, &lends_here) != Some(Protocol::Deref);
            let synthetic = |h: &Endpoint| matches!(h, Endpoint::Temporary(_) | Endpoint::Scrutinee(_) | Endpoint::Operand(_));
            // (Its event only with its clause.)
            if !call(&holder, &lend_loans) && lends.iter().any(|(h, k, _, _, _, loans)| *k == kind && call(h, loans)) { events.pop(); return None; }
            // (A macro's formatting temporary, `println!("{}", c.x)`:
            // the macro written; else nothing names it.)
            let by = if synthetic(&holder) {
                match self.macro_or_callee(b.row, AnnKind::Lend { mutable }).filter(|(c, _)| c.ends_with('!')) {
                    Some((m, _)) => styled_name_html(&m),
                    None => { events.pop(); return None }
                }
            } else { self.part_borrower(b.row, &holder, kind, &lend_loans, &lends_here) };
            if by.is_empty() { events.pop(); return None; }
            // (Who keeps the loan after the call: the place its
            // result is stored in, `it`, or a `for` loop's iterator.)
            let mut kept: Vec<String> = Vec::new();
            if call(&holder, &lend_loans) {
                for (h, k, _, _, _, loans) in lends {
                    if *k != kind || call(h, loans) || synthetic(h) || loans.is_disjoint(&lend_loans) && !loans.is_empty() { continue; }
                    let mut w = self.part_borrower(b.row, h, kind, loans, &lends_here);
                    // (sp3 P1: a binding that keeps it only on some paths.)
                    if let Some(words) = h.place().zip(self.loans_issue(loans)).and_then(|(p, at)| receipt_words(self.body, p, b.row, at)) {
                        if !w.is_empty() { w = format!("{w} {}", words.to_html()); }
                    }
                    if !w.is_empty() && !kept.contains(&w) { kept.push(w); }
                }
                // (The place the loan's reference is first stored in.)
                if let Some(k) = self.keepers_phrase(b.row, &lend_loans) {
                    let w = k.to_html();
                    if !kept.contains(&w) { kept.push(w); }
                }
                if !lend_loans.is_disjoint(&loop_long) || after_cell.is_some_and(|c| c.lent.iter().any(|l| lend_loans.contains(&l.loan) && l.iterator.is_some())) {
                    let w = hm::LOOP_ITERATOR_HOLDER.to_owned();
                    if !kept.contains(&w) { kept.push(w); }
                }
            }
            let referent = (kind == LoanKind::Unique).then(|| self.unique_capture_referent(&lend_loans)).flatten();
            let line = if let Some(referent) = referent {
                hm::closure_reborrows_referent(&by, &referent)
            } else if kind == LoanKind::Unique {
                let p = part_phrase_ref.as_ref().map_or_else(|| styled_name_html(part), PlacePhrase::to_html);
                format!("{p} is captured by a unique immutable borrow in {by} through {n}; other code cannot use {p} while this capture is live")
            } else {
                // (txfix18 C099: a loan of what the part points to,
                // `self.0.is_empty()` with `self.0: &str` borrowing `*self.0`
                // (MIR `&(*_4)`, `_4 = copy (*_1).0`): the part itself, the
                // field, isn't borrowed.)
                let behind = PlacePhrase::lead("the data behind ", PlacePhrase::code(part));
                let p_b = if !lend_loans.is_empty() && lend_loans.iter().all(|&l| self.table.loan(self.body.function, l)
                    .is_some_and(|i| i.lender.strip_prefix('*') == Some(part))) { hm::Borrower::Phrase(&behind) }
                    else { part_phrase_ref.as_ref().map_or(hm::Borrower::Code(part), hm::Borrower::Phrase) };
                hm::event_dot_lend_unseen_part(p_b, name, &by, kind, self.rap.is_ref(), &kept)
            };
            if lines.contains(&line) { events.pop(); } else {
                let sk = if kind != LoanKind::Unique && kept.is_empty() {
                    let by_plain = strip_html_spans(&by);
                    let call_name = (!by_plain.contains(' ') && !by_plain.is_empty()).then_some(by_plain);
                    StmtKind::LendTo { place: part.to_string(), call: call_name, through: false }
                } else { StmtKind::Plain };
                push_meta(lines, metas, line, LineMeta::kind(sk));
            }
            return None;
        }
        // (E0501: neither r nor *r can be used while the
        // capture is live. The typed lend below names the
        // referent; this names the captured place itself.)
        let unique_holder = if holder.is_closure_call() {
            PlacePhrase::closure_passed_to(holder_word.trim_end_matches("()"))
        } else {
            PlacePhrase::code(holder_word)
        };
        if kind == LoanKind::Unique {
            lines.push(match self.unique_capture_referent(&lend_loans) {
                Some(referent) => hm::closure_reborrows_referent(&unique_holder.to_html(), &referent),
                None => format!("{n} is captured by a unique immutable borrow in {}; other code cannot use {n} while this capture is live", unique_holder.to_html()),
            });
        }
        if self.arrows_at(b.row).any(|a| matches!(a, Arrow::Borrow { lender, holder: h, kind: k, .. }
            if lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind) && staged_branch_result(a).is_some())
        {
            let h_phrase = self.holder_phrase(&holder, &lend_loans)
                .unwrap_or_else(|| PlacePhrase::code(holder_word));
            let part_phrase = lend_part(&holder, kind);
            let field = holder.place().is_some_and(|p| !p.projection.is_empty());
            let line = hm::event_dot_lend_typed(name, &h_phrase, kind, target, value_type, Some(field), part_phrase.as_ref().map(hm::Borrower::Phrase), self.rap.is_ref());
            let sk = if !through {
                StmtKind::LendTo { place: name.clone(), call: None, through: false }
            } else { StmtKind::Plain };
            push_meta(lines, metas, line, LineMeta::kind(sk));
            if mutable && self.rap.is_ref() && !lend_loans.is_empty()
                && lend_loans.iter().all(|l| self.body.aggregate_reservations.contains(l)) {
                lines.push(hm::aggregate_reservation(name, &self.body.model.endpoint_phrase(&holder)));
            }
            return None;
        }
        if kind == LoanKind::Unique {
            let part_phrase = lend_part(&holder, kind);
            lines.push(hm::event_dot_lend_typed(name, &unique_holder, kind, target, value_type, None, part_phrase.as_ref().map(hm::Borrower::Phrase), self.rap.is_ref()));
            return None;
        }
        let macro_by = self.macro_or_callee(b.row, AnnKind::Lend { mutable }).filter(|(c, _)| c.ends_with('!'));
        let call_is_self = |holder: &Endpoint| match holder.call_at().and_then(|at| self.body.model.calls.get(&at)).and_then(|c| c.callable_place.as_ref()) {
            Some(cp) => self.column_key().places.contains(cp),
            None => holder_word == name.as_str(),
        };
        let for_loop_direct = || self.body.model.arrow_records.iter().any(|r| matches!(&r.arrow,
            Arrow::Borrow { lender, holder: h, kind: k, row }
                if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind)
            && r.protocol == Some("for-loop"));
        if let Some(p) = self.lend_protocol(b.row, &holder, &lend_loans, &lends_here)
            .filter(|p| macro_by.is_none() && !matches!(p, Protocol::Deref | Protocol::Pattern)
                && (*p != Protocol::Call || call_is_self(&holder))
                // For a `for` loop iterator borrowing through a shared reference
                // (`for v in (Iter { next: Some(head) })`) or through a
                // non-desugared container (`for r in vec![&g]`), let the
                // dedicated `iterated` / ref-through-iterator path below run
                // so it preserves "keeps this borrow live until the loop ends"
                // and avoids claiming `&T` is read-only.
                && (*p != Protocol::ForLoop || (!(self.rap.is_ref() && !self.rap.is_mutref() && through) && for_loop_direct())))
        {
            let how = if mutable { "mutably" } else { "immutably" };
            // (D52: the indexing as written, `v[0]`, by the
            // operator call the borrow is passed to.)
            let written: BTreeSet<String> = self.body.model.arrow_records.iter().filter(|r| matches!(&r.arrow,
                    Arrow::Borrow { lender, holder: h, kind: k, row } if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
                .filter_map(|r| r.at.as_ref().and_then(|at| self.body.operator_borrows_at.get(&(at.clone(), holder.clone()))))
                .filter_map(|(method, expression)| expression.as_deref().map(|e| hm::operator_borrower_phrase(method, Some(e)).to_html())).collect();
            let what = match p {
                Protocol::ForLoop => "the `for` loop's iterator".to_owned(),
                // (D22: the call as written; never the trait
                // method it desugars to, `call_mut`.)
                Protocol::Call => {
                    let empty = holder.call_at().and_then(|at| self.body.model.calls.get(&at)).is_some_and(|c| c.empty_closure_args);
                    if empty { format!("the call {}", styled_name_html(&format!("{name}()"))) }
                    else { format!("the call to {}", styled_name_html(name)) }
                }
                Protocol::Try => "the `?` operator".to_owned(),
                Protocol::Index => match (written.len(), written.first()) {
                    (1, Some(html)) => html.clone(),
                    _ => "the indexing".to_owned(),
                },
                Protocol::Deref | Protocol::Pattern => unreachable!("filtered above"),
            };
            let borrowed = if self.rap.is_ref() && through { format!("the value reached through {n}") }
                else { format!("{n}'s {res}") };
            let repointed_while_live = mutable && self.rap.is_mutref() && self.rap.is_mut() && through
                && lend_loans.iter().any(|&l| self.table.loan(self.body.function, l).is_some_and(|i| i.lender_reassigned_while_live));
            let text = if repointed_while_live {
                format!("{borrowed} is {how} borrowed by {what}; the reference {n} holds can't be used while the borrow is live, but {n} itself can be given a new reference")
            } else if mutable { format!("{borrowed} is {how} borrowed by {what}; {n} can't be used while the borrow is live") }
                else if self.interior_or_generic() { format!("{borrowed} is {how} borrowed by {what}; {}", hm::shared_borrow_interior_clause(&n)) }
                // (fubatch1 item 5: a shared reborrow of the data
                // behind a shared reference, `&v[0]` with `v: &[T]`,
                // restricts that data, not the reference: `v` can
                // still be read and given another reference.)
                else if self.rap.is_ref() && !self.rap.is_mutref() && through { format!("{borrowed} is {how} borrowed by {what}") }
                else { format!("{borrowed} is {how} borrowed by {what}; {n} is read-only while the borrow is live") };
            let sk = match p {
                Protocol::Call => StmtKind::LendTo { place: name.clone(), call: Some(name.clone()), through: self.rap.is_ref() && through },
                _ => StmtKind::LendTo { place: name.clone(), call: None, through: self.rap.is_ref() && through },
            };
            push_meta(lines, metas, text, LineMeta::kind(sk));
            return None;
        }
        // (Only where the iterator holds it after this boundary:
        // `LoanMaker(&n)` stores n's loan in maker, though the
        // loop's iterator releases it later.)
        let held_by_iterator = after_cell.is_some_and(|c| c.lent.iter().any(|l| lend_loans.contains(&l.loan) && l.iterator.is_some()));
        let iterated = (!lend_loans.is_empty() && lend_loans.is_subset(&loop_end) && held_by_iterator && matches!(kind, LoanKind::Shared | LoanKind::Mutable))
            .then(|| if self.rap.is_ref() && through {
                Some(hm::event_dot_lend_through_ref_to_loop_iterator(name, mutable, self.rap.is_mutref(), value_type.map_or(self.rap.points_to_copy(), |t| !t.resource)))
            } else if self.rap.is_ref() {
                // (A field reached through the reference, `self.items`.)
                lend_loans.iter().find_map(|&id| self.table.loan(self.body.function, id))
                    .map(|i| i.reference_label.clone().unwrap_or_else(|| i.lender.clone()))
                    .filter(|l| l.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.')))
                    .map(|part| hm::event_dot_lend_field_through_ref_to_loop_iterator(&part, mutable, self.rap.is_mutref()))
            } else {
                Some(hm::event_dot_lend_to_loop_iterator(name, mutable, self.rap.holds_value()))
            }).flatten();
        Some(LendSpecialOut { mutable, through, held_by_iterator, iterated })
    }

    /// Stage 4e3: selects matching lend annotations and resolves the borrower `by`
    /// phrase, stored-keeper, guard, and deref-store wording for one lend.
    #[allow(clippy::too_many_arguments)]
    fn dot_borrow_lend_resolve_by<'b>(
        &'b self,
        di: &DotInput<'a>,
        ds: &mut DotState,
        scan: &BorrowScan,
        holder: &Endpoint,
        kind: LoanKind,
        lend_loans: &BTreeSet<usize>,
        spec: &LendSpecialOut,
    ) -> Option<LendByOut<'b>> {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let holder = holder.clone();
        let part = &scan.part;
        let lends_here = |lender: &Endpoint| match part.as_deref() {
            Some(p) => self.body.model.endpoint_wording(lender) == p,
            None => self.body.model.endpoint_is(lender, self.place)
                || self.body.model.endpoint_is_deref_of(lender, self.place)
                || matches!(lender, Endpoint::Static(_)) && endpoint_shown(&self.body.model, lender).as_deref() == Some(name.as_str()),
        };
        let holder_word = self.body.model.endpoint_wording(&holder);
        let mutable = spec.mutable;
        let iterated = &spec.iterated;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let call_records: Vec<_> = self.body.model.arrow_records.iter().filter(|r|
            matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                if *row == b.row && lends_here(lender)
                    && *h == holder && LoanKind::from_fact(k) == kind))
            .flat_map(|r| r.call.iter().chain(r.loan
                .and_then(|id| self.table.loan(self.body.function, id))
                .and_then(|loan| loan.to_call.as_ref())).map(move |c| (r, c))).collect();
        let calls: BTreeSet<&String> = call_records.iter().map(|(_, c)| *c).collect();
        // (BORROW.holder/CALL: the row's lend annotations, except
        // those naming the call another loan of this place on the
        // row is passed to: `&o` held by x beside `o.as_mut()`.
        // An implicit `deref` names no call.)
        let loan_calls = |r: &'a crate::facts::draw_model::ArrowRecord| r.call.iter().chain(r.loan
            .and_then(|id| self.table.loan(self.body.function, id))
            .and_then(|loan| loan.to_call.as_ref())).map(move |c| (r, c)).collect::<Vec<_>>();
        // (CR48: a call by the occurrences its record and that
        // record's loan reach.)
        let written = |(r, c): &(&crate::facts::draw_model::ArrowRecord, &String)| protocol_in(self.body,
            self.body.model.arrow_records.iter().filter(|x| std::ptr::eq(*x, *r) || r.loan.is_some() && x.loan == r.loan), b.row, c)
            != Some(Protocol::Deref);
        // (A call name as an annotation names it: `closure map`,
        // the closure passed to map, is map's.)
        let bare = |c: &str| c.strip_prefix("closure ").unwrap_or(c).trim_end_matches("()").to_owned();
        let mut own_calls: BTreeSet<String> = call_records.iter().filter(|rc| written(rc)).map(|(_, c)| bare(c)).collect();
        // (txfix23 C018: a lend whose holder is the call itself, `v.first()`
        // in an `if let`'s scrutinee, is that call's.)
        if matches!(holder, Endpoint::Call(_)) && protocol_of_endpoint(self.body, &holder) != Some(Protocol::Deref) {
            own_calls.extend(endpoint_shown(&self.body.model, &holder).map(|c| bare(&c)));
        }
        // (The calls other loans of this place on the row go to:
        // not this lend's loans, whichever arrow draws them.)
        let other_calls: BTreeSet<String> = self.body.model.arrow_records.iter().filter(|r|
            matches!(&r.arrow, Arrow::Borrow { lender, row, .. }
                if *row == b.row && lends_here(lender))
                && !r.loan.is_some_and(|l| lend_loans.contains(&l)))
            .flat_map(loan_calls).filter(|rc| written(rc)).map(|(_, c)| bare(c))
            // (txfix23 C018: or the call another lend of this place on the
            // row goes to as its holder, `v.first()` in `if let Some(_x) =
            // v.first() { let _c = || v.len(); }`: the closure's capture is
            // not first's borrow.)
            .chain(self.body.model.arrow_records.iter().filter_map(|r| match &r.arrow {
                    Arrow::Borrow { lender, holder: h @ Endpoint::Call(_), row, .. } if *row == b.row && lends_here(lender)
                        && protocol_of_endpoint(self.body, h) != Some(Protocol::Deref)
                        && r.loan.is_some_and(|l| !lend_loans.contains(&l)) => endpoint_shown(&self.body.model, h),
                    _ => None,
                }).map(|c| bare(&c)))
            .filter(|c| !own_calls.contains(c)).collect();
        let about_this = |a: &&BodyAnnotation| !other_calls.iter().any(|c|
            a.ingredients.iter().any(|i| matches!(i, Ingredient::Callee(_))) && ann_matches_callee(a, Some(c)));
        let mut lend_anns: Vec<&BodyAnnotation> = self.annotations(b.row, AnnKind::Lend { mutable }).into_iter().filter(about_this).collect();
        // (`annotations` gives the first call's on a row with two:
        // the second call's are the row's others of its MIR call.)
        if lend_anns.is_empty() && !own_calls.is_empty() {
            lend_anns = self.body.annotations.iter().filter(|a| a.line == b.row && a.place == *name
                && a.kind.same_effect(AnnKind::Lend { mutable }))
                .filter(|a| own_calls.iter().any(|c| ann_matches_callee(a, Some(c)))).collect();
        }
        // (CR48: of a row's calls, `v[index(&v)].len()`, the
        // annotations of the call this lend's loans go to,
        // by its occurrence, where one names it.)
        let names_own = |a: &&BodyAnnotation| a.ingredients.iter().any(|i| matches!(i, Ingredient::Callee(c)
            if own_calls.iter().any(|o| o == c || c.rsplit("::").next() == Some(o.as_str()))));
        if lend_anns.iter().any(names_own) { lend_anns.retain(names_own); }
        else if !own_calls.is_empty() {
            let row_own: Vec<&BodyAnnotation> = self.body.annotations.iter().filter(|a| a.line == b.row && a.place == *name
                && a.kind.same_effect(AnnKind::Lend { mutable })).filter(names_own).collect();
            if !row_own.is_empty() { lend_anns = row_own; }
        }
        // (lfM, R2: the callee comes from this lend's own kind.
        // `same_effect` pairs a shared and a mutable lend, so
        // on `if let Some(x) = v.get(0) { v.last_mut() }` the
        // mutable loan took get's annotation, "mutably
        // borrowed by get", though get takes `&self`. Keep
        // the annotations of this lend's mutability; where the
        // nearest ones are all of the other kind, take the
        // row's of this kind.)
        let exact = AnnKind::Lend { mutable };
        let other = AnnKind::Lend { mutable: !mutable };
        if !lend_anns.iter().any(|a| a.kind == other) {
        } else if lend_anns.iter().any(|a| a.kind == exact) {
            lend_anns.retain(|a| a.kind == exact);
        } else if !lend_anns.is_empty() {
            let row_exact: Vec<&BodyAnnotation> = self.body.annotations.iter()
                .filter(|a| a.line == b.row && a.place == *name && a.kind == exact).filter(about_this).collect();
            if !row_exact.is_empty() { lend_anns = row_exact; }
        }
        // (D19: an operator's call is the expression written, never the
        // trait's method: `the comparison a == b`, not `the call eq()`.)
        let operator_by: Option<(String, PlacePhrase)> = {
            let records: Vec<_> = self.body.model.arrow_records.iter().filter(|r|
                matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                    if *row == b.row && lends_here(lender)
                        && *h == holder && LoanKind::from_fact(k) == kind)).collect();
            let words: BTreeSet<(String, PlacePhrase)> = records.iter()
                .filter_map(|r| r.at.as_ref().and_then(|at| self.body.operator_borrows_at.get(&(at.clone(), holder.clone()))))
                .map(|(method, expression)| (method.clone(), hm::operator_borrower_phrase(method, expression.as_deref()))).collect();
            (words.len() == 1).then(|| words.into_iter().next().unwrap_or_default())
        };
        let named_by_call = lend_anns.iter().flat_map(|a| a.ingredients.iter()).any(|i| matches!(i, Ingredient::Macro(_) | Ingredient::Callee(_))) || calls.len() == 1;
        // (sp3 P1: the holder's own phrase, where it names the borrower.)
        let holder_by = (!named_by_call).then(|| self.holder_phrase(&holder, &lend_loans)).flatten();
        let by: PlacePhrase = lend_anns.iter().flat_map(|a| a.ingredients.iter()).find_map(|i| match i {
                Ingredient::Macro(m) | Ingredient::Callee(m) => Some(m.clone()),
                _ => None,
            })
            // (An annotation naming the trait's method, `deref`; an operator's
            // symbol, `==`, stays.)
            .map(|m| match &operator_by {
                Some((method, words)) if m.trim_end_matches("()") == method => words.clone(),
                _ => if let Some(c) = m.strip_prefix("the closure passed to ") {
                    PlacePhrase::closure_passed_to(c)
                } else if let Some(c) = m.strip_prefix("closure ") {
                    PlacePhrase::closure_passed_to(c.trim_end_matches("()"))
                } else {
                    PlacePhrase::code(m)
                },
            })
            .or_else(|| (calls.len() == 1).then(|| operator_by.clone().map(|(_, words)| words)
                .unwrap_or_else(|| {
                    // (A closure's capture is the closure's: no call of it.)
                    let call = calls.first().unwrap().trim_end_matches("()");
                    if let Some(c) = call.strip_prefix("closure ") {
                        PlacePhrase::closure_passed_to(c)
                    } else if holder.is_closure_call() || self.body.model.arrow_records.iter().any(|r| matches!(&r.arrow,
                        Arrow::Borrow { lender, holder: h, row, .. } if *row == b.row && lends_here(lender) && h.is_closure_call())
                        && r.loan.is_some_and(|l| lend_loans.contains(&l))) {
                        // (sp1 A1: the loan is the capture of the closure MIR
                        // builds, `{closure} { k: move _8 }`, passed to the
                        // call, whatever later keeps that closure: the closure
                        // borrows it, not the call.)
                        PlacePhrase::closure_passed_to(call)
                    } else {
                        PlacePhrase::lead("the call ", PlacePhrase::code(format!("{call}()")))
                    }
                })))
            .or_else(|| self.holder_phrase(&holder, &lend_loans))
            // (D53: a reference the program puts into an
            // aggregate, `let _ = (&e, &f)`: that aggregate.)
            .or_else(|| self.consumer_phrase(b, Fx::Borrow).map(|into| PlacePhrase::lead("a reference in ", into)))
            .unwrap_or_else(|| PlacePhrase::plain("a reference"));
        // (lfE: no loan of this place goes to the call, only the
        // reference another call on the row returned from its loan,
        // `println!("{}", p.x())`: this place stays borrowed through
        // that reference, which the call reads, the row's transfer.)
        if lend_loans.is_empty() && !self.rap.is_ref() && holder.is_call() {
            if let Some(call) = endpoint_shown(&self.body.model, &holder) {
                let via: BTreeSet<&str> = self.body.model.transfers.iter().filter(|t| t.row == b.row && t.destination == call)
                    .filter_map(|t| t.source.strip_prefix("a shared reference to the value returned by ").or_else(|| t.source.strip_prefix("a mutable reference to the value returned by "))).collect();
                let own: BTreeSet<String> = self.body.model.arrow_records.iter().filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, row, .. } if *row == b.row && lends_here(lender)))
                    .filter_map(|r| r.loan).filter_map(|l| self.table.loan(self.body.function, l)).filter_map(|i| i.to_call.clone()).collect();
                if let [callee] = via.iter().filter(|c| own.iter().any(|o| c.rsplit('.').next() == Some(o.as_str()))).collect::<Vec<_>>()[..] {
                    lines.push(if mutable { format!("{n} stays mutably borrowed through the reference returned by {}, which {} uses; {n} can't be used while the borrow is live", styled_name_html(callee), styled_name_html(&call)) }
                        else { format!("{n} stays borrowed through the reference returned by {}, which {} reads; {n} is read-only while the borrow is live", styled_name_html(callee), styled_name_html(&call)) });
                    return None;
                }
            }
        }
        // (bkfix 1: a macro's own call's hand-off of another
        // drawn column's place, `p.y`, that MIR names by this
        // one, `p`: that column's lend, stated there.)
        if lend_loans.is_empty() && holder.is_call() {
            let drawn = |p: &PlaceId| self.cols.column_for_place(self.body.function.body, p).is_some();
            let recs: Vec<_> = self.body.model.arrow_records.iter().filter(|r| matches!(&r.arrow,
                Arrow::Borrow { lender, holder: h, row, .. } if lends_here(lender) && *h == holder && *row == b.row)).collect();
            if !recs.is_empty() && recs.iter().all(|r| drawn_by_alias(self.body, r, &drawn)) { events.pop(); return None; }
        }
        // (D23: a reference an implicit dereference made and a place
        // keeps is borrowed by that place, `d.a`; the dereference is
        // named only where nothing keeps its reference.)
        // (lfJ, K2/D23: a call that stores the reference it is
        // given, `refs.extend([&s])`: the place it stores it
        // in keeps the borrow, as the model's arrow on this row
        // says, "Immutable borrow from s to refs (via extend)".)
        // (Not for a reference's slot or referent: the loan
        // it lends is a reborrow whose kind and keeper the
        // hold-end clauses state, #1570.)
        let stored_keeper = (holder.is_call() && !self.rap.is_ref()).then(|| {
            let callee = endpoint_shown(&self.body.model, &holder)?;
            let kept: BTreeSet<(PlaceId, String)> = self.body.model.arrow_records.iter().filter_map(|r| match &r.arrow {
                Arrow::Borrow { lender, holder: k, kind: kk, row } if *row == b.row && lends_here(lender) && LoanKind::from_fact(kk) == kind
                    // (A method call's via is its receiver path, `w.view`,
                    // the lend's callee its method, `view`: K2, lfL.)
                    && r.via.as_deref().is_some_and(|v| { let v = v.trim_end_matches("()");
                        v == callee || v.rsplit(['.', ':']).next() == callee.rsplit(['.', ':']).next() }) => match k {
                    Endpoint::Place(p) => Some((p.clone(), endpoint_shown(&self.body.model, k)?)),
                    Endpoint::Static(_) => Some((r.to_places.first()?.clone(), endpoint_shown(&self.body.model, k)?)),
                    _ => None,
                },
                _ => None,
            }).collect();
            // (Only a place that exists on this row: a pattern's
            // binding on a later row, `match v.get(0) { Some(x)
            // => … }`, keeps it only if its pattern matches,
            // which the keeper clause says.)
            (kept.len() == 1).then(|| kept.into_iter().next()).flatten()
                .filter(|(id, _)| self.body.model.place_at(id).is_some_and(|p| p.boundaries.iter().any(|o| o.row == b.row)))
                .filter(|(id, _)| !pattern_row(self.body, b.row, id))
                // (Nor a shared reference keeping a mutable loan,
                // `result = downgrade(&mut text)`: "mutably
                // borrowed by result" would read as result
                // holding a `&mut`.)
                .filter(|(id, _)| !(mutable && self.table.column_value_type(self.body.function, id)
                    .is_some_and(|t| t.reference == Some(LoanKind::Shared))))
                .map(|(_, name)| name)
        }).flatten();
        // (K2, lfL: the lend's own arrow goes to the place a
        // call's result stores the reference in, `o.inner =
        // w.view()`, by that call: the place keeps the borrow,
        // D23, not the call the annotation names.)
        // (Only a field the row's store overwrites with the
        // call's result: a binding keeping an iterator or a
        // loop item states its keeper as before.)
        let by_plain_init = by.to_plain();
        let call_keeper = (holder_word.contains('.') && matches!(holder, Endpoint::Place(_)) && !self.rap.is_ref()
            && self.body.model.arrow_records.iter().any(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: kk, row }
                if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(kk) == kind)
                && r.via.as_deref().is_some_and(|v| v.trim_end_matches("()").rsplit(['.', ':']).next()
                    == by_plain_init.trim_end_matches("()").rsplit(['.', ':']).next())))
            .then(|| endpoint_shown(&self.body.model, &holder)).flatten()
            .filter(|_| !(mutable && self.body.model.arrow_records.iter().filter(|r| r.loan.is_some_and(|id| lend_loans.contains(&id)) && arrow_row(&r.arrow) == b.row)
                .flat_map(|r| &r.to_places).any(|p| self.table.column_value_type(self.body.function, p)
                    .is_some_and(|t| t.reference == Some(LoanKind::Shared)))));
        let by = if by_plain_init == "an implicit dereference" {
            self.keepers_phrase(b.row, &lend_loans).unwrap_or(by)
        } else if let Some(k) = stored_keeper.or(call_keeper) {
            PlacePhrase::code(k)
        // (A closure lent to its own call, `add_one(5)`: the
        // borrower is the call, not the closure.)
        } else if by_plain_init.trim_end_matches("()") == name.as_str() && holder.is_call() {
            PlacePhrase::lead("the call to ", PlacePhrase::code(by_plain_init.trim_end_matches("()")))
        // (Compound assignment borrow dots name the operator symbol, `+=`.)
        } else if holder.is_call() && by_plain_init.ends_with("_assign") {
            crate::facts::draw_model::operator_symbol_of(&by_plain_init).map_or(by, PlacePhrase::code)
        } else { by };
        // (D22: a loan into what a `for` loop takes, `for r in
        // [&e, &g]`, is held by the loop's iterator, not by the
        // `into_iter` the loop calls.)
        let by = if self.body.model.arrow_records.iter().any(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, row, .. }
            if *row == b.row && lends_here(lender) && *h == holder) && into_loop(self.body, r)) {
            PlacePhrase::plain(hm::LOOP_ITERATOR_HOLDER)
        } else { by };
        let said_iterator = iterated.is_some();
        // (D36: `x = y;` of a shared reference, which MIR
        // reborrows, is the copy the student wrote.)
        let copied = self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
            Arrow::Borrow { lender, holder: h, row, kind: "shared" } if *row == b.row && lends_here(lender) && *h == holder => r.copied_reference.as_ref(),
            _ => None,
        });
        // (F2: the borrow a match guard's binding reads the
        // scrutinee through, MIR's `RefForGuard`: held by the
        // binding while the guard runs.)
        let guards: BTreeSet<(String, Option<String>)> = lend_loans.iter()
            .filter_map(|&l| self.table.loan(self.body.function, l)).filter_map(|i| i.guard.clone()).collect();
        let guard = (guards.len() == 1).then(|| guards.into_iter().next()).flatten().filter(|_| !mutable);
        // (tr2: a reference stored through another one,
        // `*el = &t1`: kept in what that one points to, not
        // by it.)
        // (K2, D23: a field reached through a reference, `rh.r =
        // &t`, is the field of what that reference points to,
        // `hold.r`, which keeps the loan.)
        // A reference can pass through an unnamed aggregate
        // before reaching its binding (for example dbg!'s
        // tuple). Name the proven direct holder, not a field
        // suffix left over from that staging value.
        let direct: BTreeSet<_> = lend_loans.iter().filter_map(|&id| self.table.loan(self.body.function, id))
            .flat_map(|info| &info.direct_holders).collect();
        let by = if matches!(holder, Endpoint::Place(_)) && by.to_plain() == holder_word && direct.len() == 1 {
            direct.first().filter(|p| p.projection.is_empty())
                .filter(|p| self.table.column_value_type(self.body.function, p).is_some_and(|t| t.reference.is_some()))
                .and_then(|p| self.table.column_name(self.body.function, p)).map(PlacePhrase::code).unwrap_or(by)
        } else { by };
        let by_plain_cur = by.to_plain();
        let keeper_via = field_keeper(self.body, holder_word, &self.body.model.arrow_records.iter().filter(|r| r.loan.is_some_and(|id| lend_loans.contains(&id)) && arrow_row(&r.arrow) == b.row).filter_map(|r| r.destination_place.clone()).collect::<Vec<_>>(), b.row).filter(|_| by_plain_cur == holder_word || by_plain_cur == styled_name_html(holder_word))
            .map(|keeper| (keeper, holder_word.trim_start_matches("(*").split(['.', ')']).next().unwrap_or_default().to_owned()));
        let by = keeper_via.as_ref().map_or(by, |(keeper, _)| PlacePhrase::code(keeper.clone()));
        // A field can receive a borrow in the branch result before
        // the destination binding itself is initialized.
        // (txfix28 C045: so can the binding itself, `let r = 'blk: { if c
        // { break 'blk &h; } &k };`: r doesn't exist until L52.)
        let preparing = self.body.model.arrow_records.iter().any(|r| r.preparing && r.loan.is_some_and(|id| lend_loans.contains(&id))
            && matches!(&r.arrow, Arrow::Borrow { holder: h, .. } if *h == holder));
        let by = if preparing || holder.place().and_then(|p| self.body.model.place_at(p)).is_some_and(|p| staged_on_leg(p, &b.leg, b.row))
            && by.to_plain() == holder_word {
            PlacePhrase::lead("the value being prepared for ", by)
        } else { by };
        // (sp3 P1: a pattern's binding that holds the loan only where its
        // pattern matches, `if let Some(y) = &b`: the test borrows b on both
        // edges, y keeps the reference on one.)
        let named_holder = holder_by.is_some_and(|h| by == h || by == PlacePhrase::lead("the value being prepared for ", h));
        let by = match holder.place().zip(self.loans_issue(lend_loans)).and_then(|(p, at)| receipt_words(self.body, p, b.row, at)) {
            Some(words) if named_holder => by.with_plain(" ").with(words),
            _ => by,
        };
        let stored_through = (iterated.is_none() && copied.is_none()).then(|| {
            let indirect = lend_loans.iter().any(|&id| self.table.loan(self.body.function, id)
                .and_then(|l| l.issue).is_some_and(|at| self.body.flow.references.exposure.indirect.contains_key(&at)));
            let holders = self.body.model.arrow_records.iter()
                .filter(|r| r.loan.is_some_and(|id| lend_loans.contains(&id)) && arrow_row(&r.arrow) == b.row)
                .filter_map(|r| r.destination_place.clone()).collect::<Vec<_>>();
            deref_store_words(self.body, &holders, b.row, indirect)
        }).flatten();
        Some(LendByOut { lend_anns, by, said_iterator, copied: copied.cloned(), guard, keeper_via, stored_through })
    }

    /// Stage 4e4: emits the primary borrow/lend clause, reservation/aggregate-borrow
    /// notes, through-reference notes, and loop-long borrow notes.
    #[allow(clippy::too_many_arguments)]
    fn dot_borrow_lend_primary_clause(
        &self,
        di: &DotInput<'a>,
        ds: &mut DotState,
        scan: &BorrowScan,
        holder: &Endpoint,
        kind: LoanKind,
        target: BorrowTarget,
        value_type: Option<crate::facts::semantics::ValueType>,
        lend_loans: &BTreeSet<usize>,
        spec: &LendSpecialOut,
        by_out: &LendByOut<'_>,
    ) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let loop_long = &di.loop_long;
        let loop_end = &di.loop_end;
        let part = &scan.part;
        let lends_here = |lender: &Endpoint| match part.as_deref() {
            Some(p) => self.body.model.endpoint_wording(lender) == p,
            None => self.body.model.endpoint_is(lender, self.place)
                || self.body.model.endpoint_is_deref_of(lender, self.place)
                || matches!(lender, Endpoint::Static(_)) && endpoint_shown(&self.body.model, lender).as_deref() == Some(name.as_str()),
        };
        let holder = holder.clone();
        let holder_word = self.body.model.endpoint_wording(&holder);
        let lend_part = |h: &Endpoint, k: LoanKind| self.lend_part(b.row, part.as_deref(), name, h, k);
        let mutable = spec.mutable;
        let through = spec.through;
        let held_by_iterator = spec.held_by_iterator;
        let iterated = &spec.iterated;
        let by = by_out.by.clone();
        let said_iterator = by_out.said_iterator;
        let copied = by_out.copied.as_ref();
        let guard = &by_out.guard;
        let keeper_via = &by_out.keeper_via;
        let stored_through = by_out.stored_through.clone();
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let lend_at = lines.len();
        let mut lend_through: Option<bool> = None;
        // The address used to store a shared reference need not be
        // the place receiving it. Name the write, not a guessed holder.
        let indirect = lend_loans.iter().find_map(|&id| {
            let at = self.table.loan(self.body.function, id)?.issue?;
            let pointer = self.body.flow.references.exposure.indirect.get(&at)?;
            self.body.model.place_wording(&PlaceId::local(*pointer))
        });
        let stored = self.loans_issue(lend_loans)
            .and_then(|at| self.body.flow.references.written_slot(at))
            .filter(|r| !mutable && self.rap.is_ref() && holder.place().is_some_and(|p| p.local==r.other_pointer))
            .and_then(|r| {
                let dest = if r.slot_stable {
                    styled_name_html(self.body.model.place_wording(&PlaceId::local(r.slot))?)
                } else {
                    styled_name_html(&format!("*{}", self.body.model.place_wording(&PlaceId::local(r.slot_pointer))?))
                };
                let target = if self.rap.is_ref() && through {
                    self.body.model.place_wording(&PlaceId::local(r.after.2)).map(styled_name_html)
                } else {
                    None
                };
                Some((dest, target))
            });
        if let Some((slot, target)) = stored {
            let referent = target.as_deref().unwrap_or(n.as_str());
            lines.push(format!("The call stores a shared reference to {referent} in {slot}. {referent} is read-only while borrowed"));
        } else if let Some(pointer) = indirect.filter(|_| stored_through.is_none() && !mutable && !self.rap.is_ref()) {
            let what = if self.rap.holds_value() { "value" } else { "resource" };
            let access = if self.interior_or_generic() { hm::shared_borrow_interior_clause(n) }
                else { format!("{n} is read-only while the borrow is live") };
            lines.push(format!("{n}'s {what} is immutably borrowed by the reference written through {}. {access}", styled_name_html(pointer)));
        } else if let Some(by) = stored_through {
            if self.rap.is_ref() && through {
                // A store through another reference can itself reborrow
                // through several dereferences, just like a direct lend.
                let pointer = self.deeper_through(lend_loans.iter().copied())
                    .map(|p| styled_name_html(&p)).unwrap_or_else(|| n.clone());
                let what = if value_type.is_none_or(|t| !t.resource) { "value" } else { "resource" };
                lines.push(format!("The {what} {pointer} points to is {} borrowed by {by}", if mutable { "mutably" } else { "immutably" }));
            } else if self.rap.is_ref() {
                lines.push(format!("The reference slot {n} is {} borrowed by {by}", if mutable { "mutably" } else { "immutably" }));
            } else {
                let what = if self.rap.holds_value() { "value" } else { "resource" };
                lines.push(if mutable { format!("{n}'s {what} is mutably borrowed by {by}; {n} can't be used while the borrow is live") }
                    else if self.interior_or_generic() { format!("{n}'s {what} is immutably borrowed by {by}; {}", hm::shared_borrow_interior_clause(&n)) }
                    else { format!("{n}'s {what} is immutably borrowed by {by}; {n} is read-only while the borrow is live") });
            }
        } else if let Some(text) = iterated {
            lines.push(text.clone());
        } else if let Some((binding, test)) = guard {
            let test = test.as_deref().map_or_else(|| "the guard".to_owned(), |t| format!("the guard `{t}`"));
            let targets: BTreeSet<_> = lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l))
                .filter(|i| i.guard.is_some()).filter_map(|i| i.reference_phrase.as_ref()).collect();
            let target = targets.first().filter(|_| targets.len() == 1).map_or_else(|| n.clone(), |p| p.to_html());
            let same_name = crate::expr_visitor_utils::display_text(&binding) == crate::expr_visitor_utils::display_text(name);
            let unread = lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)).filter(|i| i.guard.is_some()).all(|i| i.guard_unread);
            if unread && same_name {
                // (r57k3 F8: `Some(ref s) if n > 2`: the borrow MIR makes
                // for the guard ends where it is made.)
                lines.push(with_code_spans(&format!("{n} is immutably borrowed for {test}, which doesn't read {n}, so the borrow ends right away")));
            } else if self.rap.is_ref() {
                if same_name {
                    lines.push(with_code_spans(&format!("{n} is immutably borrowed while {test} runs; {n} is read-only while the borrow is live")));
                } else {
                    lines.push(with_code_spans(&format!("{n} is immutably borrowed while {test} runs: {x} refers to {target} there; {n} is read-only while the borrow is live",
                        x = styled_name_html(&binding))));
                }
            } else if same_name {
                lines.push(with_code_spans(&format!("{n}'s {what} is immutably borrowed while {test} runs; {n} is read-only while the borrow is live",
                    what = if self.rap.holds_value() { "value" } else { "resource" })));
            } else if self.rap.conditional_payload() {
                lines.push(with_code_spans(&format!("{n}'s value is immutably borrowed while {test} runs. {x} refers to {target} there. While borrowed, {n} is read-only",
                    x = styled_name_html(&binding))));
            } else {
                lines.push(with_code_spans(&format!("{n}'s {what} is immutably borrowed while {test} runs: {x} refers to {target} there; {n} is read-only while the borrow is live",
                    what = if self.rap.holds_value() { "value" } else { "resource" }, x = styled_name_html(&binding))));
            }
        } else if let Some((y, y_local, x_local)) = copied.filter(|_| self.rap.is_ref()) {
            // (The loan facts stay: what y refers to stays
            // borrowed while x is in use, D36.)
            let how = if mutable { "mutably" } else { "immutably" };
            let copy = copied_reference_text(self.body, y, *y_local, holder_word, *x_local, b.row);
            // (hfix1 C4: a copy rustc's facts never use again, `a = b;` as a
            // function's last statement, keeps nothing borrowed after it:
            // the loan lasts up to this read of y.)
            let nr = &self.body.model.nll_rows;
            let text = if nr.names.contains_key(x_local) && !nr.used_after(b.row, *x_local, true) {
                format!("{copy}; {} isn't used again, so what {} points to stays {how} borrowed only up to here", styled_name_html(holder_word), styled_name_html(y))
            } else {
                format!("{copy}; what {} points to stays {how} borrowed while {} is in use", styled_name_html(y), styled_name_html(holder_word))
            };
            if !lines.contains(&text) { lines.push(text); }
        } else if self.rap.is_ref() {
            // (lfN: a loan made through the reference, `&*p`
            // for `println!("{}", *p)`, borrows what it points
            // to, never the reference: the branches below.)
            if matches!(target, BorrowTarget::Unknown | BorrowTarget::Projected) && !through {
                let part_phrase = lend_part(&holder, kind);
                let line = hm::event_dot_lend_typed(name, &by, kind, target, value_type, None, part_phrase.as_ref().map(hm::Borrower::Phrase), self.rap.is_ref());
                let by_plain = by.to_plain();
                let call_name = (!by_plain.contains(' ') && !by_plain.is_empty()).then_some(by_plain);
                let place_key = part_phrase.as_ref().map(PlacePhrase::to_plain).unwrap_or_else(|| name.clone());
                push_meta(lines, metas, line, LineMeta::kind(StmtKind::LendTo { place: place_key, call: call_name, through: false }));
            } else if let Some(deep) = through.then(|| self.deeper_through(self.body.model.arrow_records.iter()
                .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                    if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
                .filter_map(|r| r.loan))).flatten() {
                lines.push(hm::event_dot_lend_deep(name, &deep, &deep, &by, mutable, self.rap.is_mutref(), value_type.is_none_or(|t| !t.resource)));
            } else if through && self.body.model.endpoint_is(&holder, self.place) {
                // (A reborrow through the place that the place
                // itself receives, `r = &mut *r;`: it goes on
                // being used through the new reference.)
                lines.push(hm::event_dot_self_reborrow_lend(name, mutable, value_type.is_none_or(|t| !t.resource)));
            } else if through && mutable && self.rap.is_mutref() && self.rap.is_mut() && (
                lend_loans.iter().any(|&l| self.table.loan(self.body.function, l).is_some_and(|i| i.lender_reassigned_while_live))
                || {
                    let pass_local = self.place.locals.iter().any(|l| self.body.model.pass_locals.contains(l));
                    let b_locals = self.boundary_locals(b);
                    self.place.boundaries.iter().any(|o| match (self.body.model.boundary_pos(b), self.body.model.boundary_pos(o)) {
                        (Some(bp), Some(op)) if o.row != b.row
                            && (b_locals.is_empty() || self.boundary_locals(o).iter().any(|l| b_locals.contains(l))) =>
                            (o.effects.contains(&Fx::Repoint) && if pass_local {
                                self.body.model.exec_order.strictly_acyclic_reaches(bp, op)
                            } else {
                                self.body.model.exec_order.strictly_can_reach(bp, op)
                            })
                            || (o.effects.contains(&Fx::Init) && self.body.model.exec_order.strictly_acyclic_reaches(bp, op)),
                        (None, _) | (_, None) => o.row > b.row && (o.effects.contains(&Fx::Init) || o.effects.contains(&Fx::Repoint)),
                        _ => false,
                    })
                }
            ) {
                // (P01: the loan is of what the reference points to,
                // not of the variable: `slot = next;` gives slot a
                // new reference while kept's borrow is live, and
                // slot is used through it.)
                let what = if value_type.is_none_or(|t| !t.resource) { "value" } else { "resource" };
                let join = if value_type.is_some_and(|ty| ty.needs_drop && !ty.resource) { ". The" } else { "; the" };
                lines.push(format!("the {what} {n} points to is mutably borrowed by {} through {n}{join} reference {n} holds can't be used while the borrow is live, but {n} itself can be given a new reference",
                    by.to_html()));
                lend_through = Some(true);
            } else if through && !lend_loans.is_empty() && lend_loans.iter().all(|&l| self.table.loan(self.body.function, l).is_some_and(|i|
                i.through.as_deref().is_some_and(|t| t.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('['))
                    && i.lender.strip_prefix('*') == Some(t)))) {
                // (txfix29 C092: a loan of what an element of the slice
                // this reference points to points to, `num(pair[0])` with
                // `pair: &[&str]` borrowing `*pair[_]`: the data behind the
                // element, never the slice pair points to.)
                lines.push(format!("the data behind an element of {n} is {} borrowed by {}", if mutable { "mutably" } else { "immutably" }, by.to_html()));
                lend_through = Some(true);
            } else if through {
                lines.push(hm::event_dot_lend_through_ref(name, &by, mutable, self.rap.is_mutref(), value_type.is_none_or(|t| !t.resource)));
                lend_through = Some(true);
            } else if mutable {
                lines.push(hm::event_dot_mut_lend_ref_var(name, &by));
                lend_through = Some(false);
            } else {
                lines.push(hm::event_dot_static_lend_ref_var(name, &by));
                lend_through = Some(false);
            }
        } else if let Some(held) = self.reference_held_inside(lend_loans.iter().copied()) {
            // (K1: through a reference this column holds,
            // `k1.push('!')` on a `Box<&mut String>`: what
            // that reference points to is borrowed, not the
            // column's own value.)
            let what = if value_type.is_none_or(|t| !t.resource) { "value" } else { "resource" };
            let by = hm::borrower_html(&by);
            lines.push(if mutable { format!("The {what} {held} points to is mutably borrowed by {by} through {n}; {n} can't be used while the borrow is live") }
                else { format!("The {what} {held} points to is immutably borrowed by {by} through {n}") });
        } else {
            let shared_holder = mutable && !lend_loans.is_empty() && (
                holder.place().is_some_and(|p|
                    lend_loans.iter().all(|&id| self.table.loan(self.body.function, id).is_some_and(|l|
                        l.holder_stores.iter().any(|s| s.place.id() == *p && s.kind == FactBorrowKind::Shared))))
                || holder.call_at().is_some_and(|call_at| {
                    let stored_shared = lend_loans.iter().all(|&id|
                        self.body.model.stored_in_receiver.get(&id).is_some_and(|ss|
                            ss.iter().any(|s| s.at == call_at && s.shared_downgrade)));
                    let coerced_shared_arg = lend_loans.iter().all(|&id| {
                        self.table.loan(self.body.function, id)
                            .and_then(|l| l.issue)
                            .is_some_and(|issue| self.body.flow.reborrow_argument(call_at, issue, false).is_some())
                    });
                    stored_shared || coerced_shared_arg
                })
            );
            // A sibling field of the same array element, a constant array/slice index
            // (`data[0]`, `data[1]`), or a struct/tuple field (`s.a`) borrowed on the
            // parent column can leave sibling elements/fields usable. Only the whole
            // parent and the selected part need this restriction.
            let part_place: Option<String> = lend_loans.first().and_then(|&id| self.table.loan(self.body.function, id))
                .and_then(|l| l.projected.as_ref()).filter(|p| p.base == *name
                    && matches!(p.steps.as_slice(), [crate::facts::PlaceStep::Element, crate::facts::PlaceStep::Field(_), ..])
                    && lend_loans.iter().all(|&id| self.table.loan(self.body.function, id)
                        .is_some_and(|l| l.projected.as_ref() == Some(*p))))
                .map(hm::projected_place_html)
                .or_else(|| {
                    let first = self.table.loan(self.body.function, *lend_loans.first()?)?;
                    let is_disjoint_part = |l: &crate::facts::LoanInfo| {
                        l.part_of.iter().any(|p| self.column_key().places.contains(p))
                            && l.lender_place.as_ref().is_some_and(|lp| {
                                !lp.projection.is_empty()
                                    && lp.projection.iter().all(|s| matches!(
                                        s,
                                        crate::facts::EndProjection::ConstantIndex { .. }
                                            | crate::facts::EndProjection::Field(_)
                                    ))
                            })
                    };
                    if !is_disjoint_part(first) {
                        return None;
                    }
                    let phrase = first.reference_phrase.as_ref()?.to_html();
                    if phrase == *n {
                        return None;
                    }
                    lend_loans.iter().all(|&id| {
                        self.table.loan(self.body.function, id).is_some_and(|l| {
                            is_disjoint_part(l)
                                && l.reference_phrase.as_ref().map(|p| p.to_html()).as_deref() == Some(phrase.as_str())
                        })
                    }).then_some(phrase)
                });
            lines.push(if let Some(place) = part_place {
                let agent = hm::borrower_html(&by);
                if shared_holder {
                    format!("{agent} receives a shared reference based on a mutable borrow of {place}. You can't use {n} as a whole during the borrow")
                } else if mutable {
                    format!("A mutable borrow of {place} starts for {agent}. You can't use {n} as a whole during the borrow")
                } else {
                    format!("{agent} borrows {place} immutably. You can't change {n} as a whole during the borrow")
                }
            } else if shared_holder {
                format!("{} receives a shared reference that relies on a mutable borrow of {n}; {n} can't be used while the borrow is live", hm::borrower_html(&by))
            } else if mutable {
                hm::event_dot_mut_lend(name, &by, self.rap.holds_value())
            } else {
                hm::event_dot_static_lend(name, &by, self.rap.may_have_interior_mut(), self.rap.holds_value())
            });
            lend_through = Some(false);
        }
        // (CR12: a two-phase borrow whose place is used before
        // the call starts, `v.push(v.len())`: only reserved
        // there, by MIR's activation point, so the place can
        // still be read until the call starts.)
        let reserved: Option<Vec<usize>> = (mutable && !lend_loans.is_empty() && lines.len() == lend_at + 1).then(|| {
            let infos: Vec<_> = lend_loans.iter().map(|&l| self.table.loan(self.body.function, l)).collect::<Option<_>>()?;
            infos.iter().map(|i| i.reserved_uses.clone()).collect::<Option<Vec<Vec<usize>>>>().map(|u| u.concat())
        }).flatten();
        let aggregate_reserved = mutable && !lend_loans.is_empty()
            && lend_loans.iter().all(|l| self.body.aggregate_reservations.contains(l));
        if aggregate_reserved && self.rap.is_ref() {
            let text = format!("{}. After activation, {n} can't be used while the borrow is live", hm::aggregate_reservation(name, &self.body.model.endpoint_phrase(&holder)));
            // The reservation describes the earlier operand; the
            // following aggregate assignment activates it.
            if lines.len() == lend_at + 1 { lines[lend_at] = text; lend_through = None; }
            else if !lines.contains(&text) { lines.push(text); }
        } else if let Some(uses) = reserved {
            let readers: BTreeSet<String> = uses.iter().filter_map(|&l| protocol_construct(self.body, l).map(|c| with_code_spans(&c))
                .or_else(|| self.table.loan(self.body.function, l).and_then(|i| i.to_call.as_deref()).map(hm::borrower_html))).collect();
            let readers: Vec<String> = readers.into_iter().collect();
            let through = self.rap.is_ref();
            let value = if through { value_type.is_none_or(|t| !t.resource) } else { self.rap.holds_value() };
            // (Through a reference to a reference, `(**slot).push(..)`:
            // what `*slot` points to, as the plain lend says it.)
            // (Or the reference variable itself, a loan of its slot:
            // `r.take(..)` with `take(&mut self)` on `&mut Vec`.)
            let slot = through && lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)).all(|i| !i.lender.starts_with('*'));
            let pointer = if slot { String::new() } else {
                through.then(|| self.deeper_through(lend_loans.iter().copied())).flatten().unwrap_or_else(|| name.clone())
            };
            // (#1717: the reference re-pointed before the call
            // starts, `q.push({ q = &mut b; q.len() })`.)
            let repointed = lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)).any(|i| i.reserved_repoint.is_some());
            lines[lend_at] = hm::event_dot_reserved_lend(name, &pointer, &by, value, through, repointed, &readers);
            lend_through = if !through || slot { Some(false) } else if pointer == *name { Some(true) } else { None };
        }
        if let Some(through_flag) = lend_through.filter(|_| lines.len() > lend_at) {
            metas.resize(lines.len(), LineMeta::default());
            let by_plain = by.to_plain();
            let call_name = if keeper_via.is_some() { None }
                else if !by_plain.contains(' ') && !by_plain.is_empty() { Some(crate::expr_visitor_utils::display_text(&by_plain)) }
                else if let Some(c) = by_plain.strip_prefix("the call to ").or_else(|| by_plain.strip_prefix("the call ")).map(|c| c.trim_end_matches("()")) {
                    (!c.contains(' ') && !c.is_empty()).then(|| crate::expr_visitor_utils::display_text(c))
                } else { None };
            metas[lend_at].kind = StmtKind::LendTo { place: name.clone(), call: call_name, through: through_flag };
        }
        // (K2: the keeper, then the reference it was written
        // through, "borrowed by hold.r (stored through rh)".)
        if let (Some((keeper, via)), Some(last)) = (&keeper_via, lines.last_mut()) {
            let named = styled_name_html(keeper);
            if last.contains(&named) && !via.is_empty() {
                *last = last.replacen(&named, &format!("{named} (stored through {})", styled_name_html(via)), 1);
            }
        }
        // (LEND.R2: a loan the `for` loop's hidden iterator holds
        // later, till the loop's end, `for w in text.split_whitespace()`:
        // who keeps it, where the lend names only the call.)
        // (#2020: a loan a path ends inside the loop, on its way
        // to a `break`, lasts until the iterator's last use there:
        // the lender is usable before the loop ends. The lend
        // above doesn't say "until the loop ends" of it, even
        // where the iterator holds it after this boundary.)
        let early = !lend_loans.is_subset(&loop_end);
        if !said_iterator && !lend_loans.is_empty() && lend_loans.is_subset(&loop_long) && (!held_by_iterator || early) {
            let text = if !early {
                "The `for` loop's iterator keeps this borrow live until the loop ends".to_owned()
            } else {
                "The `for` loop's iterator keeps this borrow live until the loop ends, or, on a path that leaves through a `break`, until the iterator's last use".to_owned()
            };
            let text = with_code_spans(&text);
            if !lines.contains(&text) {
                let mut meta = LineMeta::default();
                if let (Some(reg),Some(l)) = (&self.body.claims,di.local) {
                    for &k in lend_loans {
                        meta.tokens.push(reg.loan(&self.body.model,b,None,k,BorrowClaim::Continues,l,n));
                    }
                }
                push_meta(lines, metas, text, meta);
            }
        }
        // (LEND.R2, P12/D23: a loan a call makes whose result a
        // `let … else` binding keeps, `let Some(x) = v.first()
        // else { .. }`: who keeps it on the path that goes on.)
        // (tr2: only a binding the loan's own reference reaches,
        // `direct_holders`/`via_call`: a later `let … else`
        // whose type merely shares the loan's lifetime, `let
        // Some(e4) = it4.next()` after `*e3 = &t1`, doesn't keep
        // it; the place the reference is stored in does.)
    }

    /// A method can reborrow just a field of the Deref result. Follow the
    /// producer occurrence to the call operand, as recorded by MIR value flow.
    fn deref_receiver(&self, at: Location) -> Option<String> {
        use crate::facts::draw_model::{EffectSlot, ResultProjection::{Deref, Field}};
        let mut uses = self.body.model.arrow_records.iter()
            .filter(|r| r.consumer.is_some() && r.call_result.as_ref().is_some_and(|o| o.at == at));
        let r = uses.next()?;
        // An intermediate adjustment (e.g. another Deref) can still
        // change the receiver before the written method runs.
        if uses.next().is_some() || r.protocol.is_some() || r.wrapped_in.is_some() { return None; }
        let origin = r.call_result.as_ref()?;
        // Whole references (including reborrows) travel on the producer's
        // result record. A projected borrow has its own operand record.
        match (&r.effect.as_ref()?.slot, origin.projection.as_slice(), origin.borrow) {
            (EffectSlot::Result, [], None) | (EffectSlot::Result, [Deref], Some(_)) =>
                Some("the dereference target".to_owned()),
            (EffectSlot::Operand(0), [Deref, Field(field)], Some(_)) =>
                Some(format!("field {} of the dereference target", styled_name_html(field))),
            _ => None,
        }
    }

    /// Stage 4e5: appends keeper, result-keeper, deref-protocol, stored/passed-on
    /// receiver, and annotation notes for a single lend.
    #[allow(clippy::too_many_arguments)]
    fn dot_borrow_lend_notes(
        &self,
        di: &DotInput<'a>,
        ds: &mut DotState,
        scan: &BorrowScan,
        holder: &Endpoint,
        kind: LoanKind,
        lend_loans: &BTreeSet<usize>,
        spec: &LendSpecialOut,
        by_out: LendByOut<'_>,
    ) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let holder = holder.clone();
        let part = &scan.part;
        let lends_here = |lender: &Endpoint| match part.as_deref() {
            Some(p) => self.body.model.endpoint_wording(lender) == p,
            None => self.body.model.endpoint_is(lender, self.place)
                || self.body.model.endpoint_is_deref_of(lender, self.place)
                || matches!(lender, Endpoint::Static(_)) && endpoint_shown(&self.body.model, lender).as_deref() == Some(name.as_str()),
        };
        let lend_part = |h: &Endpoint, k: LoanKind| self.lend_part(b.row, part.as_deref(), name, h, k);
        let mutable = spec.mutable;
        let through = spec.through;
        let lend_anns = by_out.lend_anns;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let keepers: BTreeSet<String> = lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l))
            .flat_map(|info| info.holders.iter().filter(|h| (info.direct_holders.contains(h) || info.via_call.contains(h)) && !holder_never_uses(self.body, info.loan, h)
                && !nll_unused_keeper(self.body, info.loan, h, b.row)))
            .filter(|h| !self.body.model.sites.places[self.place.place_ix.0 as usize].typed.contains(h)
                && self.body.let_else_stores.iter().any(|s| PlaceId::local(s.local) == **h))
            .filter_map(|h| self.body.model.place_wording(h).map(str::to_owned)).filter(|h| !lines.iter().any(|l| l.contains(&styled_name_html(h)))).collect();
        if !keepers.is_empty() {
            let keepers = keepers.iter().map(|k| styled_name_html(k)).collect::<Vec<_>>().join(" or ");
            // (txfix23 C058: a reborrow through a reference keeps what it
            // points to borrowed, as the result keepers below say.)
            let lent = if self.rap.is_ref() { format!("the {} {n} points to", if self.rap.points_to_copy() { "value" } else { "resource" }) } else { n.clone() };
            let text = format!("If the pattern matches, {keepers} keeps this borrow: {lent} stays borrowed while {keepers} is in use");
            if !lines.contains(&text) { lines.push(text); }
        }
        // (F4, cn2 `ResultKeeper`: the binding a call's result
        // goes to through a `?`, `let r = v.first()?;`, or an
        // arm's pattern, `if let Some(x) = v.first()`: the first
        // place whose own value is the loan's reference.)
        let place_of = |h: &PlaceId| self.body.model.place_model(h);
        let result_keepers: BTreeSet<(&'static str, String)> = lend_loans.iter().filter_map(|&l| self.table.loan(self.body.function, l).map(|i| (l, i)))
            .filter_map(|(l, info)| {
                let keeper = info.first_direct_holder().into_iter().chain(info.direct_holders.iter()).chain(&info.via_call).find(|h| !self.body.model.sites.places[self.place.place_ix.0 as usize].typed.contains(h) && info.place_wording(h).is_some() && place_of(h).is_some())?;
                // (lv1 item 2: not a binding that never reads the loan, `x`
                // in `Some(x) => drop(o)`: the loan ends where x gets it.)
                if holder_never_uses(self.body, l, keeper) || nll_unused_keeper(self.body, l, keeper, b.row) { return None }
                let place = place_of(keeper)?;
                let how = if place.locals.iter().any(|x| self.body.try_keepers.contains(x)) { "If the `?` succeeds" }
                    else if self.body.scrutinee_loans.contains_key(&l) && !self.body.let_else_stores.iter().any(|s| place.locals.contains(&s.local)) { "If the pattern matches" }
                    else { return None };
                Some((how, info.place_wording(keeper)?.to_owned()))
            }).filter(|(_, k)| !lines.iter().any(|l| l.contains(&styled_name_html(k)))).collect();
        for (how, keeper) in &result_keepers {
            let k = styled_name_html(keeper);
            // (A reborrow through a reference keeps what it points to borrowed.)
            let lent = if self.rap.is_ref() { format!("the {} {n} points to", if self.rap.points_to_copy() { "value" } else { "resource" }) } else { n.clone() };
            let text = if self.rap.conditional_payload() && !self.rap.is_ref() && *how == "If the pattern matches" {
                format!("{how}, {lent} stays borrowed while {k} is in use")
            } else {
                with_code_spans(&format!("{how}, {k} keeps this borrow: {lent} stays borrowed while {k} is in use"))
            };
            if !lines.contains(&text) { lines.push(text); }
        }
        // (tr3: a loan made for a `Deref` call, a deref coercion
        // `Two { a: &s1 }` into `&str`, `hello(&m)`: what the
        // reference goes to, from the call's result type.)
        let deref_calls: BTreeMap<_, _> = self.arrows_at(b.row).filter(|a|
            matches!(a, Arrow::Borrow { lender, holder: h, .. } if lends_here(lender) && protocol_of_endpoint(self.body, h) == Some(Protocol::Deref))
            && self.body.model.records_of(a).any(|r| r.loan.is_some_and(|l| lend_loans.contains(&l))))
            .flat_map(|a| self.body.model.records_of(a)).filter_map(|r| self.body.deref_calls.get_key_value(&r.at?)).collect();
        let derefs: BTreeSet<_> = deref_calls.values().copied().collect();
        // Returning a field proves containment, but the method may still
        // receive a further projection of that field (txfix24).
        let indirect = derefs.len() == 1 && derefs.first().is_some_and(|d| d.2 != DerefTarget::BuiltinContents);
        if let [(mutable, target, relation)] = derefs.into_iter().collect::<Vec<_>>()[..] {
            let inside = if self.rap.is_ref() { format!("the value {n} points to") } else { n.clone() };
            let how = if *relation == DerefTarget::Indirect { "accessed through" } else { "inside" };
            let line = if *mutable && self.place.locals.iter().any(|l| self.body.flow.guards.contains(l))
                && deref_calls.keys().any(|at| self.body.flow.writes_deref_result(**at)) {
                format!("Rust dereferences {n} so you can modify the borrowed {}", styled_name_html(target))
            } else {
                format!("The borrow goes through `{}` to the {} {how} {inside}", if *mutable { "DerefMut" } else { "Deref" }, styled_name_html(target))
            };
            if !lines.contains(&line) { lines.push(line); }
        } else if self.lend_protocol(b.row, &holder, &lend_loans, &lends_here) == Some(Protocol::Deref) {
            // The same MIR protocol also implements an explicit dereference.
            let how = if lend_loans.iter().any(|&id| self.table.loan(self.body.function, id).is_some_and(|l| l.deref_coercion)) {
                "a deref coercion"
            } else { "`Deref`" };
            // A guard may display the containing enum while Deref runs
            // on a payload. Name the receiver only for an exact place.
            let receiver = !lend_loans.is_empty() && lend_loans.iter().all(|&id|
                self.table.loan(self.body.function, id).and_then(|l| l.lender_place.as_ref())
                    .is_some_and(|p| self.column_key().places.contains(p)));
            let text = if receiver {
                format!("Through {how}, the reference passed on points to the data {n} dereferences to, not to {n} itself")
            } else {
                format!("Through {how}, the reference passed on points to the dereference target, not to the receiver itself")
            };
            if !lines.contains(&text) { lines.push(text); }
        }
        // (Where the new reference goes: a call that stores
        // it in its receiver, `rows.push(&row)`, T087.)
        let holder_call = holder.is_call().then(|| endpoint_shown(&self.body.model, &holder)).flatten();
        let stored: BTreeSet<(&String, bool, bool)> = self.body.model.arrow_records.iter()
            .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
            .filter_map(|r| r.loan.and_then(|loan| self.body.model.stored_in_receiver.get(&loan))).flatten()
            .filter(|s| !self.column_key().places.contains(&s.place) && holder.call_at() == Some(s.at))
            .map(|s| (&s.receiver, s.exact, s.shared_downgrade)).collect();
        if let ([(receiver, exact, shared_downgrade)], Some(callee)) = (stored.iter().collect::<Vec<_>>().as_slice(), holder_call.as_deref()) {
            let callee = callee.rsplit("::").next().unwrap_or(callee);
            // (txfix27 C077: `store(&mut self, x: &'a mut String, ..)`
            // pushes `&*x`, a shared reborrow, into `self.items`: what v
            // gets keeps the borrow, but isn't the new reference itself.)
            lines.push(if *shared_downgrade {
                format!("{} stores a shared reference in {}, which keeps this mutable borrow live", styled_name_html(callee), styled_name_html(receiver))
            } else if *exact {
                format!("{} stores the new reference in {}", styled_name_html(callee), styled_name_html(receiver))
            } else {
                format!("{} stores a value in {} that keeps this borrow", styled_name_html(callee), styled_name_html(receiver))
            });
        }
        // (tr2: a call whose result keeps the borrow, by its
        // signature, passed straight to one that stores it in
        // its receiver: `w.push(first(rx))`.)
        // (agg4: never where the lending call itself stores the
        // reference, `v.store(&mut j, &k)`: what store returns
        // keeps nothing; a later call that stores v's reference,
        // `out.push(first(&v))`, is that call's.)
        let passed_on: BTreeSet<(Location, &String, &String, bool, bool)> = if stored.is_empty() { self.body.model.arrow_records.iter()
            .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                if *row == b.row && lends_here(lender) && *h == holder && LoanKind::from_fact(k) == kind))
            .filter_map(|r| r.loan.and_then(|loan| self.body.model.stored_in_receiver.get(&loan)))
            .filter(|stores| !stores.iter().any(|s| holder.call_at() == Some(s.at)))
            .flatten()
            .filter(|s| !self.column_key().places.contains(&s.place) && holder.call_at().is_some_and(|at|
                self.body.model.exec_order.strictly_can_reach(at, s.at)))
            .map(|s| (s.at, &s.receiver, &s.callee, s.straight, s.shared_downgrade)).collect() } else { BTreeSet::new() };
        if let ([(_, receiver, callee, straight, shared_downgrade)], Some(call)) = (passed_on.iter().collect::<Vec<_>>().as_slice(), holder_call.as_deref()) {
            let call = call.rsplit("::").next().unwrap_or(call);
            let (call, callee, receiver) = (styled_name_html(call), styled_name_html(callee), styled_name_html(receiver));
            let text = if *straight && *shared_downgrade {
                format!("The shared reference {call} returns keeps this mutable borrow live; {callee} stores it in {receiver}, so the borrow lasts while {receiver} is in use")
            } else if *straight {
                format!("The value {call} returns keeps this borrow; {callee} stores it in {receiver}, so the borrow lasts while {receiver} is in use")
            } else if *shared_downgrade {
                format!("If {callee} runs, it stores a shared reference from {call} in {receiver}. Rust keeps {n} mutably borrowed while {receiver} is in use")
            } else {
                format!("If {callee} runs, it stores a reference from {call} in {receiver}. Rust keeps {n} borrowed while {receiver} is in use")
            };
            if !lines.contains(&text) { lines.push(text); }
        }
        // (Or a store through another reference that points
        // into the holder's data, `*refs.get_mut(0).unwrap() = &t1`.)
        let stored_at: BTreeSet<String> = self.body.model.arrow_records.iter()
            .filter(|r| matches!(&r.arrow, Arrow::Borrow { lender, holder: h, kind: k, row }
                if *row == b.row && (self.body.model.endpoint_is(lender, self.place) || self.body.model.endpoint_is_deref_of(lender, self.place)) && *h == holder && LoanKind::from_fact(k) == kind))
            .filter_map(|r| r.loan.and_then(|loan| self.body.model.stored_through.get(&loan)))
            .flat_map(|target| titles::reference_target_labels(std::slice::from_ref(target))).collect();
        if let [place] = stored_at.iter().collect::<Vec<_>>().as_slice() {
            lines.push(format!("The new reference is stored in {place}"));
        }
        let point = |meta: &mut LineMeta| {
            if let Some(l) = di.local {
                for &k in lend_loans {
                    if let Some(at) = self.table.loan(self.body.function, k).and_then(|i| i.issue) {
                        meta.loan_token(BorrowPoint::Issue(k).token(self.body, l, name, at));
                    }
                }
            }
        };
        for ann in lend_anns {
            let callee = ann.ingredients.iter().find_map(|i| match i {
                Ingredient::Macro(m) => Some(m.clone()),
                Ingredient::Callee(c) => Some(c.clone()),
                _ => None,
            });
            for ing in &ann.ingredients {
                if let Ingredient::Implicit(imp) = ing {
                    match imp {
                        crate::svg_generator::data::ImplicitRef::FormatArg { place, written, copy } => {
                            if let Some(m) = &callee {
                                // s4fix1 (Class 4): name the formatted operand's actual place
                                // (`**b`, `saved[0]`, `bytes[0]`, `*p`, etc.) rather than the
                                // container/reference column itself.
                                let operand_phrase = place.as_deref()
                                    .map(PlacePhrase::code)
                                    .or_else(|| lend_part(&holder, kind))
                                    .unwrap_or_else(|| PlacePhrase::code(if self.rap.is_ref() && through { format!("*{name}") } else { name.clone() }));
                                let plain_place = operand_phrase.to_plain();
                                let operand_html = operand_phrase.to_html();
                                // (txfix2: `println!("{}", &s)`: the student
                                // wrote the borrow; the macro is handed it.)
                                // (clfix1, maintainer 12-10; txfix16: a Copy value, a
                                // shared reference or an `i32`, could never be moved:
                                // "isn't moved" is said only of an operand whose own
                                // type isn't Copy, `*y` being judged by `*y`'s type.)
                                let kept = if *copy { String::new() } else { format!(", so {operand_html} isn't moved") };
                                let text = match written.as_ref().filter(|_| place.is_some()) {
                                    Some((w, mutable)) => format!("The {} reference {} is passed to {} for formatting{kept}",
                                        if *mutable { "mutable" } else { "shared" }, PlacePhrase::code(w.clone()).to_html(), styled_name_html(m)),
                                    None => format!("{} borrows {operand_html} for formatting through an implicit shared reference{kept}", styled_name_html(m)),
                                };
                                push_meta(lines, metas, text,
                                    LineMeta { conditional_payload: self.rap.conditional_payload(), ..LineMeta::kind(StmtKind::FormattingBorrow { call: crate::expr_visitor_utils::display_text(m), place: plain_place }) });
                                point(metas.last_mut().unwrap());
                            }
                        }
                        crate::svg_generator::data::ImplicitRef::Receiver { autoref, place, written } => {
                            if let Some(c) = &callee {
                                let how = if mutable { "mutable" } else { "shared" };
                                // (CALL: a loan of the data behind the reference
                                // column is a reborrow through it, `&*r`, not a
                                // reference to the column itself: as the default
                                // says it, with the receiver adjustment rustc made.)
                                let held = self.reference_held_inside(lend_loans.iter().copied());
                                let (line, kind) = if indirect {
                                    let c = styled_name_html(c);
                                    let access = if mutable { "read or write" } else { "read" };
                                    let via = deref_calls.keys().next().filter(|_| deref_calls.len() == 1)
                                        .and_then(|&&at| self.deref_receiver(at))
                                        .map_or_else(|| format!("through {n}"), |target| format!("to {target}"));
                                    (format!("A {how} reference {via} is passed to {c} (as self, implicitly borrowed). {c} may {access} through it"), StmtKind::Plain)
                                } else if self.rap.is_ref() && through || held.is_some() {
                                    let c_html = styled_name_html(c);
                                    let receiver = if *autoref { " (as self, implicitly borrowed)" } else { " (as self)" };
                                    let access = if mutable { "read or write" } else { "read" };
                                    // (K1: through the reference the column holds.)
                                    let is_self_through = held.is_none();
                                    let via = held.unwrap_or_else(|| n.clone());
                                    let kind = if !*autoref && is_self_through {
                                        StmtKind::MethodPass { place: name.clone(), call: crate::expr_visitor_utils::display_text(c), through: true }
                                    } else { StmtKind::Plain };
                                    (format!("A {how} reference through {via} is passed to {c_html}{receiver}. {c_html} may {access} through it"), kind)
                                } else {
                                    // (nfix1, F4: the receiver as the call takes it, an
                                    // element `pair[0]` or the Box's contents `*b`, not the
                                    // whole column. Only those exact forms of the column's
                                    // own name: any other operand text keeps the column.)
                                    fn strip_parens(mut s: &str) -> &str {
                                        while let Some(inner) = s.strip_prefix('(').and_then(|r| r.strip_suffix(')')) { s = inner; }
                                        s
                                    }
                                    let receiver_plain = place.as_deref().map(strip_parens).filter(|p|
                                        (p.starts_with('*') && p.trim_start_matches('*') == name.as_str())
                                        || p.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('[') && rest.ends_with(']')))
                                        .map(str::to_owned)
                                        .or_else(|| lend_part(&holder, kind).map(|pp| pp.to_plain()).filter(|p|
                                            p.starts_with('*') && p.trim_start_matches('*') == name.as_str()))
                                        .unwrap_or_else(|| name.clone());
                                    let receiver = styled_name_html(&receiver_plain);
                                    // (r57k1 F3: a borrow the student wrote,
                                    // `(&mut s).push_str(..)`, isn't implicit.)
                                    let note = if *written { " (as self)" } else { " (as self, implicitly borrowed)" };
                                    (format!("{receiver} is passed to {} by {how} reference{note}", styled_name_html(c)),
                                        StmtKind::MethodPass { place: receiver_plain, call: crate::expr_visitor_utils::display_text(c), through: false })
                                };
                                // The MIR receiver adjustment may precede the call.
                                // An intervening argument can even exit the function.
                                let prepared = self.body.model.arrow_records.iter().any(|r|
                                    r.loan.is_some_and(|k| lend_loans.contains(&k))
                                    && (r.receiver_call_row.is_some_and(|row| row != b.row)
                                        || r.call.is_none() && self.body.model.arrow_records.iter().any(|later|
                                            later.call.is_some() && arrow_row(&later.arrow) != b.row
                                            && (later.loan == r.loan || crate::facts::draw_model::one_transfer(r,later))
                                            && self.body.model.record_pos(r).zip(self.body.model.record_pos(later))
                                                .is_some_and(|(a,b)| self.body.model.exec_order.strictly_can_reach(a,b)))));
                                let line = if prepared {
                                    line.replacen(" is passed to ", " is prepared for ", 1)
                                } else {
                                    line
                                };
                                let mut meta = LineMeta { conditional_payload: self.rap.conditional_payload(), ..LineMeta::kind(kind) };
                                if !prepared && lend_loans.iter().any(|&k| self.body.cancelled_reservation(k)) {
                                    let cond = format!("If {} runs", styled_name_html(c));
                                    meta.qualifiers.push(PathQualifier::phrase(cond.clone(), cond, true));
                                }
                                push_meta(lines, metas, line, meta);
                                point(metas.last_mut().unwrap());
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    /// Stage 4e6: emits clauses for borrows held by this place on `b.row` (reference
    /// creation, staged branch borrows, or fallback borrow-held notes).
    fn dot_borrow_holds_and_fallback(&self, di: &DotInput<'a>, ds: &mut DotState, scan: &BorrowScan) {
        let b = di.b;
        let before = di.before;
        let name = di.name;
        let n = &di.n;
        let reference_receipt = di.reference_receipt;
        let after_cell = di.after_cell;
        let local = di.local;
        let lends = &scan.lends;
        let holds = &scan.holds;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let checkpoints = &mut ds.checkpoints;
        if !holds.is_empty() {
            for (kind, staged, borrowed_type, hold_key, temporary) in holds {
                if hold_key.is_some() { checkpoints.push((lines.len(), *hold_key)); }
                let kind = LoanKind::from_fact(kind);
                let mutable = kind.exclusive();
                events.push(if mutable { "mutable_borrow" } else { "static_borrow" });
                let pointee_value = self.value_type(local).and_then(|t| t.referent_resource).map(|r| !r);
                if !self.rap.is_ref() && !self.rap.is_closure() && staged.is_none() {
                    // (lfQ, 1888: a container a call stores a shared
                    // reference in, made from a mutable loan, says
                    // what it keeps: the arrow's record, `stored_shared`.)
                    // (agg5, #1570: or a shared reborrow it stores
                    // that carries a mutable loan made before.)
                    // (The row's borrow records into this column, by
                    // the records' typed destination places.)
                    let into_column = || self.arrows_at(b.row).filter(|a| matches!(a, Arrow::Borrow { .. }))
                        .flat_map(|a| self.body.model.records_of(a))
                        .filter(|r| r.to_places.iter().any(|p| self.column_key().places.contains(p)));
                    for (via, kept) in into_column()
                        .filter_map(|r| r.stored_keeps.clone())
                        .collect::<BTreeSet<_>>() {
                        let places: Vec<Option<String>> = kept.iter().map(|l| self.table.loan(self.body.function, *l).map(stored_lender_words)).collect();
                        let text = hm::stored_shared_reference(Some(&via), &n, "mutable", &hm::place_list(&places, "and"));
                        if !lines.contains(&text) { lines.push(text); }
                    }
                    {
                        // (agg5, 1732: and a shared borrow of a
                        // reference binding it stores too, each loan
                        // the call's stored reference keeps, said in
                        // one sentence per call.)
                        let mut kept: BTreeMap<String, BTreeSet<(bool, String, bool)>> = BTreeMap::new();
                        for r in into_column() {
                            if let (Arrow::Borrow { lender, kind: k, .. }, Some(via), Some(binding)) = (&r.arrow, r.via.clone(), r.stored_shared) {
                                kept.entry(via).or_default().insert((!LoanKind::from_fact(k).exclusive(), r.loan.and_then(|l| self.table.loan(self.body.function, l)).map(stored_lender_words).unwrap_or_else(|| styled_name_html(self.body.model.endpoint_wording(lender))), binding));
                            }
                        }
                        for (via, loans) in kept {
                            let items: Vec<Option<String>> = loans.iter().map(|(shared, lender, binding)| {
                                let _ = binding;
                                let place = lender;
                                Some(format!("the {} borrow of {place}", if *shared { "shared" } else { "mutable" }))
                            }).collect();
                            // ("keeps A live and B live": each loan's own clause.)
                            let items: Vec<Option<String>> = items.iter().enumerate()
                                .map(|(i, item)| item.as_ref().map(|t| if i + 1 < items.len() { format!("{t} live") } else { t.clone() })).collect();
                            let text = format!("{} stores a shared reference in {n} ({n} isn't a reference itself). While that reference is in use, the borrow checker keeps {} live",
                                styled_name_html(&via), hm::place_list(&items, "and"));
                            if !lines.contains(&text) { lines.push(text); }
                        }
                    }
                    for r in into_column() {
                        if let Some((text, clauses)) = projected_store_title_clauses(self.body, self.table, r, self.column_key().places, name) {
                            if !lines.contains(&text) {
                                push_meta(lines, metas, text, LineMeta { clauses, ..Default::default() });
                            }
                        }
                    }
                    continue;
                }
                let pending = b.staged.is_none() && staged.is_none() && self.rap.is_ref()
                    && self.body.model.arrow_records.iter().any(|r| r.preparing && r.at == b.at && b.at.is_some()
                        && matches!(&r.arrow, Arrow::Borrow { holder, .. } if self.body.model.endpoint_is(holder, self.place)));
                if pending {
                    let how = if mutable { "mutably" } else { "immutably" };
                    let what = if pointee_value == Some(true) { "value" } else { "resource" };
                    let mut meta=LineMeta::default();
                    if let (Some(l),Some(at))=(local,b.at) {
                        for &k in &b.loans {
                            if self
                                .table
                                .loan(self.body.function, k)
                                .is_some_and(|i| i.issue == Some(at))
                            {
                                meta.loan_token(
                                    BorrowPoint::Issue(k).token(self.body, l, name, at),
                                );
                            }
                        }
                    }
                    push_meta(
                        lines,
                        metas,
                        format!("The reference being prepared for {n} {how} borrows a {what}"),
                        meta,
                    );
                } else if let Some(line) = b.staged.and_then(|sb| self.staged_ref_line(b, sb)) {
                    lines.push(line);
                } else if let Some(lenders) = staged {
                    lines.push(hm::event_dot_branch_value_borrows(name, &lenders, mutable,
                        self.column_key().places.iter().any(|p| !p.projection.is_empty())));
                } else if self.rap.is_closure() {
                    // (lfP: a capture through a reference column is of
                    // the place `*r` it points to, not of r.)
                    let lenders: BTreeSet<_> = self.arrows_at(b.row).filter_map(|a| match a {
                        Arrow::Borrow { holder, lender, kind: k, .. } if self.body.model.endpoint_is(holder, self.place) && LoanKind::from_fact(k) == kind => {
                            let lw = self.body.model.endpoint_wording(lender);
                            endpoint_shown(&self.body.model, lender).map(|l| if self.body.model.records_of(a).any(|r| r.place_label.as_deref()
                                .is_some_and(|pl| pl.strip_prefix('*') == Some(lw))) { format!("*{l}") } else { l })
                        }
                        _ => None,
                    }).collect();
                    // (rtfix1 F11: a unique capture of `*r` is a mutable
                    // reborrow through `r`; only a capture of the
                    // binding `r` itself is rustc's unique immutable borrow.)
                    let how = match kind {
                        LoanKind::Mutable => "mutable",
                        LoanKind::Unique if !lenders.is_empty() && lenders.iter().all(|l| l.starts_with('*')) => "mutable",
                        LoanKind::Unique => "unique immutable",
                        _ => "shared",
                    };
                    let from = lenders.iter().map(|l| styled_name_html(l)).collect::<Vec<_>>().join(", ");
                    lines.push(if from.is_empty() { format!("Closure {n} captures a {how} reference") }
                    else if lenders.len() > 1 { format!("Closure {n} captures separate {how} references to {from}") }
                    else { format!("Closure {n} captures a {how} reference to {from}") });
                } else {
                    // (HOLD.R2, D28: a borrowed temporary, by its creator.)
                    // (lfT: a reference column borrows what it points
                    // to, its referent's type: `let p: &i32 = &b` with
                    // `b: Box<i32>` borrows b's contents, an i32 value,
                    // though the loan is of b, as the Init line says.)
                    let what = if self.rap.is_ref() { pointee_value.or(borrowed_type.map(|t| !t.resource)) }
                        else { borrowed_type.map(|t| !t.resource).or(pointee_value) };
                    // A shared reborrow can keep an exclusive loan live
                    // without giving its holder permission to write.
                    let mutable = mutable && (!self.rap.is_ref() || self.rap.is_mutref());
                    let (line, kind) = match (what, temporary) {
                        (Some(_), Some((_, t))) => (format!("{n} {} borrows {t}", if mutable { "mutably" } else { "immutably" }),
                            StmtKind::RefBorrows { holder: name.clone(), mutable, target_plain: crate::expr_visitor_utils::display_text(&t), generic: false }),
                        // (txfix18 C063: a shared reference column given a
                        // reference made from a mutable borrow, `r2 = &mut
                        // s` with `r2: &String`: it doesn't mutably borrow,
                        // its shared reference relies on that borrow.)
                        (Some(value), None) if mutable && self.rap.is_ref() && !self.rap.is_mutref() =>
                            (format!("{n}'s shared reference relies on a mutable borrow of a {}", if value { "value" } else { "resource" }), StmtKind::Plain),
                        (Some(value), None) if mutable => (hm::event_dot_mut_borrow(name, value),
                            StmtKind::RefBorrows { holder: name.clone(), mutable: true, target_plain: if value { "a value" } else { "a resource" }.to_owned(), generic: true }),
                        (Some(value), None) => (hm::event_dot_static_borrow(name, value),
                            StmtKind::RefBorrows { holder: name.clone(), mutable: false, target_plain: if value { "a value" } else { "a resource" }.to_owned(), generic: true }),
                        (None, _) => (format!("{n} holds a {} reference", if mutable && !(self.rap.is_ref() && !self.rap.is_mutref()) { "mutable" } else { "shared" }), StmtKind::Plain),
                    };
                    let (line, kind) = if let Some((k, _)) = temporary.as_ref().filter(|(k, _)| self.alternate_projection(*k)) {
                        (format!("{line}{}", self.projection_condition(*k)), StmtKind::Plain)
                    } else { (line, kind) };
                    let mut meta = LineMeta::kind(kind);
                    if let (Some(reg), Some(local), Some((k, _))) = (&self.body.claims, local, temporary) {
                        meta.loan_token(reg.loan(&self.body.model, b, None, *k, BorrowClaim::Received, local, n));
                    }
                    push_meta(lines, metas, line, meta);
                }
            }
        } else if !reference_receipt && lends.is_empty() && before.is_some_and(has_value)
            // A loan propagated into a stored value is not a
            // borrow of this destination. Only the loan's actual
            // issuance on this lender permits a fallback clause.
            // (txfix8 item 1: not a copy of this reference passed by
            // value, `Box::new(rx)`, which borrows nothing.)
            && b.loans.iter().any(|&loan| self.table.loan(self.body.function, loan)
                .is_some_and(|info| info.issue == b.at && b.at.is_some() && !info.by_value_argument
                    && info.lender_local.is_some_and(|local| self.place.locals.contains(&local)))) {
            // (The kind of the loans issued here, `&mut self` for
            // `push_str`: the cell after a call that ended them
            // lends nothing.)
            let issued: Vec<_> = b.loans.iter().filter_map(|&loan| self.table.loan(self.body.function, loan))
                .filter(|info| info.issue == b.at && !info.by_value_argument && info.lender_local.is_some_and(|local| self.place.locals.contains(&local))).collect();
            let exclusive = if issued.is_empty() {
                after_cell.is_some_and(|c| c.lent.iter().any(|l| LoanKind::from(l.kind).exclusive()))
            } else { issued.iter().any(|info| LoanKind::from(info.kind).exclusive()) };
            let is_part = after_cell.is_some_and(|c| {
                !c.lent.is_empty() && c.lent.iter().all(|l| {
                    self.table.loan(self.body.function, l.loan)
                        .is_some_and(|info| self.body.model.sites.places[self.place.place_ix.0 as usize].typed.iter().any(|p| info.part_of.contains(p) && !info.whole.contains(p)))
                })
            });
            events.push(if exclusive { "mutable_lend" } else { "static_lend" });
            if is_part {
                lines.push(if exclusive {
                    format!("Part of {n} is mutably borrowed here")
                } else {
                    format!("Part of {n} is borrowed here")
                });
            } else if let Some((callee, _)) = self.macro_or_callee(b.row, AnnKind::Lend { mutable: exclusive }) {
                let line = if self.rap.is_ref() {
                    if exclusive { hm::event_dot_mut_lend_ref_var(name, &callee) }
                    else { hm::event_dot_static_lend_ref_var(name, &callee) }
                } else if exclusive {
                    hm::event_dot_mut_lend(name, &callee, self.rap.holds_value())
                } else {
                    hm::event_dot_static_lend(name, &callee, self.rap.may_have_interior_mut(), self.rap.holds_value())
                };
                push_meta(lines, metas, line, LineMeta::kind(StmtKind::LendTo { place: name.clone(), call: Some(crate::expr_visitor_utils::display_text(&callee)), through: false, }));
            } else {
                lines.push(format!("{n} is borrowed here"));
            }
        }
    }

    /// Stage 4f: handles `Fx::BorrowEnd | Fx::HoldEnd`, dispatching each end
    /// occurrence across holder-side, lender-side, caller-side, and reconciliation stages.
    fn dot_effect_borrow_end(&self, di: &DotInput<'a>, ds: &mut DotState, effect: &Fx) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        // One mechanism for both kinds: the model's end
        // occurrences on this sample (`b.ends`), each stated once
        // in MIR order, with this column's role in it (a holder,
        // a restricted lender, or neither).
        if *effect == Fx::HoldEnd && b.effects.contains(&Fx::BorrowEnd) { return; }
        // A single drawn holder mark can end loans of different
        // kinds. Keep each occurrence's teaching clause below,
        // but retain q-occ's neutral event kind for that mark.
        let mut holder_kinds: BTreeSet<_> = b.ends.iter().map(|&i| &self.body.model.ends[i])
            .filter(|end| end.reason == EndReason::LoanEnds && !(end.folded && b.row == end.row)
                && end.holders.iter().any(|h| (h.live || h.proven) && self.owns(&h.place)
                    && self.place.locals.contains(&rustc_middle::mir::Local::from_usize(h.place.local))))
            .map(|end| end.kind).collect();
        let stated = ds.lines.len();
        // (intO §5.2: each end's reasons, by loan, as stated and as
        // left out where another loan's reason said the same; and
        // the lines that state them. Named per loan below.)
        let mut reason_log: Vec<ReasonEntry> = Vec::new();
        let mut placed_reasons: Vec<(usize, usize, usize, String, StmtKind, Option<String>)> = Vec::new();
        // (Whether the place's line is at the mark: a stroke of
        // the mark's lane covers its row, or the place gets its
        // value on it.)
        let covers = |lane: &Leg| self.place.plan.lanes.get(lane).is_some_and(|l| l.spans.iter().any(|sp| sp.from <= b.row && sp.to >= b.row));
        let mark_lane = crate::facts::draw_model::mark_lane(&self.place.plan.branches, b);
        let line_arrives = covers(&mark_lane)
            // (An arm's mark on its fork's own row: a slant from
            // the fork runs into it.)
            || self.place.plan.lanes.get(&mark_lane).and_then(|l| l.arm.as_ref())
                .and_then(|a| self.place.plan.branches.get(&a.branch)).is_some_and(|pb| pb.fork == Some(b.row))
            // (Or the arm's inactive stretch from its fork, which
            // runs to the arm's first mark.)
            || self.place.plan.lanes.get(&mark_lane).and_then(|l| l.arm.as_ref())
                .and_then(|a| self.place.plan.branches.get(&a.branch).filter(|pb| pb.divides()).zip(Some(a.index)))
                .and_then(|(pb, index)| pb.arms.iter().find(|x| x.index == index).map(|arm| (pb, arm)))
                .is_some_and(|(pb, arm)| pb.fork.is_some_and(|f| f < b.row) && inactive_entry(self.place, pb, arm).is_some())
            || self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init));
        // (REL.C2: who keeps a loan a holder hands on: the reference
        // slots whose origins still carry it past this end, in the
        // borrow checker's words (G5: what they can refer to isn't
        // claimed); and the loan by its lender, G1. Not a caller's
        // loan, which every reference of its lifetime carries.)
        for &index in &b.ends {
            let end = &self.body.model.ends[index];
            // (A folded end is stated by its note, on the end's own
            // row. The same sample drawn on another row, a loop exit
            // drawn at the loop's closing row, still states it.)
            if end.excluded_issue || end.folded && b.row == end.row { continue; }
            let end_lines: Vec<(String, LineMeta)> = Vec::new();
            let holder = end.holders.iter().find(|h| self.owns(&h.place));
            // (Also a loan of a field reached through this reference,
            // `self.a` for `self`: its end is stated on the reference.)
            let field_through = self.rap.is_ref() && matches!(&end.lender, Some(Lender::Column(l))
                if l.place().is_some_and(|l| self.body.model.sites.places[self.place.place_ix.0 as usize].typed.iter().any(|p| p != l && p.contains(l))));
            let lender_side = matches!(&end.lender, Some(Lender::Column(l) | Lender::Deref(l)) if self.body.model.endpoint_is(l, self.place))
                || end.lent_columns.contains(name) || field_through;
            // (bk1 W2: an end on this sample of a loan this column
            // neither holds, lends nor is attached to, another
            // parameter's caller loan, is that loan's: its holder's
            // last use isn't a use of this column's borrow.)
            if holder.is_none() && !lender_side && !end.columns.contains(name) { continue; }
            // (txfix8 item 1: a copy of this reference passed by value,
            // `Box::new(rx)`'s implicit `&*rx`: the call borrowed nothing,
            // so its end is no end of a borrow of what rx points to.)
            if holder.is_none() && self.table.loan(self.body.function, end.loan).is_some_and(|i| i.by_value_argument) { continue; }
            // (txp2: a call's own borrow of a part of this column, `b.age`
            // in `println!("{}", b.age)`, ending when the call returns, is
            // stated on the deepest drawn column that holds the part: not
            // here where a column of the part, or of a place between, is
            // drawn.)
            if b.lender_ends.contains(&index) && self.deeper_column_lends(end) { continue; }
            // (Nor, on a mark whose end effect is only for those ends, any
            // other end it carries: as before, its own column states it.)
            if b.lender_effect && !b.lender_ends.contains(&index) { continue; }
            // (bkfix 10: on a holder's mark, another holder this end
            // is also drawn on, at its last use on this row or an
            // earlier one: its own mark here states its part, never
            // this one's. c9_04 x@L3 doesn't say v's last use at
            // L2; c6_11 s@L10 doesn't say self's.) Only for a column
            // holding a reborrow taken through that holder: on the
            // holder's own mark, the last use of a reborrow from it,
            // `raw_pair` from `through`, is why its borrow lasts.
            let kind = end.kind;
            let mutable = kind.exclusive();
            let info = self.table.loan(self.body.function, end.loan);
            // Class 2: a temporary reference coerced immediately to a raw pointer
            // parameter ends at the coercion; we state the address is passed as a
            // raw pointer without claiming an active borrow that later ends.
            if info.is_some_and(|i| i.to_raw_ptr) { continue; }
            // A reference to a constant (`let r = "hi";`, a promoted
            // `&5`): the fact layer's "static" loan lends no place
            // (MIR stores the constant, `_4 = const "hi"`), so no
            // borrow ends: said once for the mark, below. (Its
            // holder's last use is still its last use.)
            // (D34: nor, for its holder, of static data reached
            // through one. The lender's side, a call that borrowed
            // through the reference, still states that end.)
            let constant = info.is_some_and(|info| info.is_constant());
            if constant || !lender_side && self.table.static_data(self.body.function, end.loan) {
                // (Not where the read hands the reference on and the
                // place gets a value again on this row, as below.)
                // (A holder of a static-data reborrow stops at its last
                // use, `HoldEnd`: still its last use.)
                let stops = end.hold_end && info.is_some_and(|i| !i.is_constant());
                if holder.is_some_and(|h| h.live && !h.lent_itself_after && (h.last_use == Some(b.row) || stops)
                    && !(end.reason != EndReason::LoanEnds && h.last_at == Some(end.occurrence.at) && h.reassigned_here)) {
                    let text = format!("This is the last use of this {} in {n} on this path.",
                        if self.rap.is_ref() { "reference" } else { "value" });
                    let mut meta = LineMeta::kind(StmtKind::LastUseIn { holder: name.clone(), is_ref: self.rap.is_ref() });
                    if let Some(h) = holder {
                        self.last_holder_use(&mut meta, h, info.and_then(|i| i.issue));
                    }
                    let (placed, pmeta, is_panic) = on_end_path_meta(self.body, self.table, end, b.row, text, meta);
                    // (Static data's holder still stops here: its mark
                    // is the holder's last use, D34.)
                    if !constant && !ds.events.contains(&"hold_end") { ds.events.push("hold_end"); }
                    if !has_rendered(&ds.lines, &ds.metas, &rendered_line(&placed, &pmeta)) {
                        if !pmeta.qualifiers.is_empty() && end_path_qualifier(self.body, end, b.row).is_some() { ds.path_placed.insert(ds.lines.len()); }
                        if is_panic { ds.panic_placed.insert(ds.lines.len()); }
                        push_meta(&mut ds.lines, &mut ds.metas, placed, pmeta);
                    }
                    if stops && !ds.events.contains(&"last_use") { ds.events.push("last_use"); }
                }
                continue;
            }
            let mut item = EndItemState {
                index, end, end_lines, holder, field_through, lender_side, kind, mutable, info,
            };
            let mut bctx = BorrowEndCtx {
                holder_kinds: std::mem::take(&mut holder_kinds),
                stated,
                reason_log: std::mem::take(&mut reason_log),
                placed_reasons: std::mem::take(&mut placed_reasons),
                line_arrives,
            };
            // (txp2: an end stated here only as the lender's containing
            // column, `lender_ends`, runs at its own MIR point: its lines are
            // that end's, after the mark's other ends.)
            let own_point = b.lender_ends.contains(&index).then(|| ds.checkpoints.last().and_then(|c| c.1));
            if own_point.is_some() { ds.checkpoints.push((ds.lines.len(), Some(self.key_at(end.occurrence.at, 1)))); }
            // (txp2: there, a call's own borrow ending when it returns is
            // D53's one sentence, "The shared borrow of b.age that println!
            // took ends when println! returns", as where no mark carries it.)
            // (Not a loan of what lies deeper behind a reference, `***c`:
            // "the data behind c" would name what c itself points to. A
            // field the loan names as written, `r.a` of `r: &&P`, is fine.)
            let derefs = end.borrowed.as_ref().map_or(0, |p| p.projection.iter().filter(|e| matches!(e, crate::facts::schema::EndProjection::Deref)).count());
            let deep = derefs > 1 && info.is_none_or(|i| i.projected.is_none()) && matches!(end.lender, Some(Lender::Deref(_)));
            // (Nor where the call that ends it isn't the one that took it,
            // `println!("{}", r[0])`'s indexing, a closure passed to `map`:
            // the lender's own sentences name the borrower and the end.)
            let same_call = info.and_then(|i| i.to_call.as_deref().or(i.in_macro.as_deref())).zip(end.call_return.as_deref())
                .is_some_and(|(to, ret)| to.trim_end_matches("()") == ret && protocol_construct(self.body, end.loan).is_none());
            let took = own_point.and(info).filter(|_| !deep && same_call).and_then(|i| super::call_borrow_end_text(self.body, i, end, None));
            if let Some(text) = took {
                ds.events.push(if mutable { "mutable_reacquire" } else if kind == LoanKind::Shared { "static_reacquire" } else { "borrow_reacquire" });
                item.end_lines.push((text, LineMeta::default()));
            } else {
                if let Some(live_holder) = item.holder.filter(|h| h.live) {
                    self.dot_borrow_end_live_holder(di, &mut bctx, &mut item, live_holder, &mut ds.events, &ds.lines, &ds.metas);
                } else {
                    self.dot_borrow_end_proven_or_column_holder(di, &bctx, &mut item, &mut ds.events, &ds.lines);
                }
                self.dot_borrow_end_lender_side(di, &mut bctx, &mut item, &mut ds.events);
            }
            self.dot_borrow_end_caller_and_finalize(di, &mut bctx, item, ds);
            if let Some(before) = own_point { ds.checkpoints.push((ds.lines.len(), before)); }
            holder_kinds = bctx.holder_kinds;
            reason_log = bctx.reason_log;
            placed_reasons = bctx.placed_reasons;
        }
        let bctx = BorrowEndCtx { holder_kinds, stated, reason_log, placed_reasons, line_arrives };
        self.dot_borrow_end_reconcile_reasons(di, ds, bctx);
    }

    // Bind the reason before the clause can be folded into another end.
    fn borrow_reason_meta(&self, b: &ModelBoundary, end: &crate::facts::draw_model::EndOccurrence,
        why: &EndWhy, wk: StmtKind) -> LineMeta {
        let mut meta = LineMeta::kind(wk);
        if let Some(reg) = &self.body.claims {
            let (h, pred) = match why {
                EndWhy::LastUse(h, _) | EndWhy::LastUsedAt(h, _) | EndWhy::Named(h, _) => (h, BorrowClaim::LastHolderUse),
                EndWhy::Held(h) => (h, BorrowClaim::Held),
                EndWhy::Dead(h) => (h, BorrowClaim::Stops),
                _ => return meta,
            };
            meta.tokens.push(reg.loan(&self.body.model, b, Some(end), end.loan, pred, h.id().local, &h.name));
        }
        meta
    }

    /// Stage 4f1: generates holder-side release/last-use/continue clauses when this
    /// column holds the ending loan live.
    #[allow(clippy::too_many_arguments)]
    fn dot_borrow_end_live_holder(
        &self,
        di: &DotInput<'a>,
        bctx: &mut BorrowEndCtx,
        item: &mut EndItemState<'a>,
        holder: &crate::facts::draw_model::EndHolder,
        events: &mut Vec<&'static str>,
        lines: &[String],
        metas: &[LineMeta],
    ) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let index = item.index;
        let end = item.end;
        let mut end_lines = &mut item.end_lines;
        let kind = item.kind;
        let mutable = item.mutable;
        let info = item.info;
        let holder_kinds = &bctx.holder_kinds;
        let holder_end_event = |kind: LoanKind| {
            if holder_kinds.len() != 1 { "borrow_end" }
            else if kind.exclusive() { "mutable_die" }
            else if kind == LoanKind::Shared { "static_die" }
            else { "borrow_end" }
        };
        let push_end_plain = |v: &mut Vec<(String, LineMeta)>, text: String| v.push((text, LineMeta::default()));
        let push_end_kind = |v: &mut Vec<(String, LineMeta)>, text: String, kind: StmtKind| v.push((text, LineMeta::kind(kind)));
        let goes_on = |end: &crate::facts::draw_model::EndOccurrence| -> Option<String> {
            self.end_goes_on_text(end)
        };
        // Task C: the reference this holder stops using, by
        // its own type in its own cell at this end.
        let (stored, downgraded) = self.held_reference(holder, kind, end.loan);
        events.push(match end.reason {
            // (A referent's loan isn't given back by this reference.)
            EndReason::LoanEnds if holder.through_referent => "hold_end",
            EndReason::LoanEnds => holder_end_event(kind),
            EndReason::Returned => "reference_return",
            _ => "hold_end",
        });
        let what = match stored {
            Some(ty) if ty.mutable => "its mutable reference",
            Some(_) => "its shared reference",
            None => "this reference",
        };
        match &end.reason {
            EndReason::LoanEnds => {
                // With no release arrow to name the lender (none drawn:
                // no lender column, or folded), the dot names it, when
                // the facts prove the holder holds this loan (G5).
                let arrow = self.body.model.arrow_records.iter().any(|rec| rec.ends.contains(&index)
                    && matches!(&rec.arrow, Arrow::Release { lender: Some(Lender::Column(Endpoint::Place(_)) | Lender::Deref(Endpoint::Place(_))), .. }));
                let lender = info.filter(|_| !arrow && holder.proven)
                    .and_then(|info| match info.source {
                        LoanSource::Temporary => self.body.model.transfers.iter()
                            .find(|t| self.body.item_constructors.contains_key(&t.local) && t.local == holder.place.id().local
                                && Some(t.at) == info.issue && t.reference && matches!(t.how, "mut" | "shared"))
                            .map(|t| t.source_phrase.to_html().replace("each yielded element", "the yielded element"))
                            .or_else(|| argument_lender_words(self.body, info))
                            .or_else(|| temporary_lender_words(&info.lender))
                            .or_else(|| (!info.lender_place.as_ref().is_some_and(|p| p.projection.contains(&crate::facts::schema::EndProjection::Deref)))
                                .then(|| "a temporary".to_owned())),
                        LoanSource::Borrow | LoanSource::Untracked => Some(info.projected.as_ref().map(hm::projected_place_html).unwrap_or_else(|| match &end.lender {
                            Some(Lender::Deref(l @ Endpoint::Place(_))) => crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(l))),
                            Some(Lender::Column(l @ Endpoint::Place(_))) if end.borrowed.as_ref().and_then(|p| self.body.model.column_id(p)).is_some_and(|p| info.part_of.contains(p)) => format!("part of {}", styled_name_html(self.body.model.endpoint_wording(l))),
                            Some(Lender::Column(l @ Endpoint::Place(_))) => styled_name_html(self.body.model.endpoint_wording(l)),
                            _ => String::new(),
                        })).filter(|l| !l.is_empty()),
                        _ => None,
                    });
                // (A loan of the data behind the holder that ends
                // because the holder is assigned, `slice = &mut
                // slice[1..];`: a borrow of *slice, not slice's
                // borrow of its lender, which goes on.)
                let overwritten = end.why.iter().find_map(|why| match why {
                    EndWhy::Overwritten(h) if self.owns(h) => Some(styled_name_html(&format!("*{}", h.name))),
                    _ => None,
                });
                // (K3, G5: a reference that can refer to one of several
                // lenders ends them together: one line names them as
                // possible, never one as the actual lender.)
                let holder_places: Vec<_> = self.body.model.sites.places[self.place.place_ix.0 as usize].typed.iter().cloned().collect();
                let possible = possible_lenders(self.body, self.table, name, &holder_places, self.rap.is_ref(), b.row, false);
                // (lfM, R1/G5: or a loan the holder got through a call's
                // result its signature ties to several lenders, `h.r =
                // longest(&s, &t)`: what that reference could refer to.
                // "The earlier reference" where the holder has been given
                // another one since, `h.r = &t; …`.)
                let earlier = end.why.iter().any(|w| matches!(w, EndWhy::Region(_) | EndWhy::Replaced(_))) || holder.reassigned_here;
                let mut tied_alternatives: BTreeSet<String> = self.body.model.arrow_records.iter()
                    .filter(|r| r.loan == Some(end.loan) && r.tied_lenders.len() > 1
                        && matches!(&r.arrow, Arrow::Borrow { holder: h, .. } if self.body.model.endpoint_is(h, self.place)))
                    .flat_map(|r| r.tied_lenders.iter().map(|l| styled_name_html(l))).collect();
                // (Or loans passed to one call occurrence that end
                // together on this reference: it holds the one
                // reference that call returned, from one of them.)
                if tied_alternatives.is_empty() && self.rap.is_ref() {
                    // Group by callee DefId + line (not per-site Location) so two
                    // implicit `Deref::deref` coercions on the same line (e.g.
                    // `if c { One { a: &s1 } } else { One { a: &s2 } }` or
                    // `shorten(&s1, &t1)`) are recognized as alternatives (#1402).
                    #[derive(PartialEq, Eq)]
                    enum CalleeKey {
                        Def(rustc_hir::def_id::DefId),
                        Macro(rustc_hir::def_id::DefId),
                        Site(Location),
                    }
                    let callee_key = |h: &Endpoint| match h {
                        Endpoint::Call(c) => Some(CalleeKey::Def(c.callee)),
                        Endpoint::CallSite(at) => Some(match self.body.model.calls.get(at) {
                            Some(c) if c.is_macro => c.macro_def.map_or(CalleeKey::Site(*at), CalleeKey::Macro),
                            Some(c) => c.callee.map_or(CalleeKey::Site(*at), CalleeKey::Def),
                            None => CalleeKey::Site(*at),
                        }),
                        Endpoint::ClosureCall(at) => Some(self.body.model.calls.get(at)
                            .and_then(|c| c.callee)
                            .map_or(CalleeKey::Site(*at), CalleeKey::Def)),
                        _ => None,
                    };
                    let call_of = |loan: usize| self.body.model.arrow_records.iter().find_map(|r| match &r.arrow {
                        Arrow::Borrow { lender, holder: h, .. } if r.loan == Some(loan) && h.is_call() => {
                            let key = callee_key(h)?;
                            self.table.loan(self.body.function, loan).filter(|i| self.body.model.sites.places[self.place.place_ix.0 as usize].typed.iter().any(|p| i.via_call.contains(p)))
                                .map(|i| ((key, i.line), self.body.model.endpoint_wording(lender).to_owned()))
                        }
                        _ => None,
                    });
                    if let Some((at, _)) = call_of(end.loan) {
                        let same_call: Vec<(usize, String)> = self.body.model.ends.iter().filter(|e| e.row == end.row && e.reason == EndReason::LoanEnds
                                && e.holders.iter().any(|h| self.owns(&h.place)))
                            .filter_map(|e| call_of(e.loan).filter(|(a, _)| *a == at).map(|(_, l)| (e.loan, l))).collect();
                        let same_call_loans: BTreeSet<usize> = same_call.iter().map(|&(l, _)| l).collect();
                        let mut seen_lenders: BTreeSet<(Option<rustc_middle::mir::Local>, String)> = BTreeSet::new();
                        let mut collected: BTreeSet<String> = BTreeSet::new();
                        for (loan, l) in same_call {
                            let Some(i) = self.table.loan(self.body.function, loan) else { continue };
                            if i.made_through.iter().any(|m| *m != loan && same_call_loans.contains(m)) {
                                continue;
                            }
                            // A reborrow through a reference (`&*x`, `&*y`) borrows
                            // the referenced data, not the reference bindings `x`/`y`.
                            // Walk ALL parent loans in `made_through` (not only `.first()`)
                            // so indirect writes (`**z = &t;`) include every reaching lender.
                            if i.through.is_some() || i.lender.starts_with('*') {
                                let mut stack: Vec<(usize, usize)> = vec![(loan, 0)];
                                let mut visited: BTreeSet<usize> = BTreeSet::new();
                                let mut found_owned = false;
                                while let Some((cur_id, depth)) = stack.pop() {
                                    if !visited.insert(cur_id) || depth > 8 { continue; }
                                    let Some(cur) = self.table.loan(self.body.function, cur_id) else { continue };
                                    if cur.through.is_none() && !cur.lender.starts_with('*') && cur.source == LoanSource::Borrow {
                                        found_owned = true;
                                        if seen_lenders.insert((cur.lender_local, cur.lender.clone())) {
                                            collected.insert(styled_name_html(&cur.lender));
                                        }
                                    } else {
                                        for &parent_id in &cur.made_through {
                                            stack.push((parent_id, depth + 1));
                                        }
                                    }
                                }
                                if !found_owned && seen_lenders.insert((i.lender_local, i.lender.clone())) {
                                    collected.insert(crate::facts::place_wording::data_behind(&styled_name_html(&l)));
                                }
                            } else if seen_lenders.insert((i.lender_local, i.lender.clone())) {
                                collected.insert(styled_name_html(&l));
                            }
                        }
                        tied_alternatives = collected;
                    }
                }
                let (possible, earlier) = if possible.is_empty() && tied_alternatives.len() > 1 {
                    (tied_alternatives.into_iter().collect::<Vec<_>>(), earlier)
                } else { (possible, false) };
                let tied = self.column_key().places.iter().any(|p| self.body.model.tied_only.contains(&(end.loan, p.clone())));
                let scope_reborrow_lender = self.scope_reborrow_lender(end);
                if let Some(lender_ep) = scope_reborrow_lender.filter(|_| matches!(kind, LoanKind::Mutable | LoanKind::Shared)) {
                    let r_html = styled_name_html(self.body.model.endpoint_wording(lender_ep));
                    let kind_word = if mutable { "mutable" } else { "shared" };
                    push_end_plain(&mut end_lines, self.scope_reborrow_holder_text(end, info, &n, &r_html, kind_word));
                } else if tied && matches!(kind, LoanKind::Mutable | LoanKind::Shared) {
                    // (K2, D2: a signature's tie, no reference: the
                    // holder never refers to the lender.)
                    let lender = match &end.lender {
                        Some(Lender::Column(l @ Endpoint::Place(_))) => styled_name_html(self.body.model.endpoint_wording(l)),
                        Some(Lender::Deref(l @ Endpoint::Place(_))) => crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(l))),
                        _ => "the lender".to_owned(),
                    };
                    push_end_plain(&mut end_lines, format!("{n} holds no reference to {lender}, but the borrow checker kept {lender} borrowed while {n} was in use; that ends here"));
                } else if let Some(text) = (matches!(kind, LoanKind::Mutable | LoanKind::Shared) && !holder.through_referent && overwritten.is_none())
                    .then(|| self.union_end_line(name, b.row)).flatten() {
                    if !end_lines.iter().any(|(l, _)| l == &text) && !has_rendered(lines, metas, &text) { push_end_plain(&mut end_lines, text); }
                } else if !possible.is_empty() && matches!(kind, LoanKind::Mutable | LoanKind::Shared) && !holder.through_referent && overwritten.is_none() {
                    // (nrfix5, Book c10_07: two possible lenders are
                    // "neither", more "none of them".)
                    let none = if possible.len() == 2 { "neither" } else { "none of them" };
                    // (txfix18 C077: what the reference can refer to, as its
                    // line names it from the model's typed targets, "a or an
                    // element of v" for `v.iter().next().unwrap()`: the
                    // loans' lenders, "a or v", name the vector, which the
                    // reference doesn't refer to.)
                    let contents = (!earlier).then(|| super::reference_contents_at(self.place, &b.leg, b.row)).flatten().flatten();
                    let referents = contents
                        .map(|t| {
                            // (A bare caller target is named as the place it
                            // is, "the data behind s" for `*s`, `self.items`
                            // for `(*self).items`, as this sentence named it
                            // before: "the caller's value (initially *s)"
                            // says the same less plainly.)
                            let (bare, typed): (Vec<_>, Vec<_>) = t.iter().cloned()
                                .partition(|r| r.caller && !r.within && !r.element && r.reborrow.is_none());
                            let mut labels = titles::reference_target_labels(&typed);
                            labels.extend(bare.iter().map(|r| match r.place.name.strip_prefix('*') {
                                Some(rest) if r.place.projection == [crate::facts::schema::EndProjection::Deref] =>
                                    crate::facts::place_wording::data_behind(&styled_name_html(rest)),
                                _ => r.place.to_html(),
                            }));
                            labels.into_iter().collect::<Vec<_>>()
                        })
                        // A guard can overwrite a reference on all real
                        // edges, and multiple loans can name the same
                        // target. Don't promote a lender to a referent.
                        .filter(|t| !t.is_empty() && t.len() <= possible.len()
                            && (t.len() < possible.len() && self.rap.is_ref()
                                && (t.len() > 1 || contents.is_some_and(|targets| targets.iter().all(|p| p.within || p.element)))
                                || (t.len() == possible.len() || self.returned_by(&self.body.component_returns))
                                    && possible.iter().any(|p| !t.contains(p)
                                        && !p.starts_with(&crate::facts::place_wording::data_behind("")))))
                        .unwrap_or_else(|| possible.clone());
                    let subject = if earlier { format!("The earlier reference in {n}") } else if self.rap.is_ref() { n.clone() } else { format!("The reference in {n}") };
                    let call_field = info.is_some_and(|i| i.via_call.iter().any(|p|
                        !p.projection.is_empty() && holder_places.contains(p)));
                    let text = if holder_places.iter().any(|p| self.body.flow.references.exposed(&self.body.model, p.local, end.occurrence.at)) {
                        format!("An indirect write may have changed the source of {n}. The borrow checker stops tracking loans of {} through {n} here", and_list(&possible))
                    } else if referents == possible && self.body.different_pointee.contains(&(end.loan, holder.place.id().local)) {
                        format!("The borrow checker stops tracking loans from {} through {n} here", and_list(&possible))
                    } else if call_field && referents == possible {
                        let installed = info.and_then(|i| i.issue).is_some_and(|issue|
                            self.body.flow.installs_call_loan(end.occurrence.at, issue));
                        let reference = if earlier && !installed { format!("the earlier reference in {n}") } else { n.clone() };
                        format!("The borrow checker considers {} possible sources for {reference}; {none} stays borrowed through {n} after this", and_list(&possible))
                    } else if referents.len() < possible.len() {
                        if referents.len() == 1 {
                            format!("{subject} refers to {}. The borrow checker kept {} borrowed through {n} until here", referents[0], and_list(&possible))
                        } else {
                            let others = possible.iter().filter(|p| !referents.contains(p)).cloned().collect::<Vec<_>>();
                            let tracked = and_list(&others);
                            format!("{subject} can refer to {}. The borrow checker also tracks {tracked} through {n} until these loans end here", referents.join(" or "))
                        }
                    } else {
                        format!("{subject} can refer to {}; {none} stays borrowed through {n} after this", referents.join(" or "))
                    };
                    if !end_lines.iter().any(|(l, _)| l == &text) && !has_rendered(lines, metas, &text) { push_end_plain(&mut end_lines, text); }
                } else {
                    let (text, sk) = match kind {
                        // (It holds the loan only through its referent, which
                        // holds the borrow: `it = &mut v.iter()`.)
                        LoanKind::Mutable | LoanKind::Shared if holder.through_referent => {
                            let lender = match &end.lender {
                                Some(Lender::Column(l @ Endpoint::Place(_))) => format!(" of {}", styled_name_html(self.body.model.endpoint_wording(l))),
                                Some(Lender::Deref(l @ Endpoint::Place(_))) => format!(" of the data behind {}", styled_name_html(self.body.model.endpoint_wording(l))),
                                _ => String::new(),
                            };
                            // The referent can pass the loan on. Its end need
                            // not be a use of the pointer to that referent.
                            let kind = if mutable { "mutable" } else { "shared" };
                            let text = format!("The {kind} borrow{lender} ends here");
                            (text, StmtKind::Plain)
                        }
                        LoanKind::Mutable | LoanKind::Shared if overwritten.is_some() && !downgraded =>
                            (if holder.stores_loan {
                                // The assignment kills the loan through the old slot, but
                                // the RHS is itself the reborrow of that slot's referent.
                                format!("{n} now holds the reborrow through its previous reference")
                            } else {
                                format!("The {} borrow of {} ends", if mutable { "mutable" } else { "immutable" }, overwritten.unwrap_or_default())
                            }, StmtKind::Plain),
                        LoanKind::Unique => (format!("{n}'s unique borrow ends here"), StmtKind::Plain),
                        // (r57k2 B1: a shared reference made from this
                        // mutable borrow on some paths only, `if flag {
                        // Some(r) } else { Some(&s) }`: it relies on it on
                        // those paths.)
                        LoanKind::Mutable if holder.place.id().projection.is_empty() && self.body.model.mixed_pairs.contains_key(&holder.place.id().local) => {
                            let permissions = hm::pair_permissions(self.body.model.mixed_pairs[&holder.place.id().local]);
                            let source = info.map_or(String::new(), |l| format!(" of {}", stored_lender_words(l)));
                            (format!("The mutable borrow{source} tracked through {n} ends. {permissions}"), StmtKind::Plain)
                        }
                        LoanKind::Mutable if self.body.model.shared_vectors.contains(&holder.place.id().local) => {
                            let source = self.table.loan(self.body.function, end.loan)
                                .and_then(|l| l.lender_place.as_ref())
                                .and_then(|p| self.body.model.place_wording(p))
                                .map_or(String::new(), |s| format!(" of {}", styled_name_html(s)));
                            (format!("The mutable borrow{source} tracked through {n} ends here. Each element is a shared reference"), StmtKind::Plain)
                        }
                        LoanKind::Mutable if downgraded && holder.carried_on_some_paths => (match lender {
                            Some(lender) => format!("{n}'s shared reference is no longer used, so the mutable borrow of {lender} ends; {n} relied on it on the paths that made its reference from it"),
                            None => format!("{n}'s shared reference is no longer used, so the mutable borrow ends; {n} relied on it on the paths that made its reference from it"),
                        }, StmtKind::Plain),
                        LoanKind::Mutable if downgraded => (match lender {
                            Some(lender) => format!("{n}'s shared reference is no longer used, so the mutable borrow of {lender} it relies on ends"),
                            None => format!("{n}'s shared reference is no longer used, so the mutable borrow it relies on ends"),
                        }, StmtKind::Plain),
                        LoanKind::Mutable | LoanKind::Shared => (match lender {
                            Some(lender) => format!("{n}'s {} borrow of {lender} ends", if mutable { "mutable" } else { "immutable" }),
                            None if mutable => hm::event_dot_mut_return(name),
                            None => hm::event_dot_static_return(name),
                        }, StmtKind::HolderBorrowEnds { holder: name.clone() }),
                        // (Unknown or two-phase: no kind claimed.)
                        _ => (format!("{n}'s borrow ends here"), StmtKind::Plain),
                    };
                    push_end_kind(&mut end_lines, text, sk);
                }
                if end.fieldless.as_ref().is_some_and(|p| p == &holder.place) {
                    end_lines.push((format!("On this path {n} has an empty variant and holds no reference."), LineMeta::trailing()));
                }
            }
            // (REL.C2: whose borrow goes on, where the facts prove
            // this holder holds it: `largest`'s, of an element of `*list`.)
            EndReason::Returned => {
                // (fx8: the lender a Returned end names, where the
                // facts prove this holder holds it.)
                let returned_lender = |end: &crate::facts::draw_model::EndOccurrence, proven: bool| {
                    self.table.loan(self.body.function, end.loan).filter(|_| proven).and_then(|info|
                        info.projected.as_ref().map(hm::projected_place_html).or_else(|| match &end.lender {
                            Some(Lender::Column(l @ Endpoint::Place(_))) => Some(styled_name_html(self.body.model.endpoint_wording(l))),
                            Some(Lender::Deref(l @ Endpoint::Place(_))) => Some(crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(l)))),
                            _ => None,
                        }))
                };
                // (txfix23 C023: the returned value is a reborrow through
                // this reference, MIR `_0 = &(*s)` for `fn f(s: &mut String)
                // -> &String { s }`, not a copy of it: s's own reference
                // stays in s, so s doesn't pass it on. A shared reference's
                // reborrow, `&*p` of `p: &String`, is a copy of it.)
                let reborrowed = self.body.model.arrow_records.iter().any(|r| matches!(&r.arrow, Arrow::Return { from, row }
                        if *row == b.row && (self.body.model.endpoint_is(from, self.place) || self.body.model.endpoint_is_deref_of(from, self.place)))
                    && matches!(r.transfer_kind(), TransferKind::Borrow(_)) && r.copied_reference.is_none());
                // (txfix27 C048: `fn free_tied<'a>(e: &'a Excerpt<'a>) ->
                // &'a str { e.part }` returns a copy of the reference
                // stored in `*e`, MIR `_0 = copy ((*_1).0)`, and `&self ->
                // &str { self.part }` a reborrow of `*self.part`: the
                // signature keeps the caller's borrow going in the result,
                // but e's own reference isn't what the caller receives.
                // Only a return of the holder itself, or of `*holder`,
                // passes its reference on.)
                let typed = &self.body.model.sites.places[self.place.place_ix.0 as usize].typed;
                let returned: Vec<&crate::facts::PlaceId> = self.body.model.arrow_records.iter().filter_map(|r| match &r.arrow {
                    Arrow::Return { from: Endpoint::Place(p), row } if *row == b.row => Some(p),
                    _ => None,
                }).collect();
                let own = |p: &crate::facts::PlaceId| typed.iter().any(|t| p.local == t.local && (p.projection == t.projection
                    || p.projection.len() == t.projection.len() + 1 && p.projection.starts_with(&t.projection)
                        && p.projection.last() == Some(&crate::facts::EndProjection::Deref)));
                let behind = |p: &crate::facts::PlaceId| typed.iter().any(|t| p.local == t.local && p.projection.len() > t.projection.len() + 1
                    && p.projection.starts_with(&t.projection) && p.projection[t.projection.len()] == crate::facts::EndProjection::Deref);
                let reached_through = !returned.iter().any(|p| own(p)) && returned.iter().any(|p| behind(p));
                let passes = if reborrowed && self.rap.is_mutref() { format!("{n} keeps its own reference; the caller receives a reborrow through it") }
                    else if reached_through { format!("The returned value is reached through {n}") }
                    else { format!("{n} passes its reference to the caller") };
                match returned_lender(end, holder.proven) {
                    Some(lender) => {
                        let local=holder.place.id().local;
                        let tail = if self.body.flow.defs(local).count()>1 && self.body.flow.defs(local).all(|a|
                            self.body.flow.simple_source(a) && !self.body.model.exec_order.block_reaches(a.block,a.block)) {
                            format!("when that reference comes from {lender}, its borrow continues in the returned value")
                        } else { format!("the borrow of {lender} continues in the returned value") };
                        push_end_kind(&mut end_lines, format!("{passes}; {tail}."), StmtKind::RefPassedToCaller { holder: name.clone(), tail });
                        if let (Some(reg),Some(p),Some((_,meta)))=(&self.body.claims,&end.borrowed,end_lines.last_mut()) {
                            let local=holder.place.id().local;
                            meta.loan_token(reg.flow(&self.body.model,FlowClaim::ReturnedRef{lender:p.local.index()},
                                local,reg.stores(rustc_middle::mir::RETURN_PLACE),n.clone(),&end.leg));
                        }
                    }
                    // (A sibling end of the same mark that names its
                    // lender already says it; a second, generic copy
                    // of the same sentence adds nothing.)
                    None if b.ends.iter().any(|&other| other != index && {
                        let other = &self.body.model.ends[other];
                        other.reason == EndReason::Returned
                            && other.holders.iter().find(|h| self.owns(&h.place)
                                && self.place.locals.contains(&rustc_middle::mir::Local::from_usize(h.place.local)))
                                .is_some_and(|h| h.live && returned_lender(other, h.proven).is_some())
                    }) => {}
                    None => {
                        let tail = "the borrow continues in the returned value".to_owned();
                        push_end_kind(&mut end_lines, format!("{passes}; {tail}."), StmtKind::RefPassedToCaller { holder: name.clone(), tail });
                    }
                }
            }
            EndReason::ForwardedTo(destinations) => {
                // (txfix28 C002: a copy into a `let` binding's slot before
                // its `let` finishes, `Some(x1) => x1` in `let r1 = match
                // …`: r1 doesn't exist yet (E0425); the value being
                // prepared for it gets the reference.)
                let to = destinations.iter().map(|p| if self.body.model.place_at(&p.id()).is_some_and(|m| staged_on_leg(m, &b.leg, b.row)) {
                    format!("the value being prepared for {}", styled_name_html(&p.name))
                } else { styled_name_html(&p.name) }).collect::<Vec<_>>().join(" and ");
                // (`let rb2 = &mut rb;` passes rb nothing: that end is
                // `EndReason::BorrowedBy`, txfix13 item 5; intR46 removed
                // txfix12's renderer-side copy of the same test.)
                let uncertain = self.place.locals.iter().any(|&l|
                    self.body.flow.references.exposed(&self.body.model, l, end.occurrence.at));
                push_end_plain(&mut end_lines, if uncertain {
                    format!("{n} stops using {what} after passing it to {to} while the borrow checker still tracks the loan. A write through an alias may have changed which reference was passed.")
                } else {
                    format!("{n} stops using {what} after passing it to {to}; the borrow continues.")
                });
            }
            // (txfix13 item 5: `let q = &mut z` borrows z itself; z keeps
            // its reference, and q can reach it, `**q`.)
            EndReason::BorrowedBy(borrowers) => {
                let by = borrowers.iter().map(|p| styled_name_html(&p.name)).collect::<Vec<_>>().join(" and ");
                push_end_plain(&mut end_lines, format!("{n} still holds {what}; {by} borrows {n} and can reach that reference through it; the borrow continues."));
            }
            // (A caller's loan outlives the body: the holder stops,
            // the caller's value stays borrowed.)
            EndReason::HolderStopsUsing if end.lender.as_ref().is_some_and(Lender::is_caller) =>
                push_end_kind(&mut end_lines,
                    format!("{n} stops using {what}; the caller's value stays borrowed."),
                    StmtKind::HolderStopsCallerBorrow { holder: name.clone() }),
            // (txfix15 C065: a shared loan a `&mut` holder's type carries,
            // `el = &mut refs[0]` with `refs = vec![&a1]`: el's own mutable
            // borrow ends; the borrow that goes on is that other one.)
            EndReason::HolderStopsUsing if stored.is_some_and(|ty| ty.mutable) && !kind.exclusive() => push_end_kind(&mut end_lines,
                format!("{n} stops using {what}; {}.", goes_on(end).map(|g| g.replacen("the borrow continues", "the shared loan linked to its lifetime continues", 1))
                    .unwrap_or_else(|| "the shared loan linked to its lifetime continues".to_owned())),
                StmtKind::HolderStopsRef { holder: name.clone() }),
            // The iterator keeps its borrow independently of which
            // reference the loop variable now contains (said below).
            EndReason::HolderStopsUsing if holder.item_written => {}
            // (r57k2 C387: a holder borrowed itself, `let g = || f();`
            // capturing f by reference: it doesn't stop; what borrows it
            // reads its reference later.)
            EndReason::HolderStopsUsing if holder.lent_itself_after => {
                let target = reference_contents_at(self.place, &b.leg, b.row).flatten()
                    .map(|t| titles::reference_target_labels(t))
                    .filter(|t| t.len() == 1 && !holder.reassigned_here)
                    .and_then(|t| t.into_iter().next())
                    .map_or(String::new(), |t| format!(" to {t}"));
                push_end_plain(&mut end_lines,
                    format!("{n} still holds {what}{target}. Borrowing {n} gives access to that reference, so the original borrow continues."));
            }
            // The initial reference may have been replaced through
            // an alias. Report its continuing restriction below.
            EndReason::HolderStopsUsing if info.and_then(|i| i.issue)
                .is_some_and(|issue| self.body.flow.exposed_input(&holder.place.id(), issue)) => {}
            EndReason::HolderStopsUsing => push_end_kind(&mut end_lines,
                format!("{n} stops using {what}; {}.", goes_on(end).unwrap_or_else(|| "the borrow continues".to_owned())),
                StmtKind::HolderStopsRef { holder: name.clone() }),
        }
        // Its last read is on this mark (whatever happens to the
        // loan): the same clause as an earlier last-use mark.
        // (Not where that read hands the reference on and the
        // place is given a value again on this row: it may get
        // the same reference back, D1.)
        let handoff = end.reason != EndReason::LoanEnds && holder.last_at == Some(end.occurrence.at)
            && holder.reassigned_here;
        if holder.last_use == Some(b.row) && !handoff && !holder.lent_itself_after {
            push_end_kind(&mut end_lines,
                format!("This is the last use of this {} in {n} on this path.",
                    if self.rap.is_ref() { "reference" } else { "value" }),
                StmtKind::LastUseIn { holder: name.clone(), is_ref: self.rap.is_ref() });
            if let Some((_, meta)) = end_lines.last_mut() {
                self.last_holder_use(meta, holder, info.and_then(|i| i.issue));
            }
        }
        // Who keeps the loan live after this holder: the
        // fact's continuing places, or the loop's iterator.
        if !matches!(end.reason, EndReason::LoanEnds | EndReason::Returned)
            && !(end.reason == EndReason::HolderStopsUsing && end.lender.as_ref().is_some_and(Lender::is_caller)) {
            if let Some(info) = info {
                let lender = info.projected.as_ref().map(hm::projected_place_html).unwrap_or_else(|| match &end.lender {
                    Some(Lender::Column(name @ Endpoint::Place(_))) if end.borrowed.as_ref().and_then(|p| self.body.model.column_id(p)).is_some_and(|p| info.part_of.contains(p)) => format!("Part of {}", styled_name_html(self.body.model.endpoint_wording(name))),
                    Some(Lender::Column(name @ Endpoint::Place(_))) => styled_name_html(self.body.model.endpoint_wording(name)),
                    Some(Lender::Deref(name @ Endpoint::Place(_))) => format!("The data behind {}", styled_name_html(self.body.model.endpoint_wording(name))),
                    Some(lender) if lender.is_caller() => "The caller's value".to_owned(),
                    _ => "The borrowed place".to_owned(),
                });
                let stays = if !end.continuing.is_empty() {
                    let holders = end.continuing.iter().map(|p| styled_name_html(&p.name)).collect::<Vec<_>>().join(" or ");
                    let candidates: BTreeSet<_> = self.body.model.ends.iter().filter(|other|
                        other.occurrence.at == end.occurrence.at && other.reason == end.reason
                        && other.holders.iter().any(|h| h.place == holder.place)
                        && other.continuing.iter().any(|p| end.continuing.iter().any(|q| p.local == q.local && p.projection == q.projection)))
                        .filter_map(|e| match &e.lender {
                            Some(Lender::Column(p @ Endpoint::Place(_))) => Some(styled_name_html(self.body.model.endpoint_wording(p))),
                            _ => None,
                        }).collect();
                    if candidates.len() > 1 && candidates.contains(&lender) {
                        let targets = candidates.iter().cloned().collect::<Vec<_>>().join(" and ");
                        format!("The borrow checker tracks loans from {targets} through {holders}")
                    } else {
                        format!("{lender} stays borrowed while {holders} is in use")
                    }
                } else if end.continuing_iterator {
                    format!("{lender} stays borrowed while {} is in use", hm::LOOP_ITERATOR_HOLDER)
                } else {
                    format!("{lender} stays borrowed")
                };
                // (bkfix 3: not where the holder's own end line
                // already says it, "… stops using its shared
                // reference; the borrow continues: v stays
                // borrowed while the `for` loop's iterator is in use".)
                let continues = format!("the borrow continues: {}", lower_first(&stays));
                let carried = format!("the shared loan linked to its lifetime continues: {}", lower_first(&stays));
                if !end_lines.iter().any(|(l, _)| l.trim_end_matches('.').ends_with(&continues) || l.contains(&format!("{continues}.")) || l.contains(&carried)) {
                    push_end_plain(&mut end_lines, format!("{stays}."));
                }
            }
        }
    }

    /// Stage 4f2: generates holder-side clauses when the holder is proven-not-live
    /// or listed on `end.columns` without being the lender.
    fn dot_borrow_end_proven_or_column_holder(
        &self,
        di: &DotInput<'a>,
        bctx: &BorrowEndCtx,
        item: &mut EndItemState<'a>,
        events: &mut Vec<&'static str>,
        lines: &[String],
    ) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let index = item.index;
        let end = item.end;
        let mut end_lines = &mut item.end_lines;
        let holder = item.holder;
        let lender_side = item.lender_side;
        let kind = item.kind;
        let info = item.info;
        let line_arrives = bctx.line_arrives;
        let holder_kinds = &bctx.holder_kinds;
        let marked_holder = |h: &crate::facts::draw_model::EndHolder| self.holder_states_its_own_end(end, lender_side, b.row, &b.ends, h);
        let holder_end_event = |kind: LoanKind| {
            if holder_kinds.len() != 1 { "borrow_end" }
            else if kind.exclusive() { "mutable_die" }
            else if kind == LoanKind::Shared { "static_die" }
            else { "borrow_end" }
        };
        let push_end_plain = |v: &mut Vec<(String, LineMeta)>, text: String| v.push((text, LineMeta::default()));
        let push_end_kind = |v: &mut Vec<(String, LineMeta)>, text: String, kind: StmtKind| v.push((text, LineMeta::kind(kind)));
        let goes_on = |end: &crate::facts::draw_model::EndOccurrence| -> Option<String> {
            self.end_goes_on_text(end)
        };
        if let Some(holder) = holder.filter(|h| h.proven && self.live_at(h.before) != Some(false) && line_arrives) {
            // A holder the facts prove holds this loan, that no
            // longer acts here (D12: its last read is on an
            // earlier mark, so no release arrow starts from it).
            // Its line reaches the end (its own cell before the
            // end still holds the value), so its dot says what
            // ends and when it was last used, without claiming
            // a use here. (A slot already dead there says
            // nothing: the lender's dot explains the end, D12.
            // Nor one whose line ends above the mark, on the
            // mark's lane: a let-chain's `else` entered after
            // the holder's last use has no line of it, and a dot
            // there would be on a dead holder.)
            if end.reason == EndReason::LoanEnds {
                let (_, downgraded) = self.held_reference(holder, kind, end.loan);
                events.push(holder_end_event(kind));
                let scope_reborrow_lender = self.scope_reborrow_lender(end);
                if let Some(lender_ep) = scope_reborrow_lender.filter(|_| matches!(kind, LoanKind::Mutable | LoanKind::Shared)) {
                    let r_html = styled_name_html(self.body.model.endpoint_wording(lender_ep));
                    let kind_word = if kind.exclusive() { "mutable" } else { "shared" };
                    push_end_plain(&mut end_lines, self.scope_reborrow_holder_text(end, info, &n, &r_html, kind_word));
                } else {
                    let (text, sk) = match kind {
                        LoanKind::Mutable if downgraded => (format!("{n}'s shared reference relies on a mutable borrow; that borrow ends here"), StmtKind::Plain),
                        LoanKind::Mutable => (hm::event_dot_mut_return(name), StmtKind::HolderBorrowEnds { holder: name.clone() }),
                        LoanKind::Shared => (hm::event_dot_static_return(name), StmtKind::HolderBorrowEnds { holder: name.clone() }),
                        _ => (format!("{n}'s borrow ends here"), StmtKind::Plain),
                    };
                    push_end_kind(&mut end_lines, text, sk);
                    // (geo7d: once, where another end of the mark
                    // already says when it was last used.)
                    // (txfix20: not where only the paths that run give that
                    // row, on an end only the borrow checker's paths reach.)
                    if let Some(last) = holder.last_use.filter(|_| !holder.last_use_runtime_only && !holder.lent_itself_after).map(crate::row_space::shown_line) {
                        let said = format!("{n} was last used at L{last} on this path");
                        if !end_lines.iter().map(|(l, _)| l).chain(lines.iter()).any(|l| l.contains(&said)) {
                            push_end_plain(&mut end_lines, format!("{said}."));
                        }
                    }
                }
            } else if let Some(last) = holder.last_use.filter(|_| !holder.last_use_runtime_only && !holder.lent_itself_after).map(crate::row_space::shown_line) {
                // (The loan goes on: say only when this holder
                // last used it.)
                events.push("hold_end");
                push_end_plain(&mut end_lines, if end.lender.as_ref().is_some_and(Lender::is_caller) {
                    format!("{n} was last used at L{last} on this path; the caller's value stays borrowed.")
                } else { format!("{n} was last used at L{last} on this path; {}.", goes_on(end).unwrap_or_else(|| "the borrow continues".to_owned())) });
            }
        } else if !lender_side && end.columns.contains(name)
            // (mf7: not on a holder repointed away from the loan, D12.)
            && !end.holders.iter().any(|h| h.repointed_away && self.owns(&h.place))
            // (Nor on a holder the facts prove held it, whose line
            // isn't at the mark, above: the lender's dot states it.)
            && !holder.is_some_and(|h| h.proven && !line_arrives) {
            // The end is attached to this column (a parameter, a
            // projected base) with no role the facts prove: state
            // the exact loan's end or hand-off without inventing
            // a holder or freeing the place's other loans.
            // (bkfix2 1: where this column, or a field of it, is the
            // holder whose last use, on an earlier row of this path,
            // is the end's one reason, Book c8_03 third@L6 on the
            // `None` path: the borrow ended after that use, as the
            // lender's mark says, never "This borrow ends here". A
            // call returning or another holder's use here does end
            // it here.)
            let ended_before = end.reason == EndReason::LoanEnds && !end.why.is_empty() && end.why.iter().all(|w| matches!(w,
                EndWhy::LastUsedAt(h, line) | EndWhy::LastUse(h, line) | EndWhy::Named(h, line)
                    if (self.owns(h) || h.name.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.'))) && *line != b.row));
            if ended_before {
                let word = info.and_then(hm::loan_kind_word).map_or(String::new(), |k| format!(" {k}"));
                events.push("loan_end");
                for why in &end.why {
                    if let EndWhy::LastUsedAt(h, line) | EndWhy::LastUse(h, line) | EndWhy::Named(h, line) = why {
                        let line = crate::row_space::shown_line(line);
                        let text = format!("{}'s{word} borrow ended after its last use at L{line} on this path.", styled_name_html(&h.name));
                        if !end_lines.iter().any(|(l, _)| l == &text) { push_end_plain(&mut end_lines, text); }
                    }
                }
            } else if end.reason == EndReason::LoanEnds && self.scope_reborrow_lender(end).is_some() {
                // (vfix14b NC8: the reborrow through `r` is killed where `r`
                // goes out of scope, `W { o: Some(r) }` built in a block
                // whose value is then stored in `w`: the reference it made
                // goes on in this column and the loans `r` held still
                // restrict their lenders, so nothing ends here. `r`'s own
                // dot says what its scope end does.)
            } else if end.reason == EndReason::LoanEnds {
                let word = info.and_then(hm::loan_kind_word).map_or(String::new(), |k| format!(" {k}"));
                events.push("loan_end");
                // (r57k3 B2: by its lender where that isn't this column:
                // on `s` of `let s: &String = &gx;`, the loan ending is
                // the temporary borrow of gx, not the one s goes on
                // holding, and "This borrow" read as s's own.)
                let lender = info.and_then(|i| i.projected.as_ref().map(hm::projected_place_html)).or_else(|| match &end.lender {
                    Some(Lender::Column(l @ Endpoint::Place(_))) => Some(styled_name_html(self.body.model.endpoint_wording(l))),
                    Some(Lender::Deref(l @ Endpoint::Place(_))) => Some(crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(l)))),
                    _ => None,
                }).filter(|l| *l != *n)
                    // (Where this column, or a part of it, `k2`'s payload of
                    // `Some(&mut s)`, holds the loan, it is its own: "This".)
                    .filter(|_| !info.is_some_and(|i| i.direct_holders.iter().any(|h| self.body.model.sites.places[self.place.place_ix.0 as usize].typed.contains(h)
                        || self.place.locals.contains(&h.local))));
                // When the same column carries several loans, "this
                // borrow" cannot tell the student which one ended.
                let lender = lender.or_else(|| {
                    if !b.ends.iter().any(|&i| {
                        let other = &self.body.model.ends[i];
                        other.loan != end.loan && other.borrowed != end.borrowed
                            && (other.issued_on_some_paths || end.issued_on_some_paths)
                            && other.occurrence == end.occurrence
                    }) { return None; }
                    match &end.lender {
                        Some(Lender::Column(l @ Endpoint::Place(_))) if info?.projected.is_none() =>
                            Some(styled_name_html(self.body.model.endpoint_wording(l))),
                        _ => None,
                    }
                });
                let site = info.filter(|_| lender.is_some() && !end.issued_on_some_paths && b.ends.iter().any(|&i| {
                    let other = &self.body.model.ends[i];
                    other.loan != end.loan && other.borrowed == end.borrowed && other.occurrence == end.occurrence
                        && !other.issued_on_some_paths && !other.excluded_issue
                })).map(|i| format!(" made at L{}:C{}", crate::row_space::shown_line(&i.line), i.col)).unwrap_or_default();
                let partial = end.why.iter().any(|why| matches!(why, EndWhy::Dead(h)
                    if !h.projection.is_empty() && end.holders.iter().any(|x| x.place == *h && x.carried_on_some_paths)));
                let s1 = match lender {
                    Some(l) if end.issued_on_some_paths && end.released_after_issue => format!("On paths where this{word} borrow of {l} is still live, it ends here; that loan no longer restricts access."),
                    None if end.issued_on_some_paths && end.released_after_issue => format!("On paths where this{word} borrow is still live, it ends here; that loan no longer restricts access."),
                    Some(l) if end.issued_on_some_paths => format!("On paths where this{word} borrow of {l} was made, it ends here; that loan no longer restricts access."),
                    None if end.issued_on_some_paths => format!("On paths where this{word} borrow was made, it ends here; that loan no longer restricts access."),
                    Some(l) if end.ended_earlier || partial => format!("The{word} borrow of {l}{site} ends here if it is still live; that loan no longer restricts access."),
                    Some(l) => format!("The{word} borrow of {l}{site} ends here; that loan no longer restricts access."),
                    None if partial => format!("This{word} borrow ends here if it is still live; that loan no longer restricts access."),
                    None => format!("This{word} borrow ends here; that loan no longer restricts access."),
                };
                let s2 = "Ending the borrow does not move the borrowed data.".to_owned();
                end_lines.push((
                    format!("{s1} {s2}"),
                    LineMeta { clauses: vec![ Clause::new(s1), Clause::new(s2), ], ..Default::default() },
                ));
            } else if b.ends.iter().any(|&other| other != index && {
                // (lfS: a sibling end of the same mark, where this column
                // is a live holder, already says this
                // column stops and whose borrow goes on, `Part { part:
                // &s }` through `Deref`: the reborrow and the loan it is
                // made through hand off together. A second, generic
                // copy of the sentence adds nothing.)
                let other = &self.body.model.ends[other];
                other.reason != EndReason::LoanEnds
                    && other.holders.iter().any(|h| h.live && self.owns(&h.place)
                        && self.place.locals.contains(&rustc_middle::mir::Local::from_usize(h.place.local)))
                    && goes_on(other) == goes_on(end)
            }) {
            } else {
                // (txfix6 item 2: a caller's loan that nothing in this
                // body holds after this end, `None => break` past
                // `cur.as_mut()`: it goes on only as the caller's
                // borrow, which the caller lines below say. No
                // "another reference" continues it here.)
                let callers_only = end.lender.as_ref().is_some_and(Lender::is_caller)
                    && end.continuing.is_empty() && end.later_continuing.is_empty() && !end.continuing_iterator;
                // (bkfix 10: the hand-off not where another holder's own
                // mark on this row states it, Book c6_11's `self` beside `s`.)
                // An untracked reborrow can flow around a loop to an
                // initially empty slot. Before its issue there is no
                // definite reference here whose use could stop.
                let before_issue = !self.place.locals.is_disjoint(&end.empty_at_entry)
                    && info.is_some_and(|i| i.source == LoanSource::Untracked && end.issued_on_some_paths
                        && i.issue.zip(end.occurrence.successor).is_some_and(|(at, next)|
                            next.block == at.block && next.statement_index < at.statement_index))
                    && end.continuing.is_empty() && end.later_continuing.is_empty() && !end.continuing_iterator;
                if !before_issue && !callers_only && !end.holders.iter().any(|h| marked_holder(h) && h.last_use == Some(b.row)) {
                    events.push("borrow_end");
                    // (lfO: in plain words, never "A holder stops keeping this
                    // loan live; the loan continues through another holder".)
                    push_end_kind(&mut end_lines,
                        {
                            let subject = if !end.holders.iter().any(|h| self.owns(&h.place)
                                && self.body.possibly_empty.contains(&h.place.id().local) && !h.proven && !h.live && !h.contained_reference) {
                                "A reference here is no longer used".to_owned()
                            } else {
                                format!("{n} is no longer used on this path")
                            };
                            let continuation = goes_on(end).and_then(|g| g.split_once(": ").map(|(_, who)| format!(": {who}"))).unwrap_or_default();
                            let uncertain = end.continuing.iter().chain(&end.later_continuing).any(|p|
                                self.body.flow.references.exposed(&self.body.model, p.id().local, end.occurrence.at));
                            if uncertain || end.continuing.is_empty() && !end.continuing_iterator && end.later_continuing.is_empty() {
                                format!("{subject}, but the borrow checker still tracks the borrow{continuation}")
                            } else {
                                format!("{subject}, but the borrow goes on through another reference{continuation}")
                            }
                        },
                        StmtKind::HandoffContinues);
                }
                // (REL.H1: this column, one of the end's holders, by
                // its last read on this path, where the facts have one.)
                // (txfix6 item 2: also a read on this row, for the
                // caller's loan, whose end here says nothing else of
                // when this column stopped: the end's mark moved to
                // the fork, the read's own row, txfix5.)
                if let Some(last) = end.holders.iter().filter(|h| self.owns(&h.place) && !h.last_use_runtime_only).find_map(|h| h.last_use).filter(|&l| l != b.row || callers_only) {
                    push_end_plain(&mut end_lines, format!("{n} was last used at L{} on this path.", crate::row_space::shown_line(last)));
                }
            }
        }
    }

    /// Stage 4f3: generates lender-side reacquire, reserved-only, repoint-kill,
    /// and why-explanation clauses for a single ending loan.
    fn dot_borrow_end_lender_side(
        &self,
        di: &DotInput<'a>,
        bctx: &mut BorrowEndCtx,
        item: &mut EndItemState<'a>,
        events: &mut Vec<&'static str>,
    ) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let loop_long = &di.loop_long;
        let before_cell = di.before_cell;
        let after_cell = di.after_cell;
        let local = di.local;
        let index = item.index;
        let end = item.end;
        let mut end_lines = &mut item.end_lines;
        let field_through = item.field_through;
        let lender_side = item.lender_side;
        let kind = item.kind;
        let mutable = item.mutable;
        let info = item.info;
        let reason_log = &mut bctx.reason_log;
        let push_end_plain = |v: &mut Vec<(String, LineMeta)>, text: String| v.push((text, LineMeta::default()));
        let push_end_kind = |v: &mut Vec<(String, LineMeta)>, text: String, kind: StmtKind| v.push((text, LineMeta::kind(kind)));
        // (#1717: a two-phase loan borrowck kills where the
        // reference it goes through is given a new one before
        // the call starts, `q.push({ q = &mut b; q.len() })`:
        // not the end of the call's borrow, which hasn't begun,
        // and which still gets the reference reserved before.)
        let repoint_kill = lender_side && end.reason == EndReason::LoanEnds
            && info.is_some_and(|i| i.reserved_repoint == Some(end.occurrence.at));
        if repoint_kill {
            events.push("mutable_reacquire");
            let by = protocol_construct(self.body, end.loan).map(|c| with_code_spans(&c))
                .or_else(|| info.and_then(|i| i.to_call.as_deref()).map(|c| styled_name_html(c.trim_end_matches("()"))));
            let value = info.and_then(|i| i.borrowed_type).map_or(self.rap.points_to_copy(), |t| !t.resource);
            // (What the reservation went through, `*r` for `(**r).push(..)`.)
            let pointer = self.deeper_through([end.loan]).unwrap_or_else(|| name.clone());
            push_end_plain(&mut end_lines, hm::event_dot_reserved_repoint_end(name, &pointer, by.as_deref(), value));
        } else if lender_side && end.reason == EndReason::LoanEnds && end.reserved_only {
            // (fubatch3 item 3: a two-phase loan ending on a path
            // its call never reaches, `v.push(match o { None =>
            // return …, … })`: only its reservation ends; no
            // borrow started, and that call took none.)
            events.push("mutable_reacquire");
            let by = protocol_construct(self.body, end.loan).map(|c| with_code_spans(&c))
                .or_else(|| info.and_then(|i| i.to_call.as_deref()).map(|c| styled_name_html(c.trim_end_matches("()"))));
            let kind_word = info.and_then(hm::loan_kind_word).map_or(String::new(), |k| format!(" {k}"));
            let [first, second] = hm::reservation_ends(&n, by.as_deref(), &kind_word);
            push_end_plain(&mut end_lines, format!("{first} {second}"));
        } else if lender_side && end.reason == EndReason::LoanEnds && !end.reserved_only
            && matches!(&end.lender, Some(Lender::Deref(_)))
            && self.place.locals.iter().any(|local| self.body.scope_end_sites.get(local).is_some_and(|sites| sites.contains(&end.occurrence.at)))
        {
            // (txfix11: C003 / C006 — MIR kills a reborrow through `*r` when `r`
            // goes out of scope while the underlying borrow continues in the
            // holder. Never say the holder stopped using it here.)
            events.push(if mutable { "mutable_reacquire" } else if kind == LoanKind::Shared { "static_reacquire" } else { "borrow_reacquire" });
            let kind_word = if mutable { "mutable" } else { "shared" };
            let continuing: BTreeSet<String> = info.iter().flat_map(|i| &i.made_through).copied()
                .filter(|&m| !self.body.model.ends.iter().any(|e| e.loan == m && e.occurrence.at == end.occurrence.at && e.reason == EndReason::LoanEnds))
                .filter_map(|m| self.table.loan(self.body.function, m))
                .filter(|i| !i.lender.starts_with('*'))
                .map(|i| i.reference_phrase.as_ref().map_or_else(|| styled_name_html(&i.lender), PlacePhrase::to_html))
                .collect();
            let cont = match continuing.iter().cloned().collect::<Vec<_>>().as_slice() {
                [] => "The underlying borrow continues.".to_owned(),
                [one] => format!("The underlying borrow of {one} continues."),
                many => format!("The underlying borrow of {} continues.", many.join(" or ")),
            };
            // (txfix12: what `StorageDead(r)` ends is r and the loan's
            // restriction through it; the reference the reborrow made is
            // in a holder whose region is still live here, `M(r)` stored
            // in m.0 or `&mut *alias` returned, and goes on being used. Never
            // "the reborrow ends".)
            let live_in: Vec<String> = end.holders.iter().filter(|h| h.live && !self.owns(&h.place))
                .map(|h| styled_name_html(&h.place.name)).collect::<BTreeSet<_>>().into_iter().collect();
            push_end_plain(&mut end_lines, if live_in.is_empty() {
                format!("{n} goes out of scope, so the borrow checker no longer tracks the {kind_word} reborrow through {n}; the reference it made outlives {n}. {cont}")
            } else {
                format!("{n} goes out of scope, so the borrow checker no longer tracks the {kind_word} reborrow through {n}; the reference it made lives on in {}. {cont}", live_in.join(" or "))
            });
        } else if lender_side && end.reason == EndReason::LoanEnds {
            // (agg3, OR-PAT-UNREACHABLE-LEND: a loan made only on a
            // path that never runs but that the borrow checker
            // checks, `(ref x, _) | (_, ref x)`'s second
            // alternative, has no lend mark on this column: what
            // its end gives back is said first.)
            // (A mutable one's restriction is already said on the
            // column's stroke: "treats t.1 as exclusively borrowed
            // here, even though the alternative … never runs".)
            if let Some(i) = info.filter(|i| !i.runs && i.source == LoanSource::Borrow && !mutable)
                .filter(|_| !self.place.boundaries.iter().any(|o| o.effects.contains(&Fx::Borrow) && o.loans.contains(&end.loan)))
            {
                // (Not where the same holder's lend of this column is
                // drawn: a binding the or-pattern's alternatives both
                // make, `ref a` in each, has a loan per alternative.)
                let holder = i.direct_holder.clone().or_else(|| i.holders.first().cloned());
                let drawn = |h: &PlaceId| self.place.boundaries.iter().filter(|o| o.effects.contains(&Fx::Borrow)).flat_map(|o| &o.loans)
                    .filter_map(|&l| self.table.loan(self.body.function, l))
                    .any(|other| other.runs && (other.direct_holder.as_ref() == Some(h) || other.holders.contains(h)));
                if let Some(holder) = holder.filter(|h| !drawn(h)).and_then(|p| i.place_wording(&p)) {
                    let how = if mutable { "mutably" } else { "immutably" };
                    push_end_plain(&mut end_lines, format!("{} borrows {n} {how} only on a path that never runs; the borrow checker still checks that path, so it treats {n} as borrowed by {} until here",
                        styled_name_html(&holder), styled_name_html(&holder)));
                }
            }
            events.push(if mutable { "mutable_reacquire" } else if kind == LoanKind::Shared { "static_reacquire" } else { "borrow_reacquire" });
            // (lfT: a loan of a field reached through this
            // reference, `self.n` of `self`, is that field's:
            // never "the borrow of self".)
            let lent = if field_through { match &end.lender { Some(Lender::Column(l @ Endpoint::Place(_))) => styled_name_html(self.body.model.endpoint_wording(l)), _ => n.clone() } } else { n.clone() };
            let still_lent = end.remaining.as_ref().is_some_and(|loans| !loans.is_empty());
            let unrestricted = end.remaining.as_ref().is_some_and(Vec::is_empty);
            let end_borrower = || -> Option<PlacePhrase> {
                match &end.endpoint {
                    EndEndpoint::Holder(p) if self.body.model.loop_iterators.contains(&p.local) => Some(PlacePhrase::plain(hm::LOOP_ITERATOR_HOLDER)),
                    EndEndpoint::LenderOnly if end.holders.iter().any(|h| self.body.model.loop_iterators.contains(&h.place.local)) => Some(PlacePhrase::plain(hm::LOOP_ITERATOR_HOLDER)),
                    EndEndpoint::Holder(p) => shown(&p.name).map(|s| p.phrase.clone().unwrap_or_else(|| PlacePhrase::code(s))),
                    EndEndpoint::LenderOnly => info.and_then(|info| info.to_call.clone()).map(|c|
                        protocol_construct(self.body, end.loan).map_or_else(|| {
                            let c = c.trim_end_matches("()");
                            c.strip_prefix("closure ").map_or_else(|| PlacePhrase::code(c), PlacePhrase::closure_passed_to)
                        }, |construct| PlacePhrase::from_backticks(&construct))),
                }
            };
            if still_lent {
                // (txfix28 C039: one made on some paths only, the guard's
                // loan on the arm a false guard falls through to: it may be.)
                let live = if end.remaining_maybe { "may still be live" } else { "is still live" };
                // (r57k3 A3: where every loan still live is of what this
                // reference points to, `*r` reserved by `r.push(..)`, it is
                // that data's, never the reference variable's own.)
                let behind = end.remaining.iter().flatten().all(|l| self.table.loan(self.body.function, l.loan)
                    .is_some_and(|i| i.lender.strip_prefix('*') == Some(name.as_str())));
                let reserved_field = end.remaining.as_deref().and_then(|loans| match loans {
                    [l] if l.kind == LentKind::Reserved => self.table.loan(self.body.function, l.loan)
                        .filter(|i| i.lender_place.as_ref().is_some_and(|p| self.place.locals.contains(&p.local)
                            && p.projection.iter().any(|f| matches!(f, crate::facts::schema::EndProjection::Field(_)))))
                        .map(|i| styled_name_html(&i.lender)),
                    _ => None,
                });
                let of = reserved_field.clone().unwrap_or_else(|| if behind { crate::facts::place_wording::data_behind(&n) } else { n.clone() });
                push_end_kind(&mut end_lines, format!("This borrow ends, but another loan of {of} {live}."), StmtKind::AnotherLoanStillLive { place: name.clone() });
                // (D22: a loan the `for` loop's iterator holds is
                // the iterator's, not `into_iter`'s.)
                // (CR12: a call isn't "in use": a loan it
                // was given is still its own, or only reserved
                // for it until it starts, `v.push(v.len())`.)
                let is_call = |l: &&crate::facts::schema::Lent| l.iterator.is_none() && l.holder.ends_with("()");
                let calls: BTreeSet<(String, bool, Option<String>, Option<String>)> = end.remaining.iter().flatten().filter(is_call)
                    .filter_map(|l| shown(&l.holder).map(|c| (c, l.kind == LentKind::Reserved,
                        self.table.loan(self.body.function, l.loan).map(|i| i.lender.clone()),
                        protocol_construct(self.body, l.loan)))).collect();
                // (lv1 item 2: not a holder that never reads the loan, `x2`
                // in `if let Some(x2) = &o2 {}`: the loan ends where x2 gets it.)
                let holders: BTreeMap<String, PlacePhrase> = end.remaining.iter().flatten().filter(|l| !is_call(l))
                    .filter(|l| !l.holder_place.as_ref().is_some_and(|h| holder_never_uses(self.body, l.loan, h))).filter_map(|l| {
                    let ph = if l.iterator.is_some() && l.holder.ends_with("()") {
                        PlacePhrase::plain(hm::LOOP_ITERATOR_HOLDER)
                    } else if let Some(ph) = self.body.model.payload_holders.get(&l.holder) {
                        ph.clone()
                    } else {
                        let h = shown(&l.holder)?;
                        l.holder_place.as_ref()
                            .and_then(|p| self.table.loan(self.body.function, l.loan).and_then(|i| i.place_phrase(p)).or_else(|| self.body.model.place_phrase(p)))
                            .filter(|ph| ph.to_plain() == h).cloned().unwrap_or_else(|| PlacePhrase::code(h))
                    };
                    Some((ph.to_plain(), ph))
                }).collect();
                if !holders.is_empty() {
                    let holders = holders.values().map(PlacePhrase::to_html).collect::<Vec<_>>().join(" or ");
                    // A remaining two-phase loan can cover only one
                    // field. Its reservation precedes the result binding.
                    let part = end.remaining.as_deref().and_then(|loans| match loans {
                        [l] => self.table.loan(self.body.function, l.loan)
                            .filter(|i| i.two_phase && !i.via_call.is_empty()
                                && i.part_of.iter().any(|p| self.column_key().places.contains(p)))
                            .map(|i| styled_name_html(&i.lender)),
                        _ => None,
                    });
                    let place = part.as_ref().unwrap_or(n);
                    push_end_plain(&mut end_lines, format!("The borrow checker keeps {place} borrowed while {holders} is in use."));
                }
                // (Through a reference, the loan is of what it
                // points to: `*r` for `r.push(r.len())`, the
                // remaining loan's own place.)
                for (call, reserved, lender, construct) in calls {
                    let what = reserved_field.clone().unwrap_or_else(|| lender.filter(|l| self.rap.is_ref() && l.starts_with('*') && !l.contains(['(', '[', ' ']))
                        .map_or_else(|| n.clone(), |l| styled_name_html(&l)));
                    // (D52: a desugared call by its construct, "the
                    // indexing slots[0]", never `index`.)
                    let by = construct.map_or_else(|| styled_name_html(&call), |c| with_code_spans(&c));
                    push_end_plain(&mut end_lines, if reserved { format!("{what} stays reserved for a mutable borrow by {by}.") }
                        else { format!("{what} stays borrowed by {by}.") });
                }
            } else if !unrestricted && !(self.rap.is_ref() && !self.rap.is_mutref() && end.borrowed.as_ref().is_some_and(|p|
                self.place.locals.contains(&p.local)
                    && p.projection.first() == Some(&crate::facts::schema::EndProjection::Deref))) {
                // (Not a loan of the data behind a shared
                // reference, which never restricts the reference
                // itself: that says what it borrowed, below.)
                push_end_plain(&mut end_lines, format!("This loan no longer restricts access to {n}."));
            } else if kind == LoanKind::Unique {
                // (Maintainer decision 12-13: a capture through a `&mut`
                // binding, MIR `&mut (*r)`, is a mutable reborrow of `*r`.)
                push_end_plain(&mut end_lines, match info.map(|i| i.lender.as_str()).filter(|l| l.starts_with('*')) {
                    Some(referent) => format!("The mutable reborrow of {} ends; that loan no longer restricts access.", styled_name_html(referent)),
                    None => format!("The unique borrow of {lent} ends; that loan no longer restricts access."),
                });
            } else if !matches!(kind, LoanKind::Shared | LoanKind::Mutable) {
                push_end_plain(&mut end_lines, format!("A borrow of {n} ends here"));
            } else if self.rap.is_ref() {
                // What the loan borrowed of this reference column:
                // the data behind it, or the reference slot itself.
                let (target, value_type) = info.map_or((BorrowTarget::Unknown, None), |info|
                    (info.target_for(self.column_key().places), info.borrowed_type));
                let target = if matches!(&end.lender, Some(Lender::Deref(_))) { BorrowTarget::Referent } else { target };
                let borrower = end_borrower();
                let value = value_type.map_or(self.rap.points_to_copy(), |t| !t.resource);
                // (A loan the `for` loop's iterator held until the loop
                // ended: the iterator gives it back.)
                let iterated = loop_long.contains(&end.loan)
                    && before_cell.is_some_and(|c| c.lent.iter().any(|l| l.loan == end.loan && l.iterator.is_some()));
                let part = info.map(|info| info.reference_label.clone().unwrap_or_else(|| info.lender.clone()))
                    .filter(|l| l.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.')));
                match (target, self.deeper_through([end.loan]), borrower.as_ref()) {
                    (BorrowTarget::Referent, ..) if iterated => push_end_plain(&mut end_lines, hm::event_dot_loop_iterator_reacquire_through_ref(name, value)),
                    _ if iterated && part.is_some() => push_end_plain(&mut end_lines, hm::event_dot_loop_iterator_reacquire_field_through_ref(part.as_ref().expect("checked"))),
                    // (lfT, REL.F3: a call's own loan of a field reached
                    // through this reference ends while the reference is
                    // still lent, to a closure that captured it: whose
                    // borrow ends, not that the field is free.)
                    // (D52: a desugared protocol's own sentence, "the end of the
                    // borrow the compound assignment … took", says it.)
                    _ if part.is_some() && matches!(end.endpoint, EndEndpoint::LenderOnly) && borrower.is_some()
                        && after_cell.is_some_and(|c| !c.lent.is_empty()) => {
                        if protocol_construct(self.body, end.loan).is_none() {
                            push_end_plain(&mut end_lines, format!("The {} borrow of {} that {} took ends", if mutable { "mutable" } else { "shared" },
                                styled_name_html(part.as_ref().expect("checked")), hm::borrower_html(borrower.as_ref().expect("checked"))));
                        }
                    }
                    // (clfix1: through a shared reference the place stays
                    // immutably borrowed by the reference's own loan: only
                    // the operation's reborrow ends.)
                    // (txfix8 item 2: "stays borrowed through r" only while
                    // r's own reference is in use after this mark, rustc's
                    // liveness on this path: at r's last use its loan ends
                    // too, `assert_eq!(shared.left, read)` as shared's last
                    // use. That end is said by r's own sentences.)
                    _ if part.is_some() && !mutable && self.rap.is_ref() && !self.rap.is_mutref() => {
                        let p = styled_name_html(part.as_ref().expect("checked"));
                        let stays = after_cell.is_some_and(|c| c.reference_live() == Some(true))
                            .then(|| format!("; {p} stays borrowed through {}", styled_name_html(&name))).unwrap_or_default();
                        push_end_plain(&mut end_lines, match borrower.as_ref() {
                            Some(b) => format!("The shared borrow of {p} that {} took ends{stays}", hm::borrower_html(b)),
                            None => format!("This shared reborrow of {p} ends{stays}"),
                        });
                    }
                    _ if part.is_some() => {
                        let p = part.as_ref().expect("checked");
                        push_end_kind(&mut end_lines,
                            format!("{} is no longer {} borrowed", styled_name_html(p), if mutable { "mutably" } else { "immutably" }),
                            StmtKind::NoLongerBorrowed { place: crate::expr_visitor_utils::display_text(p), mutable, call: end.call_return.clone() });
                    }
                    (BorrowTarget::Referent, Some(deep), Some(borrower)) => push_end_plain(&mut end_lines, hm::event_dot_reacquire_deep(&deep, borrower, value)),
                    // (lfM, Book c10_01/c4_07/c4_09: a reborrow through n
                    // that a temporary operation held, the comparison
                    // `item > largest`'s or the `for` loop's iterator's:
                    // named as that operation's, never as "no longer
                    // borrowed through n", which reads as n's own loan
                    // ending while n keeps it. The exhaustion's own
                    // sentence, D61, names the loop.)
                    (BorrowTarget::Referent, ..) if borrower.is_none() && end.why.iter().any(|w| matches!(w, EndWhy::Exhausted(_))) => {}
                    (BorrowTarget::Referent, ..) if borrower.is_none() && !mutable && end.why.iter().any(|w| matches!(w, EndWhy::CallReturns(_, Some(_)))) => {
                        let op = end.why.iter().find_map(|w| match w { EndWhy::CallReturns(_, Some(op)) => Some(op.clone()), _ => None }).unwrap_or_default();
                        push_end_plain(&mut end_lines, format!("The borrow {} took through {n} ends", with_code_spans(&op)));
                    }
                    // (txp2: a loan of what lies deeper behind this
                    // reference, `***c` for `println!("{}", ***c)`, with no
                    // borrower named: as its lend says it, "the value **c
                    // points to", never the value c itself points to.)
                    (BorrowTarget::Referent, Some(deep), None) if !(mutable && !self.rap.is_mutref()) && b.lender_ends.contains(&index) => push_end_plain(&mut end_lines,
                        format!("The {} {} points to is no longer borrowed through {n}", if value { "value" } else { "resource" }, styled_name_html(&deep))),
                    // (txfix13 item 3: this reference was given another
                    // reference while the loan of what it pointed to was
                    // live, `p = q; q = t;` (borrowck's assignment to the
                    // loan's base local): "the resource q points to" would
                    // name its new referent. The loan's referent is what
                    // q held when the loan was made, borrowck's
                    // `made_through` loans: named when they lend one place
                    // and q's own value was that loan's reference (not one
                    // a call made from it, `for s in &v`: an element of v).)
                    // (txfix18 C081: a loan of the data behind this
                    // reference that borrowck kills because the reference
                    // is assigned, `r = r;` (`r = &mut *r`): whoever took
                    // it still points where it did, and what it pointed to
                    // stays borrowed by the earlier loan. The end's reason,
                    // "Assigning r ends this borrow of *r", says it; "no
                    // longer borrows" would be false.)
                    (BorrowTarget::Referent, ..) if end.why.iter().any(|w| matches!(w, EndWhy::Overwritten(_))) => {}
                    (BorrowTarget::Referent, ..) if !(mutable && !self.rap.is_mutref()) && info.is_some_and(|i| i.lender_reassigned_while_live) => {
                        let i = info.expect("checked");
                        let at = *self.source_to_panel.get(&i.line).unwrap_or(&i.line);
                        let direct = |m: &crate::facts::schema::LoanInfo| i.lender_local.is_some_and(|l| m.direct_holders.contains(&PlaceId::local(l)));
                        let referents: BTreeSet<String> = i.made_through.iter().filter_map(|&m| self.table.loan(self.body.function, m))
                            .map(|m| (m.source == LoanSource::Borrow && direct(m)).then(|| m.projected.as_ref().map(hm::projected_place_html)
                                .unwrap_or_else(|| styled_name_html(&m.lender)))).collect::<Option<_>>().unwrap_or_default();
                        // (A loan made on a later row, a loop's earlier
                        // pass, `r = i` at L29 ending at L26: no row named.)
                        let when = if i.line <= b.row { format!("at L{at}") } else { "when the borrow was made".to_owned() };
                        let what = match (referents.len(), i.made_through.is_empty()) {
                            (1, false) => format!("{}, which {n} pointed to {when}", referents.first().expect("one")),
                            _ => format!("the {} {n} pointed to {when}", if value { "value" } else { "resource" }),
                        };
                        push_end_plain(&mut end_lines, match borrower.as_ref() {
                            Some(b) => format!("{} no longer borrows {what}", hm::sentence_start(&hm::borrower_html(b))),
                            None => format!("The borrow made through {n} {when} ends"),
                        });
                    }
                    // (txfix29 C028: a loan of the data behind a reference
                    // field of this column, `self.0.push('!')` borrowing
                    // `*self.0`: as its lend says, "the data behind self.0",
                    // never what the column itself points to.)
                    // (txfix29 C092: and of an element's, `num(pair[0])`
                    // borrowing `*pair[_]`: "the data behind an element of
                    // pair", as its lend says.)
                    (BorrowTarget::Referent, _, Some(bw)) if !(mutable && !self.rap.is_mutref()) && info.is_some_and(|i| i.lender.strip_prefix('*')
                        .and_then(|l| l.strip_prefix(name.as_str())).is_some_and(|rest| rest.starts_with('.') || rest.starts_with('['))) => {
                        let part = info.expect("checked").lender.trim_start_matches('*').to_owned();
                        let behind = if part[name.len()..].starts_with('[') { format!("an element of {n}") } else { styled_name_html(&part) };
                        push_end_plain(&mut end_lines, format!("{} no longer borrows the data behind {behind}", hm::sentence_start(&hm::borrower_html(bw))));
                    }
                    // (intR46: txfix11's "previously pointed to" arm, for
                    // the same C033 case as the arm above, is removed: the
                    // arm above states it from borrowck's made_through loan.)
                    // An assignment at a join can change the reference
                    // slot without changing a reborrow made in one arm.
                    // Give the end at the original lender the same scope.
                    (BorrowTarget::Referent, _, Some(bw)) if end.issued_on_some_paths
                        && end.holders.iter().any(|h| h.carried_on_some_paths
                            && self.body.flow.defs(h.place.id().local).nth(1).is_some()) => {
                        let h = hm::borrower_html(bw);
                        push_end_plain(&mut end_lines, format!("If {h} borrowed through {n}, that loan ends here"));
                    }
                    (BorrowTarget::Referent, ..) => push_end_plain(&mut end_lines, hm::event_dot_reacquire_through_ref(name, borrower.as_ref().map(hm::Borrower::Phrase), mutable, self.rap.is_mutref(),
                        // A droppable field does not prove a droppable
                        // payload for the entire referent.
                        value || self.rap.points_to_copy())),
                    (BorrowTarget::BindingSlot, ..) if mutable => push_end_kind(&mut end_lines, hm::event_dot_mut_reacquire_ref_var(name), StmtKind::NoLongerBorrowed { place: name.clone(), mutable: true, call: end.call_return.clone() }),
                    (BorrowTarget::BindingSlot, ..) => push_end_kind(&mut end_lines, hm::event_dot_static_reacquire_ref_var(name), StmtKind::NoLongerBorrowed { place: name.clone(), mutable: false, call: end.call_return.clone() }),
                    // (#2026: a loan of a part of the data this
                    // reference pointed to, `next` = `&(*cur as
                    // Cons).1` taken on some pass and kept through
                    // `cur = next`: MIR borrows no part of cur
                    // itself, and the place it names is behind an
                    // earlier value of cur. Nothing here is "a
                    // borrow of cur"; cur's own release is said by
                    // its holder sentences.)
                    (BorrowTarget::Projected, ..) if local.is_some() && info.and_then(|i| i.part_behind_reference) == local => {}
                    _ => push_end_plain(&mut end_lines, format!("A borrow of {n} ends here")),
                }
            } else if let Some(held) = self.reference_held_inside([end.loan]) {
                // (K1: the loan was of what a reference this
                // column holds points to, not of its value.)
                let what = if info.and_then(|i| i.borrowed_type).is_none_or(|t| !t.resource) { "value" } else { "resource" };
                let borrower = end_borrower();
                push_end_plain(&mut end_lines, match borrower {
                    Some(b) => format!("{} no longer borrows the {what} {held} points to", hm::sentence_start(&hm::borrower_html(&b))),
                    None => format!("The {what} {held} points to is no longer borrowed through {n}"),
                });
            } else if let Some(field_ref) = info
                .filter(|i| i.lender.starts_with('*'))
                .and_then(|i| i.through.as_deref())
                .filter(|t| t.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with('.')))
                .filter(|t| end_borrower().as_ref().is_none_or(|b| b.to_plain() != *t))
            {
                // (txfix11: C003 t.0 / C004 hold.0 — reborrow through a field
                // reference of a tuple/struct column borrows what that field
                // points to, not the column's own value.)
                let what = if info.and_then(|i| i.borrowed_type).is_none_or(|t| !t.resource) { "value" } else { "resource" };
                let field_html = styled_name_html(field_ref);
                let borrower = end_borrower();
                push_end_plain(&mut end_lines, match borrower {
                    Some(b) => format!("{} no longer borrows the {what} {field_html} points to", hm::sentence_start(&hm::borrower_html(&b))),
                    None => format!("The {what} {field_html} points to is no longer borrowed through {field_html}"),
                });
            } else if let Some(part) = self.lent_part_of_column(end).filter(|_| b.lender_ends.contains(&index)) {
                // (txp2: a call's own borrow of a part of this column, `b.age`
                // of a Box `b`, as its lend named it: "b.age is immutably
                // borrowed by println! (part of b's value)".)
                push_end_kind(&mut end_lines,
                    format!("{} is no longer {} borrowed", styled_name_html(&part), if mutable { "mutably" } else { "immutably" }),
                    StmtKind::NoLongerBorrowed { place: crate::expr_visitor_utils::display_text(&part), mutable, call: end.call_return.clone() });
            } else if end.issued_on_some_paths && end.occurrence.successor.is_some_and(|next|
                info.and_then(|i| i.issue).is_some_and(|issue| next.block == issue.block && next.statement_index < issue.statement_index)) {
                // On entry to a loop arm this can be the first visit.
                let kind = if mutable { "mutable" } else { "shared" };
                let cond = if end.released_after_issue { "is still live" } else { "was made" };
                push_end_plain(&mut end_lines, format!("This {kind} borrow of {n} ends here on the paths where it {cond}, so that loan no longer restricts access."));
            } else {
                push_end_kind(&mut end_lines,
                    if mutable { hm::event_dot_mut_reacquire(name, self.rap.holds_value()) }
                    // A failed let-chain already names the condition and
                    // the operand. Keep the qualified endpoint short.
                    else if self.rap.conditional_payload() && end.qualify_path
                        && self.annotations(b.row, AnnKind::Note).iter().any(|a| a.ingredients.iter().any(|i|
                            matches!(i, Ingredient::Note(BodyNote::ChainFailUse { loans, .. }) if loans.contains(&end.loan)))) {
                        format!("{n} is no longer immutably borrowed")
                    } else { hm::event_dot_static_reacquire(name, self.rap.holds_value()) },
                    StmtKind::NoLongerBorrowed { place: name.clone(), mutable, call: end.call_return.clone() });
                // (txfix6 item 4: on the path that leaves a loop the
                // end is drawn where that path arrives, a row where
                // no code of the loop acts on the lender. As the
                // conditional note an exit end at the loop's head
                // was (geo7e moved it), the mark says what ending
                // the borrow does not do.)
                if end.path.as_ref().is_some_and(|p| p.kind == crate::facts::draw_model::PathKind::LoopExit) {
                    push_end_plain(&mut end_lines, "Ending the borrow does not move the borrowed data.".to_owned());
                }
            }
            // (REL.R2: whose borrow ended, where nothing else on the
            // mark names it: a closure's capture passed to a call,
            // `closure apply`, is that closure's, as its lend says.)
            // (txfix14: a loan of what a reference column points to, a
            // closure's capture of `*s`, RFC 2229: the closure borrows the
            // referent, never s; said once, by the line above where it
            // names the closure.)
            if let Some(call) = info.and_then(|i| i.to_call.as_deref()).and_then(|c| c.strip_prefix("closure "))
                .filter(|_| matches!(end.endpoint, EndEndpoint::LenderOnly)) {
                let behind = self.rap.is_ref() && info.is_some_and(|i| i.lender.starts_with('*'));
                let what = if info.and_then(|i| i.borrowed_type).is_none_or(|t| !t.resource) { "value" } else { "resource" };
                let lent = if behind { format!("the {what} {n} points to") } else { lent.clone() };
                let line = format!("The closure passed to {} no longer borrows {lent}.", styled_name_html(call));
                if !end_lines.iter().any(|(l, _)| l.contains(line.trim_end_matches('.'))) {
                    push_end_plain(&mut end_lines, line);
                }
            }
            // REL.C3: why it ends here, one clause per reason
            // (D2's region on the end line itself; D12 when no
            // holder acts here: whose borrow it was).
            for why in &end.why {
                if matches!(why, EndWhy::Named(..)) && !matches!(end.endpoint, EndEndpoint::LenderOnly) { continue; }
                // (intR46: hfix1's scope kill restates txfix12's sentence
                // where this end's lines already give it.)
                if matches!(why, EndWhy::Killed(_, _, true))
                    && end_lines.iter().any(|(l, _)| l.contains("so the borrow checker no longer tracks")) { continue; }
                let Some((text, wk)) = end_why_stmt(self.body, self.table, why, end, &self.body.model.sites.places[self.place.place_ix.0 as usize].typed, b.row) else { continue };
                let lu_holder = match why {
                    EndWhy::LastUse(h, line) | EndWhy::Named(h, line) if *line == b.row && matches!(why, EndWhy::LastUse(..)) => Some(h.name.clone()),
                    _ => None,
                };
                if !matches!(why, EndWhy::Region(_)) {
                    reason_log.push(ReasonEntry { loan: end.loan, why: why.clone(), index, text: text.clone(), kind: wk.clone(), lu_holder, why_holder: end_why_holder(why) });
                }
                match why {
                    EndWhy::Region(_) => match end_lines.last_mut() {
                        Some((line, lmeta)) => {
                            if !line.ends_with('.') { line.push('.'); }
                            line.push(' ');
                            line.push_str(&text);
                            if let Some(h) = end.region_holder.as_ref().filter(|h| end.raw_slots.contains(&h.local)) {
                                if let Some(reason) = end.why.iter().find(|w| matches!(w, EndWhy::LastUse(p, _) if p.id() == *h)) {
                                    lmeta.absorb_claims(&self.borrow_reason_meta(b, end, reason, StmtKind::Plain));
                                }
                            }
                            lmeta.kind = StmtKind::Plain;
                        }
                        None => end_lines.push((text, self.borrow_reason_meta(b, end, why, wk))),
                    },
                    _ => end_lines.push((text, self.borrow_reason_meta(b, end, why, wk))),
                }
            }
            // (REL.R2, mf7: where no reason names whose borrow it
            // was, its holder: the end's, else the loan's one
            // direct holder, never a guessed one, G5.)
            // (Its holder acts here with no reason the facts give:
            // the loan's end is borrowck's, the holder's last use
            // of it on this path.)
            // (Not a loan a `match` or `if let` scrutinee makes: on
            // a path whose pattern doesn't bind the arm's binding,
            // the construct keeps it, tr3.)
            // (W1.6: a loan a macro's expansion makes and a binding
            // keeps, `let vr = vec![&s];`, is that binding's.)
            // (txfix13 item 2: not where the reborrow through this
            // reference is killed because the reference goes out of
            // scope while its holder is still in use, `Some(r2)` stored
            // in y: y goes on using it.)
            if end.why.iter().all(|w| matches!(w, EndWhy::CallReturns(..))) && end.reason == EndReason::LoanEnds
                && !self.body.scrutinee_loans.contains_key(&end.loan)
                && !self.reborrow_killed_with_reference(end)
                && info.is_some_and(|i| i.to_call.is_none() && (i.in_macro.is_none() || matches!(end.endpoint, EndEndpoint::Holder(_)))) {
                // (A holder acting here: its use of the loan ends here.
                // Else, mf7's judging (#3): the loan's identity only,
                // never its cause, which another holder's lifetime
                // may be.)
                let acting = matches!(end.endpoint, EndEndpoint::Holder(_));
                let holder = match &end.endpoint {
                    EndEndpoint::Holder(p) => Some(p.name.clone()),
                    // (A binding as written: a field name the facts give
                    // an enum's payload, `y.0`, isn't one, G1.)
                    EndEndpoint::LenderOnly => (!self.body.unbound_loan_ends.contains(&(end.loan, end.occurrence))).then(||
                        info.and_then(|i| i.direct_holders.first().filter(|one| i.direct_holders.len() == 1 && one.projection.is_empty())
                            .and_then(|one| i.place_wording(one)).map(str::to_owned))).flatten(),
                };
                if let Some(h) = holder.filter(|h| h != name && shown(h).is_some()) {
                    push_end_plain(&mut end_lines, if acting { format!("The borrow ended here; {} doesn't use it again on this path.", its_holder(&h)) }
                        else { format!("This is the end of the borrow {} took.", styled_name_html(&h)) });
                    if let (Some(reg),EndEndpoint::Holder(p),Some((_,meta))) = (&self.body.claims,&end.endpoint,end_lines.last_mut()) {
                        meta.tokens.push(reg.loan(&self.body.model,b,Some(end),end.loan,BorrowClaim::Stops,p.id().local,&p.name));
                    }
                }
            }
            // (tr2: whose borrow ended, where no clause names a
            // holder: the holder acting here, else the end's
            // holders the facts prove held it.)
            {
                let mut held = end_holder_names(self.body, self.table, end);
                held.retain(|h| h != name);
                let mut shown_held: Vec<String> = held.iter().filter_map(|h| shown(h)).collect();
                shown_held.dedup();
                let named = |(l, _): &(String, LineMeta)| shown_held.iter().any(|h| l.contains(&styled_name_html(h)))
                    || l.contains("returns") || l.contains("has been evaluated") || l.contains("took") || l.contains("iterator");
                if !shown_held.is_empty() && !end_lines.iter().any(named)
                    && !self.body.unbound_loan_ends.contains(&(end.loan, end.occurrence)) {
                    let who = shown_held.iter().map(|h| styled_name_html(h)).collect::<Vec<_>>().join(" or ");
                    // (r57k2 B1: a holder whose value here carries the loan
                    // on some paths only, by MIR value flow (`if c {
                    // o3.inner = mk(&t3); }`): it held it on those paths.)
                    let partly = end.issued_on_some_paths && info.is_some_and(|i| i.source == LoanSource::Untracked) || held.iter().any(|h| end.holders.iter().any(|x| x.place.name == *h && x.carried_on_some_paths));
                    let uncertain = end.holders.iter().any(|h| {
                        let p = h.place.id();
                        !info.and_then(|i| i.issue).is_some_and(|issue|
                            self.body.flow.references.proves_read(&p, issue, h.last_at))
                    });
                    push_end_plain(&mut end_lines, if uncertain {
                        format!("The borrow checker includes this loan among the possible sources of {who}.")
                    } else if partly { format!("Rust tracks this loan through {who} on some paths.") }
                        else { format!("{who} held this borrow.") });
                    if let (Some(reg), [h], Some((_, meta))) = (&self.body.claims, end.holders.as_slice(), end_lines.last_mut()) {
                        meta.tokens.push(reg.loan(&self.body.model, b, Some(end), end.loan, BorrowClaim::Held, h.place.id().local, &h.place.name));
                    }
                } else if shown_held.is_empty() && !end_lines.iter().any(named) && loop_long.contains(&end.loan)
                    && before_cell.is_some_and(|c| c.lent.iter().any(|l| l.loan == end.loan && l.iterator.is_some())) {
                    // (A loan the `for` loop's iterator kept until the
                    // loop ended, as the lend said: the iterator's,
                    // cx-rv3-intR4. Its last holder through a reference,
                    // `y` of `zip(v.iter())`, is no column of its own here.)
                    push_end_plain(&mut end_lines, format!("{} held this borrow.", upper_first(hm::LOOP_ITERATOR_HOLDER)));
                }
            }
            // (A loan given to a call whose result no binding holds
            // on this path, the `else` of `if let Some(x) = v.get(0)`:
            // the call's borrow is the one that ends, REL.R2.)
            // (W1.6: also where another call returning is the end's
            // reason, `match b.as_str() { "x" => .. }`'s comparison:
            // the borrow is the one the loan's own call took.)
            if end.why.iter().all(|w| matches!(w, EndWhy::CallReturns(c, _) if info.and_then(|i| i.to_call.as_deref()).is_some_and(|t| t.trim_end_matches("()") != c.trim_end_matches("()"))))
                && end.reason == EndReason::LoanEnds && end.holders.is_empty()
                && matches!(end.endpoint, EndEndpoint::LenderOnly)
                && !end_lines.iter().any(|(l, _)| l.starts_with("This is the end of the borrow")) {
                // (A scrutinee's loan no binding holds here is the
                // construct's, tr3: no binding was bound on this path.)
                let bound = !self.body.scrutinee_loans.contains_key(&end.loan)
                    && info.is_some_and(|i| i.holders.iter().any(|h| bound_place_on_path(self.body, h, &end.leg)));
                let protocol = protocol_construct(self.body, end.loan);
                // (r57k3 B2: nor one a call in the macro's arguments took,
                // `p.x()` in `println!(.., p.x(), p.y)`, whose end the
                // macro's own end shares, as before `in_macro` left it out.)
                if let Some(call) = info.filter(|i| (i.in_macro.is_none() && !i.in_macro_arg || protocol.as_deref().is_some_and(|p| p.starts_with("the indexing"))) && !bound)
                    .and_then(|i| i.to_call.as_ref().map(|c| c.trim_end_matches("()").to_owned()).or_else(|| loan_call(self.body, end.loan)))
                    // (A closure passed to a call is said above: "The closure passed to apply no longer borrows k".)
                    .filter(|c| !c.starts_with("closure ")) {
                    // (D52: a desugared protocol's call by its construct,
                    // "the indexing `v[0]`", never the method.)
                    let took = match protocol {
                        Some(construct) => with_code_spans(&construct),
                        None => styled_name_html(&call),
                    };
                    let text = if end.pending_argument {
                        format!("The temporary borrow used to prepare the argument ends here. The reborrow is passed to {took}.")
                    } else {
                        format!("This is the end of the borrow {took} took.")
                    };
                    push_end_plain(&mut end_lines, text);
                }
            }
            // (The loan ends on this path but is lent again where
            // the path joins one that still carries it: it stops
            // restricting this place only until that join. The
            // join's own mark says why, else this one does.)
            // (Each join as this column draws it: its join mark's
            // row, else the join's own.)
            let hosts = |r: &crate::facts::draw_model::Rejoin| r.branch.as_ref().and_then(|key| self.place.boundaries.iter()
                .find(|j| j.structure == "join" && j.branch.as_ref() == Some(key)).map(|j| j.row));
            // (G6: this mark tells only that the freedom ends at
            // the join; the join's own mark, else its line, shows
            // the restriction there. A join on this very row has
            // no later mark: said here.)
            if !end.rejoins.is_empty() {
                // (Whose borrow: the end's written holder, else the
                // holders the facts prove held it.)
                let mut whose: Vec<String> = match &end.endpoint {
                    EndEndpoint::Holder(p) => shown(&p.name).into_iter().collect(),
                    EndEndpoint::LenderOnly => Vec::new(),
                };
                if whose.is_empty() {
                    whose = end.holders.iter().filter(|h| h.live || h.proven).filter_map(|h| shown(&h.place.name))
                        .collect::<BTreeSet<_>>().into_iter().collect();
                }
                let order = &self.body.model.exec_order;
                let zero_visits = info.and_then(|i| i.issue).is_some_and(|issue|
                    order.loops.iter().any(|lp| order.before_loop(lp.head, issue)
                        && lp.entry_bypass == Some(end.occurrence.at)
                        && end.occurrence.successor.is_some_and(|to| order.in_loop(lp.head, to) && !order.dominates(to, end.occurrence.at))
                        && end.why.iter().any(|w| matches!(w, EndWhy::Dead(h) if !h.projection.is_empty()))));
                push_end_plain(&mut end_lines, match whose.as_slice() {
                    _ if zero_visits => format!("At loop exit the borrow checker still allows for zero iterations, when {n} would still be borrowed."),
                    [one] => format!("{}'s borrow stops restricting {n} only until the paths join.", styled_name_html(one)),
                    _ => format!("This borrow stops restricting {n} only until the paths join."),
                });
            }
            if end.rejoins.iter().any(|r| hosts(r).unwrap_or(r.row) == b.row) {
                // (txfix23 C026: "here" only where this column draws a join
                // on this row: a rejoin that isn't a written branch's has no
                // join mark of its own, and its `row` is its MIR point's
                // span's, the `if let` row for the entry of its `else`.)
                let here = end.rejoins.iter().any(|r| hosts(r) == Some(b.row))
                    || self.place.boundaries.iter().any(|j| j.structure == "join" && j.row == b.row);
                if let Some(text) = rejoin_restriction(end, name, here) { push_end_plain(&mut end_lines, text); }
            }
        }
    }

    /// Stage 4f4: appends caller-borrow notes, remaining why/bypassed notes,
    /// qualifies and commits `item.end_lines` into `ds.lines`/`ds.metas`.
    fn dot_borrow_end_caller_and_finalize(
        &self,
        di: &DotInput<'a>,
        bctx: &mut BorrowEndCtx,
        item: EndItemState<'a>,
        ds: &mut DotState,
    ) {
        let b = di.b;
        let name = di.name;
        let n = &di.n;
        let local = di.local;
        let exit_cond = &di.exit_cond;
        let EndItemState {
            index, end, mut end_lines, holder, field_through: _, lender_side, kind: _, mutable: _, info,
        } = item;
        let reason_log = &mut bctx.reason_log;
        let placed_reasons = &mut bctx.placed_reasons;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let path_placed = &mut ds.path_placed;
        let panic_placed = &mut ds.panic_placed;
        let marked_holder = |h: &crate::facts::draw_model::EndHolder| self.holder_states_its_own_end(end, lender_side, b.row, &b.ends, h);
        let push_end_plain = |v: &mut Vec<(String, LineMeta)>, text: String| v.push((text, LineMeta::default()));
        let push_end_kind = |v: &mut Vec<(String, LineMeta)>, text: String, kind: StmtKind| v.push((text, LineMeta::kind(kind)));
        if info.is_some_and(|info| info.source == LoanSource::Caller) {
            if end.hold_end {
                if end.continuing_iterator {
                    push_end_plain(&mut end_lines, "The borrow stays live in the loop's iterator.".to_owned());
                } else {
                    push_end_kind(&mut end_lines, "The loan continues through another holder.".to_owned(), StmtKind::LoanContinuesThroughAnother);
                }
            }
            events.push("hold_end");
            let kind_word = info.and_then(hm::loan_kind_word).map_or(String::new(), |k| format!("{k} "));
            let original = info.is_some_and(|info| info.lender_local.is_some() && info.lender_local == local);
            if holder.is_some_and(|h| h.last_use == Some(b.row)) && original {
                if holder.is_some_and(|h| h.last_at.is_some_and(|at|
                    self.body.model.mentions.get(&at) == Some(&h.place.id().local))) {
                    push_end_plain(&mut end_lines, format!("RustViz counts this mention of {n} as a use without reading its value."));
                }
                push_end_kind(&mut end_lines,
                    format!("{n}'s last use of the caller's {kind_word}reference in this {}; the caller's borrow continues {}",
                        if self.body.closure_frame.is_some() { "closure" } else { "function" }, self.body.caller_borrow_lasts()),
                    StmtKind::CallerHoldEnd { holder: name.clone(), last_use: true });
                // A collapsed caller explanation carries its own proof.
                // It need not share the other arm's last-read occurrence.
                if let (Some(reg), Some(l), Some((_, meta))) = (&self.body.claims, local, end_lines.last_mut()) {
                    if holder.is_some_and(|h| h.place.id().projection.is_empty() && h.place.id().local == l) {
                        meta.tokens.push(reg.last_use(&self.body.model,l,end,ClaimTemplate::LastUse,n,None,SourceUse::Caller(end.loan)));
                    }
                }
            } else if holder.is_some_and(|h| (h.live || h.proven) && !self.holds_local_loan_too(end, &h.place.id())) {
                push_end_kind(&mut end_lines,
                    format!("{n} stops using its reference derived from the caller's borrow; the caller's borrow continues {}", self.body.caller_borrow_lasts()),
                    StmtKind::CallerHoldEnd { holder: name.clone(), last_use: false });
            } else if holder.is_some_and(|h| h.live || h.proven) {
                // (txfix23 C069: no fact proves the holder's reference is
                // the caller's here, `let q = if flag { r } else { &s };`:
                // it may be another one, whose loan ends here too.)
                push_end_kind(&mut end_lines,
                    format!("{n} stops using its reference, which may be derived from the caller's borrow; the caller's borrow continues {}", self.body.caller_borrow_lasts()),
                    StmtKind::CallerHoldEnd { holder: name.clone(), last_use: false });
            } else {
                push_end_kind(&mut end_lines, format!("The caller's borrow continues {}", self.body.caller_borrow_lasts()), StmtKind::CallerBorrowContinues);
            }
        }
        // (K2, lfL: a reborrow through a reference variable that
        // was given another reference since, `old = &*r; r = &mut
        // y;`: what ends is the borrow through r's previous
        // reference, not one of what r holds now.)
        if end.reason == EndReason::LoanEnds && holder.is_some_and(|h| (h.live || h.proven) && !h.rewritten) {
            if let Some((r, info)) = info.and_then(|i| Some((i.lender.strip_prefix('*')?, i)))
                .filter(|(r, _)| !r.contains(['.', '[', '*', '(']))
            {
                // (On this path: a repoint in another arm, `if c { r =
                // &mut *b }`, leaves the else path's r as it was.)
                // (And the holder's last use is here: a reborrow used
                // later, `*a = 2` after `r = &mut y`, keeps its access
                // through the original loan, #1625.)
                let end_pos = self.body.model.boundary_pos(b)
                    .unwrap_or_else(|| crate::facts::draw_model::exec::ExecPos::from(end.occurrence.at));
                let used_later = self.place.boundaries.iter().any(|o| {
                    let later = match self.body.model.boundary_pos(o) {
                        Some(op) => o.row != b.row && self.body.model.exec_order.strictly_can_reach(end_pos, op),
                        None => o.row > b.row,
                    };
                    later && (!o.last_uses.is_empty() || o.effects.iter().any(|e| !matches!(e, Fx::ScopeEnd | Fx::StorageDead | Fx::Drop)))
                });
                let repointed_here = info.lender_local.and_then(|local| self.body.model.place_at(&PlaceId::local(local))).is_some_and(|p| p.boundaries.iter()
                    // (Repointed on the end's own row, where the end is the
                    // repoint's: `r = &mut y; …; println!("{old}")`.)
                    .any(|o| {
                        let after_issue = match (info.issue, self.body.model.boundary_pos(o)) {
                            (Some(issue), Some(op)) => o.row != info.line && self.body.model.exec_order.strictly_can_reach(issue, op),
                            _ => o.row > info.line,
                        };
                        after_issue && o.row == b.row && o.effects.contains(&Fx::Repoint)
                            && (o.leg.is_empty() || o.leg == b.leg || b.leg.starts_with(&o.leg))
                    }));
                let repointed = !used_later && repointed_here;
                // (lfP, #1182: used after r is given another
                // reference, `first = &*r; r = &mut b; … first`:
                // rustc stops tracking first's borrow through r at
                // the write, but first still refers to what r
                // pointed to, kept borrowed by r's earlier loan
                // while first is in use. Nothing of first's ends.)
                if used_later && repointed_here && end.holders.iter().any(|h| self.owns(&h.place) && h.live) {
                    let text = if end.issued_on_some_paths || self.place.locals.iter().any(|&l| self.body.flow.defs(l).nth(1).is_some()) {
                        format!("Reassigning {} leaves {n}'s reference unchanged", styled_name_html(r))
                    } else { format!("{} is given another reference here, so {n}'s borrow is no longer tracked through {}; {n} still refers to what {} pointed to before, which stays borrowed while {n} is in use",
                        styled_name_html(r), styled_name_html(r), styled_name_html(r)) };
                    for (line, lmeta) in &mut end_lines {
                        if line.starts_with(&format!("{n}'s")) && line.contains(" borrow ends") {
                            *line = text.clone();
                            lmeta.kind = StmtKind::Plain;
                        }
                    }
                }
                // (txfix13 item 2's holder sentence for a reborrow killed
                // at its reference's scope end is txfix12's
                // `scope_reborrow_holder_text`, given above: intR46.)
                if repointed {
                    let kind = if info.kind.is_exclusive() { "mutable" } else { "shared" };
                    let text = format!("{n}'s {kind} borrow through the previous reference in {} ends here", styled_name_html(r));
                    for (line, lmeta) in &mut end_lines {
                        if line.starts_with(&format!("{n}'s")) && line.contains(" borrow ends") {
                            *line = text.clone();
                            lmeta.kind = StmtKind::Plain;
                        }
                    }
                }
            }
        }
        if end.reason == EndReason::LoanEnds && holder.is_some_and(|h| (h.live || h.proven) && !h.rewritten) {
            if let Some(lender) = info.map(|info| info.projected.as_ref().map(hm::projected_place_html).unwrap_or_else(|| match &end.lender {
                // (txfix23 C077: a borrow of all a Box holds, `&*b`, is of its
                // contents, as the release arrow says, not of the Box b.)
                Some(Lender::Column(l @ Endpoint::Place(p))) if info.box_payload && info.whole.contains(p) =>
                    crate::facts::place_wording::contents_of(&styled_name_html(self.body.model.endpoint_wording(l))),
                Some(Lender::Column(l @ Endpoint::Place(_))) => styled_name_html(self.body.model.endpoint_wording(l)),
                Some(Lender::Deref(l @ Endpoint::Place(_))) => crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(l))),
                _ if info.source == LoanSource::Temporary => argument_lender_words(self.body, info).or_else(|| temporary_lender_words(&info.lender)).unwrap_or_default(),
                _ => String::new(),
            })).filter(|l| !l.is_empty()) {
                // (txfix20: a loan made on some of the paths into the end
                // only, `let t = if c { s.as_str() } else { "" };`: on the
                // other paths the holder never borrowed the lender, so
                // which borrow ends is said for the paths that made it.)
                // A release edge can identify the exit without identifying
                // which value was in the slot before the overwrite.
                let some_paths = end.issued_on_some_paths && end.path.is_none() && !end.qualify_path;
                let alternatives = b.ends.iter().map(|&i| &self.body.model.ends[i]).any(|other|
                    other.loan != end.loan && other.borrowed != end.borrowed && other.holders.iter().any(|h| self.owns(&h.place)));
                let plain_end = [hm::event_dot_static_return(name), hm::event_dot_mut_return(name), format!("{n}'s borrow ends here")];
                let (article, kind) = match end.kind { LoanKind::Shared => ("an", "immutable "), LoanKind::Mutable => ("a", "mutable "), _ => ("a", "") };
                let holder_end = || {
                    if end.conditional || end.qualify_path {
                        format!("Any {kind}borrow of {lender} that {n} still holds ends here")
                    } else if end.issued_on_some_paths && end.released_after_issue {
                        format!("On paths where {n} still holds {article} {kind}borrow of {lender}, that borrow ends here")
                    } else if end.issued_on_some_paths {
                        format!("On the paths that gave {n} {article} {kind}borrow of {lender}, that borrow ends here")
                    } else {
                        format!("On paths where {n} still holds {article} {kind}borrow of {lender}, that borrow ends here")
                    }
                };
                for (text, lmeta) in &mut end_lines {
                    // Killed already explains the slot write and why the
                    // derived reference survives. Never call it a release
                    // of that reference.
                    if end.why.iter().any(|w| matches!(w, EndWhy::Killed(_, h, _) if self.owns(h))) && plain_end.contains(text) {
                        *text = format!("The borrow checker stops tracking this loan through {lender}");
                        lmeta.kind = StmtKind::Plain;
                    } else if text.starts_with(&format!("{n}'s")) && text.contains("borrow") && text.contains(" ends")
                        && !text.contains(&format!(" borrow of {lender} ends")) && !text.contains("through the previous reference in") {
                        let shared_only_container_mut_end = end.kind == LoanKind::Mutable
                            && !self.rap.is_mutref()
                            && !self.column_key().places.is_empty()
                            && self.column_key().places.iter().all(|p| self.body.shared_only_holders.contains(p));
                        if plain_end.contains(text) && shared_only_container_mut_end {
                            *text = if some_paths || end.issued_on_some_paths || end.conditional || end.qualify_path {
                                format!("On paths where {n} keeps the mutable borrow of {lender} live, that borrow ends here")
                            } else {
                                format!("The mutable borrow of {lender} tracked through {n} ends here")
                            };
                        } else if plain_end.contains(text) && holder.is_some_and(|h|
                            self.body.flow.references.uncertain_result(&self.body.model, &h.place.id(), end.occurrence.at)) {
                            *text = format!("The borrow checker no longer tracks the {kind}borrow of {lender} through {n}");
                        } else if some_paths || alternatives && text.contains("the mutable borrow it relies on ends")
                            && (self.rap.is_ref() || holder.is_some_and(|h| self.table.option_ref_copy(self.body.function, &h.place.id(), Some(end.row)) == Some(true))) {
                            if text.contains("the mutable borrow it relies on ends") {
                                *text = format!("On paths where {n}'s shared reference relies on the mutable borrow of {lender}, that borrow ends here because the reference is no longer used");
                            } else if plain_end.contains(text) {
                                *text = holder_end();
                            } else {
                                text.push_str(&format!("; on the paths that gave {n} a borrow of {lender}, this is that borrow"));
                            }
                        // A single proven reaching loan wins over the
                        // combined sources of old and new references on
                        // a reassignment row.
                        } else if self.rap.is_ref() && holder.is_some_and(|h| !h.proven && !h.reassigned_here)
                            && self.returned_by(&self.body.constant_ref_calls)
                            && reference_contents_at(self.place, &b.leg, b.row) == Some(None) {
                            text.push_str(&format!("; the borrow checker tracks a borrow of {lender} here"));
                        } else if self.rap.is_ref() && holder.is_some_and(|h| !h.reassigned_here
                            && h.contents.as_ref().is_none_or(|c| c.len() > 1))
                            && reference_contents_at(self.place, &b.leg, b.row).flatten()
                            .is_some_and(|targets| targets.first().is_some_and(|first| targets.iter().any(|t|
                                t.place != first.place || t.element != first.element || t.within != first.within))) {
                            text.push_str(&format!("; the borrow checker tracks a borrow of {lender} here"));
                        } else if self.rap.is_ref() && matches!(&end.lender, Some(Lender::Column(Endpoint::Place(mine)))
                            if b.ends.iter().map(|&i| &self.body.model.ends[i]).any(|other| other.loan != end.loan && other.folded
                                && matches!(&other.lender, Some(Lender::Column(Endpoint::Place(theirs))) if !theirs.contains(mine) && !mine.contains(theirs))
                                && other.holders.iter().any(|h| self.owns(&h.place))
                                && !b.ends.iter().any(|&i| self.body.model.ends[i].lender == other.lender && !self.body.model.ends[i].folded))) {
                            // (txfix25 C078: this mark's ends include a
                            // loan of another place that its note states on
                            // that place's column (folded), none it states
                            // here,
                            // `o.unwrap_or_else(|| &b)`'s result: it may
                            // refer to either, so this end isn't "the"
                            // borrow it refers to.)
                            text.push_str(&format!("; the borrow checker tracks a borrow of {lender} here"));
                        } else if plain_end.contains(text) && (end.issued_on_some_paths || holder.is_some_and(|h| h.carried_on_some_paths)) {
                            *text = holder_end();
                        } else if plain_end.contains(text) && self.rap.is_ref() && holder.is_some_and(|h|
                            end.raw_slots.contains(&h.place.id().local) || !h.proven && !h.held_before && !h.reassigned_here &&
                            (end.why.iter().any(|w| matches!(w, EndWhy::Region(_))) ||
                             alternatives && info.is_some_and(|i| i.direct_holders.contains(&h.place.id())))) {
                            // A previous value can keep a loan in the region
                            // without supplying the holder's current reference.
                            *text = format!("The borrow checker no longer tracks the {} borrow of {lender} through {n}", if end.kind.exclusive() { "mutable" } else { "shared" });
                        } else if holder.is_some_and(|h| !info.and_then(|i| i.issue)
                            .is_some_and(|issue| self.body.flow.references.proves_read(&h.place.id(), issue, h.last_at))) {
                            text.push_str(&format!("; the borrow checker tracks a borrow of {lender} here"));
                        } else {
                            text.push_str(&format!("; this is the borrow of {lender}"));
                        }
                        lmeta.kind = StmtKind::Plain;
                    }
                }
            }
        }
        // REL.C3: where this mark states the end, each reason
        // the lines above don't state yet (another holder's last
        // use, a holder never used, D2's region); the call's
        // return only when no other reason is stated.
        if !end_lines.is_empty() {
            // (This column's own last use, as this end's lines or
            // another end's on the mark state it.)
            let own = |l: &String, line: usize| line == b.row && l.contains("he last use of this") && l.contains(&format!(" in {n} on this path"))
                || { let line = crate::row_space::shown_line(line); l.contains(&format!("{n} was last used at L{line} ")) || l.contains(&format!("at L{line} by {n} on this path")) }
                || l.contains(&format!("{n}'s last use"));
            let mut told = false;
            for why in end.why.iter().filter(|why| !matches!(why, EndWhy::CallReturns(..) | EndWhy::Named(..))) {
                // The lender can explain several unused bindings. On
                // each binding's own mark explain just its own end.
                if matches!(why, EndWhy::Unused(h) if !self.owns(h))
                    && end.why.iter().any(|w| matches!(w, EndWhy::Unused(h) if self.owns(h))) {
                    continue;
                }
                if let EndWhy::LastUse(h, line) | EndWhy::LastUsedAt(h, line) = why {
                    if self.owns(h) && end_lines.iter().map(|(l, _)| l).chain(lines.iter()).any(|l| own(l, *line)) {
                        told = true;
                        continue;
                    }
                    // (bkfix 10: another holder's last use, its own mark's.)
                    if end.holders.iter().any(|o| o.place == *h && marked_holder(o)) {
                        told = true;
                        continue;
                    }
                }
                // (intR46: hfix1's scope kill, `EndWhy::Killed(.., true)`,
                // restates txfix12's `scope_reborrow_holder_text` where
                // this end's lines already give it: one sentence for it.)
                if matches!(why, EndWhy::Killed(_, _, true))
                    && end_lines.iter().any(|(l, _)| l.contains("so the borrow checker no longer tracks")) {
                    told = true;
                    continue;
                }
                // (trim1: when this column is the holder and this end's own
                // lines already name it as holder or user of this borrow,
                // "h held this borrow." restates the same fact.)
                if let EndWhy::Held(h) = why {
                    if self.owns(h) && end_lines.iter().any(|(l, _)| {
                        (l.starts_with(&format!("{n}'s ")) && l.contains("borrow"))
                            || l.contains(&format!("{n} was last used at L"))
                            || l.contains(&format!(" in {n} on this path"))
                            || l.contains(&format!("after {n}'s last use"))
                    }) {
                        told = true;
                        continue;
                    }
                }
                let Some((mut text, wk)) = end_why_stmt(self.body, self.table, why, end, &self.body.model.sites.places[self.place.place_ix.0 as usize].typed, b.row) else { continue };
                if matches!(why, EndWhy::Dead(_)) && end_lines.iter().any(|(l,_)| l.contains("that loan no longer restricts access.")) {
                    text = text.trim_start_matches("If this borrow is still live, it ends here. ").to_owned();
                }
                let lu_holder = match why {
                    EndWhy::LastUse(h, line) if *line == b.row => Some(h.name.clone()),
                    _ => None,
                };
                // (hfix1: "h held this borrow" says whose it was, not why it
                // ends here: the call's return still does.)
                told |= !matches!(why, EndWhy::Held(_));
                reason_log.push(ReasonEntry { loan: end.loan, why: why.clone(), index, text: text.clone(), kind: wk.clone(), lu_holder, why_holder: end_why_holder(why) });
                if !end_lines.iter().map(|(l, _)| l).chain(lines.iter()).any(|l| l.contains(&text)) { end_lines.push((text, self.borrow_reason_meta(b, end, why, wk))); }
            }
            // (txp2: nor where the end's one sentence already says when,
            // `call_borrow_end_text`.)
            if !told && !(b.lender_ends.contains(&index) && end_lines.iter().any(|(l, _)| l.contains(" took ends "))) {
                for why in end.why.iter().filter(|why| matches!(why, EndWhy::CallReturns(..))) {
                    let Some((text, wk)) = end_why_stmt(self.body, self.table, why, end, &self.body.model.sites.places[self.place.place_ix.0 as usize].typed, b.row) else { continue };
                    reason_log.push(ReasonEntry { loan: end.loan, why: why.clone(), index, text: text.clone(), kind: wk.clone(), lu_holder: None, why_holder: None });
                    if !end_lines.iter().map(|(l, _)| l).chain(lines.iter()).any(|l| l.contains(&text)) { end_lines.push((text, self.borrow_reason_meta(b, end, why, wk))); }
                }
            }
        }
        // lfI (K11): an end on one of several edges into an
        // `else`: whose borrow ends here is named, since on
        // another edge (`EndOccurrence::bypassed`) another
        // holder's borrow of it ended earlier.
        let kind_word = if end.kind.exclusive() { "mutable" } else { "shared" };
        if !end.bypassed.is_empty() {
            for (text, _) in &mut end_lines {
                if let Some(rest) = text.strip_prefix("The borrow ended after ") {
                    if let Some((h, tail)) = end_holder_names(self.body, self.table, end).into_iter()
                        .find_map(|h| rest.strip_prefix(&format!("{}'s last use", styled_name_html(&h))).map(|tail| (h, tail.to_owned()))) {
                        *text = format!("{}'s {kind_word} borrow of {n} ended after its last use{tail}", styled_name_html(&h));
                    }
                    continue;
                }
                let Some(rest) = text.strip_prefix("The borrow ended here; its holder ") else { continue };
                let Some(h) = end_holder_names(self.body, self.table, end).into_iter().find(|h| rest.starts_with(&format!("{} ", styled_name_html(h)))) else { continue };
                *text = format!("{}'s {kind_word} borrow of {n} ends here; {rest}", styled_name_html(&h));
            }
        }
        // (bkfix2 3: one statement of a holder's stop on a path.
        // Where the end's own reason already says the holder
        // stopped and the caller's value stays borrowed, "`v` was
        // last used at L2 on this path; …", "`b` doesn't use this
        // borrow again on this path; …", the generic "`v` stops
        // using its reference derived from the caller's borrow"
        // restates it, less exactly: Book c9_04 v@L3, x15 b@L4.)
        let stays = "; the caller's value stays borrowed.";
        if end_lines.iter().any(|(l, _)| l.ends_with(stays) && (l.starts_with(&format!("{n} was last used at L"))
            || *l == format!("{n} doesn't use this borrow again on this path{stays}"))) {
            // (And "The loan continues through another holder",
            // which only that generic line's stop subsumed.)
            let lasts = self.body.caller_borrow_lasts();
            let generic = format!("{n} stops using its reference derived from the caller's borrow; the caller's borrow continues {lasts}");
            end_lines.retain(|(l, _)| *l != generic && l != "The loan continues through another holder.");
            // (The kept line says how long the caller's borrow
            // goes on, as the generic one did.)
            // ("Doesn't use this borrow again" says when it stops
            // only together with "stops using", REL.H1.)
            let dead = format!("{n} doesn't use this borrow again on this path{stays}");
            for (l, _) in end_lines.iter_mut().filter(|(l, _)| l.starts_with(n.as_str()) && l.ends_with(stays)) {
                *l = if *l == dead {
                    format!("{n} stops using its reference derived from the caller's borrow: it doesn't use this borrow again on this path; the caller's borrow continues {lasts}.")
                } else {
                    format!("{}; the caller's borrow continues {lasts}.", &l[..l.len() - stays.len()])
                };
            }
        }
        // (bkfix2 3: a holder whose every end of this loan, on
        // every path of the body, is on this mark, each at its
        // last use on this row, `self.width > other.width &&
        // self.height > other.height` in Book c5_09: its stop is
        // the same whichever way the row's tests go, so it is
        // stated once, with no path. Only the holder's own stop.)
        let own_ends: Vec<_> = self.body.model.ends.iter().enumerate()
            .filter(|(_, e)| e.loan == end.loan && e.holders.iter().any(|h| self.owns(&h.place))).collect();
        let everywhere = own_ends.len() > 1 && own_ends.iter().all(|(_, e)| e.row == b.row
            && e.holders.iter().any(|h| self.owns(&h.place) && h.last_use == Some(b.row)));
        // (Only a stop that reads the same on each path: not one
        // that says how the borrow goes on, which differs.)
        let is_own_stop = |k: &StmtKind| matches!(
            k,
            StmtKind::CallerHoldEnd { holder: h, last_use: true }
                | StmtKind::HolderStopsCallerBorrow { holder: h }
                | StmtKind::LastUseIn { holder: h, .. }
                if h == name
        );
        // Which path the end is on, where the row doesn't show
        // it (G3): the model's path (`EndOccurrence::path`).
        for (text, mut emeta) in end_lines {
            // The join's assignment is unconditional, its RHS need
            // not be. Use the arm of the actual reborrow.
            if end.issued_on_some_paths && end.holders.iter().any(|h| h.stores_loan && self.owns(&h.place))
                && end.why.iter().any(|w| matches!(w, EndWhy::Overwritten(_))) {
                if let Some(q) = info.and_then(|i| i.issue)
                    .and_then(|at| self.place.boundaries.iter().find(|o| o.at == Some(at)))
                    .and_then(|o| path_qualifier(self.body, &o.leg)) {
                    emeta.qualifiers.push(q);
                }
            }
            if let Some(call) = info.filter(|i| i.two_phase && !end.reserved_only && end.path.is_none()
                && self.body.cancelled_reservation(end.loan)).and_then(|i| i.to_call.as_ref()) {
                let cond = format!("If {} runs", styled_name_html(call));
                emeta.qualifiers.push(PathQualifier::phrase(cond.clone(), cond, true));
            }
            // The loan comes from this exact end occurrence, never the
            // other loans which happen to be drawn on the same dot.
            if let (Some(reg), Some(l)) = (&self.body.claims, local) {
                let is_remaining_keep = text.starts_with("The borrow checker keeps ") && text.ends_with(" is in use.");
                if !is_remaining_keep && !emeta.tokens.iter().any(|t| t.starts_with('@')) &&
                    matches!(emeta.kind, StmtKind::Plain | StmtKind::HolderBorrowEnds { .. } | StmtKind::HolderStopsRef { .. }
                        | StmtKind::HolderStopsCallerBorrow { .. } | StmtKind::LoanContinuesThroughAnother
                        | StmtKind::CallerBorrowContinues | StmtKind::HandoffContinues | StmtKind::NoLongerBorrowed { .. }
                        | StmtKind::LoanNoLongerRestricts { .. } | StmtKind::BorrowEndsWhenCallReturns { .. }) {
                    let predicate = if end.reason == EndReason::LoanEnds {
                        BorrowClaim::End
                    } else if matches!(emeta.kind, StmtKind::HolderStopsRef { .. } | StmtKind::HolderStopsCallerBorrow { .. }) {
                        BorrowClaim::Stops
                    } else {
                        BorrowClaim::Continues
                    };
                    emeta.loan_token(reg.loan(&self.body.model, b, Some(end), end.loan, predicate, l, n));
                }
            }
            // (Not on an exit's boundary, whose lines its exit's
            // words qualify: the row's own mark states it.)
            if everywhere && b.structure != "cleanup" && exit_cond.is_none() && is_own_stop(&emeta.kind) {
                if !has_rendered(lines, metas, &rendered_line(&text, &emeta)) { push_meta(lines, metas, text, emeta); }
                continue;
            }
            let raw_text = text.clone();
            let (placed, pmeta, is_panic) = on_end_path_meta(self.body, self.table, end, b.row, text, emeta);
            if !pmeta.qualifiers.is_empty() && end_path_qualifier(self.body, end, b.row).is_some() { path_placed.insert(lines.len()); }
            if is_panic { panic_placed.insert(lines.len()); }
            if let Some(entry) = reason_log.iter().find(|r| r.loan == end.loan && r.index == index && r.text == raw_text) {
                placed_reasons.push((lines.len(), end.loan, index, raw_text, entry.kind.clone(), entry.lu_holder.clone()));
            }
            push_meta(lines, metas, placed, pmeta);
        }
        // (lfI, K11: and on each other edge into the `else`,
        // where the borrow had already ended.)
        for (words, holder, call) in end.bypassed.iter().filter(|_| matches!(&end.lender, Some(Lender::Column(l)) if self.body.model.endpoint_is(l, self.place))) {
            let whose = holder.as_deref().filter(|h| *h != name.as_str())
                .map_or_else(|| format!("the {kind_word} borrow of {n}"), |h| format!("{}'s {kind_word} borrow of {n}", styled_name_html(h)));
            let when = call.as_deref().map_or_else(|| "earlier on that path".to_owned(), |c| format!("when {} returned", styled_name_html(c)));
            let text = format!("{}, {whose} already ended {when}.", with_code_spans(&format!("If {words}")));
            if !lines.contains(&text) { lines.push(text); }
        }
    }

    /// Stage 4f5: reconciles multi-loan end reasons, handles constant-loan hold-end
    /// clauses, and emits the fallback reacquire/hold-end clause when `b.ends` is empty.
    fn dot_borrow_end_reconcile_reasons(&self, di: &DotInput<'a>, ds: &mut DotState, bctx: BorrowEndCtx) {
        let b = di.b;
        let n = &di.n;
        let BorrowEndCtx { holder_kinds: _, stated, reason_log, mut placed_reasons, line_arrives: _ } = bctx;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let path_placed = &mut ds.path_placed;
        let panic_placed = &mut ds.panic_placed;
        // intO §5.2: a mark that ends several loans for different
        // reasons (`h.r = longest(&t, &s)` ends the borrows h.r
        // held and, h unused after, the new ones) says in each
        // reason which borrow it is about: one sentence per loan,
        // the loan named by its lender and the line it was made
        // on (and column, where one line makes two of one place).
        // (Only a reason that doesn't name its borrow itself, "this
        // borrow": "The old h.0's shared borrow of b ends …" does.)
        let vague = |text: &str| {
            let t = text.to_lowercase();
            t.contains("this borrow") || t.contains("the borrow") || t.contains("so it ends")
                || t.contains("tracks this loan through")
        };
        // (The lender as the end's other clauses name it: the
        // projected place, the column, the data behind a
        // reference, the caller's value; never a MIR name, G1.)
        let lender_of = |loan: usize, index: usize| -> Option<(String, usize, usize)> {
            let info = self.table.loan(self.body.function, loan)?;
            let lender = info.projected.as_ref().map(hm::projected_place_html).or_else(|| match &self.body.model.ends[index].lender {
                Some(Lender::Column(name @ Endpoint::Place(_))) => Some(styled_name_html(self.body.model.endpoint_wording(name))),
                Some(Lender::Deref(name @ Endpoint::Place(_))) => Some(crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(name)))),
                Some(lender) if lender.is_caller() => Some("the caller's value".to_owned()),
                _ => None,
            })?;
            Some((lender, info.line, info.col))
        };
        // (trim1: count only loans that still carry an unexplained/vague
        // reason nameable by `lender_of`; a mark with at most one such loan
        // needs no "For the … borrow of … made at Ln:" prefix.)
        let mut by_loan: BTreeMap<usize, BTreeSet<&String>> = BTreeMap::new();
        let mut loan_index: BTreeMap<usize, usize> = BTreeMap::new();
        for r in &reason_log {
            if vague(&r.text) && lender_of(r.loan, r.index).is_some() {
                by_loan.entry(r.loan).or_default().insert(&r.text);
                loan_index.entry(r.loan).or_insert(r.index);
            }
        }
        // (trim1: also skip the prefix when every loan's vague reasons name a
        // distinct holder, any holderless reason is shared across them, and
        // every loan's lender is already named elsewhere on this tooltip.)
        let distinguished_by_holder = if by_loan.len() > 1 && by_loan.values().collect::<BTreeSet<_>>().len() > 1 {
            let mut per_loan_holders: BTreeMap<usize, BTreeSet<&str>> = BTreeMap::new();
            let mut holderless_texts: BTreeSet<&str> = BTreeSet::new();
            for r in &reason_log {
                if !by_loan.contains_key(&r.loan) || !vague(&r.text) { continue; }
                // (txfix16: by the holder's variable: "h.r uses this
                // borrow" and D2's "kept it borrowed until h's last use"
                // name one variable, and don't tell its two loans apart.)
                if let Some(h) = r.why_holder.as_deref() {
                    per_loan_holders.entry(r.loan).or_default().insert(h.split(['.', '[']).next().unwrap_or(h));
                } else {
                    holderless_texts.insert(r.text.as_str());
                }
            }
            let all_have_holder = by_loan.keys().all(|l| per_loan_holders.get(l).is_some_and(|hs| !hs.is_empty()));
            let total_holders: usize = per_loan_holders.values().map(BTreeSet::len).sum();
            let unique_holders: BTreeSet<&str> = per_loan_holders.values().flat_map(|hs| hs.iter().copied()).collect();
            let placed_at: BTreeSet<usize> = placed_reasons.iter().map(|(at, ..)| *at).collect();
            // (r57k3 B2: "The shared borrow of gx ends here" names the
            // lender of its own end only; it doesn't tell the reasons'
            // "this borrow" apart.)
            let other_lines: Vec<&str> = lines.iter().enumerate()
                .filter(|(i, _)| !placed_at.contains(i))
                .filter(|(_, l)| !l.contains("ends here; that loan no longer restricts access"))
                .map(|(_, l)| l.as_str()).collect();
            let lender_named = |loan: usize, index: usize| -> bool {
                if self.body.model.ends[index].lender.as_ref().is_some_and(Lender::is_caller) {
                    return other_lines.iter().any(|l| l.contains("caller"));
                }
                let Some((lender_html, _, _)) = lender_of(loan, index) else { return false };
                if let Some(ref_html) = lender_html.strip_prefix("the data behind ") {
                    let star_html = styled_name_html(&format!("*{}", strip_html_spans(ref_html)));
                    let pts = format!("{ref_html} points to");
                    let thru = format!("through {ref_html}");
                    let to_star = format!("to {star_html}");
                    return other_lines.iter().any(|l| l.contains(&lender_html) || l.contains(&pts) || l.contains(&thru) || l.contains(&to_star));
                }
                other_lines.iter().any(|l| l.contains(&lender_html))
            };
            all_have_holder
                && total_holders == unique_holders.len()
                && holderless_texts.len() <= 1
                && loan_index.iter().all(|(&loan, &index)| lender_named(loan, index))
        } else {
            false
        };
        if by_loan.len() > 1 && by_loan.values().collect::<BTreeSet<_>>().len() > 1 && !distinguished_by_holder {
            let lenders: Vec<(usize, Option<(String, usize, usize)>)> = reason_log.iter().map(|r| (r.loan, lender_of(r.loan, r.index))).collect();
            let loan_words = |loan: usize, index: usize| -> Option<(String, bool, String)> {
                let info = self.table.loan(self.body.function, loan)?;
                let (lender, line, col) = lender_of(loan, index)?;
                let kind = hm::loan_kind_word(info).map_or(String::new(), |k| format!("{k} "));
                // (A caller's loan isn't made in this body.)
                if self.body.model.ends[index].lender.as_ref().is_some_and(Lender::is_caller) {
                    return Some((format!("For the caller's {kind}borrow: "), true, String::new()));
                }
                let shown = *self.source_to_panel.get(&line).unwrap_or(&line);
                let twin = lenders.iter().any(|(l, o)| *l != loan && o.as_ref().is_some_and(|(n, at, _)| *n == lender && *at == line));
                let at = if twin { format!("L{shown}:C{col}") } else { format!("L{shown}") };
                let lender_plain = strip_html_spans(&lender);
                Some((format!("For the {kind}borrow of {lender} made at {at}: "), false, lender_plain))
            };
            let named = |loan: usize, index: usize, text: &str, wk: &StmtKind, lu_holder: &Option<String>| {
                let (full, kind) = match loan_words(loan, index) {
                    Some((words, true, _)) => (format!("{words}{}", lower_first(text)),
                        lu_holder.as_ref().map_or(StmtKind::Plain, |h| StmtKind::CallerBorrowLastUse { holder: h.clone() })),
                    Some((words, false, lender_plain)) => (format!("{words}{}", lower_first(text)), match wk {
                        StmtKind::BorrowEndsWhenCallReturns { call, .. } if !lender_plain.is_empty() => StmtKind::BorrowEndsWhenCallReturns { place: Some(lender_plain), call: call.clone() },
                        _ => StmtKind::Plain,
                    }),
                    None => (text.to_owned(), wk.clone()),
                };
                let end = &self.body.model.ends[index];
                let meta = reason_log.iter().find(|r| r.index == index && r.text == text)
                    .map(|r| self.borrow_reason_meta(b, end, &r.why, kind.clone()))
                    .unwrap_or_else(|| LineMeta::kind(kind));
                on_end_path_meta(self.body, self.table, end, b.row, full, meta)
            };
            metas.resize(lines.len(), LineMeta::default());
            for (at, loan, index, text, wk, lu_h) in &placed_reasons {
                if vague(text) {
                    let (line, pmeta, is_panic) = named(*loan, *index, text, wk, lu_h);
                    lines[*at] = line;
                    metas[*at] = pmeta;
                    if is_panic { panic_placed.insert(*at); } else { panic_placed.remove(at); }
                }
            }
            // (A loan whose reason another loan's line said first: its
            // own sentence, after that one.)
            let mut seen: BTreeSet<(usize, String)> = placed_reasons.iter().map(|(_, loan, _, text, ..)| (*loan, text.clone())).collect();
            for r in &reason_log {
                if !vague(&r.text) || !seen.insert((r.loan, r.text.clone())) { continue; }
                let (line, pmeta, is_panic) = named(r.loan, r.index, &r.text, &r.kind, &r.lu_holder);
                if has_rendered(lines, metas, &rendered_line(&line, &pmeta)) { continue; }
                let after = placed_reasons.iter().filter(|(_, _, _, t, ..)| *t == r.text).map(|(at, ..)| *at + 1).max().unwrap_or(lines.len());
                let at = after.min(lines.len());
                metas.resize(lines.len(), LineMeta::default());
                lines.insert(at, line);
                metas.insert(at, pmeta);
                *path_placed = path_placed.iter().copied().map(|i| if i >= at { i + 1 } else { i }).collect();
                *panic_placed = panic_placed.iter().copied().map(|i| if i >= at { i + 1 } else { i }).collect();
                for p in placed_reasons.iter_mut() { if p.0 >= at { p.0 += 1; } }
                if end_path_qualifier(self.body, &self.body.model.ends[r.index], b.row).is_some() { path_placed.insert(at); }
                if is_panic { panic_placed.insert(at); }
            }
        }
        // A reference that only refers to constants here, at its
        // own last use or where it is given another value: it no
        // longer uses that reference. (Where it also holds a
        // real loan, or the reference goes on elsewhere, or the
        // column is a value holding references, a `Vec<&str>`,
        // the constant adds nothing.)
        // (This column's holder role: whether it acts here, and its last use.)
        let holds = |end: &crate::facts::draw_model::EndOccurrence| end.holders.iter()
            .find(|h| (h.live || h.proven) && self.owns(&h.place))
            .filter(|_| !(end.folded && b.row == end.row)).map(|h| (h.live, h.last_use.filter(|_| !h.last_use_runtime_only)));
        let constant = |end: &crate::facts::draw_model::EndOccurrence| self.table.loan(self.body.function, end.loan)
            .is_some_and(|info| info.is_constant());
        let ends: Vec<_> = b.ends.iter().map(|&i| &self.body.model.ends[i]).collect();
        let constants: Vec<_> = ends.iter().filter(|e| constant(e) && e.reason == EndReason::LoanEnds && holds(e).is_some()).collect();
        if self.rap.is_ref() && !constants.is_empty() && !ends.iter().any(|e| !constant(e) && holds(e).is_some()) {
            let mut referents: Vec<String> = Vec::new();
            for end in &constants {
                let label = self.table.loan(self.body.function, end.loan).map(|info| info.lender.clone()).unwrap_or_default();
                if !label.is_empty() && !referents.contains(&label) { referents.push(label); }
            }
            // A constant loan need not be the only reaching definition
            // (a sibling arm can return a different reference). Use the
            // same typed targets as the reference stroke in that case.
            let targets = reference_contents_at(self.place, &b.leg, b.row).flatten()
                .filter(|ts| !ts.is_empty() && ts.iter().all(|t| t.constant))
                .map(|ts| titles::reference_target_labels(ts))
                .filter(|ts| ts.len() > referents.len() || ts.iter().any(|s| !referents.iter().any(|l| styled_name_html(l) == *s)));
            let to = if let Some(ts) = targets {
                format!(" to {}", ts.into_iter().collect::<Vec<_>>().join(" or "))
            } else if referents.is_empty() { String::new() }
            else { format!(" to {}", referents.iter().map(|l| styled_name_html(l)).collect::<Vec<_>>().join(" or ")) };
            let live = constants.iter().any(|e| holds(e).is_some_and(|(live, _)| live));
            let earlier = constants.iter().find_map(|e| holds(e).and_then(|(_, last)| last)).filter(|_| !live);
            events.push("hold_end");
            let exposed = self.table.loans(self.body.function).any(|(_, i)| i.kind.is_exclusive()
                && i.lender_place.as_ref().is_some_and(|p| self.column_key().places.contains(p)));
            let text = match earlier {
                None if exposed => format!("{n} no longer uses its current reference. A mutable borrow of {n} can change which reference it holds"),
                Some(last) => format!("{n} no longer uses its reference{to}; it was last used at L{} on this path", crate::row_space::shown_line(last)),
                None => format!("{n} no longer uses its reference{to}"),
            };
            let mut meta = LineMeta::default();
            if let (Some(reg),Some(l)) = (&self.body.claims,di.local) {
                for end in &constants {
                    meta.tokens.push(reg.loan(&self.body.model,b,Some(end),end.loan,BorrowClaim::Stops,l,n));
                }
            }
            let (placed, pmeta, is_panic) = on_end_path_meta(self.body, self.table, constants[0], b.row, text, meta);
            if !has_rendered(lines, metas, &rendered_line(&placed, &pmeta)) {
                if !pmeta.qualifiers.is_empty() && end_path_qualifier(self.body, constants[0], b.row).is_some() { path_placed.insert(lines.len()); }
                if is_panic { panic_placed.insert(lines.len()); }
                push_meta(lines, metas, placed, pmeta);
            }
        }
        if lines.len() == stated && b.ends.is_empty() {
            // The model attached an end effect but no occurrence:
            // keep the endpoint without guessing a role.
            events.push("borrow_end");
            lines.push("A borrow ends here".to_owned());
        }
    }

    /// The holder's end mark where MIR kills its reborrow through `*r` at
    /// `StorageDead(r)` (`let r2 = &mut s2; Some(r2)` stored in y). What
    /// ends is r, and with it the loan's restriction through r; the
    /// reference the reborrow made stays in the holder, which goes on
    /// using it (its region is live here, or the loan would have ended at
    /// its last use), and so does the borrow r made (txfix12: never "the
    /// holder's reborrow ends").
    /// The reference `r` an end's loan was reborrowed through (`&mut *r`)
    /// where the end is `r`'s own scope end: MIR kills a reborrow through
    /// `*r` when `r` goes away, while the reference it made can live on in
    /// a holder and the loans `r` held continue (txfix11 C003 / C006).
    fn scope_reborrow_lender<'e>(&self, end: &'e crate::facts::draw_model::EndOccurrence) -> Option<&'e Endpoint> {
        if end.reserved_only { return None; }
        match &end.lender {
            Some(Lender::Deref(l @ Endpoint::Place(p)))
                if self.body.scope_end_sites.get(&p.local).is_some_and(|sites| sites.contains(&end.occurrence.at))
                    || self.body.model.place_at(p).is_some_and(|pm| pm.locals.iter().any(|loc|
                        self.body.scope_end_sites.get(loc).is_some_and(|sites| sites.contains(&end.occurrence.at)))) => Some(l),
            _ => None,
        }
    }

    fn scope_reborrow_holder_text(&self, end: &crate::facts::draw_model::EndOccurrence,
        info: Option<&crate::facts::LoanInfo>, n: &str, r_html: &str, kind_word: &str) -> String {
        let continuing: BTreeSet<String> = info.iter().flat_map(|i| &i.made_through).copied()
            .filter(|&m| !self.body.model.ends.iter().any(|e| e.loan == m && e.occurrence.at == end.occurrence.at && e.reason == EndReason::LoanEnds))
            .filter_map(|m| self.table.loan(self.body.function, m))
            .filter(|i| !i.lender.starts_with('*'))
            .map(|i| i.reference_phrase.as_ref().map_or_else(|| styled_name_html(&i.lender), PlacePhrase::to_html))
            .collect();
        let cont = match continuing.iter().cloned().collect::<Vec<_>>().as_slice() {
            [] => "the underlying borrow continues.".to_owned(),
            [one] => format!("the underlying borrow of {one} continues."),
            many => format!("the underlying borrow of {} continues.", many.join(" or ")),
        };
        format!("{r_html} goes out of scope here, so the borrow checker no longer tracks {n}'s {kind_word} reborrow through {r_html}; {n} still holds the reference it made, so {cont}")
    }

    /// Helper for `dot_borrow_end_live_holder` and `dot_borrow_end_proven_or_column_holder`:
    /// computes the "the borrow continues ..." tail text for an `EndOccurrence`.
    /// txfix23 (C069): at this end of the caller's loan the same holder
    /// also stops holding a loan of one of this body's own places (`s` in
    /// `let q = if flag { r } else { &s };`): its reference may be that one.
    fn holds_local_loan_too(&self, end: &crate::facts::draw_model::EndOccurrence, holder: &crate::facts::PlaceId) -> bool {
        self.body.model.ends.iter().any(|o| o.loan != end.loan && o.occurrence.at == end.occurrence.at
            && o.holders.iter().any(|h| h.place.id() == *holder)
            && self.table.loan(self.body.function, o.loan).is_some_and(|i| i.source == LoanSource::Borrow
                && i.lender_place.as_ref().is_some_and(|p| !p.projection.contains(&crate::facts::schema::EndProjection::Deref))))
    }

    fn end_goes_on_text(&self, end: &crate::facts::draw_model::EndOccurrence) -> Option<String> {
        let info = self.table.loan(self.body.function, end.loan).filter(|info| info.source != LoanSource::Caller)?;
        let lender = info.projected.as_ref().map(hm::projected_place_html).or_else(|| match &end.lender {
            Some(Lender::Column(l @ Endpoint::Place(_))) => Some(styled_name_html(self.body.model.endpoint_wording(l))),
            Some(Lender::Deref(l @ Endpoint::Place(_))) => Some(crate::facts::place_wording::data_behind(&styled_name_html(self.body.model.endpoint_wording(l)))),
            // (agg5, #1357: a `let`-extended temporary's column.)
            Some(lender) if lender.temporary_local().is_some() => self.cols.unique_temp_root(self.body.function.body, lender.temporary_local().unwrap())
                .map(|r| styled_name_html(r.name())),
            _ => None,
        })?;
        let holders: Vec<String> = end.continuing.iter().filter_map(|p| shown(&p.name)).map(|p| styled_name_html(&p)).collect();
        let by = if !holders.is_empty() { holders.join(" or ") } else if end.continuing_iterator { hm::LOOP_ITERATOR_HOLDER.to_owned() } else { return Some(format!("the borrow continues: {lender} stays borrowed")) };
        // (txfix23 C005: where a path from here ends this loan before the
        // loop goes on, `if d.len() > 1 { …; break; }`, the iterator isn't
        // used again on it: the borrow continues only on the paths that go
        // on with the loop. That path's end is said on the lender's mark.)
        let ends_on_a_path = holders.is_empty() && self.body.model.ends.iter().any(|other| other.loan == end.loan
            && other.reason == EndReason::LoanEnds && other.occurrence.at != end.occurrence.at
            && self.body.model.exec_order.acyclic_reaches(end.occurrence.at, other.occurrence.at));
        let lead = if ends_on_a_path { "on a path that goes on with the loop, " } else { "" };
        Some(format!("{lead}the borrow continues: {lender} stays borrowed while {by} is in use"))
    }

    /// Stage 4g: handles `Fx::Drop` (reassignment drops, nothing-to-drop notes,
    /// and drop-flag/destructor wording).
    fn dot_effect_drop(&self, di: &DotInput<'a>, ds: &mut DotState) {
        let b = di.b;
        let before = di.before;
        let name = di.name;
        let n = &di.n;
        let assigned_none = di.assigned_none;
        let before_cell = di.before_cell;
        let local = di.local;
        let proj_moves = &di.proj_moves;
        let moved_here = di.moved_here;
        let has_whole_move_out = di.has_whole_move_out;
        let deref_write_here = di.deref_write_here;
        let drop_reassigns = di.drop_reassigns;
        let events = &mut ds.events;
        let mut lines = &mut ds.lines;
        let mut metas = &mut ds.metas;
        let mut draw_drop = ds.draw_drop;
        let mut reassign_clause = ds.reassign_clause;
        match Fx::Drop {
            Fx::Drop if b.drops.iter().any(|d| d.at_reassign) && b.drops.iter().filter(|d| d.at_reassign).all(|d| d.how == DropHow::NothingToDrop)
                && drop_reassigns && !deref_write_here && !has_whole_move_out && !events.contains(&"move")
                // (A place moved out whole has its clause on its acquiring
                // mark, below.)
                && before.is_some_and(has_value) && !self.rap.is_ref() && !self.rap.drops_nothing() =>
            {
                let moved: Vec<String> = before_cell.and_then(|c| c.parts.as_ref()).map(|p| p.moved.iter().map(|m| styled_name_html(m)).collect()).unwrap_or_default();
                // (Its parts the right-hand side moves out on this row,
                // before the store runs: `t = (t.1, t.0)`.)
                let read_out: Vec<String> = b.at.map(|at| self.body.model.transfer_inventory.iter().filter(|i| i.how == "move" && i.runs
                    && i.from.starts_with(&format!("{name}.")) && i.row == b.row && self.body.model.exec_order.strictly_acyclic_reaches(i.id.occurrence.at, at)
                    && matches!(&i.id.slot, crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local)))
                    .map(|i| styled_name_html(&i.from)).fold(Vec::new(), |mut v, p| { if !v.contains(&p) { v.push(p); } v })).unwrap_or_default();
                // (lfJ, K15: a store that drops nothing is no drop mark,
                // as `rv_attrs` names it for the same event, mf7.)
                events.push("reassign_no_drop");
                let text = if !read_out.is_empty() {
                    format!("The right-hand side moved {} out of {n}'s previous value before this assignment, so the assignment drops nothing", and_list(&read_out))
                } else if !moved.is_empty() {
                    format!("Its previous value's parts were all moved out ({}), so nothing is dropped", and_list(&moved))
                } else {
                    "Its previous value has nothing left to drop here, so nothing is dropped".to_owned()
                };
                if !lines.contains(&text) { reassign_clause = Some(lines.len()); lines.push(text); }
            }
            Fx::Drop if !b.drops.iter().any(|d| d.at_reassign) || moved_here || deref_write_here || !before.is_some_and(has_value) || events.contains(&"move") => {}
            Fx::Drop if self.rap.is_ref() => {}
            Fx::Drop => {
                let is_box = self.table.is_box(self.body.function, self.column_key().places);
                let box_deref_overwrite = is_box
                    && !b.effects.contains(&Fx::Init)
                    && !self.arrows_at(b.row).any(|a| matches!(a, Arrow::Move { to, .. } if self.body.model.endpoint_is(to, self.place)))
                    && proj_moves.is_empty();
                let moved_star_here = proj_moves.iter().any(|(f, _, _, _, _)| f.to_plain() == format!("*{name}"));
                if box_deref_overwrite {
                    events.push("owner_drop_at_reassign");
                    // (lfJ, K15: only the initialized parts, where parts
                    // may have been moved out.)
                    let rest: Vec<_> = b.drops.iter().filter(|d| d.at_reassign && matches!(d.how, DropHow::DropsRest | DropHow::DropsIfInit)).collect();
                    if rest.is_empty() {
                        lines.push(self.box_payload_overwrite(name, b.row));
                    } else {
                        let flag = if rest.iter().any(|d| d.flag || d.how == DropHow::DropsIfInit) {
                            " A runtime drop flag tracks which parts still need to be dropped."
                        } else { "" };
                        let written = self.body.deref_writes.get(&(name.to_owned(), b.row)).cloned().unwrap_or_else(|| format!("*{name}"));
                        let (lead, _) = hm::reassign_lead(&written, assigned_none);
                        push_meta(&mut lines, &mut metas,
                            format!("{lead}. Rust drops the initialized parts of its previous value.{flag}"),
                            LineMeta::acquire(AcquireKind::Reassign { subject: written }));
                    }
                    if before.is_some_and(|p| p.init == "own" && !p.partial) {
                        draw_drop = true;
                    }
                } else if moved_star_here {
                    // `b = Box::new(*b)`: `*b` moved out on this row; only the Box shell is freed.
                    push_meta(&mut lines, &mut metas,
                        hm::event_dot_owner_drop_at_reassign_box_contents_moved(name, self.table.box_allocates(self.body.function, self.column_key().places), assigned_none),
                        LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() }));
                } else {
                    events.push("owner_drop_at_reassign");
                    let how = b.drops.iter().find(|d| d.at_reassign).map(|d| d.how);
                    let flagged = b.drops.iter().any(|d| d.at_reassign && d.flag);
                    let box_emptied = before_cell.is_some_and(|c| {
                        c.parts.as_ref().is_some_and(|p| p.moved.contains(&format!("*{name}")))
                    });
                    let partly = before_cell.is_some_and(|c| c.init == Init::Partly || titles::has_partial_move(c));
                    let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial);
                    let reassign_drops: Vec<_> = b.drops.iter().filter(|d| d.at_reassign).collect();
                    let is_idx = |e: &crate::facts::EndProjection| {
                        matches!(
                            e,
                            crate::facts::EndProjection::Index(_)
                                | crate::facts::EndProjection::ConstantIndex { .. }
                        )
                    };
                    let has_indexed_reassign_drop = !b.reassigned_value
                        && !reassign_drops.is_empty()
                        && reassign_drops.iter().all(|d| {
                            d.place.as_ref().is_some_and(|p| {
                                !p.projection.is_empty()
                                    && !p.projection.iter().any(|e| matches!(e, crate::facts::EndProjection::Deref))
                                    && p.projection.iter().any(is_idx)
                            })
                        });
                    let element_part_reassign_drop = has_indexed_reassign_drop
                        && reassign_drops.iter().any(|d| {
                            d.place.as_ref().is_some_and(|p| {
                                p.projection.last().is_some_and(|last| !is_idx(last))
                            })
                        });
                    // (Every part moved out: the facts' `nothing_to_drop`,
                    // the REASSIGN.R2 arm above.)
                    if has_indexed_reassign_drop && how != Some(DropHow::NothingToDrop) {
                        let condition = if flagged || how == Some(DropHow::DropsIfInit) {
                            " if it still holds one"
                        } else { "" };
                        let flag = if flagged { " Rust tracks this with a runtime drop flag." } else { "" };
                        let text = if element_part_reassign_drop {
                            // Writing `a[0].0 = ...` drops only the overwritten field,
                            // never the whole tuple/struct element `a[0]`.
                            let exact_part = self.body.model.transfers.iter().find_map(|t| {
                                (t.row == b.row && Some(t.local) == local && !t.source_side).then(|| {
                                    let plain = t.destination_phrase.to_plain();
                                    (plain.starts_with(name) && plain.contains('[') && plain.contains('.'))
                                        .then(|| t.destination_phrase.to_html())
                                }).flatten()
                            }).or_else(|| {
                                reassign_drops.first()
                                    .and_then(|d| d.place.as_ref())
                                    .and_then(|p| self.body.model.place_phrase(p))
                                    .map(|ph| ph.to_html())
                            }).unwrap_or_else(|| format!("part of an element of {n}"));
                            format!("Only the old {exact_part} drops{condition}.{flag}")
                        } else {
                            format!("The replaced element of {n} drops its previous value{condition}.{flag}")
                        };
                        push_meta(lines, metas, text, LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() }));
                        if can_draw_drop { draw_drop = true; }
                    } else if self.rap.holds_value() && !assigned_none && !partly && how != Some(DropHow::DropsRest) {
                        let note = self.drop_note_for(local);
                        let condition = if flagged || how == Some(DropHow::DropsIfInit) {
                            " if it still holds it"
                        } else { "" };
                        let flag = if flagged { " Rust tracks this with a runtime drop flag." } else { "" };
                        let text = format!("{n} gets a new value. Its previous value is dropped{condition}{}.{flag}", note.as_suffix());
                        push_meta(lines, metas, text, LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() }));
                        if can_draw_drop { draw_drop = true; }
                    } else if box_emptied {
                        push_meta(&mut lines, &mut metas,
                            hm::event_dot_owner_drop_at_reassign_box_contents_moved(name, self.table.box_allocates(self.body.function, self.column_key().places), assigned_none),
                            LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() }));
                        if can_draw_drop { draw_drop = true; }
                    } else if partly || how == Some(DropHow::DropsRest) {
                        let flag = if flagged {
                            " A runtime drop flag tracks which parts still need to be dropped."
                        } else { "" };
                        let lead = if self.rap.holds_value() && !assigned_none {
                            format!("{n} gets a new value")
                        } else { hm::reassign_lead(name, assigned_none).0 };
                        push_meta(&mut lines, &mut metas,
                            format!("{lead}. Rust drops the initialized parts of its previous value.{flag}"),
                            LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() }));
                        if can_draw_drop { draw_drop = true; }
                    } else if how == Some(DropHow::DropsIfInit) || before.is_some_and(|p| p.init == "maybe") {
                        let mut text = hm::event_dot_owner_drop_at_reassign_if_initialized(name, &self.drop_note_for(local), assigned_none);
                        if flagged { text.push_str(" Rust tracks this with a runtime drop flag."); }
                        push_meta(lines, metas, text, LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() }));
                        if can_draw_drop { draw_drop = true; }
                    } else if how != Some(DropHow::NothingToDrop) {
                        // (lfN, R8: one dot per row, D40.2, states each
                        // store's drop, in the model's order along the
                        // path: a later store into the place on this row
                        // drops what the earlier one stored.)
                        let earlier = self.place.boundaries.iter().position(|o| std::ptr::eq(o, b)).is_some_and(|ix|
                            self.place.boundaries[..ix].iter().any(|o| o.row == b.row && o.leg == b.leg && o.at != b.at
                                && o.effects.contains(&Fx::Drop) && o.drops.iter().any(|d| d.at_reassign && d.how != DropHow::NothingToDrop)
                                && match (self.body.model.boundary_pos(o), self.body.model.boundary_pos(b)) {
                                    (Some(op), Some(bp)) => self.body.model.exec_order.strictly_acyclic_reaches(op, bp),
                                    _ => true,
                                }));
                        if earlier {
                            lines.push(hm::event_dot_owner_drop_at_second_reassign(name, &self.drop_note_for(local)));
                        } else {
                            push_meta(&mut lines, &mut metas,
                                hm::event_dot_owner_drop_at_reassign(name, &self.drop_note_for(local), assigned_none),
                                LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() }));
                        }
                        if can_draw_drop { draw_drop = true; }
                    }
                }
            }
            _ => unreachable!(),
        }
        ds.draw_drop = draw_drop;
        ds.reassign_clause = reassign_clause;
    }

    /// Stage 6a: emits joined-store and post-effect notes, then computes early-exit,
    /// scope-end, exit-end, diverging, panic, and never-return exit flags.
    fn dot_post_effect_and_exit_setup(&self, di: &DotInput<'a>, ds: &mut DotState) -> ExitSetup<'a> {
        let b = di.b;
        let continues = di.continues;
        let leaves_undivided = di.leaves_undivided;
        let name = di.name;
        let n = &di.n;
        let own_key = di.own_key;
        let closure_end = di.closure_end;
        let drop_reassigns = di.drop_reassigns;
        let joined_store = di.joined_store;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let checkpoints = &mut ds.checkpoints;
        // (After the effects' own clauses: none of them says it already.)
        if joined_store && !lines.iter().any(|l| l.contains("after the branches join")) {
            lines.push(format!("The selected branch produces this value. {} holds it after the branches join", styled_name_html(name)));
        }
        // A loan of a part of this place that has a column of its own
        // (`println!`'s `&holder.r` for `holder`) is lent on the part's
        // column. Where this place's own mark gives the loan back (it has a
        // boundary at the loan's end for another reason), the lend is stated
        // here as well, so the release isn't of a loan this column never made.
        // (A reference column's part is behind it, and is said so where
        // its loans end; a part reached through a reference field, `*p.r`,
        // isn't part of the place. Nor on a row several arms share, where
        // the boundary's path, with no effect of its own, can't be named.)
        let shared_row = !b.arms.is_empty() && self.place.boundaries.iter().any(|other| other.row == b.row
            && b.arms.iter().any(|a| other.arms.iter().any(|o| a.branch == o.branch && a.index != o.index)));
        if b.effects.is_empty() && b.at.is_some() && !self.rap.is_ref() && !shared_row {
            use crate::facts::draw_model::EndReason;
            for (_, info) in self.table.loans(self.body.function)
                .filter(|(_, info)| info.issue == b.at && self.body.model.sites.places[self.place.place_ix.0 as usize].typed.iter().any(|p| info.part_of.contains(p)) && info.through.is_none()) {
                // (txp2: not an end only stated here as the lender's
                // containing column, `lender_ends`: its lend is the part's,
                // "b.age is immutably borrowed by println! (part of b's
                // value)", tr3.)
                let released_here = self.place.boundaries.iter().any(|o| o.effects.iter().any(|e| matches!(e, Fx::BorrowEnd | Fx::HoldEnd))
                    && o.ends.iter().filter(|i| !o.lender_ends.contains(i)).any(|&i| self.body.model.ends.get(i).is_some_and(|end| end.loan == info.loan
                        && end.reason == EndReason::LoanEnds && end.lent_columns.contains(name))));
                if !released_here { continue; }
                let mutable = LoanKind::from(info.kind).exclusive();
                events.push(if mutable { "mutable_lend" } else { "static_lend" });
                // (The call as named, when it has a plain name.)
                let by = info.in_macro.as_deref().or(info.to_call.as_deref()).map(|c| c.trim_end_matches("()"))
                    .filter(|c| c.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '_' | ':' | '!')))
                    .map(|c| format!(" by {}", styled_name_html(c))).unwrap_or_default();
                // (The part as the student names it: `holder.r`, the Some
                // payload of `v`; never a MIR downcast.)
                let part = info.projected.as_ref().or(info.payload.as_ref()).map(hm::projected_place_html)
                    .or_else(|| (!info.lender.contains(" as ") && !info.lender.contains("[_]")).then(|| styled_name_html(&info.lender)))
                    .map_or(String::new(), |part| format!(" ({part})"));
                // (F2: a match guard's binding reads the part through this
                // borrow while the guard runs.)
                let line = match &info.guard {
                    Some((binding, test)) if !mutable => with_code_spans(&format!("Part of {n}{part} is immutably borrowed while {} runs: {} refers to it there",
                        test.as_ref().map_or_else(|| "the guard".to_owned(), |t| format!("the guard `{t}`")), styled_name_html(binding))),
                    _ => format!("Part of {n}{part} is {} borrowed{by}", if mutable { "mutably" } else { "immutably" }),
                };
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        // F3 (cn2): a part of an operand moved into a temporary aggregate,
        // `u.0` of `match (s, u)`: where it goes from there, the binding
        // that takes it at runtime or the temporary's drop.
        if b.effects.contains(&Fx::Move) {
            for c in self.body.component_dests.iter().filter(|c| c.part == *name && c.part != c.source
                && b.occurrences.iter().any(|o| o.id.occurrence.at == c.at)) {
                let temp = crate::facts::draw_model::temporary_source_words(&c.what);
                let line = if !c.dests.is_empty() && !c.around && c.dests.len() == 1 {
                    format!("{n} goes into the temporary created by {temp}, and {} takes it from there",
                        c.dests.iter().map(|d| styled_name_html(d)).collect::<Vec<_>>().join(" or "))
                } else if c.residue_line.is_some() {
                    format!("{n} goes into the temporary created by {temp}; no binding takes it, so it is dropped with the temporary")
                } else { continue };
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        // (What the boundary says after its effects, a scope end or an exit,
        // follows them.)
        checkpoints.push((lines.len(), own_key.map(|(x, y, _)| (x, y, 2))));

        let early_exit = continues && (b.structure == "fn_exit" || b.effects.contains(&Fx::ScopeEnd))
            && !b.effects.contains(&Fx::StorageDead)
            || leaves_undivided;
        // Scope identity comes from the fact layer's MIR local and cleanup
        // edges. A declaration sharing a source row with a loop is still
        // outside that loop; source-line containment proves nothing.
        // (Task C: the boundary states the scope ends whose input is its own
        // MIR occurrence (`scope_end_binds`), never the ends of its row.)
        let scope_ends: Vec<_> = self.place.locals.iter().flat_map(|&local|
            self.body.scope_ends.for_place(local, name)).filter(|end| scope_end_binds(self.body, self.place, b, end))
            // (Not an end on a path where the binding's `let` never
            // finished: there it never existed, `Err(_) => continue`.)
            .filter(|end| !self.place.boundaries.iter().any(|u| u.unbound && u.at.is_some_and(|at| end.effect_locations.contains(&at))))
            .collect();
        let exit_ends: Vec<_> = scope_ends.iter().copied().filter(|end| {
            let Some(site) = end.site else { return false };
            !end.optional_unwind
                && (end.inputs.iter().any(|input| matches!(input, crate::facts::ScopeInput::Exit(_)))
                    || self.body.exit_scope_locals.contains_key(&site.source_callsite().with_parent(None)))
                && !(end.unassigned && !end.has_value)
                && self.body.exit_scope_locals.get(&site.source_callsite().with_parent(None))
                    .is_none_or(|locals| !locals.is_disjoint(&self.place.locals))
        }).collect();
        let on_exit_row = self.body.exits.contains_key(&b.row);
        let path_end_only = b.structure == "fn_exit" && b.effects.is_empty()
            && on_exit_row && exit_ends.is_empty();
        // (A scope's own drop, not a reassignment's (`drop_reassigns`), ends
        // the place even on the row that gave it its value: a one-row
        // block, P002.)
        // (Or a path end the model derives for a written exit whose scope
        // ends another terminal of the place states: the exit's own.)
        let exit_path = self.place.locals.iter().flat_map(|&local| self.body.scope_ends.for_place(local, name))
            .any(|end| runs_exit_end(self.body, self.place, b, end)
                || b.structure == "fn_exit" && b.point.is_none() && leaves_scope(self.body, self.place, end)
                    && b.route.as_ref().and_then(|r| r.written).is_some_and(|at| end.site.and_then(|site| self.body.exit_positions.get(&site)) == Some(&at)))
            // (r57k4 C772: the storage end of an exit's leg, beside the
            // exit's own drop on that leg and row (`o?` leaving with `z`
            // maybe assigned): the exit's dot states that scope end, with
            // its path; a bare "z goes out of scope." would say it ends on
            // the path that goes on too.)
            || !b.effects.is_empty() && b.effects.iter().all(|e| *e == Fx::StorageDead) && b.drops.is_empty()
                && self.place.boundaries.iter().any(|o| o.leg == b.leg && o.row == b.row && o.effects.contains(&Fx::Drop)
                    && self.place.locals.iter().flat_map(|&local| self.body.scope_ends.for_place(local, name))
                        .any(|end| runs_exit_end(self.body, self.place, o, end)));
        // (bk1 W1: a path that leaves the function through a call that never
        // returns, `assert_eq!`'s `assert_failed`, folded onto a lane where
        // the place's own scope ends later: that later end, MIR's
        // `StorageDead`, is the place's scope end. The leaving path's
        // cleanup, if any, is the call's own unwind record.)
        // (Only where the row is shared with a path that goes on: the
        // diverging path forks off on this very row, inside the macro. A
        // `panic!` in an arm the student wrote, on a row of its own, is
        // where that path's line ends, and its scope end is said there.)
        let lane_of_b = crate::facts::draw_model::lane_of(&self.place.plan.branches, &b.leg, b.row, true);
        let fork_at = leg_arms(&b.leg).into_iter()
            .filter(|(branch, _)| self.body.model.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(b.row)))
            .find_map(|(branch, _)| self.body.model.branch_forks.get(&branch).copied());
        let diverging_exit = b.structure == "fn_exit" && b.at.is_none()
            && segment_location(b.point).is_some_and(|at| self.body.diverging.contains_key(&at))
            && leg_arms(&b.leg).iter().any(|(branch, _)| self.body.model.branch_rows.get(branch).is_some_and(|(fork, _)| *fork == Some(b.row)))
            && self.place.boundaries.iter().any(|o| {
                let later = match (fork_at, self.body.model.boundary_pos(o)) {
                    (Some(f), Some(op)) => o.row != b.row && self.body.model.exec_order.strictly_can_reach(f, op),
                    _ => o.row > b.row,
                };
                later && o.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
                    && crate::facts::draw_model::lane_of(&self.place.plan.branches, &o.leg, o.row, true) == lane_of_b
            });
        // (D59, lanerev §3.4: the end of the path a panic the program writes
        // leaves an arm by, the place divided there: its line ends at the
        // panic, and what the unwind drops is stated as the panic's, below,
        // as on the undivided place's mark at the call.)
        let panic_exit = (b.structure == "fn_exit" && b.at.is_none() && !b.leg.is_empty()).then(|| segment_location(b.point)).flatten()
            .filter(|at| self.body.diverging.get(at).is_some_and(|(_, panics, checked)| *panics && checked.is_none())
                && !self.cleanup_drops_at(*at).is_empty()
                // (Not where the call has a mark of the place's own on this
                // lane, which states it: a local of the arm the panic is in.)
                && !self.place.boundaries.iter().any(|o| o.at == Some(*at) && o.leg == b.leg));
        // (fubatch3 item 1: the end of a path that leaves the function by a
        // call that never returns, with nothing after it on the place's
        // lane, `never_exit_call`: no scope ends there.)
        let never_exit = (!closure_end && !diverging_exit && panic_exit.is_none() && !early_exit)
            .then(|| never_exit_call(self.body, self.place, b)).flatten();
        let ends = !early_exit && !path_end_only && exit_ends.is_empty() && !exit_path && !diverging_exit && !closure_end && panic_exit.is_none() && never_exit.is_none()
            && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead))
                || b.effects.contains(&Fx::Drop) && !drop_reassigns);
        let _ = (scope_ends, path_end_only, exit_path, diverging_exit);
        ExitSetup {
            early_exit, exit_ends, panic_exit, never_exit, ends,
        }
    }

    /// Stage 6b: emits normal scope-end and drop-at-scope-end clauses when `exit_setup.ends`.
    fn dot_normal_scope_end_clause(&self, di: &DotInput<'a>, ds: &mut DotState, es: &ExitSetup<'a>) {
        let b = di.b;
        let starts = di.starts;
        let before = di.before;
        let name = di.name;
        let n = &di.n;
        let is_temp = di.is_temp;
        let temp_creator = di.temp_creator;
        let before_cell = di.before_cell;
        let scope_end = &di.scope_end;
        let drop_how = di.drop_how;
        let local = di.local;
        let generic_drop = di.generic_drop;
        let proj_moves = &di.proj_moves;
        let projected_move = di.projected_move;
        let moved_here = di.moved_here;
        let ends = es.ends;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let mut draw_drop = ds.draw_drop;
        if ends && !events.iter().any(|e| *e == "owner_drop_at_reassign") {
            let had_own_whole = before.is_some_and(|p| p.init == "own" && !p.partial) || before.is_none() && starts;
            // (A drop elaboration tests a flag at, `drops_if_init`, isn't
            // after a move on every path: a move on this row is on one of
            // its arms, `if c { a } else { b }` on one line. MIR drops a
            // place every path moved out of not at all, `nothing_to_drop`.)
            // (Nor where the drawn state, the borrow checker's, has the
            // place moved but MIR drops it under a flag on this exit: a move
            // only checked code makes, or one on another path, leaves the
            // value here at runtime.)
            let flag_drop = b.effects.contains(&Fx::Drop) && !before.is_some_and(has_value) && b.drops.iter().any(|d|
                d.flag && d.how != DropHow::NothingToDrop && !d.at_reassign && d.route == crate::facts::schema::DropRoute::Normal);
            let moved_here = moved_here && !(b.effects.contains(&Fx::Drop) && drop_how == Some(DropHow::DropsIfInit)) && !flag_drop;
            let dropped_fact = b.effects.contains(&Fx::Drop) && !moved_here && drop_how != Some(DropHow::NothingToDrop);
            let needs_drop = self.value_type(self.column_key().local()).is_some_and(|t| t.needs_drop);
            // A whole move on one arm and a field move on another
            // can both exhaust drop glue, while a Copy field remains
            // initialized on the second arm. Name only what moved.
            let move_reason = || {
                let at = scope_end.as_ref().filter(|e| e.row == b.row).and(b.at);
                self.body.drops.moved_site(local, name, at, self.source_to_panel).unwrap_or_else(|| {
                    if needs_drop && self.body.model.transfer_inventory.iter().any(|i| i.how == "move"
                        && matches!(&i.id.slot, crate::facts::draw_model::EffectSlot::Place(p)
                            if self.column_key().places.iter().any(|root| root != p && root.contains(p)))) {
                        ": any parts needing drop were moved out earlier".to_owned()
                    } else {
                        ": its value was moved out earlier".to_owned()
                    }
                })
            };
            events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });

            let init_here = b.effects.contains(&Fx::Init) || events.iter().any(|e| matches!(*e, "acquire" | "init_ref_param"));
            // The scope end this mark states: its occurrence's, or for a
            // structural boundary with no MIR location (a path end), the
            // place's one normal scope end on this row.
            let row_end = scope_end.clone().or_else(|| b.at.is_none().then(|| {
                let ends: Vec<_> = self.place.locals.iter().flat_map(|&l| self.body.scope_ends.for_place(l, name))
                    .filter(|e| e.row == b.row && e.inputs.iter().any(|i| matches!(i, crate::facts::ScopeInput::Normal { .. }))).collect();
                (ends.len() == 1).then(|| ends[0].clone())
            }).flatten());
            // (Or the place gets its value on this row and loses it here, an
            // arm's binding dropped where its arm ends on its own row.)
            let can_draw_drop = before.is_some_and(|p| p.init == "own" && !p.partial)
                || before.is_none_or(|p| !has_value(p)) && starts && proj_moves.is_empty()
                    && (init_here || self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.effects.contains(&Fx::Init)));
            // (A path end with no MIR location whose one scope end another
            // boundary of this place on the same row and leg is the MIR
            // occurrence of, a parameter's drop at the function's end: that
            // boundary states it, with what it knows of the place there.)
            // (Item 5: a scope end MIR has only on blocks that never run,
            // the normal end of a body an always-taken `return` leaves
            // first, is the checked path's: said so. The exit's dot states
            // the scope end that runs.)
            let scope_lines_from = lines.len();
            let checked_only_end = match b.at {
                Some(at) => self.body.dead_blocks.contains(&at.block),
                // (A path end with no MIR location: the body's normal end,
                // where it never runs.)
                None => self.body.normal_end_dead && b.structure == "fn_exit"
                    && b.route.as_ref().is_some_and(|r| r.written.is_none() && r.kind.is_none() && r.leaves_fn),
            };
            // (Only where its own account is that the place was moved out:
            // the boundary with the occurrence names where.)
            let restated = b.at.is_none() && scope_end.is_none() && row_end.as_ref().is_some_and(|end| self.place.boundaries.iter().any(|o|
                o.leg == b.leg && o.row == b.row && o.at.is_some_and(|at| end.inputs.iter().any(|i|
                    matches!(i, crate::facts::ScopeInput::Normal { effect, .. } if effect.at == at)))
                    && o.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead))
                    && !o.drops.iter().any(|d| d.at_reassign) && !o.reassigned_value));
            // (bkfix3, m_15: a field's resource is dropped as part of the
            // binding it is in, one drop with it, not a second one after it.)
            let part_of = if is_temp || temp_creator.is_some() { None } else { self.binding_of_field() };
            let base = hm::scope_end_lead(name, temp_creator, false);
            let bare_scope = || {
                let mut meta = LineMeta { bare_temp_scope: is_temp, ..Default::default() };
                if !is_temp && temp_creator.is_none() {
                    meta.kind = StmtKind::GoesOutOfScope { holder: name.clone() };
                    if let (Some(reg), Some(l)) = (&self.body.claims, self.column_key().local()) {
                        if self.column_key().places.iter().all(|p| p.projection.is_empty()) {
                            meta.tokens.push(reg.dot(
                                &self.body.model,
                                b,
                                l,
                                ClaimTemplate::ScopeEnd,
                                &styled_name_html(name),
                                &b.leg,
                                path_qualifier(self.body, &b.leg).map(|q| render_qualifiers_head(&[q])),
                            ));
                        }
                    }
                }
                meta
            };
            if self.rap.is_static() {
                lines.push(hm::event_dot_static(name));
            } else if self.rap.is_ref() {
                push_meta(lines, metas, base, bare_scope());
            } else if self.table.is_box(self.body.function, self.column_key().places) && (projected_move
                || before_cell.is_some_and(|c| c.parts.as_ref().is_some_and(|p| p.moved.contains(&format!("*{name}"))))
                || proj_moves.iter().any(|(f, _, _, _, _)| f.to_plain() == format!("*{name}"))
                || self.body.model.arrow_records.iter().any(|r| arrow_row(&r.arrow) == b.row
                    && matches!(&r.arrow, Arrow::Move { from, .. } | Arrow::Return { from, .. } if self.body.model.endpoint_is(from, self.place) || self.body.model.endpoint_is_deref_of(from, self.place))
                    && self.body.model.source_is_part(r, self.column_key().places) == Some(true))) {
                // (Its contents left, earlier or on this row, `return *b;`:
                // the Box itself wasn't moved, and its allocation is freed
                // here, F024.)
                // (txfix18 C078: a Box of a zero-sized value allocates
                // nothing: its layout, as the scope end's own drop line.)
                lines.push(hm::event_dot_box_contents_moved_go_out_of_scope(&base,
                    self.table.box_allocates(self.body.function, self.column_key().places)));
                // (rtfix1 F12: this states the Box's scope end, all of it:
                // nothing of its contents is left to drop. Its scope note,
                // "the initialized parts remaining in b are dropped here",
                // would say parts remain.)
                self.state_box_scope_end(b, name, row_end.as_ref());
                // (lfJ, K15/D42: its allocation is freed here, a drop of the
                // partly moved Box, so its mark shows it, as below.)
                if dropped_fact && (can_draw_drop || before.is_some_and(|p| p.init == "partly")) { draw_drop = true; }
            // An array some elements of which were moved out (the scope
            // end's `ScopeArray`): what each element still drops. (Whether
            // a maybe-moved element still holds its value is a drop flag's
            // to decide: "only if it still holds it".)
            } else if let Some((_, parts)) = row_end.clone().filter(|e| e.array.is_some())
                // (A column several bindings share has no one local: the
                // end whose normal input is this boundary's occurrence.)
                .or_else(|| b.at.and_then(|at| self.place.locals.iter().flat_map(|&l| self.body.scope_ends.for_place(l, name))
                    .find(|e| e.array.is_some() && e.inputs.iter().any(|i| matches!(i, crate::facts::ScopeInput::Normal { effect, .. } if effect.at == at)))
                    .cloned()))
                .and_then(|e| e.array.clone().map(|a| (e, a))).filter(|_| needs_drop) {
                let parts = &parts;
                let drops = !parts.conditional.is_empty() || !parts.left.is_empty();
                lines.push(if !parts.empty_payload.is_empty() {
                    hm::array_payload_scope_drop(format!("{base}."), parts)
                } else if drops {
                    hm::event_dot_struct_partial_go_out_of_scope(&base, &parts.moved, &parts.conditional, &parts.left, false, false, true, None)
                } else {
                    format!("{base}{}", hm::event_dot_no_resource_dropped_suffix())
                });
                // (The scope note still says the initialized parts remaining
                // are dropped: these clauses name which.)
                // (lfJ, K15/D42: a partly moved array's remaining elements
                // dropped here are a drop its mark shows, as for a struct.)
                if drops && dropped_fact && (can_draw_drop || before.is_some_and(|p| p.init == "partly")) { draw_drop = true; }
            // Every payload the place still had was moved out on each path
            // that reaches here (the scope end's refined effect is empty).
            } else if let Some(split) = row_end.as_ref().filter(|e| e.effect == crate::facts::ScopeDrop::Empty && e.has_value && needs_drop)
                .and(local).and_then(|l| self.table.partial_drop(self.body.function, self.column_key().places, b.row, l, None)).filter(|p| p.drops_resource || p.empty_product) {
                // A data-less variant can reach this same scope end. In
                // that case explain the missing payload. Otherwise a
                // remaining Copy field still exists, but has no destructor.
                let effect = if split.variant_drops.iter().any(|v| matches!(v.payload, crate::facts::VariantPayload::Empty)) {
                    Clause::tagged("No payload remains to drop.", ClauseTag::NoPayloadRemains)
                } else {
                    Clause::tagged("No resource is dropped.", ClauseTag::NoResourceDropped)
                };
                let mut clauses = vec![Clause::new(base.clone()), effect];
                if split.variant_drops.iter().any(|v| v.variant == "None" && matches!(v.payload, crate::facts::VariantPayload::Empty)) {
                    clauses.push(Clause::new("None carries no payload."));
                }
                let text = render_clauses(&clauses);
                push_meta(lines, metas, text, LineMeta { clauses, ..Default::default() });
                if let Some(end) = &row_end { self.stated_ends.borrow_mut().push(end.clone()); }
            } else if drop_how == Some(DropHow::NothingToDrop) && needs_drop {
                let reason = if scope_end.as_ref().is_some_and(|e| e.moved) || moved_here || before.is_some_and(|p| p.init == "moved") {
                    let moved = move_reason();
                    // (txfix15 C083: moved out on some paths that run and never
                    // assigned on others, `if c { s = ..; drop(s); }`: "its
                    // value was moved out" alone is false where c is false.)
                    if !moved_here && scope_end.as_ref().is_some_and(|e| e.moved && e.unassigned) {
                        format!(": on some paths {}, and on the others {} was never assigned a value", moved.trim_start_matches(": "), styled_name_html(name))
                    } else {
                        moved
                    }
                } else if scope_end.as_ref().is_some_and(|e| e.unassigned) {
                    ": it is unassigned on this path".to_owned()
                } else {
                    ": no initialized payload remains on this path".to_owned()
                };
                // Only name a flag on this scope's own drop. Other
                // exits can share a drop but supply different states.
                let flag_note = scope_end.as_ref().filter(|e| e.flag && e.effect == crate::facts::ScopeDrop::Empty && !e.has_value
                        && e.site.is_none() && !e.inputs.is_empty() && e.inputs.iter().all(|i| matches!(i, crate::facts::ScopeInput::Normal { .. })))
                    .map(|_| format!(" Rust checks a drop flag to see whether {} is initialized.", styled_name_html(name)))
                    .unwrap_or_default();
                if let Some(split) = local.and_then(|l| self.table.partial_drop(self.body.function, self.column_key().places, b.row, l, None)).filter(|p| !p.drops_resource) {
                    let clauses = hm::event_dot_partial_scope_drop_clauses(name, &base, ClauseTag::Normal, split, self.rap.drops_nothing(), self.boxed_allocation());
                    let text = render_clauses(&clauses);
                    push_meta(lines, metas, text, LineMeta { clauses, ..Default::default() });
                    // (rtfix1 F12: a Box with nothing left to drop states its
                    // scope end here, its allocation included: not again as
                    // "the initialized parts remaining in b are dropped".)
                    if self.boxed_allocation().is_some() {
                        self.state_box_scope_end(b, name, row_end.as_ref());
                    }
                } else if !restated {
                    let tag = if reason.is_empty() { ClauseTag::NoResourceDropped } else { ClauseTag::Normal };
                    let clauses = vec![
                        Clause::new(base.clone()),
                        Clause::tagged(format!("No resource is dropped{reason}.{flag_note}"), tag),
                    ];
                    let text = format!("{base}. No resource is dropped{reason}.{flag_note}");
                    push_meta(lines, metas, text, LineMeta { clauses, ..Default::default() });
                }
            } else if generic_drop && dropped_fact {
                let held = match drop_how {
                    Some(DropHow::DropsRest) => "Any initialized part remaining here",
                    Some(DropHow::DropsIfInit) => "Any value still held here",
                    _ => "Its value",
                };
                let flag = if drop_how == Some(DropHow::DropsIfInit) { " A runtime drop flag allows the drop only if a value remains initialized." } else { "" };
                let note = self.drop_note_for(local);
                lines.push(format!("{base}. {held}{} is dropped{} here if its concrete type needs drop.{flag}", note.holds, note.after));
                if can_draw_drop { draw_drop = true; }
            // (needs_drop without a resource proof: a trait object or an
            // unresolved alias may hold a no-drop value, G2.)
            } else if dropped_fact && needs_drop && self.rap.drops_nothing() && before.is_some_and(has_value) {
                let condition = if before.is_some_and(|p| p.init == "maybe") { " if it is initialized (a runtime drop flag decides)" } else { "" };
                lines.push(format!("{base}. Its value is dropped{condition}; any drop glue for its type runs here"));
                if can_draw_drop { draw_drop = true; }
            } else if self.rap.is_closure() {
                let captures = self.table.closure_captures(self.body.function, self.column_key().places).unwrap_or(0);
                if captures > 0 && dropped_fact && before.is_some_and(|p| p.init == "maybe") {
                    let mut meta=LineMeta::default();
                    let restored=local.and_then(|l|self.body.flow.restored(l));
                    let conditional=local.filter(|&l|self.body.flow.only_initialized(l));
                    let mut text=hm::event_dot_closure_go_out_of_scope_maybe_moved(&base,name,captures,false,restored.is_none() && conditional.is_none());
                    if let Some(l)=conditional {
                        text.push_str(" The binding is empty on the path that skips its initialization.");
                        if let Some(reg)=&self.body.claims {
                            meta.tokens.push(reg.flow(&self.body.model,FlowClaim::ClosureInit{local:l.index()},
                                l,self.body.flow.defs(l).filter(|a|self.body.flow.is_closure(*a)),n.clone(),&b.leg));
                        }
                    }
                    if let (Some(restore),Some(l))=(restored,local) {
                        text.push_str(" A move out of this binding can be followed by a move back into it.");
                        if let Some(reg)=&self.body.claims {
                            meta.tokens.push(reg.flow(&self.body.model, FlowClaim::Moved{from:PlaceId::local(l),to:Some(l.index()),part:false,callee:None},
                                l,[restore],String::new(),&b.leg));
                        }
                    }
                    // The trailing scope note is a separate clause. Keep
                    // this transfer token on its own text during the merge.
                    if restored.is_some() || conditional.is_some() {
                        let mut clause=Clause::new(text.clone());
                        clause.tokens.0=std::mem::take(&mut meta.tokens);
                        meta.clauses.push(clause);
                    }
                    push_meta(lines,metas,text,meta);
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && dropped_fact && (had_own_whole || init_here && proj_moves.is_empty()) {
                    lines.push(hm::event_dot_closure_go_out_of_scope(&base, captures));
                    if can_draw_drop { draw_drop = true; }
                } else if captures > 0 && (moved_here || before.is_some_and(|p| p.init == "moved")) {
                    if !restated {
                        let moved = move_reason();
                        let tag = if moved.is_empty() { ClauseTag::NoResourceDropped } else { ClauseTag::Normal };
                        let clauses = vec![
                            Clause::new(base.clone()),
                            Clause::tagged(format!("No resource is dropped{moved}."), tag),
                        ];
                        push_meta(lines, metas, format!("{base}. No resource is dropped{moved}."), LineMeta { clauses, ..Default::default() });
                    }
                } else {
                    push_meta(lines, metas, base, bare_scope());
                }
            } else if let Some(split) = local.filter(|_| drop_how != Some(DropHow::Drops)).and_then(|l| self.table.partial_drop(self.body.function, self.column_key().places, b.row, l, None)) {
                let clauses = hm::event_dot_partial_scope_drop_clauses(
                    name, &base, ClauseTag::Normal, split, self.rap.drops_nothing(), self.boxed_allocation(),
                );
                let text = render_clauses(&clauses);
                push_meta(lines, metas, text, LineMeta { clauses, ..Default::default() });
                // (rtfix1 F12: a Box whose moved-out parts were the only
                // ones that need drop, `..*boxed` taking `name` and leaving
                // Copy fields: this states its scope end, "no field is
                // dropped", and its allocation; the scope note's "the
                // initialized parts remaining in boxed are dropped here"
                // would say otherwise.)
                if self.boxed_allocation().is_some() && !split.drops_resource {
                    self.state_box_scope_end(b, name, row_end.as_ref());
                }
                // (D42: a partly moved place whose remaining parts are
                // dropped here, `user1` after `..user1` took `username`: the
                // split proves a resource is dropped, so its mark shows it,
                // as rv3 drew it. Its line, partly moved, reaches the dot.)
                let partly_owned = before.is_some_and(|p| p.init == "partly");
                if split.drops_resource && dropped_fact && (can_draw_drop || partly_owned) {
                    draw_drop = true;
                }
            // (A place only the borrow checker sees as maybe-moved, through a
            // path that never runs (`(x, _) | (_, x)`), whose drop needs no
            // runtime flag: its drop is definite.)
            } else if dropped_fact && (drop_how == Some(DropHow::DropsIfInit) || before.is_some_and(|p| p.init == "maybe") && drop_how != Some(DropHow::Drops) || flag_drop) {
                let flag = if drop_how == Some(DropHow::DropsIfInit) || flag_drop { "; a runtime drop flag allows the drop only if a value remains initialized" } else { "" };
                let note = self.drop_note_for(local);
                // (r57k4 C307: a Box whose contents were moved out on every
                // path that still holds it, `let _s = *b;` then `if c { b =
                // Box::new(..); drop(b); }`: no path reaches here with its
                // contents, so never "(including the String it holds)";
                // what may be left is the emptied Box's allocation.)
                if self.table.is_box(self.body.function, self.column_key().places)
                    && scope_end.as_ref().is_some_and(|e| e.payload_moved && e.box_contents_need_drop.is_some()) {
                    let hedge = hm::box_allocation_hedge(self.table.box_allocates(self.body.function, self.column_key().places));
                    lines.push(format!("{base}. Its contents were moved out earlier, so the Box doesn't drop them; if {} still holds the Box (a runtime drop flag decides), only its heap allocation{hedge} is freed.", styled_name_html(name)));
                } else {
                    let text = format!("{base}. Any initialized resource{} still held here is dropped{}{flag}.", note.holds, note.after);
                    let mut meta = LineMeta::default();
                    // The parent's aggregate Drop and its per-field
                    // facts can share a boundary. Bind the exact place
                    // at this occurrence, not just any of the effects.
                    if let (Some(at), [p]) = (b.at, self.column_key().places) {
                        if b.drops.iter().any(|d| !d.at_reassign && d.occurrence.at == at
                            && d.route == crate::facts::schema::DropRoute::Normal
                            && d.place.as_ref() == Some(p) && d.flag) {
                            if let Some(fields) = text_claims::Binding::fields(p) {
                                meta.tokens.push(text_claims::Binding::Drop(at, fields).token(self.body, p.local, name));
                            }
                        }
                    }
                    push_meta(lines, metas, text, meta);
                }
                // Only set the drop triangle when a stroke reaches this dot or the wording
                // names a runtime drop flag (matching `drop-without-value`'s rule).
                if can_draw_drop { draw_drop = true; }
            } else if dropped_fact && (had_own_whole || init_here && proj_moves.is_empty()
                || drop_how == Some(DropHow::Drops) && !flag_drop && before.is_some_and(|p| p.init == "maybe")) {
                // (Drop elaboration tests a runtime flag at this drop: the
                // borrow checker also considers a path that moved it.)
                let flagged = b.at.is_some_and(|at| self.body.model.drop_records.iter().any(|d| d.route == crate::facts::schema::DropRoute::Normal
                    && d.flag && d.how == DropHow::Drops && d.id.occurrence.at == at && self.place.locals.contains(&d.place.local)
                    && self.column_key().places.contains(&d.place)));
                let flag = if flagged { " Rust tracks this with a runtime drop flag." } else { "" };
                if self.rap.holds_borrow() {
                    lines.push(format!("{base}{}{flag}", hm::event_dot_holder_drop_suffix(self.rap.holds_value())));
                } else {
                    let text = if let Some(parent) = &part_of {
                        format!("{base}. Its {} is dropped as part of {}{}.{flag}", noun(self.rap), styled_name_html(parent), self.drop_note_for(local).as_suffix())
                    } else if self.rap.holds_value() {
                        format!("{base}. Its value is dropped{}.{flag}", self.drop_note_for(local).as_suffix())
                    } else {
                        format!("{base}{}{flag}", hm::event_dot_resource_dropped_suffix(&self.drop_note_for(local)))
                    };
                    let mut meta = LineMeta::default();
                    if let ([d], [p]) = (b.drops.as_slice(), self.column_key().places) {
                        if !d.at_reassign && d.route == crate::facts::schema::DropRoute::Normal
                            && d.place.as_ref() == Some(&PlaceId::local(p.local)) && !d.flag {
                            if let Some(fields) = text_claims::Binding::fields(p) {
                                meta.tokens.push(text_claims::Binding::Drop(d.occurrence.at, fields).token(self.body, p.local, name));
                            }
                        }
                    }
                    push_meta(lines, metas, text, meta);
                }
                if self.table.is_box(self.body.function, self.column_key().places) {
                    let hedge = hm::box_allocation_hedge(self.table.box_allocates(self.body.function, self.column_key().places));
                    lines.push(format!("The Box's heap allocation{hedge} is freed here"));
                }
                if can_draw_drop { draw_drop = true; }
                // (Maybe-moved only on a checked path that never runs: this
                // dot states the definite drop; its stroke stays the borrow
                // checker's maybe, so no triangle.)
                if drop_how == Some(DropHow::Drops) && !flag_drop && before.is_some_and(|p| p.init == "maybe") {
                    if let Some(end) = &row_end { self.stated_ends.borrow_mut().push(end.clone()); }
                }
            } else {
                // (a recorded move wins over the row's pre-binding Unassigned
                // state: a same-row binding then move is not "never assigned")
                // (With no drop glue in its MIR type, nothing would be
                // dropped anyway; the move is still why it holds nothing. A
                // Copy value is never moved out.)
                // (Only this boundary's actual MIR input can prove that no
                // value was assigned: an earlier ancestor cell can predate
                // the initialization.)
                let unassigned_at_end = b.at.and_then(|at| self.table.row_plan_cell(
                    self.body.function, self.column_key(), SegmentPoint::Before(at)))
                    .is_some_and(|obs| obs.cell.is_ok_and(|c| c.init == Init::Unassigned));
                if (moved_here || before.is_some_and(|p| p.init == "moved")) && (needs_drop || !self.rap.is_copy_owner()) {
                    if restated { /* stated by the located boundary */ } else {
                        let reason = move_reason();
                        if needs_drop {
                            let tag = if reason.is_empty() { ClauseTag::NoResourceDropped } else { ClauseTag::Normal };
                            let clauses = vec![
                                Clause::new(base.clone()),
                                Clause::tagged(format!("No resource is dropped{reason}."), tag),
                            ];
                            push_meta(lines, metas, format!("{base}. No resource is dropped{reason}."), LineMeta { clauses, ..Default::default() });
                        } else {
                            lines.push(format!("{base}. Nothing is dropped{reason}."));
                        }
                    }
                } else if needs_drop && !init_here && unassigned_at_end
                    && before_cell.is_some_and(|c| c.init == Init::Unassigned) {
                    lines.push(format!("{base}. No resource is dropped: {n} was never assigned a value."));
                } else {
                    push_meta(lines, metas, base, bare_scope());
                }
            }
            // A while-let chain can bind a variable, then fail a
            // later test before entering the loop body. Its break
            // exit and condition-false exit are alternatives.
            if local.is_some_and(|l| self.body.loop_notes.iter().any(|lp| lp.declared.contains(&l)
                && lp.end == b.row && lp.at_most_once
                && self.place.boundaries.iter().any(|init| init.row == lp.head && init.effects.contains(&Fx::Init))
                && b.leg.0.iter().any(|(branch, arm)| {
                    self.body.branches.get(branch).is_some_and(|(fork, _)| *fork == Some(lp.head))
                        && self.place.boundaries.iter().any(|other| other.effects.contains(&Fx::ScopeEnd)
                            && other.leg.0.iter().any(|(br, a)| br == branch && a != arm)
                            && self.body.exits.get(&other.row).is_some_and(|e| e.contains(&Exit::BreakLoop)))
                }))) {
                metas.resize(lines.len(), LineMeta::default());
                for meta in &mut metas[scope_lines_from..] {
                    let q = format!("If the loop test fails after binding {n}");
                    meta.qualifiers.push(PathQualifier::phrase(q.clone(), q, true));
                }
            }
            // A moved value can still have an unconditional end of
            // storage. Claim just the lead clause, never a reason for
            // dropping (or not dropping) the previous value.
            if let (Some(at), [p], Some(_)) = (b.at, self.column_key().places, &self.body.claims) {
                if let Some(path) = text_claims::Binding::fields(p) {
                    let lead = hm::scope_end_lead(name, None, false);
                    for i in scope_lines_from..lines.len() {
                        let clause = metas.get(i).and_then(|m| m.clauses.first());
                        if clause.map_or(!path.is_empty() && lines[i] == lead, |c| c.text == lead) {
                            metas.resize_with(metas.len().max(i + 1), LineMeta::default);
                            metas[i].loan_token(text_claims::Binding::Scope(at, path.clone()).token(self.body, p.local, name));
                        }
                    }
                }
            }
            if checked_only_end {
                metas.resize(lines.len(), LineMeta::default());
                for (line, meta) in lines[scope_lines_from..].iter_mut().zip(&mut metas[scope_lines_from..]) {
                    if !meta.clauses.is_empty() {
                        meta.clauses[0].text = format!("On the path only the borrow checker checks, which never runs: {}", lower_first(&meta.clauses[0].text));
                    }
                    *line = format!("On the path only the borrow checker checks, which never runs: {}", lower_first(line));
                    meta.kind = StmtKind::Plain;
                }
            } else if b.structure == "cleanup" && !b.drops.is_empty() && b.drops.iter().all(|d| d.occurrence.exit.is_some()) {
                // (Item 9: a cleanup only an exit on this row runs, `let …
                // else { return; }`'s: its scope end is that exit's, said so.)
                if let Some([exit]) = self.body.exits.get(&b.row).map(Vec::as_slice) {
                    let cond = self.body.exit_condition(*exit, b.row, None, b.row, &self.boundary_locals(b));
                    let is_return_cond = matches!(exit, Exit::Return);
                    metas.resize(lines.len(), LineMeta::default());
                    for (line, meta) in lines[scope_lines_from..].iter_mut().zip(&mut metas[scope_lines_from..]) {
                        if draw_drop { meta.states_drop = true; }
                        if meta.qualifiers.is_empty() && !line.starts_with("If ") && !line.starts_with("On ") {
                            if is_return_cond {
                                // (lv2 item 3: none on a sole `return`.)
                                if !self.body.vacuous_exit(Exit::Return) { meta.qualifiers.push(PathQualifier::phrase(cond.text.clone(), cond.text.clone(), true)); }
                            } else {
                                if !meta.clauses.is_empty() {
                                    meta.clauses[0].text = format!("{}, {}", cond.text, lower_first(&meta.clauses[0].text));
                                }
                                *line = format!("{}, {}", cond.text, lower_first(line));
                                meta.kind = StmtKind::Plain;
                                if cond.loop_exit.is_some() {
                                    meta.loop_exit = cond.loop_exit;
                                    meta.exit_core = Some(line.clone());
                                }
                            }
                        }
                    }
                }
            }
            if draw_drop {
                metas.resize(lines.len(), LineMeta::default());
                for meta in &mut metas[scope_lines_from..] { meta.states_drop = true; }
            }
                    // R12 (lfP): a call that ends the process, `process::exit` /
            // `abort`, ends no scope: it runs no destructor and never
            // unwinds, so nothing in scope is dropped there or later.
            if let Some(call) = process_exit_at(self.body, b) {
                lines.truncate(scope_lines_from);
                metas.truncate(scope_lines_from);
                lines.push(if needs_drop && can_draw_drop {
                    format!("`{call}` ends the program here without running any destructor, so {n}'s resource is never dropped")
                } else {
                    format!("`{call}` ends the program here. {n} holds no resource to drop")
                });
            }
}
        // Render any `Note` annotations recorded for this place on `b.row`
        // (`TiedParamNote`, `ReslicedInPlace`, `DeadElseNote`, `DeadLoanNote`,
        // `ChainFail*`, `LoopMaybeInit`, `LoopExitKept`).
        ds.draw_drop = draw_drop;
    }

    /// Stage 7: renders `Note` annotations, part moves out, unexplained-selection
    /// fallbacks, `?`-exit conditions, and temporary exit drops, returning `temporary_exit`.
    fn dot_parts_and_exit_notes(&self, di: &DotInput<'a>, ds: &mut DotState, es: &ExitSetup<'a>) -> bool {
        let b = di.b;
        let exit_continues = di.exit_continues;
        let name = di.name;
        let n = &di.n;
        let res = di.res;
        let before_cell = di.before_cell;
        let after_cell = di.after_cell;
        let exit_cond = &di.exit_cond;
        let early_exit = es.early_exit;
        let events = &mut ds.events;
        let mut lines = &mut ds.lines;
        let mut metas = &mut ds.metas;
        let path_placed = &ds.path_placed;
        let mut draw_drop = ds.draw_drop;
        // (geoM: a `break`'s jump mark and a merge join state their own
        // path and merged state; the row's notes stay on the row's other marks.)
        let own_account = b.structure == "break_jump" || b.merge;
        // (txfix25 C022/C038: a note on what a let chain that turns out
        // false leaves for its `else` isn't said on a mark of that `if`'s
        // body, its first arm, which runs only where the chain held.)
        // (A row strictly inside that arm's own rows, `arm_rows`: not the
        // condition's rows, a later part of a chain over several lines
        // included, nor the `} else {` row.)
        let in_body = |ann: &BodyAnnotation| self.body.model.arm_rows.get(&(crate::facts::draw_model::branch_key(ann.hir), 0))
            .is_some_and(|&(first, last)| first < b.row && b.row < last);
        for ann in self.annotations(b.row, AnnKind::Note).into_iter().filter(|_| !own_account) {
            for ing in &ann.ingredients {
                if let Ingredient::Note(note) = ing {
                    if matches!(note, BodyNote::ChainFailUse { path: crate::svg_generator::data::FailPath::Else, .. }
                        | BodyNote::ChainFailAssign { path: crate::svg_generator::data::FailPath::Else, .. }) && in_body(ann) { continue; }
                    // (txfix29 C023: the assignment's "so here *r holds either
                    // its previous resource or the new one" isn't said on a
                    // mark above the row it is recorded on, the end of the
                    // `if`'s body, where the `else` starts, other than the
                    // fork where the paths part: the assignment and what reads
                    // its new value on the condition's row, `if let Some(a) =
                    // y && { *r = a; r.len() > 3 }`, where *r was assigned.
                    // On one line, the condition's row is that row.)
                    if matches!(note, BodyNote::ChainFailAssign { path: crate::svg_generator::data::FailPath::Else, .. })
                        && b.row < ann.line && b.structure != "fork" { continue; }
                    // The note belongs to the actual write. A single
                    // displayed row can contain both switch successors.
                    if let BodyNote::DeadLoan { write, .. } = note {
                        if self.place.boundaries.iter().any(|o| o.at == Some(*write) && o.leg != b.leg)
                            && !self.place.boundaries.iter().any(|o| o.at == Some(*write) && o.leg == b.leg) { continue; }
                    }
                    if let Some(text) = note_annotation_text(note, self.rap) {
                        let mut text = examples::chain(self.body, self.table, self.place, note).unwrap_or(text);
                        if let BodyNote::ChainFailUse { uses, path: crate::svg_generator::data::FailPath::Else, .. } = note {
                            if b.leg.0.len() > 1 && uses.iter().any(|u| u.binding) {
                                text = text.replace("During the condition,", "During the let-chain condition,")
                                    .replace("If the condition fails,", "If that let-chain fails,");
                            }
                        }
                        if !lines.contains(&text) {
                            // (txfix23 C030: a note on what happens where this
                            // row's condition turns out false.)
                            let fail_path_note = matches!(note, BodyNote::ChainFailUse { path: crate::svg_generator::data::FailPath::NoElse | crate::svg_generator::data::FailPath::Else, .. }
                                | BodyNote::ChainFailAssign { path: crate::svg_generator::data::FailPath::NoElse | crate::svg_generator::data::FailPath::Else, .. });
                            let mut meta = LineMeta { trailing_note: matches!(note, BodyNote::DeadLoan { .. }), fail_path_note, ..Default::default() };
                            if let Some(reg) = &self.body.claims {
                                match note {
                                    BodyNote::DeadLoan { loan, holder, write, borrower, .. } => {
                                        meta.loan_token(reg.already_over(&self.body.model, b, *loan, *holder, *write, borrower));
                                    }
                                    BodyNote::ChainFailUse { loans, .. } => {
                                        for &k in loans {
                                            if let Some(l) = self.table.loan(self.body.function, k).and_then(|i| i.lender_local) {
                                                meta.loan_token(reg.loan(&self.body.model, b, None, k, BorrowClaim::ChainOrigin, l, n));
                                            }
                                        }
                                    }
                                    _ => {}
                                }
                            }
                            push_meta(lines, metas, text, meta);
                        }
                    }
                }
            }
        }
        let parts = self.part_moved_out(b);
        if !parts.is_empty() { events.push(if exit_cond.is_some() { "exit_path_move" } else { "move" }); }
        // (COPY.R1/R3: a Copy field the same statement copies out, `..user1`'s
        // `user1.active`: copied, not moved; the place keeps it.)
        if !parts.is_empty() {
            let at = b.at;
            for r in self.body.model.arrow_records.iter().filter(|r| at.is_some() && r.at == at) {
                let Arrow::Copy { from, to, .. } = &r.arrow else { continue };
                if !from.place().is_some_and(|p| self.column_key().places.iter().any(|parent| parent != p && parent.contains(p)
                    && matches!(p.projection.get(parent.projection.len()), Some(crate::facts::schema::EndProjection::Field(_))))) { continue; }
                let Some(to) = endpoint_destination(&self.body.model, to) else { continue };
                let line = format!("{}'s value is copied into {}; {n} still holds it", styled_name_html(self.body.model.endpoint_wording(from)), styled_name_html(&to));
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        for (part, to) in parts {
            // (On a leaving arm's exit path its clause is conditioned below,
            // as a whole move's is.)
            let part = part.map(|p| format!("Part of {n}'s {res} ({})", p.to_html()))
                .unwrap_or_else(|| format!("Part of {n}'s {res}"));
            let line = match to {
                Some(to) => format!("{part} is moved {to}"),
                None => format!("{part} is moved out"),
            };
            let mut meta = LineMeta::default();
            if let (Some(at), [p]) = (b.at, self.column_key().places) {
                if p.projection.is_empty() {
                    meta.tokens.push(text_claims::Binding::Consume(at).token(self.body, p.local, name));
                }
            }
            push_meta(lines, metas, self.with_move_condition(b, name, line), meta);
        }
        // An aggregate's fields receive their call results at its MIR store,
        // even when the calls appear on other rows of a multiline literal.
        // Anchor to that exact assignment; never search adjacent source rows.
        // (A macro's result has no arrow (`let v = vec![1];`, T2): its
        // bind states where the value comes from on its own row too.)
        if let Some(at) = b.at {
            for r in &self.body.model.arrow_records {
                let macro_result = r.from_call.as_deref().is_some_and(|c| c.ends_with('!'));
                if r.result_store.as_ref() != Some(&at) || arrow_row(&r.arrow) == b.row && !macro_result { continue; }
                let Arrow::Move { to, .. } = &r.arrow else { continue };
                if !self.body.model.endpoint_is(to, self.place) || r.from_protocol.is_some() || r.staged_branch_result { continue; }
                // (One receipt clause per transfer: tr1's transport states
                // this one on this column's mark, with its path. A staged
                // transport, with no column, is the call row's note, and
                // this mark the store's.)
                if self.body.model.transfers.iter().any(|t| t.how == "receipt" && !t.column.is_empty() && t.producer.is_some() && t.producer == r.at
                    && t.proof.final_at == r.result_store && self.place.locals.contains(&t.local)) { continue; }
                if let Some(call) = &r.from_call {
                    // (S2: stored before the binding's `let` finishes, the
                    // result is the initializer's value, not yet the binding's,
                    // as the transport's own `staged` says.)
                    // (rtfix1 F13: a result stored in a part of the column's
                    // value, `Some(String::from("hi"))`, is that part's: the
                    // column holds the `Some`, not the String. Not again where
                    // a line already moves it there.)
                    let receiver = if r.staged_binding.is_some() { format!("the value being prepared for {n}") }
                        else if let Some(part) = &r.destination_part {
                            let moved_there = format!(" to {}", part.to_plain());
                            if lines.iter().any(|l| strip_html_spans(l).trim_end_matches('.').ends_with(&moved_there)) { continue; }
                            part.to_html()
                        } else { n.clone() };
                    let call = r.producer_at().and_then(|at| self.body.model.written_calls.get(at)).unwrap_or(call);
                    lines.push(format!("{receiver} receives {}", crate::facts::draw_model::result_words(call, &|n: &str| styled_name_html(n))));
                }
            }
            for receipt in &self.body.model.payload_borrows {
                if receipt.at == at && &receipt.column == name
                    && self.body.model.payload_borrows.iter().filter(|r| r.column == receipt.column).all(|r| r.label == receipt.label)
                {
                    let kind = if receipt.mutable { "mutably" } else { "immutably" };
                    push_meta(&mut lines, &mut metas,
                        format!("{n} {kind} borrows {}", receipt.label.to_html()),
                        LineMeta::kind(StmtKind::RefBorrows { holder: name.clone(), mutable: receipt.mutable, target_plain: crate::expr_visitor_utils::display_text(&receipt.label.to_plain()), generic: false }));
                }
            }
        }
        if b.selection == Selection::Unexplained && b.effects.is_empty() {
            // (A part's access changes with the place that contains it: say
            // which, and what happens to it on this line. The unexplained
            // clause alone gives no reason; it stays for a mark with nothing
            // else to say. A reason given tags the mark as what it states:
            // the part's move or scope end, the temporary's scope end.)
            let parent = self.column_key().places.first().and_then(|own|
                self.body.model.column_places.iter().filter(|p| *p != own && p.contains(own)).max_by_key(|p| p.projection.len()))
                .and_then(|p| self.body.model.place_for(p).map(|place| (place.name.as_str(), place,p)))
                .and_then(|(parent, place,p)| place.boundaries.iter().find(|pb| pb.row == b.row && pb.leg == b.leg
                    && (pb.effects.contains(&Fx::Move) || pb.effects.contains(&Fx::Drop))).map(|pb| (parent, pb.effects.contains(&Fx::Move),p,pb.at)));
            match parent {
                Some((parent, true,p,at)) => {
                    events.push("move");
                    let mut meta=LineMeta::default();
                    let mut text=format!("{n} is part of {}, which is moved on this line, so {n} is moved with it", styled_name_html(parent));
                    if let Some(at)=at.filter(|a|self.body.flow.moved(*a,p)) {
                        // Branch-built aggregates move their operands before
                        // the join. A sibling arm can leave the parent intact.
                        if let Some(leg)=self.body.required_arms.get(&at.block)
                            .filter(|leg| !leg_path_labels(self.body,leg).is_empty() && self.body.flow.aggregate_move(at,p)) {
                            text=lead_with_path(self.body,leg,&text);
                            if let Some(reg)=&self.body.claims {
                                meta.tokens.push(reg.flow(&self.body.model,FlowClaim::Moved{from:p.clone(),to:None,part:!p.projection.is_empty(),callee:None},
                                    p.local,[at],styled_name_html(parent),&b.leg));
                            }
                        }
                    }
                    push_meta(&mut lines,&mut metas,text,meta);
                }
                Some((parent, false,..)) => {
                    events.push("owner_go_out_of_scope");
                    lines.push(format!("{n} is part of {}, which is dropped on this line, so {n} is dropped with it", styled_name_html(parent)));
                }
                // (A temporary's storage ends with its scope, and a
                // value that needs a drop has a drop fact of its own: this
                // one has nothing left in it to drop.)
                // (mf7: a ManuallyDrop whose taken contents are written
                // again, by a store the facts' contents analysis follows
                // through a raw pointer, `ptr::write`.)
                None if before_cell.is_some_and(|c| c.manually_taken.is_some()) && after_cell.is_some_and(|c| c.manually_taken.is_none() && c.init == Init::Own) => {
                    events.push("acquire");
                    let inner = before_cell.and_then(|c| c.manually_taken.as_ref()).map(|t| styled_name_html(&t.inner)).unwrap_or_default();
                    lines.push(format!("New contents are written into {n}'s ManuallyDrop wrapper here, so it holds a usable {inner} again"));
                }
                None => match self.place.locals.iter().find_map(|l| self.body.temp_sources.get(l)).filter(|_| b.structure == "cleanup") {
                    // (geoR, geoF1: a true scope end, tagged as one.)
                    Some(what) => {
                        events.push("owner_go_out_of_scope");
                        lines.push(format!("The temporary created by {} goes out of scope here; nothing is left in it to drop", with_code_spans(&format!("`{what}`"))));
                    }
                    None => {
                        events.push("unexplained");
                        lines.push(format!("{n}'s access changes here"));
                    }
                },
            }
        }
        // (geoB: a two-phase reservation the row's `?` can abandon before
        // the call starts. On a place the `?` doesn't divide, that reserved
        // stretch has no stroke of its own (it was the early-return path's),
        // so the lend's mark states it.)
        if events.contains(&"mutable_lend") && self.body.exits.get(&b.row).is_some_and(|e| e.contains(&Exit::Try)) {
            if let Some(info) = b.loans.iter().filter_map(|&l| self.table.loan(self.body.function, l)).find(|info| info.two_phase) {
                let line = hm::state_reserved(name, info.to_call.as_deref());
                if !lines.contains(&line) { lines.push(line); }
            }
        }
        if let Some(cond) = &exit_cond {
            if let Some(at) = b.at { self.exit_conditions.borrow_mut().insert(at, cond.text.clone()); }
            // (A line that states its end's path isn't qualified again,
            // except by a loop's or block's `break` or `continue`: which
            // way the loop or block ends is more than the arm's path.)
            let loop_exit = matches!(self.body.exits.get(&b.row).map(Vec::as_slice), Some([Exit::BreakLoop | Exit::BreakBlock | Exit::Continue]));
            let is_return_cond = matches!(self.body.exits.get(&b.row).map(Vec::as_slice), Some([Exit::Return]));
            metas.resize(lines.len(), LineMeta::default());
            for (i, line) in lines.iter_mut().enumerate() {
                if metas[i].explicit_break || !loop_exit && path_placed.contains(&i) { continue; }
                if is_return_cond && metas[i].qualifiers.is_empty() {
                    if !self.body.vacuous_exit(Exit::Return) { metas[i].qualifiers.push(PathQualifier::phrase(cond.text.clone(), cond.text.clone(), true)); }
                    continue;
                }
                let base = rendered_line(line, &metas[i]);
                let lower = base.chars().next().is_some_and(|c| c.is_ascii_uppercase())
                    .then(|| base[..1].to_ascii_lowercase() + &base[1..]);
                *line = format!("{}, {}", cond.text, lower.unwrap_or(base));
                metas[i].qualifiers.clear();
                metas[i].leg_qualifier = false;
                metas[i].clauses.clear();
                metas[i].kind = StmtKind::Plain;
                if cond.loop_exit.is_some() {
                    metas[i].loop_exit = cond.loop_exit;
                    metas[i].exit_core = Some(line.clone());
                }
            }
        }
        // TEMP: an exit's own destructor run of a temporary (the drop
        // elaboration puts on that exit's edge, `Occurrence::exit`), stated
        // where the path leaves.
        let mut temporary_exit = false;
        if let Some(t) = self.temporary().filter(|_| b.structure == "fn_exit") {
            // (Every exit this row's dot on the leg stands for.)
            let exits: BTreeSet<rustc_middle::mir::Location> = self.place.boundaries.iter()
                .filter(|o| o.structure == "fn_exit" && o.row == b.row && o.leg == b.leg)
                .filter_map(|o| segment_location(o.point)).collect();
            for d in self.body.model.drop_records.iter().filter(|d| d.temporary && d.route != crate::facts::schema::DropRoute::Unwind
                && d.how != DropHow::NothingToDrop && d.place.local.index() == t.local && d.id.occurrence.exit.is_some_and(|e| exits.contains(&e))) {
                let (text, mut tmeta) = self.temporary_drop_text_meta(t, d, false);
                tmeta.temp_dropped_by_creator = true;
                self.stated_effects.borrow_mut().push(d.id.clone());
                if !has_rendered(lines, metas, &rendered_line(&text, &tmeta)) { push_meta(lines, metas, text, tmeta); }
                if !temporary_exit {
                    events.push(if early_exit || exit_continues { "exit_path_drop" } else { "owner_go_out_of_scope" });
                }
                temporary_exit = true;
                draw_drop |= d.how == DropHow::Drops;
            }
        }
        ds.draw_drop = draw_drop;
        temporary_exit
    }

    /// Stage 8: renders elaborated early-exit drops/scope-ends (`exit_ends`) and
    /// diverging/panic/never-return call clauses.
    fn dot_exit_ends_and_diverging(&self, di: &DotInput<'a>, ds: &mut DotState, es: &ExitSetup<'a>, temporary_exit: bool) {
        let b = di.b;
        let before = di.before;
        let exit_continues = di.exit_continues;
        let name = di.name;
        let n = &di.n;
        let is_temp = di.is_temp;
        let temp_creator = di.temp_creator;
        let drop_local = di.drop_local;
        let local = di.local;
        let generic_drop = di.generic_drop;
        let moved_here = di.moved_here;
        let early_exit = es.early_exit;
        let exit_ends = &es.exit_ends[..];
        let panic_exit = es.panic_exit;
        let never_exit = es.never_exit;
        let events = &mut ds.events;
        let lines = &mut ds.lines;
        let metas = &mut ds.metas;
        let mut draw_drop = ds.draw_drop;
        // Each exit has its own elaborated drop input. In particular, a
        // None edge has no payload, and two `?` operators on one row can
        // leave different resources to destroy. Do not use the merged
        // before-row permission to claim an unconditional destructor.
        if !exit_ends.is_empty() && !temporary_exit && (b.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead))
            || b.structure == "fn_exit") {
            // (vfix6: an exit's ends no test tells apart that leave
            // different things are stated as one, `exit_merged`; each
            // stands for the ends it states.)
            let mut statements: Vec<(crate::facts::ScopeEnd, bool, Vec<crate::facts::ScopeEnd>)> = Vec::new();
            for end in exit_ends {
                let group = self.body.exit_group(self.place.locals.iter(), name, end);
                let split = self.body.tests_split(group.iter().copied());
                match self.body.exit_merged(&group, split) {
                    Some(merged) => if !statements.iter().any(|(e, _, _)| *e == merged) {
                        statements.push((merged, false, group.iter().map(|e| (*e).clone()).collect()));
                    },
                    None => statements.push(((*end).clone(), split, vec![(*end).clone()])),
                }
            }
            for (end, split, stated) in &statements {
                let split = *split;
                // cx-rv3-lfL K5: the half-built values this `?` early
                // return drops that hold what was moved from this column.
                let staged: Vec<&StagedResidual> = match end.site.and_then(|site| self.body.exit_positions.get(&site)) {
                    Some(pos) => self.body.staged_residuals.iter().filter(|s| s.pos == *pos && s.column == *name
                        && self.place.locals.contains(&s.source)).collect(),
                    None => Vec::new(),
                };
                let mut moved = end.moved.then(|| self.body.drops.moved_site(drop_local, name,
                    end.effect_locations.iter().next().copied().or(b.at), self.source_to_panel)).flatten();
                // (The value being built never gets it on this path: the
                // move went into the temporary the `?` drops.)
                if !staged.is_empty() && moved.as_deref().is_some_and(|m| m.starts_with(": its value was moved to ")) {
                    moved = Some(match self.body.drops.moved_row(drop_local, name, end.effect_locations.iter().next().copied().or(b.at), self.source_to_panel) {
                        Some(row) => format!(": its value was moved into a temporary at L{row}"),
                        None => ": its value was moved into a temporary".to_owned(),
                    });
                }
                let needs_drop = self.value_type(self.column_key().local()).is_some_and(|t| t.needs_drop);
                let exit_t = scope::exit_text(name, noun(self.rap), &self.drop_note_for(local), end, needs_drop && !self.rap.is_ref(), generic_drop, moved, temp_creator);
                let (exit_body, drops, exit_clauses) = (exit_t.text, exit_t.drops, exit_t.clauses);
                self.stated_ends.borrow_mut().extend(stated.iter().cloned());
                let (cond_text, cond_loop_exit, try_site) = match self.body.exits.get(&end.row).map(Vec::as_slice) {
                    Some([Exit::Try]) => match end.site.and_then(|site| self.body.exit_positions.get(&site)) {
                        // (bkfix 14: the column only where the line has another exit, by
                        // the exits' written positions: `num(a)? + num(b)?` keeps it.)
                        Some((row, _)) if matches!(self.body.exits.get(row).map(Vec::as_slice), Some([Exit::Try]))
                            && self.body.exit_positions.values().filter(|(l, _)| l == row).collect::<BTreeSet<_>>().len() == 1 =>
                            { let row = crate::row_space::shown_line(row); (format!("On the early-return `?` at L{row} path"), None, Some(format!("L{row}"))) }
                        // (bkfix2 4: one phrasing for a `?`'s early return, the
                        // arm label's, "On the early-return `?` at L2 path".)
                        Some((row, col)) => { let row = crate::row_space::shown_line(row); (format!("On the early-return `?` at L{row}:C{col} path"), None, Some(format!("L{row}:C{col}"))) }
                        None => ("On an early-return path through `?` here".to_owned(), None, Some(String::new())),
                    },
                    Some([exit]) => {
                        let ec = self.body.exit_condition(*exit, end.row, end.site.and_then(|s| self.body.exit_positions.get(&s).copied()), end.row,
                            &local.into_iter().collect());
                        (ec.text, ec.loop_exit, None)
                    }
                    _ => ("On this exit path".to_owned(), None, None),
                };
                // (cx-rv3-lfC N8: the place's ends at one exit reached by
                // different arms of a boolean test, `break if d { a } else
                // { b }`, drop different things: each says which outcome,
                // `split` above.)
                let cond = self.body.with_exit_test(cond_text.clone(), end, split);
                let exit_qual = if let Some(site) = &try_site {
                    Some(if cond == cond_text { PathQualifier::early_return(site.clone(), cond.clone(), true, true) } else { PathQualifier::phrase(cond.clone(), cond.clone(), true) })
                } else if matches!(self.body.exits.get(&end.row).map(Vec::as_slice), Some([Exit::Return])) {
                    Some(PathQualifier::phrase(cond.clone(), cond.clone(), true))
                } else { None };
                // (lv2 item 3: a sole `return`'s path is every path: its end
                // is said with no condition.)
                let vacuous = try_site.is_none() && cond == cond_text && matches!(self.body.exits.get(&end.row).map(Vec::as_slice), Some([Exit::Return]))
                    && self.body.vacuous_exit(Exit::Return);
                let exit_qual = exit_qual.filter(|_| !vacuous);
                let mut text = if exit_qual.is_some() || vacuous { exit_body.clone() } else { format!("{cond}, {exit_body}") };
                let mut stmt_clauses: Vec<Clause> = if exit_qual.is_some() || vacuous { exit_clauses } else {
                    let mut cs = exit_clauses;
                    if let Some(c0) = cs.first_mut() { c0.text = format!("{cond}, {}", c0.text); }
                    cs
                };
                let mut rewrote_staged = false;
                let mut staged_extra: Vec<String> = Vec::new();
                if let Some(first) = staged.first() {
                    let lead = self.body.staged_lead(first.pos, self.source_to_panel);
                    for s in &staged {
                        for d in self.body.staged_drops(s) {
                            self.stated_effects.borrow_mut().push(d.id.clone());
                            self.stated_staged.borrow_mut().effects.insert(d.id.clone());
                        }
                        self.stated_staged.borrow_mut().sources.insert((self.body.function.body.index, s.pos, s.source, s.column.clone()));
                        let clause = staged_drop_clause(&lead, name, &s.kind, self.body.staged_temp_text(s).as_deref());
                        if !staged_extra.contains(&clause) { staged_extra.push(clause); }
                    }
                    if drops && !split {
                        let (n, res, note) = (styled_name_html(name), noun(self.rap), self.drop_note_for(local));
                        let (holds, rest, scope_lead) = (note.holds.as_str(), note.after.as_str(), hm::scope_end_lead(name, temp_creator, false));
                        let own = match end.effect {
                            crate::facts::ScopeDrop::Whole if !end.may_have_empty_variant && !generic_drop && end.partial.is_none() => format!("{scope_lead} and {n}'s {res}{holds} is dropped{rest}"),
                            crate::facts::ScopeDrop::Conditional if !generic_drop && end.partial.is_none() => format!("{scope_lead} and {n}'s {res}{holds} is dropped{rest} if {n} still holds it (a runtime drop flag decides)"),
                            _ => scope::exit_text(name, noun(self.rap), &note, end, needs_drop && !self.rap.is_ref(), generic_drop, None, temp_creator).text,
                        };
                        let words: Vec<String> = staged.iter().map(|s| staged_drop_words(name, &s.kind).0).collect::<BTreeSet<_>>().into_iter().collect();
                        let temp = staged.iter().filter_map(|s| self.body.staged_temp_text(s)).next().map(|t| format!(" On early return, {}", lower_first(&t))).unwrap_or_default();
                        text = format!("{lead}, {}; then {own}. If the `?` succeeds, neither is dropped by the `?`.{temp}", words.join(", and "));
                        stmt_clauses.clear();
                        rewrote_staged = true;
                        staged_extra.clear();
                        draw_drop |= end.row == b.row && !end.payload_moved;
                    }
                    if !events.contains(&"owner_drop_if_try_returns") { events.push("owner_drop_if_try_returns"); }
                }
                let bare_exit = ((self.rap.is_ref() || !needs_drop) && matches!(self.body.exits.get(&end.row).map(Vec::as_slice), Some([Exit::Return]))).then(|| cond.clone());
                let meta = LineMeta {
                    loop_exit: (!rewrote_staged).then_some(cond_loop_exit).flatten(),
                    scope_here: exit_t.scope_here && !rewrote_staged,
                    scope_detail: if rewrote_staged { scope::ScopeDetail::None } else { exit_t.scope_detail },
                    exit_route: (!rewrote_staged && exit_t.scope_here).then(|| (cond.clone(), name.to_owned())),
                    bare_exit, states_drop: drops, definite_drop_here: exit_t.definite_drop_here && !exit_t.has_drop_flag && !rewrote_staged,
                    exit_core: (!rewrote_staged).then(|| format!("{cond}, {exit_body}")),
                    bare_temp_scope: is_temp && !rewrote_staged && exit_t.scope_detail == scope::ScopeDetail::Bare,
                    qualifiers: if rewrote_staged { Vec::new() } else { exit_qual.into_iter().collect() },
                    clauses: stmt_clauses, ..Default::default()
                };
                if !has_rendered(lines, metas, &rendered_line(&text, &meta)) { push_meta(lines, metas, text, meta); }
                for clause in staged_extra { if !lines.contains(&clause) { lines.push(clause); } }
                events.push(if !early_exit && !exit_continues {
                    if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" }
                } else if drops { "exit_path_drop" } else { "exit_path_scope_end" });
                // A shared cleanup can also anchor a later model row.
                // Its repeated explanation is not another destruction:
                // keep the triangle on the source exit's own mark.
                draw_drop |= end.row == b.row && drops && end.definitely_initialized && !end.payload_moved && !moved_here;
            }
        }
        // A call that never returns (`panic!`, `process::exit`): its cleanup
        // edge is the only way on, so its drops aren't an optional unwind.
        // A panic unwinds through them; another such call reaches them only
        // if it panics. (The drop's own record, by the call's location.)
        if let Some(((call, panics, checked), at)) = b.at.or(panic_exit).or(never_exit).and_then(|at| self.body.diverging.get(&at).zip(Some(at))) {
            let mut stated = false;
            // (fubatch3 item 1: where the path ends at the call, its panic
            // is that path's way out, not one decided on a row that goes on.)
            // (txfix3 item 5: a macro's own failing path, `assert!`'s, ends at
            // its panic too: said on that path, "On the path where assert!
            // panics, …"; the call doesn't panic on the path that goes on.)
            // (The lane's own arm, its innermost: an outer arm a desugaring
            // writes, a `for` loop's, says nothing of the panic.)
            let macro_fail = never_exit.is_some() && (*checked == Some("panics")
                || leg_arms(&b.leg).last().is_some_and(|(branch, _)| self.body.macro_branches.contains(branch)));
            let checked = if never_exit.is_some() { &None } else { checked };
            let lines_before = lines.len();
            // (D41: a call that only may panic, `stop()`, reaches them as an
            // unwind note, off unless `RV_UNWIND_NOTES=1`; without it, only
            // that the code after the call never runs. D41.1: so does a
            // panic decided inside its macro invocation, `assert!`'s.)
            let drops = self.cleanup_drops_at(at);
            // (fubatch3 item 1: a drop another mark of this dot already
            // states, the call's own mark on the lane that goes on, is said
            // once.)
            let drops: Vec<_> = if never_exit.is_some() {
                let said = !drops.is_empty() && drops.iter().all(|d| self.stated_cleanup.borrow().contains(&d.id));
                if said { stated = true; Vec::new() } else { drops }
            } else { drops };
            // (rgap2: not where the place's path ends at this call, on this
            // lane: that end's mark says what happens to it, `never_returns`.)
            let path_end_said = self.place.boundaries.iter().any(|o| o.structure == "fn_exit" && o.row == b.row && o.leg == b.leg
                && o.never_returns.is_some_and(|(x, _)| x == at));
            if let (false, false, Some(kind)) = (drops.is_empty(), path_end_said, self.body.never_kinds.get(&at)) {
                // (agg4, NEVER-FN: the called body says how it leaves.)
                let whole = drops.iter().all(|d| self.cleanup_drop_clause(d).whole);
                let owned = before.is_some_and(|p| p.init == "own" && !p.partial) && whole;
                let text = never_kind_text(call, *kind, &n, Some((noun(self.rap), owned)));
                if !lines.contains(&text) { lines.push(text); }
            } else if !*panics && !unwind_notes() && !drops.is_empty() && !path_end_said {
                let text = format!("{} doesn't return here, so the code after it never runs. If it never ends, or ends the program without unwinding (as `std::process::exit` does), nothing is dropped", styled_name_html(call));
                if !lines.contains(&text) { lines.push(text); }
            }
            let written = *panics && *checked != Some("panics") || macro_fail;
            // (rgap, #1884: a loan of this column a holder's drop releases on
            // the panic's way out, before this column's own drop.)
            if *panics && checked.is_none() && !drops.is_empty() {
                let releases = self.unwind_releases_at(at);
                if !releases.is_empty() {
                    let text = panic_unwinds(self.body, self.column_key().places.first().filter(|_| b.leg.is_empty() || panic_exit.is_some() || never_exit.is_some()), b.row, &releases.join("; "));
                    if !lines.contains(&text) { lines.push(text); }
                }
            }
            for d in drops.into_iter().filter(|_| written || unwind_notes()) {
                let said = self.cleanup_drop_clause(d);
                let (clause, whole) = (said.here(), said.whole);
                // (txfix3 item 5, maintainer 12-11: a drop as a panic unwinds
                // is no end of scope: never "x goes out of scope" there.)
                let (text, is_unwind) = if macro_fail {
                    (format!("On the path where {} panics, as the panic unwinds, {clause}", styled_name_html(call)), false)
                } else if *panics && checked.is_none() {
                    (panic_unwinds(self.body, self.column_key().places.first().filter(|_| b.leg.is_empty() || panic_exit.is_some() || never_exit.is_some()), b.row, &clause), false)
                } else if let (true, Some(verb)) = (*panics, checked) {
                    // (A panic decided on its row, `assert!`: the row also goes on.)
                    (format!("If {} {verb}, then as the panic unwinds, {clause}", styled_name_html(call)), true)
                } else {
                    (format!("{} doesn't return here. If it panics, {clause} as the panic unwinds. If it never ends or ends the program, nothing is dropped",
                        styled_name_html(call)), true)
                };
                if !lines.contains(&text) {
                    push_meta(lines, metas, text, LineMeta { unwind_note: is_unwind, ..Default::default() });
                }
                self.stated_effects.borrow_mut().push(d.id.clone());
                self.stated_cleanup.borrow_mut().insert(d.id.clone());
                draw_drop |= (*panics && checked.is_none() || macro_fail) && whole && !exit_continues;
                stated = true;
            }
            // (fubatch3 item 1: nothing of the place is dropped on that way
            // out: said so, never "goes out of scope" as at a scope end.)
            if never_exit.is_some() && !stated && lines.len() == lines_before {
                let called = styled_name_html(call);
                let owned = before.is_some_and(|p| p.init == "own" && !p.partial);
                // (Not a value this row moves away, into the call itself.)
                let held = (!self.rap.is_ref() && !self.rap.drops_nothing() && before.is_some_and(has_value) && !moved_here).then_some((noun(self.rap), owned));
                // (A local closure whose MIR never returns, `NeverReturning`.)
                let closure = self.body.model.never_returning.calls.contains(&at);
                let text = if closure {
                    let closure_text = format!("The call {} never returns: no path through the closure's body returns, so the code after the call never runs",
                        styled_name_html(&format!("{call}()")));
                    if held.is_none() { format!("{closure_text}. {n} holds no resource to drop") } else { closure_text }
                } else if let Some(kind) = self.body.never_kinds.get(&at) {
                    never_kind_text(call, *kind, &n, held)
                } else if let Some((res, owned)) = held {
                    // (No cleanup drop of the place recorded for this call,
                    // a cleanup shared with an earlier call's: what its
                    // state shows, as `never_returns` says it.)
                    if macro_fail {
                        let clauses = if owned { format!("{n}'s {res} is dropped") } else { format!("whatever {n} still holds is dropped") };
                        format!("On the path where {called} panics, the code after it never runs; as the panic unwinds, {clauses} here")
                    } else if *panics {
                        let clauses = if owned { format!("{n}'s {res} is dropped") } else { format!("whatever {n} still holds is dropped") };
                        format!("{called} doesn't return here, so the code after it never runs: it starts a panic. As the panic unwinds, {clauses} here")
                    } else {
                        let rest = if owned { format!("{n}'s {res} is never dropped") } else { format!("whatever {n} still holds is never dropped") };
                        format!("{called} doesn't return here, so the code after it never runs. If it never ends, or ends the program without unwinding (as `std::process::exit` does), {rest}")
                    }
                } else if macro_fail {
                    format!("On the path where {called} panics, the code after it never runs. {n} holds no resource to drop")
                } else if *panics {
                    format!("{called} doesn't return here, so the code after it never runs: it starts a panic. {n} holds no resource to drop")
                } else {
                    format!("{called} doesn't return here, so the code after it never runs. {n} holds no resource to drop")
                };
                // (txfix3 item 3: a value moved out earlier, into the closure
                // the call runs or the call itself, holds nothing: why.)
                let moved_out = !self.rap.is_ref() && !self.rap.drops_nothing() && (moved_here || before.is_some_and(|p| !has_value(p)));
                let text = if moved_out && text.ends_with("holds no resource to drop") { format!("{text}: its value was moved out earlier") } else { text };
                // (txfix3 item 2: on a row another arm of the branch goes on
                // from, `if k > 3 { panic!() } else { loop {} }`, the path the
                // call is on, as `panic_unwinds` names it.)
                let text = match leaving_arm_label(self.body, self.column_key().places.first(), b.row).filter(|_| !macro_fail) {
                    Some(label) => format!("{}, {}", hm::on_arm_path(label, hm::escape_tooltip_name), lower_first(&text)),
                    None => text,
                };
                if !lines.contains(&text) { lines.push(text); }
            }
            // (The column ends here; the contract owes no "goes out of
            // scope" for it, `never_exit_call`, as at a `never_returns` mark.)
            if never_exit.is_some() && !events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_drop")) {
                events.push(if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
            }
            if stated && !events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_drop")) {
                events.push(if exit_continues { "exit_path_drop" } else { "owner_go_out_of_scope" });
            }
        }
        ds.draw_drop = draw_drop;
    }

    /// Stage 9: renders fallback exit/changed/unchanged clauses, post-acquisition
    /// notes, struct-fields-all-moved notes, maps `checkpoints` to `keys`, and returns.
    fn dot_fallbacks_and_finalize(
        &self,
        di: &DotInput<'a>,
        ds: DotState,
        es: &ExitSetup<'a>,
        temporary_exit: bool,
    ) -> (Vec<&'static str>, Vec<String>, bool, Vec<Option<LineKey>>, Vec<LineMeta>) {
        let b = di.b;
        let before = di.before;
        let continues_on_drawing = di.continues_on_drawing;
        let exit_continues = di.exit_continues;
        let name = di.name;
        let n = &di.n;
        let assigned_none = di.assigned_none;
        let temp_creator = di.temp_creator;
        let is_temp = di.is_temp;
        let before_cell = di.before_cell;
        let after_cell = di.after_cell;
        let early_exit = es.early_exit;
        let exit_ends = &es.exit_ends;
        let DotState {
            mut events, mut lines, mut metas, path_placed: _, panic_placed,
            draw_drop, reassign_clause, checkpoints,
        } = ds;
        if exit_ends.is_empty() && !temporary_exit && self.body.exits.get(&b.row).is_some_and(|exits|
            exits.as_slice() == [Exit::Return])
            && (b.structure == "fn_exit" || b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead)))
            && before.is_some_and(|p| p.init != "unassigned")
        {
            let cond = self.body.exit_cond_text(Exit::Return, b.row);
            let text = hm::scope_end_lead(name, temp_creator, true);
            let bare_exit = (self.rap.is_ref() || !self.value_type(self.column_key().local()).is_some_and(|t| t.needs_drop))
                .then(|| cond.clone());
            push_meta(&mut lines, &mut metas, text, LineMeta {
                scope_here: true,
                scope_detail: scope::ScopeDetail::Bare,
                exit_route: Some((cond.clone(), name.clone())),
                bare_exit,
                bare_temp_scope: is_temp,
                // (lv2 item 3: none on a sole `return`.)
                qualifiers: if self.body.vacuous_exit(Exit::Return) { Vec::new() } else { vec![PathQualifier::phrase(cond.clone(), cond, true)] },
                ..LineMeta::default()
            });
            events.push(if early_exit || exit_continues { "exit_path_scope_end" }
                else if self.rap.is_ref() { "ref_go_out_of_scope" } else { "owner_go_out_of_scope" });
        }
        // D13/T2: a closure call's result, where it has no bind of its own
        // (returned, or passed to another call), is stated on the written
        // call's mark: the dot of the closure called.
        for r in &self.body.model.arrow_records {
            if r.callable.as_deref() != Some(name.as_str())
                || !r.callable_local.is_some_and(|local| self.place.locals.contains(&local))
                || !b.at.is_some_and(|at| r.at == Some(at)) { continue; }
            let how = if r.transfer_kind() == TransferKind::Copy { "copied" } else { "moved" };
            // (D17: the call as written, `f` of `f(x)`.)
            let value = match r.at.as_ref().and_then(|at| self.body.model.written_calls.get(at)) {
                Some(call) => crate::facts::draw_model::result_words(call, &|n: &str| styled_name_html(n)),
                None => format!("the value {n}() returns"),
            };
            let text = match &r.arrow {
                // (agg2: inside what the function returns, `Some(c())`.)
                Arrow::Return { .. } => match r.at.as_ref().and_then(|at| self.body.returned_paths.get(at)).filter(|(p, _)| !p.is_empty()) {
                    Some((path, resource)) => format!("The caller receives {}", crate::svg_generator::hover_messages::returned_value_containing(path,
                        if *resource { value.replacen("the value", "the resource", 1) } else { value })),
                    None => format!("The caller receives {value}"),
                },
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } if to.is_call() =>
                    format!("{} is {how} to {}", upper_first(&value), styled_name_html(&endpoint_shown(&self.body.model, to).unwrap_or_default())),
                _ => continue,
            };
            if !lines.contains(&text) { lines.push(text); }
        }
        // An unused reference still has a model liveness boundary (D9).
        // There is no read occurrence to name; state only that no use follows,
        // without claiming that the caller's loan ends.
        // BORROW (lender dot): a change of what the place has lent with no
        // fact effect on the place itself (a loan of `self.items` through
        // `self` that the `for` loop's iterator holds): say which loan
        // begins or ends, from the cells on each side and the loans' facts.
        // (The iterator is used on every pass, so its loan lasts until the
        // loop ends.)
        if events.is_empty() && b.changed {
            if let (Some(bc), Some(ac)) = (before_cell, after_cell) {
                // (Only a loan of this column or of a part of it, `self.items`
                // or `*self` for `self`: a loan of the place containing a
                // member column is its parent's to state.)
                let within = |l: &str| l == name.as_str() || l.strip_prefix('*') == Some(name.as_str())
                    || l.strip_prefix(name.as_str()).is_some_and(|rest| rest.starts_with(['.', '[']));
                let label = |loan: usize| self.table.loan(self.body.function, loan)
                    .map(|i| i.reference_label.clone().unwrap_or_else(|| i.lender.clone()))
                    .filter(|l| !l.is_empty() && shown(l).is_some() && within(l));
                // (Only the `for` loop's hidden iterator's loans: a loan some
                // written holder takes has that holder's own effects to say
                // who borrows and why it ends.)
                // (A loan the iterator releases on its loop's `None` edge,
                // not one a call such as `collect` ends on the loop's head
                // row before the loop runs.)
                let loop_long = self.table.loop_long_loans(self.body.function);
                let by = |l: &crate::facts::schema::Lent| (l.iterator.is_some() && loop_long.contains(&l.loan)).then(|| hm::LOOP_ITERATOR_HOLDER.to_owned());
                // (A loan another boundary of the row states, by its own
                // effect, isn't stated twice.)
                let stated: BTreeSet<usize> = self.place.boundaries.iter().filter(|o| o.row == b.row && !o.effects.is_empty())
                    .flat_map(|o| o.loans.iter().copied()).collect();
                let pointee_copy = self.rap.points_to_copy();
                for l in ac.lent.iter().filter(|l| !bc.lent.iter().any(|o| o.loan == l.loan) && l.kind != LentKind::Reserved && !stated.contains(&l.loan)) {
                    let (Some(place), Some(_)) = (label(l.loan), by(l)) else { continue };
                    let mutable = l.kind.is_exclusive();
                    events.push(if mutable { "mutable_lend" } else { "static_lend" });
                    // (A loan a closure captures, the closure being passed to a
                    // call whose result is the iterator, `map(|x| x + self.n)`.)
                    let via = self.table.loan(self.body.function, l.loan).and_then(|i| i.to_call.as_deref()?.strip_prefix("closure ").map(str::to_owned));
                    lines.push(if let Some(call) = via {
                        let p = styled_name_html(&place);
                        let by = format!("the closure passed to {}, which {} holds,", styled_name_html(&call), hm::LOOP_ITERATOR_HOLDER);
                        if mutable { format!("{p} is mutably borrowed by {by} until the loop ends; {p} can't be used until then") }
                        else { format!("{p} is immutably borrowed by {by} until the loop ends") }
                    } else if place == *name { hm::event_dot_lend_to_loop_iterator(name, mutable, self.rap.holds_value()) }
                        else if place.starts_with('*') { hm::event_dot_lend_through_ref_to_loop_iterator(name, mutable, self.rap.is_mutref(), pointee_copy) }
                        else { hm::event_dot_lend_field_through_ref_to_loop_iterator(&place, mutable, !self.rap.is_ref() || self.rap.is_mutref()) });
                }
                for l in bc.lent.iter().filter(|l| !ac.lent.iter().any(|o| o.loan == l.loan) && l.kind != LentKind::Reserved && !stated.contains(&l.loan)) {
                    let (Some(place), Some(by)) = (label(l.loan), by(l)) else { continue };
                    events.push(if l.kind.is_exclusive() { "mutable_reacquire" } else { "static_reacquire" });
                    lines.push(if place.starts_with('*') { hm::event_dot_loop_iterator_reacquire_through_ref(name, pointee_copy) }
                        else { format!("{by} no longer borrows {}", styled_name_html(&place)) });
                }
            }
        }
        if events.is_empty() && b.effects.is_empty() && b.last_uses.is_empty()
            && b.attachment == Some(crate::facts::draw_model::Attachment::LivenessEnd)
            && self.rap.is_ref() && !continues_on_drawing
        {
            events.push("ref_last_use");
            // (rtfix1 F7: a liveness end sampled at a fork's row shares the
            // fork's mark with the arms below, on some of which the reference
            // is still used, `if c { return format!("{r}") }`: it is said for
            // the arm that doesn't use it, or hedged to "some paths".)
            // (txfix18 C098: where its value is moved on this row, or may
            // have been on a path that reaches here, `break 'outer if d { a }
            // else { b }` moving a into n, the reference goes on inside the
            // moved value, `n.0`, and is used there: said only of a
            // reference it still holds.)
            let moved_here = self.place.boundaries.iter().any(|o| o.row == b.row && o.effects.contains(&Fx::Move));
            let line = if before.is_some_and(|p| p.init == "maybe") || moved_here {
                format!("On the paths where {n} still holds its reference after this point, that reference is not used again")
            } else { format!("The reference {n} holds is not used after this point") };
            let used_on: Vec<(BranchId, BTreeSet<usize>)> = self.body.branches.iter()
                .filter(|(_, (fork, _))| *fork == Some(b.row))
                .map(|(branch, (_, join))| (*branch, self.place.boundaries.iter()
                    .filter(|o| o.row > b.row && join.is_none_or(|j| o.row <= j) && !o.effects.is_empty())
                    .flat_map(|o| o.arms.iter().filter(|a| a.branch == *branch).map(|a| a.index)).collect::<BTreeSet<usize>>()))
                .filter(|(_, used)| !used.is_empty()).collect();
            let unused_arm = match used_on.as_slice() {
                [(branch, used)] => self.body.arm_labels.get(branch).filter(|labels| labels.len() == 2 && used.len() == 1)
                    .and_then(|labels| labels.get(1 - used.first().copied().unwrap_or(0).min(1))),
                _ => None,
            };
            lines.push(match unused_arm {
                Some(label) => format!("{}, {}", crate::svg_generator::hover_messages::on_arm_path(label, styled_name_html), lower_first(&line)),
                None if !used_on.is_empty() => format!("On some paths from here, the reference {n} holds is not used again"),
                None => line,
            });
        }
        // (Task A: a scope-end clause's records, for its mark's identity.)
        if events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_scope_end" | "exit_path_drop" | "exit_path_move")) {
            let mut ends = self.identity_ends.borrow_mut();
            for &local in &self.place.locals {
                for end in self.body.scope_ends.for_place(local, name).iter().filter(|end| scope_end_binds(self.body, self.place, b, end)) {
                    ends.push((local, end.clone()));
                }
            }
        }
        // (REASSIGN.R2, mf7: a reassignment of a place whose old value was
        // moved out earlier, by the drop the store's row runs at the
        // reassignment (the facts' `nothing_to_drop`): nothing is dropped.
        // Said on the acquiring mark; a first assignment of a `let x;` has
        // no old value.)
        if events.contains(&"acquire") && !self.rap.is_ref() && !self.rap.drops_nothing()
            && before_cell.is_some_and(|c| c.init == Init::Moved)
            && self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && !o.drops.is_empty()
                && o.drops.iter().all(|d| d.at_reassign && d.how == DropHow::NothingToDrop))
            && !lines.iter().any(|l| l.contains("nothing is dropped") || l.contains("Nothing is dropped"))
        {
            let lead = if self.rap.holds_value() && !assigned_none {
                format!("{n} gets a new value")
            } else { hm::reassign_lead(name, assigned_none).0 };
            let text = format!("{lead}. Its previous value was moved out earlier, so nothing is dropped");
            let meta = LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() });
            // (In place of the plain acquisition, which it says too.)
            metas.resize(lines.len(), LineMeta::default());
            match metas.iter().position(|m| matches!(&m.acquire_kind, Some(AcquireKind::Plain { subject }) if subject == name)) {
                Some(i) => { lines[i] = text; metas[i] = meta; }
                None => { lines.push(text); metas.push(meta); }
            }
        }
        // (REASSIGN.R2, lfL K5: a store whose old value the statement's own
        // right-hand side moved out before the stores, `(left, right) =
        // (right, left)`: MIR's drop at the reassignment finds nothing.
        // Said beside the acquisition.)
        if events.contains(&"acquire") && !self.rap.is_ref() && !self.rap.drops_nothing()
            && before_cell.is_some_and(|c| c.init == Init::Own)
            && self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg
                && o.at.is_some_and(|at| self.body.rhs_moved_stores.contains(&(at, name.to_string()))))
            && !lines.iter().any(|l| l.contains("dropped"))
            // (Every store into it on the row drops nothing: `(a, a) = (b,
            // c)`'s second store drops what the first stored.)
            && { let drops: Vec<_> = self.place.boundaries.iter().filter(|o| o.row == b.row && o.leg == b.leg)
                    .flat_map(|o| o.drops.iter().filter(|d| d.at_reassign)).collect();
                 !drops.is_empty() && drops.iter().all(|d| d.how == DropHow::NothingToDrop) }
            && !lines.iter().any(|l| l.contains("nothing is dropped") || l.contains("Nothing is dropped"))
        {
            // (Several places stored by one destructuring assignment.)
            let stores = self.body.model.places.values().filter(|p| p.boundaries.iter().any(|o| o.row == b.row
                && o.drops.iter().any(|d| d.at_reassign))).count();
            let s_ = if stores > 1 { "s" } else { "" };
            let text = format!("The right-hand side moved this place's old value before the store{s_}. Storing into {n} drops nothing");
            // (With the acquisition it explains.)
            metas.resize(lines.len(), LineMeta::default());
            match metas.iter().position(|m| matches!(&m.acquire_kind, Some(AcquireKind::Plain { subject }) if subject == name)) {
                Some(i) => { lines[i] = format!("{}. {text}", lines[i]); metas[i].acquire_kind = None; }
                None => lines.push(text),
            }
        }
        // (The store's acquisition and its drop clause, in place of the
        // plain acquisition where there is one.)
        if let Some(i) = reassign_clause {
            let lead = if self.rap.holds_value() && !assigned_none {
                format!("{n} gets a new value")
            } else { hm::reassign_lead(name, assigned_none).0 };
            let meta = LineMeta::acquire(AcquireKind::Reassign { subject: name.to_owned() });
            metas.resize(lines.len(), LineMeta::default());
            match metas.iter().position(|m| matches!(&m.acquire_kind, Some(AcquireKind::Plain { subject }) if subject == name)) {
                Some(j) => { lines[j] = lead; metas[j] = meta; }
                None => { lines[i] = format!("{lead}. {}", lines[i]); metas[i].acquire_kind = Some(AcquireKind::Reassign { subject: name.to_owned() }); }
            }
        }
        // D31 (b): a binding of a loop body goes out of scope at the end of
        // every pass (its storage ends with nothing after it in the pass but other
        // scope ends: `Routes::pass_locals`), so its ordinary scope-end
        // sentence says so.
        if events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope"))
            && b.structure != "loop_end" && b.structure != "fn_exit"
            && b.effects.iter().any(|e| matches!(e, Fx::ScopeEnd | Fx::StorageDead | Fx::Drop))
            && self.boundary_locals(b).iter().any(|l| self.body.model.pass_locals.contains(l))
            && self.ends_pass(b)
        {
            let head = format!("{n} goes out of scope");
            // (D33: a pass that skips its declaration, past a `continue` or
            // `break` guard, never creates it.)
            let pass = if self.boundary_locals(b).iter().any(|l| self.body.model.pass_locals_partial.contains(l)) { "each pass that gets this far" } else { "each pass" };
            // (D31: with nothing else said, what the pass's end drops:
            // nothing, for a reference or a value with no drop glue.)
            let nothing = self.rap.is_ref() || self.rap.drops_nothing();
            metas.resize(lines.len(), LineMeta::default());
            if let Some(i) = lines.iter().position(|l| l.strip_prefix(head.as_str()).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))) {
                let rest = &lines[i][head.len()..];
                let rest = if rest.is_empty() && nothing { "; nothing is dropped" } else { rest };
                let updated = format!("{n} goes out of scope at the end of {pass}{rest}");
                if let Some(first) = metas[i].clauses.first_mut() {
                    if let Some(tail) = first.text.strip_prefix(head.as_str()) {
                        let tail = if tail.is_empty() && nothing { "; nothing is dropped" } else { tail };
                        first.text = format!("{n} goes out of scope at the end of {pass}{tail}");
                    }
                }
                lines[i] = updated;
                metas[i].kind = StmtKind::Plain;
            }
        }
        // (bk1 W6: the move that takes the last field out of a struct or
        // tuple says what its line no longer shows: it is partially moved,
        // and nothing in it is usable or left to drop.)
        // (The cell is the stroke's that would start here: the one W6
        // drops in `place_marks`.)
        // (intN: with mf7's content boundaries, `let (a, b) = pair;` moves
        // one part per boundary on the row; the sentence states the row's
        // outcome, so it follows the last of them, after every part's own
        // move clause: no later boundary of the row and leg moves a part of
        // this place at its MIR location.)
        let later_part_move = self.place.boundaries.iter().any(|o| o.row == b.row && o.leg == b.leg && o.rank > b.rank
            && o.at.is_some_and(|at| self.body.model.effect_ids.iter().any(|(e, _)| e.occurrence.at == at && e.role == Fx::Move
                && matches!(&e.slot, crate::facts::draw_model::EffectSlot::Place(p) if self.place.locals.contains(&p.local)))));
        if matches!(self.rap, ResourceAccessPoint::Struct(s) if !s.is_box) && events.contains(&"move") && !later_part_move {
            let lane_of_cell = |leg: &Leg, row: usize| crate::facts::draw_model::lane_of(&self.place.plan.branches, leg, row, true);
            let all_moved = self.place.plan.lanes.values().flat_map(|l| &l.spans)
                .filter(|sp| !sp.jump && sp.from == b.row && sp.state.init == "partly")
                .find_map(|sp| stroke_cell(self.body, self.table, self.place, &sp.leg, sp.from, &sp.state, &lane_of_cell, Some(&sp.leg), false, false)
                    .filter(|obs| obs.cell.ok().is_some_and(|c| c.init == crate::facts::table::Init::Partly)
                        && obs.cell.ok().is_some_and(|cell| titles::trunk_ends_at_fields(self.table, self.body.function, &cell.place, &|p| obs.related(p)))));
            if let Some(cell) = all_moved.and_then(|obs| obs.cell.ok()) {
                let moved = cell.parts.as_ref().map(|p| p.moved.clone()).unwrap_or_default();
                if !moved.is_empty() { lines.push(hm::state_fields_all_moved(name, &moved)); }
            }
        }
        let keys = (0..lines.len()).map(|i| checkpoints.iter().rev().find(|(start, _)| *start <= i).and_then(|(_, key)| *key)).collect();
        metas.resize(lines.len(), LineMeta::default());
        if let Some(local) = di.local {
            for meta in &mut metas {
                if !matches!(meta.kind, StmtKind::RefBorrows { generic: true, .. }) {
                    continue;
                }
                for &k in &b.loans {
                    if let Some(at) = self.table.loan(self.body.function, k).and_then(|i| i.issue) {
                        if Some(at) == b.at {
                            meta.loan_token(
                                BorrowPoint::Issue(k).token(self.body, local, name, at),
                            );
                        }
                    }
                }
            }
        }
        for i in panic_placed {
            if let Some(m) = metas.get_mut(i) { m.panic_leg = true; }
        }
        (events, lines, draw_drop, keys, metas)
    }
}
