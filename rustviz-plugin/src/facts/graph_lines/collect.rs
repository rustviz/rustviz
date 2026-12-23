//! A body as a plain graph, for `lines`.
use super::lines::{Column, Graph, Mark, Node, State};
use super::rows::Kind;
use crate::facts::left::{is_part, together, type_of, ToDrop};
use super::ends::End;
use super::states::{accesses, until, writable, Access, Act, Guards, Made, Point, States};
use crate::body_columns::DrawingColumns;
use super::marks::{Behind, Meaning};
use crate::facts::effects::{BodyId, EffectId};
use crate::facts::exits::{ExitPoint, ExitTarget};
use crate::facts::graph::View;
use crate::facts::marks::{Arm, Because, Gone};
use crate::facts::rows::{points::Points, Rows};
use crate::facts::schema::{DropHow, EndProjection, Fact, PlaceId, SegmentPoint, TempValue};
use crate::facts::BodyFacts;
use crate::row_space::RowOf;
use crate::svg_generator::data::ResourceAccessPoint;
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{AggregateKind, BasicBlock, Body, BorrowKind, Local, Location, Operand, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_mir_dataflow::move_paths::MoveData;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

/// A body's columns, ready to be drawn.
pub(crate) fn columns<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, jumps: &[ExitPoint], loan_ends: &[(Location, PlaceId, PlaceId)], unheld: &[(Location, PlaceId, Location, usize)], arms: &dyn Fn(BasicBlock) -> Vec<Arm>, called: super::arrows::Called<'_>, name: &dyn Fn(Location) -> String, drawing: &DrawingColumns) -> super::marks::Lines {
    let (graph, mut meaning) = graph(tcx, bwf, facts, jumps, loan_ends, unheld, drawing);
    meaning.arms = meaning.points.iter().map(|p| match *p {
        SegmentPoint::Edge { from, to } => { let mut all = arms(from.block); for a in arms(to.block) { if !all.contains(&a) { all.push(a); } } all }
        SegmentPoint::Before(l) | SegmentPoint::After(l) => arms(l.block),
    }).collect();
    let drawn = super::lines::draw(&graph);
    if let Some(dir) = std::env::var_os("RV3_GRAPH_LINES_OUT").map(std::path::PathBuf::from) {
        let name: String = facts.func.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        let name = format!("{name}.b{}", graph.body);
        let out = |ext: &str, text: String| if let Err(e) = std::fs::write(dir.join(format!("{name}.{ext}")), text) {
            eprintln!("rustviz: couldn't write {name}.{ext}: {e}");
        };
        out("graph", graph.to_text());
        out("lines", super::lines::to_text(&drawn));
        out("svg", super::svg::render(&graph, &drawn));
    }
    let mut lines = super::marks::shown(&graph, drawn, &meaning);
    lines.ways = meaning.ways;
    lines.back = meaning.back;
    lines.onward = meaning.onward;
    lines.arrows = super::arrows::arrows(&lines, meaning.columns.iter().map(|c| &c.places[..]).collect(), &meaning.flows, &meaning.held, &lines.back, called, &|l| meaning.loans.get(&l).copied(), &meaning.given);
    let id = BodyId::new(facts.def_id, facts.func.clone());
    let guards = Guards::new(&bwf.body);
    let events: Vec<(EffectId, Option<PlaceId>)> = facts.rows.iter().flat_map(|r| &r.facts).filter(|e| e.drop_route != crate::facts::DropRoute::Unwind).map(|e| (EffectId::of(tcx, &bwf.body, facts, e, &id), e.place.clone().map(|p| guards.stands_for(p)))).collect();
    super::arrows::events(&mut lines.arrows, &meaning.columns.iter().map(|c| &c.places[..]).collect::<Vec<_>>(), &events, &|b| View::RuntimeNormal.successors(&bwf.body, b));
    if let Some(dir) = std::env::var_os("RV3_GRAPH_LINES_OUT").map(std::path::PathBuf::from) {
        let func: String = facts.func.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).collect();
        if let Err(e) = std::fs::write(dir.join(format!("{func}.b{}.arrows", graph.body)), super::arrows::to_text(&lines, &lines.arrows, name)) { eprintln!("rustviz: {e}"); }
    }
    lines
}

/// A part of a value that is put together at a point.
enum Part { Made(Local), Written(rustc_span::Span) }

/// Each struct or tuple a body puts together: where, and its parts with their
/// places, in the order they are written.
fn wholes<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, stores: &BTreeMap<Local, Vec<Location>>) -> Vec<(Location, Vec<(PlaceId, Part)>)> {
    let mut out = Vec::new();
    for (block, data) in body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup) {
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

/// The value of a `let` with branches in its branches, which rustc gathers in a
/// place of its own first: each branch gives it to the variable, as the outer
/// ones do.
#[derive(Default)]
pub(super) struct Gathered {
    /// Where a branch stores it: the variable, and where that gets it in MIR.
    pub at: BTreeMap<Location, (PlaceId, Location)>,
    pub done: BTreeSet<Location>,
}

fn gathered(body: &Body<'_>, stores: &BTreeMap<Local, Vec<Location>>, row: &dyn Fn(Location) -> usize) -> Gathered {
    let exists = super::states::existence(body);
    // (`&*t`: a reference that is passed on.)
    let from = |l: Location| -> Option<(Local, Local)> {
        let StatementKind::Assign(a) = &body[l.block].statements.get(l.statement_index)?.kind else { return None };
        let of = match &a.1 {
            Rvalue::Use(Operand::Move(p) | Operand::Copy(p), ..) | Rvalue::Cast(_, Operand::Move(p) | Operand::Copy(p), _) => p.as_local()?,
            Rvalue::Ref(_, BorrowKind::Shared, p) if matches!(p.projection[..], [ProjectionElem::Deref]) => p.local,
            _ => return None,
        };
        (!body.local_decls[of].is_user_variable() && of.index() > body.arg_count).then_some((a.0.as_local()?, of))
    };
    let branches = |of: Local| -> Vec<Location> {
        let (mut all, mut met, mut open) = (Vec::new(), BTreeSet::new(), vec![of]);
        while let Some(t) = open.pop() {
            if !met.insert(t) { continue; }
            for &l in stores.get(&t).into_iter().flatten() {
                match from(l).filter(|(_, of)| stores.get(of).is_some_and(|s| s.len() > 1)) { Some((_, of)) => open.push(of), None => all.push(l) }
            }
        }
        all
    };
    let mut out = Gathered::default();
    for (&v, all) in stores.iter().filter(|(v, _)| body.local_decls[**v].is_user_variable()) {
        for &done in all.iter().filter(|l| !body[l.block].is_cleanup).filter(|l| exists.get(&v).is_some_and(|there| !there.contains(l))) {
            let Some((_, of)) = from(done) else { continue };
            let each = branches(of);
            if each.len() < 2 || each.iter().any(|&l| row(l) >= row(done)) { continue; }
            out.done.insert(done);
            out.at.extend(each.into_iter().map(|l| (l, (PlaceId::local(v), done))));
        }
    }
    out
}

/// The edges that lead back to a block the path came through: each loop's way
/// round. (A `#[loop_match]` can go from any arm to any other. Such a loop has
/// no one start that all ways in lead through.)
fn rounds(blocks: &BTreeSet<BasicBlock>, next: &dyn Fn(BasicBlock) -> Vec<BasicBlock>) -> BTreeSet<(BasicBlock, BasicBlock)> {
    let mut back = BTreeSet::new();
    let mut met = BTreeSet::new();
    for &from in blocks {
        if !met.insert(from) { continue; }
        // The path, and what each block on it has still to go to.
        let mut path = vec![(from, next(from))];
        while let Some((at, left)) = path.last_mut() {
            let at = *at;
            let Some(to) = left.pop() else { path.pop(); continue };
            if path.iter().any(|p| p.0 == to) { back.insert((at, to)); } else if met.insert(to) { path.push((to, next(to))); }
        }
    }
    back
}

fn graph<'tcx>(tcx: TyCtxt<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, jumps: &[ExitPoint], loan_ends: &[(Location, PlaceId, PlaceId)], unheld: &[(Location, PlaceId, Location, usize)], drawing: &DrawingColumns) -> (Graph, Meaning) {
    let body = &bwf.body;
    let rows = Rows { tcx, body };
    // (A function no path of which can run still begins: it has its
    // parameters.)
    let mut runs = View::RuntimeNormal.visible(body);
    runs.insert(rustc_middle::mir::START_BLOCK);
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
    let round = rounds(&seen, &next);
    let onward: super::ends::Onward = seen.iter().map(|&b| (b, next(b).into_iter().filter(|&to| !round.contains(&(b, to))).collect())).collect::<BTreeMap<_, _>>().into();
    let mut g = Graph { name: facts.func.clone(), body: facts.def_id.index.as_usize(), ..Graph::default() };
    let whole = tcx.hir_span_with_body(tcx.local_def_id_to_hir_id(facts.def_id.expect_local())).source_callsite();
    let (first, last) = (tcx.row_of(whole).0, tcx.end_row_of(whole).0);
    let file = tcx.sess.source_map().lookup_source_file(whole.lo());
    for row in first..=last { g.source.push((row, crate::row_space::shown_line(row), crate::utils::xml_chars(file.get_line(row - 1).map_or(String::new(), |l| l.into_owned())))); }

    // One node per location, and one before each block several paths enter.
    let mut at: BTreeMap<Location, usize> = BTreeMap::new();
    let mut entry: BTreeMap<BasicBlock, usize> = BTreeMap::new();
    // A call begins where its arguments are done and ends on its last row.
    let mut begin: BTreeMap<Location, usize> = BTreeMap::new();
    let mut into: BTreeMap<BasicBlock, Vec<BasicBlock>> = BTreeMap::new();
    for &p in &seen { for to in next(p) { into.entry(to).or_default().push(p); } }
    for &bb in &seen {
        let incoming = into.remove(&bb).unwrap_or_default();
        if incoming.len() > 1 || incoming.iter().any(|&p| round.contains(&(p, bb))) {
            let from = |back: bool| { let round = &round; incoming.iter().copied().filter(move |&p| round.contains(&(p, bb)) == back) };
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
            edge(&mut g, n, start(bb), round.contains(&(loc.block, bb)), SegmentPoint::Edge { from: loc, to: bb.start_location() }, None);
        }
    }
    for (&bb, &n) in &entry { edge(&mut g, n, into(bb.start_location()), false, SegmentPoint::Before(bb.start_location()), None); }
    g.start = start(rustc_middle::mir::START_BLOCK);
    // A jump is where the source has it; MIR may have no code for it.
    for exit in jumps.iter().filter(|e| e.target != ExitTarget::Diverge) {
        for (from, to) in &exit.departure {
            // (`break if stop { return x; } else { 1 }`: no way out starts on another.)
            if jumps.iter().any(|o| !std::ptr::eq(o, exit) && o.tail.contains(from) && o.tail.contains(to) && !o.departure.contains(&(*from, *to))) { continue; }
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

    let stores = stores(body);
    let gathered = gathered(body, &stores, &|l| places.of(l).0);
    let mut hashes: Vec<u64> = drawing.timelines.keys().copied().filter(|h| drawing.fn_source_lines.get(h).is_some_and(|f| f.body == facts.def_id)).collect();
    hashes.sort_unstable();
    let shown: BTreeSet<&PlaceId> = hashes.iter().flat_map(|h| drawing.column_places.get(h).into_iter().flatten()).collect();
    let mut made: Vec<Made> = gathered.at.iter().map(|(&l, (place, done))| Made { place: place.clone(), at: Some(l), node: None, after: until(body, l, *done) }).collect();
    for (done, parts) in wholes(tcx, body, &stores) {
        // Its first point: back through what runs on every way to it. (The
        // other parts can have calls and branches of their own.)
        let whole = body.source_info(done).span.source_callsite();
        let mut first = done;
        while let Some(prior) = first.statement_index.checked_sub(1).map(|i| Location { statement_index: i, ..first })
            .or_else(|| doms.immediate_dominator(first.block).map(|b| body.terminator_loc(b))) {
            if !whole.contains(body.source_info(prior).span.source_callsite()) { break; }
            first = prior;
        }
        // A part written as a constant comes after the part before it; the
        // first one before all that runs of the whole.
        let mut last: Option<usize> = None;
        let mut lost = false;
        for (place, part) in parts {
            match part {
                Part::Made(l) => {
                    let at_all = &stores[&l];
                    for &from in at_all { made.push(Made { place: place.clone(), at: Some(from), node: None, after: until(body, from, done) }); }
                    last = if let [one] = at_all.as_slice() { at.get(one).copied() } else { None };
                    lost = last.is_none();
                }
                Part::Written(span) => {
                    let row = tcx.end_row_of(span).0;
                    if lost || !shown.contains(&place) || row >= places.of(done).0 { continue; }
                    let before = into(first);
                    let mut there = (0..g.edges.len()).filter(|&e| match last { Some(n) => g.edges[e].0 == n, None => g.edges[e].1 == before });
                    let e = match (there.next(), there.next()) {
                        (Some(e), None) => e,
                        // (Nothing runs before it: the body begins with it.)
                        (None, None) if before == g.start => {
                            let node = g.nodes.len();
                            g.nodes.push(Node { row, loop_end: 0, kind: Kind::Code, label: "written".to_owned() });
                            g.edges.push((node, g.start, false));
                            points.push(Point { at: SegmentPoint::Before(Location::START), during: None, from: node });
                            g.start = node;
                            made.push(Made { place, at: None, node: Some(node), after: until(body, Location::START, done) });
                            last = Some(node);
                            continue;
                        }
                        _ => continue,
                    };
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

    let guards = Guards::new(body);
    let accesses = accesses(tcx, body, &guards);
    // (Those of this body: the page's list has every body's.)
    let all: BTreeSet<PlaceId> = shown.iter().copied().chain(hashes.iter().filter_map(|h| drawing.synthetic_places.get(h))).cloned().collect();
    let drawn = |p: &PlaceId| all.contains(p);
    let moves = MoveData::gather_moves(body, tcx, |_| true);
    let barred = super::barred::barred(tcx, bwf, &shown.iter().map(|p| p.local).collect());
    let states = States::new(tcx, bwf, &moves, &next, &dead, &accesses, &guards, &points, made, barred);
    let flows = super::through::flows(tcx, body, &runs, &|b| View::RuntimeNormal.successors(body, b), &drawn, &all, &guards, &gathered);
    let ways = super::through::ways(body, &flows);
    // A loan that a column holds as a part of its value ends with that value.
    let column_of = |p: &PlaceId| (0..=p.projection.len()).rev().map(|n| PlaceId { local: p.local, projection: p.projection[..n].to_vec() }).find(&drawn);
    let loans = super::carried::Loans::new(tcx, bwf);
    let mut held = super::ends::held(bwf.borrow_set.location_map().len(), &loans, &column_of);
    for h in &mut held {
        let made = h.made;
        let each = |l: Location| -> Vec<Location> { if gathered.done.contains(&l) { gathered.at.iter().filter(|(b, (_, done))| *done == l && onward.leads(made, **b)).map(|(b, _)| *b).collect() } else { vec![l] } };
        h.puts = h.puts.iter().flat_map(|(p, l)| each(*l).into_iter().map(move |l| (p.clone(), l))).collect();
        h.on = h.on.iter().flat_map(|(a, b, l)| each(*l).into_iter().map(move |l| (a.clone(), b.clone(), l))).collect();
    }
    // (What a function gives back is borrowed anew after its scopes have ended:
    // it was used where it was written.)
    let acts: Vec<Access> = accesses.iter().filter(|a| a.act != Act::Borrow || !crate::facts::rows::points::given_anew(body, a.at)).cloned().collect();
    let back: Vec<End> = super::ends::ends(tcx, bwf, &loans, &onward, &acts, &column_of, &|l| at.get(&l).map(|&n| g.nodes[n].row)).into_iter().filter(|e| runs.contains(&e.at.block))
        .chain(unheld.iter().flat_map(|(l, _, made, loan)| ways.iter().filter(move |w| w.how.lends() && w.out == *made)
            .filter_map(move |w| if let super::through::Source::Column(from) = &w.from { Some(End { made: w.out, mutable: w.how == super::through::How::Mut, at: *l, by: *l, holder: w.to.clone(), lender: from.clone(), loan: *loan, held: BTreeSet::new() }) } else { None }))).collect();
    let id = BodyId::new(facts.def_id, facts.func.clone());
    // Per loan, the columns that can hold it.
    let holds: std::cell::RefCell<BTreeMap<usize, Rc<Vec<(super::states::Look, PlaceId)>>>> = Default::default();
    let mut columns = Vec::new();
    for hash in hashes {
        let rap = &drawing.timelines[&hash].resource_access_point;
        if matches!(rap, ResourceAccessPoint::Function(_)) { continue; }
        // The variables of one name in scopes apart, or a temporary.
        let column: Vec<PlaceId> = match drawing.synthetic_places.get(&hash) {
            Some(p) => vec![p.clone()],
            None => drawing.column_places.get(&hash).cloned().unwrap_or_default(),
        };
        // (Without the marker that tells two of one name apart.)
        let name: String = rap.name().chars().filter(|c| !('\u{e000}'..='\u{f8ff}').contains(c)).collect();
        let Some(first) = column.first() else {
            // (A `static` is there whenever the program runs: it has no
            // place in any body, only its row.)
            g.columns.push(Column { name, hash, reference: "own".to_owned(), places: String::new(), needs_drop: false, writable: false,
                enters: State::NOTHING, given: true, states: vec![State::NOTHING; points.len()], idle: BTreeSet::new(), marks: Vec::new() });
            columns.push(Behind::default());
            continue;
        };
        let needs_drop = type_of(tcx, body, first).map_or(!rap.never_drops(), |t| tcx.erase_and_anonymize_regions(t).needs_drop(tcx, body.typing_env(tcx)));
        let reference = match rap { ResourceAccessPoint::MutRef(_) => "mut", ResourceAccessPoint::StaticRef(_) => "ref", _ => "own" };
        let looks: Vec<_> = column.iter().map(|c| states.look(c)).collect();
        let of = |edge: usize, p: Point| looks.iter().enumerate().map(|(n, c)| (n, states.of(c, edge, p))).find(|(_, s)| *s != State::NOTHING).unwrap_or((0, State::NOTHING));
        let (which, list): (Vec<usize>, Vec<State>) = points.iter().enumerate().map(|(i, &p)| of(i, p)).unzip();
        // (What lies behind a reference is there as long as that is.)
        let refs: Vec<_> = column.iter().map(|c| {
            let whole = |n: usize| PlaceId { local: c.local, projection: c.projection[..n].to_vec() };
            let through = (0..c.projection.len()).find(|&n| c.projection[n] == EndProjection::Deref && type_of(tcx, body, &whole(n)).is_some_and(|t| t.is_ref()));
            states.look(&through.map_or_else(|| c.clone(), whole))
        }).collect();
        let idle: BTreeSet<usize> = points.iter().zip(&list).enumerate().filter(|(i, (&p, s))| **s == State::NOTHING && refs.iter().any(|l| states.idle(l, *i, p))).map(|(i, _)| i).collect();
        // (A loan's holders as of that edge: who has it and still uses it. On a
        // refused line that is no one: what comes later is no use.)
        let because: BTreeMap<usize, Vec<Because>> = points.iter().zip(&list).enumerate().filter_map(|(i, (&p, state))| {
            let c = &column[which[i]];
            let here = p.during.unwrap_or(match p.at { SegmentPoint::Edge { to, .. } => to, SegmentPoint::Before(l) | SegmentPoint::After(l) => l });
            let all: Vec<Because> = states.because(c, i, p, state).into_iter().map(|(loan, _, against)| {
                let who = holds.borrow_mut().entry(loan).or_insert_with(|| Rc::new(loans.holders(loan, &column_of).into_iter().map(|h| (states.look(&h), h)).collect::<Vec<_>>())).clone();
                Because { loan, made: loans.data(loan).reserve_location(), mutable: loans.mutable(loan), lent: loans.lent(loan), against,
                    holders: who.iter().filter(|(look, h)| loans.has(loan, h, here) && states.in_use(h.local, p, false) && !matches!(&*states.of(look, i, p), "-" | "soon")).map(|(_, h)| h.clone()).collect() }
            }).collect();
            (!all.is_empty()).then_some((i, all))
        }).collect();
        let gone: BTreeMap<usize, Vec<Gone>> = points.iter().zip(&list).enumerate().filter(|(_, (_, s))| **s == State::NOTHING || s.starts_with("partly") || s.starts_with("maybe"))
            .map(|(i, (&p, _))| (i, states.taken(&column[which[i]], p))).filter(|(_, g)| !g.is_empty()).collect();
        let argument = |p: &PlaceId| p.local.index() > 0 && p.local.index() <= body.arg_count;
        let from_start = Point { at: SegmentPoint::Before(Location::START), during: None, from: usize::MAX };
        let enters = if column.iter().any(argument) { of(usize::MAX, from_start).1 } else { State::NOTHING };
        let given = column.iter().any(|p| argument(p) && p.projection.is_empty());
        let mut marks: Vec<Mark> = Vec::new();
        let mut mark = |node: usize, what: &str| marks.push(Mark { node, what: what.to_owned(), exit: None });
        for (local, l) in &guards.begins {
            if let (true, Some(&node)) = (column.iter().any(|c| c.local == *local), at.get(l)) { mark(node, "guard"); }
        }
        // A loan of it ends, whatever others still hold. (Where it has no
        // line any more, there is nothing to give back to. A `&` that was
        // passed on never lent anything.)
        let lends = !column.iter().any(|p| type_of(tcx, body, p).is_some_and(|t| t.ref_mutability() == Some(rustc_middle::ty::Mutability::Not)));
        for l in loan_ends.iter().filter(|(_, p, holder)| lends && column.contains(p) && drawn(holder)).map(|x| x.0).chain(back.iter().filter(|x| column.contains(&x.lender)).map(|x| x.at)) {
            let Some(&node) = at.get(&l) else { continue };
            let has = |s: &State| *s != "-" && *s != "soon";
            if g.edges.iter().zip(&list).any(|(e, s)| e.1 == node && has(s)) && g.edges.iter().zip(&list).any(|(e, s)| e.0 == node && has(s)) { mark(node, "back"); }
        }
        // An event belongs to its place, to all that place is a part of, and
        // to each of its parts. (Not to what a reference points to: that
        // stays where it is.)
        for (l, (p, _)) in &gathered.at { if let (true, Some(&node)) = (column.iter().any(|c| is_part(c, p)), at.get(l)) { mark(node, "init"); } }
        for a in &acts {
            if a.act == Act::Store && gathered.done.contains(&a.at) { continue; }
            let Some(&node) = at.get(&a.at) else { continue };
            for c in &column {
                let inside = is_part(&a.place, c) && a.place != *c;
                let around = is_part(c, &a.place);
                if !inside && !around { continue; }
                let behind = |whole: &PlaceId, part: &PlaceId| (whole.projection.len()..part.projection.len()).any(|n| matches!(part.projection[n], EndProjection::Deref)
                    && type_of(tcx, body, &PlaceId { local: part.local, projection: part.projection[..n].to_vec() }).is_some_and(|t| t.is_ref()));
                // (A new target: what lies behind the reference is another from there on.)
                if around && behind(&a.place, c) { if a.act == Act::Store { mark(node, "anew"); } continue; }
                mark(node, match (a.act, inside) {
                    (Act::Store, false) => "init", (Act::Store, true) => "change",
                    (Act::Move, false) => "move", (Act::Move, true) => if behind(c, &a.place) { "use" } else { "part" },
                    (Act::Copy, false) => "copy", (Act::Borrow, false) => "borrow", (Act::Copy | Act::Borrow, true) => "use",
                    (Act::Test, _) => "test",
                });
            }
        }
        // What a drop does is worked out already, as rustc's own elaboration
        // has it: a drop instruction may find nothing left. (The texts read
        // the same.) An exit that shares the instruction has its own answer.
        for ev in facts.rows.iter().flat_map(|r| &r.facts) {
            if ev.drop_route == crate::facts::DropRoute::Unwind { continue; }
            let (what, exit) = match &ev.fact {
                Fact::Drop { how: DropHow::NothingToDrop, at_reassign: true, .. } => continue,
                Fact::Drop { how, early_exit, .. } => (match how { DropHow::Drops | DropHow::DropsRest => "drop", DropHow::DropsIfInit => "drop-if", DropHow::NothingToDrop => "scope" }, *early_exit),
                Fact::TempDrop { remainder, early_exit, .. } => (match remainder.value { TempValue::Whole | TempValue::Remaining => "drop", TempValue::Conditional => "drop-if", TempValue::Empty => "scope" }, *early_exit),
                Fact::ScopeEnd { .. } => ("scope", None),
                _ => continue,
            };
            let place = if let Fact::TempDrop { place, .. } = &ev.fact { Some(place) } else { ev.place.as_ref() };
            let Some(&node) = at.get(&ev.occurrence.at) else { continue };
            // (A new value for a part without a column of its own, `*b = x`:
            // the old one is dropped there.)
            if let (Fact::Drop { at_reassign: true, how, .. }, Some(p)) = (&ev.fact, place) {
                let within = |whole: &PlaceId| is_part(p, whole) && whole != p;
                if column.iter().any(within) && !shown.iter().any(|s| is_part(s, p) || within(s) && column.iter().all(|c| !within(c) || s.projection.len() > c.projection.len())) {
                    let finds = (0..g.edges.len()).filter(|&e| g.edges[e].1 == node).flat_map(|e| states.to_drop(p, e, points.get(e).copied())).collect::<BTreeSet<_>>();
                    let finds = if states.empty_before(p, ev.occurrence.at) { ToDrop::Nothing } else if finds.is_empty() { ToDrop::Whole } else { together(&finds) };
                    let what = match (finds, how) { (ToDrop::Nothing, _) => None, (ToDrop::Perhaps, _) | (_, DropHow::DropsIfInit) => Some("old-if"), _ => Some("old") };
                    marks.extend(what.map(|what| Mark { node, what: what.to_owned(), exit: None }));
                }
            }
            if !place.is_some_and(|p| column.iter().any(|c| is_part(c, p))) { continue; }
            // (What the value itself has there: another variant may hold
            // what could be dropped, or only some ways bring it. An exit of
            // its own is asked where it jumps.)
            let anew = matches!(ev.fact, Fact::Drop { at_reassign: true, .. }) && place.is_some_and(|p| states.empty_before(p, ev.occurrence.at));
            let finds = |asked: usize, each: bool| {
                let all = (0..g.edges.len()).filter(|&e| g.edges[e].1 == asked).flat_map(|e| column.iter().filter(|c| place.is_some_and(|p| is_part(c, p))).map(move |c| (c, e))).flat_map(|(c, e)| states.to_drop(c, e, points.get(e).copied())).collect::<BTreeSet<_>>();
                let known = !all.is_empty();
                match if anew { ToDrop::Nothing } else if all.is_empty() { ToDrop::Whole } else { together(&all) } { _ if what == "scope" && !(each && known) => what, ToDrop::Nothing => "scope", ToDrop::Perhaps => "drop-if", _ => "drop" }
            };
            // (One clean-up can be that of several jumps, also of one row: each
            // has its own answer.)
            let jumps: BTreeSet<usize> = g.tails.iter().filter(|t| t.0 == node && exit.is_none_or(|row| g.nodes[t.1].row == row)).map(|t| t.1).collect();
            if exit.is_none() || jumps.is_empty() { marks.push(Mark { node, what: finds(node, false).to_owned(), exit: None }); }
            for &j in &jumps { marks.push(Mark { node, what: finds(j, exit.is_some() && jumps.len() > 1).to_owned(), exit: Some(j) }); }
        }
        // (A call that never comes back ends the path with what it holds: no
        // sign, a panic drops that on its way out. The way out of a failed
        // `assert!` isn't told.)
        for &bb in runs.iter().filter(|&&bb| View::RuntimeNormal.successors(body, bb).is_empty()) {
            if !matches!(body[bb].terminator().kind, TerminatorKind::Call { .. }) { continue; }
            let node = at[&body.terminator_loc(bb)];
            let asserts = body[bb].terminator().source_info.span.macro_backtrace().any(|m| m.macro_def_id.and_then(|d| tcx.get_diagnostic_name(d))
                .is_some_and(|n| ["assert_macro", "assert_eq_macro", "assert_ne_macro", "debug_assert_macro", "debug_assert_eq_macro", "debug_assert_ne_macro"].contains(&n.as_str())));
            if asserts { if !g.fails.contains(&node) { g.fails.push(node); } continue; }
            marks.push(Mark { node, what: "never".to_owned(), exit: None });
        }
        // (A field that gives a loan back where its scope ends.)
        for n in back.iter().filter(|e| column.contains(&e.holder)).filter_map(|e| at.get(&e.by)).copied().collect::<BTreeSet<_>>() {
            if marks.iter().any(|m| m.node == n && m.what == "scope") { marks.push(Mark { node: n, what: "gives".to_owned(), exit: None }); }
        }
        // Which event each mark is, by the compiler's identity: what the facts
        // have at its point, on its place or a part of one of them.
        let mut events: Vec<Option<EffectId>> = vec![None; marks.len()];
        for ev in facts.rows.iter().flat_map(|r| &r.facts) {
            if ev.drop_route == crate::facts::DropRoute::Unwind { continue; }
            let of = if let Fact::TempDrop { place, .. } = &ev.fact { Some(place) } else { ev.place.as_ref() };
            let (Some(place), Some(&node)) = (of, at.get(&ev.occurrence.at)) else { continue };
            if !column.iter().any(|c| is_part(c, place) || is_part(place, c)) { continue; }
            let what: &[&str] = match &ev.fact {
                Fact::Init { .. } | Fact::Repoint { .. } => &["init", "change"], Fact::Move { .. } => &["move", "part", "use"], Fact::Copy { .. } => &["copy", "use"],
                Fact::Borrow { .. } => &["borrow", "use"], Fact::BorrowEnd { .. } => &["back"], Fact::Drop { .. } | Fact::TempDrop { .. } | Fact::ScopeEnd { .. } => &["drop", "drop-if", "scope", "old", "old-if"], _ => continue,
            };
            let own = EffectId::of(tcx, body, facts, ev, &id);
            if events.iter().flatten().any(|e| *e == own) { continue; }
            if matches!(ev.fact, Fact::Init { .. }) && gathered.done.contains(&ev.occurrence.at) {
                for i in 0..marks.len() { if marks[i].what == "init" && gathered.at.iter().any(|(l, (_, done))| *done == ev.occurrence.at && at.get(l) == Some(&marks[i].node)) { events[i] = Some(own.clone()); } }
                continue;
            }
            if let Some(i) = (0..marks.len()).find(|&i| marks[i].node == node && events[i].is_none() && what.contains(&marks[i].what.as_str())) { events[i] = Some(own.clone()); }
            for i in 0..marks.len() { if marks[i].node == node && marks[i].exit.is_some() && events[i].is_none() && what.contains(&marks[i].what.as_str()) { events[i] = Some(own.clone()); } }
        }
        g.columns.push(Column { name, hash, reference: reference.to_owned(),
            places: column.iter().map(crate::facts::draw_model::synthetic_name).collect::<Vec<_>>().join(","),
            needs_drop, writable: reference != "ref" && writable(tcx, body, first), enters, given, states: list, idle, marks });
        columns.push(Behind { places: column, events, which, gone, because });
    }
    let mut instruction = vec![None; g.nodes.len()];
    for (&l, &n) in at.iter().chain(&begin) { instruction[n] = Some(l); }
    (g, Meaning { arms: Vec::new(), points: points.iter().map(|p| p.at).collect(), at: instruction, columns, ways, flows, held, back, onward,
        loans: bwf.borrow_set.location_map().values().enumerate().map(|(i, b)| (b.reserve_location(), i)).collect(),
        given: body.args_iter().map(PlaceId::local).filter(|p| type_of(tcx, body, p).is_some_and(|t| !t.is_ref())).collect() })
}
