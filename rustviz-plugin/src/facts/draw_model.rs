//! Single-source drawing model (designed in round A1 of
//! `docs/rustviz3/single-source-drawing.md`).
//!
//! For each function, place and control-flow leg, the model lists the
//! maximal intervals of constant drawn state, the boundaries between them
//! (every fact effect on the place is a boundary, even one that leaves the
//! drawn state unchanged), where the place forks and joins, and the arrows
//! between places. It is computed from the facts alone: the MIR samples on
//! each leg (`LegMap::samples`), the cells at their points (`StateTable`),
//! and the fact effects (`Row::facts`). No walk mark filters it, unlike
//! `StateTable::transitions`, whose `marked` / `receipt` callbacks come
//! from walk events.
//!
//! The single-source renderer (`svg_frontend/single.rs`) draws from it:
//! `single_body` builds one model per drawn body.
use crate::facts::availability::EmptyCause;
use crate::row_space::RowOf;
use super::place_wording::{self, Root, Style};
use super::legs::{Boundary as LegBoundary, Sample};
use super::table::{DrawKey, FunctionStart, Init, RowCell, RowPlanColumn, StateTable};
use super::{BodyFacts, ColumnKind, DropHow, DropRoute, EndPlace, EndProjection, Ev, Fact, FactBorrowKind, LentKind, LoanInfo, LoanSource, Occurrence, SegmentPoint, SourceArm, PlaceId};
use rustc_borrowck::consumers::BodyWithBorrowckFacts;
use rustc_middle::mir::{Body, Local, Location, Place, ProjectionElem, Rvalue, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;
use rustc_utils::BodyExt;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

/// The model's debugging switches, read from the environment once (they
/// were read inside the per-place and per-switch loops): `RV3_LANE_DEBUG`,
/// `RV3_*_DUMP` and `RV3_*_CENSUS` print to stderr; `RV3_DRAW_MODEL_DUMP`
/// names a place (`name`, or `name*`).
pub(crate) struct DebugSwitches {
    pub lane: bool,
    pub site_census: bool,
    pub route_dump: bool,
    pub flow_dump: bool,
    pub arrow_dump: bool,
    pub site_dump: bool,
    pub instance_dump: bool,
    pub seam_census: bool,
    pub model_dump: Option<String>,
}

pub(crate) fn debug() -> &'static DebugSwitches {
    static SWITCHES: std::sync::OnceLock<DebugSwitches> = std::sync::OnceLock::new();
    SWITCHES.get_or_init(|| {
        let on = |name: &str| std::env::var_os(name).is_some();
        DebugSwitches {
            lane: on("RV3_LANE_DEBUG"),
            site_census: on("RV3_SITE_CENSUS"),
            route_dump: on("RV3_ROUTE_DUMP"),
            flow_dump: on("RV3_FLOW_DUMP"),
            arrow_dump: on("RV3_ARROW_DUMP"),
            site_dump: on("RV3_SITE_DUMP"),
            instance_dump: on("RV3_INSTANCE_DUMP"),
            seam_census: on("RV3_SEAM_CENSUS"),
            model_dump: std::env::var("RV3_DRAW_MODEL_DUMP").ok(),
        }
    })
}

#[path = "transfers.rs"]
pub(crate) mod transfers;
#[path = "edge_truth.rs"]
mod edge_truth;

#[path = "release_ends.rs"]
pub(crate) mod release_ends;

#[path = "transfer_census.rs"]
pub(crate) mod transfer_census;

#[path = "draw_model/sites.rs"]
pub(crate) mod sites;
#[path = "draw_model/exec.rs"]
pub(crate) mod exec;
#[path = "draw_model/exits.rs"]
pub(crate) mod exits;
#[path = "draw_model/cells.rs"]
pub(crate) mod cells;
mod lanes;
mod build;
mod place;
pub(crate) use lanes::lane_plan;
use sites::{EffectIx, FlowRole, Phase, DrawPlace, PlaceIx, SiteArena, SiteId, SiteOrigin};
pub(crate) use release_ends::{EndEndpoint, EndHolder, EndOccurrence, EndReason, EndWhy, PathId, PathKind, Rejoin, guard_binding_loan, guard_binding_unread};

// ---------------------------------------------------------------------------
// Pure rules (unit-tested below).
// ---------------------------------------------------------------------------

/// One maximal run of a constant state over consecutive points of one leg.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Interval<S> {
    /// Rows of the first and last point in the run.
    pub from: usize,
    pub to: usize,
    pub state: S,
}

/// The interval rule: consecutive points with equal states form one
/// interval; a point with no cell (`None`) ends the current interval and
/// starts none. Points must be in leg order.
pub(crate) fn intervals<S: Clone + PartialEq>(points: &[(usize, Option<S>)]) -> Vec<Interval<S>> {
    let mut out: Vec<Interval<S>> = Vec::new();
    let mut open = false;
    for (row, state) in points {
        match state {
            Some(state) if open && out.last().is_some_and(|last| last.state == *state) => {
                out.last_mut().expect("open interval").to = *row;
            }
            Some(state) => {
                out.push(Interval { from: *row, to: *row, state: state.clone() });
                open = true;
            }
            None => open = false,
        }
    }
    out
}

/// Points strictly between two intervals of one leg where the place has no
/// cell: a fact hole when both neighbours hold a value (the place can't
/// vanish mid-leg and come back without an effect).
pub(crate) fn holes<S: Clone + PartialEq>(points: &[(usize, Option<S>)], has_value: impl Fn(&S) -> bool) -> Vec<usize> {
    let mut out = Vec::new();
    let mut last_value = false;
    let mut pending = Vec::new();
    for (row, state) in points {
        match state {
            None => if last_value { pending.push(*row) },
            Some(state) => {
                if has_value(state) { out.append(&mut pending); } else { pending.clear(); }
                last_value = has_value(state);
            }
        }
    }
    out.dedup();
    out
}

/// The unobserved ranges of one leg: from a point with no cell to the next
/// point with a value, when an earlier point had a value (the place exists
/// around the gap). Points must be in leg order.
pub(crate) fn unobserved<S>(points: &[(usize, Option<S>)], has_value: impl Fn(&S) -> bool) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let (mut seen_value, mut gap_from) = (false, None);
    for (row, state) in points {
        match state {
            None if seen_value => { gap_from.get_or_insert(*row); }
            None => {}
            Some(state) => {
                if has_value(state) {
                    if let Some(from) = gap_from.take() { if *row > from { out.push((from, *row)); } }
                    seen_value = true;
                } else { gap_from = None; seen_value = false; }
            }
        }
    }
    out
}

/// A field's end inherited from its struct's drop or storage end
/// (`inherited_ends`): a field moved out before the struct's drop isn't
/// dropped with it (its storage still ends with the struct's).
/// (Stating the end only on fields with dots of their own was tried: the
/// fields' lines then ended unstated, +173 column-ends keys.)
pub(crate) fn inherited_end(effects: BTreeSet<EffectKind>, had_value: Option<bool>) -> BTreeSet<EffectKind> {
    effects.into_iter().filter(|k| !matches!(k, EffectKind::Drop | EffectKind::Move) || had_value != Some(false)).collect()
}

/// Whether a span comes from a macro's expansion (not a desugaring such as
/// `for`, `?` or `.await`, whose branches are the code's own).
pub(crate) fn is_macro_expansion(span: rustc_span::Span) -> bool {
    matches!(span.ctxt().outer_expn_data().kind, rustc_span::hygiene::ExpnKind::Macro(..))
}

/// A leg's points without the states that hold only between two points of
/// the same row (a two-phase borrow's reservation before its activation,
/// `drained.drain(..)`): the line after the row shows the state the row
/// leaves, and the row's first state is where the line arrives.
/// (A state between two equal ones stays: `s = …` drops the old value and
/// takes the new one on one row, and the drop is the row's own event.)
pub(crate) fn without_row_transients<S: Clone + PartialEq>(points: &[(usize, Option<S>)]) -> Vec<(usize, Option<S>)> {
    // Runs of equal states within one row; an interior run whose
    // neighbours differ is dropped.
    let mut runs: Vec<(usize, usize)> = Vec::new();
    for i in 0..points.len() {
        match runs.last_mut() {
            Some((_, end)) if points[*end].0 == points[i].0 && points[*end].1 == points[i].1 => *end = i,
            _ => runs.push((i, i)),
        }
    }
    let mut keep = vec![true; points.len()];
    for k in 1..runs.len().saturating_sub(1) {
        let (prev, run, next) = (runs[k - 1], runs[k], runs[k + 1]);
        let row = points[run.0].0;
        if points[prev.1].0 == row && points[next.0].0 == row && points[prev.1].1 != points[next.0].1 {
            for flag in &mut keep[run.0..=run.1] { *flag = false; }
        }
    }
    points.iter().zip(keep).filter(|(_, k)| *k).map(|(p, _)| p.clone()).collect()
}

/// Whether a leg's path ends at `row`: no deeper leg (one through a further
/// arm, such as a `?`'s continuing arm) goes on from it at or after `row`.
/// (Deeper by its arms: a label's arm order is not their nesting.)
pub(crate) fn path_ends<S>(per_leg: &BTreeMap<Leg, Vec<(usize, Option<S>)>>, label: &Leg, row: usize) -> bool {
    let arms: BTreeSet<&(BranchId, usize)> = label.0.iter().collect();
    !per_leg.iter().any(|(other, points)| {
        let others: BTreeSet<&(BranchId, usize)> = other.0.iter().collect();
        others.len() > arms.len() && arms.is_subset(&others) && points.iter().any(|(r, _)| *r >= row)
    })
}

/// The one arm whose entries reach a block (an arm's exit path before its
/// branch's join), if exactly one does.
pub(crate) fn only_reaching<A: Copy + PartialEq, B: Ord>(reached: &[(A, BTreeSet<B>)], block: &B) -> Option<A> {
    let mut arms: Vec<A> = Vec::new();
    for (arm, blocks) in reached { if blocks.contains(block) && !arms.contains(arm) { arms.push(*arm); } }
    match arms.as_slice() { [arm] => Some(*arm), _ => None }
}

/// Fills each run of `None` points that lies between two equal states with
/// a value (`unobserved`'s gaps whose two sides agree) with that state.
pub(crate) fn fill_unobserved<S: Clone + PartialEq>(points: &mut [(usize, Option<S>)], has_value: impl Fn(&S) -> bool, dead: &[usize]) {
    let mut last: Option<usize> = None;
    for i in 0..points.len() {
        let Some(state) = points[i].1.clone() else { continue };
        if let Some(from) = last.filter(|&from| from + 1 < i && points[from].1.as_ref() == Some(&state) && has_value(&state)
            && !points[from + 1..i].iter().any(|(row, _)| dead.contains(row)))
        {
            for point in &mut points[from + 1..i] { point.1 = Some(state.clone()); }
        }
        last = Some(i);
    }
}

/// Task A: one observation of a place on a drawn leg, in the planner's row
/// order: the row it is drawn on (a layout preference), the state it shows,
/// the MIR location it observes (if any), and its site in the body's arena.
/// It replaces the `(row, state)` points with a parallel array of
/// locations.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Observation {
    pub row: usize,
    pub state: Option<Permission>,
    #[serde(skip)]
    pub at: Option<rustc_middle::mir::Location>,
    pub site: SiteId,
}

/// The `(row, state)` projection the pure rules read.
pub(crate) fn row_states(obs: &[Observation]) -> Vec<(usize, Option<Permission>)> {
    obs.iter().map(|o| (o.row, o.state.clone())).collect()
}

/// Per leg, `row_states`.
pub(crate) fn leg_row_states(per_leg: &BTreeMap<Leg, Vec<Observation>>) -> BTreeMap<Leg, Vec<(usize, Option<Permission>)>> {
    per_leg.iter().map(|(leg, obs)| (leg.clone(), row_states(obs))).collect()
}

/// `fill_unobserved` on observations: a filled observation keeps its own
/// site's identity as a derived `fill` site of the neighbour it copies.
fn fill_unobserved_observations(obs: &mut [Observation], dead: &[usize], arena: &mut SiteArena, place: PlaceIx) {
    let mut points = row_states(obs);
    let before = points.clone();
    fill_unobserved(&mut points, Permission::has_value, dead);
    let mut source: Option<usize> = None;
    for i in 0..obs.len() {
        if before[i].1.is_some() { source = Some(i); continue; }
        if points[i].1.is_none() { continue; }
        let of = source.map(|j| obs[j].site);
        let route = arena.get(obs[i].site).route;
        let home = obs[i].site;
        obs[i].site = arena.derived(place, "fill", of, route, obs[i].row);
        arena.fill_homes.insert(obs[i].site, home);
        obs[i].state = points[i].1.clone();
    }
}

/// The leg live at a row, and the place's state after the row on it (D11).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LiveRow<S = Permission> {
    pub leg: Leg,
    pub state: Option<S>,
}

/// D11, the live-leg rule. At each row, the live leg is:
/// - on a row where a leg takes a joined state (`joins`: a branch's join,
///   a loop exit, a break target, a resumed arm's exit), that leg;
/// - otherwise the deepest leg with an observation on the row (the arm
///   whose path runs it, not the leg it left);
/// - on a row no leg observes (no MIR runs there), the previous row's.
/// The state is the leg's last observation on the row, in MIR order.
pub(crate) fn live_rows<S: Clone>(
    per_leg: &BTreeMap<Leg, Vec<(usize, Option<S>)>>, joins: &[(usize, Leg)],
) -> BTreeMap<usize, LiveRow<S>> {
    let depth = |leg: &Leg| leg.len();
    let rows: BTreeSet<usize> = per_leg.values().flatten().map(|(row, _)| *row).collect();
    let (Some(&first), Some(&last)) = (rows.first(), rows.last()) else { return BTreeMap::new() };
    // Whether a leg is observed again after `row` (its path goes on).
    let goes_on = |leg: &Leg, row: usize| per_leg[leg].iter().any(|(r, _)| *r > row);
    let mut out = BTreeMap::new();
    let mut previous: Option<LiveRow<S>> = None;
    for row in first..=last {
        let observed: Vec<(&Leg, &Option<S>)> = per_leg.iter()
            .filter_map(|(leg, points)| points.iter().rfind(|(r, _)| *r == row).map(|(_, state)| (leg, state))).collect();
        let joined = joins.iter().filter(|(r, _)| *r == row).find_map(|(_, leg)| observed.iter().find(|(l, _)| *l == leg));
        // The leg whose path goes on past the row first (an arm that ends
        // here hands over to the one that starts), then the deepest.
        let chosen = joined.or_else(|| observed.iter().max_by(|a, b| goes_on(a.0, row).cmp(&goes_on(b.0, row))
            .then(depth(a.0).cmp(&depth(b.0))).then_with(|| b.0.cmp(a.0))));
        let live = match chosen {
            Some((leg, state)) => LiveRow { leg: (*leg).clone(), state: (*state).clone() },
            None => {
                // No observation on the row (no MIR runs there): a leg that
                // spans it, the previous row's if it does.
                let spans = |leg: &Leg| per_leg[leg].iter().any(|(r, _)| *r < row) && goes_on(leg, row);
                let keep = previous.as_ref().filter(|p| per_leg.get(&p.leg).is_some_and(|_| spans(&p.leg)));
                let other = || per_leg.keys().filter(|l| spans(l)).max_by_key(|l| depth(l)).map(|leg| LiveRow {
                    leg: leg.clone(),
                    state: per_leg[leg].iter().filter(|(r, _)| *r < row).last().and_then(|(_, s)| s.clone()),
                });
                match keep.cloned().or_else(other).or_else(|| previous.clone()) { Some(l) => l, None => continue }
            }
        };
        previous = Some(live.clone());
        out.insert(row, live);
    }
    out
}

/// The fork rule, per place: a place that exists when the branch is
/// entered forks there iff one of its boundaries lies strictly inside the
/// branch (on a leg through one of its arms), or its cells at the arms'
/// exits differ. A place bound inside an arm lives on that arm only and
/// never forks.
pub(crate) fn forks<B: PartialEq, S: PartialEq>(
    branch: &B, on_entry: bool, boundary_legs: &[Vec<B>], arm_exits: &[Option<S>],
) -> bool {
    // (An arm that doesn't observe the place says nothing about it.)
    let observed: Vec<&S> = arm_exits.iter().flatten().collect();
    on_entry && (boundary_legs.iter().any(|leg| leg.contains(branch))
        || observed.windows(2).any(|pair| pair[0] != pair[1]))
}

/// What a student reads off a stroke: whether the place has a value (and
/// how surely), whether part of it is gone, which kinds of loan restrict
/// it, and whether the reference it holds is still in use. Loan ids are not
/// part of it: a new loan of the same kind keeps the same permissions.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Permission {
    pub init: Init,
    pub partial: bool,
    pub shared: bool,
    pub mutable: bool,
    pub reference_live: Option<bool>,
    /// K7 (lfH): a two-phase borrow's reservation restricts the place:
    /// until the call starts it can be read but not written, moved or
    /// mutably borrowed again (E0499/E0506), as under a shared loan. The
    /// stroke's style reads it (`single::state_of`), as the title does.
    /// It is no part of the permission's identity (`PartialEq`): where a
    /// reservation starts and activates is the loan's own boundaries, and
    /// a reservation inside one statement (`v.push(x)`) adds none.
    pub reserved: bool,
}

impl PartialEq for Permission {
    fn eq(&self, other: &Self) -> bool {
        (self.init, self.partial, self.shared, self.mutable, self.reference_live)
            == (other.init, other.partial, other.shared, other.mutable, other.reference_live)
    }
}
impl Eq for Permission {}

/// How the boundary selection rule classifies one sample on one place.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Selection {
    /// A fact effect acts on the place here: always a dot.
    Effect,
    /// A MIR statement starts or ends the place's observed cell (a binding,
    /// a storage end): a dot.
    Lifetime,
    /// A MIR statement changes the permission with no fact effect on the
    /// place: a dot, and a fact gap the comparator reports.
    Unexplained,
    /// A change at a leg seam (an arm entry or exit, a join, an observation
    /// with no statement): the fork or join of the place carries it; no dot
    /// of its own.
    Seam,
    /// The DrawKey changes (loan ids, a temporary loan of the same kind)
    /// but the permission does not: no dot, the stroke continues.
    SamePermission,
    /// Neither side holds a value (a `StorageDead` of a moved-out or never
    /// assigned slot): no destructor runs and nothing is lost. No dot; the
    /// interval already ended at the move or cleanup.
    EmptyStorage,
    /// A loan's end on a holder whose value is no longer live here (its
    /// reference was last used earlier, or it was moved): no dot on the
    /// holder. The lender's own boundary states the release (D2/D9).
    DeadHolderRelease,
    /// Nothing changes and nothing acts here.
    Unchanged,
}

impl Selection {
    pub(crate) fn is_dot(self) -> bool {
        matches!(self, Self::Effect | Self::Lifetime | Self::Unexplained)
    }
}

/// Whether a place holds a value that is in use: it has a value, and if it
/// is a reference, the reference is still live.
pub(crate) fn live_value(p: &Permission) -> bool {
    p.has_value() && p.reference_live != Some(false)
}

/// geoR (M2): whether a boundary draws a mark of its own, the one notion of
/// "drawn" the lane plan, the terminal producers and the renderer share.
/// - A storage boundary with nothing to state (a `Lifetime` cell start or
///   end with no effect, attachment, call, binding or staging, on a row or
///   a cleanup) is silent.
/// - The fork or join of a branch that doesn't divide the place, where the
///   place doesn't change, draws no dot.
/// - Otherwise a selected dot, or a structural mark, is drawn.
pub(crate) fn painted(b: &ModelBoundary, branches: &BTreeMap<BranchId, PlaceBranch>) -> bool {
    let silent = b.selection == Selection::Lifetime && b.effects.is_empty() && b.attachment.is_none()
        && b.call.is_none() && b.binds.is_none() && b.staged.is_none() && matches!(b.structure, "row" | "cleanup");
    if silent { return false; }
    if matches!(b.structure, "fork" | "join") {
        return b.changed || b.branch.as_ref().is_some_and(|k| branches.get(k).is_some_and(|pb| pb.divides()));
    }
    b.selection.is_dot() || matches!(b.structure, "fn_entry" | "fn_entry_field" | "fn_exit" | "cleanup" | "loop_end" | "loop_exit" | "never_returns" | "break_jump" | "guard_fail")
}

/// The state where several edges meet with no join cell of their own (a
/// break target): a value present on some incoming paths only is "maybe";
/// a loan or a missing part on any path counts.
pub(crate) fn merge_permissions(incoming: &[Permission]) -> Option<Permission> {
    let first = incoming.first()?;
    let init = if incoming.iter().all(|p| p.init == first.init) { first.init }
        else if incoming.iter().any(Permission::has_value) && incoming.iter().any(|p| !p.has_value()) { Init::Maybe }
        else if incoming.iter().all(Permission::has_value) {
            // Present on every path, partly moved on some: not usable whole.
            if incoming.iter().any(|p| p.init == Init::Maybe) { Init::Maybe } else { Init::Partly }
        } else { Init::Moved };
    Some(Permission {
        init,
        partial: incoming.iter().any(|p| p.partial),
        shared: incoming.iter().any(|p| p.shared),
        mutable: incoming.iter().any(|p| p.mutable),
        reference_live: incoming.iter().filter_map(|p| p.reference_live).reduce(|a, b| a || b),
        reserved: incoming.iter().any(|p| p.reserved),
    })
}

/// The boundary selection rule. `statement`: the sample is a MIR
/// statement's own effect (`Sample::effect`), not a leg seam. Structural
/// boundaries (forks, joins, function entry and exits, shared cleanups) are
/// added separately and are always dots.
pub(crate) fn select(
    input: Option<&Permission>, output: Option<&Permission>, effect: bool, statement: bool, key_changed: bool,
) -> Selection {
    if let (Some(a), Some(b)) = (input, output) {
        if !a.has_value() && !b.has_value() && a != b && !effect { return Selection::EmptyStorage; }
    }
    if effect { return Selection::Effect; }
    let changed = match (input, output) {
        (Some(a), Some(b)) => a != b,
        (None, None) => false,
        _ => true,
    };
    match (changed, statement, input.zip(output).is_some()) {
        (true, true, true) => Selection::Unexplained,
        (true, true, false) => Selection::Lifetime,
        (true, false, _) => Selection::Seam,
        (false, _, _) if key_changed => Selection::SamePermission,
        _ => Selection::Unchanged,
    }
}

/// A normal MIR edge retained through arrow planning. Debug spelling is only
/// emitted at the diagnostic serialization boundary.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MirEdge {
    pub from: Location,
    pub to: Location,
}

impl Serialize for MirEdge {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&format!("{:?} -> {:?}", self.from, self.to))
    }
}

pub(crate) fn serialize_location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{at:?}"))
}

pub(crate) fn serialize_optional_location<S: serde::Serializer>(at: &Option<Location>, s: S) -> Result<S::Ok, S::Error> {
    at.map(|at| format!("{at:?}")).serialize(s)
}

fn location_list<S: serde::Serializer>(locations: &[Location], s: S) -> Result<S::Ok, S::Error> {
    s.collect_seq(locations.iter().map(|at| format!("{at:?}")))
}

/// One arrow's MIR occurrence (the arrow audit, arrj1): the body and
/// location it comes from, the place MIR actually transfers there (with its
/// projection: a field, a pointee, an element), the transfer kind, the
/// runtime edge, and the callee when the location is a real call. A
/// renderer labels the arrow from this: the projected place, the true kind,
/// and a function endpoint only where `call` names one.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ArrowRecord {
    pub arrow: Arrow,
    /// All proofs represented by this render mark, including coalesced loans.
    pub ends: Vec<usize>,
    pub body: BodyId,
    /// The MIR location (`bb3[4]`).
    #[serde(serialize_with = "serialize_optional_location")]
    pub at: Option<Location>,
    /// The transferred place as MIR names it (`(*_1)[_3]`).
    pub place: Option<String>,
    /// Canonical source identity within `body`, before presentation aliases.
    pub source_place: Option<PlaceId>,
    /// A temporary borrow of a reference slot used only to form a coerced
    /// reborrow. The eventual holder receives the referent loan instead.
    pub coercion_input: bool,
    /// D36: a `Borrow` that is an implicit shared reborrow `&(*y)` of a
    /// whole shared reference `y`, stored whole in a binding (`x = y;`):
    /// y's name. It is worded as the copy the student wrote; the loan
    /// stays the borrow checker's. (y's name, y's local, the holder's local.)
    #[serde(skip)]
    pub copied_reference: Option<(String, Local, Local)>,
    /// bkfix 1: a hand-off a macro's expansion makes to its own calls,
    /// named by the enclosing value (`p` for `println!("{}", p.y)`): the
    /// column of the place it refers to (`p.y`), which the renderer draws
    /// instead, or names as the part passed where it has no column.
    #[serde(skip)]
    pub macro_alias: Option<PlaceId>,
    /// bkfix 15 with lfS (D72.4): a method receiver's borrow drawn at its
    /// issue row only, whose call runs on a later row (the call's
    /// terminator, `list.sort_by_key(|r| { … })` closing at L7): that row,
    /// for the issue row's ƒ to say the reference is made here for the
    /// call, never that it is passed here.
    #[serde(skip)]
    pub receiver_call_row: Option<usize>,
    /// Execution-order counterpart of `receiver_call_row`: the call terminator's
    /// MIR location.
    #[serde(skip)]
    pub receiver_call_at: Option<Location>,
    /// The same place in source terms (`*list[_]`, `pair.0`, `*b`): the
    /// identity the model compares (S2 keys it by MIR local).
    pub place_label: Option<String>,
    /// The same place as the student writes it (`place_wording`): `self.n`,
    /// "an element of v". `None` for a variant's part, which
    /// `payload_label` names when every occurrence agrees.
    pub place_words: Option<place_wording::PlacePhrase>,
    /// A typed enum projection in teaching language. The MIR spelling in
    /// `place_label` remains the identity used by the model.
    pub payload_label: Option<place_wording::PlacePhrase>,
    /// The assignment which installs a call result in its destination.
    /// In a multiline literal this differs from the producer's location.
    #[serde(serialize_with = "serialize_optional_location")]
    pub result_store: Option<Location>,
    /// Task E: the MIR stores that install the transferred value in a
    /// binding or through a reference: a call's result
    /// (`ResultDestination::Binding`'s store, whatever the result's type),
    /// and every store whose value `Flow::value` traces through this
    /// occurrence (`*m = s3`'s `(*_2) = move _7` after `_7 = move s3`).
    /// The arrow's head is the destination's effect at one.
    #[serde(serialize_with = "location_list")]
    pub destination_stores: Vec<Location>,
    /// Task E: the MIR stores the transferred value was carried by before
    /// this occurrence reads it, from the read outward (`Flow::value`'s
    /// `via`, to the displayed bindings): `_5 = move s1` before
    /// `add(move _5, ..)`. The arrow's tail is the source's effect at one.
    #[serde(serialize_with = "location_list")]
    pub source_stores: Vec<Location>,
    /// A destination with no column, such as an aggregate literal.
    pub destination_label: Option<place_wording::PlacePhrase>,
    /// txfix19: the value reaches `destination_label`'s aggregate through
    /// a conversion (`bound as i32`), not as the copy itself.
    pub destination_converted: bool,
    /// Numeric casts along the unique chain of unnamed MIR operands,
    /// in execution order. Never infer a conversion from display types.
    #[serde(skip)]
    pub conversions: Vec<String>,
    /// Whether the transferred place is a projection of its local (a field,
    /// a pointee, an element). It may still be an entire displayed column;
    /// `BodyModel::source_is_part` compares their canonical identities.
    pub projected: bool,
    /// Drawn endpoint resolved from the transferred MIR place.
    pub from_columns: Vec<String>,
    /// "move" | "copy" | "shared" | "mut" | "unique" (a closure's unique
    /// capture) | "capture" (a closure aggregate's operand) | "release" |
    /// "return".
    pub transfer: &'static str,
    /// The edge out of the location when it has one (`bb3[5] -> bb4[0]`).
    pub edge: Option<MirEdge>,
    /// The callee, only when the location is a `Call` terminator.
    pub call: Option<String>,
    /// T1: the producer callee when this arrow's source is a call's return
    /// value (only set when that call has a normal return edge).
    pub from_call: Option<String>,
    /// M0: the call occurrence a transfer into a call reaches (`bb3[4]`):
    /// two calls of one function are two occurrences.
    #[serde(serialize_with = "serialize_optional_location")]
    pub consumer: Option<Location>,
    /// M0: the part of a call's result this transfer carries, by the
    /// producer's call occurrence and the exact typed projection.
    pub call_result: Option<CallResultOrigin>,
    /// A region constraint alone does not establish pointer provenance.
    pub provenance_known: bool,
    /// This step takes an Option by value. Its result can preserve
    /// a lifetime that was already present in the input payload.
    #[serde(skip)]
    pub takes_option: bool,
    /// The normal edge of the library's Option::unwrap extracts T.
    #[serde(skip)]
    pub unwrap_reference: bool,
    /// G5: every lender column a call's result is tied to by its signature
    /// alone, when it is more than one (`longest(&a, &b)`): the result can
    /// refer to any of them, and each stays borrowed while it is in use.
    pub tied_lenders: Vec<String>,
    /// D13: the desugared protocol of `from_call`, when `from_call` is set.
    pub from_protocol: Option<&'static str>,
    /// D13: the desugared protocol this transfer belongs to, when the call is
    /// one the student didn't write: "for-loop" (`IntoIterator::into_iter`,
    /// `Iterator::next`), "closure-call" (`Fn*` dispatch), "try"
    /// (`Try::branch`, `FromResidual::from_residual`), "deref" (`Deref`/`DerefMut`),
    /// "index" (`Index`/`IndexMut`). Its clause folds into the written construct.
    pub protocol: Option<&'static str>,
    /// T4/T3: the call(s) whose signature ties a borrowed argument to the
    /// returned or stored holder (e.g., `"as_str"`, `"downgrade"`, `"Box::new"`).
    pub via: Option<String>,
    /// lfQ (R7): the producer is a closure written where it is called,
    /// `(|| 7)()`: drawn from a function node "the inline closure".
    pub inline_closure: bool,
    /// lfQ (1888): a mutable loan a call (`via`) stores in its receiver as
    /// a shared reference (`nested.push(pick(&mut p, &q, f))`, where `pick`
    /// returns `&&String`): every argument that carries the loan into the
    /// receiver is a `&T`. The receiver holds only shared access, but the
    /// borrow checker keeps the mutable loan live while it is in use.
    /// `Some(binding)`: `binding` when the lender is a reference binding
    /// borrowed itself (`&mut p`, `p: &String`), not its referent.
    pub stored_shared: Option<bool>,
    /// agg5 (#1570): a shared reborrow a call stores in its receiver
    /// (`vr.push(r)`, `vs.push(r1.as_str())` with `r: &String` made from
    /// `&mut s`): the storing call (the one whose receiver is the holder)
    /// and the mutable loans the reborrowed reference held where it was
    /// taken (borrowck's `made_through`), which the holder holds after the
    /// row, by their loan identities. The borrow checker keeps each live
    /// while the holder is in use.
    pub stored_keeps: Option<(String, Vec<usize>)>,
    /// The call whose receiver retains this loan, rather than a call returning a reference.
    pub stored_by: Option<String>,
    /// MIR temporary receiving this operand before its result reaches a consumer.
    pub destination_temp: Option<PlaceId>,
    /// Borrowck loan id for `Borrow` and `Release` arrows.
    pub loan: Option<usize>,
    /// Whether the transferred MIR value's type is `Copy` (from MIR types,
    /// replacing source-text `Copy` heuristics).
    pub copy_value: Option<bool>,
    pub value_type: Option<super::semantics::ValueType>,
    /// txfix7 B: how a text names the transferred value when it is an
    /// aggregate (`a Part value`, `a tuple`), from its MIR type: a struct
    /// payload holding a reference is not itself a reference.
    #[serde(skip)]
    pub value_noun: Option<place_wording::PlacePhrase>,
    /// D1: true when this arm transfer writes into a conditional's staging
    /// temporary and the visible destination receives the selected value only
    /// at the common MIR assignment after the branches join (`Join::changes`'s
    /// `result_store`).
    pub staged_branch_result: bool,
    /// This occurrence produces a value for a later store. In particular,
    /// the destination of a projected arrow can still be unbound even if
    /// the aggregate's own assignment is spanned at the entire initializer.
    #[serde(skip)]
    pub preparing: bool,
    /// S2: the transfer writes a `let` binding's slot before the binding
    /// exists (`LetBindings::staged`): its destination is the binding's
    /// value-to-be, which the binding gets where its `let` finishes.
    pub staged_binding: Option<StagedBinding>,
    /// Exact sampled CFG leg of a release, before any drawing folds.
    pub release_leg: Option<Leg>,
    pub release_condition: Option<ReleaseCondition>,
    pub release_holder_proven: bool,
    /// Other restrictions on the lender at this exact end's successor.
    pub release_remaining: Vec<usize>,
    /// M0: the semantic effect the arrow draws (`EffectId`).
    pub effect: Option<EffectId>,
    /// G3: a transfer on one outcome of a boolean test whose other outcome
    /// gives the same destination another source (an or-pattern's
    /// alternatives, `(true, x, y) | (false, y, x)`): the tested place as
    /// written and the outcome (`bool_edge`).
    pub condition: Option<(String, bool)>,
    /// M0: the new value the transferred one is put in before the consumer
    /// receives it (`P` in `Box::new(P { name: f() })`): a tuple, an array
    /// or the named type.
    pub wrapped_in: Option<String>,
    /// M0: one of a complete set of alternative sources (a branch's value
    /// passed on): the reaching store (`bb4[1]`) that selects this one.
    #[serde(serialize_with = "serialize_optional_location")]
    pub alternative: Option<Location>,
    /// T2: a fact occurrence that stages a call's operand (`_5 = move s`
    /// before `take(move _5)`): that call's location. It is the same
    /// written transfer as the call's own fact.
    pub operand_of: Vec<(Occurrence, usize)>,
    /// T2: where in its destination a call result goes, when that is a part
    /// with no column of its own (`the V6 payload of loopback`, a field of
    /// an aggregate argument: `a List value passed to Box::new`).
    pub destination_part: Option<place_wording::PlacePhrase>,
    /// T2: a closure call's result (`Fn*` dispatch, D13): the column of
    /// the closure called, the written call's mark.
    pub callable: Option<String>,
    /// The receiver's MIR place; a shared display name is not its identity.
    #[serde(skip)]
    pub callable_place: Option<PlaceId>,
    /// The receiver's MIR local; a shared display name is not its identity.
    #[serde(skip)]
    pub callable_local: Option<Local>,
    /// D46.4: a capture into a closure the program passes straight to a
    /// call (`thread::spawn(move || …)`): that call's location, the one
    /// call whose arguments move the closure aggregate's temporary. (The
    /// capture's record has no `consumer`: it reaches the closure.)
    #[serde(skip)]
    pub capture_call: Option<Location>,
    /// Resolved consuming call; a producer is not the receiving endpoint.
    #[serde(skip)]
    pub consumer_id: Option<super::call_relationships::CallId>,
    #[serde(skip)]
    pub from_places: Vec<PlaceId>,
    #[serde(skip)]
    pub to_places: Vec<PlaceId>,
    #[serde(skip)]
    pub destination_place: Option<PlaceId>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ReceiverStore {
    #[serde(serialize_with = "serialize_location")]
    pub at: Location,
    pub place: PlaceId,
    pub receiver: String,
    pub callee: String,
    pub exact: bool,
    /// Every normal continuation from the issue reaches this store
    /// along a straight-line sequence of blocks.
    pub straight: bool,
    /// A mutable borrow coerced/downgraded to a shared reference when stored
    /// in the receiver (e.g. `Vec<&T>::push(&mut a)` or `Vec<&T>::push(id(&mut a))`).
    pub shared_downgrade: bool,
}

impl ArrowRecord {
    /// D17: the call occurrence (`bb3[4]`) whose result this record
    /// carries, for naming it as written: the traced origin's, else the call
    /// edge the transfer leaves on (a whole result taken out of a temporary
    /// aggregate keeps no `call_result`), else the record's own location.
    pub(crate) fn producer_at(&self) -> Option<&Location> {
        self.from_call.as_ref()?;
        self.call_result.as_ref().map(|o| &o.at)
            .or(self.edge.as_ref().map(|e| &e.from))
            .or(self.at.as_ref())
    }
    pub(crate) fn transfer_kind(&self) -> super::semantics::TransferKind {
        use super::semantics::TransferKind;
        let kind = TransferKind::from_fact(self.transfer);
        match kind {
            TransferKind::Move | TransferKind::Capture | TransferKind::Unknown if self.value_type.map(|t| t.copy).or(self.copy_value) == Some(true) => TransferKind::Copy,
            _ => kind,
        }
    }
}

/// D13: the desugared protocol a call belongs to (see `ArrowRecord::protocol`).
pub(crate) fn call_protocol<'tcx>(tcx: TyCtxt<'tcx>, func: &rustc_middle::mir::Operand<'tcx>) -> Option<&'static str> {
    use rustc_hir::LangItem;
    let (def_id, _) = func.const_fn_def()?;
    let def_id = tcx.trait_item_of(def_id).unwrap_or(def_id);
    if tcx.is_lang_item(def_id, LangItem::IntoIterIntoIter) || tcx.is_lang_item(def_id, LangItem::IteratorNext) {
        return Some("for-loop");
    }
    if tcx.is_lang_item(def_id, LangItem::TryTraitBranch) || tcx.is_lang_item(def_id, LangItem::TryTraitFromResidual)
        || tcx.is_lang_item(def_id, LangItem::TryTraitFromOutput)
    {
        return Some("try");
    }
    let trait_id = tcx.trait_of_assoc(def_id)?;
    if [LangItem::Fn, LangItem::FnMut, LangItem::FnOnce].into_iter().any(|item| tcx.is_lang_item(trait_id, item)) {
        return Some("closure-call");
    }
    if [LangItem::Deref, LangItem::DerefMut].into_iter().any(|item| tcx.is_lang_item(trait_id, item)) {
        return Some("deref");
    }
    if [LangItem::Index, LangItem::IndexMut].into_iter().any(|item| tcx.is_lang_item(trait_id, item)) {
        return Some("index");
    }
    None
}

/// Protocol folding is attached to the exact MIR call. A normal HIR call
/// whose typed callee and call span match MIR was written explicitly, including
/// UFCS and method calls with arbitrary whitespace.
pub(crate) fn occurrence_protocol<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<&'static str> {
    use rustc_hir::ExprKind;
    let TerminatorKind::Call { func, fn_span, call_source, .. } = &body[at.block].terminator().kind else { return None };
    // (CR16, D13/D19: the `PartialEq::eq` call MIR makes to compare the
    // scrutinee with a string literal pattern, `"a" => …`, which the
    // student never wrote.)
    if *call_source == rustc_middle::mir::CallSource::MatchCmp { return Some("pattern"); }
    let tag = call_protocol(tcx, func)?;
    if *call_source == rustc_middle::mir::CallSource::Normal && fn_span.desugaring_kind().is_none() {
        struct WrittenCall<'tcx> { tcx: TyCtxt<'tcx>, target: rustc_hir::def_id::DefId, span: rustc_span::Span, found: bool }
        impl<'v> rustc_hir::intravisit::Visitor<'v> for WrittenCall<'_> {
            fn visit_expr(&mut self, expr: &'v rustc_hir::Expr<'v>) {
                let typeck = self.tcx.typeck(expr.hir_id.owner.def_id);
                let written = match expr.kind {
                    ExprKind::Call(callee, _) if callee.span.source_equal(self.span) || expr.span.source_equal(self.span) =>
                        match typeck.expr_ty(callee).kind() { rustc_middle::ty::FnDef(def, _) => Some(*def), _ => None },
                    ExprKind::MethodCall(segment, ..) if segment.ident.span.source_equal(self.span)
                        || segment.ident.span.with_hi(expr.span.hi()).source_equal(self.span) => typeck.type_dependent_def_id(expr.hir_id),
                    _ => None,
                };
                self.found |= written.is_some_and(|def| self.tcx.trait_item_of(def).unwrap_or(def) == self.target);
                rustc_hir::intravisit::walk_expr(self, expr);
            }
        }
        let (target, _) = func.const_fn_def()?;
        let mut written = WrittenCall { tcx, target: tcx.trait_item_of(target).unwrap_or(target), span: *fn_span, found: false };
        if let Some(local) = body.source.def_id().as_local() {
            if let Some(hir_body) = tcx.hir_maybe_body_owned_by(local) {
                rustc_hir::intravisit::Visitor::visit_body(&mut written, hir_body);
            }
        }
        let explicit = written.found;
        if explicit { return None; }
    }
    Some(tag)
}

/// D46.4: the call a closure aggregate built at `at` is passed straight
/// to (`thread::spawn(move || …)`): the one call whose arguments move the
/// aggregate's temporary. `None` for a closure bound to a variable.
fn capture_call(body: &Body<'_>, facts: &BodyFacts, at: Location) -> Option<Location> {
    let StatementKind::Assign(a) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
    let local = a.0.as_local().filter(|l| !facts.bindings.locals.contains_key(l))?;
    let mut calls = body.basic_blocks.iter_enumerated().filter(|(_, data)| matches!(&data.terminator().kind,
        TerminatorKind::Call { args, .. } if args.iter().any(|arg| arg.node.place().is_some_and(|p| p.as_local() == Some(local)))))
        .map(|(block, _)| body.terminator_loc(block));
    let call = calls.next()?;
    calls.next().is_none().then_some(call)
}

/// The fact producer records the particular MIR operand, including at a
/// multi-operand instruction. Select the original MIR place by that identity:
/// reconstructing its field types can erase the inference regions needed by
/// the value-flow graph. Labels never select a capture or call argument.
fn fact_transfer<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ev: &Ev) -> Option<(Place<'tcx>, &'static str)> {
    use rustc_middle::mir::{BorrowKind, MutBorrowKind, Operand};
    let wanted = ev.place.as_ref()?;
    let selected = |place: Place<'tcx>| PlaceId::new(tcx, place) == *wanted;
    let operand = |op: &Operand<'tcx>| match op {
        Operand::Move(p) if selected(*p) => Some((*p, "move")),
        Operand::Copy(p) if selected(*p) => Some((*p, "copy")),
        _ => None,
    };
    let at = ev.occurrence.at;
    let data = &body[at.block];
    if let Some(stmt) = data.statements.get(at.statement_index) {
        let StatementKind::Assign(a) = &stmt.kind else { return None };
        return match &a.1 {
            Rvalue::Aggregate(kind, operands) if matches!(**kind, rustc_middle::mir::AggregateKind::Closure(..)) =>
                operands.iter().find_map(operand).map(|(place, _)| (place, "capture")),
            Rvalue::Use(op) => operand(op),
            Rvalue::Ref(_, kind, place) if selected(*place) => Some((*place, match kind {
                BorrowKind::Shared => "shared",
                BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture } => "unique",
                BorrowKind::Mut { .. } => "mut",
                BorrowKind::Fake(_) => return None,
            })),
            _ => None,
        };
    }
    match &data.terminator().kind {
        TerminatorKind::Call { args, .. } => args.iter().find_map(|arg| operand(&arg.node)),
        _ => None,
    }
}

/// The place a MIR location transfers, and how: an assignment's operand or
/// borrowed place, or a call's first argument. Aggregate operands require
/// `fact_transfer` to identify the particular captured place.
pub(crate) fn transfer_at<'tcx>(body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<(Place<'tcx>, &'static str)> {
    use rustc_middle::mir::{BorrowKind, MutBorrowKind, Operand};
    let data = body.basic_blocks.get(at.block)?;
    let operand = |op: &Operand<'tcx>| match op {
        Operand::Move(p) => Some((*p, "move")),
        Operand::Copy(p) => Some((*p, "copy")),
        _ => None,
    };
    if let Some(stmt) = data.statements.get(at.statement_index) {
        let StatementKind::Assign(assign) = &stmt.kind else { return None };
        return match &assign.1 {
            Rvalue::Use(op) => operand(op),
            Rvalue::Ref(_, kind, p) => Some((*p, match kind {
                BorrowKind::Shared => "shared",
                BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture } => "unique",
                BorrowKind::Mut { .. } => "mut",
                BorrowKind::Fake(_) => return None,
            })),
            _ => None,
        };
    }
    match &data.terminator().kind {
        TerminatorKind::Call { args, .. } => args.iter().find_map(|a| operand(&a.node)),
        _ => None,
    }
}

/// Normal CFG reachability, excluding cleanup and imaginary edges.
/// Keep every switch target, including those of literal tests.
pub(crate) fn running_blocks<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeSet<rustc_middle::mir::BasicBlock> {
    running_successors(tcx, body).into_keys().collect()
}

/// The blocks that run (`running_blocks`), each with the blocks that run
/// after it: its runtime successors, no cleanup.
pub(crate) fn running_successors<'tcx>(_tcx: TyCtxt<'tcx>, body: &Body<'tcx>)
    -> BTreeMap<rustc_middle::mir::BasicBlock, Vec<rustc_middle::mir::BasicBlock>>
{
    use rustc_middle::mir::START_BLOCK;
    let (mut seen, mut queue) = (BTreeMap::new(), vec![START_BLOCK]);
    while let Some(b) = queue.pop() {
        let data = &body.basic_blocks[b];
        if data.is_cleanup || seen.contains_key(&b) { continue; }
        let next = super::graph::View::RuntimeNormal.successors(body,b);
        queue.extend(next.iter().copied());
        seen.insert(b, next);
    }
    seen
}

/// A MIR place's identity label: `*b`, `pair.0`, `list[_]`, `(*v)[_]`, the
/// key the model compares places by (S2 keys them by MIR local). Not
/// student words: `place_wording` spells places for tooltips.
/// Resolves single-assignment temporary derefs (`**_4` -> `*gx`, `*_9` -> `*d2`)
/// and returns `None` when the root local is still an unnamed compiler temporary,
/// so MIR names (`_N`) never reach student tooltips.
pub(crate) fn resolved_place_label<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<(String, bool)> {
    let place = super::resolve_temp_deref(tcx, body, place);
    let mut out = facts.bindings.locals.get(&place.local)?.clone();
    let mut ty = rustc_middle::mir::PlaceTy::from_ty(body.local_decls[place.local].ty);
    for elem in place.projection.iter() {
        let base = ty;
        ty = base.projection_ty(tcx, elem);
        match elem {
            ProjectionElem::Deref => out = format!("*{out}"),
            ProjectionElem::Field(field, _) => {
                if out.starts_with('*') { out = format!("({out})"); }
                // (A struct's field by name, a tuple's by index.)
                let named = match base.ty.kind() {
                    rustc_middle::ty::Adt(adt, _) => {
                        let variant = base.variant_index.unwrap_or(rustc_abi::FIRST_VARIANT);
                        adt.variants().get(variant).and_then(|v| v.fields.get(field)).map(|f| f.name.to_string())
                    }
                    _ => None,
                };
                out = format!("{out}.{}", named.unwrap_or_else(|| field.index().to_string()));
            }
            ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } | ProjectionElem::Subslice { .. } => {
                if out.starts_with('*') { out = format!("({out})"); }
                out = format!("{out}[_]");
            }
            ProjectionElem::Downcast(Some(variant), _) => out = format!("({out} as {variant})"),
            _ => {}
        }
    }
    Some((out, !place.projection.is_empty()))
}

/// Name enum payloads from the typed projection, including nested and
/// multi-field variants. No parsing of a printed MIR place is involved.
fn payload_phrase<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<place_wording::PlacePhrase> {
    let place = super::resolve_temp_deref(tcx, body, place);
    if !place.projection.iter().any(|p| matches!(p, ProjectionElem::Downcast(..))) { return None; }
    let root = Root::code(facts.bindings.locals.get(&place.local)?.clone());
    place_wording::spell_phrase(tcx, root, body.local_decls[place.local].ty, place.projection, Style::Words)
}

fn payload_label<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<String> { payload_phrase(tcx, body, facts, place).map(|p| p.to_plain()) }

/// An arrow record's place as the student writes it (`ArrowRecord::place_words`).
fn record_place_phrase<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<place_wording::PlacePhrase> {
    let place = super::resolve_temp_deref(tcx, body, place);
    if place.projection.iter().any(|p| matches!(p, ProjectionElem::Downcast(..))) { return None; }
    let root = Root::code(facts.bindings.locals.get(&place.local)?.clone());
    place_wording::spell_phrase(tcx, root, body.local_decls[place.local].ty, place.projection, Style::Words)
}

fn record_place_words<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<String> { record_place_phrase(tcx, body, facts, place).map(|p| p.to_plain()) }

/// A field accessed after a trait dereference is spelled on its receiver,
/// using the returned pointee's type for the remaining MIR projections.
/// This supplies words only: a guard's pointee is not a field of its own
/// MIR local, and must not be invented as such for ownership identity.
fn deref_projection_phrase<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts,
    flow: &ModelFlow<'_, 'tcx>, place: Place<'tcx>, at: rustc_middle::mir::Location) -> Option<place_wording::PlacePhrase> {
    let traced = flow.flow.place_of(place, at, flow.stop());
    let super::flow::Origin::CallResult { call, projection } = &traced.definite()?.origin else { return None };
    let [ProjectionElem::Deref, ProjectionElem::Field(..), ..] = projection.as_slice() else { return None };
    let TerminatorKind::Call { func, args, destination, .. } = &body[call.block].terminator().kind else { return None };
    if call_protocol(tcx, func) != Some("deref") { return None; }
    // Do not use the containing-place fallback for indexing here: the
    // container is not the guard whose field the final method receives.
    let receiver = flow.flow.place_of(tcx.mk_place_deref(args.first()?.node.place()?), *call, flow.stop());
    let super::flow::Origin::Place(mut receiver) = receiver.definite()?.origin else { return None };
    // A field access auto-dereferences references/Boxes to the guard too.
    // Keep raw-pointer dereferences explicit and parenthesized.
    while receiver.projection.last() == Some(&ProjectionElem::Deref) {
        let prefix = Place::from(receiver.local).project_deeper(&receiver.projection[..receiver.projection.len() - 1], tcx);
        let ty = prefix.ty(body, tcx).ty;
        if !ty.is_ref() && !ty.is_box() { break; }
        receiver = prefix;
    }
    let label = record_place_phrase(tcx, body, facts, receiver)?;
    let root = if receiver.projection.iter().any(|p| matches!(p,
        ProjectionElem::Index(_) | ProjectionElem::ConstantIndex { .. } | ProjectionElem::Subslice { .. })) {
        Root::phrase(label)
    } else if receiver.projection.last() == Some(&ProjectionElem::Deref) {
        Root::phrase(place_wording::PlacePhrase::code("(").with(label).with_code(")"))
    } else { Root::phrase(label) };
    let pointee = destination.ty(body, tcx).ty.builtin_deref(true)?;
    place_wording::spell_phrase(tcx, root, pointee, &projection[1..], Style::Words)
}

fn numeric_cast(kind: &rustc_middle::mir::CastKind) -> bool {
    use rustc_middle::mir::CastKind;
    matches!(kind, CastKind::IntToInt | CastKind::IntToFloat | CastKind::FloatToInt | CastKind::FloatToFloat)
}

/// A literal is a real destination even when MIR stages it in an unnamed
/// local. Keep the aggregate's type and the caller destination when known.
///
/// txfix19: the walk also follows a numeric conversion the student wrote,
/// `Ok(bound as i32)`: `converted` is set, since what goes into the
/// aggregate is the converted copy.
fn aggregate_destination_phrase<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    at: rustc_middle::mir::Location, converted: &mut Vec<String>) -> Option<place_wording::PlacePhrase> {
    if is_macro_expansion(body.source_info(at).span) { return None; }
    let StatementKind::Assign(mut assign) = body[at.block].statements.get(at.statement_index)?.kind.clone() else { return None };
    let mut store = at;
    let mut seen = BTreeSet::new();
    // MIR evaluates aggregate operands into temporaries before assembling
    // them. Follow a temporary to the one statement that reads the value
    // this store put there (the value-flow service's reaching definition),
    // stopping at any named binding or ambiguous use.
    while !matches!(assign.1, Rvalue::Aggregate(..)) {
        let local = assign.0.as_local()?;
        if facts.bindings.locals.contains_key(&local) || !seen.insert(local) { return None; }
        let reads_this_store = |there: rustc_middle::mir::Location| flow.flow.value(Place::from(local), there, flow.stop())
            .definite().is_some_and(|traced| traced.via.first() == Some(&store));
        let mut consumers = body.basic_blocks.iter_enumerated().filter(|(block, data)| !data.is_cleanup && flow.flow.runs(*block))
            .flat_map(|(block, data)| data.statements.iter().enumerate().map(move |(i, stmt)| (rustc_middle::mir::Location { block, statement_index: i }, stmt)))
            .filter_map(|(there, stmt)| match &stmt.kind {
                StatementKind::Assign(a) if match &a.1 {
                    Rvalue::Use(op) => op.place() == Some(Place::from(local)),
                    // (Only a numeric cast: always an `as` the student wrote.)
                    Rvalue::Cast(kind, op, _) if numeric_cast(kind) => op.place() == Some(Place::from(local)),
                    Rvalue::Aggregate(_, ops) => ops.iter().any(|op| op.place() == Some(Place::from(local))),
                    _ => false,
                } && reads_this_store(there) => Some((there, a)),
                _ => None,
            });
        let Some((next_at, next)) = consumers.next() else {
            // (lfN, R8: an operand staged for a macro's aggregate that is
            // never built, `vec![r, panic!("stop")]`: the next operand
            // diverges before anything reads the temporary. It went into
            // the macro the student wrote around both, named as written.)
            if store != at { return None; }
            // (The diverging call, along the normal successors.)
            let (mut block, mut visited) = (at.block, BTreeSet::new());
            let fn_span = loop {
                match &body[block].terminator().kind {
                    TerminatorKind::Call { target: None, fn_span, .. } => break *fn_span,
                    TerminatorKind::Call { target: Some(next), .. } | TerminatorKind::Goto { target: next } if visited.insert(*next) => block = *next,
                    _ => return None,
                }
            };
            let operand = body.source_info(at).span;
            let (mut span, mut written) = (fn_span, None);
            while span.from_expansion() {
                let data = span.ctxt().outer_expn_data();
                if let rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, name) = data.kind { written = Some((format!("{name}!"), data.call_site)); }
                span = data.call_site;
            }
            // (The operand's own expression, by its span, and the macro
            // expansion it is written in: its nearest enclosing expression
            // that the expansion made, `vec!`'s array. The diverging call is
            // written inside the same macro call.)
            let (_, diverging) = written?;
            let owner = body.source.def_id().expect_local();
            let hir = tcx.hir_maybe_body_owned_by(owner)?;
            struct Find<'tcx> { span: rustc_span::Span, found: Option<rustc_hir::HirId>, _p: std::marker::PhantomData<&'tcx ()> }
            impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Find<'tcx> {
                fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
                    if self.found.is_none() && e.span == self.span { self.found = Some(e.hir_id); }
                    rustc_hir::intravisit::walk_expr(self, e);
                }
            }
            let mut find = Find { span: operand, found: None, _p: std::marker::PhantomData };
            rustc_hir::intravisit::Visitor::visit_expr(&mut find, hir.value);
            let expansion = tcx.hir_parent_iter(find.found?).find_map(|(_, node)| match node {
                rustc_hir::Node::Expr(e) if e.span.from_expansion() => Some(e.span),
                _ => None,
            })?;
            let mut call = expansion;
            while call.from_expansion() { call = call.ctxt().outer_expn_data().call_site; }
            return transfer_census::written_macro(expansion).filter(|_| call.contains(diverging) && call.contains(operand)).map(place_wording::PlacePhrase::code);
        };
        if consumers.next().is_some() { return None; }
        if let Rvalue::Cast(_, _, ty) = next.1 { converted.push(ty.to_string()); }
        assign = next.clone();
        store = next_at;
    }
    // (tr2: an aggregate a macro's expansion builds, `dbg!(c)`'s, is the
    // macro's, not one the student wrote.)
    if is_macro_expansion(body.source_info(store).span) { return transfer_census::written_macro(body.source_info(store).span).map(place_wording::PlacePhrase::code); }
    let Rvalue::Aggregate(kind, _) = &assign.1 else { unreachable!() };
    // Fn* dispatch packages written arguments in a compiler-created tuple.
    // D13 folds that protocol; it is not a tuple literal the student wrote.
    if matches!(**kind, rustc_middle::mir::AggregateKind::Tuple)
        && body.basic_blocks.iter_enumerated().any(|(bb, data)| match &data.terminator().kind {
            TerminatorKind::Call { args, .. } => args.iter().any(|a| a.node.place() == Some(assign.0))
                && occurrence_protocol(tcx, body, body.terminator_loc(bb)) == Some("closure-call"),
            _ => false,
        }) { return None; }
    // (Named as the constructor is written, as the binding's init says it.)
    let mut what = transfers::built_at(tcx, body, &transfers::written_constructors(tcx, body), store)?.noun_phrase();
    if assign.0.local == rustc_middle::mir::RETURN_PLACE {
        what.push_plain(" returned to the caller");
    }
    Some(what)
}

/// Metadata of one MIR call occurrence within a body, keyed by MIR `Location`.
#[derive(Clone, Debug)]
pub(crate) struct CallInfo {
    pub callee: Option<rustc_hir::def_id::DefId>,
    pub name: String,
    pub kind: super::semantics::CallKind,
    pub protocol: Option<&'static str>,
    pub operator: bool,
    pub is_macro: bool,
    pub macro_def: Option<rustc_hir::def_id::DefId>,
    pub empty_closure_args: bool,
    pub callable_place: Option<PlaceId>,
}

/// Identity of an arrow endpoint within its compiler body. Labels are kept
/// in the model's wording tables, never in equality, ordering, or lookup keys.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Endpoint {
    Place(PlaceId),
    Temporary(PlaceId),
    Call(super::call_relationships::CallId),
    CallSite(Location),
    ClosureCall(Location),
    Holders(Vec<PlaceId>),
    Scrutinee(super::schema::ScrutineeKind),
    Operand(Location),
    Caller,
    Static(rustc_hir::def_id::DefId),
}

impl Endpoint {
    pub(crate) fn place(&self) -> Option<&PlaceId> {
        match self { Self::Place(p) | Self::Temporary(p) => Some(p), _ => None }
    }

    pub(crate) fn call_at(&self) -> Option<Location> {
        match self {
            Self::Call(c) => Some(c.at),
            Self::CallSite(at) | Self::ClosureCall(at) => Some(*at),
            _ => None,
        }
    }

    pub(crate) fn is_call(&self) -> bool {
        matches!(self, Self::Call(_) | Self::CallSite(_) | Self::ClosureCall(_))
    }

    pub(crate) fn is_closure_call(&self) -> bool {
        matches!(self, Self::ClosureCall(_))
    }

    pub(crate) fn is_caller(&self) -> bool {
        matches!(self, Self::Caller)
    }

    /// True when this endpoint writes or reads through a written `*` dereference
    /// (`*r`, `**pp`, `*slot.0`), as opposed to an auto-dereferenced field.
    pub(crate) fn is_deref(&self) -> bool {
        matches!(self, Self::Place(p) if p.projection.last() == Some(&EndProjection::Deref))
    }

    /// The underlying place beneath trailing/leading `*` dereferences (`*r` -> `r`,
    /// `**pp` -> `pp`, `*slot.0` -> `slot.0`), when `self` is a dereferenced `Place`.
    pub(crate) fn deref_base(&self) -> Option<PlaceId> {
        let Self::Place(p) = self else { return None };
        if p.projection.last() == Some(&EndProjection::Deref) {
            let mut end = p.projection.len();
            while end > 0 && p.projection[end - 1] == EndProjection::Deref { end -= 1; }
            return Some(PlaceId { local: p.local, projection: p.projection[..end].to_vec() });
        }
        None
    }

    fn tag(&self) -> u8 {
        match self {
            Self::Place(_) => 0,
            Self::Temporary(_) => 1,
            Self::Call(_) => 2,
            Self::CallSite(_) => 3,
            Self::ClosureCall(_) => 4,
            Self::Holders(_) => 5,
            Self::Scrutinee(_) => 6,
            Self::Operand(_) => 7,
            Self::Caller => 8,
            Self::Static(_) => 9,
        }
    }
}

impl PartialOrd for Endpoint {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}
impl Ord for Endpoint {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.tag().cmp(&other.tag()).then_with(|| match (self, other) {
            (Self::Place(a), Self::Place(b)) | (Self::Temporary(a), Self::Temporary(b)) => a.cmp(b),
            (Self::Call(a), Self::Call(b)) => a.cmp(b),
            (Self::CallSite(a), Self::CallSite(b))
            | (Self::ClosureCall(a), Self::ClosureCall(b))
            | (Self::Operand(a), Self::Operand(b)) => a.cmp(b),
            (Self::Holders(a), Self::Holders(b)) => a.cmp(b),
            (Self::Scrutinee(a), Self::Scrutinee(b)) => a.cmp(b),
            (Self::Static(a), Self::Static(b)) => (a.krate.as_u32(), a.index.as_u32()).cmp(&(b.krate.as_u32(), b.index.as_u32())),
            _ => std::cmp::Ordering::Equal,
        })
    }
}
impl Serialize for Endpoint {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Place(p) => s.serialize_newtype_variant("Endpoint", 0, "place", p),
            Self::Temporary(p) => s.serialize_newtype_variant("Endpoint", 1, "temporary", p),
            Self::Call(c) => s.serialize_newtype_variant("Endpoint", 2, "call", &(c.callee.krate.as_u32(), c.callee.index.as_u32(), c.at.block.index(), c.at.statement_index)),
            Self::CallSite(at) => s.serialize_newtype_variant("Endpoint", 3, "call_site", &(at.block.index(), at.statement_index)),
            Self::ClosureCall(at) => s.serialize_newtype_variant("Endpoint", 4, "closure_call", &(at.block.index(), at.statement_index)),
            Self::Holders(ps) => s.serialize_newtype_variant("Endpoint", 5, "holders", ps),
            Self::Scrutinee(k) => s.serialize_newtype_variant("Endpoint", 6, "scrutinee", k),
            Self::Operand(at) => s.serialize_newtype_variant("Endpoint", 7, "operand", &(at.block.index(), at.statement_index)),
            Self::Caller => s.serialize_unit_variant("Endpoint", 8, "caller"),
            Self::Static(d) => s.serialize_newtype_variant("Endpoint", 9, "static", &(d.krate.as_u32(), d.index.as_u32())),
        }
    }
}

/// An arrow between two places, from one fact effect.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Arrow {
    Move { from: Endpoint, to: Endpoint, row: usize },
    Copy { from: Endpoint, to: Endpoint, row: usize },
    Borrow { lender: Endpoint, holder: Endpoint, kind: &'static str, row: usize },
    /// A loan's end: the holder that stops carrying it and, for a
    /// `BorrowEnd`, the place it restricted.
    Release { holder: Option<Endpoint>, lender: Option<Lender>, loan: usize, row: usize },
    /// A value handed to the caller (`_0`).
    Return { from: Endpoint, row: usize },
}

/// geo6 (d), D50: one drawn arrow per distinct effect behind an `Arrow`
/// (D25). Arrows with the same kind, ends and row are one `Arrow`; its
/// instances are drawn on parallel shafts.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ArrowInstance {
    /// Index into `BodyModel::arrows`.
    pub arrow: usize,
    /// Its records (`BodyModel::arrow_records`), in their order there.
    pub records: Vec<usize>,
    /// The effect it draws: its first record's that has one.
    pub effect: Option<EffectIx>,
    /// D59 (lanerev §3.2): where it runs in the body, its first record's
    /// MIR location in execution order (reverse postorder of its block,
    /// then the statement): a borrow's location, a release's end edge.
    /// The order its bundle draws it in (`render_given_arrows`).
    #[serde(skip)]
    pub exec: Option<(usize, usize)>,
    /// Its track among its arrow's instances, in execution order.
    pub slot: u8,
    pub of: u8,
    /// It folds alternatives on exclusive paths, transfers that are not
    /// one (`one_transfer`), into one arrow (D10).
    pub folded: bool,
}

/// geo6 (d): whether two arrow records are one transfer: one carries the
/// value the other reads (its store is among the other's `source_stores`,
/// a reborrow's `&(*_2)` of `_2 = &x.0`), or stages the other's call
/// operand (`operand_of`: `_5 = move s` for `take(move _5)`), or they are
/// the same effect.
pub(crate) fn one_transfer(x: &ArrowRecord, y: &ArrowRecord) -> bool {
    let carries = |x: &ArrowRecord, y: &ArrowRecord| x.at.as_ref().is_some_and(|a| y.source_stores.contains(a))
        || x.effect.as_ref().is_some_and(|e| matches!(e.slot, EffectSlot::Operand(k) if y.operand_of.contains(&(e.occurrence, k))));
    x.at.is_some() && x.at == y.at && (x.effect == y.effect || x.effect.is_none() || y.effect.is_none())
        || carries(x, y) || carries(y, x)
}

/// The transfers of a body's arrow records: each record's component of
/// `one_transfer`, by the index of its first record.
pub(crate) fn transfer_components(records: &[ArrowRecord]) -> Vec<usize> {
    let mut of: Vec<usize> = (0..records.len()).collect();
    fn root(of: &mut [usize], i: usize) -> usize {
        let mut r = i;
        while of[r] != r { r = of[r]; }
        of[i] = r;
        r
    }
    for i in 0..records.len() {
        for j in 0..i {
            if one_transfer(&records[i], &records[j]) {
                let (a, b) = (root(&mut of, i), root(&mut of, j));
                of[a.max(b)] = a.min(b);
            }
        }
    }
    (0..records.len()).map(|i| root(&mut of, i)).collect()
}

/// geo6 (d): the instances of each arrow. Two records of an arrow are one
/// instance when they are one transfer (`one_transfer`), or they are alternatives on paths no one pass runs both of
/// (`Ok(s) | Err(s)`'s moves into `s`, `&t` in two arms), into the same
/// part of the destination and not calls' results: one arrow states the
/// transfer for whichever path runs (D10). (MIR decides: an or-pattern's
/// guard that can run once per alternative, `0 | 0..=1 if { drop(s); ..
/// }`, runs both of its copies in one pass.) Every other pair is two transfers:
/// `Self { width: size, height: size }` copies size twice, and two calls'
/// results on exclusive paths (`if c { s2.len() } else { m2.len() }` into
/// one `n`) are two values, each instance naming its own call (D25). A
/// release is one per holder, lender, row and loan kind (arrj1,
/// `records_of`), and per distinct borrow behind it (D50).
fn arrow_instances(
    body: &Body<'_>, arrows: &[Arrow], records: &[ArrowRecord], ends: &[EndOccurrence],
    effect_ids: &[(EffectId, EdgeKind)], rpo: &[usize],
) -> Vec<ArrowInstance> {
    let at = |r: &ArrowRecord| r.at;
    let order = |r: &ArrowRecord| at(r).map(|l| (rpo.get(l.block.index()).copied().unwrap_or(usize::MAX), l.statement_index));
    let one = |x: &ArrowRecord, y: &ArrowRecord| {
        let (Some(a), Some(b)) = (at(x), at(y)) else { return true };
        // (Alternative transfers between the same two places, on exclusive paths.)
        let alternatives = a != b && x.from_call.is_none() && y.from_call.is_none() && x.destination_part == y.destination_part
            && !reaches_in_pass(body, a, b) && !reaches_in_pass(body, b, a);
        one_transfer(x, y) || alternatives
    };
    // (D50: two releases with the same ends are two instances where their
    // loans were made by parallel instances of one borrow arrow: `h.r =
    // &t; h.r = &t;`, into the release's holder. Loans with no borrow
    // record, borrows drawn as other arrows (into another holder, a
    // closure's capture), or borrows that are one instance (one transfer, or
    // alternatives folded, D10), stay one.
    // Borrows sort before releases, so their instances are made first.)
    let borrow_of = |loan: usize| records.iter().position(|r| matches!(r.arrow, Arrow::Borrow { .. }) && r.loan == Some(loan));
    let same_loan = |out: &[ArrowInstance], x: &ArrowRecord, y: &ArrowRecord| match (&x.arrow, &y.arrow) {
        (Arrow::Release { loan: a, holder, .. }, Arrow::Release { loan: b, .. }) => a == b || match (borrow_of(*a), borrow_of(*b)) {
            (Some(i), Some(j)) => records[i].arrow != records[j].arrow
                || !matches!(&records[i].arrow, Arrow::Borrow { .. } if holder.as_ref().and_then(Endpoint::place).is_some_and(|p| records[i].to_places.contains(p)))
                || out.iter().any(|inst| inst.records.contains(&i) && inst.records.contains(&j)),
            _ => true,
        },
        _ => true,
    };
    let mut out: Vec<ArrowInstance> = Vec::new();
    // (Each record's release kind, once: not per arrow.)
    let record_kinds: Vec<_> = records.iter().map(|r| release_kind(records, ends, &r.arrow)).collect();
    for (index, arrow) in arrows.iter().enumerate() {
        let kind = release_kind(records, ends, arrow);
        let mine: Vec<usize> = (0..records.len()).filter(|&i| match (&records[i].arrow, arrow) {
            (Arrow::Release { holder: h1, lender: l1, row: r1, .. }, Arrow::Release { holder: h2, lender: l2, row: r2, .. }) =>
                h1 == h2 && l1 == l2 && r1 == r2 && record_kinds[i] == kind,
            (a, b) => a == b,
        }).collect();
        // (Components of the `one` relation; the instances in execution order.)
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for &i in &mine {
            let joined: Vec<usize> = (0..groups.len()).filter(|&g| if matches!(arrow, Arrow::Release { .. }) {
                groups[g].iter().any(|&j| same_loan(&out, &records[i], &records[j]))
            } else { groups[g].iter().any(|&j| one(&records[i], &records[j])) }).collect();
            let mut group = vec![i];
            for &g in joined.iter().rev() { group.extend(groups.remove(g)); }
            group.sort_unstable();
            groups.push(group);
        }
        groups.sort_by_key(|g| g.iter().map(|&i| order(&records[i])).min());
        if groups.is_empty() { groups.push(Vec::new()); }
        let of = groups.len().min(u8::MAX as usize) as u8;
        for (slot, group) in groups.into_iter().enumerate() {
            let effect = group.iter().find_map(|&i| records[i].effect.as_ref())
                .and_then(|e| effect_ids.iter().position(|(id, _)| id == e)).map(|i| EffectIx(i as u32));
            // (Some record no other's transfer reaches: an alternative.)
            let folded = !matches!(arrow, Arrow::Release { .. }) && group.len() > 1
                && transfer_components(&group.iter().map(|&i| records[i].clone()).collect::<Vec<_>>()).iter().any(|&c| c != 0);
            let exec = group.iter().filter_map(|&i| order(&records[i])).min();
            out.push(ArrowInstance { arrow: index, records: group, effect, exec, slot: slot.min(u8::MAX as usize) as u8, of, folded });
        }
    }
    out
}

/// R9 (lfU): `BodyModel::record_apart`. Two records of one row run on
/// exclusive paths where neither MIR location reaches the other in the
/// control-flow graph: no execution runs both (the two arms of a one-line
/// conditional). Records in one block, or in a loop that runs both,
/// reach each other; a record with no location is apart from none.
fn records_apart(body: &Body<'_>, records: &[ArrowRecord]) -> Vec<BTreeSet<usize>> {
    let row = |r: &ArrowRecord| match &r.arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. } | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row,
    };
    let at = |r: &ArrowRecord| r.at;
    let mut by_row: BTreeMap<usize, Vec<(usize, rustc_middle::mir::Location)>> = BTreeMap::new();
    for (i, r) in records.iter().enumerate() {
        if let Some(l) = at(r) { by_row.entry(row(r)).or_default().push((i, l)); }
    }
    // (The blocks each block reaches, computed for the blocks asked about.)
    let mut reach: BTreeMap<rustc_middle::mir::BasicBlock, BTreeSet<rustc_middle::mir::BasicBlock>> = BTreeMap::new();
    let mut reaches = |from: rustc_middle::mir::BasicBlock, to: rustc_middle::mir::BasicBlock| -> bool {
        reach.entry(from).or_insert_with(|| {
            let mut seen = BTreeSet::new();
            let mut stack: Vec<rustc_middle::mir::BasicBlock> = crate::facts::graph::borrow_edges(body.basic_blocks[from].terminator()).collect();
            while let Some(b) = stack.pop() {
                if seen.insert(b) { stack.extend(crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator())); }
            }
            seen
        }).contains(&to)
    };
    let mut out = vec![BTreeSet::new(); records.len()];
    for recs in by_row.values().filter(|v| v.len() > 1) {
        for (k, &(i, a)) in recs.iter().enumerate() {
            for &(j, b) in &recs[k + 1..] {
                if a.block != b.block && !reaches(a.block, b.block) && !reaches(b.block, a.block) {
                    out[i].insert(j);
                    out[j].insert(i);
                }
            }
        }
    }
    out
}

/// The kind of the loan a release arrow ends, from its end occurrence.
fn release_kind(records: &[ArrowRecord], ends: &[EndOccurrence], arrow: &Arrow) -> Option<super::semantics::LoanKind> {
    if !matches!(arrow, Arrow::Release { .. }) { return None; }
    records.iter().find(|r| r.arrow == *arrow).and_then(|r| r.ends.first()).map(|&i| ends[i].kind)
}

/// The arrow rule: which arrow a fact effect draws, with its transfer
/// endpoints (`transfer`) and release holder/lender (`holder` / `lender`)
/// resolved by compiler identity.
pub(crate) fn arrow(
    fact: &Fact, row: usize,
    transfer: impl Fn() -> Option<(Endpoint, Endpoint)>,
    holder: impl Fn() -> Option<Endpoint>,
    lender: impl Fn(usize) -> Option<Lender>,
) -> Option<Arrow> {
    Some(match fact {
        Fact::Move { .. } => {
            let (from, to) = transfer()?;
            if to.is_caller() { Arrow::Return { from, row } } else { Arrow::Move { from, to, row } }
        }
        Fact::Copy { .. } => {
            let (from, to) = transfer()?;
            if to.is_caller() { Arrow::Return { from, row } } else { Arrow::Copy { from, to, row } }
        }
        Fact::Borrow { kind, .. } => {
            let (lender, holder) = transfer()?;
            if holder.is_caller() { Arrow::Return { from: lender, row } } else { Arrow::Borrow { lender, holder, kind: kind.as_str(), row } }
        }
        Fact::BorrowEnd { loan, .. } => Arrow::Release { holder: holder(), lender: lender(*loan), loan: *loan, row },
        Fact::HoldEnd { loan, .. } => Arrow::Release { holder: holder(), lender: None, loan: *loan, row },
        _ => return None,
    })
}

fn set_arrow_row(arrow: &mut Arrow, to: usize) {
    match arrow {
        Arrow::Move { row, .. } | Arrow::Copy { row, .. } | Arrow::Borrow { row, .. }
        | Arrow::Release { row, .. } | Arrow::Return { row, .. } => *row = to,
    }
}

/// What a released loan restricted, as the drawing identifies it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Lender {
    /// The borrowed endpoint (column place, temporary, caller, or static).
    Column(Endpoint),
    /// What the reference column points to (`*r`).
    Deref(Endpoint),
}

impl Lender {
    pub(crate) fn is_caller(&self) -> bool {
        matches!(self, Self::Column(Endpoint::Caller))
    }

    pub(crate) fn temporary_local(&self) -> Option<Local> {
        match self {
            Self::Column(Endpoint::Temporary(p)) => Some(p.local),
            _ => None,
        }
    }

    pub(crate) fn place_endpoint(&self) -> Option<&Endpoint> {
        match self {
            Self::Column(e @ Endpoint::Place(_)) | Self::Deref(e @ Endpoint::Place(_)) => Some(e),
            _ => None,
        }
    }
}

/// The holder side of a release (moved from `end_placement::owner`): the
/// end place's own column, if the drawing has one. A projected end place
/// (`h.r`) is a column only when the facts register that exact place.
pub(crate) fn release_holder(facts: &BodyFacts, place: &EndPlace) -> Option<Local> {
    let holder = Local::from_usize(place.local);
    if !place.projection.is_empty() {
        return facts.columns.iter().any(|column| column.place == place.id()).then_some(holder);
    }
    facts.bindings.locals.get(&holder)?;
    Some(holder)
}

/// A call that stores a reference into its mutable receiver
/// (`v.push(x.as_str())`) hands the loan to the receiver. When the loan
/// ends on that call's normal return, the receiver is the holder that stops
/// carrying it (moved from `end_placement::owner`).
pub(crate) fn stored_receiver<'f>(body: &Body<'_>, facts: &'f BodyFacts, loan: usize, occurrence: Occurrence)
    -> Option<&'f EndPlace>
{
    let at = occurrence.at;
    if at != body.terminator_loc(at.block) { return None; }
    let TerminatorKind::Call { target: Some(to), .. } = body[at.block].terminator().kind else { return None };
    if occurrence.successor != Some(to.start_location()) { return None; }
    let receiver = facts.call_relationships.call(at)?.holders.as_ref()?.receiver.as_ref()?;
    receiver.loans.iter().any(|operand| operand.loan == loan && operand.signature_tied
        && receiver.stored_arguments.contains(&operand.argument)).then_some(&receiver.place)
}

/// The MIR place a loan borrows, when its lender is a local (moved from
/// `end_placement::owner`).
pub(crate) fn borrowed_place<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, loan: &LoanInfo,
) -> Option<Place<'tcx>> {
    let local = loan.lender_local?;
    if let Some((_, borrow)) = bwf.borrow_set.location_map().get_index(loan.loan) {
        let place = borrow.borrowed_place();
        if place.local == local { return Some(place); }
    }
    let at = loan.issue?;
    let StatementKind::Assign(assign) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
    let Rvalue::Ref(_, _, place) = assign.1 else { return None };
    let place = super::resolve_temp_deref(tcx, body, place);
    (place.local == local).then_some(place)
}

/// Repeated MIR lowerings of one compiler binding use distinct locals.
/// Registration keeps the local selected by the binding's HirId. Retain that
/// bridge for endpoint lookup, without making the display label an identity.
fn endpoint_columns(
    tcx: TyCtxt<'_>,
    body: &Body<'_>,
    facts: &BodyFacts,
    binding_cache: &crate::expr_visitor_utils::BindingNameCache,
) -> BTreeMap<PlaceId, PlaceId> {
    let bindings = binding_cache.body_binding_names(&tcx, body.source.def_id().expect_local());
    facts.columns.iter().filter_map(|column| {
        let (declaration, _) = bindings.local(tcx, body, column.place.local)?;
        let local = *facts.bindings.declarations.get(&declaration)?;
        if local == column.place.local { return None; }
        let registered = PlaceId { local, projection: column.place.projection.clone() };
        facts.columns.iter().any(|c| c.place == registered).then(|| (column.place.clone(), registered))
    }).collect()
}

/// The lender side of a release (the model's form of
/// `ExprVisitor::release_lender`, retaining the compiler place):
/// the deepest projected column containing the borrowed place, else the
/// lender's own column, or `*r` for a reborrow through the reference `r`.
pub(crate) fn release_lender<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, loan: &LoanInfo,
    released_at: rustc_middle::mir::Location,
) -> Option<Lender> {
    if loan.source == LoanSource::Caller { return Some(Lender::Column(Endpoint::Caller)); }
    let local = loan.lender_local?;
    let borrowed = borrowed_place(tcx, body, bwf, loan);
    // (arrj1) A loan of what a reference points to, released after that
    // reference was given another one: the reference no longer names the
    // borrowed data, so "the data behind r" would name the wrong thing.
    // The release is stated without a lender.
    let deref_at = borrowed.and_then(|p| p.projection.iter().position(|e| e == ProjectionElem::Deref));
    if deref_at.is_some() {
        let prefix_local = local;
        let repointed = loan.issue.is_some_and(|issue| assigned_between(body, prefix_local, issue, released_at));
        if repointed { return None; }
    }
    if let Some(slot) = borrowed.map(|place| PlaceId::new(tcx, place)) {
        let mut projected: Vec<(usize, Lender)> = facts.projected_columns.iter().filter(|(place, _)| place.local == local)
            .filter_map(|(place, _)| {
                // (Or a part of the column's own value, a field or element
                // of it, `a.0[0].0` in the column `a.0`, as `column_of_place`
                // draws the lend. Not data reached through a reference (that
                // is named by the reference, below), nor a variant's payload,
                // which an or-pattern's alternatives each borrow.)
                use super::schema::EndProjection;
                let suffix = slot.projection.strip_prefix(place.projection.as_slice())?;
                (suffix.is_empty() || !slot.projection.contains(&EndProjection::Deref)
                    && suffix.iter().all(|e| !matches!(e, EndProjection::Downcast(_))))
                    .then(|| (place.projection.len(), Lender::Column(Endpoint::Place(place.clone()))))
            }).collect();
        projected.sort_by_key(|(len, _)| std::cmp::Reverse(*len));
        if let Some((_, to)) = projected.first().filter(|(len, _)| projected.get(1).is_none_or(|(next, _)| next != len)) {
            return Some(to.clone());
        }
        // (t5b: data reached through a reference field drawn as a column,
        // `*p.r`: what that reference points to, not part of `p`, which
        // holds only the reference, K61.)
        use super::schema::EndProjection;
        if let Some(k) = slot.projection.iter().position(|e| *e == EndProjection::Deref).filter(|&k| k > 0) {
            let through = facts.projected_columns.iter().find(|(place, _)| place.local == local && place.projection.as_slice() == &slot.projection[..k]);
            if let Some((place, _)) = through { return Some(Lender::Deref(Endpoint::Place(place.clone()))); }
        }
    }
    let Some(_) = facts.bindings.locals.get(&local) else {
        facts.temporary(local)?.extension.as_ref()?.borrow?;
        return Some(Lender::Column(Endpoint::Temporary(PlaceId::local(local))));
    };
    if body.local_decls[local].ty.is_ref() {
        let place = borrowed?;
        if place.projection.first() == Some(&ProjectionElem::Deref) {
            return Some(Lender::Deref(Endpoint::Place(PlaceId::local(local))));
        }
        if !place.projection.is_empty() { return None; }
    }
    Some(Lender::Column(Endpoint::Place(PlaceId::local(local))))
}

/// Whether `local` is assigned (as a whole) somewhere on a path from `from`
/// to `to`.
pub(crate) fn assigned_between(body: &Body<'_>, local: Local, from: rustc_middle::mir::Location, to: rustc_middle::mir::Location) -> bool {
    let reaches = |a: rustc_middle::mir::Location, b: rustc_middle::mir::Location| {
        if a.block == b.block && a.statement_index <= b.statement_index { return true; }
        let (mut seen, mut queue) = (BTreeSet::new(), crate::facts::graph::borrow_edges(body.basic_blocks[a.block].terminator()).collect::<Vec<_>>());
        while let Some(x) = queue.pop() {
            if x == b.block { return true; }
            if body.basic_blocks[x].is_cleanup || !seen.insert(x) { continue; }
            queue.extend(crate::facts::graph::borrow_edges(body.basic_blocks[x].terminator()));
        }
        false
    };
    // (A new reference derived from the old one, `r = &mut *r` or
    // `r = r`, points to the same data: no repoint.)
    let derived = |rvalue: &Rvalue<'_>| {
        let from_local = |op: &rustc_middle::mir::Operand<'_>| match op {
            rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p) => Some(p.local),
            _ => None,
        };
        let refers = |l: Local| l == local || body.basic_blocks.iter().flat_map(|d| d.statements.iter()).any(|st| matches!(&st.kind,
            StatementKind::Assign(a) if a.0.local == l && a.0.projection.is_empty() && match &a.1 {
                Rvalue::Ref(_, _, p) => p.local == local,
                Rvalue::Use(op) => from_local(op) == Some(local),
                _ => false,
            }));
        match rvalue {
            Rvalue::Ref(_, _, p) => p.local == local,
            Rvalue::Use(op) => from_local(op).is_some_and(refers),
            _ => false,
        }
    };
    body.basic_blocks.iter_enumerated().any(|(block, data)| data.statements.iter().enumerate().any(|(i, st)| {
        let at = rustc_middle::mir::Location { block, statement_index: i };
        matches!(&st.kind, StatementKind::Assign(a) if a.0.local == local && a.0.projection.is_empty() && !derived(&a.1))
            && at != from && reaches(from, at) && reaches(at, to)
    }))
}

/// Why a changed sample counts as a fact effect on a place it isn't
/// directly attached to (round B1's attachment rules).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Attachment {
    /// A fact at the same MIR occurrence acts on this place, an ancestor or
    /// a descendant (a field move changes its struct, a struct's drop its
    /// fields).
    Place,
    /// A fact at the same MIR occurrence issues or ends a loan this place's
    /// cell gains or loses (the lender's restriction, a holder's hold).
    Loan,
    /// A two-phase borrow activates: the same loan changes kind.
    Activation,
    /// A MIR statement at this point stores into the place, or a call
    /// returns into it.
    Receipt,
    /// D9: a reference's (or Copy value's) line ends at its last use, as
    /// rustc's liveness says: `reference_live` turns false and nothing else
    /// changes.
    LivenessEnd,
}

/// The MIR locations a sample point touches: one for a point before or
/// after a location, both ends of an edge. A fact occurs at a sample when
/// they share a location (its own instruction, its canonical successor
/// edge, or a call's normal return edge).
/// The branch keys of a body's `for` loop heads: the `match` on the
/// iterator's `next()` that the loop desugars to (`MatchSource::ForLoopDesugar`),
/// with the last line of the loop it is the head of and the index of its
/// arm that runs the body (the one that isn't a `break`).
pub(crate) fn for_loop_heads(tcx: TyCtxt<'_>, decided: &[rustc_hir::HirId]) -> BTreeMap<BranchId, (usize, usize)> {
    use rustc_hir::{ExprKind, MatchSource, Node};
    decided.iter().filter_map(|&branch| {
        let Node::Expr(rustc_hir::Expr { kind: ExprKind::Match(_, arms, MatchSource::ForLoopDesugar), .. }) = tcx.hir_node(branch) else { return None };
        let body_arm = arms.iter().position(|arm| !matches!(arm.body.kind, ExprKind::Break(..)))?;
        let lp = for_loop_of(tcx, branch)?;
        Some((branch_key(branch), (tcx.end_row_of(tcx.hir_span(lp).source_callsite()).0, body_arm)))
    }).collect()
}

/// The `for` loop (its `ExprKind::Loop`, `LoopSource::ForLoop`, the key of
/// its `LoopState`) whose head the desugared `match` on `next()` is.
pub(crate) fn for_loop_of(tcx: TyCtxt<'_>, head: rustc_hir::HirId) -> Option<rustc_hir::HirId> {
    use rustc_hir::{ExprKind, LoopSource, Node};
    tcx.hir_parent_iter(head).find_map(|(id, node)| match node {
        Node::Expr(rustc_hir::Expr { kind: ExprKind::Loop(_, _, LoopSource::ForLoop, _), .. }) => Some(id),
        _ => None,
    })
}

/// A loop of the body, as written (`loop`, `while`, `for`): the rows of
/// its head and its closing brace, whether control can get past it (a
/// `while` or `for`, or a `loop` a `break` leaves), and whether a `return`
/// (written, or a `?`'s) leaves the function from inside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct LoopSpan {
    pub head: usize,
    pub end: usize,
    /// A `loop` (no condition: only a `break` gets past it).
    pub bare: bool,
    /// lfQ: a `loop` whose block has no code at all (`loop {}`): MIR has
    /// no statement in it, so no place is observed on its rows, and
    /// nothing in it can leave it, return or unwind.
    pub empty: bool,
    pub ends: bool,
    pub returns: bool,
    /// The body can reach its end and go round again: a back edge from a
    /// block that runs (`for s in v { return s.len(); }` never does).
    pub goes_round: bool,
    #[serde(skip)]
    pub span: rustc_span::Span,
    /// The body a pass runs: a `loop`'s block, a `while`'s block after its
    /// condition, a `for`'s body after the item is bound (D33: an exit in
    /// the condition or the iterator's `next` ends no pass).
    #[serde(skip)]
    pub body_span: rustc_span::Span,
    /// The loop's head: the first location of the block its back edges
    /// return to, where the state on entry and the state the body goes
    /// round with meet.
    #[serde(skip)]
    pub head_at: Option<rustc_middle::mir::Location>,
    /// txfix6 item 3: a written exit in the body leaves this loop for
    /// somewhere other than its own end: a `break` or `continue` of an
    /// enclosing loop or labelled block (`break 'search`), or a `return`
    /// (written, or a `?`'s). Its path never arrives where the loop's own
    /// exits meet.
    pub exits_elsewhere: bool,
    /// How a pass leaves a `while` or `for` by its own test, for the words
    /// of the join where those exits meet (`None` for a `loop`).
    pub test_exit: Option<&'static str>,
    /// A `break` of this loop written in its body (not a `while`'s or
    /// `for`'s desugared one): its path arrives where the loop's own exits
    /// meet.
    pub own_break: bool,
}

/// lfQ: a loan a match guard issues: its lender, kind, and where it goes
/// (`None`: the lender's own call as its receiver, `f(n)`; else the callee).
#[derive(Clone, Debug)]
pub(crate) struct GuardUse { pub lender: Local, pub mutable: bool, pub to: Option<String> }

/// D82.3: where a test leads when it turns out false after an effect of
/// the test itself that lasts: the next arm after a match guard (`Guard`,
/// with the guard's row), the `else` branch of an `if`, the code after an
/// `if` with no `else`, or the code after a `while` loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CondPath { Guard(usize), Else, NoElse, While }

/// D82.3 (lfQ's guard notes, generalized): a test that can turn out false
/// after it moved, lent or reassigned a place. `uses`: the loans of
/// places it passes to calls (match guards only; a let-chain's are the
/// walk's `ChainFailUse` notes). `moves`: each place it moves, with where
/// to (`Fact::Move`'s `to`). `repoints`: each reference it gives a new
/// referent, with the assigned expression as written. All read from the
/// MIR facts whose source span lies in the test.
#[derive(Clone, Debug)]
pub(crate) struct CondFall {
    pub path: CondPath,
    pub fail_row: usize,
    pub uses: Vec<GuardUse>,
    pub moves: Vec<(String, String)>,
    pub repoints: Vec<(String, Option<String>, BTreeSet<usize>)>,
}

/// D82.3: what a test that turned out false had done to one place, for
/// the place's mark where the false path goes on (`CondFall`).
#[derive(Clone, Debug, Default)]
pub struct CondWhy {
    /// The test's path: `None` reads as a match guard's on its row.
    pub path: Option<CondPathKind>,
    /// The guard's row (`CondPathKind::Guard`).
    pub guard_row: usize,
    /// Per loan of the place the test passed to a call: mutable, and the
    /// callee (`None`: the place's own call, as its receiver).
    pub uses: Vec<(bool, Option<String>)>,
    /// Where the test moved the place (`take`, `w`).
    pub moved_to: Vec<String>,
    /// The test gave the reference a new referent: the expression assigned
    /// as written, if known, and the locals its new loans lend (the
    /// `Fact::Repoint`'s `new`).
    pub repoint: Option<(Option<String>, BTreeSet<usize>)>,
}

/// `CondPath` without its row, for the mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CondPathKind { Guard, Else, NoElse, While }

/// D82.3: every test of the body (not in a closure) that can turn out
/// false and send control elsewhere: a match guard (to the next arm's
/// row), an `if`'s condition (to its `else`'s row, or with no `else` to
/// the row where the `if` ends) and a `while`'s condition (to the row
/// where the loop ends). Each with the test's span.
pub(crate) fn cond_falls(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> Vec<(rustc_span::Span, usize, CondPath)> {
    use rustc_hir::{ExprKind, LoopSource};
    struct V<'tcx> { tcx: TyCtxt<'tcx>, out: Vec<(rustc_span::Span, usize, CondPath)>, whiles: Vec<rustc_hir::HirId> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let ExprKind::Closure(..) = e.kind { return; }
            let line = |pos| self.tcx.row_at(pos).0;
            match e.kind {
                ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => {
                    for pair in arms.windows(2) {
                        let (Some(guard), next) = (pair[0].guard, &pair[1]) else { continue };
                        if guard.span.from_expansion() { continue; }
                        let row = line(next.pat.span.source_callsite().lo());
                        self.out.push((guard.span, row, CondPath::Guard(line(guard.span.lo()))));
                    }
                }
                // (A `while`'s desugared `if cond { body } else { break }`:
                // its false path leaves the loop.)
                ExprKind::Loop(block, _, LoopSource::While, _) if !e.span.source_callsite().from_expansion() => {
                    if let Some(ExprKind::If(cond, ..)) = block.expr.map(|x| &x.kind) {
                        self.whiles.push(block.expr.unwrap().hir_id);
                        self.out.push((cond.span, line(e.span.source_callsite().hi()), CondPath::While));
                    }
                }
                ExprKind::If(cond, _, els) if !self.whiles.contains(&e.hir_id) && !e.span.from_expansion() && !cond.span.from_expansion() => {
                    match els {
                        Some(els) => self.out.push((cond.span, line(els.span.lo()), CondPath::Else)),
                        None => self.out.push((cond.span, line(e.span.hi()), CondPath::NoElse)),
                    }
                }
                _ => {}
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, out: Vec::new(), whiles: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

/// D82.3: the assigned expression of the assignment `at` (a MIR statement
/// inside `cond`) as written: the right side of the HIR assignment whose
/// span holds the statement's.
fn assigned_expr(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId, cond: rustc_span::Span, at: rustc_span::Span) -> Option<String> {
    struct V { cond: rustc_span::Span, at: rustc_span::Span, out: Option<(rustc_span::Span, rustc_span::Span)> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let rustc_hir::ExprKind::Assign(_, rhs, _) = e.kind {
                // (The innermost assignment holding the statement.)
                if self.cond.contains(e.span) && e.span.contains(self.at) && self.out.is_none_or(|(o, _)| o.contains(e.span)) {
                    self.out = Some((e.span, rhs.span));
                }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { cond, at, out: None };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    let (_, rhs) = v.out?;
    tcx.sess.source_map().span_to_snippet(rhs).ok().filter(|s| !s.contains('\n'))
}

pub(crate) fn body_loops(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> Vec<LoopSpan> {
    use rustc_hir::{ExprKind, LoopSource};
    // (`inner`: the loops and labelled blocks written inside the body, whose
    // own `break`s and `continue`s stay in it. A `break` or `continue` of
    // any other target leaves this loop elsewhere, txfix6 item 3.)
    struct Exits { target: rustc_hir::HirId, breaks: bool, returns: bool, elsewhere: bool, written: bool, inner: Vec<rustc_hir::HirId> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Exits {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            match e.kind {
                ExprKind::Closure(..) => return,
                ExprKind::Ret(_) => { self.returns = true; self.elsewhere = true; }
                ExprKind::Break(dest, _) if dest.target_id.ok() == Some(self.target) => { self.breaks = true; self.written |= !e.span.from_expansion(); }
                ExprKind::Break(dest, _) | ExprKind::Continue(dest)
                    if dest.target_id.ok().is_none_or(|t| t != self.target && !self.inner.contains(&t)) => self.elsewhere = true,
                ExprKind::Loop(..) => self.inner.push(e.hir_id),
                ExprKind::Block(block, Some(_)) => { self.inner.push(e.hir_id); self.inner.push(block.hir_id); }
                _ => {}
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    struct V<'tcx> { tcx: TyCtxt<'tcx>, out: Vec<LoopSpan> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let ExprKind::Closure(..) = e.kind { return; }
            if let ExprKind::Loop(block, _, source, _) = e.kind {
                let span = e.span.source_callsite();
                if !span.from_expansion() {
                    let mut exits = Exits { target: e.hir_id, breaks: false, returns: false, elsewhere: false, written: false, inner: Vec::new() };
                    rustc_hir::intravisit::Visitor::visit_block(&mut exits, block);
                    let line = |pos| self.tcx.row_at(pos).0;
                    // (The desugared `if cond { body } else { break }` of a
                    // `while`, the `match next(..) { None => break, Some(x)
                    // => body }` of a `for`: the arm that isn't the break.)
                    let exprs = block.stmts.iter().filter_map(|st| match st.kind {
                        rustc_hir::StmtKind::Expr(e) | rustc_hir::StmtKind::Semi(e) => Some(e), _ => None }).chain(block.expr);
                    let body_span = exprs.into_iter().find_map(|e| match e.kind {
                        ExprKind::If(_, then, _) if source == LoopSource::While => Some(then.span),
                        ExprKind::Match(_, arms, _) if source == LoopSource::ForLoop =>
                            arms.iter().find(|arm| !matches!(arm.body.kind, ExprKind::Break(..))).map(|arm| arm.body.span),
                        _ => None,
                    }).unwrap_or(block.span).source_callsite();
                    let empty = source == LoopSource::Loop && block.stmts.is_empty() && block.expr.is_none();
                    // (A `while let`'s desugared test is a `let`: its pattern
                    // fails to match, rather than a condition being false.)
                    let pattern_test = block.stmts.iter().filter_map(|st| match st.kind {
                        rustc_hir::StmtKind::Expr(e) | rustc_hir::StmtKind::Semi(e) => Some(e), _ => None }).chain(block.expr)
                        .any(|e| matches!(e.kind, ExprKind::If(cond, ..) if matches!(cond.kind, ExprKind::Let(_))));
                    let test_exit = match source {
                        LoopSource::While if pattern_test => Some("when its pattern doesn't match"),
                        LoopSource::While => Some("when its condition is false"),
                        LoopSource::ForLoop => Some("when its iterator runs out of items"),
                        LoopSource::Loop => None,
                    };
                    self.out.push(LoopSpan { head: line(span.lo()), end: line(span.hi()), bare: source == LoopSource::Loop, empty,
                        ends: source != LoopSource::Loop || exits.breaks, returns: exits.returns, goes_round: true, span, body_span, head_at: None,
                        exits_elsewhere: exits.elsewhere, test_exit, own_break: exits.written });
                }
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, out: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

/// A join is never drawn above the rows its arms run: `(x, n) = match k {
/// 0 => (s, 1), … };` stores the arms' result on the `match`'s first row,
/// after the arms ran. It then sits on the branch expression's last row.
fn join_below_arms(branch: rustc_hir::HirId, join: usize, arm_ends: &[(SourceArm, usize)], end_rows: &[(rustc_hir::HirId, usize)]) -> usize {
    let Some(last) = arm_ends.iter().filter(|(a, _)| a.branch == branch).map(|(_, e)| *e).max() else { return join };
    if join >= last { return join; }
    end_rows.iter().find(|(b, _)| *b == branch).map_or(last, |(_, end)| (*end).max(last))
}

/// How control leaves a scope (a written exit, `hir_exits`; geo6: a call
/// that never returns, `exits::ExitPoint`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum ExitKind { Break, Continue, Return, Try, Diverge }

/// A written exit: its HIR id and row, the loop or block a `break` or
/// `continue` leaves, and the innermost decided arm it is written in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct HirExit {
    pub hir: rustc_hir::HirId,
    pub site: rustc_span::Span,
    pub kind: ExitKind,
    pub row: usize,
    /// Where it is written (line, 1-based column of its start), as the
    /// fact layer's exit sites are located (`single::exit_positions`).
    pub at: (usize, usize),
    pub target: Option<rustc_hir::HirId>,
    pub arm: Option<SourceArm>,
}

pub(crate) fn hir_exits(tcx: TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId, decided: &[rustc_hir::HirId]) -> Vec<HirExit> {
    struct V<'a, 'tcx> { tcx: TyCtxt<'tcx>, decided: &'a [rustc_hir::HirId], out: Vec<HirExit> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'_, 'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            use rustc_hir::ExprKind;
            let exit = match e.kind {
                ExprKind::Break(dest, _) => Some((ExitKind::Break, dest.target_id.ok())),
                ExprKind::Continue(dest) => Some((ExitKind::Continue, dest.target_id.ok())),
                // (not the `return` a `?` desugars to: that exit is the `?`'s)
                ExprKind::Ret(_) if e.span.desugaring_kind().is_none() => Some((ExitKind::Return, None)),
                ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)) => Some((ExitKind::Try, None)),
                _ => None,
            };
            // (Only exits the student wrote: not the `break` a `while` or
            // `for` loop's head desugars to.)
            if let Some((kind, target)) = exit.filter(|_| kind_written(e)) {
                let (line, col) = self.tcx.start_of(e.span.source_callsite());
                // (A `return` or `break` with a value leaves once its value
                // is evaluated: `return loop { break b; };` runs the loop's
                // rows first, so its path departs on the value's last row,
                // never above where the keyword is written.)
                let operand = match e.kind {
                    ExprKind::Ret(Some(v)) | ExprKind::Break(_, Some(v)) if !v.span.from_expansion() && !e.span.from_expansion() => Some(v.span),
                    _ => None,
                };
                let row = operand.map_or(line.0, |v| line.0.max(self.tcx.end_row_of(v).0));
                let arm = super::control::enclosing_arms(self.tcx, e.hir_id, false).into_iter().find(|a| self.decided.contains(&a.branch));
                self.out.push(HirExit { hir: e.hir_id, site: e.span.source_callsite().with_parent(None), kind, row, at: (line.0, col), target, arm });
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    fn kind_written(e: &rustc_hir::Expr<'_>) -> bool {
        matches!(e.kind, rustc_hir::ExprKind::Match(..)) || !e.span.from_expansion()
    }
    let mut v = V { tcx, decided, out: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.out
}

pub(crate) struct CallArrival {
    point: SegmentPoint,
    ended: Vec<Local>,
}

/// The exit routes the model draws (`hir_exits`, D10): rows of the
/// samples on a leaving arm's exit path (by sample index), each terminal's
/// target scope when it is a `break` or `continue`, and every local's
/// declaration span.
#[derive(Default)]
pub(crate) struct Routes {
    pub exit_rows: BTreeMap<usize, usize>,
    /// The body's loops (`body_loops`).
    pub loops: Vec<LoopSpan>,
    /// lfQ, D82.3: each test that can turn out false after an effect of its
    /// own (`CondFall`).
    pub cond_falls: Vec<CondFall>,
    /// The calls that run and never return (no normal successor: a
    /// `panic!`, `process::exit`, a `-> !` function), by row, with the
    /// callee as written, the call's location, and whether the callee is
    /// one of the standard library's panic entry points (`starts_panic`).
    pub diverging: Vec<(usize, String, rustc_middle::mir::Location, bool)>,
    /// D59 (lanerev §3.4): a panic the program writes (`diverging`'s, that
    /// starts a panic and isn't decided inside its macro, D41.1) and the
    /// locals its unwind's cleanup drops (the drop records of its unwind
    /// edge, `DropRoute::Unwind`): the arm it is written in departs with
    /// those places dropped (`forks`).
    pub panic_departures: BTreeSet<(rustc_middle::mir::Location, Local)>,
    /// rgap2 (D29, #1553): a `-> !` call that is not a panic entry point
    /// (`diverging`'s) and the program's bindings that own a resource: the
    /// path of those that hold a value there ends at the call. On a path of
    /// its own, the arm it is written in departs with them (`forks`); on a
    /// row it shares with a path that goes on (`never_on_shared_row`), the
    /// one-row arm's mark says so.
    pub never_departures: BTreeSet<(rustc_middle::mir::Location, Local)>,
    pub never_on_shared_row: BTreeSet<rustc_middle::mir::Location>,
    pub terminal_targets: Vec<Option<rustc_span::Span>>,
    pub decl_spans: BTreeMap<Local, rustc_span::Span>,
    /// What each `break` of a conditional's arm leaves, a loop or a
    /// labelled block: its span and its last row (`break_targets`).
    pub left_by_break: Vec<(rustc_span::Span, usize)>,
    /// geo9b: each of the body's `continuations` (a loop's arm that goes
    /// on after the loop to the function's end) with the span of each loop
    /// a `break` written in that arm leaves, and the span of the arm's
    /// conditional: for a place declared in that loop before the
    /// conditional (live at its fork), the arm is no continuation (its
    /// scope ends where the `break` leaves), `BodyModel::place`.
    /// (geo10: one the conditional itself binds, `if let Some(p) = …
    /// { break p; }`, lives on that arm only: it goes on with it.)
    pub continuation_spans: Vec<(SourceArm, rustc_span::Span, rustc_span::Span)>,
    /// The locals that are the program's own bindings (not temporaries).
    pub bindings: BTreeSet<Local>,
    /// D31 (b): the program's bindings whose storage ends at the end of
    /// every pass of a loop (nothing but other scope ends follows, up to
    /// the back edge, and every pass reaches them).
    pub pass_locals: BTreeSet<Local>,
    /// D33: the `pass_locals` that some pass doesn't create: a pass can go
    /// round (`continue`) or leave the loop (`break`, `return`, `?`)
    /// without passing their `StorageLive`. They go out of scope at the end
    /// of each pass that gets that far.
    pub pass_locals_partial: BTreeSet<Local>,
    /// txfix2: for a location and a binding, whether the binding's
    /// `StorageDead` that the location falls through to (no branch or call
    /// between; the location itself, or a scope end's `Drop` before it)
    /// ends a pass: only scope ends follow it up to the loop's back edge. A
    /// binding's other storage ends, on an edge that leaves the loop (a
    /// `while let` chain's later part that turns out false), end no pass.
    pub pass_deads: BTreeMap<(Location, Local), bool>,
    /// Per leaving arm (leg label) whose written exits are all `break`s or
    /// `continue`s, the spans of the loops and blocks they leave.
    pub break_targets: BTreeMap<Leg, Vec<rustc_span::Span>>,
    /// Task B2: per arm (leg label) whose written exits are all `break`s,
    /// the last row of the loops and blocks they leave: its path goes on
    /// past there.
    pub break_ends: BTreeMap<Leg, usize>,
    /// The same for an arm whose written exits are all `continue`s: the
    /// last row of the loop it goes round.
    pub round_ends: BTreeMap<Leg, usize>,
    /// Each terminal's written exit (an index into `exits`), if it is one.
    pub terminal_exits: Vec<Option<usize>>,
    /// The written exits, each with the branches (keys) it leaves.
    pub exits: Vec<(HirExit, Vec<BranchId>)>,
    /// The `for` loops' heads (`MatchSource::ForLoopDesugar` branches), by
    /// key, each with its loop (`for_loop_of`): one pass of the body is
    /// drawn, so a place forks there only where the loop's `None` edge
    /// keeps a value no pass brings round
    /// (`Table::exhaustion_keeps_what_pass_ends`).
    pub loop_heads: BTreeMap<BranchId, rustc_hir::HirId>,
    /// The loop tests (`loop_branches`: a branch whose switch decides each
    /// pass of a loop, a `while`'s condition), by key.
    pub loop_tests: BTreeSet<BranchId>,
    /// txfix5: the loop tests no student wrote, a `while` / `while let`'s
    /// condition or a `for` loop's `next()` match (desugared), as opposed
    /// to a `match` or `if` written inside a `loop`.
    pub desugared_tests: BTreeSet<BranchId>,
    /// geo8: the tests of the `while` / `while let` loops (by key), from
    /// HIR, whether or not MIR has a back edge through them (a body that
    /// always returns has none).
    pub while_tests: BTreeSet<BranchId>,
    /// The drawn short circuits (`c && { … }`), by key: the operand that may
    /// be skipped is an arm, but the boolean result is the expression's own.
    pub short_circuits: BTreeSet<BranchId>,
    /// The blocks that run (`running_blocks`).
    pub runs: BTreeSet<rustc_middle::mir::BasicBlock>,
    /// Task B: per sample, arms whose own code the sample is that its leg
    /// would not name: a loop arm that goes on after the loop
    /// (`continuations`) on the code written in it (there the path is
    /// still the arm's, not yet the leg it left), and a guarded `match`
    /// arm on its pattern's and guard's code (`guarded_arm_attempt`).
    pub in_arm: BTreeMap<usize, Vec<SourceArm>>,
    /// Assignment of a value to a binding declared by a match arm.
    pub committed_arms: BTreeMap<Location, (BranchId, usize)>,
    /// Joins drawn below the source row of their MIR join location
    /// (`join_below_arms`): the location and the row drawn.
    pub late_joins: Vec<(rustc_middle::mir::Location, usize)>,
    /// The arms (leg labels) of each path that reaches the join of a branch
    /// one of its arms is in (not a loop's), with that arm: the path goes on
    /// past the join, whatever another arm on it (a `?`'s, which has no
    /// join) does.
    pub joining: Vec<(BTreeSet<Leg>, Leg)>,
    /// An arm can finish with a call whose normal edge goes straight
    /// to a join shared with a labelled break from another arm.
    pub call_arrivals: BTreeMap<(Leg, Location), CallArrival>,
    /// The locals named by the code of each row that never runs.
    pub dead_row_locals: BTreeMap<usize, BTreeSet<Local>>,
    /// Each branch's number of arms (HIR: an `if` has two, its `else`
    /// implicit or not; a `match` one per arm; a `let … else` two).
    pub arm_counts: BTreeMap<BranchId, usize>,
    /// Arms with no normal edge, e.g. failure of an irrefutable pattern.
    pub dead_arms: BTreeMap<BranchId, BTreeSet<usize>>,
    /// Each branch's MIR join row (`PlaceBranch::compiler_join`).
    pub compiler_joins: BTreeMap<BranchId, usize>,
    /// The arms that loop without reaching the join.
    pub cut_arms: BTreeSet<(BranchId, usize)>,
    /// Per returning arm (by leg label), the blocks its path runs through
    /// from its last edge to the function's `return` (single successors).
    pub return_chains: BTreeMap<Leg, BTreeSet<rustc_middle::mir::BasicBlock>>,
    /// Per break target, the row its code ends on (the loop or block whose
    /// value the breaks hand over): where the routes' states meet.
    pub target_rows: BTreeMap<rustc_middle::mir::Location, usize>,
    /// Each arm's own source rows (`arm_entry_row` to `arm_end_row`), by
    /// branch key and arm index: the rows its code is written on.
    pub arm_rows: BTreeMap<(BranchId, usize), (usize, usize)>,
    /// vfix14a2 (NC6): a pattern test of a branch drawn on no arm's leg
    /// because only an arm's false edge reaches it from that arm's entry
    /// (`[only] =>`'s length test after `[first, .., last]` fails), by
    /// its sample's location: the branch's key.
    pub arm_tests: BTreeMap<rustc_middle::mir::Location, BranchId>,
    /// The arm each later test of a condition is drawn on: `b` of `a && b`
    /// on the first, of `a || b` on the other.
    pub test_sides: BTreeMap<rustc_middle::mir::Location, usize>,
    /// The `for` loops' heads with their last line and the arm that runs
    /// the body (`for_loop_heads`), by key.
    pub loop_body: BTreeMap<BranchId, (usize, usize)>,
    /// The samples of `for` loops' `None` edges, drawn on their loop's last
    /// line (`exit_rows`).
    pub exhaustion_samples: BTreeSet<usize>,
    /// The temporaries a `while` test's operand drops on both edges out of
    /// its switch (each successor block is just that `drop`), by the test's
    /// key: made and dropped in the test, on its row, every time it runs.
    pub operand_drops: BTreeSet<(BranchId, Local)>,
    /// #2020: the samples after a `for` loop's exit (in the block its
    /// `None` edge and its `break`s go to, or below it) that the
    /// desugaring spans at the loop's head, drawn on its last line
    /// (`exit_rows`).
    pub after_loop: BTreeSet<usize>,
    /// geoM: the `match`es with a guard on some arm, by key.
    pub guarded: BTreeSet<BranchId>,
    /// geo7core: the body's routed samples (`exits::route_samples`) and its
    /// exit points, for each place's cell table (`cells::PlaceCells`).
    pub routed: Vec<exits::RoutedSample>,
    pub exit_points: Vec<exits::ExitPoint>,
}

/// The locals a MIR statement or terminator names.
#[derive(Default)]
struct NamedLocals(BTreeSet<Local>);

impl<'tcx> rustc_middle::mir::visit::Visitor<'tcx> for NamedLocals {
    fn visit_local(&mut self, local: Local, _: rustc_middle::mir::visit::PlaceContext, _: rustc_middle::mir::Location) {
        self.0.insert(local);
    }
}

impl Routes {
    fn route_of(&self, exit: usize) -> Route {
        let (exit, leaves) = &self.exits[exit];
        Route { kind: Some(exit.kind), site: Some(exit.site), row: exit.row, written: Some(exit.at), leaves_fn: matches!(exit.kind, ExitKind::Return | ExitKind::Try), leaves: leaves.clone(), outlived: false }
    }

    /// A terminal's route: its written exit, else a call that never
    /// returns (it leaves the function).
    fn terminal_route(&self, terminal: usize, row: usize) -> Option<Route> {
        Some(match self.terminal_exits.get(terminal).copied().flatten() {
            Some(exit) => self.route_of(exit),
            None => Route { kind: None, site: None, row, written: None, leaves_fn: true, leaves: Vec::new(), outlived: false },
        })
    }

    /// The route of an arm (by its leg label) whose path ends: the one exit
    /// written in it, or for an arm that returns with none, the return.
    fn arm_route(&self, arm: &Leg, row: usize, returning: bool) -> Option<Route> {
        let written: Vec<usize> = (0..self.exits.len()).filter(|&i| self.exits[i].0.arm.is_some_and(|a| leg_label(&[a]) == *arm)).collect();
        // (A returning arm of a `?`'s own match is that `?`'s early return:
        // the exit written is the `?`, task C.)
        let tried: Vec<usize> = (0..self.exits.len()).filter(|&i| returning && self.exits[i].0.kind == ExitKind::Try
            && arm.0.last().is_some_and(|(branch, _)| branch_key(self.exits[i].0.hir) == *branch)).collect();
        match (&written[..], &tried[..]) {
            ([exit], _) | ([], [exit]) => Some(self.route_of(*exit)),
            _ if returning => Some(Route { kind: None, site: None, row, written: None, leaves_fn: true, leaves: Vec::new(), outlived: false }),
            _ => None,
        }
    }
}

/// The blocks the start of a body reaches by any edge (imaginary ones
/// included): code outside them never runs and is never checked.
pub(crate) fn reachable_blocks(body: &Body<'_>) -> BTreeSet<rustc_middle::mir::BasicBlock> {
    let (mut seen, mut queue) = (BTreeSet::new(), vec![rustc_middle::mir::START_BLOCK]);
    while let Some(b) = queue.pop() {
        if seen.insert(b) { queue.extend(crate::facts::graph::borrow_edges(body.basic_blocks[b].terminator())); }
    }
    seen
}

/// A sample whose leg keeps only the arms of `decided` branches (those
/// with two arms or more); a seam of an undecided arm is a plain row.
fn decided_sample(sample: &Sample, decided: &[rustc_hir::HirId]) -> Sample {
    let mut sample = sample.clone();
    sample.leg.retain(|arm| decided.contains(&arm.branch));
    let undecided = |arm: SourceArm| !decided.contains(&arm.branch);
    match sample.boundary {
        LegBoundary::ArmEntry(arm) | LegBoundary::ArmExit(arm) if undecided(arm) =>
            sample.boundary = LegBoundary::Row(sample.row),
        LegBoundary::Join(branch) if !decided.contains(&branch) => sample.boundary = LegBoundary::Row(sample.row),
        _ => {}
    }
    sample
}

pub(crate) fn point_locations(point: SegmentPoint) -> Vec<rustc_middle::mir::Location> {
    match point {
        SegmentPoint::Before(l) | SegmentPoint::After(l) => vec![l],
        SegmentPoint::Edge { from, to } => vec![from, to],
    }
}

/// Places in one place tree: equal, or one a field, index or deref path of
/// the other (`s`, `s.a`, `s.a.b`, `v[_]`).
pub(crate) fn related_places(a: &str, b: &str) -> bool {
    let (a, b) = (a.trim_start_matches('*'), b.trim_start_matches('*'));
    let below = |child: &str, parent: &str| child.strip_prefix(parent)
        .is_some_and(|rest| rest.starts_with('.') || rest.starts_with('['));
    a == b || below(a, b) || below(b, a)
}

/// The loans a sample gains or loses on a place: lent or held on one side
/// only, or lent with another kind.
pub(crate) fn loan_changes(before: &Drawn, after: &Drawn) -> BTreeSet<usize> {
    let set = |d: &Drawn| -> BTreeSet<(usize, &'static str)> {
        d.lent.iter().copied().chain(d.holds.iter().map(|&l| (l, "hold"))).collect()
    };
    let (a, b) = (set(before), set(after));
    a.symmetric_difference(&b).map(|(loan, _)| *loan).collect()
}

/// A two-phase activation: a loan lent on both sides with another kind.
pub(crate) fn activates(before: &Drawn, after: &Drawn) -> bool {
    before.lent.iter().any(|(loan, kind)| after.lent.iter().any(|(other, k)| other == loan && k != kind))
}

/// D9: only the reference's liveness changes, from live to not live.
pub(crate) fn liveness_end(before: &Drawn, after: &Drawn) -> bool {
    before.reference_live == Some(true) && after.reference_live == Some(false)
        && Drawn { reference_live: None, holds: Vec::new(), ..before.clone() }
            == Drawn { reference_live: None, holds: Vec::new(), ..after.clone() }
}

/// A fact effect as the attachment rules see it.
#[derive(Clone, Debug)]
pub(crate) struct EffectRec {
    pub kind: EffectKind,
    pub places: Vec<String>,
    pub loan: Option<usize>,
}

/// The attachment rule: which fact at the sample's locations explains the
/// change on `place`, if any.
pub(crate) fn attach_rule<'r>(
    place: &str, before: &Drawn, after: &Drawn, at_sample: impl Iterator<Item = &'r EffectRec>, receipt: bool,
) -> Option<Attachment> {
    let changed = loan_changes(before, after);
    let mut found = None;
    for rec in at_sample {
        if rec.places.iter().any(|p| related_places(p, place)) { return Some(Attachment::Place); }
        if rec.loan.is_some_and(|loan| changed.contains(&loan)) { found = Some(Attachment::Loan); }
    }
    if found.is_some() { return found; }
    if receipt && after.has_value() { return Some(Attachment::Receipt); }
    if activates(before, after) { return Some(Attachment::Activation); }
    if liveness_end(before, after) { return Some(Attachment::LivenessEnd); }
    None
}

/// The names an arrow endpoint at a call gives a MIR operand, as the code
/// is written: a user variable's column, the place a temporary reference
/// borrows (`&s` passed as `s`), the variable a temporary copies or moves,
/// or the function whose result a temporary holds (`iter` in
/// `iter().zip(..)`). The temporary's source at the call `at` comes from
/// the value-flow service, never its first store in block order: one
/// definite source, or every alternative of a complete set (a branch's
/// value, `take(if c { a } else { b })`), each with the store that selects
/// it. Empty for an operand the program never names.
pub(crate) fn operand_names<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    operand: &rustc_middle::mir::Operand<'tcx>, at: rustc_middle::mir::Location,
) -> Vec<(Endpoint, String, &'static str, Option<rustc_middle::mir::Location>, Option<Place<'tcx>>, Option<rustc_middle::mir::Location>)> {
    use rustc_middle::mir::Operand;
    use super::flow::Origin;
    let call_ep = |loc: Location| {
        super::call_relationships::CallId::at(body, loc).map_or(Endpoint::CallSite(loc), Endpoint::Call)
    };
    let (place, kind) = match operand {
        Operand::Move(p) => (*p, "Move"),
        Operand::Copy(p) => (*p, "Copy"),
        _ => return Vec::new(),
    };
    if let Some(name) = facts.bindings.locals.get(&place.local) {
        return vec![(Endpoint::Place(PlaceId::local(place.local)), name.clone(), kind, None, None, None)];
    }
    let provenance = flow.flow.value(place, at, flow.stop());
    let Some(all) = provenance.complete() else { return Vec::new() };
    let named = |p: &Place<'tcx>| {
        let pid = PlaceId::new(tcx, *p);
        // When borrowing through a struct's own reference field (`*p.r` ->
        // `p.r`), attach the borrow to that drawn reference column rather than
        // stripping `.r` and blaming the parent struct `p`.
        facts.drawn_column(&pid)
            .filter(|col| !col.place.projection.is_empty()
                && col.value_type.reference.is_some()
                && !col.place.projection.contains(&super::schema::EndProjection::Deref)
                && pid.projection.get(col.place.projection.len()) == Some(&super::schema::EndProjection::Deref))
            .map(|col| (Endpoint::Place(col.place.clone()), col.name.clone()))
            .or_else(|| facts.bindings.locals.get(&p.local).map(|n| (Endpoint::Place(PlaceId::local(p.local)), n.clone())))
    };
    // (sp1 A3: a borrow of a part of a binding's own value that has a
    // column of its own, `data.0` borrowed for `v.is_empty()` in a guard
    // (`_8 = &(_1.0)`, the call's `&(*_8)`): that part's column lends,
    // as the loan's issue says, never the whole binding.)
    // (Not a macro's own calls: bkfix 1's `macro_alias` names the place a
    // macro borrowed, `p.y` for `println!("{}", p.y)`, there.)
    // (Nor a desugared `deref`, `*h.a`'s `Deref::deref(&h.a)`: its lend
    // keeps its own words, "the reference passed on points to the data h.a
    // dereferences to".)
    let from_macro = matches!(&body[at.block].terminator().kind, TerminatorKind::Call { fn_span, func, .. }
        if fn_span.from_expansion() || call_protocol(tcx, func) == Some("deref"));
    let named_lend = |p: &Place<'tcx>| {
        let pid = PlaceId::new(tcx, *p);
        facts.drawn_column(&pid)
            .filter(|col| !from_macro && col.place.local == p.local && !col.place.projection.is_empty()
                && !col.place.projection.contains(&super::schema::EndProjection::Deref))
            .map(|col| (Endpoint::Place(col.place.clone()), col.name.clone()))
            .or_else(|| named(p))
    };
    // (A reborrow of another kind through a temporary reference, `&mut a`
    // passed where `&` is expected, is the compiler's coercion: the written
    // borrow is its own fact.)
    let same_kind = |mutable: bool, through: &[rustc_middle::mir::Location]| through.iter().all(|at| matches!(
        body[at.block].statements.get(at.statement_index).map(|st| &st.kind),
        Some(StatementKind::Assign(a)) if matches!(a.1, Rvalue::Ref(_, kind, _) if matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }) == mutable)));
    let name = |traced: &super::flow::Traced<'tcx>| match &traced.origin {
        Origin::Borrow { mutable, .. } if !same_kind(*mutable, &traced.through) => None,
        Origin::Borrow { mutable, referent, at: borrowed_at } => match &**referent {
            Origin::Place(p) => named_lend(p).map(|(ep, name)| (ep, name, if *mutable { "LendMut" } else { "Lend" }, Some(*p), None)),
            // (A borrow of a temporary that is itself a borrow of the same
            // kind of a named place: an operator's `&b` of a reference `b`,
            // which MIR reborrows first, `_21 = &(*_2); _20 = &_21` for
            // `item > largest`. The call borrows that place.)
            Origin::Temporary(t) => {
                let inner = flow.flow.value(*t, *borrowed_at, flow.stop());
                let [t] = inner.complete()? else { return None };
                match &t.origin {
                    // (Its loan is that borrow's, where it is made.)
                    Origin::Borrow { mutable: m, referent, at: inner } if m == mutable && same_kind(*m, &t.through) => match &**referent {
                        Origin::Place(q) => named_lend(q).map(|(ep, name)| (ep, name, if *mutable { "LendMut" } else { "Lend" }, Some(*q), Some(*inner))),
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        },
        Origin::Place(p) => named(p).map(|(ep, name)| (ep, name, if traced.copied { "Copy" } else { "Move" }, Some(*p), None)),
        Origin::CallResult { call, projection } if projection.is_empty() && all.len() == 1 => match &body[call.block].terminator().kind {
            TerminatorKind::Call { func, fn_span, .. } => callee_name(tcx, func, *fn_span).map(|name| (call_ep(*call), name, kind, None, None)),
            _ => None,
        },
        _ => None,
    };
    let names: Option<Vec<_>> = all.iter().map(|traced| {
        let (ep, name, how, origin, loan_at) = name(traced)?;
        Some((ep, name, how, (all.len() > 1).then(|| traced.via.last().copied()).flatten(), origin, loan_at))
    }).collect();
    names.unwrap_or_default()
}

/// The callee of a call as the code writes it: the path before the
/// argument list (`String::from`, `Box::new`), or a method's name (`zip` in
/// `a.iter().zip(b)`), from the call's own span. Falls back to the item
/// name for a call from a macro expansion.
pub(crate) fn callee_name<'tcx>(tcx: TyCtxt<'tcx>, func: &rustc_middle::mir::Operand<'tcx>, fn_span: rustc_span::Span) -> Option<String> {
    let (def, _) = func.const_fn_def()?;
    let item = tcx.item_name(def).to_string();
    if fn_span.from_expansion() {
        // A call a macro makes (`vec![..]`) is the macro's, as written: the
        // outermost one, the student's (`debug_assert_eq!`, not the
        // `$crate::assert_eq!` it expands to).
        let mut data = fn_span.ctxt().outer_expn_data();
        while data.call_site.from_expansion() {
            let outer = data.call_site.ctxt().outer_expn_data();
            if !matches!(outer.kind, rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, _)) { break; }
            data = outer;
        }
        if let rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, name) = data.kind {
            return Some(format!("{name}!"));
        }
        return Some(item);
    }
    let snippet = tcx.sess.source_map().span_to_snippet(fn_span).ok()?;
    if let Some(symbol) = operator_symbol(&item).filter(|_| !snippet.contains(&format!("{item}("))) {
        return Some(symbol.to_owned());
    }
    Some(written_callee(&snippet).filter(|w| w.ends_with(item.as_str())).unwrap_or(item))
}

/// D17: the name a clause gives a call's result: its callee as the source
/// writes it, from the call's own spans. A path keeps its path
/// (`String::from`, `Vec::new`), a method call its receiver (`s.clone`)
/// unless that is itself a call's value (D46.4: `a.iter().zip` is `zip`),
/// a called expression is its text (`f` for a closure),
/// a macro is its name (`vec!`); generic arguments are left out. `None` for
/// a call the source doesn't write as one (an operator, a desugaring).
///
/// D19: an overloaded operator's call (`s1 + &s2`, `a == b`) is named by
/// its expression as written, in backticks (`operator_expression_at`); a
/// clause says "the result of `s1 + &s2`" for it (`result_words`).
pub(crate) fn written_callee_at<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location,
    names: &BTreeMap<Local, String>) -> Option<String> {
    if let Some(expression) = operator_expression_at(tcx, body, at) { return Some(format!("`{expression}`")); }
    let terminator = body.basic_blocks.get(at.block)?.terminator.as_ref()?;
    let TerminatorKind::Call { func, fn_span, .. } = &terminator.kind else { return None };
    let sm = tcx.sess.source_map();
    if fn_span.from_expansion() {
        return callee_name(tcx, func, *fn_span).filter(|name| name.ends_with('!'));
    }
    let snippet = sm.span_to_snippet(*fn_span).ok()?;
    // (A parenthesized call's span can include its parentheses,
    // `(String::from("ab"))`.)
    let snippet = snippet.trim_start_matches(|c: char| c == '(' || c.is_whitespace());
    let head = without_generic_args(snippet.split('(').next()?.trim());
    let plain = |c: char| c.is_alphanumeric() || c == '_' || c == ':';
    if head.is_empty() || !head.chars().all(plain) { return None; }
    // The written name must be the callee's own (`consume((a, b)) == p`
    // calls `eq`, not `consume`); a closure's or a function pointer's
    // call is the called expression's.
    let closure_call = occurrence_protocol(tcx, body, at) == Some("closure-call");
    if let Some((def, _)) = func.const_fn_def().filter(|_| !closure_call) {
        let item = tcx.item_name(def).to_string();
        if head.rsplit("::").next() != Some(item.as_str()) { return None; }
    }
    // A method call's span starts at its receiver; `fn_span` at the method.
    let span = terminator.source_info.span;
    if span.from_expansion() || span.lo() >= fn_span.lo() || span.hi() < fn_span.hi() || span.ctxt() != fn_span.ctxt() {
        return Some(head);
    }
    let receiver = sm.span_to_snippet(span.with_hi(fn_span.lo())).ok()?;
    let receiver = crate::utils::one_line(&receiver).replace(" .", ".");
    // (A path call the span reaches past, `(String::from("ab"))`, has no
    // receiver: only a method call's text before `fn_span` ends with `.`.)
    let Some(receiver) = receiver.trim_end().strip_suffix('.') else { return Some(head) };
    let receiver = receiver.trim_end();
    // (D46.4: a receiver that is itself a call's or a macro's value is a
    // chain, which no clause quotes as a name: `join`, not
    // `thread::spawn(move || …).join`.)
    if written_chain(receiver) { return Some(head); }
    // (fubatch1 item 2, rtfix1 F14: a receiver written as a name two
    // bindings of this body share, `let label = label.len();` after `let
    // label = …` twice: the call reads one MIR local, named as its column
    // is (`label₃.len`). Where the local isn't found, the bare name doesn't
    // say which binding it is, so the call is named by its method alone.)
    if body.var_debug_info.iter().filter(|v| v.name.as_str() == receiver).count() > 1 {
        return Some(match receiver_local(body, at).and_then(|l| names.get(&l))
            .filter(|label| crate::expr_visitor_utils::written_name(label) == receiver) {
            Some(label) => format!("{label}.{head}"),
            None => head,
        });
    }
    (!receiver.is_empty()).then(|| format!("{}.{head}", without_generic_args(receiver)))
}

/// fubatch1 item 2: the user binding a method call at `at` takes as its
/// receiver (its first argument): the argument's own local, or the place
/// an autoref, reborrow, copy or move into the argument's temporary reads,
/// through a dereference of a reference binding (`&(*r)`).
fn receiver_local<'tcx>(body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<Local> {
    let TerminatorKind::Call { args, .. } = &body.basic_blocks.get(at.block)?.terminator().kind else { return None };
    let mut place = args.first()?.node.place()?;
    for _ in 0..4 {
        if place.projection.iter().all(|p| matches!(p, rustc_middle::mir::ProjectionElem::Deref)) && body.local_decls[place.local].is_user_variable() {
            return Some(place.local);
        }
        if !place.projection.is_empty() { return None; }
        // (The temporary's store, in the call's block before it.)
        let source = body[at.block].statements.iter().rev().find_map(|st| match &st.kind {
            rustc_middle::mir::StatementKind::Assign(a) if a.0 == place => Some(match &a.1 {
                Rvalue::Ref(_, _, p) | Rvalue::Use(rustc_middle::mir::Operand::Copy(p) | rustc_middle::mir::Operand::Move(p)) | Rvalue::CopyForDeref(p) => Some(*p),
                _ => None,
            }),
            _ => None,
        })??;
        place = source;
    }
    None
}

/// lfN (D22): whether the call at `at` is a method call whose receiver,
/// as written, is a chain (`written_chain`), so `written_callee_at` names
/// it by the bare method.
pub(crate) fn chained_method_at<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location) -> bool {
    let Some(terminator) = body.basic_blocks.get(at.block).and_then(|b| b.terminator.as_ref()) else { return false };
    let TerminatorKind::Call { fn_span, .. } = &terminator.kind else { return false };
    let span = terminator.source_info.span;
    if fn_span.from_expansion() || span.from_expansion() || span.lo() >= fn_span.lo() || span.hi() < fn_span.hi() || span.ctxt() != fn_span.ctxt() { return false; }
    let Ok(receiver) = tcx.sess.source_map().span_to_snippet(span.with_hi(fn_span.lo())) else { return false };
    let receiver = crate::utils::one_line(&receiver).replace(" .", ".");
    receiver.trim_end().strip_suffix('.').is_some_and(|r| written_chain(r.trim_end()))
}

/// D46.4: whether a method call's written receiver is a call's or a
/// macro's value (`thread::spawn(..)`, `o.as_mut()`, `vec![1]`,
/// `Some(&a)`): an argument list or a macro's delimiter outside a literal.
/// A place (`s`, `self.items`, `(*b)`, `v[0]`) is none.
fn written_chain(receiver: &str) -> bool {
    let (mut previous, mut quoted, mut escaped) = (' ', false, false);
    for c in receiver.chars() {
        if quoted {
            if escaped { escaped = false } else if c == '\\' { escaped = true } else if c == '"' { quoted = false }
            continue;
        }
        match c {
            '"' => quoted = true,
            '(' if previous.is_alphanumeric() || matches!(previous, '_' | '>' | ')' | ']' | '!') => return true,
            '[' | '{' if previous == '!' => return true,
            _ => {}
        }
        if !c.is_whitespace() { previous = c; }
    }
    false
}

/// D46.4: a call result's type as a hand-off statement names it ("the
/// `JoinHandle` returned by `thread::spawn`"): an ADT by its name, a scalar
/// by its own; `None` for any other type (a reference, a tuple, `()`).
pub(crate) fn result_type_name<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> Option<String> {
    use rustc_middle::ty::TyKind;
    match ty.kind() {
        TyKind::Adt(def, _) => Some(tcx.item_name(def.did()).to_string()),
        TyKind::Bool | TyKind::Char | TyKind::Int(_) | TyKind::Uint(_) | TyKind::Float(_) => Some(ty.to_string()),
        _ => None,
    }
}

/// D19: the expression an overloaded operator's call is written as, its
/// whitespace collapsed (`s1 + &s2`, `a == b`, `-wave`, `v[i]`, `*b`).
/// `None` for any other call, and for an operator method the source calls
/// by name (`a.add(b)`) or that the compiler inserts with no operator
/// written (an auto-deref). The student wrote no method name here, so no
/// clause names the trait's method (`add`, `eq`, `index`).
pub(crate) fn operator_expression_at<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<String> {
    let terminator = body.basic_blocks.get(at.block)?.terminator.as_ref()?;
    let TerminatorKind::Call { func, fn_span, .. } = &terminator.kind else { return None };
    if fn_span.from_expansion() { return None; }
    let (def, _) = func.const_fn_def()?;
    let item = tcx.item_name(def).to_string();
    let trait_path = tcx.def_path_str(tcx.trait_of_assoc(def)?);
    let operator_trait = ["ops::", "cmp::PartialEq", "cmp::PartialOrd"].iter()
        .any(|t| trait_path.strip_prefix("std::").or_else(|| trait_path.strip_prefix("core::")).is_some_and(|rest| rest.starts_with(t)));
    let symbol: &str = match item.as_str() {
        "eq" => "==", "ne" => "!=", "lt" => "<", "le" => "<=", "gt" => ">", "ge" => ">=",
        "deref" | "deref_mut" => "*",
        other => operator_symbol(other)?,
    };
    if !operator_trait { return None; }
    // (An index expression's `fn_span` is only its brackets, `[i]`: the
    // expression the HIR writes around them is the whole `v[i]`.)
    let span = if symbol == "[]" { index_expression_span(tcx, body, *fn_span).unwrap_or(*fn_span) } else { *fn_span };
    let snippet = tcx.sess.source_map().span_to_snippet(span).ok()?;
    let expression = crate::utils::one_line(&snippet);
    let written = match symbol {
        "[]" => expression.contains('['),
        // (lfJ, K14: `*` is a dereference only for `deref`; `mul`'s is the
        // binary `x * y`.)
        "*" if matches!(item.as_str(), "deref" | "deref_mut") => expression.starts_with('*'),
        "-" | "!" if matches!(item.as_str(), "neg" | "not") => expression.starts_with(symbol),
        _ => expression.contains(symbol),
    };
    (written && !expression.contains(&format!("{item}("))).then_some(expression)
}

/// D19: the words for an operator the student wrote, around its expression
/// in backticks (`the comparison `a == b``, `the indexing `v[i]``, `*r`), at
/// the operator's call `at`. `None` for any other call.
pub(crate) fn operator_phrase_at<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<String> {
    let TerminatorKind::Call { func, fn_span, .. } = &body.basic_blocks.get(at.block)?.terminator.as_ref()?.kind else { return None };
    let (def, _) = func.const_fn_def()?;
    if call_protocol(tcx, func) == Some("closure-call") { return None; }
    let method = tcx.item_name(def).to_string();
    let Some(expression) = operator_expression_at(tcx, body, at) else {
        // (A string pattern, `match s { "a" => .. }`, compares with `==`'s
        // trait but writes no operator: the comparison the pattern makes.)
        let pattern = matches!(method.as_str(), "eq" | "ne") && !fn_span.from_expansion()
            && tcx.trait_of_assoc(def).is_some_and(|t| tcx.def_path_str(t).ends_with("PartialEq"))
            && tcx.sess.source_map().span_to_snippet(*fn_span).is_ok_and(|s| !s.contains(&format!("{method}(")) && !s.contains("=="));
        return pattern.then(|| "the pattern comparison".to_owned());
    };
    Some(operator_phrase(&method, &expression))
}

pub(crate) fn operator_phrase_at_phrase<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<place_wording::PlacePhrase> {
    operator_phrase_at(tcx, body, at).map(|s| place_wording::PlacePhrase::from_backticks(&s))
}

/// `operator_phrase_at` for a method and expression in hand.
pub(crate) fn operator_phrase(method: &str, expression: &str) -> String {
    let code = format!("`{expression}`");
    match method {
        "eq" | "ne" | "lt" | "le" | "gt" | "ge" | "partial_cmp" => format!("the comparison {code}"),
        "index" | "index_mut" => format!("the indexing {code}"),
        "deref" | "deref_mut" => code,
        m if m.ends_with("_assign") => format!("the compound assignment {code}"),
        _ => format!("the expression {code}"),
    }
}

/// The whole `v[i]` an overloaded index call's brackets (`fn_span`) belong to.
fn index_expression_span<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, brackets: rustc_span::Span) -> Option<rustc_span::Span> {
    struct Find { brackets: rustc_span::Span, found: Option<rustc_span::Span> }
    impl<'v> rustc_hir::intravisit::Visitor<'v> for Find {
        fn visit_expr(&mut self, expr: &'v rustc_hir::Expr<'v>) {
            if let rustc_hir::ExprKind::Index(_, _, b) = expr.kind {
                if b.source_equal(self.brackets) { self.found = Some(expr.span); }
            }
            rustc_hir::intravisit::walk_expr(self, expr);
        }
    }
    let mut find = Find { brackets, found: None };
    let hir_body = tcx.hir_maybe_body_owned_by(body.source.def_id().as_local()?)?;
    rustc_hir::intravisit::Visitor::visit_body(&mut find, hir_body);
    find.found.filter(|span| !span.from_expansion())
}

/// D19: the operator call a borrow taken at `at` is passed to, named as
/// `callee` (`deref()`, `eq()`, `index()`) by the facts: the method and the
/// expression the source writes for it, `None` for the expression when the
/// compiler inserted the call (a deref coercion). The first call on the path
/// on from `at` (as `operator_consumer_at` follows it) to an operator
/// trait's method of that name.
pub(crate) fn operator_borrower_at<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, holder: &Endpoint) -> Option<(String, Option<String>)> {
    let Endpoint::Call(call) = holder else { return None };
    let call_at = call.at;
    let data = body.basic_blocks.get(call_at.block)?;
    if call_at.statement_index != data.statements.len() { return None; }
    let TerminatorKind::Call { func, fn_span, .. } = &data.terminator().kind else { return None };
    let (def, _) = func.const_fn_def()?;
    if call_protocol(tcx, func) == Some("closure-call") { return None; }
    let method = tcx.item_name(def).to_string();
    let trait_path = tcx.trait_of_assoc(def).map(|t| tcx.def_path_str(t))?;
    let operator = ["ops::", "cmp::PartialEq", "cmp::PartialOrd"].iter()
        .any(|t| trait_path.strip_prefix("std::").or_else(|| trait_path.strip_prefix("core::")).is_some_and(|rest| rest.starts_with(t)));
    if !operator { return None; }
    // (An operator method the source calls by name, `a.eq(&b)`, is
    // a call the student wrote: its own words name it.)
    let written_by_name = (call_protocol(tcx, func) == Some("deref") && occurrence_protocol(tcx, body, call_at).is_none())
        || (!fn_span.from_expansion()
            && tcx.sess.source_map().span_to_snippet(*fn_span).is_ok_and(|s| s.contains(&format!("{method}("))));
    (!written_by_name).then(|| (method, operator_expression_at(tcx, body, call_at)))
}

/// D19: the operator expression a value moved at `at` goes into: the
/// operator call at `at`, or the first call on the path on from `at`
/// (normal edges with one successor, `goto` or a call's return) whose
/// method is `callee` as the facts name it (`add()`), when the move fills
/// its operand first (`_4 = move _1; _5 = deref(…); _3 = add(move _4, …)`).
pub(crate) fn operator_consumer_at<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location, callee: &str) -> Option<String> {
    // (txfix29 C100: the operator call at `at`, or the one ending its block
    // when the move fills one of its operands, `_4 = move _1; _3 = add(move
    // _4, …)`; never a call the moved value isn't passed to, the `index_mut`
    // of `*names[0] = s`, which only finds where s is stored.)
    let terminator_at = body.terminator_loc(at.block);
    let operand_of_terminator = at == terminator_at || body[at.block].statements.get(at.statement_index)
        .and_then(|st| match &st.kind { rustc_middle::mir::StatementKind::Assign(a) => a.0.as_local(), _ => None })
        .is_some_and(|temp| matches!(&body[at.block].terminator().kind, TerminatorKind::Call { args, .. }
            if args.iter().any(|a| matches!(&a.node, rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p) if p.local == temp))));
    if operand_of_terminator {
        if let Some(expression) = operator_expression_at(tcx, body, at) { return Some(expression); }
    }
    // (An indexing that only finds where the value is stored: `v[0] = s`
    // stores into `*_e`, `_e` the `index_mut` call's result, which is v[0];
    // `*names[0] = s` with `names: Vec<&mut String>` stores one dereference
    // further, `(*_96) = move _36` with `_96 = copy (*_e)`: *names[0].)
    if let (Some(temp), TerminatorKind::Call { destination, .. }) = (body[at.block].statements.get(at.statement_index)
        .and_then(|st| match &st.kind { rustc_middle::mir::StatementKind::Assign(a) => a.0.as_local(), _ => None }), &body[at.block].terminator().kind) {
        if let Some(result) = destination.as_local() {
            let copies_of_result: Vec<rustc_middle::mir::Local> = body.basic_blocks.iter().flat_map(|d| &d.statements).filter_map(|st| match &st.kind {
                rustc_middle::mir::StatementKind::Assign(a) if matches!(&a.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Copy(p)) | rustc_middle::mir::Rvalue::CopyForDeref(p)
                    if p.local == result && p.projection.as_slice() == [rustc_middle::mir::ProjectionElem::Deref]) => a.0.as_local(),
                _ => None,
            }).collect();
            use rustc_middle::mir::ProjectionElem::Deref;
            let store = body.basic_blocks.iter().flat_map(|d| &d.statements).find_map(|st| match &st.kind {
                rustc_middle::mir::StatementKind::Assign(a) if matches!(&a.1, rustc_middle::mir::Rvalue::Use(rustc_middle::mir::Operand::Move(p)) if p.as_local() == Some(temp)) => Some(a.0),
                _ => None,
            });
            let expression = || operator_expression_at(tcx, body, terminator_at).filter(|e| e.contains('['));
            match store.map(|p| (p.local, p.projection.as_slice())) {
                Some((l, [Deref])) if l == result => return expression(),
                Some((l, [Deref, Deref])) if l == result => return expression().map(|e| format!("*{e}")),
                Some((l, [Deref])) if copies_of_result.contains(&l) => return expression().map(|e| format!("*{e}")),
                _ => {}
            }
        }
    }
    let method = callee.strip_suffix("()")?;
    let mut block = at.block;
    for _ in 0..8 {
        let terminator = body.basic_blocks.get(block)?.terminator.as_ref()?;
        let next = match &terminator.kind {
            TerminatorKind::Call { func, target, .. } => {
                if func.const_fn_def().is_some_and(|(def, _)| tcx.item_name(def).as_str() == method) {
                    return operator_expression_at(tcx, body, body.terminator_loc(block));
                }
                (*target)?
            }
            TerminatorKind::Goto { target } => *target,
            _ => return None,
        };
        block = next;
    }
    None
}

/// D19: an operator's written name (`written_callee_at`'s "`a + b`"),
/// without its backticks.
pub(crate) fn operator_written(written: &str) -> Option<&str> {
    written.strip_prefix('`')?.strip_suffix('`')
}

/// D17/D19: the words naming a call's result, from its written name:
/// "the value returned by String::from", and for an operator "the result
/// of `s1 + &s2`". `style` sets a name in code font (`styled_name_html`
/// in a tooltip; a fact label, set in code font whole, keeps the
/// operator's backticks).
pub(crate) fn result_words(written: &str, style: &dyn Fn(&str) -> String) -> String {
    result_noun_words("the value", written, style)
}

/// D21: a macro the student wrote that builds a value has no callee they
/// wrote: its value is "created by `vec!`", not "returned by". (`format!`
/// keeps D17's wording, as the decision says.)
pub(crate) fn macro_creates(written: &str) -> bool {
    written == "vec!"
}

/// D17/D19/D21 with the noun said (`the resource`, `the value`): "the
/// resource returned by make", "the value created by vec!", "the result of
/// `a + b`". A written name's call parentheses (`make()`) are dropped.
pub(crate) fn result_noun_words(noun: &str, written: &str, style: &dyn Fn(&str) -> String) -> String {
    let written = written.strip_suffix("()").unwrap_or(written);
    match operator_written(written) {
        Some(expression) => format!("the result of {}", style(expression)),
        None if macro_creates(written) => format!("{noun} created by {}", style(written)),
        None => format!("{noun} returned by {}", style(written)),
    }
}

/// D19 for a fact label (`ArrowRecord`/transfer sources, set in code font
/// whole): "the result of `s1 + &s2`" or "the value returned by f" (D21:
/// "the value created by vec!").
pub(crate) fn result_label(written: &str) -> String { result_phrase(written).to_plain() }

pub(crate) fn result_phrase(written: &str) -> place_wording::PlacePhrase {
    use place_wording::PlacePhrase;
    match operator_written(written) {
        Some(expr) => PlacePhrase::lead("the result of ", PlacePhrase::code(expr)),
        None if macro_creates(written) => PlacePhrase::lead("the value created by ", PlacePhrase::code(written)),
        None => PlacePhrase::lead("the value returned by ", PlacePhrase::code(written)),
    }
}

/// A written path or expression without its generic arguments
/// (`Vec::<i32>::new` is `Vec::new`, `iter.collect::<Vec<_>>` is
/// `iter.collect`).
pub(crate) fn without_generic_args(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0usize;
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if depth == 0 && rest.starts_with("::<") {
            depth = 1;
            rest = &rest[3..];
            continue;
        }
        match c {
            '<' if depth > 0 => depth += 1,
            '>' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            _ => out.push(c),
        }
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// A call as the code names it: the macro written at the call site for a
/// call a macro expands to (`panic!`), else the callee as written (`f()`
/// for a closure `f`'s call protocol).
pub(crate) fn written_call<'tcx>(tcx: TyCtxt<'tcx>, func: &rustc_middle::mir::Operand<'tcx>, fn_span: rustc_span::Span) -> String {
    let mut span = fn_span;
    let mut written = None;
    while span.from_expansion() {
        let data = span.ctxt().outer_expn_data();
        if let rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, name) = data.kind { written = Some(format!("{name}!")); }
        span = data.call_site;
    }
    written.or_else(|| tcx.sess.source_map().span_to_snippet(fn_span).ok().and_then(|s| written_callee(&s)))
        .or_else(|| callee_name(tcx, func, fn_span)).unwrap_or_else(|| "this call".to_owned())
}

/// Whether a call's callee is one of the standard library's panic entry
/// points: a function of `core::panicking` or `std::panicking` (what
/// `panic!`, `assert!`, `unreachable!`, `todo!` call), or `std::rt::begin_panic`.
/// Such a call starts unwinding; it neither returns nor ends the program.
pub(crate) fn starts_panic<'tcx>(tcx: TyCtxt<'tcx>, func: &rustc_middle::mir::Operand<'tcx>) -> bool {
    let Some((def_id, _)) = func.const_fn_def() else { return false };
    if tcx.lang_items().begin_panic_fn() == Some(def_id) { return true; }
    let parent = tcx.parent(def_id);
    matches!(tcx.def_kind(parent), rustc_hir::def::DefKind::Mod)
        && matches!(tcx.def_path_str(parent).as_str(), "core::panicking" | "std::panicking")
}

/// Whether a never-returning call at the end of `bb` is reached only through
/// a branch whose other way goes on along the call's own row, so that the
/// row also goes on normally and the call's cleanup is a "might panic
/// here" note (D41), not the row's only way on: `Some("panics")` when the
/// branch is decided inside the same macro invocation as the call
/// (`assert!(c)` expands to `if !c { panic(..) }`: the student wrote the
/// check, not a panic path), `Some("runs")` when a branch the student
/// wrote decides it on the call's row (`if d { panic!("no"); }` on one
/// line, G3). `None`: the call is on a path of its own (a `panic!` in an
/// arm on its own rows, c9_06), or not decided by a branch at all.
pub(crate) fn panic_decided_on_its_row(tcx: TyCtxt<'_>, body: &Body<'_>, bb: rustc_middle::mir::BasicBlock) -> Option<&'static str> {
    let outer = |mut span: rustc_span::Span| {
        while span.from_expansion() { span = span.ctxt().outer_expn_data().call_site; }
        span
    };
    let TerminatorKind::Call { fn_span, .. } = &body[bb].terminator().kind else { return None };
    let site = outer(*fn_span);
    let line = |span: rustc_span::Span| tcx.row_of(span).0;
    // (Whether `bb` is reachable from `from`.)
    let reaches = |from: rustc_middle::mir::BasicBlock| {
        let mut seen = BTreeSet::new();
        let mut work = vec![from];
        while let Some(b) = work.pop() {
            if b == bb { return true; }
            if seen.insert(b) { work.extend(crate::facts::graph::borrow_edges(body[b].terminator())); }
        }
        false
    };
    let doms = body.basic_blocks.dominators();
    let mut block = bb;
    while let Some(up) = doms.immediate_dominator(block) {
        // (The branch that decides the call: one of its ways on doesn't
        // reach it. `assert!`'s condition keeps its written span, inside
        // the invocation.)
        if matches!(body[up].terminator().kind, TerminatorKind::SwitchInt { .. })
            && crate::facts::graph::borrow_edges(body[up].terminator()).any(|s| !reaches(s)) {
            let decided = outer(body[up].terminator().source_info.span);
            return if fn_span.from_expansion() && site.contains(decided) { Some("panics") }
                else if line(decided) == line(site) { Some("runs") }
                else { None };
        }
        block = up;
    }
    None
}

/// An overloaded operator's method as written in operator syntax
/// (`s1 + &s2` calls `Add::add`).
/// The symbol of an operator trait's method, comparisons included.
pub(crate) fn operator_symbol_of(method: &str) -> Option<&'static str> {
    match method {
        "eq" => Some("=="), "ne" => Some("!="), "lt" => Some("<"), "le" => Some("<="), "gt" => Some(">"), "ge" => Some(">="),
        "deref" | "deref_mut" => Some("*"),
        other => operator_symbol(other),
    }
}

pub(crate) fn operator_symbol(method: &str) -> Option<&'static str> {
    Some(match method {
        "add" => "+", "sub" => "-", "mul" => "*", "div" => "/", "rem" => "%",
        "bitand" => "&", "bitor" => "|", "bitxor" => "^", "shl" => "<<", "shr" => ">>",
        "add_assign" => "+=", "sub_assign" => "-=", "mul_assign" => "*=", "div_assign" => "/=",
        "rem_assign" => "%=", "neg" => "-", "not" => "!", "index" | "index_mut" => "[]",
        _ => return None,
    })
}

/// The callee text of a written call: everything before its argument list,
/// minus a method call's receiver and any turbofish. (A parenthesized
/// call's span can include its parentheses, `(String::from("ab"))`.)
pub(crate) fn written_callee(call: &str) -> Option<String> {
    let call = call.trim_start_matches(|c: char| c == '(' || c.is_whitespace());
    let head = call.split('(').next()?.trim();
    let head = without_generic_args(head);
    let head = head.as_str();
    let name = match head.rfind('.') { Some(dot) => &head[dot + 1..], None => head };
    (!name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')).then(|| name.to_owned())
}

/// A model effect as the clause-coverage census keys it (the same kind
/// names as `annotations::EffectKind`, without mutability).
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ModelEffect {
    pub place: String,
    pub kind: &'static str,
    pub row: usize,
    pub hir: String,
    pub ancestors: Vec<String>,
}

/// The places a statement's right-hand side uses, with how: moved,
/// copied, or lent by a borrow.
pub(crate) fn statement_effects<'tcx>(rvalue: &Rvalue<'tcx>) -> Vec<(Place<'tcx>, &'static str)> {
    use rustc_middle::mir::Operand;
    let mut out = Vec::new();
    let mut operand = |op: &Operand<'tcx>| match op {
        Operand::Move(p) => out.push((*p, "Move")),
        Operand::Copy(p) => out.push((*p, "Copy")),
        _ => {}
    };
    match rvalue {
        Rvalue::Use(op) | Rvalue::Cast(_, op, _) | Rvalue::UnaryOp(_, op) | Rvalue::Repeat(op, _) => operand(op),
        Rvalue::BinaryOp(_, ops) => { operand(&ops.0); operand(&ops.1); }
        Rvalue::Aggregate(_, ops) => ops.iter().for_each(operand),
        Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) => out.push((*p, "Lend")),
        _ => {}
    }
    out
}

/// The drawn columns a MIR place is part of: the deepest projected column
/// containing it (`t.a`) and its variable (`t`), or a synthetic
/// temporary's column. A place behind a reference (`*r`) is drawn on the
/// reference's column, as the walk draws it.
pub(crate) fn place_columns<'tcx>(
    tcx: TyCtxt<'tcx>, facts: &BodyFacts, synthetic: &BTreeSet<Local>, statics: &BTreeMap<Local, rustc_hir::def_id::DefId>, place: Place<'tcx>,
) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(&def) = statics.get(&place.local).filter(|_| !place.projection.is_empty()) {
        out.push(tcx.def_path_str(def));
    } else if let Some(root) = facts.bindings.locals.get(&place.local) {
        let slot = PlaceId::new(tcx, place);
        let deepest = facts.projected_columns.iter().filter(|(p, _)| p.contains(&slot))
            .map(|(p, column)| (p.projection.len(), column))
            .max_by_key(|(len, _)| *len);
        if let Some((_, column)) = deepest { out.push(column.clone()); }
        out.push(root.clone());
    } else if synthetic.contains(&place.local) {
        out.push(synthetic_name(&PlaceId::new(tcx, place)));
    }
    out.dedup();
    out
}

/// What a store through the reference `local` changes: the places its
/// loans borrow, on their drawn columns (the deepest one and its variable).
/// Uses flow-sensitive reference targets at `at` when known so lifetime
/// unification with unrelated references (e.g. `*slot = next` after
/// `let kept = &mut **slot`) does not attribute writes to disjoint targets.
pub(crate) fn written_through<'tcx>(
    tcx: TyCtxt<'tcx>,
    facts: &BodyFacts,
    flow: &ModelFlow<'_, 'tcx>,
    local: Local,
    at: rustc_middle::mir::Location,
) -> Vec<String> {
    let ref_targets = flow.at(at).reference_targets(Place::from(local), at, &facts.call_relationships);
    if ref_targets.unknown.is_empty() && !ref_targets.targets.is_empty() {
        let places: Vec<PlaceId> = ref_targets.targets.iter().map(|t| PlaceId::new(tcx, t.place)).collect();
        return lender_columns(facts, places.iter());
    }
    let lenders = facts.loans.iter().filter(|l| l.kind == FactBorrowKind::Mut && (l.holders.contains(&PlaceId::local(local)) || l.direct_holder.as_ref() == Some(&PlaceId::local(local))))
        .filter_map(|l| l.lender_place.as_ref());
    lender_columns(facts, lenders)
}

/// The columns that draw what a set of mutable loans borrow: each
/// lender's own column and its variable's (`self.a` and `self` for
/// `*self.a`).
pub(crate) fn lender_columns<'l>(facts: &BodyFacts, lenders: impl Iterator<Item = &'l PlaceId>) -> Vec<String> {
    let mut places = BTreeSet::new();
    for lender in lenders {
        if let Some(column) = facts.drawn_column(lender) { places.insert(column.place.clone()); }
        let root = PlaceId::local(lender.local);
        if facts.bindings.columns.contains(&root) { places.insert(root); }
    }
    let mut words: Vec<_> = places.iter().filter_map(|p| facts.drawn_column(p).map(|c| c.name.clone())).collect();
    words.sort();
    words.dedup();
    words
}

/// `OwnerWrite`: a store through `lhs` (`*_t = ..`) where `_t` is no
/// variable, by the mutable loans every value `_t` holds here carries
/// (following calls whose signature ties the result to the borrow:
/// `get_mut`, `unwrap`, `index_mut`) and the drop elaboration of `*_t`.
fn owner_write<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    lhs: Place<'tcx>, at: rustc_middle::mir::Location, row: usize) -> Option<OwnerWrite> {
    let reference = Place::from(lhs.local);
    let lenders: Vec<&PlaceId> = facts.loans.iter().filter(|l| l.kind == FactBorrowKind::Mut)
        .filter(|l| l.issue.is_some_and(|issue| flow.flow.always_carries(reference, at, issue, super::flow::Stop::Contents)))
        .filter_map(|l| l.lender_place.as_ref()).collect();
    let columns = lender_columns(facts, lenders.into_iter());
    if columns.is_empty() { return None; }
    let id = body.location_to_hir_id(at);
    let (lhs_span, update, rhs) = std::iter::once(id).chain(tcx.hir_parent_id_iter(id)).find_map(|id| {
        let rustc_hir::Node::Expr(expr) = tcx.hir_node(id) else { return None };
        match expr.kind {
            rustc_hir::ExprKind::AssignOp(_, l, _) => Some((l.span, true, None)),
            rustc_hir::ExprKind::Assign(l, r, _) => Some((l.span, false, Some(r))),
            _ => None,
        }
    })?;
    // (tr2: the replacement as written: a call's result by its callee, a
    // variable by its name.)
    let snippet = |span: rustc_span::Span| (!span.from_expansion()).then(|| tcx.sess.source_map().span_to_snippet(span).ok()).flatten()
        .map(|s| crate::utils::one_line(&s));
    let value = rhs.and_then(|r| match r.kind {
        rustc_hir::ExprKind::Call(func, _) => snippet(func.span).map(|f| format!("the value {f} returns")),
        rustc_hir::ExprKind::MethodCall(seg, ..) => Some(format!("the value {} returns", seg.ident)),
        rustc_hir::ExprKind::Path(rustc_hir::QPath::Resolved(None, path)) if matches!(path.res, rustc_hir::def::Res::Local(_)) => snippet(r.span),
        _ => None,
    });
    // (cx-rv3-lfC: else the place the stored value comes from, by MIR, a
    // copy or a move of a named place: `*z` for `v[0] = *z`.)
    let stored = || {
        let Some(StatementKind::Assign(a)) = body[at.block].statements.get(at.statement_index).map(|st| &st.kind) else { return None };
        let Rvalue::Use(op) = &a.1 else { return None };
        let stop: BTreeSet<Local> = facts.bindings.locals.keys().copied().collect();
        let traced = flow.flow.value(op.place()?, at, super::flow::Stop::At(&stop)).definite()?.clone();
        let super::flow::Origin::Place(source) = traced.origin else { return None };
        let copied = traced.copied || matches!(op, rustc_middle::mir::Operand::Copy(_));
        let label = payload_label(tcx, body, facts, source).or_else(|| record_place_words(tcx, body, facts, source))?;
        Some(if copied { format!("a copy of {label}") } else { label })
    };
    let value = value.or_else(stored);
    if lhs_span.from_expansion() { return None; }
    let place = crate::utils::one_line(&tcx.sess.source_map().span_to_snippet(lhs_span).ok()?);
    let ty = lhs.ty(body, tcx).ty;
    let drops_old = tcx.erase_and_anonymize_regions(ty).needs_drop(tcx, body.typing_env(tcx)) && body.basic_blocks.iter().any(|bb| {
        !bb.is_cleanup && matches!(bb.terminator().kind, TerminatorKind::Drop { place, target, .. }
            if super::places::same_place(place, lhs) && super::places::replacement_store(body, place, target) == Some(at))
    });
    let indexed = flow.flow.value(reference, at, super::flow::Stop::Contents).definite()
        .and_then(|v| v.origin.call()).is_some_and(|call| matches!(&body[call.block].terminator().kind,
            TerminatorKind::Call { func, .. } if func.const_fn_def().is_some_and(|(def, _)|
                tcx.trait_of_assoc(def).is_some_and(|t| tcx.is_lang_item(t, rustc_hir::LangItem::IndexMut)))));
    let through_stored_ref = lhs.projection.iter().skip(1).any(|p| matches!(p, rustc_middle::mir::ProjectionElem::Deref));
    let resource = tcx.erase_and_anonymize_regions(ty).needs_drop(tcx, body.typing_env(tcx));
    Some(OwnerWrite { row, at, columns, place, drops_old, update, indexed, value, through_stored_ref, resource })
}

/// One body's indexes for the attachment rules.
#[derive(Default)]
pub(crate) struct AttachCtx {
    pub records: Vec<EffectRec>,
    pub by_location: BTreeMap<rustc_middle::mir::Location, Vec<usize>>,
    drops: BTreeMap<usize, Vec<(String, Option<Local>, DropEffect)>>,
    reassignments: BTreeMap<usize, BTreeSet<String>>,
    /// Stores into a part of a column's local (`grid[1][0] = 7`, `*p = 2`,
    /// `b.f = 1.5`): per sample, the column and the part as written.
    part_assignments: BTreeMap<usize, BTreeMap<String, String>>,
    /// Locals each location stores into (an assignment, a call's return).
    pub writes: BTreeMap<rustc_middle::mir::Location, BTreeSet<Local>>,
    /// M0: every effect's identity, its edge and its MIR order.
    pub ids: Vec<(EffectId, EdgeKind, (usize, usize, u8))>,
    /// M0: per sample, the effects on each place there (`ids` indices).
    pub sample_ids: BTreeMap<usize, Vec<(String, Option<Local>, usize)>>,
}

/// lfM (R2): a loan of the data behind a reference (`&mut *r`, made
/// through the loans r held) whose end at `row` releases nothing: every
/// loan it was made through is still held, after `row`, by every holder
/// of the reborrow. Its end is where the reference's storage ends, not a
/// release a student could use.
///
/// NC3 (vfix2): so is the kill of any loan of a place reached through a
/// reference local (`slot = &mut node.left`, a loan of `(*node).left`) at
/// that local's `StorageDead` (node goes out of scope at the end of the
/// pass), where a holder borrowck names for the loan there reads its
/// reference after the edge (`*slot = …` after the loop). Borrowck kills
/// the loan because nothing can reach `(*node).left` through node any
/// more; the holder's reference is untouched and stays valid through the
/// borrow it was made from, so neither its borrow nor anything the student
/// can use ends there ("slot's mutable borrow ends" would be false).
#[expect(clippy::too_many_arguments, reason = "the kill's MIR context")]
fn reborrow_kill<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, ev: &Ev,
    loan: usize, exec_order: &exec::ExecOrder, live: &mut super::liveness::Liveness<'_, 'tcx>) -> bool {
    let Some(info) = facts.loans.iter().find(|l| l.loan == loan) else { return false };
    if base_dies_holder_keeps(tcx, body, bwf, facts, ev, info, live) { return true; }
    let Some(reference) = info.lender.strip_prefix('*') else { return false };
    if info.made_through.is_empty() || info.holders.is_empty() { return false; }
    // (Only the kill at the reference's own `StorageDead`: an end where the
    // reference is assigned, `slice = &mut slice[1..]`, or where the
    // reborrow's holder stops, `old = &*r; …; println!("{old}")`, is a real
    // end.)
    let at = ev.occurrence.at;
    let storage_dead = body.basic_blocks.get(at.block).and_then(|d| d.statements.get(at.statement_index))
        .is_some_and(|st| matches!(st.kind, StatementKind::StorageDead(l) if facts.bindings.locals.get(&l).is_some_and(|n| n == reference)));
    if !storage_dead { return false; }
    // (And the base loan's own ends (not a holder's stop, `HoldEnd`), all
    // after `at` in execution order, are the reborrow's holders': v's last
    // use ends the `&mut a` it keeps. A reborrow whose holder stops at `at`,
    // `let r3 = &m[..]; *m = String::from(r3);`, ends there: m's loan goes on
    // for m, not for r3.)
    let base_ends = |base: usize| facts.rows.iter().flat_map(|r| r.facts.iter())
        .filter_map(move |e| match &e.fact {
            Fact::BorrowEnd { loan, .. } if *loan == base => Some((e.occurrence.at, &e.end_places)),
            _ => None,
        });
    info.made_through.iter().all(|base| facts.loans.iter().find(|l| l.loan == *base).is_some_and(|b|
        info.holders.iter().all(|h| b.holders.contains(h)) && !b.end_lines.is_empty())
        && base_ends(*base).next().is_some()
        && base_ends(*base).all(|(end_at, places)| exec_order.strictly_can_reach(at, end_at)
            && places.iter().any(|p| info.holders.contains(&p.id()))))
}

/// NC3's case of `reborrow_kill`: the end is at the `StorageDead` of the
/// local the loan's borrowed place is reached through (by a dereference),
/// on a normal edge, and a holder the end names (other than that local)
/// is live after the edge, by MIR liveness: it reads its reference later.
fn base_dies_holder_keeps<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts,
    ev: &Ev, info: &LoanInfo, live: &mut super::liveness::Liveness<'_, 'tcx>) -> bool {
    let Fact::BorrowEnd { holder, .. } = &ev.fact else { return false };
    let at = ev.occurrence.at;
    let (Some(successor), None) = (ev.occurrence.successor, ev.occurrence.exit) else { return false };
    let Some(StatementKind::StorageDead(base)) = body.basic_blocks.get(at.block)
        .and_then(|d| d.statements.get(at.statement_index)).map(|s| &s.kind) else { return false };
    if !borrowed_place(tcx, body, bwf, info).is_some_and(|p| p.local == *base && p.is_indirect()) { return false; }
    let named = |name: &str| holder.split('|').any(|h| h == name) || ev.end_places.iter().any(|p| p.projection.is_empty() && p.name == name);
    facts.bindings.locals.iter().any(|(&local, name)| local != *base && named(name)
        && live.read_later(local, &[], true, Some(successor)))
}

/// One effect per place, kind and row: the coverage census keys an
/// annotation to the effects on a row, and two copies of one would make
/// its key ambiguous.
fn push_effect(effects: &mut Vec<ModelEffect>, effect: ModelEffect) {
    if !effects.iter().any(|e| e.place == effect.place && e.kind == effect.kind && e.row == effect.row) {
        effects.push(effect);
    }
}

fn hir_label(hir: rustc_hir::HirId) -> String {
    format!("{}:{}", hir.owner.def_id.local_def_index.as_u32(), hir.local_id.as_u32())
}

/// The roles a fact gives its places, in the coverage census's kinds, on
/// the columns that draw them (`items` for `items[_]`, `r` for `*r`).
fn roles(facts: &BodyFacts, ev: &Ev) -> Vec<(String, &'static str)> {
    let mut slots = Vec::new();
    let role = match ev.fact {
        Fact::Init { .. } => "Init", Fact::Move { .. } => "Move", Fact::Copy { .. } => "Copy",
        Fact::Borrow { .. } => "Lend", Fact::BorrowEnd { .. } => "Release",
        Fact::HoldEnd { .. } => "HolderEnd", Fact::Repoint { .. } => "Borrow",
        Fact::Drop { .. } => "Drop", Fact::ScopeEnd { .. } => "ScopeEnd",
        Fact::TempDrop { .. } => "TempDrop",
    };
    if let Some(place) = &ev.place { slots.push((place.clone(), role)); }
    match ev.fact {
        Fact::Move { .. } | Fact::Copy { .. } => {
            if let Some(place) = &ev.destination { slots.push((place.clone(), "Init")); }
        }
        Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } => {
            if let Some(place) = facts.loans.iter().find(|l| l.loan == loan).and_then(|l| l.lender_place.clone()) {
                slots.push((place, role));
            }
            slots.extend(ev.loan_holders.iter().filter(|_| ev.loan_holders.len() == 1).cloned().map(|p| (p, if role == "Lend" { "Borrow" } else { "HolderEnd" })));
        }
        Fact::HoldEnd { .. } | Fact::Repoint { .. } => slots.extend(ev.loan_holders.iter().filter(|_| ev.loan_holders.len() == 1).cloned().map(|p| (p, role))),
        _ => {},
    }
    slots.extend(ev.end_places.iter().map(|p| (p.id(), "HolderEnd")));
    let mut out = Vec::new();
    for (place, role) in slots {
        if let Some(column) = facts.drawn_column(&place) { out.push((column.name.clone(), role)); }
        if let Some(root) = facts.bindings.locals.get(&place.local) { out.push((root.clone(), role)); }
    }
    if matches!(ev.fact, Fact::TempDrop { .. }) { out.push(("(temporary)".to_owned(), role)); }
    out.sort(); out.dedup(); out
}

// ---------------------------------------------------------------------------
// The model.
// ---------------------------------------------------------------------------

/// A place's drawn state, as the row planner compares it (`DrawKey`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Drawn {
    pub init: Init,
    pub partial: bool,
    pub lent: Vec<(usize, &'static str)>,
    pub reference_live: Option<bool>,
    /// The loans its value keeps borrowed (`Cell::holds`).
    pub holds: Vec<usize>,
}

impl Drawn {
    pub(crate) fn of(cell: RowCell<'_>) -> Self {
        let (init, partial, lent, reference_live, holds) = match cell {
            Ok(cell) => (cell.init, cell.parts.is_some(), &cell.lent, cell.reference_live(), cell.holds.clone()),
            Err(cell) => (cell.init, !cell.absent.is_empty() || !cell.maybe_absent.is_empty(), &cell.lent,
                cell.reference_type.map(|_| cell.live.0 || !cell.holds.is_empty()), cell.holds.iter().copied().collect()),
        };
        // (A loan of a strict part of a reference's referent restricts that
        // part, not the reference: its stroke keeps its style, #1073. The
        // loan stays in the key, so the stroke still splits where it starts
        // or ends; `permission` doesn't count it.)
        let kind = |l: &crate::facts::schema::Lent| if !l.referent_part { l.kind.as_str() } else {
            match l.kind {
                LentKind::Shared => "part:shared",
                LentKind::Mut => "part:mut",
                LentKind::Unique => "part:unique",
                LentKind::Reserved => "part:reserved",
            }
        };
        Self { init, partial, lent: lent.iter().map(|l| (l.loan, kind(l))).collect(), reference_live, holds }
    }

    fn has_value(&self) -> bool {
        self.init.has_value()
    }

    pub(crate) fn permission(&self) -> Permission {
        Permission {
            init: self.init, partial: self.partial,
            // (A closure's unique capture, `kind == "unique"`, excludes every
            // other use as a mutable loan does: rustc's E0501.)
            shared: self.lent.iter().any(|(_, kind)| super::semantics::LoanKind::from_fact(kind) == super::semantics::LoanKind::Shared),
            reserved: self.lent.iter().any(|(_, kind)| super::semantics::LoanKind::from_fact(kind) == super::semantics::LoanKind::Reserved),
            mutable: self.lent.iter().any(|(_, kind)| super::semantics::LoanKind::from_fact(kind).exclusive()),
            reference_live: self.reference_live,
        }
    }
}

impl Permission {
    pub(crate) fn has_value(&self) -> bool {
        self.init.has_value()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EffectKind { Init, Move, Copy, Borrow, BorrowEnd, HoldEnd, Repoint, Drop, ScopeEnd, StorageDead, TempDrop, ValueTransfer }

impl EffectKind {
    fn of(fact: &Fact) -> Self {
        match fact {
            Fact::Init { .. } => Self::Init,
            Fact::Move { .. } => Self::Move,
            Fact::Copy { .. } => Self::Copy,
            Fact::Borrow { .. } => Self::Borrow,
            Fact::BorrowEnd { .. } => Self::BorrowEnd,
            Fact::HoldEnd { .. } => Self::HoldEnd,
            Fact::Repoint { .. } => Self::Repoint,
            Fact::Drop { .. } => Self::Drop,
            Fact::ScopeEnd { .. } => Self::ScopeEnd,
            Fact::TempDrop { .. } => Self::TempDrop,
        }
    }
}

/// Compiler identity of a body. Its path is retained only for the existing
/// diagnostic schema; equality and ordering use the compiler's DefId.
#[derive(Clone, Debug)]
pub struct BodyId {
    def: rustc_hir::def_id::DefId,
    label: String,
}

impl BodyId {
    pub(crate) fn new(def: rustc_hir::def_id::DefId, label: String) -> Self { Self { def, label } }

    fn key(&self) -> (u32, u32) { (self.def.krate.as_u32(), self.def.index.as_u32()) }

    /// S5: the body's def index, the prefix of its statement tags
    /// (`sites::effect_stmt`).
    pub(crate) fn def_index(&self) -> u32 { self.def.index.as_u32() }
}

impl PartialEq for BodyId {
    fn eq(&self, other: &Self) -> bool { self.def == other.def }
}
impl Eq for BodyId {}
impl PartialOrd for BodyId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}
impl Ord for BodyId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering { self.key().cmp(&other.key()) }
}
impl Serialize for BodyId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { self.label.serialize(s) }
}
impl std::fmt::Display for BodyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.label.fmt(f) }
}

/// M0 item 1: a semantic effect's identity. A source row, callee name,
/// displayed name or loan number without its body is not one: two calls
/// of one function on a row, or an init and a move of one place, differ
/// here by occurrence and slot.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct EffectId {
    /// The compiler body; its path is diagnostic text only.
    pub body: BodyId,
    /// The MIR instruction, with the exit and successor that distinguish
    /// this execution of it.
    pub occurrence: Occurrence,
    pub slot: EffectSlot,
    pub role: EffectKind,
}

/// What within an occurrence an effect acts on.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EffectSlot {
    /// A typed place of this body (its local and full projection).
    Place(PlaceId),
    /// A call's or an aggregate's operand, by index.
    Operand(usize),
    /// A call's result, on its return edge.
    Result,
    /// A loan, by its body-scoped borrowck identity.
    Loan(LoanId),
    /// No MIR occurrence names it (a parameter's value on entry, a scope
    /// end at the function's exit): the model's structural boundary.
    Structural(&'static str),
}

/// A loan's identity: rustc's borrow index in its body, or a typed
/// synthetic origin for a restriction borrowck has no loan for here.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct LoanId {
    pub body: BodyId,
    pub loan: usize,
    /// "borrowck" (a loan issued in this body), "caller" (a parameter's
    /// incoming loan), or the synthetic kind.
    pub origin: &'static str,
}

/// The edge an effect is reached by: one that runs, one only the borrow
/// checker considers (a `FalseEdge`), or unwinding.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EdgeKind { Runtime, CheckedOnly, Cleanup }

/// M0 item 2: one effect occurrence at a boundary, in MIR order, with the
/// exact cells before and after it and the edge that reaches it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct EffectOccurrence {
    pub id: EffectId,
    /// Its index in `BodyModel::effect_ids` (task A).
    pub ix: EffectIx,
    pub edge: EdgeKind,
    /// The raw sampled CFG leg (before drawing folds) the effect is on.
    pub raw_leg: Leg,
    #[serde(skip)]
    pub before: Option<CellRef>,
    #[serde(skip)]
    pub after: Option<CellRef>,
}

/// A drop's semantic subject and selected containing display column. The
/// projection and route remain distinct even when several effects share a dot.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct DropRecord {
    #[serde(skip)]
    pub static_use:bool,
    pub id: EffectId,
    pub row: usize,
    pub route: DropRoute,
    pub place: PlaceId,
    pub label: String,
    #[serde(skip)]
    pub label_phrase: Option<place_wording::PlacePhrase>,
    pub column: Option<String>,
    /// txfix19: the drawn column `column` belongs to. A Box's payload
    /// (`*b2`) has a state-table column of its own but is drawn on its
    /// Box's (`b2`): a statement about it is homed there.
    pub drawn_column: Option<String>,
    pub how: DropHow,
    pub at_reassign: bool,
    pub flag: bool,
    pub frees_box: bool,
    /// txfix4 item 2: a Box whose contents were moved out on every path to
    /// this drop: only its allocation is freed. `Some(has_allocation)`
    /// (false for a zero-sized payload, which has none).
    pub box_emptied: Option<bool>,
    pub temporary: bool,
    pub generic: bool,
    pub extended: bool,
    /// A projection covered by the containing scope end's proven outcome.
    #[serde(skip)]
    pub scope: Option<super::schema::ScopeEnd>,
    /// bkfix 16 (Book c13_06): for a temporary, the columns lent beside it,
    /// whose references MIR passes in the same aggregate or call as the
    /// temporary's own reference (`assert_eq!(v2, vec![2, 3, 4])` builds
    /// `(&v2, &temp)`): the drawing's marks for that hand-off.
    pub lent_with: Vec<String>,
    pub iterator_rest: Option<Vec<String>>,
    /// txfix13 item 4: a temporary's drop that runs before a `let`-`else`'s
    /// `else` block (`drop_before_else`): its statement doesn't end there.
    pub before_else: bool,
    /// r57k4 C2a: a temporary's drop whose code goes on where a path that
    /// never created the temporary also arrives (`temp_drop_bypassed`):
    /// the drop runs only where it was created.
    pub bypassed: bool,
}

/// r57k4 C2a: whether a path from the body's entry reaches the block the
/// temporary `local`'s drop at `at` goes on to without ever assigning
/// `local`: an earlier test of a let chain that fails skips the call that
/// creates it (`k && let Ok(s) = make()`), so the code after the drop is
/// also reached with no temporary to drop. A loop's back edge (the block
/// goes on to its head, which dominates it) is not that: the next pass's
/// head. Only paths that run: a `FalseEdge`'s imaginary target, and
/// cleanup, are not followed.
fn temp_drop_bypassed(body: &Body<'_>, at: Location, local: Local) -> bool {
    use rustc_middle::mir::START_BLOCK;
    let data = &body[at.block];
    if at.statement_index != data.statements.len() || data.is_cleanup { return false; }
    let TerminatorKind::Drop { target, .. } = data.terminator().kind else { return false };
    // (Where the drop's code goes on: its target, and the blocks that only
    // end storage and jump on from there, up to the first that does more.)
    let quiet = |b: rustc_middle::mir::BasicBlock| body[b].statements.iter().all(|s| matches!(s.kind,
        StatementKind::StorageDead(_) | StatementKind::StorageLive(_) | StatementKind::Nop | StatementKind::FakeRead(_)));
    let mut goes_on = vec![target];
    while let Some(&b) = goes_on.last() {
        match body[b].terminator().kind {
            TerminatorKind::Goto { target: next } if quiet(b) && !goes_on.contains(&next) => goes_on.push(next),
            _ => break,
        }
    }
    if goes_on.iter().any(|&b| body.basic_blocks.dominators().dominates(b, at.block)) { return false; }
    let assigns = |b: rustc_middle::mir::BasicBlock| body[b].statements.iter()
            .any(|s| matches!(&s.kind, StatementKind::Assign(a) if a.0.local == local))
        || matches!(&body[b].terminator().kind, TerminatorKind::Call { destination, .. } if destination.local == local);
    let mut seen = BTreeSet::new();
    let mut work = vec![START_BLOCK];
    while let Some(b) = work.pop() {
        if !seen.insert(b) || body[b].is_cleanup || b == at.block { continue; }
        if goes_on.contains(&b) { return true; }
        if assigns(b) { continue; }
        match &body[b].terminator().kind {
            TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => work.push(*real_target),
            _ => work.extend(crate::facts::graph::borrow_edges(body[b].terminator())),
        }
    }
    false
}

fn drop_record<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts,
    flow: &ModelFlow<'_, 'tcx>, row: usize, ev: &Ev, id: EffectId) -> Option<DropRecord> {
    use rustc_middle::ty::TypeVisitableExt;
    use super::schema::TempValue;
    let (mut how, at_reassign, temporary, extended, flag) = match &ev.fact {
        Fact::Drop { how, at_reassign, path, .. } => (*how, *at_reassign, false, false,
            facts.drop_flags.contains(&ev.occurrence.at) || facts.drop_part_flags.contains(&(ev.location, path.clone()))),
        Fact::TempDrop { remainder, extended, flag, .. } => (match remainder.value {
            TempValue::Whole => DropHow::Drops, TempValue::Remaining => DropHow::DropsRest,
            TempValue::Conditional => DropHow::DropsIfInit, TempValue::Empty => DropHow::NothingToDrop,
        }, false, true, *extended, *flag),
        _ => return None,
    };
    let EffectSlot::Place(place) = &id.slot else { return None };
    let place = place.clone();
    let typed = mir_place(tcx, body, &place)?;
    let ty = typed.ty(body, tcx).ty;
    let generic = ty.has_non_region_param();
    if !ty.needs_drop(tcx, body.typing_env(tcx)) { how = DropHow::NothingToDrop; }
    // Prefer the written place. Hidden deref temporaries resolve through the
    // shared reaching-definition service, never a new backwards tracer.
    let displayed = if facts.bindings.locals.contains_key(&typed.local) { Some(typed) }
        else { referent_place(tcx, body, flow, typed, ev.occurrence.exit.unwrap_or(ev.occurrence.at)) };
    let column = displayed.and_then(|p| column_of_place(tcx, facts, p));
    let drawn_column = displayed.and_then(|p| facts.drawn_column(&PlaceId::new(tcx, p))).map(|c| c.name.clone());
    let (label, label_phrase) = if let Fact::TempDrop { what, .. } = &ev.fact {
        let part = if place.projection.is_empty() { "" } else { "an initialized part of " };
        let p = place_wording::PlacePhrase::lead(format!("{part}the temporary created by "), temporary_source_phrase(what));
        (p.to_plain(), Some(p))
    } else {
        let phrase = displayed.and_then(|p| payload_phrase(tcx, body, facts, p));
        let lbl = phrase.as_ref().map(place_wording::PlacePhrase::to_plain)
            .or_else(|| displayed.and_then(|p| resolved_place_label(tcx, body, facts, p).map(|p| p.0)))?;
        (lbl, phrase)
    };
    // An owned payload's conservative fact may survive after refinement
    // proves its containing enum empty. Dereferencing a reference is not an
    // owned subplace, so the reference's storage end cannot discharge it.
    let scope = column.as_ref().filter(|_| !temporary && ev.drop_route != DropRoute::Unwind)
        .and_then(|column| {
            let displayed = displayed?;
            if displayed.projection.iter().any(|p| matches!(p, ProjectionElem::Deref))
                && body.local_decls[displayed.local].ty.is_ref() { return None; }
            let candidates: Vec<_> = facts.scope_ends.for_place(displayed.local, column).iter()
                .filter(|end| end.effect_locations.contains(&ev.occurrence.at)).collect();
            let mut exact = candidates.iter().copied().filter(|end|
                    end.inputs.iter().any(|input| match input {
                        super::schema::ScopeInput::Normal { effect, .. } => ev.occurrence.exit.is_none() && effect.at == ev.occurrence.at,
                        super::schema::ScopeInput::Exit(SegmentPoint::Before(at) | SegmentPoint::After(at)) => ev.occurrence.exit == Some(*at),
                        super::schema::ScopeInput::Exit(SegmentPoint::Edge { from, to }) => ev.occurrence.exit == Some(*from) && ev.occurrence.successor == Some(*to),
                        _ => false,
                    }));
            // A shared destructor can have several path-specific scope
            // inputs. Select an exact input, or the sole scope occurrence
            // of this destructor; never choose the first of several exits.
            exact.next().filter(|_| exact.next().is_none())
                .or_else(|| (candidates.len() == 1).then(|| candidates[0])).cloned()
        });
    if scope.as_ref().is_some_and(|end| !end.effect.runs()) { how = DropHow::NothingToDrop; }
    let lent_with = if temporary && column.is_none() { lent_beside(tcx, body, facts, typed.local) } else { Vec::new() };
    let iterator_rest = match &ev.fact {
        Fact::TempDrop { iterator_rest, .. } => iterator_rest.clone(),
        _ => None,
    };
    let box_emptied = match &ev.fact {
        Fact::Drop { path, .. } if ty.is_box() && how == DropHow::DropsRest
            && facts.emptied_box_drops.contains(&(ev.occurrence, path.clone())) => Some(super::body::box_allocates(tcx, body.typing_env(tcx), ty)),
        _ => None,
    };
    let before_else = temporary && ev.drop_route != DropRoute::Unwind && drop_before_else(tcx, body, ev.location,
        facts.temporary(typed.local).and_then(|t| t.extension.as_ref()).map(|e| e.initializer));
    let extended = extended && !before_else;
    let bypassed = temporary && ev.drop_route != DropRoute::Unwind && ev.occurrence.exit.is_none()
        && temp_drop_bypassed(body, ev.location, typed.local);
    let static_use=id.occurrence.exit.is_none() && id.occurrence.successor.is_none()
        && facts.checked_drops.contains(&(id.occurrence.at,place.clone()));
    Some(DropRecord { static_use,id, row, route: ev.drop_route, place, label, label_phrase, column, drawn_column, how, at_reassign,
        flag, frees_box: ty.is_box() && how != DropHow::NothingToDrop, box_emptied, temporary, generic, extended, scope, lent_with, iterator_rest, before_else, bypassed })
}

/// txfix13 item 4: whether the drop at `at` runs before the `else` block of
/// the `let`-`else` statement it belongs to (a scrutinee temporary on the
/// path whose pattern doesn't match: rustc drops it before the block runs,
/// and the block diverges, so the statement never ends on that path). The
/// first code its path reaches by MIR's normal successors, past code of the
/// statement itself, is in that `else` block (HIR's `LetStmt::els`).
fn drop_before_else<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: Location, initializer: Option<rustc_hir::HirId>) -> bool {
    use rustc_hir::intravisit::{self, Visitor};
    struct LetElses(Vec<(rustc_span::Span, rustc_span::Span)>);
    impl<'tcx> Visitor<'tcx> for LetElses {
        fn visit_stmt(&mut self, s: &'tcx rustc_hir::Stmt<'tcx>) {
            if let rustc_hir::StmtKind::Let(l) = s.kind { if let Some(els) = l.els { self.0.push((s.span, els.span)); } }
            intravisit::walk_stmt(self, s);
        }
    }
    let Some(def) = body.source.def_id().as_local() else { return false };
    if !crate::portable::has_body(tcx, def) { return false; }
    let mut lets = LetElses(Vec::new());
    lets.visit_body(tcx.hir_body_owned_by(def));
    // An extended temporary's failure and success drops can both
    // carry the enclosing block's closing span. Use the region scope's
    // initializer to find its statement, then follow the drop's CFG edge.
    let span = initializer.map_or_else(|| body.source_info(at).span, |id| tcx.hir_span(id));
    let Some(&(stmt, els)) = lets.0.iter().filter(|(stmt, _)| span.find_ancestor_inside(*stmt).is_some())
        .min_by_key(|(stmt, _)| stmt.hi() - stmt.lo()) else { return false };
    if span.find_ancestor_inside(els).is_some() { return false; }
    // (Code that moves nothing and names no source, storage markers and
    // jumps, is passed over.)
    let quiet = |l: Location| match body[l.block].statements.get(l.statement_index) {
        Some(st) => matches!(st.kind, StatementKind::StorageLive(_) | StatementKind::StorageDead(_) | StatementKind::Nop
            | StatementKind::FakeRead(_) | StatementKind::PlaceMention(_) | StatementKind::AscribeUserType(..) | StatementKind::Coverage(_)),
        None => matches!(body[l.block].terminator().kind, TerminatorKind::Goto { .. } | TerminatorKind::FalseEdge { .. } | TerminatorKind::FalseUnwind { .. }),
    };
    let next = |l: Location| -> Vec<Location> {
        if l.statement_index < body[l.block].statements.len() { return vec![l.successor_within_block()]; }
        crate::facts::graph::View::CheckedNormal.successors(body, l.block).into_iter()
            .map(|bb| Location { block: bb, statement_index: 0 }).collect()
    };
    let mut seen = BTreeSet::new();
    let mut work = next(at);
    let mut reaches = false;
    while let Some(l) = work.pop() {
        if !seen.insert(l) { continue; }
        let s = body.source_info(l).span;
        if !quiet(l) {
            if s.find_ancestor_inside(els).is_some() { reaches = true; continue; }
            // (Past the statement: its end, on this path.)
            if s.find_ancestor_inside(stmt).is_none() { return false; }
        }
        work.extend(next(l));
    }
    reaches
}

/// The columns whose references are operands of the same aggregate or call
/// as a reference to `temp` (each reference a local assigned `&place`).
fn lent_beside<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, temp: rustc_middle::mir::Local) -> Vec<String> {
    let mut refs: BTreeMap<rustc_middle::mir::Local, Place<'tcx>> = BTreeMap::new();
    for data in body.basic_blocks.iter() {
        for st in &data.statements {
            if let StatementKind::Assign(a) = &st.kind {
                if let (Some(r), Rvalue::Ref(_, _, place)) = (a.0.as_local(), &a.1) { refs.insert(r, *place); }
            }
        }
    }
    let of = |op: &rustc_middle::mir::Operand<'tcx>| op.place().and_then(|p| p.as_local()).and_then(|l| refs.get(&l).copied());
    let mut groups: Vec<Vec<Place<'tcx>>> = Vec::new();
    for data in body.basic_blocks.iter() {
        for st in &data.statements {
            if let StatementKind::Assign(a) = &st.kind {
                if let Rvalue::Aggregate(_, ops) = &a.1 { groups.push(ops.iter().filter_map(of).collect()); }
            }
        }
        if let TerminatorKind::Call { args, .. } = &data.terminator().kind {
            groups.push(args.iter().filter_map(|a| of(&a.node)).collect());
        }
    }
    let mut out = Vec::new();
    for group in groups.iter().filter(|g| g.iter().any(|p| p.local == temp && p.projection.is_empty())) {
        for p in group.iter().filter(|p| p.local != temp) {
            if let Some(column) = column_of_place(tcx, facts, *p) { if !out.contains(&column) { out.push(column); } }
        }
    }
    out
}

/// D25 (cx-rv3-lfC): temporaries one row makes from the same expression,
/// `moved(&mut vec![String::new()], &mut vec![String::new()])`, are
/// different values; each drop names its temporary by its place in
/// evaluation order, which MIR gives: a creation that dominates another
/// runs first. (Where the creations aren't so ordered, nothing changes.)
fn tell_temporaries_apart(body: &Body<'_>, facts: &BodyFacts, drops: &mut [DropRecord]) {
    const LEAD: &str = "the temporary created by ";
    const ORDINALS: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
    let doms = body.basic_blocks.dominators();
    let created = |local: Local| facts.temps.iter().find(|t| t.local == local).and_then(|t| t.created_at.first().copied());
    let runs_before = |a: rustc_middle::mir::Location, b: rustc_middle::mir::Location|
        if a.block == b.block { a.statement_index < b.statement_index } else { doms.dominates(a.block, b.block) };
    let mut groups: BTreeMap<(usize, String), BTreeSet<Local>> = BTreeMap::new();
    for d in drops.iter().filter(|d| d.temporary && d.label.contains(LEAD)) {
        groups.entry((d.row, d.label.clone())).or_default().insert(d.place.local);
    }
    for ((row, label), locals) in groups.into_iter().filter(|(_, locals)| locals.len() > 1 && locals.len() <= ORDINALS.len()) {
        let Some(mut order) = locals.iter().map(|&l| created(l).map(|at| (l, at))).collect::<Option<Vec<_>>>() else { continue };
        order.sort_by(|a, b| if runs_before(a.1, b.1) { std::cmp::Ordering::Less } else { std::cmp::Ordering::Greater });
        if !order.windows(2).all(|w| runs_before(w[0].1, w[1].1)) { continue; }
        let Some((part, what)) = label.split_once(LEAD) else { continue };
        let n = order.len();
        for (k, (local, _)) in order.iter().enumerate() {
            let what_phrase = what.strip_prefix("the for loop over ").map_or_else(
                || place_wording::PlacePhrase::code(what),
                |iter| place_wording::PlacePhrase::for_loop_over(place_wording::PlacePhrase::code(iter)),
            );
            let phrase = place_wording::PlacePhrase::lead(format!("{part}the {} of the {n} temporaries created by ", ORDINALS[k]), what_phrase);
            let named = phrase.to_plain();
            for d in drops.iter_mut().filter(|d| d.temporary && d.row == row && d.label == label && d.place.local == *local) {
                d.label = named.clone();
                d.label_phrase = Some(phrase.clone());
            }
        }
    }
}

/// S2: the construct a `let` binding's initializer is (`let s = if …`,
/// `let s = 'b: { … }`, `let s = loop { … }`, anything else), which says
/// where the binding gets the value MIR stores before it exists.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum LetInit { Branch, Block, Loop, Expr }

/// S2: where a `let` binding with an initializer comes into existence: its
/// completed binding occurrence, rustc's ForLet read of the new binding
/// (after the initializer has run), drawn on the row where the initializer
/// ends. MIR can store the initializer's value into the binding's slot
/// before then (an arm's or a block's value, a `break` value); the binding
/// isn't in scope there (E0425), so such a store only stages its value.
/// A binding of a destructuring pattern (`let (a, b) = if …`) comes into
/// existence at its own binding store, where MIR matches the pattern
/// against the initializer's value (`LetPattern`).
#[derive(Clone, Debug)]
pub(crate) struct BindingCompletion {
    pub reads: Vec<rustc_middle::mir::Location>,
    pub row: usize,
    pub init: LetInit,
    /// The destructuring pattern the binding is one of (`LetBindings::patterns`).
    pub pattern: Option<LetPattern>,
    /// The MIR of the initializer expression itself (its span's): a value
    /// it makes in one step (a call, a closure, a struct literal) is made
    /// as the `let` finishes, and stages nothing.
    pub whole: BTreeSet<rustc_middle::mir::Location>,
    /// The branches inside the initializer (not the initializer itself):
    /// their joins join the arms' values, not yet the binding's.
    pub inner: BTreeSet<BranchId>,
}

/// S2: a store into a `let` binding's slot before the binding exists: the
/// value becomes the binding's at `row`, where its `let` finishes. With a
/// destructuring pattern, the value is the pattern's: its bindings get
/// their values from it there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct StagedBinding {
    pub row: usize,
    #[serde(skip)]
    pub at: Option<rustc_middle::mir::Location>,
    pub init: LetInit,
    pub pattern: Option<LetPattern>,
}

/// A destructuring `let` pattern (`let (a, b) = …`, `let P { x, y } = …`),
/// by its index in `LetBindings::patterns` (`BodyModel::let_patterns`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct LetPattern(pub usize);

/// Where each `let` binding with an initializer exists (from rustc's ForLet
/// read of the new binding on, until its storage ends: per local, the
/// reachable statement ranges of each block, first and last), and where it
/// comes into existence.
#[derive(Default)]
pub(crate) struct LetBindings {
    pub reads: BTreeMap<Local, Vec<(rustc_middle::mir::BasicBlock, usize, usize)>>,
    pub completions: BTreeMap<Local, BindingCompletion>,
    /// Each destructuring pattern's bindings, in pattern order.
    pub patterns: Vec<Vec<String>>,
    /// A destructuring pattern's value: the MIR temporary its initializer
    /// stores into and its binding stores take apart (`_8` of `_6 = move
    /// (_8.0)`), with one of the pattern's bindings.
    pub slots: BTreeMap<Local, Local>,
    /// The MIR of each destructuring pattern itself (its binding stores),
    /// which runs after the initializer: drawn on the row where the `let`
    /// finishes, not on the pattern's.
    pub pattern_rows: BTreeMap<rustc_middle::mir::Location, usize>,
}

impl LetBindings {
    /// Whether the binding `local` exists at `at` (`false` for a local no
    /// `let` with an initializer binds).
    pub(crate) fn exists(&self, local: Local, at: rustc_middle::mir::Location) -> bool {
        self.reads.get(&local).is_some_and(|ranges| ranges.iter()
            .any(|&(bb, first, last)| bb == at.block && first <= at.statement_index && at.statement_index <= last))
    }

    /// A store into `local`'s slot at `at`, drawn on `row`, before its `let`
    /// finishes on a later row: it stages the binding's value.
    /// (A store into a destructuring pattern's value, `slots`, stages the
    /// pattern's bindings' values.)
    pub(crate) fn staged(&self, local: Local, at: rustc_middle::mir::Location, row: usize) -> Option<StagedBinding> {
        let binding = self.slots.get(&local).copied().unwrap_or(local);
        let done = self.completions.get(&binding)?;
        (row < done.row && !self.exists(binding, at) && !done.whole.contains(&at))
            .then_some(StagedBinding { row: done.row, at: done.reads.first().copied(), init: done.init, pattern: done.pattern })
    }
}

/// The drop attached to this exact MIR sample. Permission changes cannot
/// distinguish a replacement from cleanup on an exit edge.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct DropEffect {
    pub how: DropHow,
    pub at_reassign: bool,
    /// Drop elaboration guards this whole value or this particular field.
    pub flag: bool,
    pub occurrence: Occurrence,
    pub place: Option<PlaceId>,
    pub route: DropRoute,
}

/// A point on one place's leg where a dot belongs: its drawn state changes,
/// or a fact effect acts on the place there.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ModelBoundary {
    /// Exact MIR sample, including its CFG edge; None for structural marks.
    pub sample: Option<usize>,
    /// The loan-end occurrences sampled here (`BodyModel::ends`), in MIR
    /// order. Every place at the sample shares them; its role in each (a
    /// holder, the lender, neither) is the occurrence's.
    pub ends: Vec<usize>,
    /// txp2: of `ends`, those a lender column states only because its place
    /// contains the borrowed one (a call's own borrow of `b.age`, of `(*p).a`,
    /// of `*rows`, `attach_ends_and_boundary_effects`): stated on the
    /// deepest drawn column, and never as this column's own lend.
    pub lender_ends: Vec<usize>,
    /// txp2: its end effect is there only for `lender_ends`: the mark
    /// states those ends alone, as before the other ends it carries.
    pub lender_effect: bool,
    /// Actual last-read occurrences whose value ends later (D12).
    pub last_uses: Vec<usize>,
    pub row: usize,
    pub leg: Leg,
    pub changed: bool,
    pub selection: Selection,
    /// The attachment rule that made a changed sample an effect, if no fact
    /// sits on it directly.
    pub attachment: Option<Attachment>,
    /// The MIR location of the sample's effect, when it has one.
    #[serde(skip)]
    pub at: Option<rustc_middle::mir::Location>,
    pub effects: BTreeSet<EffectKind>,
    pub drops: Vec<DropEffect>,
    /// An actual Init(reassign) fact for this column at this compiler sample.
    pub reassigned_value: bool,
    /// The part of the place an Init(reassign) fact at this compiler sample
    /// stores into (`grid[_][_]`, `*p`, `b.f`), when it isn't the whole place.
    pub assigned_part: Option<String>,
    /// An exit (or a storage end) on a path where the place's `let` hasn't
    /// finished (no read of the completed binding reaches it): the leg ends
    /// here, but the binding doesn't exist on this path, so it has no scope
    /// to leave.
    pub unbound: bool,
    /// S2: the boundary's effect stores into the place's slot before its
    /// `let` finishes (`LetBindings::staged`): the value it stores is the
    /// initializer's, not yet the binding's.
    pub staged: Option<StagedBinding>,
    /// S2: the place's binding comes into existence here, at its completed
    /// binding occurrence (`BindingCompletion`).
    pub binds: Option<LetInit>,
    /// The leg structure the MIR sample sits on (arm entry, exit route, …),
    /// or the structural boundary (fork, join, fn entry and exit, cleanup).
    pub structure: &'static str,
    /// The boundary's path as typed arms, outer first (`leg` is its label).
    pub arms: Vec<ArmId>,
    /// The MIR sample point it sits on: a point at a location, or an edge
    /// (which keeps its own display row, `arm_entry_row`).
    #[serde(serialize_with = "debug_opt")]
    pub point: Option<SegmentPoint>,
    /// Its place among the boundaries of its row and leg, in MIR order
    /// (distinct effects on one source row keep their order).
    pub rank: usize,
    /// A fork's or join's branch (`BranchId`'s key).
    pub branch: Option<BranchId>,
    /// A path end (`fn_exit`): how control leaves there.
    pub route: Option<Route>,
    /// The loans the facts at the boundary's occurrence issue or end on
    /// this place.
    pub loans: BTreeSet<usize>,
    /// M0: every effect occurrence on this boundary, in MIR order. `effects`
    /// is their summary; lifecycle prose reads these.
    pub occurrences: Vec<EffectOccurrence>,
    /// M0 (W1): the boundary's MIR store writes a place that strictly
    /// contains this column's (`o.inner = other;` for `o.inner.r`), with no
    /// dereference: the column gets its part of the new value.
    pub parent_store: bool,
    /// A loop's closing brace (`loop_end`): the loop the place's line goes
    /// round, or runs on in.
    pub looped: Option<LoopSpan>,
    /// D31: at a `loop_end`, the place's storage is inside the loop body
    /// (a binding declared in it), so it goes out of scope at the end of
    /// every pass, not once after the loop.
    #[serde(skip)]
    pub pass_scope: bool,
    /// CR24: those bindings of the loop's body (the place's locals whose
    /// declaration is inside it), when `pass_scope`.
    #[serde(skip)]
    pub pass_scope_locals: BTreeSet<Local>,
    /// geoM: a `break` whose path is drawn beside the code it skips
    /// (`break_jump`): the row of the join where it goes on.
    pub jumps_to: Option<usize>,
    /// geoM: a join at a break target where the routes leave the place in
    /// different states (`merge_sites`): its mark states the merged cell.
    pub merge: bool,
    /// geoM: that join is an arm's entry, reached by several edges (a
    /// let-chain's `else`, entered from each test that fails).
    pub entry: bool,
    /// fx7 (the contract check's evidence, nothing drawn): the cells of the
    /// edges that enter that join, whose union is what its merged state states.
    #[serde(skip)]
    pub entering: Vec<SegmentPoint>,
    /// geoM: that join is a loop's exit row, where its exits meet.
    pub looped_exit: Option<LoopSpan>,
    /// geoM: that entry join is the borrow checker's path from an earlier
    /// arm's failed guard (a `match`'s imaginary edge), not a runtime one.
    pub imaginary: bool,
    /// geoM: why a merge join's place may have no value (`moved`,
    /// `unassigned`), from its incoming edges' cells, when they agree.
    pub merge_cause: Option<EmptyCause>,
    /// geoR (M2): a place's own end in the cleanup on the join row of a
    /// branch that divides it, on an arm that goes on into the join, for a
    /// place it holds from before its fork: it runs after the arms meet, so
    /// its mark is drawn after the join, on the lane the branch leaves
    /// (`mark_lane`), never above the join in its band: that lane.
    pub after_join: Option<Leg>,
    /// A call that never returns (`never_returns`), as written.
    pub call: Option<String>,
    /// That call's MIR location, and whether it starts a panic.
    #[serde(skip)]
    pub never_returns: Option<(rustc_middle::mir::Location, bool)>,
    /// lfQ, D82.3 (`guard_fail`, or a mark already on the row): what a test
    /// that turned out false before this row did to the place (`CondWhy`).
    #[serde(skip)]
    pub cond_why: Option<CondWhy>,
    /// Task A: the boundary's sites in the body's arena, in phase order (a
    /// sample's input, its effects in MIR order, its output; one site for
    /// a structural or control boundary).
    pub sites: Vec<SiteId>,
}

impl Default for ModelBoundary {
    fn default() -> Self {
        Self { sample: None, ends: Vec::new(), lender_ends: Vec::new(), lender_effect: false, last_uses: Vec::new(), row: 0, leg: Leg::default(), changed: false, selection: Selection::Effect, attachment: None, at: None,
            effects: BTreeSet::new(), drops: Vec::new(), reassigned_value: false,
            structure: "row", arms: Vec::new(), point: None, rank: 0, branch: None, route: None, loans: BTreeSet::new(),
            occurrences: Vec::new(), parent_store: false, assigned_part: None, unbound: false, staged: None, binds: None, looped: None, pass_scope: false, pass_scope_locals: BTreeSet::new(), jumps_to: None, merge: false, entry: false, entering: Vec::new(), looped_exit: None, imaginary: false, merge_cause: None, after_join: None, call: None, never_returns: None, cond_why: None, sites: Vec::new() }
    }
}

/// Body-local compiler identity. Display text is emitted only for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BranchId(pub u32);

impl std::fmt::Display for BranchId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { self.0.fmt(f) }
}

impl Serialize for BranchId {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

// Keep the established presentation traversal order, without using formatted
// ids as keys. Decimal digits compare lexically; equality is the compiler id.
fn decimal_order(a: u64, b: u64) -> std::cmp::Ordering {
    // Fixed-width decimal keys sort numerically.
    if a == b || a.checked_ilog10() == b.checked_ilog10() { return a.cmp(&b); }
    fn digits(mut n: u64) -> ([u8; 20], usize) {
        let mut out = [0; 20];
        let mut start = 20;
        loop {
            start -= 1;
            out[start] = (n % 10) as u8;
            n /= 10;
            if n == 0 { return (out, start); }
        }
    }
    let (a, ai) = digits(a);
    let (b, bi) = digits(b);
    a[ai..].cmp(&b[bi..])
}
impl Ord for BranchId {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering { decimal_order(self.0.into(), other.0.into()) }
}
impl PartialOrd for BranchId {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}

pub(crate) fn branch_key(branch: rustc_hir::HirId) -> BranchId {
    BranchId(branch.local_id.as_u32())
}

/// A compiler path through nested branches. The empty path is the trunk.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Leg(pub Vec<(BranchId, usize)>);

impl Ord for Leg {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        for ((a, ai), (b, bi)) in self.0.iter().zip(&other.0) {
            let order = a.cmp(b).then_with(|| decimal_order(*ai as u64, *bi as u64));
            if order != std::cmp::Ordering::Equal { return order; }
        }
        self.len().cmp(&other.len())
    }
}
impl PartialOrd for Leg {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> { Some(self.cmp(other)) }
}

impl Leg {
    pub fn is_empty(&self) -> bool { self.0.is_empty() }
    pub fn len(&self) -> usize { self.0.len() }
    pub fn child(&self, branch: BranchId, index: usize) -> Self {
        let mut arms = self.0.clone();
        arms.push((branch, index));
        Self(arms)
    }
    pub fn parent(&self) -> Self { Self(self.0[..self.len().saturating_sub(1)].to_vec()) }
    pub fn starts_with(&self, parent: &Self) -> bool { self.0.starts_with(&parent.0) }
}
impl std::fmt::Display for Leg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        for (n, (branch, index)) in self.0.iter().enumerate() {
            if n != 0 { f.write_str("/")?; }
            write!(f, "{branch}.{index}")?;
        }
        Ok(())
    }
}
impl Serialize for Leg {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> { s.collect_str(self) }
}

/// A compiler arm as the model's typed arm.
pub(crate) fn arm_id(arm: &SourceArm) -> ArmId {
    ArmId { branch: branch_key(arm.branch), index: arm.index }
}

/// One arm of a branch (`SourceArm`), by the branch's key.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ArmId {
    pub branch: BranchId,
    pub index: usize,
}

/// How a path leaves where it ends (`ModelBoundary::route`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Route {
    /// Source exit identity resolved from its MIR route, including distinct
    /// `?` expressions on one row that execute a shared cleanup.
    #[serde(skip)]
    pub site: Option<rustc_span::Span>,
    /// The written exit; `None` for a call that never returns or the
    /// function's own end.
    pub kind: Option<ExitKind>,
    pub row: usize,
    /// The written exit's source position (`HirExit::at`), when there is one.
    pub written: Option<(usize, usize)>,
    /// Whether the path leaves the function (`return`, `?`, a call that
    /// never returns, the end).
    pub leaves_fn: bool,
    /// For a `break` or `continue`: the branches (keys) it leaves, those
    /// inside the loop or block it exits.
    pub leaves: Vec<BranchId>,
    /// The place goes on past the exit (a `break` or `continue` out of a
    /// loop or block it was declared outside of): the path ends there, not
    /// the place's scope.
    pub outlived: bool,
}

impl Route {
    /// Whether the path leaves the branch `key` (does not reach its join).
    pub(crate) fn leaves(&self, key: &BranchId) -> bool {
        self.leaves_fn || self.leaves.iter().any(|k| k == key)
    }
}

/// Where a model observation's full `StateTable` cell lives (an observed
/// `SegmentPoint`, or a branch's `Join` snapshot).
#[derive(Clone, Copy, Debug)]
pub(crate) enum CellRef {
    Point(SegmentPoint),
    Join(rustc_hir::HirId),
}

impl Serialize for CellRef {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&format!("{self:?}"))
    }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PlaceModel {
    pub name: String,
    /// geo10: the loop arms the body counts as going on after the loop
    /// (`continuations`) that are arms for this place (geo9b): a `break`
    /// written there leaves a loop the place is declared in, before the
    /// arm's conditional, so its scope ends at that `break`.
    #[serde(skip)]
    pub left_arms: BTreeSet<(BranchId, usize)>,
    /// Task A: the place in its body's site arena.
    pub place_ix: PlaceIx,
    /// Task A: the typed observations per drawn leg, as the lanes read
    /// them (`legs` is their interval projection).
    pub observations: BTreeMap<Leg, Vec<Observation>>,
    /// The MIR local the place is (its root, for a field column), when the
    /// place is one binding's: same-name bindings are different places.
    pub local: Option<usize>,
    /// The MIR locals represented by this place (used to query `StateTable`).
    #[serde(skip)]
    pub locals: BTreeSet<Local>,
    /// Last observed `CellRef` per `(leg, row)` (the state after `row`).
    #[serde(skip)]
    pub cell_after: BTreeMap<(Leg, usize), CellRef>,
    /// lv3: the arms whose own entry observation (`ArmBoundaries::
    /// real_entry`) has a cell of the place, by key, with the branch's HIR
    /// id to read it by (`StateTable::row_plan_arm_real`).
    #[serde(skip)]
    pub arm_real: BTreeMap<(BranchId, usize), rustc_hir::HirId>,
    /// t5b: per `(leg, row)`, the first cell there that keeps a loan only
    /// borrowck's imaginary edges make (`LoanInfo::runs`): the state a
    /// run arriving there holds, which the row's last cell no longer shows.
    #[serde(skip)]
    pub checked_loan_cells: BTreeMap<(Leg, usize), CellRef>,
    /// Compiler joins at each drawn seam, including undivided places.
    /// Several nested joins may share a row; retain every identity.
    #[serde(skip)]
    pub join_cells: BTreeMap<(Leg, usize), Vec<rustc_hir::HirId>>,
    /// First observed input `SegmentPoint` per `(leg, row)` (the state before `row`).
    #[serde(skip)]
    pub cell_before: BTreeMap<(Leg, usize), SegmentPoint>,
    /// Per leg (`leg_label`), its intervals in leg order.
    pub legs: BTreeMap<Leg, Vec<Interval<Permission>>>,
    /// How many samples the selection rule put in each class.
    pub selections: BTreeMap<Selection, usize>,
    /// Changed samples counted as effects by an attachment rule, per rule.
    pub attachments: BTreeMap<Attachment, usize>,
    /// Rows of the `Unexplained` samples (each one listed by the census).
    pub unexplained: Vec<usize>,
    /// Rows where the place starts holding a loan (it receives a borrow),
    /// with the MIR location of that sample.
    #[serde(skip)]
    pub borrow_receipts: Vec<(usize, rustc_middle::mir::Location)>,
    pub boundaries: Vec<ModelBoundary>,
    /// Branches (by their join row, or `None` with no join) where this
    /// place's own timeline forks.
    pub forks: Vec<Option<usize>>,
    /// Rows where the place has no cell between two cells with a value.
    pub holes: Vec<usize>,
    /// Per leg, the row ranges inside the place's extent where it has no
    /// observed cell (`[from, to)`, from the first point without a cell to
    /// the next point with a value): never stroke through these.
    pub unobserved: BTreeMap<Leg, Vec<(usize, usize)>>,
    /// D11: per row, the leg that is live for this place and its state after
    /// the row (`live_rows`). The renderer reads this instead of ranking legs.
    pub live: BTreeMap<usize, LiveRow>,
    /// `forks`, with the join rows of `BodyModel::branch_rows` where the
    /// table has none (loops, branches whose other arms leave), for a
    /// renderer that takes its branch rows from the model.
    pub arm_forks: Vec<Option<usize>>,
    /// Display rows carried along a leg with no MIR cell of their own (the
    /// same-leg propagation rule): per leg, each carried row and the row of
    /// the MIR cell (on that leg) whose state it carries.
    pub carried: BTreeMap<Leg, Vec<Carried>>,
    /// Rows where the place holds a value in use at some MIR point, even
    /// one the intervals drop as a row's transient (a binding whose whole
    /// life is one row, `match &t { s => println!("{}", s) }`).
    pub live_within: BTreeSet<usize>,
    /// The place's resolved layout contract (`PlacePlan`): which branches
    /// divide it and the legs that own each stretch of rows.
    pub plan: PlacePlan,
    /// S2: the branches inside the place's staged `let` initializer (by
    /// key): their joins join the arms' values, not yet the binding's.
    pub staged_branches: BTreeMap<BranchId, StagedBinding>,
    /// M0 item 4: for a reference column, per `(leg, row)` of `cell_after`,
    /// the typed referents it can contain there, from the value-flow
    /// service's complete alternatives (`None`: not known). Loans borrowck
    /// keeps restricting through a lifetime but that the slot no longer
    /// holds (`o.inner = other;` replaced the reference) are not in it.
    /// (Not in `RV3_SINGLE_DUMP`'s JSON: a tuple key isn't a JSON key.)
    #[serde(skip)]
    pub contents: BTreeMap<(Leg, usize), Option<Vec<ReferenceTarget>>>,
    /// Narrower, runtime-proven alternatives at a checked join. The
    /// lifetime covering another loan need not be a use of its referent.
    #[serde(skip)]
    pub runtime_targets: BTreeMap<(Leg, usize), Vec<ReferenceTarget>>,
    #[serde(skip)]
    pub carried_contents: BTreeMap<(Leg, usize), Vec<StoredReference>>,
    #[serde(skip)]
    pub iterator_contents: BTreeMap<(Leg, usize), Vec<ReferenceTarget>>,
    /// M0 item 2: every effect occurrence on this place per `(leg, row)`,
    /// in MIR order, including samples that are no dot of their own.
    #[serde(skip)]
    pub occurrences: BTreeMap<(Leg, usize), Vec<EffectOccurrence>>,
    /// The `(leg, row)`s where a reference place is stored by alternatives
    /// none of which runs after another in one pass (an or-pattern's
    /// `(Some(ref x), _) | (_, Some(ref x))`): its `contents` there are any
    /// of theirs, G5.
    #[serde(skip)]
    pub alternative_stores: BTreeSet<(Leg, usize)>,
    /// geo7core: the place's per-path cell table (`cells::PlaceCells`).
    #[serde(skip)]
    pub cells: cells::PlaceCells,
}

/// Place models indexed only by their complete compiler places. Iteration
/// follows presentation order; changing that order must not change identity.
#[derive(Debug, Default)]
pub(crate) struct PlaceModels {
    entries: Vec<PlaceModel>,
    index: BTreeMap<Vec<PlaceId>, usize>,
}

impl PlaceModels {
    fn insert(&mut self, places: Vec<PlaceId>, model: PlaceModel) {
        if let Some(&index) = self.index.get(&places) {
            self.entries[index] = model;
        } else {
            self.index.insert(places, self.entries.len());
            self.entries.push(model);
        }
    }

    pub(crate) fn get(&self, places: &[PlaceId]) -> Option<&PlaceModel> {
        self.index.get(places).map(|&i| &self.entries[i])
    }

    pub(crate) fn contains_key(&self, places: &[PlaceId]) -> bool { self.index.contains_key(places) }
    pub(crate) fn values(&self) -> impl Iterator<Item = &PlaceModel> { self.entries.iter() }
    /// The typed places of the column `name` of `locals`.
    pub(crate) fn typed(&self, name: &str, locals: &BTreeSet<Local>) -> Option<&[PlaceId]> {
        self.index.iter().find(|&(_, &i)| self.entries[i].name == name && self.entries[i].locals == *locals).map(|(k, _)| k.as_slice())
    }
    pub(super) fn values_mut(&mut self) -> impl Iterator<Item = &mut PlaceModel> { self.entries.iter_mut() }

    fn display_key(model: &PlaceModel) -> String {
        format!("{}@{}", model.name, model.locals.iter().map(|l| l.index().to_string()).collect::<Vec<_>>().join("+"))
    }

    fn order_for_display(&mut self) {
        self.order_by(|a, b| Self::display_key(a).cmp(&Self::display_key(b)));
    }

    fn order_by(&mut self, compare: impl Fn(&PlaceModel, &PlaceModel) -> std::cmp::Ordering) {
        let mut order: Vec<_> = (0..self.entries.len()).collect();
        order.sort_by(|&a, &b| compare(&self.entries[a], &self.entries[b]));
        let positions: BTreeMap<_, _> = order.iter().enumerate().map(|(new, &old)| (old, new)).collect();
        for i in self.index.values_mut() { *i = positions[i]; }
        self.entries.sort_by(compare);
    }
}

impl Serialize for PlaceModels {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // The diagnostic dump keeps its existing human-readable keys.
        serializer.collect_map(self.entries.iter().map(|p| (Self::display_key(p), p)))
    }
}

fn serialize_display_places<S: serde::Serializer>(places: &PlaceModels, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_map(places.values().map(|p| (&p.name, p)))
}

fn serialize_synthetic_types<S: serde::Serializer>(types: &BTreeMap<PlaceId, super::semantics::ValueType>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_map(types.iter().map(|(place, ty)| (synthetic_name(place), ty)))
}

fn serialize_params<S: serde::Serializer>(params: &BTreeMap<PlaceId, ParamPart>, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.collect_map(params.values().map(|param| (&param.name, param)))
}

impl PlaceModel {
    /// A boundary the end resolution adds after the place is built (a
    /// holder's last read, or its read that made it an end's endpoint),
    /// with the typed identities `place` gives every boundary: its arms
    /// and its MIR order after the row's other boundaries on its leg.
    fn push_late_boundary(&mut self, mut boundary: ModelBoundary) {
        boundary.arms = leg_arm_list(&boundary.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect();
        boundary.rank = self.boundaries.iter().filter(|b| b.row == boundary.row && b.leg == boundary.leg).count();
        self.boundaries.push(boundary);
    }
}

/// The model's layout contract for one place (D11: the model alone
/// selects state and topology; a renderer reads this, it doesn't rank).
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct PlacePlan {
    /// Per branch the place's legs pass through, by key.
    pub branches: BTreeMap<BranchId, PlaceBranch>,
    /// The cover: each leg's maximal intervals, cut where a branch that
    /// divides the place owns the rows (its arms do) and at unobserved
    /// ranges (never stroked through).
    pub cover: Vec<CoverSpan>,
    /// The drawn lanes (`lane_plan`), by label: the trunk `""` and one per
    /// arm of each branch that divides the place. The model's drawn-leg
    /// collapse and its resolved cover: which leg owns each row of each
    /// lane, in which state, and how the value arrives there.
    pub lanes: BTreeMap<Leg, PlaceLane>,
}

/// One branch as one place sees it.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PlaceBranch {
    /// Whether the place's timeline divides here (one lane per arm).
    pub forks: bool,
    /// The rule that decided it (`plan_branches`).
    pub why: &'static str,
    /// geo7a2: the rule that decides it leaving exit forks aside: `why`,
    /// except for an exit fork (`cells::EXIT_FORK`), whose undivided
    /// reason this is (the one-line layout reads it).
    pub base_why: &'static str,
    /// The leg the branch leaves.
    pub parent: Leg,
    pub fork: Option<usize>,
    pub join: Option<usize>,
    /// geo7a2: the row the branch's arms part on, its own fork row. For an
    /// exit fork (`cells::EXIT_FORK`), `fork` is the exit's departure row,
    /// where its stub leaves the lane, and the paths through the arms still
    /// run from here (`lane_plan`'s runs).
    pub split: Option<usize>,
    /// The place gets its value in two or more arms (`let h = if c { A }
    /// else { B };`): divided like a place with one.
    pub deferred: bool,
    /// Every arm of the branch, in index order, the place's legs run or
    /// not (an implicit `else`, an empty arm: `observed` false, no legs).
    pub arms: Vec<PlaceArm>,
    /// The place's own cell at the branch's join (`Join` snapshot).
    pub join_cell: Option<Permission>,
    /// The row of MIR's own join (its continuation's first statement),
    /// where `join` is the row the arms meet on (`join_below_arms`).
    pub compiler_join: Option<usize>,
    /// The place's first effect in the first arm is on the fork row (a
    /// pattern binding at the split): the fork is raised above it.
    pub binds_at_split: bool,
    /// The branch the first arm starts with on the fork row (a nested
    /// fork there), by key.
    pub lead: Option<BranchId>,
    /// The lane the branch leaves (its fork and join dots are on it), for
    /// a branch that divides the place (`lane_plan`).
    pub lane: Option<Leg>,
    /// The place's cell where the branch is entered, before any arm's
    /// edge (`StateTable::row_plan_fork`): what each arm is entered with.
    pub fork_cell: Option<Permission>,
    /// geoX (M3): the one arm that runs, where the others never do.
    pub live_arm: Option<usize>,
    /// The branch is a loop's test (`Routes::loop_tests`): an arm that runs
    /// the body goes round to the test again, never on to the join.
    pub loop_test: bool,
}

impl PlaceBranch {
    /// geo7a2: the branch divides the place's state: it forks for a reason
    /// other than an exit's departure (`cells::EXIT_FORK`, whose arms that
    /// go on stay on the lane it leaves, with only the exit's stub drawn
    /// apart). Everything but the lanes' geometry reads this, not `forks`.
    pub(crate) fn divides(&self) -> bool { self.forks && !cells::stub_fork(self.why) }
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct PlaceArm {
    pub index: usize,
    /// The place's legs run the arm.
    pub observed: bool,
    /// The branches nested in the arm (keys) that the place's legs pass:
    /// the arm's subtree, for the layout's extents.
    pub nested: Vec<BranchId>,
    /// The legs through the arm (an arm's leg and those nested in it).
    pub legs: Vec<Leg>,
    /// The arm's path leaves the branch (`Route::leaves`): it never
    /// reaches the join; the rows of its path ends.
    pub leaves: Vec<usize>,
    /// The rows of the exits written in the arm that leave the branch (a
    /// `continue` or `break` past it, a `return`): where its lane ends.
    pub exits: Vec<usize>,
    /// Every exit written in the arm that leaves the branch is a
    /// `continue`: its path goes round its loop (the pass), not past it.
    pub goes_round: bool,
    /// geoX: every exit written in the arm that leaves the branch is a
    /// `return`: past its last, its path has left the function.
    pub returns: bool,
    /// Every exit written in the arm is a `break`: its path goes on past
    /// the last row of the loop or block it leaves (`Routes::break_ends`).
    pub breaks_to: Option<usize>,
    /// Every exit written in the arm is a `continue`: the last row of the
    /// loop it goes round, where its pass ends (`Routes::round_ends`).
    pub goes_to: Option<usize>,
    /// The arm's own source rows, first to last (`Routes::arm_rows`), when
    /// HIR gives them: outside them, between the fork and the join, a
    /// sibling arm's code runs.
    pub rows: Option<(usize, usize)>,
    /// The place's cell entering the arm and at its edge into the join
    /// (`StateTable::row_plan_arm`).
    pub entry: Option<Permission>,
    pub exit: Option<Permission>,
    /// geoM (M1): an arm of a loop's test whose written exits are all
    /// `break`s out of that loop: its path reaches the loop's exit join.
    pub rejoins: bool,
    /// geoM (M1): the loop's pass arm: its path goes round at the loop's
    /// closing brace (this row), never reaching the exit join.
    pub latch_row: Option<usize>,
    /// geo7a2 (D48): in a branch divided only for an exit's departure
    /// (`cells::EXIT_FORK`), the arm whose exit departs on the fork's row
    /// with the place ended on its path (`cells::exit_departures`): its
    /// lane is the exit's stub.
    pub exit_stub: bool,
    /// geo9: an exit stub's own departure row, where its stub leaves the
    /// lane (`exit_stub`): each leaving arm of one branch on its own exit's
    /// row, the branch's `fork` the first of them.
    pub stub_row: Option<usize>,
    /// An edge fork's ending arm (`cells::EDGE_FORK`): the rows below the
    /// fork's from which a later part of the condition also leads here, the
    /// place having had an effect in between.
    pub entries: Vec<usize>,
    /// True when MIR shows this arm is entered but never reaches the branch
    /// join (e.g. a never-returning call or an endless `loop {}`).
    pub cut: bool,
}

impl PlaceArm {
    /// The arm's `break` goes to `join` or to a row below it. (In V2 the arms of
    /// a match inside a loop meet on the match's own last row, above the loop's end.)
    pub(crate) fn breaks_past(&self, join: usize) -> bool {
        self.breaks_to.is_some_and(|end| end == join || end > join && crate::text_oracle::v2::enabled())
    }

    /// Whether the arm's path never reaches its branch's join: it leaves
    /// (a `break`, a `return`, `PlaceArm::leaves` and `exits`) or diverges
    /// (`cut`) and has no edge into the join (`exit`). An arm one of whose
    /// paths leaves, a `?` in it, still reaches the join on the others.
    pub(crate) fn leaves_branch(&self) -> bool {
        if self.rejoins { return false; }
        if self.latch_row.is_some() { return true; }
        self.exit.is_none() && (self.cut || !self.leaves.is_empty() || !self.exits.is_empty())
    }

    /// Where a leaving arm's paths end, for its lane: its last exit
    /// written in it. (An earlier exit ends only the paths through it, a
    /// `?`'s early return: the arm's other paths run on past its row to a
    /// later exit.) With none written, where its path first ends.
    pub(crate) fn exit_row(&self) -> Option<usize> {
        if self.latch_row.is_some() { return self.latch_row; }
        self.leaves_branch().then(|| self.exits.iter().max().or_else(|| self.leaves.iter().min()).copied()).flatten()
    }
}

/// One stretch of rows a leg owns, with its state and where it came from.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct CoverSpan {
    pub leg: Leg,
    pub from: usize,
    pub to: usize,
    pub state: Permission,
    /// The cell the span starts from (`cell_after` at `from`), when there
    /// is one; `carried` when the row has no MIR of its own (the state is
    /// carried from `from`'s cell along the leg).
    #[serde(serialize_with = "debug_opt")]
    pub origin: Option<CellRef>,
    pub carried: bool,
}

fn debug_opt<T: std::fmt::Debug, S: serde::Serializer>(value: &Option<T>, s: S) -> Result<S::Ok, S::Error> {
    match value { Some(v) => s.serialize_some(&format!("{v:?}")), None => s.serialize_none() }
}

fn leg_arm_list(leg: &Leg) -> Vec<(BranchId, usize)> { leg.0.clone() }

/// The branch rule, per place (D11; ported from the B-round renderer,
/// which ranked these itself). A branch divides the place where:
/// - it isn't a `for` loop's head (one pass of the body is drawn), unless
///   the loop's `None` edge keeps a value of the place that no pass brings
///   round (`loop_heads` holds only the heads drawn as one pass for this
///   place, `Table::exhaustion_keeps_what_pass_ends`);
/// - its arms aren't one path, every other arm leaving before the one
///   that goes on acts on the place (`one_path`);
/// - it has rows to draw arms on: its fork and join differ, or every arm
///   runs past the fork;
/// - the model forks the place there, or the place gets its value in the
///   arms (`deferred`);
/// - an effect acts on the place inside it: a fact effect (not the
///   enclosing block's scope end on the join row), a part moved out
///   between two observed arms, or a selected attached effect (one whose
///   change an attachment rule explains, even with no fact of its own on
///   the place), other than a reference's liveness end (D9, m167).
#[allow(clippy::too_many_arguments)]
pub(crate) fn plan_branches(
    legs: &BTreeMap<Leg, Vec<Interval<Permission>>>, boundaries: &[ModelBoundary], passing: &[(Leg, usize, Route)], arm_forks: &[Option<usize>], forked: &BTreeSet<BranchId>,
    branch_rows: &BTreeMap<BranchId, (Option<usize>, Option<usize>)>, loop_heads: &BTreeSet<BranchId>,
    join_cells: &BTreeMap<BranchId, Permission>, routes: &Routes,
    arm_cells: &BTreeMap<(BranchId, usize), (Option<Permission>, Option<Permission>)>, fork_cells: &BTreeMap<BranchId, Permission>,
    departures: &BTreeSet<(BranchId, usize)>, cells: &cells::PlaceCells, ends_nothing: bool,
    exit_arms: &BTreeMap<exits::ExitId, (usize, Leg)>, writes_return: &dyn Fn(rustc_middle::mir::Location) -> bool,
) -> BTreeMap<BranchId, PlaceBranch> {
    let arms_of = |key: &BranchId| -> BTreeSet<usize> { legs.keys().flat_map(|l| leg_arm_list(l)).filter(|(b, _)| b == key).map(|(_, i)| i).collect() };
    let through = |leg: &Leg, key: &BranchId| leg_arm_list(leg).iter().any(|(b, _)| b == key);
    let structural = |b: &ModelBoundary| matches!(b.structure, "fork" | "join");
    let part_moved_out = |b: &ModelBoundary| {
        if !b.effects.is_empty() || b.attachment != Some(Attachment::Place) || !b.changed { return false; }
        let Some(ivs) = legs.get(&b.leg) else { return false };
        let (Some(before), Some(after)) = (ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from), ivs.iter().filter(|iv| iv.from == b.row).last())
            else { return false };
        before.state.init == Init::Own && !before.state.partial && after.state.partial && live_value(&after.state)
    };
    // (An attachment other than a reference's last use explains a change on
    // the place itself.)
    let attached = |b: &ModelBoundary| b.effects.is_empty() && b.selection == Selection::Effect
        && b.attachment.is_some_and(|a| a != Attachment::LivenessEnd);
    let leaves = |b: &ModelBoundary, key: &BranchId| b.structure == "fn_exit" && b.route.as_ref().is_some_and(|r| r.leaves(key));
    let mut out = BTreeMap::new();
    let keys: BTreeSet<BranchId> = legs.keys().flat_map(|l| leg_arm_list(l)).map(|(b, _)| b).collect();
    // geo7a2 (D48): the arms an exit departs from with the place ended on
    // its path while another path goes on holding it (`cells::exit_departures`).
    // (A place whose scope end drops nothing whatever path ends it, a
    // `Copy` value or a reference (`ends_nothing`), departs in another
    // state only where the exit moves it, or where a `return` leaves with
    // a copy of it, `return i;` (geo12: the copy's MIR statement stores
    // into the return place, `_0 = copy i`): its scope end on the way out
    // ends no resource, and is said as a clause of the exit's own marks.
    // Not a copy that only feeds the exit's condition, `if c { return; }`.)
    // (An exit whose departure no path runs, D15: its code never runs.)
    let never: BTreeSet<exits::ExitId> = routes.exit_points.iter()
        .filter(|e| e.departure.iter().all(|(_, to)| !routes.runs.contains(&to.block))).map(|e| e.id).collect();
    let mut exit_departures = cells::exit_departures(cells, &never, ends_nothing);
    // geo7a3: the arms a path ends the place entering, while a sibling's
    // goes on holding it (`cells::entry_departures`).
    let edge_departures = cells::entry_departures(cells, &|arm, from, to| crate::text_oracle::v2::enabled() && boundaries.iter().any(|b| from < b.row && b.row < to
        && !structural(b) && !b.effects.is_empty() && !leg_arm_list(&b.leg).contains(arm)));
    if ends_nothing {
        let moves = |row: usize| boundaries.iter().any(|b| b.row == row && (b.effects.contains(&EffectKind::Move)
            || b.occurrences.iter().any(|o| o.id.role == EffectKind::Copy && writes_return(o.id.occurrence.at))));
        for rows in exit_departures.values_mut() { rows.retain(|&r| moves(r)); }
        exit_departures.retain(|_, rows| !rows.is_empty());
    }
    if std::env::var_os("RV3_EXIT_FORKS").is_some() {
        for ((b, i), rows) in &exit_departures { eprintln!("RV3_EXIT_DEPARTS {b} {i} rows {rows:?} known {}", keys.contains(b)); }
        for ((b, i), rows) in &edge_departures { eprintln!("RV3_EDGE_DEPARTS {b} {i} rows {rows:?} known {}", keys.contains(b)); }
    }
    for key in keys.iter().filter(|k| cells::exit_of_arm_key(k).is_none()).cloned() {
        let (fork, join) = branch_rows.get(&key).copied().unwrap_or((None, None));
        let arms = arms_of(&key);
        // (An arm's path ends where it leaves: an exit that ends the place,
        // or one the place outlives.)
        let arm_exits = |i: usize| -> Vec<usize> { boundaries.iter()
            .filter(|b| leg_arm_list(&b.leg).last() == Some(&(key.clone(), i)) && fork.is_some() && leaves(b, &key)).map(|b| b.row)
            .chain(passing.iter().filter(|(leg, _, r)| leg_arm_list(leg).last() == Some(&(key.clone(), i)) && fork.is_some() && r.leaves(&key)).map(|(_, row, _)| *row))
            .collect() };
        let leaving = |i: usize| !arm_exits(i).is_empty();
        // (An arm with exits written in it that leave the branch and no edge
        // into its join: every path through it leaves.)
        let written_leaving = |i: usize| arm_cells.get(&(key.clone(), i)).is_none_or(|(_, exit)| exit.is_none())
            && routes.exits.iter().enumerate().any(|(e, (x, _))| x.arm.is_some_and(|a| branch_key(a.branch) == key && a.index == i)
                && routes.route_of(e).leaves(&key));
        let arms_seen = arms.len();
        let arms_within = fork.zip(join).is_some_and(|(f, j)| f < j
            && legs.iter().filter(|(leg, _)| through(leg, &key)).all(|(_, ivs)| ivs.iter().all(|iv| iv.from >= f && iv.to <= j)));
        let join_scope_end = |b: &ModelBoundary| !b.effects.is_empty()
            && b.effects.iter().all(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead)) && join == Some(b.row);
        // (D59, lanerev §3.4: an arm a panic leaves with the place dropped,
        // the drop its unwind runs, `departures`: it acts on the place there,
        // and the path that goes on is not its only one.)
        let departs = arms.iter().any(|&i| departures.contains(&(key.clone(), i)));
        // (rowplan: a field moved with its parent, `p` moved whole in an
        // arm, has a dot of its own there but no fact effect: it acts on
        // the field as a move does, and the arm that doesn't run it keeps
        // the field, wt1_destructuring_lets' `p.x`.)
        let moved_with_parent = |b: &ModelBoundary| b.effects.is_empty() && b.selection == Selection::Unexplained && b.changed && {
            let Some(ivs) = legs.get(&b.leg) else { return false };
            let before = ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from);
            let after = ivs.iter().filter(|iv| iv.from == b.row).last();
            before.is_some_and(|iv| iv.state.init == Init::Own) && after.is_some_and(|iv| iv.state.init == Init::Moved)
        };
        let acts_in = departs || boundaries.iter().any(|b| !structural(b) && through(&b.leg, &key)
            && (!b.effects.is_empty() && !join_scope_end(b) || part_moved_out(b) && arms_seen > 1 && arms_within || attached(b)
                || moved_with_parent(b) && arms_seen > 1));
        // (Whether only a selected attached effect acts inside: for the census.)
        let attached_only = acts_in && !boundaries.iter().any(|b| !structural(b) && through(&b.leg, &key)
            && (!b.effects.is_empty() && !join_scope_end(b) || part_moved_out(b) && arms_seen > 1 && arms_within));
        let arms_after = !arms.is_empty() && arms.iter().all(|i| legs.iter()
            .any(|(leg, ivs)| leg_arm_list(leg).contains(&(key.clone(), *i)) && ivs.iter().any(|iv| fork.is_some_and(|f| iv.from > f))));
        let one_path = !departs && {
            let going_on: Vec<usize> = arms.iter().copied().filter(|i| !leaving(*i)).collect();
            match going_on[..] {
                [on] => {
                    let left_by = boundaries.iter().filter(|b| b.structure == "fn_exit")
                        .map(|b| (&b.leg, b.row)).chain(passing.iter().map(|(leg, row, _)| (leg, *row)))
                        .filter(|(leg, _)| leg_arm_list(leg).iter().any(|(br, i)| *br == key && *i != on)).map(|(_, row)| row).max().unwrap_or(0);
                    // (A field's borrow that ends inside the leaving arm changes
                    // the whole value there too, as a plain variable's does.)
                    let field_end = |b: &ModelBoundary| crate::text_oracle::v2::enabled() && attached(b);
                    arms.len() > 1 && boundaries.iter().filter(|b| (!b.effects.is_empty() || part_moved_out(b) || field_end(b)) && !structural(b))
                        .all(|b| leg_arm_list(&b.leg).iter().find(|(br, _)| *br == key).is_none_or(|(_, i)| *i == on && b.row >= left_by
                            // (a leaving arm's exit path, stated on its exit dot:
                            // a written exit's. geo12: where the exit leaves with
                            // the place's value or ends it, that dot is still an
                            // exit fork's stub, `exit_fork` below, from
                            // `cells::exit_departures`. geoX, M4: an effect before a
                            // call that never returns, `h()` moving h, ends the
                            // run on that arm's path, which forks, D16)
                            || boundaries.iter().any(|x| x.structure == "fn_exit" && x.leg == b.leg && x.row == b.row
                                && x.route.as_ref().is_none_or(|r| r.kind.is_some()))
                                && b.effects.iter().all(|e| matches!(e, EffectKind::Drop | EffectKind::Move | EffectKind::Copy | EffectKind::ScopeEnd | EffectKind::StorageDead))))
                }
                _ => false,
            }
        };
        let deferred = fork.zip(join).is_some_and(|(f, j)| {
            let inits: BTreeSet<usize> = boundaries.iter().filter(|b| b.effects.contains(&EffectKind::Init) && b.row >= f && b.row <= j)
                .filter_map(|b| leg_arm_list(&b.leg).into_iter().find(|(br, _)| *br == key).map(|(_, i)| i)).collect();
            let valued_before = legs.iter().filter(|(l, _)| !through(l, &key)).flat_map(|(_, ivs)| ivs)
                .any(|iv| iv.from <= f && iv.to > f && live_value(&iv.state));
            inits.len() >= 2 && !valued_before && join_cells.get(&key).is_some_and(live_value)
                && !routes.short_circuits.contains(&key)
        });
        // geoX (M3): a branch only one of whose arms runs (the others are
        // behind an imaginary edge or a pattern that can't fail)
        // doesn't divide anything at runtime: that arm's path is the one the
        // place is drawn on. (The checked arms show what the borrow checker
        // sees there, D15.)
        let all_count = routes.arm_counts.get(&key).copied().unwrap_or(0).max(arms.iter().map(|i| i + 1).max().unwrap_or(0));
        // (Where that arm's path meets the checked ones at a join, in another
        // state than its own, the borrow checker's merge there is drawn on
        // the branch's lanes.)
        let live_arm = routes.dead_arms.get(&key).and_then(|dead| {
            let live: Vec<usize> = (0..all_count).filter(|i| !dead.contains(i)).collect();
            (live.len() == 1).then(|| live[0])
        });
        let one_arm_runs = live_arm.is_some_and(|live| leaving(live) || written_leaving(live) || join_cells.get(&key).is_none_or(|cell|
            arm_cells.get(&(key.clone(), live)).and_then(|(_, exit)| exit.as_ref()) == Some(cell)));
        // geo11 item 3 (C100): a place every arm of which ends on the
        // branch's fork row, with nothing else of the place's inside, is
        // not divided by it: a temporary made in the first operand of `&&`
        // or `||` (`label().len() > 0 && n > 0`) is dropped on both edges
        // out of that operand's test, before either arm's code runs. Each
        // path ends it there, the same way, so it ends on the one lane;
        // forked, each arm's stroke said the temporary hadn't been made
        // yet, or might hold no value, on rows where it is already gone.
        let ends_at_split = fork.is_some_and(|f| {
            let dead = routes.dead_arms.get(&key);
            let live: Vec<usize> = (0..all_count).filter(|i| dead.is_none_or(|d| !d.contains(i))).collect();
            let inside: Vec<&ModelBoundary> = boundaries.iter().filter(|b| !structural(b) && through(&b.leg, &key)
                && (!b.effects.is_empty() || part_moved_out(b) || attached(b) || moved_with_parent(b))).collect();
            let ends = |b: &ModelBoundary| b.row == f && !b.effects.is_empty()
                && b.effects.iter().all(|e| matches!(e, EffectKind::TempDrop | EffectKind::Drop | EffectKind::StorageDead | EffectKind::ScopeEnd));
            live.len() >= 2 && !inside.is_empty() && inside.iter().all(|b| ends(b))
                // (Each arm ends it, or is entered with it already ended: the
                // `||` form's `else`, reached only after the first operand's
                // false edge dropped it, `label().is_empty() || n > 0`. Not
                // an arm with no leg of its own: it is drawn on the lane the
                // branch leaves, which may still hold the value.)
                && live.iter().all(|&i| inside.iter().any(|b| leg_arm_list(&b.leg).contains(&(key.clone(), i)))
                    || legs.iter().any(|(l, _)| leg_arm_list(l).contains(&(key.clone(), i)))
                        && legs.iter().filter(|(l, _)| leg_arm_list(l).contains(&(key.clone(), i))).all(|(_, ivs)| ivs.iter().all(|iv| !live_value(&iv.state))))
                && legs.iter().filter(|(l, _)| through(l, &key)).all(|(_, ivs)| ivs.iter().filter(|iv| iv.from > f).all(|iv| !live_value(&iv.state)))
        });
        let (forks, why) = if loop_heads.contains(&key) { (false, "a for loop's head") }
            else if one_arm_runs { (false, "only one arm runs") }
            else if one_path { (false, "one path goes on") }
            else if ends_at_split { (false, "every arm ends it where it divides") }
            else if fork == join && !arms_after { (false, "no rows for its arms") }
            // (lfN: by the branch as well as by its join's row, which another
            // branch's join can share: a `?` inside a loop ends on the
            // loop's closing row.)
            else if !(forked.contains(&key) && arm_forks.contains(&join)) && !deferred { (false, "the model doesn't fork it") }
            else if !acts_in { (false, "nothing acts on it inside") }
            else { (true, if deferred { "its value comes from the arms" } else if attached_only { "an attached effect inside" } else { "an effect inside" }) };
        // geo7a2 (D48): a branch an exit leaves with the place ended on its
        // path, while another path goes on holding it, divides the place
        // there even where nothing else does: the exit's leg ends at its
        // end (a drop, a move), the other goes on. It is no state division
        // (`cells::EXIT_FORK`): the exit wording reads through it.
        // (It divides it where the exit departs, D48: at the first row an
        // exit's path out of the branch ends the place, its leg a stub from
        // there to the exit's mark; above it, the paths are one.)
        let exit_fork = exit_departures.iter().filter(|((b, _), _)| *b == key).flat_map(|(_, rows)| rows.iter().copied()).min();
        let split = fork;
        let base_why = why;
        let (forks, why, fork) = match exit_fork {
            // (Not a branch entered without a value of the place, `let acc;
            // if c { acc = …; return; }`: the path that goes on gets its
            // value later; nothing goes on beside the stub from the fork.)
            // (geo8: a `for` loop's head too: the stub is no state division,
            // so one pass is still drawn, D13.)
            Some(at) if !forks && !matches!(why, "only one arm runs")
                && fork_cells.get(&key).is_some_and(Permission::has_value)
                // (Nor one whose join row is above the exit's: a `while let`'s
                // match, joined at its head.)
                // (geo8: but a `while` / `while let` test is joined at its
                // head, `while let Some(_) = it.next() { …; return; }`: the
                // exit's stub leaves the line the loop's exit goes on along.)
                && (join.is_none_or(|j| j >= at) || routes.while_tests.contains(&key)) => (true, cells::EXIT_FORK, Some(at)),
            _ => (forks, why, fork),
        };
        // geo7a3: a branch one of whose arms' paths ends the place on its way
        // into the arm (the edge from the branch's fork row into the arm's
        // first row), while a sibling arm's path goes on holding it, divides
        // the place there even where nothing else does: a let-chain binding
        // dropped where a later part of the condition fails, held by the
        // body. No state division either (`cells::EDGE_FORK`): the ending
        // arm's stub runs from the fork to its end's mark.
        // (Below the fork's row only a part of the condition ends it, by a
        // drop: `1 => return spare` moves it out, on its exit's own mark.)
        let moved_out = |i: usize, end: usize| boundaries.iter().any(|b| b.row == end && b.effects.contains(&EffectKind::Move)
            && leg_arm_list(&b.leg).contains(&(key.clone(), i)));
        let edge_arm = edge_departures.iter().find(|((b, i), (held, end))| *b == key
            && fork.is_some_and(|f| held.first().is_some_and(|h| f == *h || f < *h && !moved_out(*i, *end)))
            // (geo7b: an arm with no rows of its own, an implicit `else`,
            // is entered at the branch's join: its end is drawn there.)
            && routes.arm_rows.get(&(key.clone(), *i)).map_or(join == Some(*end), |(first, _)| first == end)
            && join.is_none_or(|j| j >= *end)).map(|((_, i), (held, _))| (*i, held));
        // (From the row that makes the binding, `if c && let Some(x) = o &&
        // d`: on the rows of the condition above it there is no line yet.)
        let (forks, why, fork) = match edge_arm {
            Some((_, held)) if !forks && !matches!(why, "a for loop's head" | "only one arm runs") => (true, cells::EDGE_FORK, held.first().copied()),
            _ => (forks, why, fork),
        };
        // (Another way in only below an effect of the path that goes on,
        // which the parts of the condition above it don't run. An effect that
        // ends the place there is an exit's.)
        let entries = edge_arm.map_or(Vec::new(), |(i, held)| {
            let mut above = held[0];
            held.iter().copied().filter(|&r| {
                let acts = boundaries.iter().any(|b| above < b.row && b.row <= r && !structural(b)
                    && b.effects.iter().any(|e| !matches!(e, EffectKind::Drop | EffectKind::TempDrop | EffectKind::ScopeEnd | EffectKind::StorageDead))
                    && !leg_arm_list(&b.leg).contains(&(key.clone(), i)));
                if acts { above = r; }
                acts
            }).collect()
        });
        let edge_arm = edge_arm.map(|(i, _)| i);
        // (The arms its test runs in: past a loop its `break`'s path has left
        // some of them, `[12.0]` for `[8.0/12.0]`. A `?`'s value goes on as
        // the leg the `?` is on, so its way out is drawn from there.)
        let tried = routes.exits.iter().any(|(e, _)| e.kind == ExitKind::Try && branch_key(e.hir) == key);
        let parent = legs.keys().filter_map(|l| {
            let arms = leg_arm_list(l);
            let at = arms.iter().position(|(b, _)| *b == key)?;
            Some(Leg(arms[..at].to_vec()))
        }).min_by_key(|p| std::cmp::Reverse(if tried || !crate::text_oracle::v2::enabled() { 0 } else { p.len() })).unwrap_or_default();
        // (All the branch's arms: the ones no leg runs too.)
        let all_arms: BTreeSet<usize> = (0..routes.arm_counts.get(&key).copied().unwrap_or(0)).chain(arms.iter().copied()).collect();
        let nested_of = |i: usize| -> Vec<BranchId> {
            let mut out: Vec<BranchId> = legs.keys().filter_map(|l| {
                let list = leg_arm_list(l);
                let at = list.iter().position(|(b, j)| *b == key && *j == i)?;
                list.get(at + 1).map(|(b, _)| b.clone())
            }).collect();
            out.sort();
            out.dedup();
            out
        };
        let first = all_arms.iter().next().copied();
        let binds_at_split = first.is_some_and(|i| boundaries.iter()
            .filter(|b| !structural(b) && leg_arm_list(&b.leg).last() == Some(&(key.clone(), i)) && (b.selection.is_dot() || !b.effects.is_empty()))
            .map(|b| b.row).min() == fork);
        let lead = first.and_then(|i| nested_of(i).into_iter().find(|n| branch_rows.get(n).is_some_and(|(f, _)| *f == fork && fork.is_some())));
        let mut place_arms: Vec<PlaceArm> = all_arms.iter().map(|&i| PlaceArm {
            index: i,
            observed: arms.contains(&i),
            nested: nested_of(i),
            legs: legs.keys().filter(|l| leg_arm_list(l).contains(&(key.clone(), i))).cloned().collect(),
            leaves: arm_exits(i),
            exits: (0..routes.exits.len()).filter(|&e| routes.exits[e].0.arm.is_some_and(|a| branch_key(a.branch) == key && a.index == i)
                && routes.route_of(e).leaves(&key)).map(|e| routes.exits[e].0.row).collect(),
            goes_round: {
                let written: Vec<ExitKind> = routes.exits.iter().filter(|(x, _)| x.arm.is_some_and(|a| branch_key(a.branch) == key && a.index == i))
                    .map(|(x, _)| x.kind).collect();
                !written.is_empty() && written.iter().all(|k| matches!(k, ExitKind::Continue))
            },
            returns: {
                let written: Vec<ExitKind> = (0..routes.exits.len()).filter(|&e| routes.exits[e].0.arm.is_some_and(|a| branch_key(a.branch) == key && a.index == i)
                    && routes.route_of(e).leaves(&key)).map(|e| routes.exits[e].0.kind).collect();
                !written.is_empty() && written.iter().all(|k| matches!(k, ExitKind::Return))
            },
            breaks_to: routes.break_ends.get(&Leg(vec![(key.clone(), i)])).copied(),
            goes_to: routes.round_ends.get(&Leg(vec![(key, i)])).copied(),
            rows: routes.arm_rows.get(&(key.clone(), i)).copied(),
            entry: arm_cells.get(&(key.clone(), i)).and_then(|(entry, _)| entry.clone()),
            exit: arm_cells.get(&(key.clone(), i)).and_then(|(_, exit)| exit.clone()),
            rejoins: false,
            latch_row: None,
            // (Only an arm that leaves the branch: one whose path goes on to
            // the join is drawn on the lane the branch leaves.)
            // (geo9: each leaving arm an exit departs from, on its own row,
            // `stub_row`: a `match`'s `break` arm and `continue` arm.)
            exit_stub: why == cells::EXIT_FORK && fork.is_some_and(|f| exit_departures.get(&(key.clone(), i)).is_some_and(|rows| rows.first().is_some_and(|r| *r >= f)))
                // (geo7a3: an edge fork's ending arm, which goes on to the
                // join: its lane is the stub.)
                || why == cells::EDGE_FORK && edge_arm == Some(i),
            stub_row: (why == cells::EXIT_FORK).then(|| exit_departures.get(&(key.clone(), i)).and_then(|rows| rows.first().copied())).flatten(),
            entries: if why == cells::EDGE_FORK && edge_arm == Some(i) { entries.clone() } else { Vec::new() },
            cut: routes.cut_arms.contains(&(key.clone(), i)),
        }).collect();
        if why == cells::EXIT_FORK { for arm in &mut place_arms { arm.exit_stub &= arm.leaves_branch(); if !arm.exit_stub { arm.stub_row = None; } } }
        out.insert(key.clone(), PlaceBranch { forks, why, base_why, parent, fork, join, split, deferred, arms: place_arms, join_cell: join_cells.get(&key).cloned(),
            compiler_join: routes.compiler_joins.get(&key).copied(), binds_at_split, lead, lane: None, fork_cell: fork_cells.get(&key).cloned(),
            live_arm, loop_test: routes.loop_tests.contains(&key) });
    }
    // geo9: an exit's own arm (`cells::exit_arm_key`), for an exit written
    // in no arm that divides its path from the one that goes on: a branch
    // of that one arm, entered on the exit's departure row, that divides the
    // place only as an exit fork does (`cells::EXIT_FORK`), its lane the
    // exit's stub. (Where the exit doesn't end the place there after all,
    // nothing divides it: its path is drawn on the lane it leaves.)
    for key in keys.iter().filter(|k| cells::exit_of_arm_key(k).is_some()) {
        let Some((exit, (row, _))) = cells::exit_of_arm_key(key).and_then(|e| Some((e, exit_arms.get(&e)?))) else { continue };
        let kind = routes.exit_points.iter().find(|e| e.id == exit).map(|e| e.kind);
        let departs = exit_departures.get(&(key.clone(), 0)).is_some_and(|rows| rows.first() == Some(row));
        let fork_cell = cells.cells.iter().find(|((p, r), _)| p.exit == Some(exit) && r == row).and_then(|(_, c)| c.before.clone());
        let arm_legs: Vec<Leg> = legs.keys().filter(|l| leg_arm_list(l).contains(&(key.clone(), 0))).cloned().collect();
        let parent = arm_legs.first().map(|l| Leg(l.0.iter().take_while(|(b, _)| b != key).cloned().collect())).unwrap_or_default();
        let arm = PlaceArm { index: 0, observed: true, nested: Vec::new(), legs: arm_legs, leaves: vec![*row], exits: vec![*row],
            goes_round: kind == Some(ExitKind::Continue), returns: kind == Some(ExitKind::Return), breaks_to: None, goes_to: None, rows: Some((*row, *row)),
            entry: fork_cell.clone(), exit: None, rejoins: false, latch_row: None, exit_stub: departs, stub_row: departs.then_some(*row), entries: Vec::new(), cut: false };
        let why = if departs { cells::EXIT_FORK } else { cells::EXIT_ARM };
        out.insert(key.clone(), PlaceBranch { forks: departs, why, base_why: cells::EXIT_ARM, parent, fork: Some(*row), join: None, split: Some(*row),
            deferred: false, arms: vec![arm], join_cell: None, compiler_join: None, binds_at_split: false, lead: None, lane: None, fork_cell,
            live_arm: None, loop_test: false });
    }
    if crate::text_oracle::v2::enabled() { leave_by_nested(&mut out, routes); }
    out
}

/// An arm every path of which leaves through a branch nested in it (`if a {
/// if b { break; } else { break; } }`) leaves the outer branch too, though no
/// exit is written in the arm itself: its exits are the nested arms'.
fn leave_by_nested(out: &mut BTreeMap<BranchId, PlaceBranch>, routes: &Routes) {
    // The exits (`Routes::exits`) the arm's paths leave `outer` by, when all do.
    fn ways_out(out: &BTreeMap<BranchId, PlaceBranch>, routes: &Routes, outer: &BranchId, key: &BranchId, index: usize,
        within: &mut Vec<BranchId>) -> Option<Vec<usize>> {
        let branch = out.get(key)?;
        let arm = branch.arms.iter().find(|a| a.index == index)?;
        if arm.rejoins || arm.latch_row.is_some() { return None; }
        let written: Vec<usize> = (0..routes.exits.len()).filter(|&e| routes.exits[e].0.arm
            .is_some_and(|a| branch_key(a.branch) == *key && a.index == index)).collect();
        if !written.is_empty() {
            return (arm.exit.is_none() && written.iter().all(|&e| routes.route_of(e).leaves(outer))).then_some(written);
        }
        // (A `break` in it that stays inside the outer arm, out of a labeled
        // block or a loop written there: that path goes on in the arm.)
        let stays = |e: usize| routes.exits[e].0.arm.is_some_and(|a| arm.legs.iter().any(|l| l.0.contains(&(branch_key(a.branch), a.index))))
            && !routes.route_of(e).leaves(outer);
        if (0..routes.exits.len()).any(stays) { return None; }
        if arm.cut { return Some(Vec::new()); }
        // (A guarded arm's attempt reached through its sibling, `k.0/k.1`,
        // lists the branch in itself.)
        within.push(key.clone());
        // (Nested directly in the arm: on every path through it that goes on
        // to it. Nothing after it runs, so it isn't one that comes later.)
        let nested: Vec<&BranchId> = arm.nested.iter().filter(|n| !within.contains(n) && out.get(*n).is_some_and(|b| !b.arms.is_empty())).collect();
        let ways = nested.into_iter().find_map(|n| {
            let ways: Option<Vec<Vec<usize>>> = out[n].arms.iter().map(|a| ways_out(out, routes, outer, n, a.index, within)).collect();
            ways.map(|w| w.concat())
        });
        within.pop();
        ways
    }
    let mut found: Vec<(BranchId, usize, Vec<usize>)> = Vec::new();
    for (key, branch) in out.iter() {
        for arm in branch.arms.iter().filter(|a| a.observed && a.exits.is_empty() && !a.leaves_branch()) {
            if let Some(ways) = ways_out(out, routes, key, key, arm.index, &mut Vec::new()).filter(|w| !w.is_empty()) { found.push((key.clone(), arm.index, ways)); }
        }
    }
    for (key, index, ways) in found {
        let kinds = |k: ExitKind| ways.iter().all(|&e| routes.exits[e].0.kind == k);
        let (goes_round, returns) = (kinds(ExitKind::Continue), kinds(ExitKind::Return));
        let ends_of = |of: &BTreeMap<Leg, usize>| ways.iter().filter_map(|&e| of.get(&Leg(vec![(
            branch_key(routes.exits[e].0.arm?.branch), routes.exits[e].0.arm?.index)])).copied()).collect::<BTreeSet<usize>>();
        let (ends, rounds) = (ends_of(&routes.break_ends), ends_of(&routes.round_ends));
        if std::env::var_os("RV3_NESTED_EXITS").is_some() {
            eprintln!("RV3_NESTED_EXITS {key} {index} forks {} rows {:?} ends {ends:?} round {goes_round} returns {returns}",
                out[&key].forks, ways.iter().map(|&e| routes.exits[e].0.row).collect::<Vec<_>>());
        }
        let Some(arm) = out.get_mut(&key).and_then(|b| b.arms.iter_mut().find(|a| a.index == index)) else { continue };
        arm.exits = ways.iter().map(|&e| routes.exits[e].0.row).collect();
        arm.exits.sort_unstable();
        arm.exits.dedup();
        arm.goes_round = goes_round;
        arm.returns = returns;
        arm.breaks_to = ends.first().copied().filter(|_| ends.len() == 1 && kinds(ExitKind::Break));
        arm.goes_to = rounds.first().copied().filter(|_| rounds.len() == 1 && goes_round);
        // (`exit`: read at the arm's last observed points, its nested exits.)
        arm.exit = None;
    }
}

/// The cover rule: a leg's intervals, less the rows a dividing branch's
/// arms own (strictly between its fork and join, for the leg it leaves)
/// and the unobserved ranges.
pub(crate) fn cover_spans(
    legs: &BTreeMap<Leg, Vec<Interval<Permission>>>, branches: &BTreeMap<BranchId, PlaceBranch>,
    unobserved: &BTreeMap<Leg, Vec<(usize, usize)>>, cell_after: &BTreeMap<(Leg, usize), CellRef>,
    carried: &BTreeMap<Leg, Vec<Carried>>,
) -> Vec<CoverSpan> {
    let mut out = Vec::new();
    for (leg, ivs) in legs {
        // (geo7a2: an exit fork's arms that go on are drawn on the lane it
        // leaves, `arm_drawn_at`: it owns no rows of it.)
        let mut cuts: Vec<(usize, usize)> = branches.values().filter(|b| b.divides() && b.parent == *leg)
            .filter_map(|b| Some((b.fork?, b.join?))).filter(|(f, j)| f < j).collect();
        cuts.extend(unobserved.get(leg).into_iter().flatten().copied());
        for iv in ivs.iter().filter(|iv| live_value(&iv.state) || iv.state.has_value()) {
            // (Rows outside every cut, as maximal runs within the interval.)
            let mut pieces = vec![(iv.from, iv.to)];
            for &(a, b) in &cuts {
                pieces = pieces.into_iter().flat_map(|(p, q)| {
                    if b <= p || a >= q { vec![(p, q)] } else {
                        let mut v = Vec::new();
                        if p < a { v.push((p, a)); }
                        if b < q { v.push((b, q)); }
                        v
                    }
                }).collect();
            }
            for (from, to) in pieces {
                let is_carried = carried.get(leg).is_some_and(|c| c.iter().any(|c| c.row == from));
                out.push(CoverSpan { leg: leg.clone(), from, to, state: iv.state.clone(), origin: cell_after.get(&(leg.clone(), from)).copied(), carried: is_carried });
            }
        }
    }
    out
}

/// One drawn lane of a place (`PlacePlan::lanes`): the trunk, or an arm
/// of a branch that divides the place, nested under the lanes of the
/// dividing arms it lies in.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PlaceLane {
    /// The lane it branches from (`None` for the trunk).
    pub parent: Option<Leg>,
    /// Its arm, for an arm's lane.
    pub arm: Option<ArmId>,
    /// The rows it is stroked over, in row order: maximal runs of one
    /// state, each read from one leg (D11 per lane).
    pub spans: Vec<LaneSpan>,
}

/// A run of rows on a lane, `from` to `to`, in one state.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct LaneSpan {
    pub from: usize,
    pub to: usize,
    pub state: Permission,
    /// The leg (MIR path) whose observation the run shows.
    pub leg: Leg,
    /// How the value arrives at `from`.
    pub arrival: Arrival,
    /// Task A: the sites the run is drawn from.
    pub sites: SpanSites,
    /// D15: the run is a runtime path's jump over rows that never run
    /// (checked-only code, an irrefutable `if let`'s `else`): it carries
    /// the state the path leaves them with to where it comes back, and is
    /// drawn beside those rows, not on them (no state is painted on a row
    /// with no fact of the path's).
    pub jump: bool,
    /// cn2 F6: each row's run's first site (the observation whose state
    /// the row is drawn in), in row order (`lane_plan`).
    #[serde(skip)]
    pub row_sites: Vec<(usize, SiteId)>,
    /// Retain the planner's actual run on either side of a renderer
    /// split, including its leg even if adjacent permissions coincide.
    #[serde(skip)]
    pub pieces: Vec<(usize, Leg, Option<SiteId>, Option<SiteId>)>,
    /// cn2 F6: the cell each row's state is drawn from, by the row it
    /// starts on (`span_cells`, a post-pass over the plan): what the
    /// stroke's text and the contract's lookup both read.
    #[serde(skip)]
    pub cells: Vec<(usize, SpanCell)>,
    /// An existing cut at the closing brace separates the back
    /// edge from an exit to the following statement. Preserve the
    /// original span when the drawing has no such cut.
    #[serde(skip)]
    pub before_latch: Option<Box<(usize, Permission)>>,
}

/// cn2 F6: one cell a stroke is drawn from: its first site's cell (the
/// site's state after, or before for an entry observation; a join's
/// snapshot), and the observation key `(leg, row)` the model's contents
/// of that site are read at.
#[derive(Clone, Debug)]
pub(crate) struct SpanCell {
    pub site: SiteId,
    pub cell: CellRef,
    pub key: (Leg, usize),
}

impl LaneSpan {
    pub(crate) fn piece_state(&self, end: usize) -> &Permission {
        self.before_latch.as_deref().filter(|(row, _)| end <= *row)
            .map_or(&self.state, |(_, state)| state)
    }

    /// cn2 F6: the cell the stroke from `row` (a row of the span) is drawn
    /// from: its row's run's, or the nearest row above's in the span.
    pub(crate) fn cell_at(&self, row: usize) -> Option<&SpanCell> {
        if row < self.from || row >= self.to { return None; }
        self.cells.iter().rev().find(|(r, _)| *r <= row).map(|(_, c)| c)
    }
}

/// The sites one row of a lane is drawn from (`lane_plan`): the
/// observations it runs between, and the rule that chose the row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RowSites {
    pub from: Option<SiteId>,
    pub to: Option<SiteId>,
    pub rule: &'static str,
}

impl SpanSites {
    fn of(row: RowSites) -> Self {
        Self { from: row.from, to: row.to, through: Vec::new(), rules: vec![row.rule] }
    }

    /// The run goes on over another row.
    fn absorb(&mut self, row: RowSites) {
        for s in [row.from, row.to].into_iter().flatten() {
            if Some(s) != self.from && Some(s) != self.to && !self.through.contains(&s) { self.through.push(s); }
        }
        if let Some(to) = row.to {
            if let Some(old) = self.to.filter(|old| *old != to) {
                if Some(old) != self.from && !self.through.contains(&old) { self.through.push(old); }
            }
            self.to = Some(to);
        }
        self.through.retain(|s| Some(*s) != self.to);
        if !self.rules.contains(&row.rule) { self.rules.push(row.rule); }
    }
}

/// The sites a lane's run of rows stands for (`LaneSpan::sites`): the
/// site whose state it shows from `from`, the site it runs into at `to`,
/// the sites it coalesces in between, and the kinds of value-flow edge it
/// is drawn from (`lane_plan`'s runs: `observed`, `entry`, `exit`, ...).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub(crate) struct SpanSites {
    pub from: Option<SiteId>,
    pub to: Option<SiteId>,
    pub through: Vec<SiteId>,
    pub rules: Vec<&'static str>,
}

/// How a lane's run of rows starts (`LaneSpan::arrival`): the typed
/// arrival of a value start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub(crate) enum Arrival {
    /// A boundary of the place on the lane's row (an effect or a lifetime
    /// boundary: a dot).
    Boundary,
    /// The arm's entry: the lane leaves its branch's fork in the arm's
    /// entry cell.
    Fork,
    /// The lane goes on from the join of a branch that divides it, in the
    /// join cell.
    Join,
    /// A row with no MIR of its own on the leg, carried from the leg's
    /// previous cell.
    Carried,
    /// The state changes on a seam (an arm's or a join's edge, a point
    /// with no statement) with no boundary of its own.
    Seam,
}

/// Whether a dividing branch's arm is drawn at `row` (`point`: a mark on
/// the row, which stays the arm's on its join row; else the stroke after
/// the row, which past the join is the lane the branch left's). An arm
/// whose path leaves the branch (`PlaceArm::leaves`: a `break`, a
/// `return`) never reaches the join: its lane ends at its exit, and its
/// path past the exit (a loop's exit, where a `break` goes) is the
/// lane's it goes on to.
fn arm_drawn_at(branch: &PlaceBranch, index: usize, row: usize, point: bool) -> bool {
    // (geo7a2, D48: a branch that divides the place only because an exit
    // departs from it, `cells::EXIT_FORK`, draws only the leaving arm's
    // lane, from the fork to its exit; the arms that go on stay on the lane
    // the branch leaves, which goes on as it did.)
    if cells::stub_fork(branch.why) && !branch.arms.iter().any(|a| a.index == index && a.exit_stub) { return false; }
    let arm = branch.arms.iter().find(|a| a.index == index);
    let end = arm.and_then(PlaceArm::exit_row).or(branch.join);
    // (geo9: an exit stub from its own exit's row, `PlaceArm::stub_row`.)
    let from = arm.and_then(|a| a.stub_row).or(branch.fork);
    from.is_none_or(|f| f <= row) && end.is_none_or(|e| if point { row <= e } else { row < e })
}

/// The lane a leg is drawn on at `row`: its arms of the branches that
/// divide the place, while those are drawn there (`arm_drawn_at`). The
/// drawn-leg collapse: an arm of a branch that doesn't divide the place
/// is drawn on the lane it lies on, and an arm's path past its join (an
/// arm that goes on as the leg the branch left, `if true`'s only arm) on
/// the lane the branch left.
/// (An arm is on the lane only under the lane its branch leaves,
/// `PlaceBranch::lane`: a branch in a condition, a `?` in a let-chain,
/// leaves the lane the condition is drawn on whichever arm a leg names
/// first.)
pub(crate) fn lane_of(branches: &BTreeMap<BranchId, PlaceBranch>, leg: &Leg, row: usize, point: bool) -> Leg {
    let mut lane = Leg::default();
    for (b, i) in leg_arm_list(leg) {
        if branches.get(&b).is_some_and(|pb| pb.forks && pb.lane.as_ref() == Some(&lane) && arm_drawn_at(pb, i, row, point)) {
            lane = arm_lane(&lane, &b, i);
        }
    }
    lane
}

/// geo7a2: the lane a leg is on at `row` as the place's state divisions
/// draw it (`lane_of` through the branches that divide it,
/// `PlaceBranch::divides`): an exit fork's stub is on the lane it leaves.
pub(crate) fn division_lane_of(branches: &BTreeMap<BranchId, PlaceBranch>, leg: &Leg, row: usize) -> Leg {
    let mut lane = Leg::default();
    for (b, i) in leg_arm_list(leg) {
        if branches.get(&b).is_some_and(|pb| pb.divides() && pb.lane.as_ref() == Some(&lane) && arm_drawn_at(pb, i, row, true)) {
            lane = arm_lane(&lane, &b, i);
        }
    }
    lane
}

/// geoR: the lane a boundary's mark is drawn on: its leg's at its row
/// (`lane_of`), or past the join for an end after the join
/// (`ModelBoundary::after_join`).
pub(crate) fn mark_lane(branches: &BTreeMap<BranchId, PlaceBranch>, b: &ModelBoundary) -> Leg {
    b.after_join.clone().unwrap_or_else(|| lane_of(branches, &b.leg, b.row, true))
}

/// An arm's lane label: the lane its branch leaves, then the arm.
pub(crate) fn arm_lane(lane: &Leg, key: &BranchId, index: usize) -> Leg {
    lane.child(*key, index)
}

/// geoM: a leg's first observation on or after a `break`'s target row
/// `end` (and after the `break`'s own row), its join site there if the row
/// has one (the merged state lands after the row's other points).
fn at_target<'p>(ps: &'p [Observation], end: usize, after: usize, merge_sites: &BTreeSet<SiteId>) -> Option<&'p Observation> {
    let first = ps.iter().find(|o| o.row >= end && o.row > after)?;
    ps.iter().find(|o| o.row == first.row && merge_sites.contains(&o.site)).or(Some(first))
}

/// The lane rule (D11 per lane): the model's drawn lanes and their
/// resolved cover.
/// - Each dividing branch leaves the lane of its parent leg at its fork
///   (`PlaceBranch::lane`), and has one lane per arm, every arm of it.
/// - Task B2: what a lane shows is built from the place's value-flow edges
///   on each route (leg), not ranked per row: a run goes from a site to the
///   next site its route reaches (the leg's next observation, an arm's
///   first from its fork, an arm's join from its last, a loop's closing
///   brace from a pass's last), in the state the edge carries, and is drawn
///   on the lane the route is drawn on there (`lane_of`), except inside a
///   dividing branch on the lane it leaves (its arms own those rows). A
///   point with no cell starts no state (unobserved ranges are never
///   stroked through). A run never crosses a site: each site, an effect's
///   included, ends one run and starts the next; a lane's spans join runs
///   that hold one state (the renderer cuts strokes at every mark).
/// - Where several routes' runs cover a row of a lane (the undivided paths
///   D10 draws on one lane), the structure decides: the route that goes on
///   over one that leaves; the route whose code the row is over one that
///   jumps past it; a run along its route over one across a branch nested
///   in it; then the deepest route. The lane is stroked where the state
///   holds a value in use.
/// - D15: rows that never run are jumped, not painted.
// `lane_plan` lives in `draw_model/lanes.rs`.

/// cn2 F6 (a post-pass over `lane_plan`'s spans, which it doesn't
/// change): the cell each row of a span is drawn from, its run's first
/// site's. A site's cell is its state after (an observation's output, a
/// join's snapshot), or before where it has no after (an entry); its
/// contents are read at the site's own leg and row.
/// geo7c: a value held to its scope's end past a join or a loop's end.
/// The scope-end cleanup at the closing brace is observed on a leg whose
/// previous observation is elsewhere (an arm's, a loop pass's, the join's
/// on another leg), so the lane plan has no run into it: the line stopped
/// at the join and the drop dot floated, though the place holds the value
/// there (`if true { s5 = … }`, `x if false => drop(s)`: s held until `}`).
/// Such a run is drawn from the last join or loop end before the cleanup
/// where the lane holds the value (its stroke or its arms end there, or its
/// cell leaves the value there) to the cleanup's row, in the state the
/// cleanup's observation enters with, when the cell table agrees: a cell
/// drawn on the lane holds a value in use entering the row, every cell
/// drawn on the lane between holds one, and no stroke of the place is drawn
/// between.
fn scope_end_runs(arena: &SiteArena, lanes: &mut BTreeMap<Leg, PlaceLane>, boundaries: &[ModelBoundary], cells: &cells::PlaceCells,
    branches: &BTreeMap<BranchId, PlaceBranch>, points: &BTreeMap<Leg, Vec<Observation>>) {
    // (The rows of the place's scope-end cleanups: a drop, a scope end or a
    // storage end, and nothing else.)
    let ends: BTreeSet<usize> = boundaries.iter().filter(|b| matches!(b.structure, "cleanup" | "fn_exit") && !b.effects.is_empty()
        && b.effects.iter().all(|e| matches!(e, EffectKind::Drop | EffectKind::ScopeEnd | EffectKind::StorageDead))).map(|b| b.row).collect();
    let strokes: Vec<(usize, usize)> = lanes.values().flat_map(|l| l.spans.iter()).filter(|sp| sp.from < sp.to).map(|sp| (sp.from, sp.to)).collect();
    let on_lane = |lane: &Leg, row: usize| -> Vec<&cells::Cell> { cells.cells.iter().filter(|((path, r), c)| *r == row && c.runs && path.exit.is_none()
        && cells::drawn_lane_of(branches, &path.arms(), row) == *lane).map(|(_, c)| c).collect() };
    let holds = |p: &Option<Permission>| p.as_ref().is_none_or(live_value);
    // (The rows a join or a loop's end is drawn on.)
    let mut joins: BTreeMap<usize, Vec<SiteId>> = BTreeMap::new();
    for b in boundaries.iter().filter(|b| matches!(b.structure, "join" | "loop_end")) {
        joins.entry(b.row).or_default().extend(&b.sites);
    }
    for (lane, l) in lanes.iter_mut() {
        let mut added = Vec::new();
        for &row in &ends {
            // (Nothing on the lane reaches the row already.)
            if l.spans.iter().any(|o| o.from < o.to && o.from <= row && row <= o.to) { continue; }
            // (The last join or loop end before the row where the lane holds
            // the value: a stroke of the lane ends there, a branch dividing
            // the lane joins there, or a cell drawn on the lane leaves it in
            // use there.)
            let held_at = |f: usize| l.spans.iter().any(|o| o.from < o.to && o.to == f && live_value(&o.state))
                || branches.values().any(|pb| pb.divides() && pb.lane.as_ref() == Some(lane) && (pb.join == Some(f) || pb.compiler_join == Some(f)))
                || on_lane(lane, f).iter().any(|c| c.after.as_ref().is_some_and(live_value));
            let Some((&from, sources)) = joins.range(..row).next_back().filter(|&(&f, _)| held_at(f)) else { continue };
            let prev_to = l.spans.iter().filter(|o| o.from < o.to && o.to <= from).max_by_key(|o| o.to).and_then(|o| o.sites.to);
            let entering = on_lane(lane, row).iter().any(|c| c.before.as_ref().is_some_and(live_value));
            let between = (from + 1..row).all(|r| on_lane(lane, r).iter().all(|c| holds(&c.before) && holds(&c.after)));
            let clear = strokes.iter().all(|&(f, t)| t <= from || f >= row);
            if !(entering && between && clear) { continue; }
            // (The cleanup's observation on a leg drawn on the lane there,
            // holding a value: the run's state and site.)
            let Some((leg, obs)) = points.iter().flat_map(|(leg, ps)| ps.iter().map(move |o| (leg, o)))
                .find(|(leg, o)| o.row == row && o.state.as_ref().is_some_and(live_value) && lane_of(branches, leg, row, true) == *lane) else { continue };
            let Some(state) = obs.state.clone() else { continue };
            // Keep the geometric parent, but start its claim at the
            // actual join of the cleanup leg. The preceding painted
            // run can stop before the branch that assigns this value.
            let inputs: BTreeSet<_> = sources.iter().copied().filter(|&id|
                matches!(arena.get(id).origin, SiteOrigin::Control { role: "join", point: Some(_), .. })
            ).collect();
            let start = match inputs.len() {
                1 => inputs.first().copied(),
                0 => l.spans.iter().find(|o| o.from < o.to && o.to == from).and_then(|o| o.sites.to),
                _ => None,
            };
            added.push(LaneSpan { before_latch: None, from, to: row, state, leg: leg.clone(), arrival: Arrival::Carried,
                sites: SpanSites { from: prev_to, to: Some(obs.site), through: Vec::new(), rules: vec!["scope_end"] },
                jump: false, pieces: vec![(from, leg.clone(), start, Some(obs.site))], row_sites: vec![(from, obs.site)], cells: Vec::new() });
        }
        if !added.is_empty() {
            l.spans.extend(added);
            l.spans.sort_by_key(|sp| (sp.from, sp.to));
        }
    }
}

pub(crate) fn span_cells(arena: &SiteArena, lanes: &mut BTreeMap<Leg, PlaceLane>) {
    for lane in lanes.values_mut() {
        for span in &mut lane.spans {
            span.cells = span.row_sites.iter().filter_map(|&(row, site)| {
                let s = arena.get(site);
                let cell = s.after.or(s.before)?;
                let leg = arena.routes.get(s.route.0 as usize).map(|r| r.drawn.clone())?;
                Some((row, SpanCell { site, cell, key: (leg, s.preferred_row) }))
            }).collect();
        }
    }
}

/// A row a leg's state is carried to: from the MIR cell at `from` on the
/// same leg (`at`, its location), to the next effect, join or fork row.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Carried {
    pub row: usize,
    pub from: usize,
    #[serde(serialize_with = "serialize_optional_location")]
    pub at: Option<Location>,
    pub to: &'static str,
}

/// An explicit or indirect write carried into the `DrawModel` (from
/// `BodyFacts::writes` and MIR writes through `&mut` references).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct ModelWrite {
    pub row: usize,
    #[serde(serialize_with = "serialize_location")]
    pub at: Location,
    /// The written column (`x`, `p.a`), when the write targets a column directly.
    pub dest: Option<String>,
    /// The `&mut` reference column written through (`*r = ...`, `self.n = ...`).
    pub through_ref: Option<String>,
    /// Columns whose values are mutated through `through_ref`.
    pub written_targets: Vec<String>,
    pub copy: bool,
    pub direct: bool,
    pub replacing_how: Option<DropHow>,
}

/// A store through a reference no variable holds (`*v.get_mut(0).unwrap() = ..`,
/// `v[0] = ..`: a call's result), into what the columns it mutably borrows
/// own: the written place as the student wrote it, and, from drop
/// elaboration, whether the store drops the old value there first.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct OwnerWrite {
    pub row: usize,
    #[serde(skip)]
    pub at: rustc_middle::mir::Location,
    /// The columns whose values the reference mutably borrows (the lenders
    /// of the mutable loans every value of the reference carries).
    pub columns: Vec<String>,
    /// The assignment's left side as written (`v[0]`, `*names.get_mut(0).unwrap()`).
    pub place: String,
    pub drops_old: bool,
    /// A compound update (`+=`) rather than a store of a new value.
    pub update: bool,
    /// The reference comes from an `IndexMut` call, which panics instead of
    /// returning for an index out of bounds: the store runs only if it returns.
    pub indexed: bool,
    /// tr2: the replacement as the student wrote it, where it is a call's
    /// result (`the value String::from returns`) or a variable (`s`); else
    /// the named place MIR copies or moves it from (`a copy of *z`).
    pub value: Option<String>,
    /// agg1: the store goes on through a reference read out of the borrowed
    /// place (`*slots[0] += 1`: MIR `(*(*_t))`), so it changes what that
    /// stored reference points to, not the columns' own value.
    pub through_stored_ref: bool,
    /// Whether the written place's type needs drop ("resource", #484).
    pub resource: bool,
}

/// A pattern binding borrows a projected payload at this assignment. Its
/// parent loan may have started at the match head; that is a different effect.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct PayloadBorrow {
    #[serde(serialize_with = "serialize_location")]
    pub at: Location,
    pub column: String,
    pub label: place_wording::PlacePhrase,
    pub mutable: bool,
}

/// A compiler temporary tracked as a model place (`BodyFacts::temps` and
/// `Fact::TempDrop`), linking `Lender::Temporary(local)` to its synthetic place.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct TempPlaceModel {
    pub local: usize,
    pub name: String,
    pub row: usize,
    pub extended: bool,
    pub held_by: Vec<String>,
    /// The expression that makes it, as written (`TempInfo::what`).
    pub what: String,
    /// The callee whose result it holds from its creation (`TempInfo::returned_by`).
    pub returned_by: Option<String>,
    /// The MIR call terminator producing `returned_by`, when unique.
    #[serde(skip)]
    pub returned_by_call: Option<rustc_middle::mir::Location>,
    /// A `for` loop's iterator.
    pub iterator: bool,
    /// D22: the call a `for` loop makes (`IntoIterator::into_iter`, which
    /// the student didn't write) whose result it holds from its creation.
    #[serde(skip)]
    pub for_loop_call: Option<rustc_middle::mir::Location>,
    /// The stores that make that call's operand (`_5 = Range { start: 0,
    /// end: copy n }`, `_7 = move v`): what the loop takes in.
    #[serde(skip)]
    pub for_loop_inputs: Vec<rustc_middle::mir::Location>,
    /// Dropped where its enclosing statement ends (`TempInfo::statement_scope`).
    pub statement_scope: bool,
    /// That statement is a destructuring assignment's desugared `let`
    /// (`TempInfo::assign_desugar`).
    pub assign_desugar: bool,
    /// Its type needs drop (G2: it owns a resource).
    pub needs_drop: bool,
    /// The model states its creation (`TempInfo::created_at`): its line
    /// starts at an `Init` effect there.
    pub created: bool,
    /// The moves out of it (`TempInfo::moves`), each its place's `Move` effect.
    #[serde(skip)]
    pub moves: Vec<TempMoveModel>,
    /// vfix5: where it is given its value (`TempInfo::created_at`), for
    /// the condition of a `&&`/`||` part it is made in.
    #[serde(skip)]
    pub created_at: Vec<rustc_middle::mir::Location>,
}

/// A move out of a temporary, or out of a part of it (`TempMove`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TempMoveModel {
    /// A downcast projects a payload only on the matching variant.
    pub variant: bool,
    pub at: rustc_middle::mir::Location,
    /// The part moved, as a field suffix of the temporary (`.1`), when
    /// it is not the whole value.
    pub part: Option<String>,
    pub whole: bool,
    /// Its destination as `Fact::Move` names one (a variable, `f()`).
    pub to: Option<String>,
    /// What the temporary still owns after it.
    pub after: super::schema::TempValue,
    /// The whole value moves into a larger temporary this move creates
    /// (`(z, ((pair(), 0), 0))`'s tuples): how a text names that value, and
    /// whether what stays of it there is dropped with the outermost one
    /// (no later move takes that one whole).
    pub staged_in: Option<(String, bool)>,
    /// rgap (#1884, lfS 7): where `staged_in` stages the value, the later
    /// moves out of the outermost temporary that take a part of it (`s`
    /// of `(_, (((s, _), _), _))` takes field 0 of `pair()`'s value): each
    /// one's location and source row, the part as written (`field 0`,
    /// `field name`), its destination, and what of this value the
    /// outermost temporary still holds after it.
    pub staged_takes: Vec<StagedTake>,
}

/// `TempMoveModel::staged_takes`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct StagedTake {
    pub at: rustc_middle::mir::Location,
    pub row: usize,
    pub part: String,
    pub to: String,
    pub destination: Option<PlaceId>,
    pub rest: super::schema::TempValue,
}

/// `TempMoveModel::staged_takes`: follows `m`'s value through each
/// enclosing temporary built around it (as `staged_in`), keeping its field
/// path there, and reads the outermost one's part moves under that path
/// (`TempMove::enclosing` gives what each enclosing field keeps).
fn staged_takes<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, m: &super::schema::TempMove) -> Vec<StagedTake> {
    use super::schema::{EndProjection, TempValue};
    fn staging<'a>(facts: &BodyFacts, m: &'a super::schema::TempMove) -> Option<&'a super::schema::PlaceId> {
        m.from.projection.is_empty().then_some(m.into.as_ref()).flatten()
            .filter(|into| facts.temporary(into.local).is_some_and(|c| c.created_at == [m.at]))
    }
    let Some(into) = staging(facts, m) else { return Vec::new() };
    let (mut outer, mut path) = (into.local, into.projection.clone());
    let mut seen = BTreeSet::from([outer]);
    while let Some(next) = facts.temporary(outer).and_then(|t| t.moves.iter().find_map(|m| staging(facts, m))) {
        if !seen.insert(next.local) { break; }
        let mut p = next.projection.clone();
        p.extend(path);
        (outer, path) = (next.local, p);
    }
    let Some(container) = facts.temporary(outer) else { return Vec::new() };
    // (The type at `path` inside the outermost temporary, and the part's
    // words below it: a tuple's index, a struct's field name.)
    let mut ty = body.local_decls[outer].ty;
    let mut variant: Option<rustc_abi::VariantIdx> = None;
    let step = |ty: rustc_middle::ty::Ty<'tcx>, variant: Option<rustc_abi::VariantIdx>, e: &EndProjection| -> Option<(rustc_middle::ty::Ty<'tcx>, Option<rustc_abi::VariantIdx>, Option<String>)> {
        match (ty.kind(), e) {
            (rustc_middle::ty::TyKind::Tuple(fs), EndProjection::Field(i)) => Some((*fs.get(*i)?, None, Some(i.to_string()))),
            (rustc_middle::ty::TyKind::Adt(def, args), EndProjection::Field(i)) => {
                let v = if def.is_enum() { def.variant(variant?) } else { def.non_enum_variant() };
                let f = v.fields.get(rustc_abi::FieldIdx::from_usize(*i))?;
                Some((crate::facts::type_parts::field_ty(tcx, body, f, args), None, Some(f.name.to_string())))
            }
            (rustc_middle::ty::TyKind::Adt(def, _), EndProjection::Downcast(v)) if def.is_enum() => Some((ty, Some(rustc_abi::VariantIdx::from_usize(*v)), None)),
            _ => None,
        }
    };
    for e in &path {
        let Some((t, v, _)) = step(ty, variant, e) else { return Vec::new() };
        (ty, variant) = (t, v);
    }
    let sm = tcx.sess.source_map();
    let mut out = Vec::new();
    for om in &container.moves {
        if om.from.projection.len() <= path.len() || !om.from.projection.starts_with(&path) { continue; }
        let Some(to) = om.to.clone().filter(|t| !t.ends_with("()") && !t.starts_with('<')) else { continue };
        let (mut t, mut v) = (ty, variant);
        let mut words = Vec::new();
        for e in &om.from.projection[path.len()..] {
            let Some((nt, nv, w)) = step(t, v, e) else { words.clear(); break };
            (t, v) = (nt, nv);
            if let Some(w) = w { words.push(w); }
        }
        if words.is_empty() { continue; }
        let rest = om.enclosing.iter().find(|(p, _)| p.local == outer && p.projection == path).map(|(_, r)| *r).unwrap_or(TempValue::Empty);
        let row = sm.row_of(body.source_info(om.at).span.source_callsite()).0;
        let part = format!("field {}", words.join("."));
        out.push(StagedTake { at: om.at, row, part, to, destination: om.into.clone(), rest });
    }
    out
}

/// `TempMoveModel::staged_in`: a whole move into an aggregate temporary
/// that the move itself creates, followed through each enclosing
/// temporary built the same way (`TempInfo::created_at`).
fn staged_in<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, m: &super::schema::TempMove) -> Option<(String, bool)> {
    let staging = |m: &super::schema::TempMove| m.from.projection.is_empty().then_some(m.into.as_ref()).flatten()
        .and_then(|into| facts.temporary(into.local)).filter(|c| c.created_at == [m.at]);
    let container = staging(m)?;
    let noun = aggregate_noun(tcx, body.local_decls[container.local].ty)?;
    let mut outer = container;
    let mut seen = BTreeSet::from([outer.local]);
    while let Some(next) = outer.moves.iter().find_map(|m| staging(m)) {
        if !seen.insert(next.local) { break; }
        outer = next;
    }
    Some((noun, !outer.moves.iter().any(|m| m.from.projection.is_empty())))
}

/// A fact effect the model does not place, and why.
#[derive(Debug, Serialize)]
pub(crate) struct Unplaced {
    pub kind: EffectKind,
    pub row: usize,
    pub place: String,
    pub reason: &'static str,
}

#[derive(Debug, Default, Serialize)]
pub(crate) struct Coverage {
    pub effects: usize,
    pub placed: usize,
    /// Effects the drawing never shows by design (unwind routes).
    pub not_drawn: usize,
    pub unplaced: Vec<Unplaced>,
}

/// M0's identity census of one body (exported to the contract report):
/// how many effects carry each identity handle, and the value-flow results.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct IdentityCensus {
    /// Fact effects and storage ends, excluding unwind routes.
    pub effects: usize,
    /// With a typed place slot, a loan slot, or neither.
    pub with_place: usize,
    pub with_loan: usize,
    pub untyped: usize,
    /// Reached by a successor edge in their occurrence; by a checked-only
    /// edge; on an unwind route (never drawn).
    pub with_edge: usize,
    pub checked_only: usize,
    pub cleanup: usize,
    /// Attached to a drawn boundary with its exact before/after cells, or not.
    pub with_cells: usize,
    pub without_cells: usize,
    /// Boundaries with effects but no MIR occurrence (entry, exit, cleanup rows).
    pub structural_boundaries: usize,
    /// Arrow records, and those carrying an effect identity.
    pub arrows: usize,
    pub arrows_with_effect: usize,
    /// Arrows from part of a call result: described exactly, or not.
    pub call_parts: usize,
    pub call_parts_described: usize,
    /// Transfers that are one of a complete set of alternative sources.
    pub alternatives: usize,
    /// Reference cells by what the model knows they contain ("known", or why not).
    pub contents: BTreeMap<String, usize>,
    /// The same cells by the value-flow result's class.
    pub provenance: BTreeMap<super::flow::Class, usize>,
    /// V2: actual reference-target outcomes, after interpreting typed calls.
    pub reference_provenance: BTreeMap<super::flow::Class, usize>,
    /// Arrow records with an endpoint that is no displayed column, call or
    /// caller (the model's, before any routing).
    pub endpoints_unresolved: usize,
}

#[derive(Debug, Serialize)]
pub(crate) struct ReleaseNote {
    pub ends: Vec<usize>,
    pub body: BodyId,
    #[serde(serialize_with = "serialize_optional_location")]
    pub at: Option<Location>,
    pub edge: Option<MirEdge>,
    pub arrow: Arrow,
    pub leg: Leg,
    pub condition: ReleaseCondition,
    pub holder_proven: bool,
}

/// The compiler-resolved reason an end is conditional. A displayed arm
/// label must not replace the stronger guard or macro execution condition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum ReleaseCondition { MatchGuardFails, Alternative, MacroAlternative }

/// One runtime transfer the census inventories (D53): a `Move`, `Copy`,
/// `Borrow` or `BorrowEnd` fact, or a parameter's part arriving from the
/// caller. Its row, endpoints as the facts name them, how (`move`, `copy`,
/// `borrow`, `end`, `param`), loan kind, effect identity, and whether its
/// block runs; for a value given to a compiler temporary, where the MIR
/// takes it (`consumer`).
#[derive(Debug, Serialize)]
pub(crate) struct InventoryTransfer {
    pub row: usize,
    pub from: String,
    pub to: String,
    pub how: &'static str,
    pub loan_kind: Option<super::semantics::LoanKind>,
    pub id: EffectId,
    pub runs: bool,
    pub consumer: Option<transfer_census::Consumer>,
}

#[derive(Debug, Serialize)]
pub(crate) struct BodyModel {
    /// Exact site of an assignment to a pattern binding, used for placement.
    #[serde(skip)]
    pub(crate) committed_arms: BTreeMap<Location, (BranchId, usize)>,
    /// Compiler identity even for a body with no arrows or effects.
    #[serde(skip)]
    pub body_id: BodyId,
    /// Shared MIR topology for mapping per-place arrivals to join edges.
    #[serde(skip)]
    pub(crate) arrival_cfgs: [Option<super::claims::Cfg>; 4],
    /// hfix1 C4: which variables rustc counts as used after each row, and
    /// which hold each loan (`NllRows`).
    #[serde(skip)]
    pub(crate) nll_rows: crate::facts::nll_uses::NllRows,
    #[serde(skip)]
    pub(crate) place_words: BTreeMap<PlaceId, String>,
    #[serde(skip)]
    pub(crate) place_phrases: BTreeMap<PlaceId, place_wording::PlacePhrase>,
    /// Static item names keyed by `DefId`.
    #[serde(skip)]
    pub(crate) static_words: std::collections::HashMap<rustc_hir::def_id::DefId, String>,
    /// Exact declaration bridge for repeated MIR lowerings of a binding.
    #[serde(skip)]
    pub(crate) endpoint_columns: BTreeMap<PlaceId, PlaceId>,
    /// Metadata for every call occurrence (and macro borrow site) in this body,
    /// keyed by MIR `Location`.
    #[serde(skip)]
    pub(crate) calls: BTreeMap<Location, CallInfo>,
    /// d46r1: each MIR location inside a macro invocation, by the
    /// invocation's canonical location (`calls`' key for the macro): the
    /// calls of one `println!` are one call.
    #[serde(skip)]
    pub(crate) macro_sites: BTreeMap<Location, Location>,
    /// Task A: the body's site arena.
    pub sites: SiteArena,
    /// geo6a A1 (computed only, D54): the body's ways out of its scopes.
    /// cn2 F7 names an exit by its `ExitPoint`.
    #[serde(skip)]
    pub exit_points: Vec<exits::ExitPoint>,
    /// Task A: every fact effect's identity and edge, indexed by
    /// `EffectIx`.
    pub effect_ids: Vec<(EffectId, EdgeKind)>,
    pub ends: Vec<EndOccurrence>,
    pub function: String,
    /// Every drop outcome, including hidden projections and unwind routes.
    pub drop_records: Vec<DropRecord>,
    /// CR21: per named local, the note a drop of its value appends, from
    /// the local's MIR type (`ty_notes::drop_note`): the reference-count
    /// note of an `Rc`, or what else it drops. Absent when it has none.
    #[serde(skip)]
    pub drop_notes: BTreeMap<Local, crate::svg_generator::hover_messages::DropNote>,
    /// The exact places represented by columns, including Box fields.
    #[serde(skip)]
    pub column_places: BTreeSet<PlaceId>,
    /// T2: each call (by location) that makes another `Rc`/`Arc` owner of
    /// the same value (`Rc::clone`, `Rc::downgrade`), from its resolved
    /// callee (#373). Reference counts aren't modelled.
    #[serde(skip)]
    pub rc_calls: BTreeMap<Location, crate::svg_generator::data::RcCall>,
    /// D17: each written call's name for its result (`written_callee_at`),
    /// by call occurrence (`bb3[4]`).
    #[serde(skip)]
    pub written_calls: BTreeMap<Location, String>,
    /// lfN (D22): the written calls whose name there is a bare method,
    /// because their receiver is a chain (`s.split('l').map`, named `map`):
    /// an arrow title names their result "the value returned by map",
    /// never the bare method as a source.
    #[serde(skip)]
    pub chained_methods: BTreeSet<Location>,
    /// lfN: each `for` loop's iterator, the desugaring's storage local
    /// (`IteratorStorage::storage`), by index: a holder there is "the
    /// `for` loop's iterator", never its MIR name `iter`.
    #[serde(skip)]
    pub loop_iterators: BTreeSet<usize>,
    /// D46.4: each call's result type as a hand-off names it
    /// (`result_type_name`), by call occurrence.
    #[serde(skip)]
    pub result_types: BTreeMap<Location, String>,
    /// D31 (b): bindings that go out of scope at the end of each pass of a
    /// loop (`Routes::pass_locals`).
    #[serde(skip)]
    pub pass_locals: BTreeSet<Local>,
    /// D33: those some pass doesn't create (`Routes::pass_locals_partial`).
    #[serde(skip)]
    pub pass_locals_partial: BTreeSet<Local>,
    /// txfix2: binding storage ends and whether each ends a pass
    /// (`Routes::pass_deads`).
    #[serde(skip)]
    pub pass_deads: BTreeMap<(Location, Local), bool>,
    pub first_line: usize,
    pub last_line: usize,
    #[serde(serialize_with = "serialize_display_places")]
    pub places: PlaceModels,
    /// The places keyed by MIR local and projection: one per binding,
    /// so same-name bindings stay apart. A field column is keyed by its
    /// full local/projection. `places` keeps presentation groups keyed by
    /// the exact set of places that share a displayed column.
    pub places_by_local: PlaceModels,
    pub arrows: Vec<Arrow>,
    /// One occurrence record per arrow emitted (`ArrowRecord`).
    pub arrow_records: Vec<ArrowRecord>,
    /// geo6 (d): each arrow's drawn instances, one per distinct effect
    /// (`arrow_instances`).
    pub arrow_instances: Vec<ArrowInstance>,
    /// Each arrow record's place in execution order (`ArrowInstance::exec`),
    /// by its index in `arrow_records`.
    #[serde(skip)]
    pub record_exec: Vec<Option<(usize, usize)>>,
    /// R9 (lfU): each arrow record's records of the same row that run on a
    /// path exclusive of its own (`records_apart`), by index in
    /// `arrow_records`: the arms of a one-line conditional, `if c { a = f }
    /// else { b = h }`.
    #[serde(skip)]
    pub record_apart: Vec<BTreeSet<usize>>,
    /// Ends on a different path from the holder's drawn continuation (D10/D12).
    pub release_notes: Vec<ReleaseNote>,
    /// Exact source/receiver clauses keyed by MIR local and occurrence.
    pub transfers: Vec<transfers::Transfer>,
    /// lfS (R8, K9): the staged transfers, by index in `transfers`, that
    /// write an arm's value into a conditional's result temporary, which
    /// MIR stores in the destination after the branches join (`result =
    /// if c { String::from(..) } else { .. }`), as `staged_branch_result`
    /// marks arrow records: a call's result has no arrow.
    pub branch_result_transfers: BTreeSet<usize>,
    /// txfix3 item 4: the arms of loop tests whose path goes on after the
    /// loop (`continuations`): `if n == 6 { …; break j; }`. Code written in
    /// such an arm runs only on the pass that leaves the loop.
    pub loop_exit_arms: BTreeSet<(BranchId, usize)>,
    /// Switches resolved to a written while or while let in HIR.
    #[serde(skip)]
    pub while_tests: BTreeSet<BranchId>,
    /// Bindings given a newly built aggregate, with its operands.
    pub constructions: Vec<transfers::Construction>,
    /// D13's operator/condition-copy exemptions, decided at MIR occurrences.
    pub transfer_exemptions: Vec<(Occurrence, &'static str)>,
    /// Every `Move`, `Copy` and `Borrow` fact (the transfer census's inventory).
    pub transfer_inventory: Vec<InventoryTransfer>,
    /// lfM (R2): the ends `reborrow_kill` leaves undrawn (a reborrow through
    /// a reference killed at the reference's `StorageDead` while its holder
    /// keeps the loan it was made through): the base loan's own end, at the
    /// holder's last use, states the release.
    #[serde(skip)]
    pub reborrow_kills: BTreeSet<EffectId>,
    /// D53: the parts of parameters the body's patterns bind, from the
    /// caller (`transfer_census::param_arrivals`).
    #[serde(skip)]
    pub param_arrivals: Vec<transfer_census::ParamArrival>,
    /// D53: the parameters the body never reads (`transfer_census::unused_args`).
    #[serde(skip)]
    pub unused_args: BTreeSet<Local>,
    /// D53: the statements that read out of a union's field (`transfer_census::union_reads`).
    #[serde(skip)]
    pub union_reads: BTreeSet<rustc_middle::mir::Location>,
    /// txfix14: the statements that store into a union's field (`transfer_census::union_writes`).
    #[serde(skip)]
    pub union_writes: BTreeSet<rustc_middle::mir::Location>,
    /// The blocks that run (`running_blocks`, no cleanup): a transport
    /// elsewhere is in code that never runs (D46.2).
    #[serde(skip)]
    pub running: BTreeSet<rustc_middle::mir::BasicBlock>,
    pub coverage: Coverage,
    /// The function's first line, as the annotation census names it.
    pub fn_line: usize,
    /// Every effect with the row the model draws it on, for the clause
    /// coverage census (`RV3_DRAW_MODEL_EFF`).
    pub effects: Vec<ModelEffect>,
    /// Each branch's fork and join rows, keyed as leg labels key branches
    /// (`{:?}` of the branch's local id). The join row is the table's, or
    /// where the branch's arms actually end when the table has none: a
    /// loop's last row, or the exit row of the arm that goes on when its
    /// siblings leave (`break`, `return`, `let … else`).
    pub branch_rows: BTreeMap<BranchId, (Option<usize>, Option<usize>)>,
    /// Each arm's own source rows, first to last (`Routes::arm_rows`), by
    /// branch key and arm index.
    #[serde(skip)]
    pub arm_rows: BTreeMap<(BranchId, usize), (usize, usize)>,
    /// vfix14a2 (NC6): `Routes::arm_tests`.
    #[serde(skip)]
    pub arm_tests: BTreeMap<rustc_middle::mir::Location, BranchId>,
    /// The arm each later test of a condition is drawn on: `b` of `a && b`
    /// on the first, of `a || b` on the other.
    #[serde(skip)]
    pub test_sides: BTreeMap<rustc_middle::mir::Location, usize>,
    /// Parameter columns and their whole MIR argument's Copy classification.
    /// Fields arrive with that argument, never as separate caller transfers.
    #[serde(serialize_with = "serialize_params")]
    pub params: BTreeMap<PlaceId, ParamPart>,
    /// Whether the body's MIR return type is `()`.
    pub return_is_unit: bool,
    /// Whether the body's MIR return type is `Copy`.
    pub return_is_copy: bool,
    pub return_is_ref: bool,
    /// The caller sees this type after all return coercions/reborrows.
    pub return_type: super::semantics::ValueType,
    pub return_paths: Vec<edge_truth::ReturnPath>,
    /// Explicit and write-through-reference writes in this body.
    pub writes: Vec<ModelWrite>,
    /// Writes through a reference no variable holds (`OwnerWrite`).
    pub owner_writes: Vec<OwnerWrite>,
    pub payload_borrows: Vec<PayloadBorrow>,
    /// Tracked temporaries keyed by MIR local index (`Lender::Temporary`).
    pub temporaries: BTreeMap<usize, TempPlaceModel>,
    /// Each compiler temporary's value type (no named fact column).
    #[serde(serialize_with = "serialize_synthetic_types")]
    pub synthetic_types: BTreeMap<PlaceId, super::semantics::ValueType>,
    /// Holders named without their enum variant, with their typed words
    /// (`BodyFacts::payload_holders`).
    pub payload_holders: BTreeMap<String, place_wording::PlacePhrase>,
    /// Loans a call stores in its mutable receiver (`rows.push(&row)`: the
    /// signature ties the argument to `*self` and its normal return stores
    /// it), with the receiver's name.
    /// agg4 (STORE): every call that stores the loan in its receiver, in
    /// MIR order (`v.store(&mut j, &k)` stores k's loan in v; `out.push(first(&v))`
    /// stores it again, in out): one map entry per loan lost the first.
    /// The flag: the receiver gets the argument's own value (txfix27
    /// C077), not a reference the callee made from it.
    pub stored_in_receiver: BTreeMap<usize, Vec<ReceiverStore>>,
    /// A vector of shared references can extend a mutable loan without
    /// providing a mutable reference to the element's referent.
    #[serde(skip)]
    pub shared_vectors: BTreeSet<rustc_middle::mir::Local>,
    /// Each entry is a tuple of shared references. A loan carried
    /// through an entry can still be exclusive at its origin.
    #[serde(skip)]
    pub shared_tuple_vectors: BTreeSet<rustc_middle::mir::Local>,
    /// Vec of pairs of references with different access. The index
    /// identifies the shared component, independently of any input loan.
    #[serde(skip)]
    pub mixed_pairs: BTreeMap<rustc_middle::mir::Local, usize>,
    /// An explicit PlaceMention in MIR reads no data. Label the visualizer’s use marker accordingly.
    #[serde(skip)]
    pub mentions: BTreeMap<Location, rustc_middle::mir::Local>,
    /// Loans whose reference is stored through another reference, and
    /// where that one points (`*refs.get_mut(0).unwrap() = &t1`: an
    /// element of refs).
    pub stored_through: BTreeMap<usize, ReferenceTarget>,
    /// K2 (lfG1, D2): (loan, holder column) where the holder is a `&mut`
    /// argument a call's signature ties the loan to but which receives no
    /// reference (the call's summary stores nothing into it): the borrow
    /// checker keeps the lender borrowed while the holder is in use, but
    /// the holder never refers to it.
    pub tied_only: BTreeSet<(usize, PlaceId)>,
    /// The places of columns that draw several locals, keyed by their MIR places, where
    /// those aren't every binding of the name (`places` has that union).
    pub places_by_locals: PlaceModels,
    /// The `for` loops' heads (`for_loop_heads`).
    pub loop_heads: BTreeMap<BranchId, (usize, usize)>,
    /// fubatch1 item 3: the closing-brace rows of the loops control can
    /// leave (`LoopSpan::ends`: every `while` and `for`, a `loop` with a
    /// `break`).
    pub loop_ends: BTreeSet<usize>,
    /// geo7core: the rows of every loop's head and closing brace, for the
    /// cell table's consistency check (`cells::CheckContext`).
    #[serde(skip)]
    pub loop_rows: BTreeSet<usize>,
    /// S8 (CR50): execution order and CFG dominance/reachability for this body.
    #[serde(skip)]
    pub exec_order: exec::ExecOrder,
    /// MIR locations of each branch's fork switch and join, keyed by `BranchId`.
    #[serde(skip)]
    pub branch_forks: BTreeMap<BranchId, rustc_middle::mir::Location>,
    #[serde(skip)]
    pub branch_joins: BTreeMap<BranchId, rustc_middle::mir::Location>,
    /// M0: the identity census.
    pub identity: IdentityCensus,
    /// Each destructuring `let` pattern's bindings, in pattern order
    /// (`LetPattern`, a `StagedBinding`'s).
    pub let_patterns: Vec<Vec<String>>,
    #[serde(skip)]
    pub binding_rows: BTreeMap<Local, usize>,
    #[serde(skip)]
    pub iterator_ready: BTreeMap<Local, usize>,
    /// The bindings that share a display name (`same_name_bindings`).
    #[serde(skip)]
    pub same_names: BTreeMap<String, Vec<(Local, (usize, usize))>>,
}

/// The bindings of a body that share their display name with another
/// binding (a pattern binding named like the `let` it initializes, a
/// variable of the same name in another scope), by that name, with where
/// each is declared (line, column): a clause that names two of them tells
/// them apart by it.
pub(crate) fn same_name_bindings<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts) -> BTreeMap<String, Vec<(Local, (usize, usize))>> {
    let mut out: BTreeMap<String, Vec<(Local, (usize, usize))>> = BTreeMap::new();
    for v in facts.vars.iter().filter(|v| v.capture.is_none()) {
        let local = Local::from_usize(v.local);
        let (row, col) = tcx.start_of(body.local_decls[local].source_info.span.source_callsite());
        out.entry(crate::expr_visitor_utils::display_text(&v.name)).or_default().push((local, (row.0, col)));
    }
    out.retain(|_, bindings| { bindings.sort(); bindings.dedup(); bindings.len() > 1 });
    out
}

/// Where a binding named `name` is declared, said so that it tells it
/// apart from the others of that name (`same_name_bindings`): "on line 27",
/// or "at L5:C23" beside one on the same line. Of `local`, or (`None`) of
/// the one binding of the name that isn't among `not`.
pub(crate) fn told_apart_at(same: &BTreeMap<String, Vec<(Local, (usize, usize))>>, name: &str, local: Option<Local>, not: &BTreeSet<Local>) -> Option<String> {
    let bindings = same.get(&crate::expr_visitor_utils::display_text(name))?;
    let (line, col) = match local {
        Some(local) => bindings.iter().find(|(b, _)| *b == local).map(|(_, at)| *at),
        None => match bindings.iter().filter(|(b, _)| !not.contains(b)).collect::<Vec<_>>().as_slice() {
            [(_, at)] => Some(*at),
            _ => None,
        },
    }?;
    Some(if bindings.iter().filter(|(_, (l, _))| *l == line).count() == 1 { format!("on line {line}") } else { format!("at L{line}:C{col}") })
}

/// A column belonging to a MIR argument, either the whole or a field.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct ParamPart {
    pub arg: String,
    #[serde(skip)]
    pub name: String,
    #[serde(skip)]
    pub place: PlaceId,
    pub whole: bool,
    /// Copy-ness of the whole argument, not the field's type.
    pub copy: bool,
}

/// The MIR place of a typed projection (`PlaceId`), from the local's
/// type: fields, variants and dereferences.
pub(crate) fn mir_place<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId) -> Option<Place<'tcx>> {
    use super::call_relationships::{Projection, project};
    let mut p = Place::from(place.local);
    for step in &place.projection {
        p = match *step {
            EndProjection::Deref => project(tcx, body, p, &[Projection::Deref])?,
            EndProjection::Field(i) => project(tcx, body, p, &[Projection::Field(i)])?,
            EndProjection::Downcast(i) => project(tcx, body, p, &[Projection::Variant(i)])?,
            EndProjection::Index(i) => p.project_deeper(&[ProjectionElem::Index(Local::from_usize(i))], tcx),
            EndProjection::ConstantIndex { offset, min_length, from_end } => p.project_deeper(&[ProjectionElem::ConstantIndex { offset, min_length, from_end }], tcx),
            EndProjection::Subslice { from, to, from_end } => p.project_deeper(&[ProjectionElem::Subslice { from, to, from_end }], tcx),
            _ => return None,
        };
    }
    Some(p)
}

/// The MIR location a sample point reads state at: after a statement is
/// before the next one; an edge is the successor's start.
/// D34: a loan of static data: a constant's, or a shared reborrow made
/// only through such loans (`StateTable::static_data`).
fn static_loan(facts: &BodyFacts, loan: usize, depth: usize) -> bool {
    facts.loans.iter().find(|i| i.loan == loan).is_some_and(|info| info.is_constant()
        || depth < 8 && info.kind == FactBorrowKind::Shared && !info.made_through.is_empty()
        && info.made_through.iter().all(|&l| static_loan(facts, l, depth + 1)))
}

/// The call whose result the store at `at` puts in its place: the call
/// itself, or the call whose destination a plain `_t = move _d` moves on
/// (a `for` loop's `iter = into_iter(..)`).
fn producing_call(body: &Body<'_>, at: rustc_middle::mir::Location) -> Option<rustc_middle::mir::Location> {
    let data = &body[at.block];
    if at.statement_index == data.statements.len() {
        return matches!(data.terminator().kind, TerminatorKind::Call { .. }).then_some(at);
    }
    let StatementKind::Assign(assign) = &data.statements[at.statement_index].kind else { return None };
    let Rvalue::Use(rustc_middle::mir::Operand::Move(moved) | rustc_middle::mir::Operand::Copy(moved)) = &assign.1 else { return None };
    let moved = moved.as_local()?;
    body.basic_blocks.iter_enumerated().find_map(|(block, data)| match &data.terminator().kind {
        TerminatorKind::Call { destination, .. } if destination.as_local() == Some(moved) =>
            Some(rustc_middle::mir::Location { block, statement_index: data.statements.len() }),
        _ => None,
    })
}

/// The statements that make the operands of the call at `call`: each
/// operand temporary's stores, and the stores of the temporaries those
/// build it from (`_6 = copy n; _5 = Range { start: 0, end: move _6 }`).
fn call_operand_stores(body: &Body<'_>, call: rustc_middle::mir::Location) -> Vec<rustc_middle::mir::Location> {
    use rustc_middle::mir::Operand;
    let TerminatorKind::Call { args, .. } = &body[call.block].terminator().kind else { return Vec::new() };
    let temporary = |l: rustc_middle::mir::Local| !body.local_decls[l].is_user_variable();
    let mut work: Vec<rustc_middle::mir::Local> = args.iter().filter_map(|a| a.node.place()?.as_local()).filter(|&l| temporary(l)).collect();
    let (mut seen, mut out) = (BTreeSet::new(), Vec::new());
    while let Some(local) = work.pop() {
        if !seen.insert(local) { continue; }
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (i, st) in data.statements.iter().enumerate() {
                let StatementKind::Assign(a) = &st.kind else { continue };
                if a.0.as_local() != Some(local) { continue; }
                out.push(rustc_middle::mir::Location { block, statement_index: i });
                let operands: Vec<&Operand<'_>> = match &a.1 {
                    Rvalue::Use(op) => vec![op],
                    Rvalue::Aggregate(_, ops) => ops.iter().collect(),
                    _ => Vec::new(),
                };
                work.extend(operands.into_iter().filter_map(|op| op.place()?.as_local()).filter(|&l| temporary(l)));
                // (A reborrow of a temporary reference, `_45 = &(*_46)`.)
                if let Rvalue::Ref(_, _, place) = &a.1 {
                    if temporary(place.local) { work.push(place.local); }
                }
            }
        }
    }
    out
}

/// Whether control gets from `a` to `b` within one pass of every loop: on
/// a path that takes no back edge (an edge into a block that dominates its
/// source).
fn reaches_in_pass(body: &Body<'_>, a: rustc_middle::mir::Location, b: rustc_middle::mir::Location) -> bool {
    if a.block == b.block { return a.statement_index < b.statement_index; }
    let doms = body.basic_blocks.dominators();
    let forward = |from: rustc_middle::mir::BasicBlock| crate::facts::graph::borrow_edges(body[from].terminator()).filter(move |&to| !doms.dominates(to, from));
    let mut seen = BTreeSet::new();
    let mut work: Vec<_> = forward(a.block).collect();
    while let Some(block) = work.pop() {
        if block == b.block { return true; }
        if seen.insert(block) { work.extend(forward(block)); }
    }
    false
}

fn point_location(body: &Body<'_>, point: SegmentPoint) -> Option<rustc_middle::mir::Location> {
    match point {
        SegmentPoint::Before(l) => Some(l),
        SegmentPoint::After(l) if l.statement_index < body[l.block].statements.len() => Some(l.successor_within_block()),
        SegmentPoint::After(at) => match body[at.block].terminator().kind {
            TerminatorKind::Call { target: Some(block), .. } => Some(rustc_middle::mir::Location { block, statement_index: 0 }),
            _ => None,
        },
        SegmentPoint::Edge { to, .. } => Some(to),
    }
}

/// Where the value a place holds on one CFG edge can be read: before the
/// edge's terminator (a `goto` or a switch writes nothing), or, on a call's
/// return edge (which writes the call's destination), at the target when
/// the edge is its only way in. Not the edge's target in general: at a join
/// the target's state merges every arm's (an arm's own exit carries only
/// its value).
/// (Only an arm's way out, a `goto`, a drop or a call: an edge straight
/// from a test, `let … else`'s, enters the code past it before the
/// pattern's bindings exist.)
/// fubatch2 item 1: whether a path that runs (real edges only, no
/// borrowck-only `FalseEdge` target, no unreachable block) reaches `to`
/// from the body's entry without passing any of `points`: another path
/// meets the observed one before `to`.
fn reached_around(body: &Body<'_>, points: &[rustc_middle::mir::Location], to: rustc_middle::mir::Location) -> bool {
    if points.iter().any(|p| p.block == to.block && p.statement_index <= to.statement_index) { return false; }
    let avoid: BTreeSet<rustc_middle::mir::BasicBlock> = points.iter().map(|p| p.block).collect();
    let start = rustc_middle::mir::START_BLOCK;
    if avoid.contains(&start) { return false; }
    let mut seen: BTreeSet<rustc_middle::mir::BasicBlock> = BTreeSet::from([start]);
    let mut work = vec![start];
    while let Some(bb) = work.pop() {
        if bb == to.block { return true; }
        for next in super::rows::real_successor_blocks(body, bb) {
            if !avoid.contains(&next) && seen.insert(next) { work.push(next); }
        }
    }
    false
}

fn edge_value_location(body: &Body<'_>, from: rustc_middle::mir::Location, to: rustc_middle::mir::Location) -> Option<rustc_middle::mir::Location> {
    // (From a statement, a join inside its block: after it.)
    if from.statement_index < body[from.block].statements.len() { return Some(from.successor_within_block()); }
    match body[from.block].terminator().kind {
        TerminatorKind::Call { target: Some(block), .. } if block == to.block =>
            (crate::facts::graph::incoming(body, to.block).len() == 1).then_some(to),
        TerminatorKind::Goto { .. } | TerminatorKind::Drop { .. } | TerminatorKind::Call { .. } => Some(from),
        _ => Some(to),
    }
}

/// A proven referent retains its MIR identity separately from its presentation.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct ReferenceTarget {
    pub place: EndPlace,
    pub within: bool,
    /// `within`, where the reference's pointee is the element type of the
    /// place's collection (a `Vec<T>`, a slice or an array of `T`, `T` the
    /// pointee): a `T` in that data is one of its elements, though which
    /// one isn't known.
    pub element: bool,
    pub caller: bool,
    pub reborrow: Option<EndPlace>,
    /// A constant's data (`"b"`, a promoted `&Ok(2)`): `place` is the local
    /// the constant is stored in, named by the constant as written. It is
    /// no place the borrow checker lends: no loan keeps it borrowed.
    pub constant: bool,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct StoredReference {
    pub component: EndPlace,
    pub targets: Vec<ReferenceTarget>,
    pub optional: bool,
}

/// A reference's target as the student writes it: from a variable, or
/// from "a temporary value", an element known only as "an element of v".
fn reference_place_phrase<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<place_wording::PlacePhrase> {
    let root = match facts.bindings.locals.get(&place.local) {
        Some(name) => Root::code(name.clone()),
        None => Root::phrase(place_wording::PlacePhrase::plain(facts.temps.iter().any(|t| t.local == place.local).then_some("a temporary value")?)),
    };
    place_wording::spell_phrase(tcx, root, body.local_decls[place.local].ty, place.projection, Style::Words)
}

/// `pointee`: the type the reference points to, when known.
fn reference_target<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    target: &super::flow::Referent<'tcx>, pointee: Option<rustc_middle::ty::Ty<'tcx>>) -> Option<ReferenceTarget> {
    // (Not where an element can own another value of its type: that one
    // is within v too, but no element of it.)
    let element = target.within && pointee.zip(element_type(tcx, target.place.ty(body, tcx).ty))
        .is_some_and(|(pointee, element)| tcx.erase_and_anonymize_regions(pointee) == tcx.erase_and_anonymize_regions(element)
            && !super::call_stores::nests_itself(tcx, body, element));
    Some(ReferenceTarget { place: EndPlace::with_phrase(tcx, target.place, reference_place_phrase(tcx, body, facts, target.place)?),
        reborrow: target.reborrow.filter(|p| facts.bindings.locals.contains_key(&p.local))
            .and_then(|p| Some(EndPlace::with_phrase(tcx, p, reference_place_phrase(tcx, body, facts, p)?))),
        within: target.within, element, caller: flow.flow.is_argument(target.place.local)
            && target.place.iter_projections().any(|(base, step)| step == ProjectionElem::Deref && base.ty(body, tcx).ty.is_ref()),
        constant: false })
}

/// The element type of a collection whose data is its elements: `Vec<T>`,
/// `[T]`, `[T; N]`.
fn element_type<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> Option<rustc_middle::ty::Ty<'tcx>> {
    match *ty.kind() {
        rustc_middle::ty::TyKind::Slice(element) | rustc_middle::ty::TyKind::Array(element, _) => Some(element),
        rustc_middle::ty::TyKind::Adt(adt, args) if tcx.is_diagnostic_item(rustc_span::sym::Vec, adt.did()) => Some(args.type_at(0)),
        _ => None,
    }
}

/// A reference stored through another one (`*refs.get_mut(0).unwrap() =
/// &t1`): where the value flow says that other reference points (complete,
/// one place, not the lender's), and that place's column, for the one store
/// `*p = q` (`p` a MIR temporary) whose stored value derives from the
/// reference the borrow at `issue` made. That column's data then holds it.
fn stored_through_reference<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    issue: rustc_middle::mir::Location, lender: Option<Local>) -> Option<(PlaceId, ReferenceTarget)> {
    use rustc_middle::mir::Operand;
    let mut stores = body.basic_blocks.iter_enumerated().filter(|(bb, _)| flow.flow.runs(*bb))
        .flat_map(|(block, data)| data.statements.iter().enumerate().filter_map(move |(statement_index, st)| {
            let StatementKind::Assign(a) = &st.kind else { return None };
            let Rvalue::Use(Operand::Move(source) | Operand::Copy(source)) = &a.1 else { return None };
            (a.0.projection.as_slice() == [ProjectionElem::Deref] && !facts.bindings.locals.contains_key(&a.0.local))
                .then_some((rustc_middle::mir::Location { block, statement_index }, a.0.local, *source))
        }))
        .filter(|&(at, _, source)| source.ty(body, tcx).ty.is_ref()
            && flow.flow.carries(source, at, issue, super::flow::Stop::Contents));
    let (at, pointer, _) = stores.next()?;
    if stores.next().is_some() { return None; }
    let pointer = Place::from(pointer);
    let targets = flow.at(at).reference_targets(pointer, at, &facts.call_relationships);
    if !targets.unknown.is_empty() { return None; }
    let [target] = &targets.targets[..] else { return None };
    if Some(target.place.local) == lender { return None; }
    let column = facts.column(&PlaceId::new(tcx, target.place))?.place.clone();
    let pointee = pointer.ty(body, tcx).ty.builtin_deref(true);
    Some((column, reference_target(tcx, body, facts, flow, target, pointee)?))
}

/// The referent of a reference that is a constant (Flow's `constants`): the
/// constant stored at `at`, named as written (the fact layer's "static"
/// loan lender). None when the store isn't of a constant or has no snippet.
fn constant_target<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<ReferenceTarget> {
    use rustc_middle::mir::Operand;
    let Some(StatementKind::Assign(a)) = body[at.block].statements.get(at.statement_index).map(|st| &st.kind) else { return None };
    let (Rvalue::Use(Operand::Constant(c)) | Rvalue::Cast(_, Operand::Constant(c), _)) = &a.1 else { return None };
    let text = tcx.sess.source_map().span_to_snippet(c.span).ok()?;
    let name = text.trim_start_matches('&').trim();
    if name.is_empty() || is_macro_expansion(c.span) { return None; }
    // A named reference constant supplies the reference itself. Its
    // referent is one dereference away, unlike a literal or a promotion.
    let place = if c.const_.ty().is_ref() && matches!(c.const_, rustc_middle::mir::Const::Unevaluated(k, _)
        if matches!(tcx.def_kind(k.def), rustc_hir::def::DefKind::Const { .. } | rustc_hir::def::DefKind::AssocConst { .. })) {
        use place_wording::PlacePhrase;
        EndPlace::with_phrase(tcx, Place::from(a.0.local), PlacePhrase::lead("what ", PlacePhrase::code(name.to_owned())).with_plain(" points to"))
    } else {
        EndPlace::new(tcx, Place::from(a.0.local), name.to_owned())
    };
    Some(ReferenceTarget { place, within: false, element: false, caller: false, reborrow: None, constant: true })
}

pub(crate) fn leg_label(leg: &[SourceArm]) -> Leg {
    Leg(leg.iter().map(|arm| (branch_key(arm.branch), arm.index)).collect())
}

/// G3: the outcome of a boolean test (`switchInt` on a `bool` place with a
/// written name) whose edge alone reaches `block`: the block's chain of
/// sole predecessors starts at that edge. `None` where paths merge first.
fn bool_edge<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, block: rustc_middle::mir::BasicBlock)
    -> Option<(rustc_middle::mir::Location, String, bool)> {
    bool_test(tcx, body, facts, block, false)
}

/// `bool_edge`, also through the temporary the test's block fills from the
/// place written (`_9 = copy _2; switchInt(move _9)` for `if d`), for an
/// exit's scope ends (cx-rv3-lfC N8). (G3's arrow conditions keep
/// `bool_edge`: new conditions there reorder the arrow records, which moves
/// drawn arrows onto the wrong columns in `p4_one_row_boxes`; a follow-up.)
pub(crate) fn bool_test<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, block: rustc_middle::mir::BasicBlock,
    through_temps: bool) -> Option<(rustc_middle::mir::Location, String, bool)> {
    let mut at = block;
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        let preds: Vec<_> = super::rows::real_predecessors(body, at).into_iter().filter(|p| !body[*p].is_cleanup).collect();
        let [pred] = preds[..] else { return None };
        if let TerminatorKind::SwitchInt { discr, targets } = &body[pred].terminator().kind {
            let place = discr.place().filter(|p| p.ty(body, tcx).ty.is_bool())?;
            let (yes, no) = (targets.target_for_value(1), targets.target_for_value(0));
            if yes == no || at != yes && at != no { return None; }
            // (The test's operand, a temporary the block fills from the
            // place written, `_9 = copy _2` for `if d`.)
            let tested = place.as_local().and_then(|local| body[pred].statements.iter().rev().find_map(|st| match &st.kind {
                StatementKind::Assign(a) if a.0.as_local() == Some(local) => match &a.1 {
                    Rvalue::Use(rustc_middle::mir::Operand::Copy(p) | rustc_middle::mir::Operand::Move(p)) => Some(*p),
                    _ => None,
                },
                _ => None,
            })).filter(|p| p.ty(body, tcx).ty.is_bool());
            let (name, _) = resolved_place_label(tcx, body, facts, place)
                .or_else(|| tested.filter(|_| through_temps).and_then(|p| resolved_place_label(tcx, body, facts, p)))?;
            return Some((body.terminator_loc(pred), name, at == yes));
        }
        at = pred;
    }
    None
}

/// Qualify an edge using compiler control identity, never source text.
fn release_condition(tcx: TyCtxt<'_>, body: &Body<'_>, at: rustc_middle::mir::Location, leg: &[SourceArm]) -> ReleaseCondition {
    let hir = body.location_to_hir_id(at);
    let mut child = hir;
    let mut guard = None;
    for (parent, node) in tcx.hir_parent_iter(hir) {
        match node {
            rustc_hir::Node::Arm(arm) if arm.guard.is_some_and(|g| g.hir_id == child) => guard = Some(parent),
            rustc_hir::Node::Expr(expr) => {
                if let rustc_hir::ExprKind::Match(_, arms, _) = expr.kind {
                    if let Some(index) = arms.iter().position(|arm| Some(arm.hir_id) == guard) {
                        if leg.iter().any(|selected| selected.branch == parent && selected.index != index) {
                            return ReleaseCondition::MatchGuardFails;
                        }
                    }
                }
            }
            _ => {}
        }
        child = parent;
    }
    // (txfix16 C026: the alternative is the macro's own only when the
    // leg passes a branch the macro expanded to. An end inside
    // `println!` on a user `match` arm's path is on that arm's path:
    // `println!` itself does not branch.)
    if is_macro_expansion(body.source_info(at).span)
        && leg.iter().any(|arm| is_macro_expansion(tcx.hir_span(arm.branch))) {
        ReleaseCondition::MacroAlternative
    } else {
        ReleaseCondition::Alternative
    }
}

/// Use the same model leg for a boundary and the release that explains it.
fn canonical_sample_leg(
    sample: &Sample, index: usize, continuations: &[SourceArm],
    resumes: &[(SourceArm, rustc_middle::mir::Location)], exit_paths: &BTreeMap<usize, SourceArm>,
    nesting: &[(rustc_hir::HirId, usize)],
    after_join: &dyn Fn(rustc_middle::mir::Location, rustc_middle::mir::Location) -> bool,
    in_arm: &BTreeMap<usize, Vec<SourceArm>>,
) -> Vec<SourceArm> {
    let at = point_locations(sample.output).first().copied();
    // (A loop arm that goes on after the loop is the leg it left going on
    // from its exit; on its own code, before the exit, it is still its
    // arm: its successor and exit keep their identity, `Routes::in_arm`.)
    // (A guarded arm's pattern and guard run on the way into that arm: its
    // attempt is the arm's, `guarded_arm_attempt`.)
    let kept = in_arm.get(&index);
    let mut leg: Vec<_> = sample.leg.iter().copied().filter(|arm| (!continuations.contains(arm) || kept.is_some_and(|k| k.contains(arm)))
        && !resumes.iter().any(|(r, to)| r == arm && at.is_some_and(|l| after_join(l, *to)))).collect();
    for arm in kept.into_iter().flatten() { if !leg.contains(arm) { leg.push(*arm); } }
    if let Some(arm) = exit_paths.get(&index).filter(|arm| !continuations.contains(arm) && !leg.contains(arm)) { leg.push(*arm); }
    leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
        arm.branch.local_id.as_usize(), arm.index));
    leg
}

/// The sample point a fact effect occupies: its edge when it has a
/// successor, else just after its location (the leg census's rule).
fn effect_point(occurrence: Occurrence) -> SegmentPoint {
    occurrence.successor.map_or(SegmentPoint::After(occurrence.at), |to| SegmentPoint::Edge { from: occurrence.at, to })
}

fn structure(boundary: LegBoundary) -> &'static str {
    match boundary {
        LegBoundary::ArmEntry(_) => "arm_entry",
        LegBoundary::Row(_) => "row",
        LegBoundary::ArmExit(_) => "arm_exit",
        LegBoundary::Join(_) => "join",
        LegBoundary::Cleanup(_) => "cleanup",
    }
}

/// The places a fact effect acts on, by column name: both ends of a move,
/// copy or borrow, and a release's holder, its end places and its lender.
fn effect_places<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts, ev: &Ev,
) -> Vec<String> {
    let mut ids: BTreeSet<PlaceId> = ev.place.iter().cloned().chain(ev.end_places.iter().map(EndPlace::id)).collect();
    let holders: BTreeSet<PlaceId> = ev.loan_holders.iter().filter_map(|p| facts.drawn_column(p)).map(|c| c.place.clone()).collect();
    if holders.len() == 1 { ids.extend(holders); }
    else if holders.is_empty() {
        if let Fact::Borrow { loan, .. } = ev.fact {
            if let Some(info) = facts.loans.iter().find(|info| info.loan == loan && info.direct_holders.len() == 1) {
                ids.extend(info.direct_holders.iter().filter(|p| p.projection.is_empty()
                    && !body.local_decls[p.local].ty.is_ref()
                    && info.holder_stores.iter().any(|store| store.place.local == p.local.index() && !store.place.projection.is_empty())).cloned());
            }
        }
    }
    if let Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } = ev.fact {
        ids.extend(facts.loans.iter().find(|l| l.loan == loan).and_then(|l| l.lender_place.clone()));
    }
    if let Fact::TempDrop { place, .. } = &ev.fact { return vec![synthetic_name(place)]; }
    let part_guard = match ev.fact {
        Fact::Borrow { loan, .. } => facts.loans.iter().find(|info| info.loan == loan && info.guard.is_some() && info.to_call.is_none()
            && info.lender_place.as_ref().is_some_and(|p| p.projection.iter().any(|p| matches!(p, EndProjection::Downcast(_))))),
        _ => None,
    };
    // A RefForGuard loan of a variant payload is explained as a partial
    // borrow by the parent boundary. It must not become a whole-column lend.
    let mut out: Vec<String> = ids.iter().filter_map(|p| facts.drawn_column(p))
        .filter(|column| part_guard.is_none_or(|info| !info.part_of.contains(&column.place)))
        .map(|column| column.name.clone()).collect();
    if matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. }) {
        // A transfer into a Box payload initializes that payload's table
        // cell; treating the Box itself as the moved operand is false.
        let destination = ev.destination.as_ref().and_then(|p| facts.columns.iter().find(|column| column.place == *p))
            .or_else(|| assigned_place(body, ev.occurrence.at).and_then(|p| facts.column(&PlaceId::new(tcx, p))));
        out.extend(destination.map(|column| column.name.clone()));
    }
    // T2 + projected loans through `&mut`: resolve MIR places directly so
    // enum payloads `(opt as Some).0`, slice elements `br[_]` and deref fields
    // `(*self).other` / `(*r).items` attach to their base column.
    match &ev.fact {
        Fact::Move { .. } | Fact::Copy { .. } => {
            if let Some((place, _)) = fact_transfer(tcx, body, ev) {
                if let Some(col) = column_of_place(tcx, facts, place) { out.push(col); }
            }
            if let Some(local) = ev.changed_local() {
                if let Some(name) = facts.bindings.locals.get(&local) {
                    if !out.iter().any(|c| c == name || c.starts_with(&format!("{name}."))) {
                        out.push(name.clone());
                    }
                }
            }
        }
        Fact::Borrow { loan, holder, .. } if holder != "<temp>" && part_guard.is_none() => {
            if let Some(info) = facts.loans.iter().find(|info| info.loan == *loan) {
                if let Some(place) = borrowed_place(tcx, body, bwf, info) {
                    if let Some(col) = column_of_place(tcx, facts, place) { out.push(col); }
                } else if let Some(local) = info.lender_local {
                    if let Some(name) = facts.bindings.locals.get(&local) { out.push(name.clone()); }
                }
            }
        }
        Fact::BorrowEnd { loan, .. } => {
            if let Some(info) = facts.loans.iter().find(|info| info.loan == *loan) {
                if let Some(place) = borrowed_place(tcx, body, bwf, info) {
                    if let Some(col) = column_of_place(tcx, facts, place) { out.push(col); }
                } else if let Some(local) = info.lender_local {
                    if let Some(name) = facts.bindings.locals.get(&local) { out.push(name.clone()); }
                }
            }
        }
        Fact::Init { .. } | Fact::Drop { .. } | Fact::ScopeEnd { .. } => {
            if out.is_empty() {
                if let Some(local) = ev.changed_local() {
                    if let Some(name) = facts.bindings.locals.get(&local) { out.push(name.clone()); }
                }
            }
        }
        _ => {}
    }
    out.sort();
    out.dedup();
    out
}

fn raw_names(ev: &Ev) -> String {
    match &ev.fact {
        Fact::Move { path, to, .. } | Fact::Copy { path, to, .. } => format!("{path}->{to}"),
        Fact::Init { path, .. } | Fact::Drop { path, .. } | Fact::ScopeEnd { path, .. } => path.clone(),
        Fact::Borrow { holder, lender, .. } | Fact::BorrowEnd { holder, lender, .. } => format!("{holder}<-{lender}"),
        Fact::HoldEnd { holder, .. } | Fact::Repoint { holder, .. } => holder.clone(),
        Fact::TempDrop { place, .. } => synthetic_name(place),
    }
}

/// The source row where an arm begins: its `then` or `else` block (`} else
/// {`), its match arm's pattern, its `let … else`'s `else`. A switch edge's
/// effects (a loan that dies entering the arm) are drawn there, never on
/// the arm's first statement.
pub(crate) fn arm_entry_row(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<usize> {
    use rustc_hir::{ExprKind, Node};
    let span = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some(then.span) } else { els.map(|e| e.span) },
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.get(arm.index).map(|a| a.pat.span),
            // (A drawn short circuit, `c && { … }`: its arm is the operand
            // that may not run, `control::enclosing_arms_with`.)
            ExprKind::Binary(_, _, rhs) => (arm.index == 0).then_some(rhs.span),
            _ => None,
        },
        Node::LetStmt(stmt) => if arm.index == 0 { stmt.els.map(|e| e.span) } else { Some(stmt.pat.span) },
        _ => None,
    }?;
    (!span.from_expansion()).then(|| tcx.row_of(span).0)
}

/// Whether an arm's code leaves only by returning: it contains a `return`
/// (written, or a `?`'s), and no `break` or `continue` out of it.
pub(crate) fn arm_only_returns(tcx: TyCtxt<'_>, arm: SourceArm) -> bool {
    use rustc_hir::{ExprKind, Node};
    struct V<'tcx> { tcx: TyCtxt<'tcx>, within: rustc_span::Span, returns: bool, leaves: bool }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            match e.kind {
                ExprKind::Closure(..) => return,
                ExprKind::Ret(_) => self.returns = true,
                ExprKind::Break(dest, _) | ExprKind::Continue(dest) => {
                    let target = dest.target_id.ok().map(|t| self.tcx.hir_span(t));
                    if target.is_none_or(|t| !self.within.contains(t)) { self.leaves = true; }
                }
                _ => {}
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let body = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some(then) } else { els },
            ExprKind::Match(_, arms, _) => arms.get(arm.index).map(|a| a.body),
            _ => None,
        },
        Node::LetStmt(stmt) => if arm.index == 0 { stmt.els.map(|b| b.expr).flatten() } else { None },
        _ => None,
    };
    let Some(body) = body else { return false };
    let mut v = V { tcx, within: body.span, returns: false, leaves: false };
    rustc_hir::intravisit::Visitor::visit_expr(&mut v, body);
    v.returns && !v.leaves
}

/// An arm's last source row: its block's closing brace (`} else {` for an
/// `if`'s first arm), a match arm's body end, a `let … else` block's end.
/// (An `if` with no `else`: its implicit `else` ends with the `if`.)
pub(crate) fn arm_end_row(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<usize> {
    use rustc_hir::{ExprKind, Node};
    let span = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some(then.span) } else { Some(els.map_or(expr.span, |e| e.span)) },
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.get(arm.index).map(|a| a.body.span),
            ExprKind::Binary(_, _, rhs) => Some(if arm.index == 0 { rhs.span } else { expr.span }),
            _ => None,
        },
        Node::LetStmt(stmt) => if arm.index == 0 { stmt.els.map(|e| e.span) } else { None },
        _ => None,
    }?;
    // (geoX, M4: an arm written as a macro call, `_ => panic!("no"),`,
    // ends where the call does: its rows are the arm's, and its join is
    // below them.)
    let span = span.source_callsite();
    (!span.from_expansion()).then(|| tcx.end_row_of(span).0)
}

/// An arm's own source rows, first to last (`Routes::arm_rows`): as
/// `arm_entry_row` to `arm_end_row`, but a part written as a macro call
/// (a match arm's `println!(…)` body) counts by the call's own rows.
pub(crate) fn arm_own_rows(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<(usize, usize)> {
    use rustc_hir::{ExprKind, Node};
    let (first, last) = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some((then.span, then.span)) } else { els.map(|e| (e.span, e.span)) },
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.get(arm.index).map(|a| (a.pat.span, a.body.span)),
            ExprKind::Binary(_, _, rhs) => (arm.index == 0).then_some((rhs.span, rhs.span)),
            _ => None,
        },
        Node::LetStmt(stmt) => if arm.index == 0 { stmt.els.map(|e| (e.span, e.span)) } else { None },
        _ => None,
    }?;
    let (first, last) = (first.source_callsite(), last.source_callsite());
    if first.from_expansion() || last.from_expansion() { return None; }
    let line = |pos| tcx.row_at(pos).0;
    Some((line(first.lo()), line(last.hi()).max(line(first.lo()))))
}

/// The row of the `break` or `continue` an arm ends with (its block's
/// last expression, through nested blocks), when it has one, and the span
/// of the loop or block it leaves. MIR keeps no location for a
/// `continue`'s jump (its goto has no span), and the drops on a `break`'s
/// or `continue`'s way out carry their scopes' closing braces: on the
/// arm's leg they run on this row, as the path leaves.
pub(crate) fn arm_jump_row(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<(usize, rustc_span::Span)> {
    use rustc_hir::{Block, Expr, ExprKind, Node, StmtKind};
    fn tail<'a>(block: &'a Block<'a>) -> Option<&'a Expr<'a>> {
        block.expr.or_else(|| match block.stmts.last()?.kind {
            StmtKind::Expr(e) | StmtKind::Semi(e) => Some(e),
            _ => None,
        })
    }
    let mut expr = match tcx.hir_node(arm.branch) {
        Node::Expr(expr) => match expr.kind {
            ExprKind::If(_, then, els) => if arm.index == 0 { Some(then) } else { els },
            ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.get(arm.index).map(|a| a.body),
            _ => None,
        },
        _ => None,
    }?;
    while let ExprKind::Block(b, _) = expr.kind {
        expr = tail(b)?;
    }
    let target = match expr.kind {
        ExprKind::Continue(dest) => dest.target_id.ok(),
        ExprKind::Break(dest, _) if !matches!(expr.span.desugaring_kind(),
            Some(rustc_span::DesugaringKind::ForLoop | rustc_span::DesugaringKind::WhileLoop)) => dest.target_id.ok(),
        _ => None,
    }?;
    (!expr.span.from_expansion()).then(|| (tcx.row_of(expr.span).0, tcx.hir_span(target)))
}

/// The labelled block an arm leaves through the `break` it ends with
/// (`arm_jump_row`'s target, when that is a block, not a loop).
pub(crate) fn arm_block_target(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<rustc_span::Span> {
    let (_, target) = arm_jump_row(tcx, arm)?;
    struct V<'tcx> { tcx: TyCtxt<'tcx>, target: rustc_span::Span, block: bool }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if self.tcx.hir_span(e.hir_id) == self.target && matches!(e.kind, rustc_hir::ExprKind::Block(_, Some(_))) { self.block = true; }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, target, block: false };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(arm.branch.owner.def_id));
    v.block.then_some(target)
}

/// The number of arms a branch has as written: an `if`'s two (one without
/// an `else`: the implicit `else` goes on), a `match`'s arms.
pub(crate) fn hir_arm_count(tcx: TyCtxt<'_>, branch: rustc_hir::HirId) -> usize {
    match tcx.hir_node(branch) {
        rustc_hir::Node::Expr(e) => match e.kind {
            rustc_hir::ExprKind::If(_, _, Some(_)) => 2,
            rustc_hir::ExprKind::If(_, _, None) => usize::MAX,
            rustc_hir::ExprKind::Match(_, arms, _) => arms.len(),
            _ => usize::MAX,
        },
        _ => usize::MAX,
    }
}

/// The deepest drawn column containing `name` (`s.r` for `s.r`, `v` for
/// `v[_]`).
/// A temporary's source in a note: the `for` loop's iterator, which the
/// facts spell `into_iter(v)`, is "the for loop over v" (D22: the call the
/// desugaring makes is no name a student wrote).
pub(crate) fn temporary_source_words(what: &str) -> String { temporary_source_phrase(what).to_plain() }

pub(crate) fn temporary_source_phrase(what: &str) -> place_wording::PlacePhrase {
    use place_wording::PlacePhrase;
    match what.strip_prefix("into_iter(").and_then(|rest| rest.strip_suffix(')')) {
        Some(iterated) => PlacePhrase::for_loop_over(PlacePhrase::code(iterated)),
        None => PlacePhrase::code(what),
    }
}

/// The place a name in words (`place_wording`'s "the Some payload of x",
/// "field a of the P payload of x") is a part of; any other name as it is.
pub(crate) fn payload_base(name: &str) -> &str {
    let mut name = name;
    while let Some(rest) = name.strip_prefix("the ").and_then(|r| r.split_once(" payload of ").map(|(_, rest)| rest))
        .or_else(|| name.strip_prefix("field ").and_then(|r| r.split_once(" of ").map(|(_, rest)| rest))) {
        name = rest;
    }
    name
}

/// The deepest drawn column containing a MIR `Place`: exact lookup by MIR
/// `Local` and `facts.projected_columns` prefix, falling back to the local's
/// root binding column. Never parses source strings.
pub(crate) fn column_of_place<'tcx>(tcx: TyCtxt<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Option<String> {
    facts.column(&PlaceId::new(tcx, place)).map(|column| column.name.clone())
}

/// Maps a `ValueFlow` `(Local, &[ReturnPart])` binding destination to the
/// deepest drawn column (e.g., `t.1` for `(a, b)`, `opt` for `Some(x)`).
pub(crate) fn column_of_return_path(facts: &BodyFacts, local: Local, path: &[super::value_flow::ReturnPart]) -> Option<String> {
    facts.column(&return_path_place(local, path)).map(|column| column.name.clone())
}

pub(crate) fn return_path_place(local: Local, path: &[super::value_flow::ReturnPart]) -> PlaceId {
    use super::value_flow::ReturnPart;
    let mut place = PlaceId::local(local);
    for part in path {
        match part {
            ReturnPart::Tuple(i) | ReturnPart::Field(i, _, _) => place.projection.push(EndProjection::Field(*i)),
            ReturnPart::Variant(..) | ReturnPart::Array(_) => break,
        }
    }
    place
}

/// T2: the part of `local`'s value a returned value goes to beyond the
/// deepest column `column_of_return_path` finds (`the V6 payload of
/// loopback`); `None` when that column is the destination itself.
pub(crate) fn return_path_part_phrase(facts: &BodyFacts, local: Local, path: &[super::value_flow::ReturnPart]) -> Option<place_wording::PlacePhrase> {
    use super::value_flow::ReturnPart;
    let root = facts.bindings.locals.get(&local)?.clone();
    let (mut best, mut rest, mut current) = (root.clone(), 0, root);
    for (i, part) in path.iter().enumerate() {
        match part {
            ReturnPart::Tuple(n) => current = format!("{current}.{n}"),
            ReturnPart::Field(_, _, field) => current = format!("{current}.{field}"),
            ReturnPart::Variant(..) | ReturnPart::Array(_) => break,
        }
        if facts.columns.iter().any(|c| c.local == local && c.name == current) {
            best = current.clone();
            rest = i + 1;
        }
    }
    (rest < path.len()).then(|| place_wording::component_phrase(place_wording::PlacePhrase::code(best), &path[rest..]))
}

/// T2: the call a statement stages an operand for (`_5 = move s` before
/// `take(move _5)`, `_6 = &v` before `push(move _6)`): the `Call`
/// terminator of the same block that takes the statement's temporary.
fn staged_operand_call<'tcx>(body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    at: rustc_middle::mir::Location) -> Vec<(Occurrence, usize)> {
    let data = &body.basic_blocks[at.block];
    let Some(StatementKind::Assign(assign)) = data.statements.get(at.statement_index).map(|s| &s.kind) else { return Vec::new() };
    let Some(temp) = assign.0.as_local().filter(|l| !facts.bindings.locals.contains_key(l)) else { return Vec::new() };
    if !matches!(assign.1, Rvalue::Use(_) | Rvalue::Ref(..)) { return Vec::new(); }
    let TerminatorKind::Call { args, target, .. } = &data.terminator().kind else { return Vec::new() };
    let consumer = body.terminator_loc(at.block);
    let occurrence = Occurrence { at: consumer, exit: None, successor: target.map(|t| t.start_location()) };
    args.iter().enumerate().filter_map(|(index, arg)| {
        let place = arg.node.place()?;
        (place.as_local() == Some(temp) && flow.flow.value(place, consumer, super::flow::Stop::Contents)
            .definite().is_some_and(|v| v.via.contains(&at))).then_some((occurrence, index))
    }).collect()
}

/// T2: the closure a `Fn*` dispatch at `at` calls (D13: the call the
/// student wrote, `f(1)`): the column of its receiver, through the
/// reference MIR passes to `Fn::call` / `FnMut::call_mut`.
fn callable_column<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts,
    flow: &ModelFlow<'_, 'tcx>, at: rustc_middle::mir::Location) -> Option<(String, PlaceId, bool)> {
    let TerminatorKind::Call { args, .. } = &body[at.block].terminator().kind else { return None };
    let value = flow.value(args.first()?.node.place()?, at)?;
    let place = match value.origin {
        super::flow::Origin::Place(place) => place,
        super::flow::Origin::Borrow { referent, .. } => match *referent {
            super::flow::Origin::Place(place) => place,
            _ => return None,
        },
        _ => return None,
    };
    let pid = PlaceId::new(tcx, place);
    let col = facts.column(&pid)?;
    Some((col.name.clone(), col.place.clone(), col.place == pid))
}

/// D13/T2: the protocol a statement belongs to when the compiler wrote it
/// for `?` or a `for` loop: its span's desugaring, or the value it moves is
/// a desugared call's payload (`d = copy val`, where `val` is
/// `(Try::branch(..) as Continue).0`; a `for` binding from `next()`).
fn desugared_statement<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>, at: rustc_middle::mir::Location) -> Option<&'static str> {
    let StatementKind::Assign(assign) = &body[at.block].statements.get(at.statement_index)?.kind else { return None };
    let by_span = match body.source_info(at).span.desugaring_kind() {
        Some(rustc_span::DesugaringKind::QuestionMark) => Some("try"),
        Some(rustc_span::DesugaringKind::ForLoop) => Some("for-loop"),
        _ => None,
    };
    if by_span.is_some() { return by_span; }
    let Rvalue::Use(op) = &assign.1 else { return None };
    let value = flow.flow.value(op.place()?, at, super::flow::Stop::Contents);
    let call = value.definite()?.origin.call()?;
    let TerminatorKind::Call { func, .. } = &body[call.block].terminator().kind else { return None };
    call_protocol(tcx, func).filter(|p| matches!(*p, "try" | "for-loop"))
}

/// `a W value`, `an Option value`.
fn a_value_phrase(name: &str) -> place_wording::PlacePhrase {
    place_wording::PlacePhrase::plain(format!("{} ", transfers::article(name))).with_code(name.to_owned()).with_plain(" value")
}

/// T2: how a text names a value of an aggregate type (`a List value`, `a
/// tuple`, `an array`), as `aggregate_destination` does for a literal.
fn aggregate_noun_phrase<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> Option<place_wording::PlacePhrase> {
    match ty.kind() {
        rustc_middle::ty::TyKind::Adt(def, _) => Some(a_value_phrase(tcx.item_name(def.did()).as_str())),
        rustc_middle::ty::TyKind::Tuple(_) => Some(place_wording::PlacePhrase::plain("a tuple")),
        rustc_middle::ty::TyKind::Array(..) => Some(place_wording::PlacePhrase::plain("an array")),
        _ => None,
    }
}

fn aggregate_noun<'tcx>(tcx: TyCtxt<'tcx>, ty: rustc_middle::ty::Ty<'tcx>) -> Option<String> { aggregate_noun_phrase(tcx, ty).map(|p| p.to_plain()) }

/// Whether a MIR type carries any non-`'static` lifetime (a reference or a
/// carrier holding one).
fn has_non_static_region<'tcx>(ty: rustc_middle::ty::Ty<'tcx>) -> bool {
    ty.walk().any(|arg| matches!(arg.kind(), rustc_middle::ty::GenericArgKind::Lifetime(r) if !r.is_static()))
}

/// A projected fact column may have no separate layout column (for
/// example a field behind a reference). Supply its typed root as well;
/// the renderer selects an existing endpoint without parsing a path name.
fn source_columns<'tcx>(tcx: TyCtxt<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Vec<String> {
    let mut columns: Vec<_> = column_of_place(tcx, facts, place).into_iter().collect();
    if let Some(root) = facts.bindings.locals.get(&place.local) {
        if !columns.contains(root) { columns.push(root.clone()); }
    }
    columns
}

fn source_column_places<'tcx>(tcx: TyCtxt<'tcx>, facts: &BodyFacts, place: Place<'tcx>) -> Vec<PlaceId> {
    source_place_columns(facts, &PlaceId::new(tcx, place))
}

fn source_place_columns(facts: &BodyFacts, place: &PlaceId) -> Vec<PlaceId> {
    let mut columns: Vec<_> = facts.column(place).map(|c| c.place.clone()).into_iter().collect();
    let root = PlaceId::local(place.local);
    if facts.bindings.locals.contains_key(&place.local) && !columns.contains(&root) { columns.push(root); }
    columns
}

/// M0: what the model asks the value-flow service (`flow::Flow`), once per
/// body: transfers stop at displayed bindings, parameters and statics.
pub(crate) struct ModelFlow<'a, 'tcx> {
    pub flow: super::flow::Flow<'a, 'tcx>,
    /// The same over every real edge, a switch on a constant included: for
    /// an arm the borrow checker considers but that never runs.
    pub checked: super::flow::Flow<'a, 'tcx>,
    pub displayed: BTreeSet<Local>,
}

impl<'a, 'tcx> ModelFlow<'a, 'tcx> {
    pub(crate) fn new(tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, facts: &BodyFacts) -> Self {
        let real: BTreeSet<rustc_middle::mir::BasicBlock> = body.basic_blocks.indices().filter(|b| !body.basic_blocks[*b].is_cleanup).collect();
        Self {
            flow: super::flow::Flow::new(tcx, body),
            checked: super::flow::Flow::over(tcx, body, Some(&real)),
            displayed: facts.bindings.locals.keys().copied().collect(),
        }
    }

    /// The view that reaches `at`: what runs, else what the borrow checker considers.
    fn at(&self, at: rustc_middle::mir::Location) -> &super::flow::Flow<'a, 'tcx> {
        if self.flow.runs(at.block) { &self.flow } else { &self.checked }
    }

    fn stop(&self) -> super::flow::Stop<'_> {
        super::flow::Stop::At(&self.displayed)
    }

    /// The definite source of the value in `place` at `at`.
    fn value(&self, place: Place<'tcx>, at: rustc_middle::mir::Location) -> Option<super::flow::Traced<'tcx>> {
        self.flow.value(place, at, self.stop()).definite().cloned()
    }
}

/// Part of a call's returned value, by MIR occurrence and typed projection
/// (M0 item 3): a subslice or payload is never the whole result.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct CallResultOrigin {
    #[serde(serialize_with = "serialize_location")]
    pub at: Location,
    pub row: usize,
    pub place: PlaceId,
    pub projection: Vec<ResultProjection>,
    /// A reference formed to the projected value, rather than a value read.
    pub borrow: Option<&'static str>,
    /// The part in words, with `{call}` for the call (`element 0 of the
    /// slice {call} returns`), from the result's types. `None` when no
    /// wording names it exactly.
    pub part: Option<String>,
}

/// Typed MIR projections, with presentation names taken from type definitions.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum ResultProjection {
    Deref,
    Field(String),
    Payload { variant: String, field: Option<String> },
    Element { offset: Option<u64>, from_end: bool },
    Subslice { from: u64, to: u64, from_end: bool },
}

/// The typed projection of a call's result, from the result's own type.
fn result_projection<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, call: rustc_middle::mir::Location,
    projection: &[rustc_middle::mir::PlaceElem<'tcx>]) -> Option<Vec<ResultProjection>> {
    let TerminatorKind::Call { destination, .. } = &body[call.block].terminator().kind else { return None };
    let mut ty = rustc_middle::mir::PlaceTy::from_ty(destination.ty(body, tcx).ty);
    let mut out = Vec::new();
    for elem in projection {
        out.push(match *elem {
            ProjectionElem::Deref => ResultProjection::Deref,
            ProjectionElem::Field(i, _) if ty.variant_index.is_some() => {
                let variant = ty.ty.ty_adt_def()?.variant(ty.variant_index?);
                ResultProjection::Payload { variant: variant.name.to_string(),
                    field: (variant.fields.len() != 1).then(|| variant.fields[i].name.to_string()) }
            }
            ProjectionElem::Field(i, _) => ResultProjection::Field(match ty.ty.kind() {
                rustc_middle::ty::TyKind::Adt(def, _) => def.variant(ty.variant_index.unwrap_or(rustc_abi::FIRST_VARIANT)).fields[i].name.to_string(),
                rustc_middle::ty::TyKind::Tuple(_) => i.index().to_string(),
                _ => return None,
            }),
            ProjectionElem::Downcast(..) => { ty = ty.projection_ty(tcx, *elem); continue; }
            ProjectionElem::ConstantIndex { offset, from_end, .. } => ResultProjection::Element { offset: Some(offset), from_end },
            ProjectionElem::Index(_) => ResultProjection::Element { offset: None, from_end: false },
            ProjectionElem::Subslice { from, to, from_end } => ResultProjection::Subslice { from, to, from_end },
            _ => return None,
        });
        ty = ty.projection_ty(tcx, *elem);
    }
    Some(out)
}

/// A call result's part in words (`CallResultOrigin::part`): what the
/// projection selects, from the result's own types. A leading dereference
/// of a returned reference names what it points to (the slice, the string
/// slice); no wording is made up for a projection it can't name.
fn describe_call_part<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, call: rustc_middle::mir::Location,
    projection: &[rustc_middle::mir::PlaceElem<'tcx>]) -> Option<String> {
    use rustc_middle::ty::TyKind;
    let TerminatorKind::Call { destination, .. } = &body[call.block].terminator().kind else { return None };
    let result = destination.ty(body, tcx).ty;
    let mut ty = rustc_middle::mir::PlaceTy::from_ty(result);
    let mut rest = projection;
    let mut phrase = match (result.kind(), projection.first()) {
        (TyKind::Ref(_, pointee, _), Some(ProjectionElem::Deref)) => {
            ty = ty.projection_ty(tcx, projection[0]);
            rest = &projection[1..];
            match pointee.kind() {
                TyKind::Slice(_) => "the slice returned by {call}".to_owned(),
                TyKind::Str => "the string slice returned by {call}".to_owned(),
                TyKind::Array(..) => "the array the reference returned by {call} points to".to_owned(),
                TyKind::Adt(def, _) => format!("the {} the reference returned by {{call}} points to", tcx.item_name(def.did())),
                _ => "the value the reference returned by {call} points to".to_owned(),
            }
        }
        (TyKind::RawPtr(..), Some(ProjectionElem::Deref)) => {
            ty = ty.projection_ty(tcx, projection[0]);
            rest = &projection[1..];
            "the value the pointer returned by {call} points to".to_owned()
        }
        _ => "the value returned by {call}".to_owned(),
    };
    let mut i = 0;
    while i < rest.len() {
        let elem = rest[i];
        phrase = match elem {
            ProjectionElem::Downcast(Some(variant), index) => {
                let fields = ty.ty.ty_adt_def()?.variant(index).fields.len();
                let Some(&field_elem @ ProjectionElem::Field(field, _)) = rest.get(i + 1) else { return None };
                ty = ty.projection_ty(tcx, elem).projection_ty(tcx, field_elem);
                i += 2;
                phrase = if fields == 1 { format!("the {variant} payload of {phrase}") }
                    else { format!("field `{}` of the {variant} payload of {phrase}", field.index()) };
                continue;
            }
            ProjectionElem::Field(field, _) => {
                let name = match ty.ty.kind() {
                    TyKind::Adt(def, _) if ty.variant_index.is_none() && def.is_struct() => def.non_enum_variant().fields[field].name.to_string(),
                    TyKind::Tuple(_) => field.index().to_string(),
                    _ => return None,
                };
                format!("field `{name}` of {phrase}")
            }
            ProjectionElem::ConstantIndex { offset, from_end: false, .. } => format!("element {offset} of {phrase}"),
            ProjectionElem::ConstantIndex { offset, from_end: true, .. } => place_wording::from_end_element(offset, &phrase),
            ProjectionElem::Index(_) => format!("an element of {phrase}"),
            ProjectionElem::Subslice { from, to: 0, from_end: true } => format!("the part of {phrase} from element {from} on"),
            ProjectionElem::Subslice { from, to, from_end: true } => format!("the part of {phrase} from element {from}, without its last {to}"),
            ProjectionElem::Subslice { from, to, from_end: false } => format!("elements {from} to {} of {phrase}", to.checked_sub(1)?),
            // (A reference inside the result: what it points to.)
            ProjectionElem::Deref if i + 1 == rest.len() => format!("the value {phrase} points to"),
            _ => return None,
        };
        ty = ty.projection_ty(tcx, elem);
        i += 1;
    }
    Some(phrase)
}

/// The call whose result a value comes from (M0: `Origin::CallResult`),
/// and which part of it.
struct TracedCall {
    at: rustc_middle::mir::Location,
    callee: String,
    protocol: Option<&'static str>,
    target: rustc_middle::mir::BasicBlock,
    from_expansion: bool,
    origin: CallResultOrigin,
}

/// The definite call result the value in `place` at `at` is (or a
/// reference into, `borrow`), with its exact projection. With `borrowed`,
/// `place` is the place a new reference of that kind points to.
fn traced_call<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    place: Place<'tcx>, at: rustc_middle::mir::Location, borrowed: Option<&'static str>) -> Option<TracedCall> {
    let traced = match borrowed {
        Some(_) => flow.flow.place_of(place, at, flow.stop()).definite().cloned()?,
        None => flow.value(place, at)?,
    };
    let (call, projection, borrow) = match &traced.origin {
        super::flow::Origin::CallResult { call, projection } => (*call, projection.clone(), borrowed),
        super::flow::Origin::Borrow { mutable, referent, .. } => match &**referent {
            super::flow::Origin::CallResult { call, projection } => (*call, projection.clone(), Some(if *mutable { "mut" } else { "shared" })),
            _ => return None,
        },
        _ => return None,
    };
    let TerminatorKind::Call { func, fn_span, target: Some(target), destination, .. } = &body[call.block].terminator().kind else { return None };
    Some(TracedCall {
        at: call, callee: callee_name(tcx, func, *fn_span)?, protocol: occurrence_protocol(tcx, body, call),
        target: *target, from_expansion: fn_span.from_expansion(),
        origin: CallResultOrigin { at: call, row: facts.call_relationships.call(call)?.row,
            place: PlaceId::new(tcx, destination.project_deeper(&projection, tcx)),
            projection: result_projection(tcx, body, call, &projection)?, borrow,
            part: describe_call_part(tcx, body, call, &projection) },
    })
}

/// The displayed place `place` denotes at `at`, through reborrows and the
/// standard Box and String dereferences (a String's `str` view is a borrow
/// of its contents). A custom `Deref` or an unknown source is no place.
fn referent_place<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>,
    place: Place<'tcx>, at: rustc_middle::mir::Location) -> Option<Place<'tcx>> {
    referent_place_through(tcx, body, flow, place, at, &mut Vec::new())
}

/// `referent_place`, with the calls whose receivers are being followed:
/// a call met again is its own result from an earlier pass of a loop
/// feeding its receiver (#2023), and that referent is not known.
fn referent_place_through<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>,
    place: Place<'tcx>, at: rustc_middle::mir::Location, calls: &mut Vec<rustc_middle::mir::Location>) -> Option<Place<'tcx>> {
    let resolved = flow.flow.place_of(place, at, flow.stop());
    match &resolved.definite()?.origin {
        super::flow::Origin::Place(p) => Some(*p),
        super::flow::Origin::CallResult { call, projection } if projection.first() == Some(&ProjectionElem::Deref) => {
            if calls.contains(call) { return None; }
            let TerminatorKind::Call { func, args, .. } = &body[call.block].terminator().kind else { return None };
            let receiver = args.first()?.node.place()?;
            calls.push(*call);
            // (The standard library's indexing returns a reference into the
            // indexed value: the referent is inside the receiver's.)
            let referent = if call_protocol(tcx, func) == Some("index") && std_impl(tcx, body, func) && !projection[1..].contains(&ProjectionElem::Deref) {
                referent_place_through(tcx, body, flow, tcx.mk_place_deref(receiver), *call, calls)
            } else if call_protocol(tcx, func) != Some("deref") || projection.len() != 1 {
                None
            } else {
                referent_place_through(tcx, body, flow, tcx.mk_place_deref(receiver), *call, calls)
                    .and_then(|base| standard_deref_referent(tcx, body, base))
            };
            calls.pop();
            referent
        }
        _ => None,
    }
}

/// What a standard deref of `base` points to: a Box's typed pointee; a
/// String's `str` view stays a borrow of its contents. A custom `Deref`
/// is nothing known.
fn standard_deref_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, base: Place<'tcx>) -> Option<Place<'tcx>> {
    let ty = base.ty(body, tcx).ty;
    if ty.is_box() { Some(tcx.mk_place_deref(base)) }
    else if ty.ty_adt_def().is_some_and(|def| tcx.is_lang_item(def.did(), rustc_hir::LangItem::String)) { Some(base) }
    else { None }
}

/// The referent of a reference argument passed at `at`.
fn argument_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>,
    argument: Place<'tcx>, at: rustc_middle::mir::Location) -> Option<Place<'tcx>> {
    if !argument.ty(body, tcx).ty.is_ref() { return None; }
    referent_place(tcx, body, flow, tcx.mk_place_deref(argument), at)
}

/// A uniquely identified argument referent for one loan. This is useful
/// when an opaque callee has a single region origin, but the argument has
/// undergone a deref coercion since that loan's original issuance.
fn loan_argument_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>,
    at: rustc_middle::mir::Location, info: &LoanInfo) -> Option<Place<'tcx>> {
    let TerminatorKind::Call { args, .. } = &body[at.block].terminator().kind else { return None };
    let mut candidates = Vec::new();
    for arg in args {
        if let Some(p) = arg.node.place().and_then(|p| argument_referent(tcx, body, flow, p, at))
            .filter(|p| Some(p.local) == info.lender_local) {
            if !candidates.contains(&p) { candidates.push(p); }
        }
    }
    (candidates.len() == 1).then(|| candidates[0])
}

/// Identify a result slot's one actual input, not every input constrained by
/// its region. Ambiguous or unknown local bodies do not prove a transfer.
#[expect(clippy::too_many_arguments, reason = "the call's MIR operands and the value-flow service")]
fn slot_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>, at: rustc_middle::mir::Location,
    func: &rustc_middle::mir::Operand<'tcx>, args: &[rustc_span::Spanned<rustc_middle::mir::Operand<'tcx>>],
    result: &super::CallHolderResult, slot: &super::CallHolderSlot,
    summary: Option<&BTreeSet<super::call_relationships::ReturnSource>>) -> Option<Place<'tcx>> {
    use super::call_relationships::Projection;
    if slot.place.local != result.destination.local || !result.destination.projection.is_empty() { return None; }
    let suffix = slot.place.projection.strip_prefix(result.destination.projection.as_slice())?;
    let path: Option<Vec<_>> = suffix.iter().map(|p| match p {
        EndProjection::Field(i) => Some(Projection::Field(*i)),
        EndProjection::Downcast(i) => Some(Projection::Variant(*i)),
        EndProjection::Deref => Some(Projection::Deref),
        _ => None,
    }).collect();
    let path = path?;
    let result = super::call_relationships::project(tcx, body, Place::from(Local::from_usize(result.destination.local)), &path)?;
    call_result_referent(tcx, body, flow, at, func, args, result, &path, summary)
}

/// The same exact summary applies when a returned reference is forwarded
/// into another call or holder rather than assigned directly to a slot.
#[expect(clippy::too_many_arguments, reason = "the call's MIR operands and the value-flow service")]
fn call_result_referent<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>, at: rustc_middle::mir::Location,
    func: &rustc_middle::mir::Operand<'tcx>, args: &[rustc_span::Spanned<rustc_middle::mir::Operand<'tcx>>],
    result: Place<'tcx>, path: &[super::call_relationships::Projection],
    summary: Option<&BTreeSet<super::call_relationships::ReturnSource>>) -> Option<Place<'tcx>> {
    use super::call_relationships::ReturnSource;
    if path.is_empty() && call_protocol(tcx, func) == Some("deref") {
        let base = args.first()?.node.place().and_then(|p| argument_referent(tcx, body, flow, p, at))?;
        return standard_deref_referent(tcx, body, base);
    }
    let sources = if path.is_empty() { summary.cloned().or_else(|| super::call_relationships::result_slot_sources(tcx, func, &path)) }
        else { super::call_relationships::result_slot_sources(tcx, func, &path) }?;
    if sources.len() != 1 { return None; }
    let ReturnSource::Input { index, projection, string_contents, within: false } = sources.first()? else { return None };
    let argument = args.get(*index)?.node.place()?;
    let source = super::call_relationships::project(tcx, body, argument, projection)?;
    let source_ty = tcx.erase_and_anonymize_regions(source.ty(body, tcx).ty);
    let result_ty = tcx.erase_and_anonymize_regions(result.ty(body, tcx).ty);
    if source_ty == result_ty || *string_contents && source_ty.is_ref() {
        argument_referent(tcx, body, flow, source, at)
    } else if *string_contents || result_ty.is_ref() && result_ty.builtin_deref(true) == Some(source_ty) {
        // The summary names the borrowed place itself, not a reference load.
        let reference = tcx.mk_place_deref(argument);
        let suffix = source.projection.strip_prefix(reference.projection.as_slice())?;
        argument_referent(tcx, body, flow, argument, at).map(|p| p.project_deeper(suffix, tcx))
    } else { None }
}

/// Where the call at `call` hands its whole result (or a reborrow of the
/// reference it returns, `&*r`) to the store or call at `to`, on the paths
/// from it: as the operand itself (an empty path), or inside the new
/// aggregate the operand is (`Box::new(P { name: f() })`); never a fresh
/// borrow of an owned result (`&String::from("e")`) or a part of it.
fn whole_result_reaches<'tcx>(body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>,
    call: rustc_middle::mir::Location, to: rustc_middle::mir::Location) -> Option<super::flow::Containment> {
    let data = &body[to.block];
    let within = |p: Place<'tcx>| flow.flow.contains_result(p, to, call, flow.stop());
    match data.statements.get(to.statement_index).map(|st| &st.kind) {
        Some(StatementKind::Assign(a)) => match &a.1 {
            Rvalue::Use(op) => op.place().and_then(within),
            Rvalue::Aggregate(_, ops) => ops.iter().enumerate().find_map(|(i, op)| {
                let mut inner = op.place().and_then(within)?;
                inner.path.insert(0, i);
                Some(inner)
            }),
            Rvalue::Ref(_, _, p) if p.projection.as_slice() == [ProjectionElem::Deref]
                && body.local_decls[p.local].ty.is_ref() => within(Place::from(p.local)).filter(|inner| inner.path.is_empty()),
            _ => None,
        },
        Some(_) => None,
        None => match &data.terminator().kind {
            TerminatorKind::Call { args, .. } => args.iter().find_map(|a| a.node.place().and_then(within)),
            _ => None,
        },
    }
}

/// Whether the call's whole result is returned to the caller: some
/// assignment to `_0` that runs stores it.
fn whole_result_returned<'tcx>(body: &Body<'tcx>, flow: &ModelFlow<'_, 'tcx>, call: rustc_middle::mir::Location) -> bool {
    body.basic_blocks.iter_enumerated().filter(|(block, data)| !data.is_cleanup && flow.flow.runs(*block)).any(|(block, data)| {
        data.statements.iter().enumerate().any(|(statement_index, st)| matches!(&st.kind,
            StatementKind::Assign(a) if a.0.local == rustc_middle::mir::RETURN_PLACE)
            && whole_result_reaches(body, flow, call, rustc_middle::mir::Location { block, statement_index }).is_some())
    })
}

/// One traced origin of a value assigned to `RETURN_PLACE` (`_0`) (T3).
struct ReturnOrigin<'tcx> {
    from: Endpoint,
    place: Option<Place<'tcx>>,
    place_label: Option<String>,
    place_words: Option<place_wording::PlacePhrase>,
    projected: bool,
    transfer: &'static str,
    via: Option<String>,
    copy_value: Option<bool>,
}

/// T3: the sources of an assignment to `_0` (`RETURN_PLACE`) at `at`, from
/// the value-flow service: displayed places, borrows of them, and call
/// results through an exact callee summary only. A lifetime that ties the
/// result to an argument does not say the result points into it (M0 item 4).
fn return_sources<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>, rhs: &Rvalue<'tcx>,
    at: rustc_middle::mir::Location,
) -> Vec<ReturnOrigin<'tcx>> {
    use rustc_middle::mir::{BorrowKind, Operand};
    let mut out = Vec::new();
    let mut calls = BTreeSet::new();
    let mut start = |place: Place<'tcx>, how: &'static str, out: &mut Vec<ReturnOrigin<'tcx>>| {
        returned_from(tcx, body, facts, flow, place, how, None, at, &mut calls, out);
    };
    match rhs {
        Rvalue::Use(Operand::Move(p)) => start(*p, "move", &mut out),
        Rvalue::Use(Operand::Copy(p)) => start(*p, "copy", &mut out),
        Rvalue::Ref(_, kind, p) if !matches!(kind, BorrowKind::Fake(_)) =>
            start(*p, if matches!(kind, BorrowKind::Mut { .. }) { "mut" } else { "shared" }, &mut out),
        Rvalue::Aggregate(_, ops) => for op in ops.iter() {
            match op {
                Operand::Move(p) => start(*p, "move", &mut out),
                Operand::Copy(p) => start(*p, "copy", &mut out),
                _ => {}
            }
        },
        _ => {}
    }
    out
}

/// The returned value (`how` "move"/"copy") or the place a returned
/// reference points to (`how` "shared"/"mut") at `place`, read at `at`:
/// each displayed source, following call results only through exact callee
/// summaries (`calls`: each call followed once).
#[expect(clippy::too_many_arguments, reason = "one recursive walk; the inputs are the body's shared indexes")]
fn returned_from<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    place: Place<'tcx>, how: &'static str, via: Option<String>, at: rustc_middle::mir::Location,
    calls: &mut BTreeSet<rustc_middle::mir::Location>, out: &mut Vec<ReturnOrigin<'tcx>>,
) {
    use super::call_relationships::{Projection, ReturnSource};
    use super::flow::Origin;
    let typing_env = body.typing_env(tcx);
    let borrowed = matches!(how, "shared" | "mut");
    let push = |out: &mut Vec<ReturnOrigin<'tcx>>, place: Place<'tcx>, how: &'static str, via: Option<String>| {
        let Some(col) = facts.column(&PlaceId::new(tcx, place)) else { return };
        let ty = tcx.erase_and_anonymize_regions(place.ty(body, tcx).ty);
        let resolved = resolved_place_label(tcx, body, facts, place);
        out.push(ReturnOrigin {
            from: Endpoint::Place(col.place.clone()), place: Some(place), place_label: resolved.as_ref().map(|(l, _)| l.clone()),
            place_words: record_place_phrase(tcx, body, facts, place),
            projected: resolved.is_some_and(|(_, proj)| proj), transfer: how, via,
            copy_value: Some(matches!(how, "shared" | "mut") || tcx.type_is_copy_modulo_regions(typing_env, ty)),
        });
    };
    let provenance = if borrowed { flow.flow.place_of(place, at, flow.stop()) } else { flow.flow.value(place, at, flow.stop()) };
    for traced in &provenance.alternatives {
        let (origin, how) = match &traced.origin {
            Origin::Borrow { mutable, referent, .. } if !borrowed => (&**referent, if *mutable { "mut" } else { "shared" }),
            origin => (origin, if !borrowed && traced.copied { "copy" } else { how }),
        };
        let Origin::CallResult { call, projection } = origin else {
            if let Origin::Place(p) = origin { push(out, *p, how, via.clone()); }
            continue;
        };
        // Through a call only when the body returns a non-'static borrow
        // and the callee's exact summary names the place.
        let TerminatorKind::Call { func, args, destination, fn_span, .. } = &body[call.block].terminator().kind else { continue };
        if !facts.borrowed_result || fn_span.from_expansion() || !calls.insert(*call) { continue; }
        let protocol = call_protocol(tcx, func);
        if matches!(protocol, Some("for-loop" | "try" | "closure-call")) { continue; }
        let out_ty = destination.ty(body, tcx).ty;
        if !has_non_static_region(out_ty) { continue; }
        let via = if protocol == Some("deref") { via.clone() } else { via.clone().or_else(|| callee_name(tcx, func, *fn_span)) };
        let whole = projection.is_empty() || projection.as_slice() == [ProjectionElem::Deref] && matches!(how, "shared" | "mut");
        let kind = if matches!(how, "shared" | "mut") { how }
            else if out_ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mut" } else { "shared" };
        // The typed standard Box/String dereference is exact.
        if protocol == Some("deref") && whole {
            if let Some(source) = args.first().and_then(|a| a.node.place())
                .and_then(|p| argument_referent(tcx, body, flow, p, *call))
                .and_then(|p| standard_deref_referent(tcx, body, p)) {
                push(out, source, kind, via);
            }
            continue;
        }
        // The standard library's `Index`/`IndexMut` returns a reference into
        // the indexed value itself (`&s[..]`, `&v[0]`), which the receiver
        // points to. A user's implementation can return anything.
        // (Only within the element: a further dereference reads a pointer
        // the element holds, which points elsewhere.)
        if protocol == Some("index") && projection.first() == Some(&ProjectionElem::Deref)
            && !projection[1..].contains(&ProjectionElem::Deref) && matches!(how, "shared" | "mut")
            && std_impl(tcx, body, func) {
            if let Some(source) = args.first().and_then(|a| a.node.place()).and_then(|p| argument_referent(tcx, body, flow, p, *call)) {
                push(out, source, kind, via);
            }
            continue;
        }
        // The exact callee-summarized return lender (`String::as_str`).
        if let Some(end) = facts.call_relationships.call(*call).and_then(|c| c.return_lender.as_ref()).filter(|_| whole) {
            let local = Local::from_usize(end.local);
            if facts.bindings.locals.contains_key(&local) {
                out.push(ReturnOrigin { from: Endpoint::Place(PlaceId::local(local)), place: None, place_label: Some(end.name.clone()),
                    place_words: Some(end.phrase.clone().unwrap_or_else(|| place_wording::PlacePhrase::code(end.name.clone()))),
                    projected: !end.projection.is_empty(), transfer: kind, via, copy_value: Some(true) });
                continue;
            }
        }
        // A String view's summary names the argument's contents (str).
        if whole {
            if let Some(sources) = facts.call_relationships.call(*call).and_then(|c| c.return_sources.as_ref()) {
                if let [ReturnSource::Input { index, projection, string_contents: true, within: false }] = sources.iter().collect::<Vec<_>>().as_slice() {
                    if let Some(source) = args.get(*index).and_then(|a| a.node.place())
                        .and_then(|p| super::call_relationships::project(tcx, body, p, projection)) {
                        let source = if source.ty(body, tcx).ty.is_ref() { tcx.mk_place_deref(source) } else { source };
                        returned_from(tcx, body, facts, flow, source, "shared", via, *call, calls, out);
                        continue;
                    }
                }
            }
        }
        // An exact, unambiguous result-place summary of a local callee.
        let path: Option<Vec<_>> = projection.iter().map(|p| match p {
            ProjectionElem::Deref => Some(Projection::Deref),
            ProjectionElem::Field(i, _) => Some(Projection::Field(i.index())),
            ProjectionElem::Downcast(_, i) => Some(Projection::Variant(i.index())),
            _ => None,
        }).collect();
        let Some(sources) = path.and_then(|path| super::call_relationships::result_slot_sources(tcx, func, &path)) else { continue };
        let [ReturnSource::Input { index, projection: input, string_contents: false, within: false }] = sources.iter().collect::<Vec<_>>().as_slice() else { continue };
        let Some(source) = args.get(*index).and_then(|a| a.node.place())
            .and_then(|p| super::call_relationships::project(tcx, body, p, input)) else { continue };
        let source_ty = tcx.erase_and_anonymize_regions(source.ty(body, tcx).ty);
        let result_ty = tcx.erase_and_anonymize_regions(destination.project_deeper(projection, tcx).ty(body, tcx).ty);
        let next = if source_ty == result_ty { how }
            else if result_ty.builtin_deref(true) == Some(source_ty) {
                if result_ty.ref_mutability().is_some_and(|m| m.is_mut()) { "mut" } else { "shared" }
            } else { continue };
        returned_from(tcx, body, facts, flow, source, next, via, *call, calls, out);
    }
}

/// Whether a trait method call resolves to an implementation in the
/// standard library (`std`, `core`, `alloc`) for its concrete types.
pub(super) fn std_impl<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, func: &rustc_middle::mir::Operand<'tcx>) -> bool {
    let Some((def, args)) = func.const_fn_def() else { return false };
    let env = body.typing_env(tcx);
    let Ok(Some(instance)) = rustc_middle::ty::Instance::try_resolve(tcx, env, def, tcx.erase_and_anonymize_regions(args)) else { return false };
    let id = instance.def_id();
    !id.is_local() && matches!(tcx.crate_name(id.krate).as_str(), "std" | "core" | "alloc")
}

/// The typed place or loan a fact acts on (M0 item 1's slot).
fn effect_slot<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, ev: &Ev, body_id: &BodyId) -> EffectSlot {
    if matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. }) {
        let at = ev.occurrence.at;
        if at.statement_index == body[at.block].statements.len() {
            if let (TerminatorKind::Call { args, .. }, Some((place, _))) = (&body[at.block].terminator().kind, fact_transfer(tcx, body, ev)) {
                let slots: Vec<_> = args.iter().enumerate().filter(|(_, arg)| arg.node.place() == Some(place)).map(|(i, _)| i).collect();
                if let [slot] = slots.as_slice() { return EffectSlot::Operand(*slot); }
            }
        }
    }
    let loan = |loan: usize| {
        let origin = if facts.loans.iter().any(|info| info.loan == loan && info.source == LoanSource::Caller) { "caller" } else { "borrowck" };
        EffectSlot::Loan(LoanId { body: body_id.clone(), loan, origin })
    };
    match &ev.fact {
        Fact::Borrow { loan: l, .. } | Fact::BorrowEnd { loan: l, .. } | Fact::HoldEnd { loan: l, .. } => loan(*l),
        Fact::TempDrop { place, .. } => EffectSlot::Place(place.clone()),
        _ => ev.place.as_ref().map_or(EffectSlot::Structural("fact"), |place| EffectSlot::Place(place.clone())),
    }
}

/// The MIR type of a compiler place by its typed projection: fields of
/// tuples and structs, and derefs. `None` past any other step.
pub(crate) fn transient_ty<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, place: &PlaceId) -> Option<rustc_middle::ty::Ty<'tcx>> {
    let mut ty = tcx.erase_and_anonymize_regions(body.local_decls.get(place.local)?.ty);
    for step in &place.projection {
        ty = match (step, ty.kind()) {
            (super::schema::EndProjection::Deref, _) => ty.builtin_deref(true)?,
            (super::schema::EndProjection::Field(f), rustc_middle::ty::TyKind::Tuple(fields)) => *fields.get(*f)?,
            (super::schema::EndProjection::Field(f), rustc_middle::ty::TyKind::Adt(def, args)) if def.is_struct() =>
                crate::facts::type_parts::field_ty(tcx, body, def.non_enum_variant().fields.iter().nth(*f)?, args),
            _ => return None,
        };
    }
    Some(ty)
}

/// The model's name for a compiler place, by its MIR local alone: `%5`,
/// `*%5`, `%5.0`. `%` is no identifier character, so no binding the
/// program declares (`let _5 = …` is one) can share a compiler place's
/// name: a compiler place is told apart by its spelling (`compiler_place`),
/// never by a lookup of the body's bindings.
pub(crate) fn synthetic_name(place: &PlaceId) -> String {
    let mut name = format!("{COMPILER_PLACE}{}", place.local.index());
    for step in &place.projection {
        match step {
            EndProjection::Deref => name.insert(0, '*'),
            EndProjection::Field(f) => name.push_str(&format!(".{f}")),
            _ => name.push_str("[_]"),
        }
    }
    name
}

/// The first character of a compiler place's name (`synthetic_name`).
pub(crate) const COMPILER_PLACE: char = '%';

/// `name` is the model's name for a compiler place (`synthetic_name`),
/// possibly behind dereferences: never a binding the program declares.
pub(crate) fn compiler_place(name: &str) -> bool {
    name.trim_start_matches('*').starts_with(COMPILER_PLACE)
}

/// The return place's name, `synthetic_name` of MIR's `_0`.
pub(crate) const RETURN_PLACE_NAME: &str = "%0";

/// How a drawn column is bound to its model place (`BodyModel::column_place`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum Binding {
    /// The column's one registered MIR local (`places_by_local`).
    Local,
    /// Several locals registration draws in one column (same-name bindings
    /// in disjoint scopes): the place of exactly those locals.
    Locals,
    /// A compiler temporary the walk draws (`PlaceId`).
    Synthetic,
}

fn assigned_place<'tcx>(body: &Body<'tcx>, at: rustc_middle::mir::Location) -> Option<Place<'tcx>> {
    let data = &body[at.block];
    match data.statements.get(at.statement_index).map(|s| &s.kind) {
        Some(StatementKind::Assign(a)) => Some(a.0),
        None => match data.terminator().kind { TerminatorKind::Call { destination, .. } => Some(destination), _ => None },
        _ => None,
    }
}

impl BodyModel {
    pub(crate) fn endpoint_column<'a>(&'a self, endpoint: &'a Endpoint) -> Option<&'a PlaceId> {
        endpoint.place().map(|p| self.endpoint_columns.get(p).unwrap_or(p))
    }

    pub(crate) fn endpoint_column_deref(&self, endpoint: &Endpoint) -> Option<PlaceId> {
        if let Some(p) = self.endpoint_column(endpoint) {
            if self.column_places.contains(p) || matches!(endpoint, Endpoint::Temporary(_)) {
                return Some(p.clone());
            }
        }
        if let Some(base) = endpoint.deref_base() {
            let resolved = self.endpoint_columns.get(&base).unwrap_or(&base);
            return Some(resolved.clone());
        }
        self.endpoint_column(endpoint).cloned()
    }

    pub(crate) fn call_info(&self, endpoint: &Endpoint) -> Option<&CallInfo> {
        endpoint.call_at().and_then(|at| self.calls.get(&at))
    }

    pub(crate) fn call_endpoint(&self, at: Location) -> Endpoint {
        self.calls.get(&at).and_then(|c| (!c.is_macro).then_some(c.callee).flatten().map(|callee| Endpoint::Call(super::call_relationships::CallId { callee, at })))
            .unwrap_or(Endpoint::CallSite(at))
    }

    pub(crate) fn endpoint_wording(&self, endpoint: &Endpoint) -> &str {
        match endpoint {
            Endpoint::Place(p) | Endpoint::Temporary(p) => self.place_wording(p).unwrap_or("the value"),
            Endpoint::Call(c) => self.calls.get(&c.at).map(|c| c.name.as_str()).unwrap_or("the call"),
            Endpoint::CallSite(at) | Endpoint::ClosureCall(at) => self.calls.get(at).map(|c| c.name.as_str()).unwrap_or("the call"),
            Endpoint::Static(d) => self.static_words.get(d).map(String::as_str).unwrap_or("the static"),
            Endpoint::Caller => "the caller",
            Endpoint::Scrutinee(super::schema::ScrutineeKind::Match) => "the match",
            Endpoint::Scrutinee(super::schema::ScrutineeKind::IfLet) => "the if let",
            Endpoint::Scrutinee(super::schema::ScrutineeKind::WhileLet) => "the while let",
            Endpoint::Holders(_) | Endpoint::Operand(_) => "the value",
        }
    }

    pub(crate) fn endpoint_is(&self, endpoint: &Endpoint, place: &PlaceModel) -> bool {
        self.endpoint_column(endpoint).is_some_and(|p| self.sites.places[place.place_ix.0 as usize].typed.contains(p))
    }

    pub(crate) fn endpoint_is_deref_of(&self, endpoint: &Endpoint, place: &PlaceModel) -> bool {
        endpoint.is_deref()
            && endpoint.deref_base().is_some_and(|b| {
                let b = self.endpoint_columns.get(&b).unwrap_or(&b);
                self.sites.places[place.place_ix.0 as usize].typed.contains(b)
            })
    }

    pub(crate) fn endpoint_phrase(&self, endpoint: &Endpoint) -> place_wording::PlacePhrase {
        match endpoint {
            Endpoint::Place(p) | Endpoint::Temporary(p) => self.place_phrase(p).cloned()
                .unwrap_or_else(|| place_wording::PlacePhrase::plain("the value")),
            Endpoint::Call(c) => self.calls.get(&c.at)
                .map(|c| place_wording::PlacePhrase::code(c.name.clone()))
                .unwrap_or_else(|| place_wording::PlacePhrase::plain("the call")),
            Endpoint::CallSite(at) | Endpoint::ClosureCall(at) => self.calls.get(at)
                .map(|c| place_wording::PlacePhrase::code(c.name.clone()))
                .unwrap_or_else(|| place_wording::PlacePhrase::plain("the call")),
            Endpoint::Static(d) => self.static_words.get(d)
                .map(|s| place_wording::PlacePhrase::code(s.clone()))
                .unwrap_or_else(|| place_wording::PlacePhrase::plain("the static")),
            Endpoint::Caller => place_wording::PlacePhrase::plain("the caller"),
            Endpoint::Scrutinee(super::schema::ScrutineeKind::Match) => place_wording::PlacePhrase::plain("the match"),
            Endpoint::Scrutinee(super::schema::ScrutineeKind::IfLet) => place_wording::PlacePhrase::if_let(),
            Endpoint::Scrutinee(super::schema::ScrutineeKind::WhileLet) => place_wording::PlacePhrase::plain("the while let"),
            Endpoint::Holders(_) | Endpoint::Operand(_) => place_wording::PlacePhrase::plain("the value"),
        }
    }

    pub(crate) fn place_wording(&self, place: &PlaceId) -> Option<&str> {
        self.place_words.get(place).map(String::as_str)
    }

    pub(crate) fn place_phrase(&self, place: &PlaceId) -> Option<&place_wording::PlacePhrase> {
        self.place_phrases.get(place)
    }

    pub(crate) fn place_model(&self, slot: &PlaceId) -> Option<&PlaceModel> {
        self.places.values().chain(self.places_by_local.values()).chain(self.places_by_locals.values()).find(|p|
            self.sites.places[p.place_ix.0 as usize].typed.contains(slot))
    }

    /// Exact compiler-place lookup, independent of display spelling.
    pub(crate) fn place_for(&self, place: &PlaceId) -> Option<&PlaceModel> {
        self.places_by_local.get(std::slice::from_ref(place))
            .or_else(|| self.places.get(std::slice::from_ref(place)))
    }

    /// Resolve a projected operand to its deepest displayed ancestor.
    pub(crate) fn column_id(&self, place: &PlaceId) -> Option<&PlaceId> {
        self.column_places.iter().filter(|column| column.contains(place))
            .max_by_key(|column| column.projection.len())
    }

    /// A transfer of an operand and its destination store can be
    /// separate MIR instructions even for an ordinary single-row move.
    /// Only defer the receiver when its actual store or binding is later.
    pub(crate) fn later_store(&self, t: &transfers::Transfer) -> bool {
        let Some(dest) = &t.proof.store else { return false };
        self.pending_binding(dest, t.row) || t.proof.final_at.is_some_and(|at|
            self.place_at(dest).is_some_and(|p| p.boundaries.iter().any(|b| b.at == Some(at) && b.row > t.row)))
    }

    pub(crate) fn pending_binding(&self, p: &PlaceId, row: usize) -> bool {
        self.binding_rows.get(&p.local).is_some_and(|&finish| row < finish)
    }

    pub(crate) fn place_at(&self, place: &PlaceId) -> Option<&PlaceModel> {
        self.place_for(place)
    }

    pub(crate) fn destination_model(&self, record: &ArrowRecord) -> Option<&PlaceModel> {
        let mut models = record.to_places.iter().filter_map(|p| self.place_at(p));
        let first = models.next()?;
        models.all(|p| p.place_ix == first.place_ix).then_some(first)
    }

    /// Where a MIR location runs among the effects of one row: its block's
    /// reverse-postorder position, then its statement. Effects on one row
    /// sort by this into the order they execute in.
    pub(crate) fn exec_key(&self, at: rustc_middle::mir::Location) -> (usize, usize) {
        self.exec_order.rpo_key(at)
    }

    /// Resolve a `ModelBoundary` to its MIR execution position, when it has one
    /// (from its `point`, `at`, `sites`, or structural role such as `fn_entry` /
    /// branch `fork` or `join`).
    pub(crate) fn boundary_pos(&self, b: &ModelBoundary) -> Option<exec::ExecPos> {
        if let Some(pt) = b.point { return Some(exec::ExecPos::from(pt)); }
        if let Some(at) = b.at { return Some(exec::ExecPos::from(at)); }
        if let Some(pt) = b.sites.iter().find_map(|&s| self.sites.resolved_point(s)) {
            return Some(exec::ExecPos::from(pt));
        }
        if b.structure == "fn_entry" {
            return Some(exec::ExecPos::entry());
        }
        if let Some(branch) = b.branch.as_ref() {
            if b.structure == "join" {
                if let Some(&loc) = self.branch_joins.get(branch) {
                    return Some(exec::ExecPos::from(SegmentPoint::Before(loc)));
                }
            } else if b.structure == "fork" {
                if let Some(&loc) = self.branch_forks.get(branch) {
                    return Some(exec::ExecPos::from(SegmentPoint::Before(loc)));
                }
            }
        }
        if let Some(lp) = b.looped.as_ref() {
            if let Some(head) = lp.head_at {
                return Some(exec::ExecPos::from(SegmentPoint::Before(head)));
            }
        }
        None
    }

    /// Resolve an `Observation` to its MIR execution position (preferring the
    /// site's `SegmentPoint` so `Before`/`After`/`Edge` phase is preserved).
    pub(crate) fn observation_pos(&self, o: &Observation) -> Option<exec::ExecPos> {
        self.sites.resolved_point(o.site).map(exec::ExecPos::from)
            .or_else(|| o.at.map(exec::ExecPos::from))
    }

    /// Resolve a `CellRef` to its MIR execution position.
    pub(crate) fn cell_ref_pos(&self, c: CellRef) -> Option<exec::ExecPos> {
        match c {
            CellRef::Point(pt) => Some(exec::ExecPos::from(pt)),
            CellRef::Join(hir) => self.branch_joins.get(&branch_key(hir)).copied()
                .map(|loc| exec::ExecPos::from(SegmentPoint::Before(loc))),
        }
    }

    /// Resolve an `ArrowRecord` to its MIR execution position.
    pub(crate) fn record_pos(&self, r: &ArrowRecord) -> Option<exec::ExecPos> {
        r.at.or(r.result_store)
            .or_else(|| r.effect.as_ref().map(|e| e.occurrence.at))
            .map(exec::ExecPos::from)
    }

    /// Is this operand a strict part of the displayed column? Compare MIR
    /// locals and projections, never spelling (`(*b).0` and `b.0` alias).
    pub(crate) fn source_is_part(&self, record: &ArrowRecord, columns: &[PlaceId]) -> Option<bool> {
        let source = record.source_place.as_ref()?;
        if columns.is_empty() { return None; }
        if columns.contains(source) { return Some(false); }
        columns.iter().any(|p| p.local == source.local && source.projection.starts_with(&p.projection))
            .then_some(true)
    }

    /// The MIR records behind a drawn arrow. A release is drawn once per
    /// holder, lender and row (arrj1), so its records are every loan's
    /// that ends there between the two; any other arrow's are its own.
    pub(crate) fn records_of<'a>(&'a self, arrow: &'a Arrow) -> impl Iterator<Item = &'a ArrowRecord> + 'a {
        let kind = release_kind(&self.arrow_records, &self.ends, arrow);
        self.arrow_records.iter().filter(move |r| match (&r.arrow, arrow) {
            (Arrow::Release { holder: h1, lender: l1, row: r1, .. }, Arrow::Release { holder: h2, lender: l2, row: r2, .. }) =>
                h1 == h2 && l1 == l2 && r1 == r2 && release_kind(&self.arrow_records, &self.ends, &r.arrow) == kind,
            (a, b) => a == b,
        })
    }

    pub(crate) fn column_place(&self, places: &[PlaceId], synthetic: Option<&PlaceId>)
        -> Option<(&PlaceModel, Binding)>
    {
        if let Some(place) = synthetic {
            return self.places.get(std::slice::from_ref(place)).map(|p| (p, Binding::Synthetic));
        }
        if places.is_empty() { return None; }
        if places.len() == 1 {
            return self.place_for(&places[0]).map(|p| (p, Binding::Local));
        }
        self.places.get(places).or_else(|| self.places_by_locals.get(places)).map(|p| (p, Binding::Locals))
    }

    #[allow(clippy::too_many_arguments)]
    pub(crate) fn build<'tcx>(
        tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts,
        table: &StateTable, function: FunctionStart, shared: &[(String, Vec<PlaceId>)],
        binding_cache: &crate::expr_visitor_utils::BindingNameCache,
    ) -> Self {
        build::build(tcx, body, bwf, facts, table, function, shared, binding_cache)
    }

    #[expect(clippy::too_many_arguments, reason = "one call site per column kind; the inputs are the body's shared indexes")]
    fn place(
        name: &str, column: RowPlanColumn<'_>, locals: &BTreeSet<Local>, samples: &[Sample],
        by_sample: &BTreeMap<usize, Vec<(String, EffectKind, Option<Local>)>>, ctx: &AttachCtx,
        fork_rows: &[(rustc_hir::HirId, usize)], extra: &[(usize, EffectKind, &'static str, Option<EffectIx>)],
        terminals: &[(usize, Vec<SourceArm>, SegmentPoint)], table: &StateTable, function: FunctionStart,
        joins_at: &dyn Fn(rustc_hir::HirId) -> Option<rustc_middle::mir::Location>, continuations: &[SourceArm], rpo: &[usize],
        loop_branches: &[rustc_hir::HirId], resumes: &[(SourceArm, rustc_middle::mir::Location)],
        branch_rows: &BTreeMap<BranchId, (Option<usize>, Option<usize>)>,
        targets: &[(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)], arm_rows: &[(SourceArm, usize)],
        end_rows: &[(rustc_hir::HirId, usize)], nesting: &[(rustc_hir::HirId, usize)], returning_arms: &[SourceArm],
        regions: &[(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)],
        dominates: &dyn Fn(rustc_middle::mir::BasicBlock, rustc_middle::mir::BasicBlock) -> bool,
        after_join: &dyn Fn(rustc_middle::mir::Location, rustc_middle::mir::Location) -> bool,
        dead_points: &[(usize, SegmentPoint)], exit_storage_ends: &[(SourceArm, Vec<Local>)],
        exit_paths: &BTreeMap<usize, SourceArm>, inherited_ends: &BTreeSet<(usize, String)>,
        arm_ends: &[(SourceArm, usize)],
        arm_jumps: &[(SourceArm, usize)],
        let_bindings: &LetBindings,
        reinit_fields: &BTreeSet<(usize, String)>, routes: &Routes, emptied: &(BTreeSet<rustc_middle::mir::Location>, BTreeSet<rustc_middle::mir::Location>), arena: &mut SiteArena,
    ) -> PlaceModel {
        // geo9b: a loop's arm that goes on after the loop is the leg the
        // loop left going on only for a place that outlives the loop: for
        // one declared in a loop a `break` written in the arm leaves, and
        // live where the arm's conditional forks (declared before it), the
        // place's scope ends at that `break`, so the arm is an arm.
        // (geo10: a binding of the program's own, `routes.bindings`; a
        // compiler temporary's scope is its expression's, a `while let`
        // scrutinee's the whole pass, which the `break` path leaves at the
        // loop's closing brace too.)
        let declared_in = |span: rustc_span::Span| !locals.is_empty()
            && locals.iter().all(|l| routes.bindings.contains(l) && routes.decl_spans.get(l).is_some_and(|d| span.contains(*d)));
        let own: Vec<SourceArm> = continuations.iter().copied().filter(|arm| !routes.continuation_spans.iter()
            .any(|(a, left, branch)| a == arm && declared_in(*left) && !declared_in(*branch))).collect();
        let left_arms = continuations.iter().filter(|arm| !own.contains(arm)).map(|arm| (branch_key(arm.branch), arm.index)).collect();
        let continuations = &own[..];
        let mut model = place::build_place(place::PlaceInput {
            name, column, locals, samples, by_sample, ctx, fork_rows, extra, terminals, table, function,
            joins_at, continuations, rpo, loop_branches, resumes, branch_rows, targets, arm_rows,
            end_rows, nesting, returning_arms, regions, dominates, after_join, dead_points,
            exit_storage_ends, exit_paths, inherited_ends, arm_ends, arm_jumps, let_bindings,
            reinit_fields, routes, emptied,
        }, arena);
        model.left_arms = left_arms;
        model
    }
}

// ---------------------------------------------------------------------------
// The plan census (`RV3_PLAN_CENSUS`): what the layout contract leaves open.
// ---------------------------------------------------------------------------

/// The endpoints a place's plan can't resolve, each with its cause (one
/// `(class, cause)` per item): an interval whose value arrives with no
/// boundary of its own, a path end with no known route, an unobserved range.
pub(crate) fn plan_gaps(place: &PlaceModel) -> Vec<(&'static str, &'static str, String)> {
    let mut out = Vec::new();
    for (leg, ivs) in &place.legs {
        let mut had = false;
        for iv in ivs {
            let has = live_value(&iv.state) || iv.state.has_value();
            if has && !had {
                let dot = place.boundaries.iter().any(|b| b.row == iv.from && (b.leg == *leg || b.leg.is_empty())
                    && (b.selection.is_dot() || matches!(b.structure, "fork" | "join" | "fn_entry" | "fn_entry_field")));
                let carried = place.carried.get(leg).is_some_and(|c| c.iter().any(|c| c.row == iv.from));
                if !dot {
                    out.push(("arrival", if carried { "carried to an arm's entry or a join" } else if leg.is_empty() { "a seam on the leg (join or loop exit)" } else { "an arm's seam" },
                        format!("{leg}@{}", iv.from)));
                }
            }
            had = has;
        }
    }
    for b in place.boundaries.iter().filter(|b| b.structure == "fn_exit" && b.route.is_none()) {
        out.push(("terminal", "a path end with no known route (an arm with several written exits)", format!("{}@{}", b.leg, b.row)));
    }
    for (leg, ranges) in &place.unobserved {
        for (from, to) in ranges {
            out.push(("unobserved", "running code with no cell for the place", format!("{leg}@{from}-{to}")));
        }
    }
    out
}

#[cfg(test)]
mod tests {

    #[test]
    fn release_endpoints_survive_display_label_collisions() {
        struct Check { guard: bool }
        impl rustc_driver::Callbacks for Check {
            fn config(&mut self, config: &mut rustc_interface::Config) {
                config.override_queries = Some(crate::portable::override_queries);
            }
            fn after_analysis<'tcx>(&mut self, _: &rustc_interface::interface::Compiler, tcx: TyCtxt<'tcx>) -> rustc_driver::Compilation {
                let binding_cache = crate::expr_visitor_utils::BindingNameCache::new();
                let mut krate = crate::facts::collect_crate(tcx, &|_| true, &binding_cache);
                assert!(krate.errors.is_empty(), "{:?}", krate.errors);
                let mut projected = false;
                let mut through_slot = false;
                let mut checked = 0;
                let mut aliases = 0;
                for facts in &mut krate.bodies {
                    let bwf = crate::portable::get_body_with_borrowck_facts(tcx, facts.def_id.expect_local());
                    let endpoints = |facts: &BodyFacts| facts.rows.iter().flat_map(|r| &r.facts).filter_map(|ev| {
                        let Fact::BorrowEnd { loan, .. } = ev.fact else { return None };
                        let info = facts.loans.iter().find(|i| i.loan == loan)?;
                        let lender = release_lender(tcx, &bwf.body, bwf, facts, info, ev.occurrence.at)?;
                        Some((loan, ev.occurrence, lender))
                    }).collect::<Vec<_>>();
                    let before = endpoints(facts);
                    let columns = endpoint_columns(tcx, &bwf.body, facts, &binding_cache);
                    aliases += columns.len();
                    for (_, _, lender) in &before {
                        match lender {
                            Lender::Column(Endpoint::Place(p)) => projected |= !p.projection.is_empty(),
                            Lender::Deref(Endpoint::Place(p)) => through_slot |= !p.projection.is_empty(),
                            _ => {}
                        }
                    }
                    // Both spellings are deliberately hostile to the old
                    // endpoint parser. They change no MIR place or loan.
                    for label in ["same display label", "call()"] {
                        for column in &mut facts.columns { column.name = label.into(); }
                        for name in facts.projected_columns.values_mut() { *name = label.into(); }
                        facts.bindings = std::rc::Rc::new(super::super::schema::BodyBindings {
                            locals: facts.bindings.locals.keys().map(|&local| (local, label.to_owned())).collect(),
                            declarations: facts.bindings.declarations.clone(), columns: facts.bindings.columns.clone(),
                        });
                        assert_eq!(endpoint_columns(tcx, &bwf.body, facts, &binding_cache), columns);
                        assert_eq!(endpoints(facts), before, "release endpoints changed with wording in {}", facts.func);
                    }
                    checked += before.len();
                }
                if self.guard {
                    assert!(aliases > 0, "fixture must exercise repeated MIR lowerings of one binding");
                } else {
                    assert!(checked >= 3, "fixture must exercise several releases");
                    assert!(projected && through_slot, "fixture must exercise field lenders and a dereference through a field");
                }
                rustc_driver::Compilation::Stop
            }
        }
        let sysroot = std::process::Command::new("rustc").args(["--print", "sysroot"]).output().unwrap();
        for (fixture, guard) in [
            (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/identity_release_endpoints.rs"), false),
            (concat!(env!("CARGO_MANIFEST_DIR"), "/tests/aggregate_hold_end_1941.rs"), true),
        ] {
            let args = ["rustc", fixture, "--sysroot", std::str::from_utf8(&sysroot.stdout).unwrap().trim(),
                "--edition=2024", "--crate-type=lib", "-Awarnings", "-Zmir-opt-level=0", "-Zmaximal-hir-to-mir-coverage"].map(str::to_owned);
            rustc_driver::run_compiler(&args, &mut Check { guard });
        }
    }
    use super::*;

    #[test]
    fn equal_neighbours_form_one_interval() {
        let points = [(1, Some('a')), (2, Some('a')), (3, Some('b')), (5, Some('b'))];
        assert_eq!(intervals(&points), vec![
            Interval { from: 1, to: 2, state: 'a' },
            Interval { from: 3, to: 5, state: 'b' },
        ]);
    }

    #[test]
    fn a_missing_cell_ends_the_interval() {
        let points = [(1, Some('a')), (2, None), (3, Some('a'))];
        assert_eq!(intervals(&points), vec![
            Interval { from: 1, to: 1, state: 'a' },
            Interval { from: 3, to: 3, state: 'a' },
        ]);
    }

    #[test]
    fn a_gap_between_two_values_is_a_hole() {
        let value = |s: &char| *s != 'm';
        assert_eq!(holes(&[(1, Some('a')), (2, None), (3, Some('a'))], value), vec![2]);
        // After a move the place has nothing to lose: not a hole.
        assert_eq!(holes(&[(1, Some('m')), (2, None), (3, Some('a'))], value), Vec::<usize>::new());
        // A place that ends and never comes back: not a hole.
        assert_eq!(holes(&[(1, Some('a')), (2, None)], value), Vec::<usize>::new());
    }

    #[test]
    fn a_place_forks_only_where_its_own_state_differs() {
        // A boundary on a leg through the branch.
        assert!(forks(&7, true, &[vec![], vec![7]], &[Some('a'), Some('a')]));
        // The arms leave it in different states.
        assert!(forks(&7, true, &[vec![]], &[Some('a'), Some('b')]));
        // Same state on every arm, no boundary inside: no fork.
        assert!(!forks(&7, true, &[vec![], vec![8]], &[Some('a'), Some('a')]));
        // Bound inside an arm: it lives on that arm, no fork.
        assert!(!forks(&7, false, &[vec![7]], &[Some('a'), None]));
        // An arm that doesn't observe the place doesn't make it fork.
        assert!(!forks(&7, true, &[vec![]], &[Some('a'), None]));
    }

    fn perm(init: Init, shared: bool, live: Option<bool>) -> Permission {
        Permission { init, partial: false, shared, mutable: false, reference_live: live, reserved: false }
    }

    #[test]
    fn the_selection_rule_keeps_dots_for_effects_and_statement_changes() {
        let (own, lent) = (perm(Init::Own, false, None), perm(Init::Own, true, None));
        // A fact effect is a dot even when nothing visible changes.
        assert_eq!(select(Some(&own), Some(&own), true, false, false), Selection::Effect);
        // Same permission, new loan ids: no dot.
        assert_eq!(select(Some(&lent), Some(&lent), false, true, true), Selection::SamePermission);
        // A statement binds or ends the place: a dot.
        assert_eq!(select(None, Some(&own), false, true, true), Selection::Lifetime);
        assert_eq!(select(Some(&own), None, false, true, true), Selection::Lifetime);
        // The same at a leg seam: the fork or join carries it.
        assert_eq!(select(None, Some(&own), false, false, true), Selection::Seam);
        assert_eq!(select(Some(&own), Some(&lent), false, false, true), Selection::Seam);
        // A permission change at a statement with no effect: a dot, reported as a fact gap.
        assert_eq!(select(Some(&own), Some(&lent), false, true, true), Selection::Unexplained);
        let (live, dead) = (perm(Init::Own, false, Some(true)), perm(Init::Own, false, Some(false)));
        assert_eq!(select(Some(&live), Some(&dead), false, true, true), Selection::Unexplained);
        assert_eq!(select(Some(&own), Some(&own), false, true, false), Selection::Unchanged);
        assert!([Selection::Effect, Selection::Lifetime, Selection::Unexplained].iter().all(|s| s.is_dot()));
        assert!([Selection::Seam, Selection::SamePermission, Selection::Unchanged].iter().all(|s| !s.is_dot()));
    }

    fn drawn(init: Init, lent: &[(usize, &'static str)], live: Option<bool>, holds: &[usize]) -> Drawn {
        Drawn { init, partial: false, lent: lent.to_vec(), reference_live: live, holds: holds.to_vec() }
    }

    fn rec(places: &[&str], loan: Option<usize>) -> EffectRec {
        EffectRec { kind: EffectKind::Move, places: places.iter().map(|p| p.to_string()).collect(), loan }
    }

    #[test]
    fn a_storage_end_of_an_empty_slot_is_no_dot() {
        let (moved, unassigned) = (perm(Init::Moved, false, None), perm(Init::Unassigned, false, None));
        assert_eq!(select(Some(&moved), Some(&unassigned), false, true, true), Selection::EmptyStorage);
        assert!(!Selection::EmptyStorage.is_dot());
    }

    #[test]
    fn a_fact_on_the_place_tree_explains_its_relatives() {
        assert!(related_places("s", "s") && related_places("s.a", "s") && related_places("s", "s.a.b"));
        assert!(related_places("*r", "r") && related_places("v[_]", "v"));
        assert!(!related_places("s", "st") && !related_places("s.a", "s.b"));
        let (own, partly) = (drawn(Init::Own, &[], None, &[]), drawn(Init::Partly, &[], None, &[]));
        // A move of `s.a` makes `s` partly moved.
        assert_eq!(attach_rule("s", &own, &partly, [rec(&["s.a"], None)].iter(), false), Some(Attachment::Place));
        assert_eq!(attach_rule("t", &own, &partly, [rec(&["s.a"], None)].iter(), false), None);
    }

    #[test]
    fn a_loan_fact_explains_every_place_that_gains_or_loses_it() {
        let (lent, free) = (drawn(Init::Own, &[(4, "shared")], None, &[]), drawn(Init::Own, &[], None, &[]));
        assert_eq!(loan_changes(&lent, &free), BTreeSet::from([4]));
        // The release of loan 4 names other places, but `x` loses it.
        assert_eq!(attach_rule("x", &lent, &free, [rec(&["r"], Some(4))].iter(), false), Some(Attachment::Loan));
        // Another loan doesn't.
        assert_eq!(attach_rule("x", &lent, &free, [rec(&["r"], Some(5))].iter(), false), None);
        // A holder's hold counts too.
        let (held, dropped) = (drawn(Init::Own, &[], Some(true), &[4]), drawn(Init::Own, &[], Some(true), &[]));
        assert_eq!(attach_rule("r", &held, &dropped, [rec(&["q"], Some(4))].iter(), false), Some(Attachment::Loan));
    }

    #[test]
    fn receipts_activations_and_liveness_ends_attach() {
        let (empty, own) = (drawn(Init::Unassigned, &[], None, &[]), drawn(Init::Own, &[], None, &[]));
        assert_eq!(attach_rule("x", &empty, &own, std::iter::empty(), true), Some(Attachment::Receipt));
        assert_eq!(attach_rule("x", &empty, &own, std::iter::empty(), false), None);
        let (reserved, active) = (drawn(Init::Own, &[(2, "shared")], None, &[]), drawn(Init::Own, &[(2, "mut")], None, &[]));
        assert!(activates(&reserved, &active));
        assert_eq!(attach_rule("v", &reserved, &active, std::iter::empty(), false), Some(Attachment::Activation));
        let (live, dead) = (drawn(Init::Own, &[], Some(true), &[1]), drawn(Init::Own, &[], Some(false), &[]));
        assert!(liveness_end(&live, &dead));
        assert_eq!(attach_rule("r", &live, &dead, std::iter::empty(), false), Some(Attachment::LivenessEnd));
        // Liveness plus a lost value is not just a liveness end.
        assert!(!liveness_end(&live, &drawn(Init::Moved, &[], Some(false), &[])));
    }

    #[test]
    fn a_call_is_named_as_written() {
        assert_eq!(written_callee("String::from(\"hi\")").as_deref(), Some("String::from"));
        // A method call's span starts at its name (MIR's `fn_span`).
        assert_eq!(written_callee("zip(b.iter())").as_deref(), Some("zip"));
        assert_eq!(written_callee("v.push(x)").as_deref(), Some("push"));
        assert_eq!(written_callee("(String::from(\"ab\"))").as_deref(), Some("String::from"));
        // fx8: a turbofish in the path's middle is left out, not the head cut off.
        assert_eq!(written_callee("Vec::<u8>::new()").as_deref(), Some("Vec::new"));
        assert_eq!(written_callee("(Vec::<u8>::new())").as_deref(), Some("Vec::new"));
        assert_eq!(written_callee("collect::<Vec<_>>()").as_deref(), Some("collect"));
    }

    #[test]
    fn a_statement_uses_its_operands_by_move_or_copy() {
        use rustc_middle::mir::{Local, Operand, Place};
        let (a, b) = (Place::from(Local::from_u32(1)), Place::from(Local::from_u32(2)));
        assert_eq!(statement_effects(&Rvalue::Use(Operand::Move(a))), vec![(a, "Move")]);
        assert_eq!(statement_effects(&Rvalue::Use(Operand::Copy(b))), vec![(b, "Copy")]);
    }

    #[test]
    fn an_operator_call_is_named_by_its_symbol() {
        assert_eq!(operator_symbol("add"), Some("+"));
        assert_eq!(operator_symbol("add_assign"), Some("+="));
        assert_eq!(operator_symbol("push"), None);
    }

    #[test]
    fn a_dead_holder_has_no_live_value() {
        assert!(live_value(&perm(Init::Own, false, Some(true))) && live_value(&perm(Init::Own, true, None)));
        assert!(!live_value(&perm(Init::Own, false, Some(false))) && !live_value(&perm(Init::Moved, false, None)));
        assert!(!Selection::DeadHolderRelease.is_dot());
    }

    #[test]
    fn a_break_target_merges_its_incoming_paths() {
        let (own, moved, lent) = (perm(Init::Own, false, None), perm(Init::Moved, false, None), perm(Init::Own, true, None));
        assert_eq!(merge_permissions(&[own.clone(), own.clone()]), Some(own.clone()));
        assert_eq!(merge_permissions(&[own.clone(), moved.clone()]).map(|p| p.init), Some(Init::Maybe));
        assert_eq!(merge_permissions(&[moved.clone(), moved.clone()]).map(|p| p.init), Some(Init::Moved));
        assert!(merge_permissions(&[own.clone(), lent]).is_some_and(|p| p.shared));
        // Partly moved on one path: the whole can't be used after the join.
        assert_eq!(merge_permissions(&[own.clone(), perm(Init::Partly, false, None)]).map(|p| p.init), Some(Init::Partly));
        assert_eq!(merge_permissions(&[]), None);
    }

    #[test]
    fn a_closures_unique_capture_is_an_exclusive_loan() {
        let p = drawn(Init::Own, &[(1, "unique")], None, &[]).permission();
        assert!(p.mutable && !p.shared);
        let p = drawn(Init::Own, &[(1, "shared")], None, &[]).permission();
        assert!(p.shared && !p.mutable);
    }

    #[test]
    fn a_rows_transient_states_are_no_interval() {
        // A two-phase borrow: reserved (shared) then activated (mutable) on L18.
        let points = vec![(17, Some("own")), (18, Some("own")), (18, Some("shared")), (18, Some("mut")), (20, Some("mut"))];
        assert_eq!(without_row_transients(&points), vec![(17, Some("own")), (18, Some("own")), (18, Some("mut")), (20, Some("mut"))]);
        // A drop and a new value on one row: the drop stays.
        let points = vec![(36, Some(Init::Own)), (37, Some(Init::Own)), (37, Some(Init::Moved)), (37, Some(Init::Moved)), (37, Some(Init::Own)), (37, Some(Init::Own))];
        assert_eq!(without_row_transients(&points), points);
    }

    #[test]
    fn a_field_inherits_its_structs_end_unless_moved_out() {
        let ends = BTreeSet::from([EffectKind::Drop, EffectKind::StorageDead]);
        assert_eq!(inherited_end(ends.clone(), Some(true)), ends);
        assert_eq!(inherited_end(ends.clone(), None), ends);
        // Moved out before the struct's drop: not dropped with it.
        assert_eq!(inherited_end(ends, Some(false)), BTreeSet::from([EffectKind::StorageDead]));
        // Nor moved with the struct.
        assert!(inherited_end(BTreeSet::from([EffectKind::Move]), Some(false)).is_empty());
    }

    #[test]
    fn branch_identity_is_numeric_not_allocated_text() {
        let key = branch_key(hir(7));
        assert_eq!(std::mem::size_of_val(&key), std::mem::size_of::<u32>(),
            "branch identity must carry the numeric compiler id, not allocated text");
    }

    #[test]
    fn typed_legs_keep_exact_ancestors_and_presentation_order() {
        let parent = Leg(vec![(BranchId(7), 0)]);
        let child = parent.child(BranchId(12), 1);
        assert_eq!(child.parent(), parent);
        assert!(child.starts_with(&parent));
        assert!(!child.starts_with(&Leg(vec![(BranchId(70), 0)])));
        assert!(!child.starts_with(&Leg(vec![(BranchId(7), 1)])));
        assert_eq!(child.to_string(), "7.0/12.1");
        let mut paths = vec![Leg::default(), child, parent];
        paths.extend([0, 1, 2, 7, 10, 12, 70, u32::MAX].into_iter().flat_map(|branch|
            [0, 1, 2, 10, 12, usize::MAX].map(|index| Leg(vec![(BranchId(branch), index)]))));
        let mut emitted = paths.iter().map(ToString::to_string).collect::<Vec<_>>();
        emitted.sort();
        paths.sort();
        assert_eq!(paths.iter().map(ToString::to_string).collect::<Vec<_>>(), emitted);
    }

    #[test]
    fn a_terminal_boundary_needs_the_path_to_end() {
        let per_leg: BTreeMap<Leg, Vec<(usize, Option<Init>)>> = BTreeMap::from([
            (Leg(vec![(BranchId(15), 0)]), vec![(7, Some(Init::Own)), (8, Some(Init::Own))]),
            (Leg(vec![(BranchId(15), 0), (BranchId(29), 0)]), vec![(8, Some(Init::Own))]),
            (Leg(vec![(BranchId(15), 0), (BranchId(29), 1)]), vec![(8, Some(Init::Own)), (9, Some(Init::Own))]),
        ]);
        // The `?` leaves leg 15.0 at L8; its continuing arm goes on.
        assert!(!path_ends(&per_leg, &Leg(vec![(BranchId(15), 0)]), 8));
        assert!(path_ends(&per_leg, &Leg(vec![(BranchId(15), 0), (BranchId(29), 0)]), 8));
    }

    #[test]
    fn an_exit_path_runs_on_the_only_arm_that_reaches_it() {
        let reached = [(0, BTreeSet::from([1, 2, 5])), (1, BTreeSet::from([3, 5]))];
        assert_eq!(only_reaching(&reached, &2), Some(0));
        assert_eq!(only_reaching(&reached, &5), None);
        assert_eq!(only_reaching(&reached, &9), None);
    }

    fn hir(local_id: u32) -> rustc_hir::HirId {
        let def_id = rustc_span::def_id::LocalDefId { local_def_index: rustc_span::def_id::DefIndex::from_u32(1) };
        rustc_hir::HirId { owner: rustc_hir::OwnerId { def_id }, local_id: rustc_hir::ItemLocalId::from_u32(local_id) }
    }

    #[test]
    fn a_join_is_never_drawn_above_its_arms() {
        // `(x, n) = match k { 0 => (s, 1), … };`: MIR's join stores on the
        // match's row (18), its arms end on 19-21, the match on 22.
        let arm_ends = [(SourceArm { branch: hir(5), index: 0 }, 19), (SourceArm { branch: hir(5), index: 2 }, 21)];
        assert_eq!(join_below_arms(hir(5), 18, &arm_ends, &[(hir(5), 22)]), 22);
        assert_eq!(join_below_arms(hir(5), 18, &arm_ends, &[]), 21);
        // A join already below its arms stays.
        assert_eq!(join_below_arms(hir(5), 23, &arm_ends, &[(hir(5), 22)]), 23);
        // Another branch's arms say nothing about it.
        assert_eq!(join_below_arms(hir(6), 18, &arm_ends, &[(hir(5), 22)]), 18);
    }

    #[test]
    fn an_undecided_arm_is_no_leg() {
        // A one-arm `match` (a `for` loop's `match into_iter(..)`) decides
        // nothing: its arm leaves the leg, and its entry is a plain row.
        let at = rustc_middle::mir::Location { block: rustc_middle::mir::BasicBlock::from_u32(1), statement_index: 0 };
        let (outer, inner) = (SourceArm { branch: hir(3), index: 0 }, SourceArm { branch: hir(4), index: 1 });
        let sample = Sample { row: 7, leg: vec![outer, inner], boundary: LegBoundary::ArmEntry(outer), input: SegmentPoint::Before(at), output: SegmentPoint::After(at), effect: false };
        let kept = decided_sample(&sample, &[hir(4)]);
        assert_eq!(kept.leg, vec![inner]);
        assert_eq!(kept.boundary, LegBoundary::Row(7));
        let both = decided_sample(&sample, &[hir(3), hir(4)]);
        assert_eq!(both.leg, vec![outer, inner]);
        assert_eq!(both.boundary, LegBoundary::ArmEntry(outer));
    }

    #[test]
    fn a_route_leaves_the_branches_inside_its_target() {
        let cont = Route { kind: Some(ExitKind::Continue), site: None, row: 25, written: None, leaves_fn: false, leaves: vec![BranchId(20)], outlived: false };
        assert!(cont.leaves(&BranchId(20)));
        assert!(!cont.leaves(&BranchId(75)), "a continue stays in its loop's own branch");
        let ret = Route { kind: Some(ExitKind::Return), site: None, row: 9, written: None, leaves_fn: true, leaves: Vec::new(), outlived: false };
        assert!(ret.leaves(&BranchId(20)) && ret.leaves(&BranchId(75)));
    }

    fn effect_boundary(row: usize, leg: &Leg, attachment: Attachment) -> ModelBoundary {
        ModelBoundary { row, leg: leg.clone(), changed: true, attachment: Some(attachment), ..Default::default() }
    }

    #[test]
    fn a_selected_attached_effect_divides_the_place() {
        let own = perm(Init::Own, false, None);
        let lent = perm(Init::Own, true, None);
        let legs = BTreeMap::from([
            (Leg::default(), vec![Interval { from: 1, to: 2, state: own.clone() }, Interval { from: 5, to: 6, state: own.clone() }]),
            (Leg(vec![(BranchId(7), 0)]), vec![Interval { from: 2, to: 3, state: own.clone() }, Interval { from: 3, to: 4, state: lent }]),
            (Leg(vec![(BranchId(7), 1)]), vec![Interval { from: 2, to: 4, state: own.clone() }]),
        ]);
        let rows = BTreeMap::from([(BranchId(7), (Some(2), Some(5)))]);
        let plan = |b: ModelBoundary| plan_branches(&legs, &[b], &[], &[Some(5)], &BTreeSet::from([BranchId(7)]), &rows, &BTreeSet::new(), &BTreeMap::new(), &Routes::default(), &BTreeMap::new(), &BTreeMap::new(), &BTreeSet::new(), &cells::PlaceCells::default(), false, &BTreeMap::new(), &|_| false);
        // A loan change on the arm with no fact of its own on the place
        // (an attachment rule's effect): the arms' states differ.
        let divided = plan(effect_boundary(3, &Leg(vec![(BranchId(7), 0)]), Attachment::Loan));
        assert!(divided[&BranchId(7)].forks, "{:?}", divided[&BranchId(7)]);
        assert_eq!(divided[&BranchId(7)].why, "an attached effect inside");
        // A reference's last use (D9) doesn't divide it (m167).
        let undivided = plan(effect_boundary(3, &Leg(vec![(BranchId(7), 0)]), Attachment::LivenessEnd));
        assert!(!undivided[&BranchId(7)].forks);
        // A `for` loop's head never divides it.
        let head = plan_branches(&legs, &[effect_boundary(3, &Leg(vec![(BranchId(7), 0)]), Attachment::Loan)], &[], &[Some(5)], &BTreeSet::from([BranchId(7)]), &rows,
            &BTreeSet::from([BranchId(7)]), &BTreeMap::new(), &Routes::default(), &BTreeMap::new(), &BTreeMap::new(), &BTreeSet::new(), &cells::PlaceCells::default(), false, &BTreeMap::new(), &|_| false);
        assert!(!head[&BranchId(7)].forks);
    }

    #[test]
    fn a_dividing_branch_owns_its_rows() {
        let own = perm(Init::Own, false, None);
        let legs = BTreeMap::from([
            (Leg::default(), vec![Interval { from: 1, to: 9, state: own.clone() }]),
            (Leg(vec![(BranchId(7), 0)]), vec![Interval { from: 3, to: 5, state: own.clone() }]),
        ]);
        let branch = |forks| PlaceBranch { forks, why: "", base_why: "", parent: Leg::default(), fork: Some(3), join: Some(6), split: Some(3), deferred: false, arms: Vec::new(), join_cell: None,
            compiler_join: None, binds_at_split: false, lead: None, lane: None, fork_cell: None, live_arm: None, loop_test: false };
        let spans = |forks| cover_spans(&legs, &BTreeMap::from([(BranchId(7), branch(forks))]), &BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new())
            .into_iter().map(|c| (c.leg, c.from, c.to)).collect::<Vec<_>>();
        assert_eq!(spans(true), vec![(Leg::default(), 1, 3), (Leg::default(), 6, 9), (Leg(vec![(BranchId(7), 0)]), 3, 5)]);
        assert_eq!(spans(false), vec![(Leg::default(), 1, 9), (Leg(vec![(BranchId(7), 0)]), 3, 5)]);
        // An unobserved range is never covered.
        let gaps = BTreeMap::from([(Leg::default(), vec![(4, 7)])]);
        let cut: Vec<_> = cover_spans(&legs, &BTreeMap::new(), &gaps, &BTreeMap::new(), &BTreeMap::new()).into_iter()
            .filter(|c| c.leg.is_empty()).map(|c| (c.from, c.to)).collect();
        assert_eq!(cut, vec![(1, 4), (7, 9)]);
    }

    fn dividing_branch(fork: usize, join: Option<usize>, arms: Vec<PlaceArm>) -> PlaceBranch {
        PlaceBranch { forks: true, why: "", base_why: "", parent: Leg::default(), fork: Some(fork), join, split: Some(fork), deferred: false, arms, join_cell: None,
            compiler_join: None, binds_at_split: false, lead: None, lane: None, fork_cell: None, live_arm: None, loop_test: false }
    }

    fn arm(index: usize, rows: Option<(usize, usize)>, exits: Vec<usize>, exit: Option<Permission>) -> PlaceArm {
        PlaceArm { index, observed: true, nested: Vec::new(), legs: Vec::new(), leaves: Vec::new(), exits, goes_round: false, returns: false, breaks_to: None, goes_to: None, rows, entry: None, exit, rejoins: false, latch_row: None, exit_stub: false, stub_row: None, entries: Vec::new(), cut: false }
    }

    #[test]
    fn an_arm_is_drawn_up_to_its_join_or_its_exit() {
        let own = perm(Init::Own, false, None);
        let mut branches = BTreeMap::from([(BranchId(7), dividing_branch(3, Some(8), vec![
            arm(0, Some((3, 6)), vec![5], None), arm(1, Some((6, 8)), Vec::new(), Some(own.clone())),
        ]))]);
        branches.get_mut(&BranchId(7)).unwrap().lane = Some(Leg::default());
        // The arm that reaches the join: its lane up to the join row (a mark
        // on the join row stays the arm's); past it, the trunk's.
        assert_eq!(lane_of(&branches, &Leg(vec![(BranchId(7), 1)]), 7, false), Leg(vec![(BranchId(7), 1)]));
        assert_eq!(lane_of(&branches, &Leg(vec![(BranchId(7), 1)]), 8, true), Leg(vec![(BranchId(7), 1)]));
        assert_eq!(lane_of(&branches, &Leg(vec![(BranchId(7), 1)]), 8, false), Leg::default());
        // The arm whose path leaves (its exit at L5, no edge into the join):
        // its lane ends at the exit.
        assert_eq!(lane_of(&branches, &Leg(vec![(BranchId(7), 0)]), 4, false), Leg(vec![(BranchId(7), 0)]));
        assert_eq!(lane_of(&branches, &Leg(vec![(BranchId(7), 0)]), 5, false), Leg::default());
        // Above the fork no arm is drawn.
        assert_eq!(lane_of(&branches, &Leg(vec![(BranchId(7), 1)]), 2, false), Leg::default());
    }

    /// Test points as observations, each its own site.
    fn observed(per_leg: BTreeMap<Leg, Vec<(usize, Option<Permission>)>>) -> BTreeMap<Leg, Vec<Observation>> {
        let mut n = 0;
        per_leg.into_iter().map(|(leg, points)| (leg, points.into_iter().map(|(row, state)| {
            n += 1;
            Observation { row, state, at: None, site: SiteId(n) }
        }).collect())).collect()
    }

    #[test]
    fn a_path_jumps_over_rows_that_never_run() {
        // D15: the leg's observation of L3 is the checked path's (it never
        // runs, `never_runs`, and the dead code moved the place there). The
        // path that runs leaves L2 owning the value and comes back at L5:
        // one run in that state, a jump beside L3-L4, not a stroke on them.
        let own = perm(Init::Own, false, None);
        let moved = Permission { init: Init::Moved, ..own.clone() };
        let per_leg = BTreeMap::from([(Leg::default(), vec![(1, Some(own.clone())), (2, Some(own.clone())), (3, Some(moved)), (5, Some(own.clone())), (6, Some(own.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::from([SiteId(3)]), &BTreeSet::from([3]), &BTreeSet::new(), &mut BTreeMap::new(), &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new(), &|_, _| true, &|_, _| None, &BTreeSet::new());
        let spans: Vec<(usize, usize, bool)> = lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.jump)).collect();
        assert_eq!(spans, vec![(1, 2, false), (2, 5, true), (5, 6, false)]);
        // Without the dead site the move is the leg's own: its line stops
        // at its last observation in its value.
        let per_leg = BTreeMap::from([(Leg::default(), vec![(1, Some(own.clone())), (2, Some(own.clone())), (3, Some(Permission { init: Init::Moved, ..own.clone() })), (5, Some(own.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut BTreeMap::new(), &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new(), &|_, _| true, &|_, _| None, &BTreeSet::new());
        assert_eq!(lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.jump)).collect::<Vec<_>>(), vec![(1, 2, false)]);
    }

    #[test]
    fn a_lane_is_stroked_only_where_its_state_arrives() {
        let (own, maybe, lent) = (perm(Init::Own, false, None), perm(Init::Own, false, None), perm(Init::Own, true, None));
        let maybe = Permission { init: Init::Maybe, ..maybe };
        let mut branches = BTreeMap::new();
        // Own after L2, own arriving at L3: stroked. Own after L3, lent
        // arriving at L5 with nothing between: the state changed on an edge
        // the leg doesn't observe, so L3-L5 isn't stroked.
        let per_leg = BTreeMap::from([(Leg::default(), vec![(2, Some(own.clone())), (3, Some(own.clone())), (5, Some(lent.clone())), (6, Some(lent.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new(), &|_, _| true, &|_, _| None, &BTreeSet::new());
        let rows: Vec<(usize, usize, bool)> = lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.state.shared)).collect();
        assert_eq!(rows, vec![(2, 3, false), (5, 6, true)]);
        // Task B: maybe arriving at L5 from own with nothing between is a
        // CFG merge (only a merge makes a place maybe initialized): the
        // leg's run goes on from L3 in the merged state, its first site the
        // merge (`merge`), not stopped in empty space.
        let per_leg = BTreeMap::from([(Leg::default(), vec![(2, Some(own.clone())), (3, Some(own.clone())), (5, Some(maybe.clone())), (6, Some(maybe.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new(), &|_, _| true, &|_, _| None, &BTreeSet::new());
        let rows: Vec<(usize, usize, Init)> = lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.state.init)).collect();
        assert_eq!(rows, vec![(2, 3, Init::Own), (3, 6, Init::Maybe)]);
        assert!(lanes[&Leg::default()].spans[1].sites.rules.contains(&"merge"));
    }

    #[test]
    fn a_dividing_branch_has_a_lane_per_arm_and_its_rows_are_theirs() {
        let own = perm(Init::Own, false, None);
        let mut branches = BTreeMap::from([(BranchId(7), dividing_branch(3, Some(6), vec![
            arm(0, Some((3, 5)), Vec::new(), Some(own.clone())), arm(1, None, Vec::new(), Some(own.clone())),
        ]))]);
        // The trunk observed across the branch (its condition's row, then
        // past the join) and the first arm's own rows.
        let per_leg = BTreeMap::from([
            (Leg::default(), vec![(1, Some(own.clone())), (3, Some(own.clone())), (6, Some(own.clone())), (8, Some(own.clone()))]),
            (Leg(vec![(BranchId(7), 0)]), vec![(3, Some(own.clone())), (4, Some(own.clone()))]),
        ]);
        // (Task B2: the trunk's row-6 observation, the third site, is the
        // branch's join.)
        let joins = BTreeMap::from([(BranchId(7), BTreeSet::from([SiteId(3)]))]);
        let lanes = lane_plan(&observed(per_leg), &joins, &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new(), &|_, _| true, &|_, _| None, &BTreeSet::new());
        assert_eq!(branches[&BranchId(7)].lane.as_ref(), Some(&Leg::default()));
        assert_eq!(lanes.keys().cloned().collect::<Vec<_>>(), vec![Leg::default(), Leg(vec![(BranchId(7), 0)]), Leg(vec![(BranchId(7), 1)])]);
        // The trunk isn't stroked inside the branch; the arm is, from the
        // fork along its own observations and its edge into the join (from
        // its last observation to the join's site), and the implicit `else`
        // has no rows of its own.
        let spans = |lane: &Leg| lanes[lane].spans.iter().map(|s| (s.from, s.to)).collect::<Vec<_>>();
        assert_eq!(spans(&Leg::default()), vec![(1, 3), (6, 8)]);
        assert_eq!(spans(&Leg(vec![(BranchId(7), 0)])), vec![(3, 6)]);
        assert!(spans(&Leg(vec![(BranchId(7), 1)])).is_empty());
        assert!(lanes[&Leg(vec![(BranchId(7), 0)])].spans[0].sites.rules.contains(&"exit"));
        // Without the join's site the arm's edge into it is unknown: its
        // line stops at its last observation (no fill).
        let per_leg = BTreeMap::from([
            (Leg::default(), vec![(1, Some(own.clone())), (3, Some(own.clone())), (6, Some(own.clone())), (8, Some(own.clone()))]),
            (Leg(vec![(BranchId(7), 0)]), vec![(3, Some(own.clone())), (4, Some(own.clone()))]),
        ]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new(), &|_, _| true, &|_, _| None, &BTreeSet::new());
        assert_eq!(lanes[&Leg(vec![(BranchId(7), 0)])].spans.iter().map(|s| (s.from, s.to)).collect::<Vec<_>>(), vec![(3, 4)]);
    }

    #[test]
    fn a_gap_between_equal_states_is_filled() {
        let mut points = vec![(1, Some(Init::Own)), (2, None), (3, None), (4, Some(Init::Own)), (5, None), (6, Some(Init::Moved)), (7, None), (8, Some(Init::Moved))];
        fill_unobserved(&mut points, |s| *s == Init::Own, &[]);
        assert_eq!(points, vec![(1, Some(Init::Own)), (2, Some(Init::Own)), (3, Some(Init::Own)), (4, Some(Init::Own)), (5, None), (6, Some(Init::Moved)), (7, None), (8, Some(Init::Moved))]);
        // A row that never runs stays a gap.
        let mut points = vec![(1, Some(Init::Own)), (2, None), (3, Some(Init::Own))];
        fill_unobserved(&mut points, |s| *s == Init::Own, &[2]);
        assert_eq!(points[1], (2, None));
    }

    #[test]
    fn a_gap_inside_a_place_is_unobserved() {
        let value = |s: &char| *s != 'm';
        assert_eq!(unobserved(&[(1, Some('a')), (2, None), (4, Some('a'))], value), vec![(2, 4)]);
        // Before the first value, or after the value is gone: no gap.
        assert_eq!(unobserved(&[(1, None), (2, Some('a'))], value), vec![]);
        assert_eq!(unobserved(&[(1, Some('a')), (2, Some('m')), (3, None), (4, Some('a'))], value), vec![]);
    }

    #[test]
    fn the_live_leg_is_the_arm_that_runs_the_row_or_the_join() {
        let mut per_leg: BTreeMap<Leg, Vec<(usize, Option<char>)>> = BTreeMap::new();
        // The leg the branch left carries an arm's exit path (row 5), the
        // else arm runs rows 5..6, and the branch joins at row 7.
        per_leg.insert(Leg::default(), vec![(3, Some('o')), (5, Some('p')), (7, Some('j'))]);
        per_leg.insert(Leg(vec![(BranchId(24), 1)]), vec![(5, Some('o')), (6, Some('o'))]);
        let live = live_rows(&per_leg, &[(7, Leg::default())]);
        assert_eq!(live[&3].state, Some('o'));
        // Row 5: the then arm's exit path ends there (on the parent leg),
        // the else arm goes on: the else arm is live.
        assert_eq!(live[&5], LiveRow { leg: Leg(vec![(BranchId(24), 1)]), state: Some('o') });
        assert_eq!(live[&6].leg, Leg(vec![(BranchId(24), 1)]));
        // The join row: the leg the branch left, with the joined cell.
        assert_eq!(live[&7], LiveRow { leg: Leg::default(), state: Some('j') });
        // A row no leg observes keeps the previous row's.
        assert_eq!(live[&4].state, Some('o'));
    }

    #[test]
    fn an_arm_that_goes_on_is_live_over_one_that_ends() {
        let mut per_leg: BTreeMap<Leg, Vec<(usize, Option<char>)>> = BTreeMap::new();
        per_leg.insert(Leg::default(), vec![(2, Some('o')), (8, Some('j'))]);
        per_leg.insert(Leg(vec![(BranchId(1), 0)]), vec![(3, Some('p')), (5, Some('p'))]);
        per_leg.insert(Leg(vec![(BranchId(1), 1)]), vec![(5, Some('o')), (7, Some('o'))]);
        let live = live_rows(&per_leg, &[(8, Leg::default())]);
        assert_eq!(live[&5].leg, Leg(vec![(BranchId(1), 1)]));
        // Row 6: no observation; the else arm spans it.
        assert_eq!(live[&6], LiveRow { leg: Leg(vec![(BranchId(1), 1)]), state: Some('o') });
    }

    #[test]
    fn a_sample_touches_both_ends_of_its_edge() {
        use rustc_middle::mir::{BasicBlock, Location};
        let (a, b) = (Location { block: BasicBlock::from_u32(1), statement_index: 3 }, Location { block: BasicBlock::from_u32(2), statement_index: 0 });
        assert_eq!(point_locations(SegmentPoint::Edge { from: a, to: b }), vec![a, b]);
        assert_eq!(point_locations(SegmentPoint::After(a)), vec![a]);
    }

    #[test]
    fn arrows_follow_the_fact_kind() {
        let p = |i| Endpoint::Place(PlaceId::local(Local::from_usize(i)));
        let mv = Fact::Move { path: "s".into(), to: "t".into(), in_macro: None };
        assert_eq!(arrow(&mv, 3, || Some((p(1), p(2))), || None, |_| None), Some(Arrow::Move { from: p(1), to: p(2), row: 3 }));
        let ret = Fact::Move { path: "s".into(), to: RETURN_PLACE_NAME.into(), in_macro: None };
        assert_eq!(arrow(&ret, 4, || Some((p(1), Endpoint::Caller)), || None, |_| None), Some(Arrow::Return { from: p(1), row: 4 }));
        // (A binding the program named `_0` or `caller` or `foo()` is still a typed Place, never a return or call.)
        let named = Fact::Move { path: "s".into(), to: "_0".into(), in_macro: None };
        assert_eq!(arrow(&named, 4, || Some((p(1), p(2))), || None, |_| None), Some(Arrow::Move { from: p(1), to: p(2), row: 4 }));
        let end = Fact::BorrowEnd { loan: 2, lender: "x".into(), holder: "r".into(), why: String::new(), to_line: 0, to_col: 0 };
        assert_eq!(arrow(&end, 5, || None, || Some(p(2)), |_| Some(Lender::Column(p(1)))),
            Some(Arrow::Release { holder: Some(p(2)), lender: Some(Lender::Column(p(1))), loan: 2, row: 5 }));
        let hold = Fact::HoldEnd { loan: 2, holder: "q".into(), to_line: 0, to_col: 0 };
        assert_eq!(arrow(&hold, 6, || None, || Some(p(3)), |_| Some(Lender::Column(Endpoint::Caller))),
            Some(Arrow::Release { holder: Some(p(3)), lender: None, loan: 2, row: 6 }));
        let drop = Fact::ScopeEnd { path: "s".into(), note: "" };
        assert_eq!(arrow(&drop, 7, || None, || None, |_| None), None);
        // T3: returned moves, copies, and reborrows map to `Arrow::Return` via `Endpoint::Caller`.
        let ret_angle = Fact::Move { path: "v".into(), to: "<return>".into(), in_macro: None };
        assert_eq!(arrow(&ret_angle, 14, || Some((p(1), Endpoint::Caller)), || None, |_| None), Some(Arrow::Return { from: p(1), row: 14 }));
        let ret_copy = Fact::Copy { path: "src".into(), to: "<return>".into(), in_macro: None };
        assert_eq!(arrow(&ret_copy, 32, || Some((p(1), Endpoint::Caller)), || None, |_| None), Some(Arrow::Return { from: p(1), row: 32 }));
        let ret_reborrow = Fact::Borrow { loan: 0, lender: "*s".into(), kind: FactBorrowKind::Shared, holder: "<return>".into() };
        assert_eq!(arrow(&ret_reborrow, 13, || Some((p(1), Endpoint::Caller)), || None, |_| None), Some(Arrow::Return { from: p(1), row: 13 }));
    }

    #[test]
    fn typed_endpoint_identity_ignores_colliding_labels() {
        use rustc_hir::def_id::{CrateNum, DefId, DefIndex};
        use rustc_middle::mir::{BasicBlock, Location};
        let loc1 = Location { block: BasicBlock::from_u32(0), statement_index: 1 };
        let loc2 = Location { block: BasicBlock::from_u32(0), statement_index: 2 };
        let def_a = DefId { krate: CrateNum::from_u32(0), index: DefIndex::from_u32(10) };
        let def_b = DefId { krate: CrateNum::from_u32(0), index: DefIndex::from_u32(11) };
        let p1 = Endpoint::Place(PlaceId::local(Local::from_usize(1)));
        let p2 = Endpoint::Place(PlaceId::local(Local::from_usize(2)));
        let call1 = Endpoint::Call(crate::facts::call_relationships::CallId { callee: def_a, at: loc1 });
        let call2 = Endpoint::Call(crate::facts::call_relationships::CallId { callee: def_a, at: loc2 });
        let call_b = Endpoint::Call(crate::facts::call_relationships::CallId { callee: def_b, at: loc1 });
        let site1 = Endpoint::CallSite(loc1);
        let closure1 = Endpoint::ClosureCall(loc1);
        // Same display label on different compiler identities must never collide.
        assert_ne!(p1, p2);
        assert_ne!(p1, call1);
        assert_ne!(p1, Endpoint::Caller);
        assert_ne!(p1, Endpoint::Temporary(PlaceId::local(Local::from_usize(1))));
        assert_ne!(call1, call2);
        assert_ne!(call1, call_b);
        assert_ne!(call1, site1);
        assert_ne!(call1, closure1);
        // Same CallId (e.g. Add::add from Fact::Borrow and transfers) coalesces regardless of wording.
        let same_call = Endpoint::Call(crate::facts::call_relationships::CallId { callee: def_a, at: loc1 });
        assert_eq!(
            Arrow::Copy { from: p1.clone(), to: call1.clone(), row: 2 },
            Arrow::Copy { from: p1.clone(), to: same_call, row: 2 },
        );
        // Distinct locals named identically produce distinct Move arrows.
        assert_ne!(
            Arrow::Move { from: p1.clone(), to: call1.clone(), row: 3 },
            Arrow::Move { from: p2, to: call1, row: 3 },
        );
    }
}
