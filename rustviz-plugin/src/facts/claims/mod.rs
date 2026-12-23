//! Owned, body-local truth behind a clause. Marks locate observations,
//! predicates partition them and only Stated describes existing wording.
//! Ids are local to this compilation. No dependency on layout or text.
#![allow(dead_code)] // Consumers land in R-core-b and the family rounds.

/// Ordered draw-model branch/arm pairs. Wording only, never a guard.
pub use super::draw_model::Leg;
pub use super::draw_model::sites::{EdgeId, SiteId};
pub use super::effects::BodyId;
use super::{
    draw_model::{sites::SiteOrigin, BodyModel},
    BodyFacts, EndProjection, LoanInfo, PlaceId, SegmentPoint,
};
use rustc_borrowck::consumers::BorrowIndex;
use rustc_middle::mir::{BasicBlock, Local, Location};
use std::collections::BTreeSet;
mod access;
pub(crate) mod loans;
mod cfg;
pub(crate) mod stated;
pub(crate) fn computed() -> bool {
    std::env::var_os("RV3_CLAIMS_COMPUTED").is_some_and(|v| v == "last_use")
}
pub(crate) fn export() -> bool {
    computed() || ["RV3_ORACLE", "RV3_CONTRACT"].iter().any(|key| std::env::var_os(key).is_some_and(|v| v == "1"))
}

pub(crate) mod phrase;
mod solver;
mod support;
pub(crate) use cfg::freeze;
pub use cfg::Cfg;
#[allow(unused_imports)]
pub use solver::solve;
#[cfg(test)]
mod marks_tests;
#[cfg(test)]
mod tests;

/// Existing compiler loan inventory, indexed by borrowck loan number.
pub type LoanTable = Vec<LoanInfo>;
/// Index into BodyModel::arrow_records (producer occurrence).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArrowId(pub u32);
/// Body-local drawing lane. Never a decision or feasibility condition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LaneId(pub u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkRef {
    DotInput(SiteId),
    DotEffect(SiteId),
    DotOutput(SiteId),
    Arrival { site: SiteId, incoming: EdgeId },
    Departure { site: SiteId, outgoing: EdgeId },
    Stroke { lane: LaneId, from: SiteId, to: SiteId },
    /// A physical segment whose endpoints survive a layout split or
    /// merge without a unique parent lane. No inferred arm restriction.
    Piece { from:SiteId, to:SiteId },
    Arrow(ArrowId),
    /// MIR occurrence retained by an individual clause, even on a folded mark.
    Operand(Location),
    JoinSummary(SiteId),
}
/// Borrowck MIR numbering. AfterNormal excludes diverging and unwinding exits.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum Cut {
    Before(Location),
    At(Location),
    AfterNormal(Location),
    /// Before the second location, only when reached from the first.
    /// The monitor sees Before with the corresponding incoming edge.
    OnEdge(Location, Location),
}
impl Cut {
    pub fn at(self) -> Location {
        match self {
            Self::Before(l) | Self::At(l) | Self::AfterNormal(l) | Self::OnEdge(_, l) => l,
        }
    }
    fn incoming(self) -> Option<Location> {
        if let Self::OnEdge(l, _) = self {
            Some(l)
        } else {
            None
        }
    }
    fn notification(self) -> Self {
        match self {
            Self::OnEdge(_, l) => Self::Before(l),
            c => c,
        }
    }
}
/// Edge observes arrival along that exact MIR edge. Span starts one observation
/// per start cut, ending at the first stop or path end. A return to
/// the source first disqualifies that traversal. Union indexes its
/// children depth-first. Empty Union denotes an unresolved mark.
#[derive(Clone, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub enum MarkWitness {
    Point(Cut),
    Edge(Location, Location),
    Span {
        from: Vec<Cut>,
        to: Vec<Cut>,
    },
    /// Same as a Span, excluding routes that reach a different
    /// lane boundary before the requested destination.
    LaneSpan {
        from: Cut,
        to: Cut,
        avoid: Vec<Cut>,
    },
    /// A drawn segment requires a real stop. For each arm the latest
    /// committed switch edge must belong to that arm. Each list names
    /// the alternatives of one branch, with true for the drawn exits.
    DrawnSpan {
        from: Cut,
        to: Vec<Cut>,
        avoid: Vec<Cut>,
        arms: Vec<Vec<(Location, Location, bool)>>,
    },
    Union(Vec<MarkWitness>),
    /// First arrival at a cut after a source with no intervening effect
    /// on the place. Needed when paths merge before the target.
    Route {
        from: SegmentPoint,
        avoid: BTreeSet<SegmentPoint>,
        at: Cut,
    },
}
/// Runtime counts every finished path. Return and returning TailCall
/// finish normally. Targetless calls (including panic, abort and
/// process::exit), noreturn asm and ! tail calls finish at At.
/// Every terminator with a Cleanup, Terminate or Continue unwind action
/// also admits a finish at At. This covers Call, Drop, Assert (when
/// failure is feasible), InlineAsm and even borrowck's synthetic
/// FalseUnwind. This is a conservative convention, not evidence that
/// the program can actually panic. Operands count, but there is no
/// destination write, AfterNormal or traversal of cleanup on that path.
/// The normal continuation remains a separate path. Unreachable unwind
/// adds no exit. Even on the way into or around an infinite loop, each
/// such finite prefix counts. A suffix with no possible exit cannot witness
/// either answer.
/// Borrowck retains its own pending-cycle semantics.
///
/// Runtime follows real non-cleanup successors. Borrowck adds imaginary
/// edges and MIR unwind successors into cleanup, including paths ending
/// in Unreachable. Only Runtime excludes dead bookkeeping. Unwind (cleanup) and DropElab
/// (post-elaboration normal drops) are reserved, unavailable until fam-4.
#[repr(usize)]
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum View {
    Runtime,
    Borrowck,
    Unwind,
    DropElab,
}
/// Throughout for strokes (out to in), At for dots, arrivals and arrows.
/// Departures and join summaries are unresolved in this round.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Window {
    At,
    Throughout,
}
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Domain {
    pub body: BodyId,
    pub mark: MarkRef,
    pub view: View,
    pub window: Window,
    pub witness: MarkWitness,
}

/// A derived site copies a value, not a location.
fn point(model: &BodyModel, id: SiteId) -> Option<SegmentPoint> {
    match model.sites.sites.get(id.0 as usize)?.origin {
        SiteOrigin::Mir { point, .. } | SiteOrigin::Terminal { point, .. } | SiteOrigin::Point { point, .. } => {
            Some(point)
        }
        SiteOrigin::Control { point, .. } => point,
        SiteOrigin::Effect { effect, .. } | SiteOrigin::Structural { effect: Some(effect), .. } => {
            let o = &model.effect_ids.get(effect.0 as usize)?.0.occurrence;
            if o.exit.is_some() {
                return None;
            }
            Some(match o.successor {
                Some(to) => SegmentPoint::Edge { from: o.at, to },
                None => SegmentPoint::Before(o.at),
            })
        }
        _ => None,
    }
}
fn effect(model: &BodyModel, id: SiteId) -> Option<&super::effects::EffectId> {
    match model.sites.get(id).origin {
        SiteOrigin::Effect { effect, .. } | SiteOrigin::Structural { effect: Some(effect), .. } => {
            Some(&model.effect_ids.get(effect.0 as usize)?.0)
        }
        _ => None,
    }
}
/// Single source of dot homes. A non-effect Before cell samples the
/// input without executing the instruction. Only an effect advances. A stroke runs from exactly
/// DotOutput(from) to DotInput(to), with other inputs as competitors.
fn dots(model: &BodyModel, id: SiteId) -> Option<[Cut; 3]> {
    use super::effects::EffectKind;
    use Cut::*;
    let p = point(model, id)?;
    let e = effect(model, id);
    let (at, out) = match p {
        SegmentPoint::After(l) => return Some([AfterNormal(l); 3]),
        SegmentPoint::Before(l) => (l, if e.is_some() { AfterNormal(l) } else { Before(l) }),
        SegmentPoint::Edge { from, to } => {
            let edge = OnEdge(from, to);
            if e.is_none_or(|e| matches!(e.role, EffectKind::BorrowEnd | EffectKind::HoldEnd)) {
                return Some([edge; 3]);
            }
            (from, edge)
        }
    };
    // MIR Call writes its destination only on success. An Init can
    // lack occurrence.successor even when the call has an unwind edge.
    let result = e.is_some_and(|e| e.role == EffectKind::Init)
        && model.arrival_cfgs[View::Borrowck as usize].as_ref().is_some_and(|cfg| {
            let b = cfg.0.block(at);
            b.call && at.statement_index + 1 == b.steps.len()
        });
    Some([Before(at), if result { out } else { At(at) }, out])
}
fn boundary(model: &BodyModel, id: SiteId, out: bool) -> Option<Cut> {
    Some(dots(model, id)?[if out { 2 } else { 0 }])
}
fn witness_at(c: Cut) -> MarkWitness {
    match c {
        Cut::OnEdge(a, b) => MarkWitness::Edge(a, b),
        _ => MarkWitness::Point(c),
    }
}
/// A derived site carries the sampled cell unchanged. In particular an
/// arrival copied from an Input does not execute that instruction, and
/// resumed/continues carry the Output, including an edge when present.
/// Keep every source of a join, never choose a representative arm.
pub(crate) fn endpoints(model: &BodyModel, id: SiteId, side: usize, view: View) -> Option<Vec<Cut>> {
    use rustc_middle::mir::START_BLOCK;
    let origin = &model.sites.sites.get(id.0 as usize)?.origin;
    match origin {
        // Arguments are initialized by the ABI, before even the first
        // StorageLive. Pattern destructuring is an ordinary MIR effect.
        SiteOrigin::Structural { what: "fn_entry" | "fn_entry_field", effect: None } => {
            Some(vec![Cut::Before(START_BLOCK.start_location())])
        }
        SiteOrigin::Structural { what: "fn_exit", effect: None } => {
            let site = model.sites.get(id);
            let [place] = model.sites.places[site.place.0 as usize].typed.as_slice() else {
                return None;
            };
            let exits = model.sites.exits.get(&(place.local, site.preferred_row as usize))?;
            Some(exits.iter().copied().map(Cut::Before).collect())
        }
        // A copied last sample isn't the terminal of a returning or
        // breaking path. Don't certify a prefix as the whole segment.
        SiteOrigin::Derived { rule: "path_end", .. } if side == 0 => None,
        // A join's incoming executions are separate observations. Use
        // compiler edges, not the last sampled arm. A stop remains the
        // first arrival at the join, regardless of its predecessor.
        SiteOrigin::Control { role: "join" | "entry_join", point: Some(SegmentPoint::Before(at)), .. }
            if side == 2 && at.statement_index == 0 =>
        {
            let cfg = model.arrival_cfgs[view as usize].as_ref()?;
            let mut incoming = vec![];
            for (i, b) in cfg.0.blocks.iter().enumerate() {
                let pred = Location { block: BasicBlock::from_usize(i), statement_index: b.steps.len() - 1 };
                if cfg.successors(pred).any(|(_, dst)| dst == *at) {
                    incoming.push(Cut::OnEdge(pred, *at));
                }
            }
            if incoming.len() > 1 {
                Some(incoming)
            } else {
                Some(vec![Cut::Before(*at)])
            }
        }
        SiteOrigin::Derived { rule: "fill", .. } if model.sites.fill_homes.contains_key(&id) => {
            endpoints(model, model.sites.fill_homes[&id], side, view)
        }
        SiteOrigin::Derived { .. } if model.sites.arrivals.contains_key(&id) => {
            endpoints(model, model.sites.arrivals[&id], side, view)
        }
        SiteOrigin::Derived { of, .. } => {
            let mut sources: BTreeSet<_> = of.iter().copied().collect();
            sources.extend(
                model
                    .sites
                    .edges
                    .iter()
                    .filter(|e| e.to == id && e.role == super::draw_model::sites::FlowRole::Derived)
                    .map(|e| e.from),
            );
            let mut cuts = vec![];
            for src in sources {
                // Arena creates derivations only from earlier samples.
                if src.0 >= id.0 {
                    return None;
                }
                for c in endpoints(model, src, side, view)? {
                    if !cuts.contains(&c) {
                        cuts.push(c)
                    }
                }
            }
            (!cuts.is_empty()).then_some(cuts)
        }
        _ => Some(vec![dots(model, id)?[side]]),
    }
}

fn union(mut ws: Vec<MarkWitness>) -> MarkWitness {
    if ws.len() == 1 {
        ws.pop().unwrap()
    } else {
        MarkWitness::Union(ws)
    }
}

/// The source supersedes a coincident effect. An edge release is
/// later than After(from), but coincides with an Edge source/target.
/// An effect at the receiving instruction is still ahead of that edge.
fn route_step(
    start: SegmentPoint,
    stops: &BTreeSet<SegmentPoint>,
    target: Cut,
    on: bool,
    at: Location,
    value: BranchValue,
    to: Location,
) -> bool {
    use SegmentPoint::*;
    let edge = Edge { from: at, to };
    if start == edge {
        return true;
    }
    if stops.contains(&edge) && target != Cut::OnEdge(at, to) {
        return false;
    }
    let normal = value.normal();
    if start == After(at) && normal {
        return true;
    }
    if normal && stops.contains(&After(at)) {
        return false;
    }
    start == Before(at) || on && !stops.contains(&Before(at))
}
/// Follow the source until the next effect on this place or the target.
/// Propagate both possibilities, including paths bypassing the source.
/// An incoming edge shared after a merge needs the extra path condition.
fn arrival(model: &BodyModel, cfg: &Cfg, source: SiteId, target: Cut) -> Option<MarkWitness> {
    use SegmentPoint::*;
    let start = match point(model, source)? {
        Before(l) if dots(model, source)?[1] == Cut::AfterNormal(l) => After(l),
        p => p,
    };
    let dst = target.at();
    let src = match start {
        Before(l) | After(l) => l,
        Edge { to, .. } => to,
    };
    if !cfg.0.valid(src) || !cfg.0.valid(dst) {
        return None;
    }
    if src == dst && !matches!(start, After(_)) && target.incoming().is_none() {
        return Some(match start {
            Edge { from, to } => MarkWitness::Edge(from, to),
            _ => MarkWitness::Point(target),
        });
    }
    let stops: BTreeSet<_> = model
        .sites
        .of_place(model.sites.get(source).place)
        .filter_map(|s| {
            effect(model, s.id)?;
            Some(match dots(model, s.id)?[1] {
                Cut::OnEdge(from, to) => Edge { from, to },
                Cut::AfterNormal(l) => After(l),
                Cut::Before(l) | Cut::At(l) => Before(l),
            })
        })
        .collect();
    let mut todo = vec![(rustc_middle::mir::START_BLOCK.start_location(), false)];
    let mut seen = BTreeSet::new();
    let mut reaches = [BTreeSet::new(), BTreeSet::new()];
    while let Some((at, on)) = todo.pop() {
        if !seen.insert((at, on)) {
            continue;
        }
        for (value, to) in cfg.successors(at) {
            let live = route_step(start, &stops, target, on, at, value, to);
            let arrived = to == dst && target.incoming().is_none_or(|l| l == at);
            if arrived {
                reaches[live as usize].insert(at);
            }
            // Consume only this arrival, after observing it.
            todo.push((to, live && !arrived));
        }
    }
    if reaches[1].is_empty() {
        return None;
    }
    if !reaches[0].is_disjoint(&reaches[1]) || !matches!(target, Cut::Before(_)) {
        return Some(MarkWitness::Route { from: start, avoid: stops, at: target });
    }
    let mut edges: Vec<_> = reaches[1].iter().map(|&a| MarkWitness::Edge(a, dst)).collect();
    if edges.len() == 1 {
        edges.pop()
    } else {
        Some(MarkWitness::Union(edges))
    }
}
/// Preserve A7 lane numbers, then append the exact-local and shared
/// column plans. A renderer may draw any of the three inventories.
pub(crate) fn lanes(m: &BodyModel) -> impl Iterator<Item = &super::draw_model::PlaceLane> {
    m.places
        .values()
        .chain(m.places_by_local.values())
        .chain(m.places_by_locals.values())
        .flat_map(|p| p.plan.lanes.values())
}

/// A connector shows the transition itself. The two arrival copies
/// at the fork and arm share one ArmEntry sample. At the other end,
/// an ArmExit into its own join shows that edge, not the interval
/// after it. Use the paired input and output only for these typed
/// transitions, before checking for collapsed or backward cuts.
pub(crate) fn segment(model: &BodyModel, left: SiteId, right: SiteId, leg: Leg) -> (SiteId, SiteId, Leg) {
    let arena = &model.sites;
    if left != right && !leg.is_empty() {
        if let Some(&out) = arena.arrivals.get(&left) {
            if arena.arrivals.get(&right) == Some(&out) || right == out {
                if let SiteOrigin::Derived { of: Some(input), .. } = arena.get(left).origin {
                    return (input, out, leg);
                }
            }
        }
        if let (
            Some(&input),
            Some(SegmentPoint::Edge { to, .. }),
            SiteOrigin::Control { role: "join", point: Some(SegmentPoint::Before(join)), .. },
        ) = (arena.exit_inputs.get(&left), point(model, left), &arena.get(right).origin)
        {
            if to == *join {
                return (input, left, leg);
            }
        }
    }
    (left, right, leg)
}

/// Reject a stop reachable only by wrapping around a natural loop.
/// A completely unreachable stop has an empty domain in this view.
fn wraps(cfg: &Cfg, start: Cut, stop: Cut) -> bool {
    let (a, b) = (start.at(), stop.at());
    if a.block == b.block {
        if a != b {
            return a.statement_index > b.statement_index;
        }
        // An incoming edge and the receiving input coincide. A different
        // predecessor cannot arrive at the same instruction on this visit.
        return match (start, stop) {
            (Cut::AfterNormal(_), _) => true,
            (Cut::OnEdge(x, _), Cut::OnEdge(y, _)) => x != y,
            (_, Cut::OnEdge(..)) => true,
            _ => false,
        };
    }
    let g = &cfg.0;
    let reaches = |src: BasicBlock, dst: BasicBlock, forward: bool| {
        let mut seen = BTreeSet::new();
        let mut todo = vec![src];
        while let Some(bb) = todo.pop() {
            if bb == dst {
                return true;
            }
            if !seen.insert(bb) {
                continue;
            }
            for &(_, next) in &g.blocks[bb.index()].exits {
                if !forward || !g.loops.get(&LoopId(next)).is_some_and(|members| members.contains(&bb)) {
                    todo.push(next);
                }
            }
        }
        false
    };
    // Disjoint arms have an empty domain. A required backedge or
    // a stop strictly preceding the start is a reversed interval.
    !reaches(a.block, b.block, true) && (reaches(b.block, a.block, false) || reaches(a.block, b.block, false))
}

/// Segment endpoints refer to planner observations, not inferred source
/// locations. Keep the parent mark stable across physical SVG pieces.
pub(crate) fn stroke(model: &BodyModel, mark: MarkRef, view: View, piece: Option<&(SiteId, SiteId, Leg)>) -> Option<MarkWitness> {
    let MarkRef::Stroke { lane, from, to } = mark else {
        return None;
    };
    let l = lanes(model).nth(lane.0 as usize)?;
    let run = l.spans.iter().find(|s| s.sites.from == Some(from) && s.sites.to == Some(to))?;
    let (left, right, leg) = piece.map_or((from, to, &run.leg), |(a, b, leg)| (*a, *b, leg));
    let starts = endpoints(model, left, 2, view)?;
    let stops = endpoints(model, right, 0, view)?;
    let mut arms = vec![];
    for &(branch, index) in &leg.0 {
        let mut exits = vec![];
        for (&(b, i), edges) in &model.sites.arm_edges {
            if b == branch {
                exits.extend(edges.iter().map(|&(a, b)| (a, b, i == index)));
            }
        }
        if !exits.iter().any(|x| x.2) || arms.len() >= 64 {
            return None;
        }
        arms.push(exits);
    }
    // Other lane boundaries disqualify even an earlier sticky verdict.
    let mut avoid = vec![];
    for site in l.spans.iter().flat_map(|s| [s.sites.from, s.sites.to]).flatten() {
        if ![from, to, left, right].contains(&site) {
            for c in endpoints(model, site, 0, view).unwrap_or_default() {
                if !starts.contains(&c) && !stops.contains(&c) && !avoid.contains(&c) {
                    avoid.push(c)
                }
            }
        }
    }
    let mut runs = vec![];
    for start in starts {
        // A zero-length stroke samples the state once. Keep a drawn
        // domain if collapsing it would discard an arm restriction.
        let cfg = model.arrival_cfgs[view as usize].as_ref()?;
        let to: Vec<_> = stops.iter().copied().filter(|&stop| !wraps(cfg, start, stop)).collect();
        let coincident = to.len() == 1 && start.notification() == to[0].notification();
        if coincident && arms.iter().all(|group| group.iter().any(|&(a,b,chosen)| {
            chosen && start == Cut::OnEdge(a,b)
        })) {
            runs.push(witness_at(start));
        } else if !to.is_empty() {
            runs.push(MarkWitness::DrawnSpan { from: start, to, avoid: avoid.clone(), arms: arms.clone() });
        }
    }
    (!runs.is_empty()).then(|| union(runs))
}

// A reference bracket spans the entire trunk run. Do not use one
// constituent stroke as a witness, or exclude paths between strokes.
pub(crate) fn bracket(model: &BodyModel, mark: MarkRef) -> Option<MarkWitness> {
    let MarkRef::Stroke { from, to, .. } = mark else { return None };
    let from = endpoints(model, from, 2, View::Runtime)?;
    let to = endpoints(model, to, 0, View::Runtime)?;
    if from.is_empty() || to.is_empty() || from.iter().any(|c| to.contains(c)) { return None }
    Some(MarkWitness::Span { from, to })
}

fn locate(model: &BodyModel, mark: MarkRef, view: View) -> Option<MarkWitness> {
    use super::effects::EffectSlot;
    use super::draw_model::{sites::FlowRole, Arrow as DrawArrow};
    use MarkRef::*;
    Some(match mark {
        // A carried state has boundaries, but no new execution event.
        DotEffect(s) if matches!(model.sites.sites.get(s.0 as usize)?.origin, SiteOrigin::Derived { .. }) => {
            return None
        }
        DotInput(s) | DotEffect(s) | DotOutput(s) => {
            let side = match mark {
                DotInput(_) => 0,
                DotEffect(_) => 1,
                _ => 2,
            };
            union(endpoints(model, s, side, view)?.into_iter().map(witness_at).collect())
        }
        Arrival { site, incoming } => {
            let e = model.sites.edges.get(incoming.0 as usize)?;
            if e.to != site || e.role == FlowRole::Derived {
                return None;
            }
            let target = boundary(model, site, false)?;
            if e.role == FlowRole::Within {
                if effect(model, site).is_some() {
                    locate(model, DotEffect(site), view)?
                } else {
                    witness_at(target)
                }
            } else {
                arrival(model, model.arrival_cfgs[view as usize].as_ref()?, e.from, target)?
            }
        }
        Stroke { .. } => return stroke(model, mark, view, None),
        Operand(at) => MarkWitness::Point(Cut::At(at)),
        Arrow(id) => {
            let r = model.arrow_records.get(id.0 as usize)?;
            let result = matches!(r.arrow, DrawArrow::Release { .. })
                || r.from_call.is_some()
                || r.call_result.is_some()
                || r.effect.as_ref().is_some_and(|e| matches!(e.slot, EffectSlot::Result));
            match r.edge {
                Some(e) if result => MarkWitness::Edge(e.from, e.to),
                _ => MarkWitness::Point(Cut::At(r.at?)),
            }
        }
        _ => return None,
    })
}
/// The view-free convenience API uses Runtime. Use domain for checker paths.
pub fn witness(model: &BodyModel, mark: MarkRef) -> (BodyId, MarkWitness) {
    (model.body_id.clone(), locate(model, mark, View::Runtime).unwrap_or(MarkWitness::Union(vec![])))
}
pub fn domain(_facts: &BodyFacts, model: &BodyModel, mark: MarkRef, view: View, window: Window) -> Domain {
    let witness = locate(model, mark, view).unwrap_or(MarkWitness::Union(vec![]));
    let window = if matches!(mark, MarkRef::Stroke { .. }) { stroke_window(window, &witness) } else { window };
    Domain { body: model.body_id.clone(), mark, view, window, witness }
}

pub(crate) fn stroke_window(window: Window, home: &MarkWitness) -> Window {
    fn punctual(w: &MarkWitness) -> bool {
        match w {
            MarkWitness::Point(_) | MarkWitness::Edge(..) => true,
            MarkWitness::Union(ws) => !ws.is_empty() && ws.iter().all(punctual),
            _ => false,
        }
    }
    if window == Window::Throughout && punctual(home) {
        Window::At
    } else {
        window
    }
}

/// Natural loop identified by its dominating header.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub struct LoopId(pub BasicBlock);
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Epoch {
    Outside,
    In(LoopId, Visit),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Visit {
    Prev,
    Current,
    Next,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum BranchValue {
    Case(u128),
    Otherwise,
    Real,
    Imaginary,
    Normal,
    /// Cancellation successor of a coroutine suspension or async drop.
    CoroutineDrop,
    /// Distinct successful targets of multi-exit inline assembly.
    Asm(u32),
    Unwind,
}
impl BranchValue {
    fn normal(self) -> bool {
        !matches!(self, Self::Unwind | Self::Imaginary | Self::CoroutineDrop)
    }
}
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
pub enum Guard {
    Edge {
        epoch: Epoch,
        at: Location,
        value: BranchValue,
    },
    /// This test was bypassed, for example by a nonterminating loop.
    /// Does not contradict either outcome for naming purposes.
    Skipped {
        epoch: Epoch,
        at: Location,
    },
    EnteredInitial(LoopId),
    EnteredBackedge(LoopId),
    LatchAgain {
        at: Location,
        value: BranchValue,
        lp: LoopId,
        visit: Visit,
    },
    LatchExit {
        lp: LoopId,
        visit: Visit,
        at: Location,
        value: BranchValue,
    },
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Atom {
    pub obs: u32,
    pub guards: Vec<Guard>,
}
/// Sparse set of indices into Support::atoms.
pub type BitSet = BTreeSet<usize>;
#[derive(Clone, Debug)]
pub struct Support {
    pub atoms: Vec<Atom>,
    pub yes: BitSet,
    /// Both verdicts are possible in the modeled control flow. This
    /// licenses only “may”, never “on some runs” or a concrete example.
    /// Borrowck speaks only through checker_asserts.
    pub maybe: BitSet,
    pub no: BitSet,
    pub unknown: BitSet,
    /// Observations on which the product or labeling budget ran out.
    pub cutoffs: usize,
    /// Invalid and irreducible replay attempts, separate from resource limits.
    pub invalid: usize,
    pub irreducible: usize,
    /// Actual work, summed over observations.
    pub nodes: usize,
    pub labels: usize,
    budget: Budget,
    // Preserve the graph for feasibility of intersections in refine.
    origin: Option<(Cfg, Domain)>,
}
/// Maximum interned nodes and total queued suffixes per observation.
/// Includes root labels and duplicate enqueue attempts. On label
/// overflow the entire observation is unknown, without a partial split.
/// With fewer nodes than the default, Runtime uses the bounded product
/// alone. Otherwise a separate completion index (default node allowance,
/// charged per MIR step and exit) can prune dead suffixes and settle
/// sticky answers early. Index overflow falls back to the same product.
/// Thus a tighter budget can lose precision even on a short prefix.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub nodes: usize,
    pub labels: usize,
}
impl Default for Budget {
    fn default() -> Self {
        Self { nodes: 20000, labels: 20000 }
    }
}

/// Relative to the selected observation. A Before or AfterNormal start
/// gets an Inside notification even in an otherwise empty interval.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub enum Phase {
    Before,
    Inside,
    After,
}
pub enum Step<S> {
    Yes,
    No,
    Continue(S),
}
/// Only At executes a MIR instruction. Before and AfterNormal are extra
/// notifications at the selected boundary. For AfterNormal, via is the
/// successful outgoing edge, otherwise it is the incoming edge. A point
/// has one Inside step. A span also includes the effects up to (excluding
/// Before, including At or successful AfterNormal) its first stop.
/// OnEdge(a,b) is Before(b) with via=Some((a, branch)). At Return,
/// AfterNormal carries the synthetic successful exit (at, Normal).
/// A non-normal exit at an AfterNormal stop closes the interval without
/// notifying success. Stops win ties with avoid points and re-entry.
///
/// Monitor obligations:
/// * Interpret via.0 at AfterNormal as the source of the outgoing edge
///   (the current location), at Before/At as the predecessor if retained.
/// * Gate verdicts on phase. A Yes/No in Before sticks to every later
///   selection. Neither verdict can establish that a span qualifies.
/// * In Borrowck keep at_end invariant around pending selected cycles. Debug
///   builds assert this. Borrowck uses it as the cycle verdict.
/// * Request incoming edges via needs_via on the post-step state, before
///   the successor is interned, including for pending call destinations.
pub trait Monitor {
    type S: Eq + std::hash::Hash + Clone;
    fn init(&self) -> Self::S;
    /// Opt out on ordinary steps. The selected location always retains
    /// its incoming edge through both Before and At callbacks. Span stops
    /// and competing boundaries also force incoming via, even on opt-out.
    fn needs_via(&self, _: &Self::S) -> bool {
        true
    }
    fn step(&self, cut: Cut, via: Option<(Location, BranchValue)>, ph: Phase, s: &Self::S) -> Step<Self::S>;
    /// Does a non-normal Runtime exit witness a still-pending claim?
    /// Completed verdicts and normal returns are always retained.
    fn observes_interruption(&self) -> bool {
        true
    }
    fn at_end(&self, s: &Self::S) -> bool;
}

/// One claim within a body, assigned in deterministic production order.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ClaimId(pub BodyId, pub u32);
/// A reaching definition including the optional successful return edge.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct DefKey(pub BodyId, pub super::draw_model::sites::DefinitionId, pub Option<Location>);
/// An issue outside loops or in a particular visit relative to this mark.
pub type LoopIssue = Epoch;
/// Borrowck identity scoped to a body and dynamic issue epoch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LoanKey(pub BodyId, pub BorrowIndex, pub LoopIssue);
/// Body-local transfer inventory index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransferId(pub usize);
/// Ordered MIR projections. Index operands carry their reaching definitions.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ComponentPath(pub Vec<(EndProjection, Option<DefKey>)>);
/// Typed participant. Unknown cannot license a named clause.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Subject {
    Place(PlaceId),
    Value(DefKey, ComponentPath),
    Slot(PlaceId, DefKey),
    Binding(Local),
    Loan(LoanKey),
    Caller,
    Unknown,
}
/// Premise and the observations it proves, indexed in the claim's support.
#[derive(Clone, Debug)]
pub struct Evidence {
    pub view: View,
    pub at: MarkWitness,
    pub subject: Subject,
    pub loan: Option<LoanKey>,
    pub transfer: Option<TransferId>,
    pub atoms: BitSet,
}
/// Deterministic family precedence for producers.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub enum FamilyRank {
    Borrow,
    Transfer,
    State,
    Drop,
    Staging,
}
/// Stable family-local wording key, independent of the rendered text.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct TemplateId(pub FamilyRank, pub &'static str);
/// Quantifier of the actual wording.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Force {
    Universal,
    Existential,
    Conditional,
}
/// Leg is the draw model's ordered branch/arm chain. Only asserted
/// legs may be unioned by merge_paths. Support remains per proposition.
#[derive(Clone, Debug)]
pub struct Stated {
    pub force: Force,
    pub asserted: Vec<Leg>,
}
/// R-core-b's result for one emitted clause, retaining every contributing id.
pub struct PhrasedClause {
    pub text: String,
    pub claims: Vec<ClaimId>,
    pub stated: Stated,
}
pub struct Claim {
    pub id: ClaimId,
    pub subject: Subject,
    pub pred: Predicate,
    pub mark: MarkRef,
    pub view: View,
    pub window: Window,
    pub support: Support,
    pub evidence: Vec<Evidence>,
    pub template: TemplateId,
    pub stated: Option<Stated>,
}
pub mod fam1 {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum P {
        End,
        Stops,
        Held,
        Continues,
        Origin,
        LastHolderUse,
        InUse,
        OtherPath,
        ChainOrigin,
        AlreadyOver,
        Received,
        LastUse,
        UsedAgain,
    }
}
pub mod fam2;
pub mod fam3 {
    #[derive(Debug)]
    pub enum P {
        Owns,
        Restricted,
        Permitted,
    }
}
pub mod fam4 {
    #[derive(Debug)]
    pub enum P {
        ScopeEnd,
    }
}
pub mod fam5 {
    #[derive(Debug)]
    pub enum P {
        Init { staged: bool },
        Visible,
        Initialized,
    }
}
#[derive(Debug)]
pub enum Predicate {
    Borrow(fam1::P),
    Transfer(fam2::P),
    State(fam3::P),
    Drop(fam4::P),
    Staging(fam5::P),
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PredKind {
    EventAtMark,
    State,
    Restriction,
    Permission,
}
impl Predicate {
    pub fn kind(&self) -> PredKind {
        match self {
            Self::State(fam3::P::Restricted) => PredKind::Restriction,
            Self::State(fam3::P::Permitted) => PredKind::Permission,
            Self::Borrow(fam1::P::LastUse | fam1::P::End | fam1::P::Stops | fam1::P::Origin | fam1::P::ChainOrigin | fam1::P::Received | fam1::P::LastHolderUse)
            | Self::Transfer(_)
            | Self::Drop(_)
            | Self::Staging(fam5::P::Init { .. }) => PredKind::EventAtMark,
            _ => PredKind::State,
        }
    }
}
/// Missing providers give no evidence. For slot_referents, None means
/// unresolved and Some(vec![]) means there is no referent.
pub struct ClaimProviders {
    pub transfer_support: fn(&BodyFacts, &BodyModel, TransferId, MarkRef, View) -> Support,
    pub transfer_provenance: fn(&BodyFacts, &BodyModel, TransferId) -> (Subject, Subject, Vec<Evidence>),
    /// The model supplies the body id and the number of incoming observations.
    pub binding_visible: fn(&BodyFacts, &BodyModel, Local, MarkRef, View) -> Support,
    pub slot_referents: fn(&BodyFacts, &BodyModel, PlaceId, MarkRef, View) -> Option<Vec<(PlaceId, Support)>>,
}
impl Default for ClaimProviders {
    fn default() -> Self {
        Self {
            transfer_support: |f, m, _, mark, v| Support::missing(&domain(f, m, mark, v, Window::At)),
            transfer_provenance: |_, _, _| (Subject::Unknown, Subject::Unknown, vec![]),
            binding_visible: |f, m, _, mark, v| Support::missing(&domain(f, m, mark, v, Window::At)),
            slot_referents: |_, _, _, _, _| None,
        }
    }
}
