//! A body as a plain graph, for `lines`.
use super::lines::{Column, Graph, Kind, Mark, Node};
use crate::facts::draw_model::{exits::{ExitPoint, ExitTarget}, Drawn};
use crate::facts::graph::View;
use crate::facts::rows::Rows;
use crate::facts::schema::{EndProjection, Fact, PlaceId, SegmentPoint};
use crate::facts::table::{FunctionStart, Init, RowPlanColumn, StateTable};
use crate::facts::BodyFacts;
use crate::row_space::RowOf;
use rustc_middle::mir::{Body, Location, Mutability, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use std::collections::BTreeMap;

pub(crate) fn write<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, table: &StateTable, function: FunctionStart, jumps: &[ExitPoint]) {
    let graph = graph(tcx, body, facts, table, function, jumps);
    let dir = std::env::var_os("RV3_GRAPH_LINES_OUT").map_or_else(|| ".".into(), std::path::PathBuf::from);
    let name: String = facts.func.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let drawn = super::lines::draw(&graph);
    let out = |ext: &str, text: String| if let Err(e) = std::fs::write(dir.join(format!("{name}.{ext}")), text) {
        eprintln!("rustviz: couldn't write {name}.{ext}: {e}");
    };
    out("graph", graph.to_text());
    out("lines", super::lines::to_text(&drawn));
    out("svg", super::svg::render(&graph, &drawn));
}

/// What a column shows on one side of an edge. `-`: nothing.
fn state(table: &StateTable, function: FunctionStart, column: &PlaceId, at: SegmentPoint) -> String {
    let cell = |place: &PlaceId| table.row_plan_cell(function, RowPlanColumn { places: std::slice::from_ref(place), synthetic: None }, at)
        .map(|c| Drawn::of(c.cell).permission());
    let none = || "-".to_owned();
    let Some(p) = cell(column) else { return none() };
    // A place behind a reference is reached through it: past the
    // reference's last use there is no way to it.
    let behind_dead = column.projection.iter().enumerate().filter(|(_, step)| matches!(step, EndProjection::Deref))
        .any(|(i, _)| cell(&PlaceId { local: column.local, projection: column.projection[..i].to_vec() })
            .is_some_and(|base| base.reference_live == Some(false)));
    // (A dead reference that is itself borrowed stays lent.)
    if !p.has_value() || (p.reference_live == Some(false) || behind_dead) && !p.shared && !p.mutable { return none(); }
    let mut s = match p.init { Init::Maybe => "maybe", Init::Partly => "partly", _ if p.partial => "partly", _ => "own" }.to_owned();
    if p.mutable { s.push_str("+mut"); } else if p.shared || p.reserved { s.push_str("+shared"); }
    s
}

fn graph<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, table: &StateTable, function: FunctionStart, jumps: &[ExitPoint]) -> Graph {
    let rows = Rows { tcx, body };
    let runs = View::RuntimeNormal.visible(body);
    let doms = body.basic_blocks.dominators();
    let mut g = Graph { name: facts.func.clone(), ..Graph::default() };
    let whole = tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(facts.def_id.expect_local())).source_callsite();
    let (first, last) = (tcx.row_of(whole).0, tcx.end_row_of(whole).0);
    let file = tcx.sess.source_map().lookup_source_file(whole.lo());
    for row in first..=last { g.source.push((row, file.get_line(row - 1).map_or(String::new(), |l| l.into_owned()))); }

    // One node per location, and one before each block several paths enter.
    let mut at: BTreeMap<Location, usize> = BTreeMap::new();
    let mut entry: BTreeMap<rustc_middle::mir::BasicBlock, usize> = BTreeMap::new();
    let preds = |bb| runs.iter().copied().filter(move |&p| View::RuntimeNormal.successors(body, p).contains(&bb));
    for &bb in &runs {
        let incoming: Vec<_> = preds(bb).collect();
        if incoming.len() > 1 || incoming.iter().any(|&p| doms.dominates(bb, p)) {
            // Where paths meet no code runs. A plain jump carries the span of
            // what it leaves, so its last row is where that ends.
            let ends = |back: bool| incoming.iter().filter(|&&p| doms.dominates(bb, p) == back
                    && matches!(body[p].terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseUnwind { .. }))
                .map(|&p| body[p].terminator().source_info.span).filter(|s| !s.is_dummy()).map(|s| tcx.end_row_of(s.source_callsite()).0).max().unwrap_or(0);
            // (So does the unit value stored there.)
            let unit = body[bb].statements.iter().enumerate().take_while(|(i, s)| !matches!(s.kind, StatementKind::Assign(_))
                    || facts.floor_exempt.contains(&Location { block: bb, statement_index: *i }))
                .filter(|(_, s)| matches!(s.kind, StatementKind::Assign(_))).map(|(i, _)| rows.own_row(Location { block: bb, statement_index: i })).max().unwrap_or(0);
            entry.insert(bb, g.nodes.len());
            g.nodes.push(Node { row: ends(false).max(unit).min(last), loop_end: ends(true).min(last), kind: Kind::Meet, label: format!("{bb:?}") });
        }
        for i in 0..=body[bb].statements.len() {
            let loc = Location { block: bb, statement_index: i };
            let ends_scope = match body[bb].statements.get(i) {
                Some(s) => matches!(s.kind, StatementKind::StorageDead(_)),
                None => matches!(body[bb].terminator().kind, TerminatorKind::Drop { .. } | TerminatorKind::Return),
            };
            let kind = if ends_scope { Kind::ScopeEnd } else if facts.floor_exempt.contains(&loc) || body[bb].statements.get(i)
                .is_some_and(|s| !matches!(s.kind, StatementKind::Assign(_))) { Kind::Silent } else { Kind::Code };
            at.insert(loc, g.nodes.len());
            g.nodes.push(Node { row: rows.own_row(loc), loop_end: 0, kind, label: format!("{loc:?}") });
        }
    }
    let mut points: Vec<SegmentPoint> = Vec::new();
    let start = |bb: rustc_middle::mir::BasicBlock| entry.get(&bb).copied().unwrap_or_else(|| at[&bb.start_location()]);
    for (&loc, &n) in &at {
        if loc.statement_index < body[loc.block].statements.len() {
            let to = loc.successor_within_block();
            g.edges.push((n, at[&to], false));
            points.push(SegmentPoint::Edge { from: loc, to });
            continue;
        }
        for bb in View::RuntimeNormal.successors(body, loc.block) {
            if !runs.contains(&bb) { continue; }
            g.edges.push((n, start(bb), doms.dominates(bb, loc.block)));
            points.push(SegmentPoint::Edge { from: loc, to: bb.start_location() });
        }
    }
    for (&bb, &n) in &entry {
        g.edges.push((n, at[&bb.start_location()], false));
        points.push(SegmentPoint::Before(bb.start_location()));
    }
    g.start = start(rustc_middle::mir::START_BLOCK);
    // A jump is where the source has it; MIR may have no code for it.
    for exit in jumps.iter().filter(|e| e.target != ExitTarget::Diverge) {
        for (from, to) in &exit.departure {
            let (Some(&from), Some(&to)) = (at.get(from), at.get(to)) else { continue };
            let Some(e) = (0..g.edges.len()).find(|&e| g.edges[e].0 == from
                && (g.edges[e].1 == to || g.nodes[g.edges[e].1].kind == Kind::Meet && g.edges.iter().any(|x| x.0 == g.edges[e].1 && x.1 == to))) else { continue };
            let jump = g.nodes.len();
            g.nodes.push(Node { row: exit.row, loop_end: 0, kind: Kind::Code, label: format!("{:?}", exit.kind) });
            let (_, next, back) = g.edges[e];
            g.edges[e] = (from, jump, false);
            g.edges.push((jump, next, back));
            points.push(points[e]);
            g.tails.extend(exit.tail.iter().filter_map(|t| Some((*at.get(t)?, jump))));
            g.jumps.push(jump);
        }
    }

    for info in &facts.columns {
        let decl = &body.local_decls[info.local];
        let ty = info.place.projection.iter().take_while(|p| !matches!(p, EndProjection::Deref)).count();
        let through = ty < info.place.projection.len();
        let base_mut = matches!(decl.ty.kind(), rustc_middle::ty::Ref(_, _, m) if m.is_mut());
        let by_ref = matches!(decl.ty.kind(), rustc_middle::ty::Ref(..));
        let writable = if by_ref { base_mut || !through && decl.mutability == Mutability::Mut } else { decl.mutability == Mutability::Mut };
        let states: Vec<String> = points.iter().map(|&p| state(table, function, &info.place, p)).collect();
        let arg = info.local.index() <= body.arg_count;
        let enters = if arg { state(table, function, &info.place, SegmentPoint::Before(Location::START)) } else { "-".to_owned() };
        let mut marks = Vec::new();
        for ev in facts.rows.iter().flat_map(|r| &r.facts) {
            if ev.drop_route == crate::facts::DropRoute::Unwind || ev.place.as_ref() != Some(&info.place) { continue; }
            let Some(&node) = at.get(&ev.occurrence.at) else { continue };
            let what = match &ev.fact {
                Fact::Init { .. } => "init", Fact::Move { .. } => "move", Fact::Copy { .. } => "copy", Fact::Borrow { .. } => "borrow",
                Fact::Repoint { .. } => "repoint", Fact::Drop { .. } => "drop", Fact::ScopeEnd { .. } => "scope", _ => continue,
            };
            marks.push(Mark { node, what: what.to_owned() });
        }
        // (A call that never comes back ends the path with what it holds.)
        for &bb in runs.iter().filter(|&&bb| matches!(body[bb].terminator().kind, TerminatorKind::Call { .. }) && View::RuntimeNormal.successors(body, bb).is_empty()) {
            if info.needs_drop { marks.push(Mark { node: at[&body.terminator_loc(bb)], what: "never".to_owned() }); }
        }
        g.columns.push(Column { name: info.name.clone(), needs_drop: info.needs_drop, writable, enters, states, marks });
    }
    g
}
