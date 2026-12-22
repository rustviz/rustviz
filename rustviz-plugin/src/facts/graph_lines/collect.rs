//! A body as a plain graph, for `lines`.
use super::lines::{Column, Graph, Mark, Node};
use super::rows::Kind;
use crate::facts::draw_model::{exits::{ExitPoint, ExitTarget}, Drawn};
use crate::facts::graph::View;
use crate::facts::rows::{points::Points, Rows};
use crate::facts::schema::{EndProjection, Fact, PlaceId, SegmentPoint};
use crate::body_columns::DrawingColumns;
use crate::facts::table::{FunctionStart, Init, RowPlanColumn, StateTable};
use crate::facts::BodyFacts;
use crate::row_space::RowOf;
use crate::svg_generator::data::ResourceAccessPoint;
use rustc_borrowck::consumers::{BodyWithBorrowckFacts, Borrows, TwoPhaseActivation};
use rustc_mir_dataflow::Analysis;
use rustc_middle::mir::{AggregateKind, BasicBlock, Body, FakeReadCause, Local, Location, Operand, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn write<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, table: &StateTable, function: FunctionStart, jumps: &[ExitPoint], drawing: &DrawingColumns) {
    let graph = graph(tcx, bwf, facts, table, function, jumps, drawing);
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
}

/// What the drawing's column stands for: the variables of one name in scopes
/// apart, or a temporary.
struct Shown { places: Vec<PlaceId>, temporary: bool }

struct States<'a> {
    table: &'a StateTable,
    function: FunctionStart,
    exists: BTreeMap<Local, BTreeSet<Location>>,
    reads: BTreeSet<(Local, Location)>,
    loans: Vec<Vec<(PlaceId, bool)>>,
    made: Vec<Made>,
    barred: super::barred::Barred,
    /// The blocks before each block's start.
    before: BTreeMap<BasicBlock, Vec<Location>>,
}

/// A value made for a part of a struct or tuple that is put together later:
/// the part, the point that makes it, and the points from there on. (What
/// is written as a constant has no point in MIR: its node stands for it.)
struct Made { place: PlaceId, at: Option<Location>, node: Option<usize>, after: BTreeSet<Location> }

/// One edge's place in MIR.
#[derive(Clone, Copy)]
struct Point {
    at: SegmentPoint,
    /// The edge is a call's own, from where its arguments are done to its
    /// end: the call.
    during: Option<Location>,
    /// The node it leaves.
    from: usize,
}

/// A part of a value that is put together at a point.
enum Part { Made(Local), Written(rustc_span::Span) }

/// Each struct or tuple a body puts together: where, and its parts with their
/// places, in the order they are written.
fn wholes<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, stores: &BTreeMap<Local, Vec<Location>>) -> Vec<(Location, Vec<(PlaceId, Part)>)> {
    let mut out = Vec::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, s) in data.statements.iter().enumerate() {
            let StatementKind::Assign(a) = &s.kind else { continue };
            let Rvalue::Aggregate(kind, operands) = &a.1 else { continue };
            let whole = match &**kind { AggregateKind::Tuple => true, AggregateKind::Adt(def, .., None) => tcx.adt_def(*def).is_struct(), _ => false };
            if !whole { continue; }
            let mut parts = Vec::new();
            for (i, operand) in operands.iter_enumerated() {
                let mut place = PlaceId::new(tcx, a.0);
                place.projection.push(EndProjection::Field(i.index()));
                match operand {
                    Operand::Move(from) => {
                        let Some(l) = from.as_local().filter(|&l| !body.local_decls[l].is_user_variable() && l.index() > body.arg_count) else { continue };
                        let Some(first) = stores.get(&l).and_then(|s| s.first()) else { continue };
                        parts.push((body.source_info(*first).span.source_callsite().lo(), place, Part::Made(l)));
                    }
                    Operand::Constant(c) => parts.push((c.span.source_callsite().lo(), place, Part::Written(c.span.source_callsite()))),
                    _ => {}
                }
            }
            parts.sort_by_key(|p| p.0);
            out.push((Location { block, statement_index }, parts.into_iter().map(|p| (p.1, p.2)).collect()));
        }
    }
    out
}

/// Where each compiler temporary gets its value.
fn stores(body: &Body<'_>) -> BTreeMap<Local, Vec<Location>> {
    let mut out: BTreeMap<Local, Vec<Location>> = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        for (statement_index, s) in data.statements.iter().enumerate() {
            if let StatementKind::Assign(a) = &s.kind { if let Some(l) = a.0.as_local() { out.entry(l).or_default().push(Location { block, statement_index }); } }
        }
        if let TerminatorKind::Call { destination, .. } = &data.terminator().kind {
            if let Some(l) = destination.as_local() { out.entry(l).or_default().push(body.terminator_loc(block)); }
        }
    }
    out
}

/// The points from one on, up to another.
fn until(body: &Body<'_>, from: Location, done: Location) -> BTreeSet<Location> {
    let (mut after, mut work) = (BTreeSet::new(), vec![from]);
    while let Some(l) = work.pop() {
        if l == done || !after.insert(l) { continue; }
        if l.statement_index < body[l.block].statements.len() { work.push(l.successor_within_block()); }
        else { work.extend(View::RuntimeNormal.successors(body, l.block).into_iter().map(|b| b.start_location())); }
    }
    after
}

impl States<'_> {
    fn cell(&self, place: &PlaceId, temporary: bool, at: SegmentPoint) -> Option<crate::facts::table::ObservedCell<'_>> {
        let places = if temporary { &[][..] } else { std::slice::from_ref(place) };
        self.table.row_plan_cell(self.function, RowPlanColumn { places, synthetic: temporary.then_some(place) }, at)
    }

    /// What a column shows on one side of an edge. `-`: nothing.
    fn of(&self, column: &Shown, edge: usize, point: Point) -> String {
        column.places.iter().map(|p| self.of_place(p, column.temporary, edge, point)).find(|s| s != "-").unwrap_or_else(|| "-".to_owned())
    }

    fn of_place(&self, place: &PlaceId, temporary: bool, edge: usize, point: Point) -> String {
        let at = point.at;
        let none = || "-".to_owned();
        // Its value is made already, but the whole it goes into isn't yet.
        let coming = || self.made.iter().any(|m| place.local == m.place.local && place.projection.starts_with(&m.place.projection)
            && (m.node == Some(point.from) || match at { SegmentPoint::Edge { from, .. } => m.after.contains(&from), SegmentPoint::Before(l) | SegmentPoint::After(l) => m.after.contains(&l) && Some(l) != m.at }));
        let Some(seen) = self.cell(place, temporary, at) else { return if coming() { "soon".to_owned() } else { none() } };
        let p = Drawn::of(seen.cell).permission();
        if !p.has_value() && coming() { return "soon".to_owned(); }
        // A place behind a reference is reached through it: past the
        // reference's last use there is no way to it.
        let behind_dead = place.projection.iter().enumerate().filter(|(_, step)| matches!(step, EndProjection::Deref))
            .any(|(i, _)| self.cell(&PlaceId { local: place.local, projection: place.projection[..i].to_vec() }, temporary, at)
                .is_some_and(|base| Drawn::of(base.cell).permission().reference_live == Some(false)));
        let loans: Vec<bool> = self.loans.get(edge).into_iter().flatten().filter(|(lent, _)| lent.local == place.local
            && (lent.projection.starts_with(&place.projection) || place.projection.starts_with(&lent.projection))).map(|l| l.1).collect();
        // (A dead reference that is itself borrowed stays lent.)
        let held = !loans.is_empty();
        if !p.has_value() || (p.reference_live == Some(false) || behind_dead) && !held { return none(); }
        // Emptied field by field, it holds nothing any more.
        if p.init == Init::Partly && crate::svg_generator::svg_frontend::titles::trunk_ends_at_fields(self.table, self.function, place,
            &|field| self.cell(field, false, at).and_then(|c| c.cell.ok())) { return none(); }
        // A value stored for a variable whose `let` isn't done yet.
        let here = match at { SegmentPoint::Edge { from, .. } => from, SegmentPoint::Before(l) | SegmentPoint::After(l) => l };
        let begun = |there: &BTreeSet<Location>| there.contains(&here) && !(matches!(at, SegmentPoint::Before(_)) && self.reads.contains(&(place.local, here)));
        if self.exists.get(&place.local).is_some_and(|there| !begun(there)) { return "soon".to_owned(); }
        // It holds its value, but what that borrows is gone.
        let barred = self.barred.get(&place.local).is_some_and(|after| match at {
            SegmentPoint::Edge { from, .. } => after.contains(&from),
            SegmentPoint::Before(l) | SegmentPoint::After(l) => self.before.get(&l.block).into_iter().flatten().any(|p| after.contains(p)),
        });
        if barred { return "barred".to_owned(); }
        let mut s = match p.init { Init::Maybe => "maybe", Init::Partly => "partly", _ if p.partial => "partly", _ => "own" }.to_owned();
        // (What restricts a part restricts the whole.)
        if loans.contains(&true) { s.push_str("+mut"); } else if !loans.is_empty() { s.push_str("+shared"); }
        s
    }
}

/// The loans the borrow checker has on each edge: the place that is lent, and
/// whether nothing else may use it. A `&mut` for a call only keeps its place
/// from being changed until the call begins; while the call runs, whatever
/// it runs on the way (a closure's body), the place is the call's.
fn loans<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, points: &[Point]) -> Vec<Vec<(PlaceId, bool)>> {
    use rustc_middle::mir::BorrowKind;
    let body = &bwf.body;
    let doms = body.basic_blocks.dominators();
    let mut on = Borrows::new(tcx, body, &bwf.region_inference_context, &bwf.borrow_set).iterate_to_fixpoint(tcx, body, None).into_results_cursor(body);
    points.iter().map(|point| {
        let (from, to) = match (point.during, point.at) {
            (Some(call), _) => (None, call),
            (_, SegmentPoint::Edge { from, to }) => (Some(from), to),
            (_, SegmentPoint::Before(l) | SegmentPoint::After(l)) => (None, l),
        };
        on.seek_before_primary_effect(to);
        let mut active: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
        if let Some(from) = from {
            on.seek_after_primary_effect(from);
            let out: BTreeSet<usize> = on.get().iter().map(|l| l.index()).collect();
            active.retain(|l| out.contains(l));
        }
        // (What has begun: everything up to the edge's start, or the call.)
        let begun = point.during.or(from);
        active.into_iter().filter_map(|l| {
            let loan = &bwf.borrow_set.location_map()[l];
            let exclusive = match loan.kind() { BorrowKind::Fake(_) => return None, BorrowKind::Shared => false, BorrowKind::Mut { .. } => true };
            let begun = match loan.activation_location() {
                TwoPhaseActivation::NotTwoPhase => true,
                TwoPhaseActivation::NotActivated => false,
                TwoPhaseActivation::ActivatedAt(at) => begun.is_some_and(|f| at.dominates(f, doms)),
            };
            Some((PlaceId::new(tcx, loan.borrowed_place()), exclusive && begun))
        }).collect()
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
                    None => work.extend(body[at.block].terminator().successors().map(|b| b.start_location())),
                }
            }
        }
    }
    out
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

fn graph<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, table: &StateTable, function: FunctionStart, jumps: &[ExitPoint], drawing: &DrawingColumns) -> Graph {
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
    let places = Points::new(&rows, &facts.floor_exempt);
    let doms = body.basic_blocks.dominators();
    let mut g = Graph { name: facts.func.clone(), body: facts.def_id.index.as_usize(), ..Graph::default() };
    let whole = tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(facts.def_id.expect_local())).source_callsite();
    let (first, last) = (tcx.row_of(whole).0, tcx.end_row_of(whole).0);
    let file = tcx.sess.source_map().lookup_source_file(whole.lo());
    for row in first..=last { g.source.push((row, crate::row_space::shown_line(row), file.get_line(row - 1).map_or(String::new(), |l| l.into_owned()))); }

    // One node per location, and one before each block several paths enter.
    let mut at: BTreeMap<Location, usize> = BTreeMap::new();
    let mut entry: BTreeMap<BasicBlock, usize> = BTreeMap::new();
    // A call begins where its arguments are done and ends on its last row.
    let mut begin: BTreeMap<Location, usize> = BTreeMap::new();
    for &bb in &seen {
        let incoming: Vec<_> = seen.iter().copied().filter(|&p| next(p).contains(&bb)).collect();
        if incoming.len() > 1 || incoming.iter().any(|&p| doms.dominates(bb, p)) {
            let from = |back: bool| incoming.iter().copied().filter(move |&p| doms.dominates(bb, p) == back);
            entry.insert(bb, g.nodes.len());
            g.nodes.push(Node { row: places.meet(from(false)).min(last), loop_end: places.round(from(true)).min(last), kind: Kind::Meet, label: format!("{bb:?}") });
        }
        for i in 0..=body[bb].statements.len() {
            let loc = Location { block: bb, statement_index: i };
            let (row, kind) = places.of(loc);
            if i == body[bb].statements.len() && matches!(body[bb].terminator().kind, TerminatorKind::Call { .. }) {
                begin.insert(loc, g.nodes.len());
                g.nodes.push(Node { row, loop_end: 0, kind: Kind::Silent, label: format!("{loc:?} begins") });
            }
            at.insert(loc, g.nodes.len());
            g.nodes.push(Node { row, loop_end: 0, kind, label: format!("{loc:?}") });
        }
    }
    let mut points: Vec<Point> = Vec::new();
    let into = |l: Location| begin.get(&l).copied().unwrap_or_else(|| at[&l]);
    let start = |bb: BasicBlock| entry.get(&bb).copied().unwrap_or_else(|| into(bb.start_location()));
    let mut edge = |g: &mut Graph, from: usize, to: usize, back: bool, at: SegmentPoint, during: Option<Location>| {
        g.edges.push((from, to, back));
        points.push(Point { at, during, from });
    };
    for (&loc, &n) in &at {
        if let Some(&b) = begin.get(&loc) {
            let before = match loc.statement_index.checked_sub(1) {
                Some(i) => SegmentPoint::Edge { from: Location { statement_index: i, ..loc }, to: loc },
                None => SegmentPoint::Before(loc),
            };
            edge(&mut g, b, n, false, before, Some(loc));
        }
        if loc.statement_index < body[loc.block].statements.len() {
            let to = loc.successor_within_block();
            edge(&mut g, n, into(to), false, SegmentPoint::Edge { from: loc, to }, None);
            continue;
        }
        for bb in next(loc.block) {
            edge(&mut g, n, start(bb), doms.dominates(bb, loc.block), SegmentPoint::Edge { from: loc, to: bb.start_location() }, None);
        }
    }
    for (&bb, &n) in &entry { edge(&mut g, n, into(bb.start_location()), false, SegmentPoint::Before(bb.start_location()), None); }
    g.start = start(rustc_middle::mir::START_BLOCK);
    // A jump is where the source has it; MIR may have no code for it.
    for exit in jumps.iter().filter(|e| e.target != ExitTarget::Diverge) {
        for (from, to) in &exit.departure {
            let (Some(&from), Some(to)) = (at.get(from), at.get(to).map(|_| into(*to))) else { continue };
            let Some(e) = (0..g.edges.len()).find(|&e| g.edges[e].0 == from
                && (g.edges[e].1 == to || g.nodes[g.edges[e].1].kind == Kind::Meet && g.edges.iter().any(|x| x.0 == g.edges[e].1 && x.1 == to))) else { continue };
            let jump = g.nodes.len();
            g.nodes.push(Node { row: exit.written.0, loop_end: 0, kind: Kind::Code, label: format!("{:?}", exit.kind) });
            let (_, next, back) = g.edges[e];
            g.edges[e] = (from, jump, false);
            g.edges.push((jump, next, back));
            points.push(Point { from: jump, ..points[e] });
            g.tails.extend(exit.tail.iter().flat_map(|t| at.get(t).into_iter().chain(begin.get(t))).map(|&t| (t, jump)));
            g.jumps.push(jump);
        }
    }

    let mut hashes: Vec<u64> = drawing.timelines.keys().copied().filter(|h| drawing.fn_source_lines.get(h).is_some_and(|f| f.body == facts.def_id)).collect();
    hashes.sort_unstable();
    let shown: BTreeSet<&PlaceId> = hashes.iter().flat_map(|h| drawing.column_places.get(h).into_iter().flatten()).collect();
    let stores = stores(body);
    let mut made: Vec<Made> = Vec::new();
    for (done, parts) in wholes(tcx, body, &stores) {
        // (The last thing that ran of the whole, as a node: the next part
        // written as a constant comes after it.)
        let whole = body.source_info(done).span.source_callsite();
        let mut first = done;
        while let Some(i) = first.statement_index.checked_sub(1) {
            let prior = Location { statement_index: i, ..first };
            if !whole.contains(body.source_info(prior).span.source_callsite()) { break; }
            first = prior;
        }
        let mut last = first.statement_index.checked_sub(1).and_then(|i| at.get(&Location { statement_index: i, ..first })).copied()
            .or_else(|| entry.get(&first.block).copied());
        for (place, part) in parts {
            match part {
                Part::Made(l) => {
                    let at_all = &stores[&l];
                    for &from in at_all { made.push(Made { place: place.clone(), at: Some(from), node: None, after: until(body, from, done) }); }
                    last = if let [one] = at_all.as_slice() { at.get(one).copied() } else { None };
                }
                Part::Written(span) => {
                    let row = tcx.end_row_of(span).0;
                    if !shown.contains(&place) || row >= places.of(done).0 { continue; }
                    let Some(e) = last.and_then(|n| { let mut out = (0..g.edges.len()).filter(|&e| g.edges[e].0 == n); out.next().filter(|_| out.next().is_none()) }) else { continue };
                    let node = g.nodes.len();
                    g.nodes.push(Node { row, loop_end: 0, kind: Kind::Code, label: "written".to_owned() });
                    let (from, to, back) = g.edges[e];
                    g.edges[e] = (from, node, false);
                    g.edges.push((node, to, back));
                    points.push(Point { from: node, ..points[e] });
                    let next = match points[e].at { SegmentPoint::Edge { to, .. } => to, SegmentPoint::Before(l) | SegmentPoint::After(l) => l };
                    made.push(Made { place, at: None, node: Some(node), after: until(body, next, done) });
                    last = Some(node);
                }
            }
        }
    }

    // The edges into code that never runs, inside it and out of it.
    let unrun: BTreeSet<usize> = at.iter().chain(&begin).filter(|(l, _)| dead.contains(&l.block)).map(|(_, &n)| n)
        .chain(entry.iter().filter(|(b, _)| dead.contains(b)).map(|(_, &n)| n)).collect();
    g.dead = g.edges.iter().map(|e| unrun.contains(&e.0) || unrun.contains(&e.1)).collect();

    let states = States { table, function, exists: existence(body),
        reads: body.basic_blocks.iter_enumerated().flat_map(|(block, data)| data.statements.iter().enumerate()
            .filter_map(move |(statement_index, s)| match &s.kind {
                StatementKind::FakeRead(r) if matches!(r.0, FakeReadCause::ForLet(_)) => Some((r.1.as_local()?, Location { block, statement_index })),
                _ => None,
            })).collect(),
        loans: loans(tcx, bwf, &points), made,
        barred: super::barred::barred(tcx, bwf, &shown.iter().map(|p| p.local).collect()),
        before: body.basic_blocks.indices().map(|b| (b, seen.iter().filter(|&&p| next(p).contains(&b)).map(|&p| body.terminator_loc(p)).collect())).collect() };
    for hash in hashes {
        let rap = &drawing.timelines[&hash].resource_access_point;
        if matches!(rap, ResourceAccessPoint::Function(_)) { continue; }
        let temporary = drawing.synthetic_places.get(&hash);
        let column = match temporary {
            Some(p) => Shown { places: vec![p.clone()], temporary: true },
            None => Shown { places: drawing.column_places.get(&hash).cloned().unwrap_or_default(), temporary: false },
        };
        let Some(first) = column.places.first() else {
            // (A `static` is there whenever the program runs: it has no
            // place in any body, only its row.)
            g.columns.push(Column { name: rap.name().clone(), hash, reference: "own".to_owned(), places: String::new(), needs_drop: false, writable: false,
                enters: "-".to_owned(), given: true, states: vec!["-".to_owned(); points.len()], marks: Vec::new() });
            continue;
        };
        let info = facts.columns.iter().find(|c| c.place == *first);
        let needs_drop = info.map_or(!rap.never_drops(), |i| i.needs_drop);
        let reference = match rap { ResourceAccessPoint::MutRef(_) => "mut", ResourceAccessPoint::StaticRef(_) => "ref", _ => "own" };
        let list: Vec<String> = points.iter().enumerate().map(|(i, &p)| states.of(&column, i, p)).collect();
        let argument = |p: &PlaceId| p.local.index() > 0 && p.local.index() <= body.arg_count;
        let from_start = Point { at: SegmentPoint::Before(Location::START), during: None, from: usize::MAX };
        let enters = if column.places.iter().any(argument) { states.of(&column, usize::MAX, from_start) } else { "-".to_owned() };
        let given = column.places.iter().any(|p| argument(p) && p.projection.is_empty());
        let mut marks = Vec::new();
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
        }
        // (A call that never comes back ends the path with what it holds.)
        for &bb in runs.iter().filter(|&&bb| matches!(body[bb].terminator().kind, TerminatorKind::Call { .. }) && View::RuntimeNormal.successors(body, bb).is_empty()) {
            if needs_drop { marks.push(Mark { node: at[&body.terminator_loc(bb)], what: "never".to_owned() }); }
        }
        g.columns.push(Column { name: rap.name().clone(), hash, reference: reference.to_owned(),
            places: column.places.iter().map(crate::facts::draw_model::synthetic_name).collect::<Vec<_>>().join(","),
            needs_drop, writable: reference != "ref" && writable(tcx, body, first), enters, given, states: list, marks });
    }
    g
}
