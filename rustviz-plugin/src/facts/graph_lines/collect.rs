//! A body as a plain graph, for `lines`.
use super::lines::{Column, Graph, Kind, Mark, Node};
use super::marks::Meaning;
use crate::facts::effects::{BodyId, EffectId};
use crate::facts::exits::{ExitPoint, ExitTarget};
use crate::facts::permission::Drawn;
use crate::facts::graph::View;
use crate::facts::rows::Rows;
use crate::facts::schema::{EndProjection, Fact, PlaceId, SegmentPoint};
use crate::body_columns::DrawingColumns;
use crate::facts::table::{FunctionStart, Init, RowPlanColumn, StateTable};
use crate::facts::BodyFacts;
use crate::row_space::RowOf;
use crate::svg_generator::data::ResourceAccessPoint;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, TwoPhaseActivation};
use rustc_mir_dataflow::Analysis;
use rustc_middle::mir::{BasicBlock, Body, FakeReadCause, Local, Location, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn write<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, table: &StateTable, function: FunctionStart, jumps: &[ExitPoint], drawing: &DrawingColumns) -> crate::facts::marks::Marks {
    let (graph, meaning) = graph(tcx, bwf, facts, table, function, jumps, drawing);
    let dir = std::env::var_os("RV3_GRAPH_LINES_OUT").map_or_else(|| ".".into(), std::path::PathBuf::from);
    let name: String = facts.func.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
    let name = format!("{name}.b{}", graph.body);
    let drawn = super::lines::draw(&graph);
    let out = |ext: &str, text: String| if let Err(e) = std::fs::write(dir.join(format!("{name}.{ext}")), text) {
        eprintln!("rustviz: couldn't write {name}.{ext}: {e}");
    };
    out("graph", graph.to_text());
    out("lines", super::lines::to_text(&drawn));
    let dashes = if std::env::var_os("RV3_GRAPH_LINES_DASH").is_some_and(|v| v == "one") { super::svg::Dashes::One } else { super::svg::Dashes::Two };
    out("svg", super::svg::render(&graph, &drawn, dashes).text);
    super::marks::marks(&graph, &drawn, &meaning)
}

/// What the drawing's column stands for: the variables of one name in scopes
/// apart, or a temporary.
struct Shown { places: Vec<PlaceId>, temporary: bool }

struct States<'a> { table: &'a StateTable, function: FunctionStart, exists: BTreeMap<Local, BTreeSet<Location>>, reads: BTreeSet<(Local, Location)>, loans: BTreeMap<SegmentPoint, Vec<(PlaceId, bool)>>, made: Vec<Made> }

/// A value made for a part of a struct or tuple that is put together later:
/// the part, where the value is made, and the points from there on.
struct Made { place: PlaceId, at: Location, after: BTreeSet<Location> }

fn made<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Vec<Made> {
    use rustc_middle::mir::{AggregateKind, Operand, Rvalue};
    let mut stores: BTreeMap<Local, Vec<Location>> = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, s) in data.statements.iter().enumerate() {
            if let StatementKind::Assign(a) = &s.kind { if let Some(l) = a.0.as_local() { stores.entry(l).or_default().push(Location { block, statement_index }); } }
        }
        if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
            if let Some(l) = destination.as_local() { stores.entry(l).or_default().push(body.terminator_loc(block)); }
        }
    }
    let mut out = Vec::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, s) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &s.kind else { continue };
            let Rvalue::Aggregate(kind, parts) = &a.1 else { continue };
            let whole = match &**kind { AggregateKind::Tuple => true, AggregateKind::Adt(def, .., None) => tcx.adt_def(*def).is_struct(), _ => false };
            if !whole { continue; }
            let done = Location { block, statement_index };
            for (i, part) in parts.iter_enumerated() {
                let Operand::Move(from) = part else { continue };
                let Some(value) = from.as_local().filter(|&l| !body.local_decls[l].is_user_variable() && l.index() > body.arg_count) else { continue };
                let mut place = PlaceId::new(tcx, a.0);
                place.projection.push(EndProjection::Field(i.index()));
                for &at in stores.get(&value).into_iter().flatten() {
                    let (mut after, mut work) = (BTreeSet::new(), vec![at]);
                    while let Some(l) = work.pop() {
                        if l == done || !after.insert(l) { continue; }
                        if l.statement_index < body[l.block].statements.len() { work.push(l.successor_within_block()); }
                        else { work.extend(View::RuntimeNormal.successors(body, l.block).into_iter().map(|b| b.start_location())); }
                    }
                    out.push(Made { place: place.clone(), at, after });
                }
            }
        }
    }
    out
}

impl States<'_> {
    fn cell(&self, place: &PlaceId, temporary: bool, at: SegmentPoint) -> Option<crate::facts::table::ObservedCell<'_>> {
        let places = if temporary { &[][..] } else { std::slice::from_ref(place) };
        self.table.row_plan_cell(self.function, RowPlanColumn { places, synthetic: temporary.then_some(place) }, at)
    }

    /// What a column shows on one side of an edge. `-`: nothing.
    fn of(&self, column: &Shown, at: SegmentPoint) -> String {
        column.places.iter().map(|p| self.of_place(p, column.temporary, at)).find(|s| s != "-").unwrap_or_else(|| "-".to_owned())
    }

    fn of_place(&self, place: &PlaceId, temporary: bool, at: SegmentPoint) -> String {
        let none = || "-".to_owned();
        // Its value is made already, but the whole it goes into isn't yet.
        let coming = || self.made.iter().any(|m| place.local == m.place.local && place.projection.starts_with(&m.place.projection)
            && match at { SegmentPoint::Edge { from, .. } => m.after.contains(&from), SegmentPoint::Before(l) | SegmentPoint::After(l) => m.after.contains(&l) && l != m.at });
        let Some(seen) = self.cell(place, temporary, at) else { return if coming() { "soon".to_owned() } else { none() } };
        let p = Drawn::of(seen.cell).permission();
        if !p.has_value() && coming() { return "soon".to_owned(); }
        // A place behind a reference is reached through it: past the
        // reference's last use there is no way to it.
        let behind_dead = place.projection.iter().enumerate().filter(|(_, step)| matches!(step, EndProjection::Deref))
            .any(|(i, _)| self.cell(&PlaceId { local: place.local, projection: place.projection[..i].to_vec() }, temporary, at)
                .is_some_and(|base| Drawn::of(base.cell).permission().reference_live == Some(false)));
        let loans: Vec<bool> = self.loans.get(&at).into_iter().flatten().filter(|(lent, _)| lent.local == place.local
            && (lent.projection.starts_with(&place.projection) || place.projection.starts_with(&lent.projection))).map(|l| l.1).collect();
        // (A dead reference that is itself borrowed stays lent.)
        let held = !loans.is_empty();
        if !p.has_value() || (p.reference_live == Some(false) || behind_dead) && !held { return none(); }
        // Emptied field by field, it holds nothing any more.
        if p.init == Init::Partly && self.table.emptied_by_fields(self.function, place,
            &|field| self.cell(field, false, at).and_then(|c| c.cell.ok())) { return none(); }
        // A value stored for a variable whose `let` isn't done yet.
        let here = match at { SegmentPoint::Edge { from, .. } => from, SegmentPoint::Before(l) | SegmentPoint::After(l) => l };
        let begun = |there: &BTreeSet<Location>| there.contains(&here) && !(matches!(at, SegmentPoint::Before(_)) && self.reads.contains(&(place.local, here)));
        if self.exists.get(&place.local).is_some_and(|there| !begun(there)) { return "soon".to_owned(); }
        let mut s = match p.init { Init::Maybe => "maybe", Init::Partly => "partly", _ if p.partial => "partly", _ => "own" }.to_owned();
        // (What restricts a part restricts the whole.)
        if loans.contains(&true) { s.push_str("+mut"); } else if !loans.is_empty() { s.push_str("+shared"); }
        s
    }
}

/// The loans the borrow checker has on each edge: the place that is lent, and
/// whether nothing else may use it (a `&mut` whose call hasn't begun yet only
/// keeps the place from being changed).
fn loans<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, points: &[SegmentPoint]) -> BTreeMap<SegmentPoint, Vec<(PlaceId, bool)>> {
    use rustc_middle::mir::BorrowKind;
    let body = &bwf.body;
    let doms = body.basic_blocks.dominators();
    let mut on = Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
    points.iter().map(|&point| {
        let (from, to) = match point { SegmentPoint::Edge { from, to } => (Some(from), to), SegmentPoint::Before(l) | SegmentPoint::After(l) => (None, l) };
        on.seek_before_primary_effect(to);
        let mut active: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
        if let Some(from) = from {
            on.seek_after_primary_effect(from);
            let out: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
            active.retain(|l| out.contains(l));
        }
        let lent = active.into_iter().filter_map(|l| {
            let loan = &bwf.borrow_set.location_map()[l];
            let exclusive = match loan.kind() { BorrowKind::Fake(_) => return None, BorrowKind::Shared => false, BorrowKind::Mut { .. } => true };
            let begun = match loan.activation_location() {
                TwoPhaseActivation::NotTwoPhase => true,
                TwoPhaseActivation::NotActivated => false,
                TwoPhaseActivation::ActivatedAt(at) => from.is_some_and(|f| at.dominates(f, doms)),
            };
            Some((PlaceId::new(tcx, loan.borrowed_place()), exclusive && begun))
        }).collect();
        (point, lent)
    }).collect()
}

/// Where each `let` variable exists: from rustc's read of the finished
/// binding on, until its storage ends.
fn existence(body: &Body<'_>) -> BTreeMap<Local, BTreeSet<Location>> {
    let mut out: BTreeMap<Local, BTreeSet<Location>> = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, st) in data.statements.iter().enumerate() {
            let StatementKind::FakeRead(read) = &st.kind else { continue };
            let (FakeReadCause::ForLet(_), Some(local)) = (&read.0, read.1.as_local()) else { continue };
            let there = out.entry(local).or_default();
            let mut work = vec![Location { block, statement_index }];
            while let Some(at) = work.pop() {
                if !there.insert(at) { continue; }
                match body[at.block].statements.get(at.statement_index) {
                    Some(s) if matches!(s.kind, StatementKind::StorageDead(l) if l == local) => {}
                    Some(_) => work.push(at.successor_within_block()),
                    None => work.extend(View::CheckedNormal.successors(body, at.block).into_iter().map(|b| b.start_location())),
                }
            }
        }
    }
    out
}

/// The row each `let`'s pattern gets its value on: the last one of what is
/// right of the `=`. (MIR writes it on the pattern's own row.)
/// (And where every expression is written.)
fn let_rows<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> (Vec<(rustc_span::Span, usize)>, Vec<rustc_span::Span>) {
    struct Lets<'tcx>(TyCtxt<'tcx>, Vec<(rustc_span::Span, usize)>, Vec<rustc_span::Span>);
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Lets<'tcx> {
        fn visit_local(&mut self, l: &'tcx rustc_hir::LetStmt<'tcx>) {
            if let (Some(init), None, false) = (l.init, l.els, l.span.from_expansion()) {
                self.1.push((l.pat.span, self.0.end_row_of(init.span.source_callsite()).0));
            }
            rustc_hir::intravisit::walk_local(self, l);
        }
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            self.2.push(e.span.source_callsite());
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut lets = Lets(tcx, Vec::new(), Vec::new());
    if let Some(def) = body.source.def_id().as_local() { rustc_hir::intravisit::Visitor::visit_body(&mut lets, tcx.hir_body_owned_by(def)); }
    (lets.1, lets.2)
}

/// Whether the place can be changed when nothing restricts it. (A `&` keeps
/// today's look: what it points to is read only.)
fn writable<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId) -> bool {
    use rustc_middle::ty::TyKind;
    let decl = &body.local_decls[place.local];
    let mut ty = decl.ty;
    let mut variant = rustc_abi::FIRST_VARIANT;
    let mut can = decl.mutability.is_mut();
    for step in &place.projection {
        match step {
            EndProjection::Deref => {
                if let TyKind::Ref(_, _, m) = ty.kind() { can = m.is_mut(); }
                let Some(inner) = ty.builtin_deref(true) else { return can };
                ty = inner;
            }
            EndProjection::Field(i) => ty = match ty.kind() {
                TyKind::Adt(adt, args) => match adt.variant(variant).fields.get(rustc_abi::FieldIdx::from_usize(*i)) { Some(f) => f.ty(tcx, args), None => return can },
                TyKind::Tuple(parts) => match parts.get(*i) { Some(t) => *t, None => return can },
                TyKind::Closure(_, args) => match args.as_closure().upvar_tys().get(*i) { Some(t) => *t, None => return can },
                _ => return can,
            },
            EndProjection::Downcast(v) => { variant = rustc_abi::VariantIdx::from_usize(*v); continue; }
            _ => match ty.builtin_index() { Some(t) => ty = t, None => return can },
        }
        variant = rustc_abi::FIRST_VARIANT;
    }
    match ty.kind() { TyKind::Ref(_, _, m) if m.is_mut() => true, _ => can }
}

/// A block's own `()`: nothing of it is written anywhere.
fn unit_value(body: &Body<'_>, at: Location) -> bool {
    use rustc_middle::mir::{Operand, Rvalue};
    matches!(body[at.block].statements.get(at.statement_index).map(|s| &s.kind), Some(StatementKind::Assign(a))
        if matches!(&a.1, Rvalue::Use(Operand::Constant(c)) if c.const_.ty().is_unit()))
}

/// A reborrow or a conversion rustc adds to a value just made. (Its span can
/// be another arm's: the one that decided the common type.)
fn adjustment(body: &Body<'_>, at: Location) -> bool {
    use rustc_middle::mir::{CastKind, Rvalue};
    let Some(StatementKind::Assign(a)) = body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return false };
    let made = |l: Local| !body.local_decls[l].is_user_variable() && l.index() > body.arg_count;
    match &a.1 {
        Rvalue::Ref(_, _, p) => p.projection.len() == 1 && matches!(p.projection[0], rustc_middle::mir::ProjectionElem::Deref) && made(p.local) && made(a.0.local),
        Rvalue::Cast(CastKind::PointerCoercion(..), op, _) => op.place().is_some_and(|p| made(p.local)),
        _ => false,
    }
}

fn graph<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, table: &StateTable, function: FunctionStart, jumps: &[ExitPoint], drawing: &DrawingColumns) -> (Graph, Meaning) {
    let body = &bwf.body;
    let rows = Rows { tcx, body };
    let runs = View::RuntimeNormal.visible(body);
    // Code no path runs, but the borrow checker goes through.
    let dead: BTreeSet<BasicBlock> = View::CheckedNormal.visible(body).difference(&runs).copied().collect();
    let seen: BTreeSet<BasicBlock> = runs.union(&dead).copied().collect();
    let next = |bb: BasicBlock| -> Vec<BasicBlock> {
        let mut to = View::RuntimeNormal.successors(body, bb);
        to.extend(View::CheckedNormal.successors(body, bb).into_iter().filter(|b| dead.contains(b)));
        to.sort();
        to.dedup();
        to.retain(|b| seen.contains(b));
        to
    };
    let (lets, exprs) = let_rows(tcx, body);
    let doms = body.basic_blocks.dominators();
    let mut g = Graph { name: facts.func.clone(), body: facts.def_id.index.as_usize(), ..Graph::default() };
    let whole = tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(facts.def_id.expect_local())).source_callsite();
    let (first, last) = (tcx.row_of(whole).0, tcx.end_row_of(whole).0);
    let file = tcx.sess.source_map().lookup_source_file(whole.lo());
    for row in first..=last { g.source.push((row, file.get_line(row - 1).map_or(String::new(), |l| l.into_owned()))); }

    // One node per location, and one before each block several paths enter.
    let mut at: BTreeMap<Location, usize> = BTreeMap::new();
    let mut entry: BTreeMap<BasicBlock, usize> = BTreeMap::new();
    for &bb in &seen {
        let incoming: Vec<_> = seen.iter().copied().filter(|&p| next(p).contains(&bb)).collect();
        if incoming.len() > 1 || incoming.iter().any(|&p| doms.dominates(bb, p)) {
            // Paths meet where the smallest expression that holds them all
            // ends; a loop goes round where its jumps back end.
            let spans = |back: bool| incoming.iter().filter(move |&&p| doms.dominates(bb, p) == back)
                .map(|&p| body[p].terminator().source_info.span.source_callsite()).filter(|s| !s.is_dummy());
            let ends = |back: bool| incoming.iter().filter(|&&p| doms.dominates(bb, p) == back
                    && matches!(body[p].terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseUnwind { .. }))
                .map(|&p| body[p].terminator().source_info.span).filter(|s| !s.is_dummy()).map(|s| tcx.end_row_of(s.source_callsite()).0).max().unwrap_or(0);
            let all = spans(false).reduce(|a, b| a.with_lo(a.lo().min(b.lo())).with_hi(a.hi().max(b.hi())));
            let whole = all.and_then(|all| exprs.iter().filter(|e| e.contains(all)).min_by_key(|e| e.hi().0 - e.lo().0)).map_or(0, |e| tcx.end_row_of(*e).0);
            let meets = if whole > 0 { whole } else { ends(false) };
            entry.insert(bb, g.nodes.len());
            g.nodes.push(Node { row: meets.min(last), loop_end: ends(true).min(last), kind: Kind::Meet, label: format!("{bb:?}") });
        }
        for i in 0..=body[bb].statements.len() {
            let loc = Location { block: bb, statement_index: i };
            let ends_scope = match body[bb].statements.get(i) {
                Some(s) => matches!(s.kind, StatementKind::StorageDead(_)),
                None => matches!(body[bb].terminator().kind, TerminatorKind::Drop { .. } | TerminatorKind::Return),
            };
            let kind = if ends_scope { Kind::ScopeEnd } else if facts.floor_exempt.contains(&loc) || unit_value(body, loc) || adjustment(body, loc) || body[bb].statements.get(i)
                .is_some_and(|s| !matches!(s.kind, StatementKind::Assign(_))) { Kind::Silent } else { Kind::Code };
            // (Where a `let` binds, its variable begins.)
            let binds = body[bb].statements.get(i).filter(|s| matches!(&s.kind, StatementKind::Assign(_))
                    || matches!(&s.kind, StatementKind::FakeRead(r) if matches!(r.0, FakeReadCause::ForLet(_))))
                .and_then(|s| lets.iter().find(|(pat, _)| pat.contains(s.source_info.span)).map(|l| l.1));
            // (A loop's own scope ends are spanned where they run, at its end;
            // their call site is the whole loop.)
            let sp = rows.span_of(loc);
            let looped = ends_scope && sp.desugaring_kind() == Some(rustc_span::DesugaringKind::ForLoop);
            let own = if looped { tcx.end_row_of(sp).0 } else { rows.own_row(loc) };
            let (row, kind) = match binds { Some(row) => (row, Kind::Code), None => (own, kind) };
            at.insert(loc, g.nodes.len());
            g.nodes.push(Node { row, loop_end: 0, kind, label: format!("{loc:?}") });
        }
    }
    let mut points: Vec<SegmentPoint> = Vec::new();
    let start = |bb: BasicBlock| entry.get(&bb).copied().unwrap_or_else(|| at[&bb.start_location()]);
    for (&loc, &n) in &at {
        if loc.statement_index < body[loc.block].statements.len() {
            let to = loc.successor_within_block();
            g.edges.push((n, at[&to], false));
            points.push(SegmentPoint::Edge { from: loc, to });
            continue;
        }
        for bb in next(loc.block) {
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
            g.nodes.push(Node { row: exit.written.0, loop_end: 0, kind: Kind::Code, label: format!("{:?}", exit.kind) });
            let (_, next, back) = g.edges[e];
            g.edges[e] = (from, jump, false);
            g.edges.push((jump, next, back));
            points.push(points[e]);
            g.tails.extend(exit.tail.iter().filter_map(|t| Some((*at.get(t)?, jump))));
            g.jumps.push(jump);
        }
    }

    // The edges into code that never runs, inside it and out of it.
    let unrun: BTreeSet<usize> = at.iter().filter(|(l, _)| dead.contains(&l.block)).map(|(_, &n)| n)
        .chain(entry.iter().filter(|(b, _)| dead.contains(b)).map(|(_, &n)| n)).collect();
    g.dead = g.edges.iter().map(|e| unrun.contains(&e.0) || unrun.contains(&e.1)).collect();

    let states = States { table, function, exists: existence(body),
        reads: body.basic_blocks.iter_enumerated().flat_map(|(block, data)| data.statements.iter().enumerate()
            .filter_map(move |(statement_index, s)| match &s.kind {
                StatementKind::FakeRead(r) if matches!(r.0, FakeReadCause::ForLet(_)) => Some((r.1.as_local()?, Location { block, statement_index })),
                _ => None,
            })).collect(),
        loans: loans(tcx, bwf, &points), made: made(tcx, body) };
    let mut hashes: Vec<u64> = drawing.timelines.keys().copied().filter(|h| drawing.fn_source_lines.get(h).is_some_and(|f| f.body == facts.def_id)).collect();
    hashes.sort_unstable();
    let id = BodyId::new(facts.def_id, facts.func.clone());
    let mut columns = Vec::new();
    for hash in hashes {
        let rap = &drawing.timelines[&hash].resource_access_point;
        if matches!(rap, ResourceAccessPoint::Function(_)) { continue; }
        let temporary = drawing.synthetic_places.get(&hash);
        let column = match temporary {
            Some(p) => Shown { places: vec![p.clone()], temporary: true },
            None => Shown { places: drawing.column_places.get(&hash).cloned().unwrap_or_default(), temporary: false },
        };
        let Some(first) = column.places.first() else { continue };
        let info = facts.columns.iter().find(|c| c.place == *first);
        let needs_drop = info.map_or(!rap.never_drops(), |i| i.needs_drop);
        let reference = match rap { ResourceAccessPoint::MutRef(_) => "mut", ResourceAccessPoint::StaticRef(_) => "ref", _ => "own" };
        let list: Vec<String> = points.iter().map(|&p| states.of(&column, p)).collect();
        let enters = if column.places.iter().any(|p| p.local.index() <= body.arg_count) { states.of(&column, SegmentPoint::Before(Location::START)) } else { "-".to_owned() };
        let mut marks = Vec::new();
        let mut events = Vec::new();
        for ev in facts.rows.iter().flat_map(|r| &r.facts) {
            if ev.drop_route == crate::facts::DropRoute::Unwind { continue; }
            let own = ev.place.as_ref().is_some_and(|p| column.places.contains(p))
                || matches!(&ev.fact, Fact::TempDrop { place, .. } if column.places.contains(place));
            // (A move out of a part is seen on the whole as well.)
            let part = !own && matches!(&ev.fact, Fact::Move { .. }) && ev.place.as_ref().is_some_and(|p| column.places.iter().any(|c|
                c.local == p.local && p.projection.starts_with(&c.projection)));
            // (The drop of the whole drops each part.)
            let within = !own && matches!(&ev.fact, Fact::Drop { .. }) && ev.place.as_ref().is_some_and(|p| column.places.iter().any(|c|
                c.local == p.local && c.projection.starts_with(&p.projection)));
            if !own && !part && !within { continue; }
            let Some(&node) = at.get(&ev.occurrence.at) else { continue };
            let what = match &ev.fact {
                _ if part => "part",
                Fact::Init { .. } => "init", Fact::Move { .. } => "move", Fact::Copy { .. } => "copy", Fact::Borrow { .. } => "borrow",
                Fact::Repoint { .. } => "repoint", Fact::Drop { .. } | Fact::TempDrop { .. } => "drop", Fact::ScopeEnd { .. } => "scope", _ => continue,
            };
            marks.push(Mark { node, what: what.to_owned() });
            events.push(Some(EffectId::of(tcx, body, facts, ev, &id)));
        }
        // (A call that never comes back ends the path with what it holds.)
        for &bb in runs.iter().filter(|&&bb| matches!(body[bb].terminator().kind, TerminatorKind::Call { .. }) && View::RuntimeNormal.successors(body, bb).is_empty()) {
            if needs_drop {
                marks.push(Mark { node: at[&body.terminator_loc(bb)], what: "never".to_owned() });
                events.push(None);
            }
        }
        g.columns.push(Column { name: rap.name().clone(), hash, reference: reference.to_owned(),
            places: column.places.iter().map(crate::facts::draw_model::synthetic_name).collect::<Vec<_>>().join(","),
            needs_drop, writable: reference != "ref" && writable(tcx, body, first), enters, states: list, marks });
        columns.push((column.places, events));
    }
    (g, Meaning { points, columns })
}
