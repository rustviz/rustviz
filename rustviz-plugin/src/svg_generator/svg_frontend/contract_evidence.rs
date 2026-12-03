//! Extra compiler evidence for measurement. Nothing here selects or titles a
//! drawing mark. Keep places and occurrences until a rule needs display words.
use super::*;
use crate::facts::schema::{BodyFacts, Ev, Occurrence, TransientPlace};
use rustc_middle::mir::{Local, Location, ProjectionElem};
use rustc_middle::ty::{TyCtxt, TyKind};

#[derive(Default)]
pub(super) struct Evidence {
    pub events: Vec<(usize, Ev)>,
    pub columns: BTreeMap<(Local, String), BTreeSet<TransientPlace>>,
    pub transfers: BTreeMap<String, Transfer>,
    pub aggregates: BTreeSet<(Location, Local)>,
    pub closures: BTreeMap<Local, (Vec<String>, usize)>,
    pub initializer_rows: BTreeMap<Local, (usize, usize)>,
    pub initializer_effects: BTreeMap<Local, BTreeSet<Location>>,
    /// The rows of MIR stores into the binding's own local inside its
    /// initializer's span (D1).
    pub initializer_stores: BTreeMap<Local, BTreeSet<usize>>,
    pub continuation_names: BTreeSet<String>,
    pub iterator_loans: BTreeSet<usize>,
    pub return_shared: bool,
    pub still_live_ends: BTreeSet<(Occurrence, usize)>,
    pub live_at_ends: BTreeMap<Occurrence, BTreeSet<usize>>,
    pub conditional_returns: BTreeSet<(Local, usize)>,
    pub parameters: BTreeSet<Local>,
    pub return_rows: BTreeSet<usize>,
    pub receipts: BTreeMap<(Local, Location), BTreeSet<String>>,
    pub unborrowed_initializers: BTreeSet<(Local, usize)>,
}

pub(super) fn stroke(ctx: &Ctx<'_>, mark: &mut Mark, cell: Option<&Cell>, leg: &str, row: usize, length: usize) {
    use crate::facts::semantics::Occupancy;
    let kind = mark.kinds[0];
    let var = mark.var.clone();
    // (What a reference holds, REF.R2, is the typed reference-contents
    // model's alone: `stroke`. Contents and restrictions are separate.)
    if let Some(cell) = cell {
        if matches!(cell.occupancy, Occupancy::Alternatives(_) | Occupancy::RegionRestrictionOnly(_) | Occupancy::Empty) {
            let mode = if matches!(cell.occupancy, Occupancy::Alternatives(_)) { "alternatives" } else { "unproved" };
            mark.forbidden.push(req("G5.F1", kind, "definite_contents", &[&var, mode]));
        }
    }
    if kind == "stroke:own" && length > 0 &&
        ctx.place.cell_after.get(&(leg.to_owned(), row)).and_then(|&site|
            super::resolve_cell(ctx.table, ctx.body.function, ctx.column_key(), site))
            .and_then(|o| o.cell.ok()).is_some_and(|c| c.lent.is_empty() && !c.may_lend) {
        mark.forbidden.push(req("G6.F1", kind, "borrowed_state", &[&var]));
    }
    // Every cell under the stroke contributes its holder requirement; the
    // first cell cannot name a dead holder for the remainder of a stroke.
    let mut hs = BTreeSet::new();
    for r in row..row + length.max(1) {
        if let Some(c) = ctx.place.cell_after.get(&(leg.to_owned(), r))
            .and_then(|&site| super::resolve_cell(ctx.table, ctx.body.function, ctx.column_key(), site))
            .and_then(|o| o.cell.ok()) {
            hs.extend(holders(ctx, c).into_iter().filter(|name| with_index(ctx.body.function.body,
                |ix| ix.evidence.holder_in_scope(name, r)).unwrap_or(false)));
        }
    }
    if hs.len() > 1 && kind == "stroke:own" {
        mark.required.retain(|q| q.rule != "OWN.C1");
        for h in hs { mark.required.push(req("OWN.C1", kind, "name", &[&h])); }
    }
    with_index(ctx.body.function.body, |ix| {
        // D1: a stroke on a row where the binding's own initializer is still
        // running, after a store into the binding there (E0425 for a use).
        if ctx.place.locals.iter().any(|local| ix.evidence.initializer_rows.get(local).is_some_and(|&(first, end)| first <= row && row < end)
            && ix.evidence.initializer_stores.get(local).is_some_and(|rows| rows.iter().any(|&r| r <= row))) {
            mark.forbidden.push(req("INIT.F1", kind, "premature_state", &[&var]));
        }
        if kind == "stroke:own" && length > 0 && ctx.place.locals.iter()
            .any(|local| ix.evidence.unborrowed_initializers.contains(&(*local, row))) {
            mark.forbidden.push(req("G6.F1", kind, "borrowed_state", &[&var]));
            let later_borrow = ix.evidence.events.iter().any(|(r, ev)| row < *r && *r < row + length
                && matches!(&ev.fact, Fact::Borrow { loan, .. } if ctx.table.loan(ctx.body.function, *loan)
                    .is_some_and(|l| l.lender_local.is_some_and(|local| ctx.place.locals.contains(&local)))));
            if !later_borrow {
                // Do not demand the same future borrow that G6 forbids.
                mark.required.retain(|q| q.rule != "OWN.C1");
                for q in mark.required.iter_mut().filter(|q| q.rule == "OWN.R2") { q.args = vec!["full".into()]; }
            }
        }
        for local in &ctx.place.locals {
            if let Some((captures, count)) = ix.evidence.closures.get(local)
                .filter(|_| cell.is_some_and(|c| c.init == crate::facts::table::Init::Own)) {
                mark.required.push(req("OWN.C5", kind, "names_all", &captures.iter().map(String::as_str).collect::<Vec<_>>()));
                mark.forbidden.push(req("OWN.F2", kind, "capture_count", &[&count.to_string()]));
            }
        }
    });
    mark.forbidden.sort(); mark.forbidden.dedup();
}

pub(super) fn dot(ctx: &Ctx<'_>, mark: &mut Mark, _leg: &str, row: usize, members: &[&ModelBoundary], before: Option<&Cell>, after: Option<&Cell>) {
    let kind = mark.kinds[0];
    let var = mark.var.clone();
    with_index(ctx.body.function.body, |ix| {
        let e = &ix.evidence;
        for local in &ctx.place.locals {
            for source in members.iter().filter_map(|b| b.at)
                .filter_map(|at| e.receipts.get(&(*local, at))).flatten() {
                let rule = if mark.kinds.contains(&"dot:move_in") { "MOVEIN.R2" } else { "INIT.R2" };
                mark.required.push(req(rule, kind, "name", &[source]));
            }
            if e.initializer_rows.get(local).is_some_and(|&(first, end)| first <= row && row < end)
                && e.initializer_effects.get(local).is_some_and(|sites| members.iter().any(|b| b.at.is_some_and(|at| sites.contains(&at)))) {
                mark.forbidden.push(req("INIT.F1", kind, "premature_binding", &[&var]));
            }
        }
        for b in members {
            if b.at.and_then(|at| e.transfers.get(&format!("{at:?}"))).is_some_and(|t| e.is_whole_column(ctx, t)) {
                mark.forbidden.push(req("PART.F2", kind, "inside_whole", &[&var]));
            }
            if b.drops.iter().any(|d| d.how == "nothing_to_drop") {
                mark.forbidden.push(req("DROP.F4", kind, "unconditional_drop", &[&var]));
            }
        }
        let mut borrowed = Vec::new();
        for ev in e.events_at(members) {
            match &ev.fact {
                Fact::Borrow { loan, .. } => if let Some(loan) = ctx.table.loan(ctx.body.function, *loan) { borrowed.push(loan); },
                Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => {
                    if let Some(info) = ctx.table.loan(ctx.body.function, *loan) {
                        let holder = ev.end_places.iter().any(|p| ctx.place.locals.iter().any(|l| l.index() == p.local) && p.name == *ctx.rap.name());
                        // Every continuing-loan rule shares the resolved
                        // end qualifiers. A caller loan can continue on the
                        // same dot where a separately named reborrow ends.
                        let args = mark.forbidden.iter().find(|q| q.rule == "REL.F2" && q.fact == "borrow_ends")
                            .map_or_else(|| vec![var.clone()], |q| q.args.clone());
                        if holder && info.source == "caller" {
                            mark.forbidden.push(req("REL.F4", kind, "borrow_ends", &args.iter().map(String::as_str).collect::<Vec<_>>()));
                            // R1 already assigns the caller end its semantic
                            // reason. Keep any true release requirement for
                            // another occurrence sharing this mark.
                            mark.required.push(req("REL.H1", kind, "holder_last_use", &[]));
                        }
                        if holder && matches!(ev.fact, Fact::HoldEnd { .. }) {
                            mark.forbidden.push(req("REL.F3", kind, "borrow_ends", &args.iter().map(String::as_str).collect::<Vec<_>>()));
                            for p in &ev.continuing_places {
                                mark.required.push(req("REL.C2", kind, "name", &[&p.name]));
                            }
                            if ev.continuing_iterator.is_some() { mark.required.push(req("REL.C2", kind, "name", &["<iterator>"])); }
                        }
                    }
                }
                Fact::Init { maybe_had: true, .. } if ev.place_local.is_some_and(|l| ctx.place.locals.contains(&l)) =>
                    mark.forbidden.push(req("DROP.F5", kind, "unguarded_old_drop", &[])),
                _ => {}
            }
        }
        if ctx.rap.is_ref() && after.is_some_and(|c| c.lent.is_empty()) {
            let mut holders = BTreeSet::new();
            for loan in borrowed.iter().filter(|l| ctx.place.locals.iter().any(|local|
                l.lender_local == Some(*local)
                    && l.target_for(Some(*local), ctx.rap.name()) == crate::facts::semantics::BorrowTarget::Referent)) {
                holders.extend(loan.holders.iter().cloned());
                holders.extend(loan.to_call.iter().cloned());
            }
            if !holders.is_empty() {
                let mut args = vec![var.as_str()];
                args.extend(holders.iter().map(String::as_str));
                mark.forbidden.push(req("LEND.F1", kind, "slot_borrow", &args));
            }
        }
        if !borrowed.is_empty() && borrowed.iter().all(|l| crate::facts::semantics::LoanKind::from_fact(l.kind).exclusive()) {
            mark.forbidden.push(req("LEND.F2", kind, "shared_lend", &[&var]));
        }
        // "x borrows a resource" is x's claim as a holder: a loan x lends
        // on this dot (`println!` borrowing the reference itself) is not
        // what x borrows.
        let held: Vec<_> = borrowed.iter().filter(|l| !ctx.place.locals.iter().any(|local| l.lender_local == Some(*local))).collect();
        if !held.is_empty() && held.iter().all(|l| l.borrowed_type.is_some_and(|t| !t.resource)) {
            mark.forbidden.push(req("G2", kind, "borrowed_resource", &[]));
        }
        if after.is_some_and(|c| e.events_at(members).any(|ev| e.live_at_ends.get(&ev.occurrence)
            .is_some_and(|live| c.lent.iter().any(|l| live.contains(&l.loan))))) {
            mark.forbidden.push(req("REL.F3", kind, "unrestricted", &[&var]));
        }
        if e.events_at(members).any(|ev| matches!(&ev.fact, Fact::BorrowEnd { loan, .. }
            if e.still_live_ends.contains(&(ev.occurrence, *loan)))) {
            mark.forbidden.push(req("REL.F3", kind, "unrestricted", &[&var]));
            let args = mark.forbidden.iter().find(|q| q.rule == "REL.F2" && q.fact == "borrow_ends")
                                .map_or_else(|| vec![var.clone()], |q| q.args.clone());
                            mark.forbidden.push(req("REL.F3", kind, "borrow_ends", &args.iter().map(String::as_str).collect::<Vec<_>>()));
        }
        // A parameter's frame ends at a return, not its last read. MIR's
        // Return spans and typed explicit exit locations supply those rows.
        let written_exit = ctx.body.exits.get(&row).is_some_and(|exits| exits.iter().any(|e| matches!(e, super::Exit::Return | super::Exit::Try)));
        if ctx.place.locals.iter().any(|l| e.parameters.contains(l))
            && !written_exit && !e.return_rows.contains(&row)
            && !members.iter().any(|b| b.drops.iter().any(|d| d.how != "nothing_to_drop")) {
            mark.forbidden.push(req("DROP.F6", kind, "unconditional_scope", &[&var]));
        }
        if ctx.place.locals.iter().any(|l| e.conditional_returns.contains(&(*l, row))) {
            mark.forbidden.push(req("G3.F1", kind, "unconditional_return", &[&var]));
        }
        // Eliminate synthetic Continue bindings from required prose. A
        // resolved transfer already names the successful payload's producer.
        let synthetic_origin = mark.required.iter().any(|q| q.args.iter().any(|a| e.continuation_names.contains(a)));
        mark.required.retain(|q| !q.args.iter().any(|a| e.continuation_names.contains(a)));
        if synthetic_origin {
            // The original obligation is still a produced value, even where
            // value flow has not resolved the producer's public name yet.
            mark.required.push(req("INIT.R2", kind, "successful_result", &[]));
        }
        for q in &mut mark.required {
            if matches!(q.rule, "OWN.C1" | "LEND.R2" | "REL.R2") {
                let loans: BTreeSet<_> = members.iter().flat_map(|b| b.loans.iter().copied()).collect();
                if !loans.is_empty() && loans.iter().all(|l| e.iterator_loans.contains(l)) {
                    q.fact = "name"; q.args = vec!["<iterator>".to_owned()];
                }
            }
        }
    });
    if ctx.body.model.transfers.iter().any(|t| t.column == *ctx.rap.name() && ctx.place.locals.contains(&t.local)
        && t.returned && t.alternative && members.iter().any(|b| b.at == Some(t.at))) {
        mark.forbidden.push(req("G3.F1", kind, "unconditional_return", &[&var]));
    }
    if with_index(ctx.body.function.body, |ix| ix.evidence.aggregates.iter().any(|(at, local)|
        ctx.place.locals.contains(local) && members.iter().any(|b| b.occurrences.iter().any(|o| o.id.occurrence.at == *at)))).unwrap_or(false) {
        mark.forbidden.push(req("INIT.F2", kind, "aggregate_copy", &[&var]));
    }
    if mark.kinds.contains(&"dot:join") && after.is_some_and(|c| c.init == crate::facts::table::Init::Maybe) {
        mark.forbidden.push(req("JOIN.F2", kind, "definite_join", &[&var]));
    }
    // A drop at a terminal join has no subsequent usability requirement.
    if members.iter().any(|b| b.effects.contains(&Fx::TempDrop))
        || members.iter().any(|b| !b.drops.is_empty()) && after.is_none_or(|c| !matches!(c.init, crate::facts::table::Init::Own | crate::facts::table::Init::Partly)) {
        mark.required.retain(|q| q.rule != "JOIN.R1");
    }
    if before.or(after).is_some_and(|c| c.value_type.is_some_and(|t| t.referent_resource == Some(false))) {
        mark.forbidden.push(req("G2", kind, "referent_resource", &[&var]));
    }
    mark.required.sort(); mark.required.dedup();
    mark.forbidden.sort(); mark.forbidden.dedup();
}

pub(super) fn arrow(body: &SingleBody, _arrow: &Arrow, rec: Option<&ArrowRecord>, _table: &crate::facts::table::StateTable, mark: &mut Mark) {
    let kind = mark.kinds[0];
    let mut continuing = false;
    with_index(body.function.body, |ix| {
        if let Some(r) = rec {
            continuing = ix.evidence.live_at_ends.iter().any(|(occ, live)|
                r.at.as_deref() == Some(format!("{:?}", occ.at).as_str())
                    && r.edge == occ.successor.map(|to| format!("{:?} -> {to:?}", occ.at))
                    && r.release_remaining.iter().any(|loan| live.contains(loan)));
        }
        if let Some(r) = rec.filter(|r| matches!(r.arrow, Arrow::Release { .. })) {
            if ix.evidence.still_live_ends.iter().any(|(occ, loan)| r.loan == Some(*loan)
                && r.at.as_deref() == Some(format!("{:?}", occ.at).as_str())
                && r.edge == occ.successor.map(|to| format!("{:?} -> {to:?}", occ.at))) {
                mark.forbidden.push(req("REL.F3", kind, "released_as_fact", &[]));
            }
        }
        if let Some(t) = rec.and_then(|r| r.at.as_ref()).and_then(|at| ix.evidence.transfers.get(at))
            .filter(|t| rec.and_then(|r| r.place.as_ref()) == Some(&t.compiler_place)) {
            if let Some(payload) = &t.payload {
                mark.forbidden.push(req("ARROW.F2", kind, "invented_payload_field", &[payload]));
            }
        }
        if ix.evidence.return_shared && kind == "arrow:return" {
            mark.forbidden.push(req("ARROW.F4", kind, "moved_reference_result", &[]));
        }
    });
    if let Some(rec) = rec {
        if rec.call_result.as_ref().is_some_and(|o| !o.projection.is_empty()) {
            mark.forbidden.push(req("ARROW.F3", kind, "whole_call_result", &[]));
        }
        let hold_end = rec.ends.iter().any(|&i| body.model.ends[i].reason != EndReason::LoanEnds);
        if hold_end || continuing {
            mark.forbidden.push(req("REL.F3", kind, "unrestricted", &[mark.to.as_deref().unwrap_or("")]));
            if hold_end { mark.forbidden.push(req("REL.F3", kind, "borrow_ends", &[&mark.var])); }
        }
    }
}

pub(super) struct Transfer {
    pub place: TransientPlace,
    pub compiler_place: String,
    /// A single-field variant's payload was selected, without selecting a
    /// field *inside* that payload. The enum field is not a tuple field.
    pub payload: Option<String>,
}

impl Evidence {
    pub fn new(tcx: TyCtxt<'_>, facts: &BodyFacts) -> Self {
        let Some(def) = facts.def_id.as_local() else { return Self::default() };
        let bwf = rustc_utils::mir::borrowck_facts::get_body_with_borrowck_facts(tcx, def);
        let body = &bwf.body;
        let mut out = Self {
            events: facts.rows.iter().flat_map(|r| r.facts.iter()
                .filter(|e| e.drop_route != crate::facts::schema::DropRoute::Unwind)
                .map(move |e| (r.line, e.clone()))).collect(),
            columns: facts.projected_columns.clone(),
            return_shared: body.local_decls[rustc_middle::mir::RETURN_PLACE].ty.ref_mutability().is_some_and(|m| !m.is_mut()),
            parameters: body.args_iter().collect(),
            return_rows: BTreeSet::from([tcx.sess.source_map().lookup_char_pos(body.span.source_callsite().hi()).line]),
            ..Self::default()
        };
        for v in &facts.vars {
            let local = Local::from_usize(v.local);
            out.columns.entry((local, v.name.clone())).or_default()
                .insert(TransientPlace { local, projection: vec![] });
            if facts.value_flow.continuation_bindings.contains(&local) {
                out.continuation_names.insert(v.name.clone());
            }
            if let TyKind::Closure(id, _) = body.local_decls[local].ty.kind() {
                let Some(id) = id.as_local() else { continue };
                let captures = tcx.closure_captures(id);
                let names = captures.iter().map(|c| crate::expr_visitor_utils::binding_name(&tcx, c.get_root_variable())).collect();
                let by_value = captures.iter().filter(|c| matches!(c.info.capture_kind, rustc_middle::ty::UpvarCapture::ByValue)).count();
                out.closures.insert(local, (names, by_value));
            }
        }
        // These are rustc's binding -> MIR-local identities and the lexical
        // initializer's actual span, not a search for names or `let` text.
        // A destination store can run inside an initializer before the Rust
        // binding is in scope (D1); MIR storage alone cannot answer that.
        for (&local, _) in &facts.bindings.locals {
            let Some(hir) = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes) else { continue };
            if facts.bindings.declarations.get(&hir) != Some(&local) { continue; }
            for (_, node) in tcx.hir_parent_iter(hir) {
                if let rustc_hir::Node::LetStmt(stmt) = node {
                    let mut binds_this = false;
                    stmt.pat.each_binding(|_, id, _, _| binds_this |= id == hir);
                    if let Some(init) = stmt.init.filter(|_| binds_this) {
                        let span = init.span.source_callsite();
                        let sm = tcx.sess.source_map();
                        out.initializer_rows.insert(local, (sm.lookup_char_pos(span.lo()).line, sm.lookup_char_pos(span.hi()).line));
                        let sites = out.initializer_effects.entry(local).or_default();
                        for (bb, data) in body.basic_blocks.iter_enumerated() {
                            for i in 0..=data.statements.len() {
                                let at = Location { block: bb, statement_index: i };
                                let effect = body.source_info(at).span.source_callsite();
                                if span.contains(effect) && !span.source_equal(effect) {
                                    sites.insert(at);
                                    let stores = match data.statements.get(i) {
                                        Some(st) => matches!(&st.kind, rustc_middle::mir::StatementKind::Assign(a) if a.0.local == local),
                                        None => matches!(&data.terminator().kind, rustc_middle::mir::TerminatorKind::Call { destination, .. } if destination.local == local),
                                    };
                                    if stores && !data.is_cleanup {
                                        out.initializer_stores.entry(local).or_default().insert(sm.lookup_char_pos(effect.lo()).line);
                                    }
                                }
                            }
                        }
                    }
                    break;
                }
                if matches!(node, rustc_hir::Node::Item(_) | rustc_hir::Node::Param(_)) { break; }
            }
        }
        out.iterator_loans.extend(facts.iterators.iter().flat_map(|i| i.loans.iter().copied()));
        // Value flow follows each operand through staging aggregates to its
        // eventual binding store. Different branch sources remain separate
        // obligations; the G4 reader can satisfy them on touching arrows.
        use crate::facts::value_flow::{OperandEffect, ResultDestination};
        for (read, destinations) in &facts.value_flow.transfers {
            let source = match &read.effect {
                OperandEffect::Copy(s) | OperandEffect::Move(s) => s,
                _ => continue,
            };
            if !read.exact || !facts.bindings.locals.contains_key(&source.local)
                || facts.value_flow.continuation_bindings.contains(&source.local)
                || source.label != source.column { continue; }
            for dest in destinations {
                if let ResultDestination::Binding(local, path, at) = dest {
                    if path.is_empty() && *local != source.local {
                        out.receipts.entry((*local, *at)).or_default().insert(source.label.clone());
                    }
                }
            }
        }
        let mut returns: BTreeMap<usize, Vec<(Location, Local)>> = BTreeMap::new();
        for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
            if matches!(data.terminator().kind, rustc_middle::mir::TerminatorKind::Return
                | rustc_middle::mir::TerminatorKind::Call { target: None, .. }) {
                out.return_rows.insert(tcx.sess.source_map().lookup_char_pos(data.terminator().source_info.span.source_callsite().hi()).line);
            }
            for (i, stmt) in data.statements.iter().enumerate() {
                if let rustc_middle::mir::StatementKind::Assign(a) = &stmt.kind {
                    if a.0.as_local() != Some(rustc_middle::mir::RETURN_PLACE) { continue; }
                    if let rustc_middle::mir::Rvalue::Use(op) = &a.1 {
                        if let Some(p) = op.place() {
                            let row = tcx.sess.source_map().lookup_char_pos(stmt.source_info.span.source_callsite().lo()).line;
                            returns.entry(row).or_default().push((Location { block: bb, statement_index: i }, p.local));
                        }
                    }
                }
            }
        }
        let dom = body.basic_blocks.dominators();
        for (row, stores) in returns {
            for &(at, local) in &stores {
                if stores.iter().any(|&(other, source)| source != local && dom.is_reachable(at.block) && dom.is_reachable(other.block)
                    && !dom.dominates(at.block, other.block) && !dom.dominates(other.block, at.block)) {
                    out.conditional_returns.insert((local, row));
                }
            }
        }
        // Compare reported ends with borrowck's unmodified loan-in-scope
        // dataflow at the exact successor. Region/carrier restrictions can
        // outlive a fieldless value or a holder's final read (D2/D3).
        use rustc_mir_dataflow::Analysis;
        let mut loans = rustc_borrowck::consumers::Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set)
            .iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
        for (row, ev) in &out.events {
            if !matches!(ev.fact, Fact::Init { reassign: false, .. }) { continue; }
            let at = ev.occurrence.at;
            let data = &body[at.block];
            let local = ev.place_local.or_else(|| match data.statements.get(at.statement_index) {
                Some(st) => match &st.kind {
                    rustc_middle::mir::StatementKind::Assign(a) => a.0.as_local(),
                    _ => None,
                },
                None => match &data.terminator().kind {
                    rustc_middle::mir::TerminatorKind::Call { destination, .. } => destination.as_local(),
                    _ => None,
                },
            });
            let Some(local) = local else { continue };
            // Front-loaded drawn intervals can point at a later cell. Use
            // borrowck at the initializer's occurrences, including every
            // other effect on that row, before forbidding a present borrow.
            let borrowed = out.events.iter().filter(|(r, _)| r == row).any(|(_, event)| {
                loans.seek_after_primary_effect(event.occurrence.at);
                loans.get().iter().any(|loan| bwf.borrow_set[loan].borrowed_place().local == local)
            });
            if !borrowed { out.unborrowed_initializers.insert((local, *row)); }
        }
        for (_, ev) in &out.events {
            if let Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } = &ev.fact {
                if let Some(to) = ev.occurrence.successor {
                    loans.seek_before_primary_effect(to);
                } else {
                    loans.seek_after_primary_effect(ev.occurrence.at);
                }
                let live: BTreeSet<_> = loans.get().iter().map(|id| id.index()).collect();
                if matches!(ev.fact, Fact::BorrowEnd { .. }) && live.contains(loan) { out.still_live_ends.insert((ev.occurrence, *loan)); }
                out.live_at_ends.insert(ev.occurrence, live);
            }
        }
        for (bb, data) in body.basic_blocks.iter_enumerated() {
            for i in 0..=data.statements.len() {
                let at = Location { block: bb, statement_index: i };
                // M0 may move a staged reference into this aggregate. The
                // aggregate is still a new value, never a copy of one input.
                if let Some(st) = data.statements.get(i) {
                    if let rustc_middle::mir::StatementKind::Assign(a) = &st.kind {
                        if matches!(a.1, rustc_middle::mir::Rvalue::Aggregate(..)) {
                            out.aggregates.insert((at, a.0.local));
                        }
                    }
                }
                let Some((p, _)) = crate::facts::draw_model::transfer_at(body, at) else { continue };
                let mut payload = None;
                for (base, step) in p.iter_projections() {
                    if let ProjectionElem::Field(_, _) = step {
                        let ty = base.ty(body, tcx);
                        payload = ty.variant_index.and_then(|v| ty.ty.ty_adt_def().map(|d| d.variant(v)))
                            .filter(|v| v.fields.len() == 1).map(|v| v.name.to_string());
                    } else if !matches!(step, ProjectionElem::Downcast(..)) { payload = None; }
                }
                out.transfers.insert(format!("{at:?}"), Transfer { place: TransientPlace::new(tcx, p), compiler_place: format!("{p:?}"), payload });
            }
        }
        // The exact projection at a Copy/Move operand is retained above.
        // Assignment/call sources with several operands remain unknown.
        out
    }

    pub fn is_whole_column(&self, ctx: &Ctx<'_>, transfer: &Transfer) -> bool {
        ctx.place.locals.iter().any(|local| self.columns.get(&(*local, ctx.rap.name().clone()))
            .is_some_and(|ps| ps.contains(&transfer.place)))
    }

    fn holder_in_scope(&self, name: &str, row: usize) -> bool {
        // Join canonical column labels back to their compiler locals. An
        // ambiguous shadowed label cannot justify a new holder obligation.
        let locals: BTreeSet<_> = self.columns.keys().filter(|(_, column)| column == name).map(|(local, _)| *local).collect();
        if locals.len() > 1 { return false; }
        !locals.iter().any(|local| self.initializer_rows.get(local).is_some_and(|&(first, end)| first <= row && row < end))
    }

    pub fn events_at<'a>(&'a self, members: &'a [&ModelBoundary]) -> impl Iterator<Item = &'a Ev> {
        self.events.iter().map(|(_, e)| e).filter(|e| members.iter().any(|b|
            b.occurrences.iter().any(|o| o.id.occurrence == e.occurrence)
                || b.drops.iter().any(|d| d.occurrence == e.occurrence)))
    }
}
