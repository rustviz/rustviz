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
use sites::{EffectIx, FlowRole, Phase, DrawPlace, PlaceIx, SiteArena, SiteId, SiteOrigin};
pub(crate) use release_ends::{EndEndpoint, EndHolder, EndOccurrence, EndReason, EndWhy, PathId, PathKind, Rejoin, guard_binding_loan};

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
        obs[i].site = arena.derived(place, "fill", of, route, obs[i].row);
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
    pub init: &'static str,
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
        else if incoming.iter().any(Permission::has_value) && incoming.iter().any(|p| !p.has_value()) { "maybe" }
        else if incoming.iter().all(Permission::has_value) {
            // Present on every path, partly moved on some: not usable whole.
            if incoming.iter().any(|p| p.init == "maybe") { "maybe" } else { "partly" }
        } else { "moved" };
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
    /// D1: true when this arm transfer writes into a conditional's staging
    /// temporary and the visible destination receives the selected value only
    /// at the common MIR assignment after the branches join (`Join::changes`'s
    /// `result_store`).
    pub staged_branch_result: bool,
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

/// The blocks that run at runtime: reachable from the start without
/// borrowck's imaginary edges, taking only the matching target of a switch
/// whose operand its block sets to a constant (`if true`), no cleanup.
pub(crate) fn running_blocks<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeSet<rustc_middle::mir::BasicBlock> {
    running_successors(tcx, body).into_keys().collect()
}

/// The blocks that run (`running_blocks`), each with the blocks that run
/// after it: its runtime successors, no cleanup.
pub(crate) fn running_successors<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>)
    -> BTreeMap<rustc_middle::mir::BasicBlock, Vec<rustc_middle::mir::BasicBlock>>
{
    running_successors_with(tcx, body, true)
}

/// The blocks that run only past a call of a local closure that never
/// returns: no path reaches them at runtime, though the borrow checker
/// checks them (unlike an arm a constant switch never takes, which the
/// drawing shows as checked).
pub(crate) fn blocks_after_never_returning_calls<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> BTreeSet<rustc_middle::mir::BasicBlock> {
    let running = running_successors_with(tcx, body, true);
    running_successors_with(tcx, body, false).into_keys().filter(|b| !running.contains_key(b)).collect()
}

/// What the calls of local closures whose MIR never returns (`(|| -> T {
/// panic!() })()`) cut off: MIR gives each a return edge, which never
/// runs, so neither does the code only that edge reaches
/// (`blocks_after_never_returning_calls`), nor the call's write of its
/// result.
#[derive(Debug, Default)]
pub(crate) struct NeverReturning {
    pub calls: BTreeSet<rustc_middle::mir::Location>,
    pub after: BTreeSet<rustc_middle::mir::BasicBlock>,
}

impl NeverReturning {
    pub(crate) fn of<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>) -> Self {
        let calls = body.basic_blocks.iter_enumerated().filter(|(_, data)| !data.is_cleanup).filter_map(|(bb, data)| match &data.terminator().kind {
            TerminatorKind::Call { func, target: Some(_), .. } if super::body::closure_has_no_return(tcx, func) => Some(body.terminator_loc(bb)),
            _ => None,
        }).collect();
        Self { calls, after: blocks_after_never_returning_calls(tcx, body) }
    }

    /// Whether an effect at `occurrence` would happen only once such a
    /// call returned: in the code after it, on its return edge, or (for
    /// `result`, an `Init`) the call's write of its result.
    pub(crate) fn cuts(&self, occurrence: Occurrence, result: bool) -> bool {
        self.after.contains(&occurrence.at.block) || occurrence.successor.is_some_and(|s| self.after.contains(&s.block))
            || result && self.calls.contains(&occurrence.at)
    }

    /// Whether a transport happens only past such a call: its code is
    /// after the call, or it carries the call's result.
    pub(crate) fn cuts_transfer(&self, transfer: &transfers::Transfer) -> bool {
        self.after.contains(&transfer.at.block)
            || transfer.producer.as_ref().is_some_and(|p| self.calls.contains(p))
    }

    /// Whether code at all of `locations` (some) runs only past such a call.
    pub(crate) fn cuts_all(&self, locations: &BTreeSet<rustc_middle::mir::Location>) -> bool {
        !locations.is_empty() && locations.iter().all(|l| self.after.contains(&l.block))
    }
}

fn running_successors_with<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, closures: bool)
    -> BTreeMap<rustc_middle::mir::BasicBlock, Vec<rustc_middle::mir::BasicBlock>>
{
    use rustc_middle::mir::{Operand, START_BLOCK};
    let constant_of = |data: &rustc_middle::mir::BasicBlockData<'tcx>, op: &Operand<'tcx>| -> Option<u128> {
        let c = match op {
            Operand::Constant(c) => c.clone(),
            // (The block's last write of the local, if nothing after it can
            // write it: a store through a pointer (`*r = 0` after `let r =
            // &mut n`) may, so it ends the search unproven.)
            Operand::Move(p) | Operand::Copy(p) if p.projection.is_empty() => data.statements.iter().rev().find_map(|st| match &st.kind {
                StatementKind::Assign(a) if a.0 == *p => Some(match &a.1 { Rvalue::Use(Operand::Constant(c)) => Some(c.clone()), _ => None }),
                StatementKind::Assign(a) if a.0.local == p.local || a.0.is_indirect() => Some(None),
                StatementKind::FakeRead(..) | StatementKind::PlaceMention(..) | StatementKind::StorageLive(..) | StatementKind::StorageDead(..)
                    | StatementKind::AscribeUserType(..) | StatementKind::Retag(..) | StatementKind::Coverage(..) | StatementKind::Nop
                    | StatementKind::Assign(..) => None,
                _ => Some(None),
            })??,
            _ => return None,
        };
        c.const_.try_eval_bits(tcx, body.typing_env(tcx))
    };
    let (mut seen, mut queue) = (BTreeMap::new(), vec![START_BLOCK]);
    while let Some(b) = queue.pop() {
        let data = &body.basic_blocks[b];
        if data.is_cleanup || seen.contains_key(&b) { continue; }
        let next: Vec<_> = match &data.terminator().kind {
            TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => vec![*real_target],
            TerminatorKind::SwitchInt { discr, targets } => match constant_of(data, discr) {
                Some(value) => vec![targets.target_for_value(value)],
                None => targets.all_targets().to_vec(),
            },
            TerminatorKind::Unreachable => Vec::new(),
            // (A call of a local closure whose MIR never returns, `(|| -> i32
            // { panic!() })()`: nothing after it runs, `skipped_closure_returns`.)
            TerminatorKind::Call { func, .. } if closures && super::body::closure_has_no_return(tcx, func) => Vec::new(),
            other => other.successors().filter(|s| !body.basic_blocks[*s].is_cleanup).collect(),
        };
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

/// A literal is a real destination even when MIR stages it in an unnamed
/// local. Keep the aggregate's type and the caller destination when known.
fn aggregate_destination_phrase<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts, flow: &ModelFlow<'_, 'tcx>,
    at: rustc_middle::mir::Location) -> Option<place_wording::PlacePhrase> {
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
            let mut stack: Vec<rustc_middle::mir::BasicBlock> = body.basic_blocks[from].terminator().successors().collect();
            while let Some(b) = stack.pop() {
                if seen.insert(b) { stack.extend(body.basic_blocks[b].terminator().successors()); }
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
        let (mut seen, mut queue) = (BTreeSet::new(), body.basic_blocks[a.block].terminator().successors().collect::<Vec<_>>());
        while let Some(x) = queue.pop() {
            if x == b.block { return true; }
            if body.basic_blocks[x].is_cleanup || !seen.insert(x) { continue; }
            queue.extend(body.basic_blocks[x].terminator().successors());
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
    use rustc_hir::{ExprKind, LoopSource, MatchSource, Node};
    decided.iter().filter_map(|&branch| {
        let Node::Expr(rustc_hir::Expr { kind: ExprKind::Match(_, arms, MatchSource::ForLoopDesugar), .. }) = tcx.hir_node(branch) else { return None };
        let body_arm = arms.iter().position(|arm| !matches!(arm.body.kind, ExprKind::Break(..)))?;
        let span = tcx.hir_parent_iter(branch).find_map(|(_, node)| match node {
            Node::Expr(rustc_hir::Expr { kind: ExprKind::Loop(_, _, LoopSource::ForLoop, _), span, .. }) => Some(*span),
            _ => None,
        })?;
        Some((branch_key(branch), (tcx.end_row_of(span.source_callsite()).0, body_arm)))
    }).collect()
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
    /// Each terminal's written exit (an index into `exits`), if it is one.
    pub terminal_exits: Vec<Option<usize>>,
    /// The written exits, each with the branches (keys) it leaves.
    pub exits: Vec<(HirExit, Vec<BranchId>)>,
    /// The `for` loops' heads (`MatchSource::ForLoopDesugar` branches), by
    /// key: one pass of the body is drawn, so no place forks there.
    pub loop_heads: BTreeSet<BranchId>,
    /// The loop tests (`loop_branches`: a branch whose switch decides each
    /// pass of a loop, a `while`'s condition), by key.
    pub loop_tests: BTreeSet<BranchId>,
    /// txfix5: the loop tests no student wrote, a `while` / `while let`'s
    /// condition or a `for` loop's `next()` match (desugared), as opposed
    /// to a `match` or `if` written inside a `loop`.
    pub desugared_tests: BTreeSet<BranchId>,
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
    /// Joins drawn below the source row of their MIR join location
    /// (`join_below_arms`): the location and the row drawn.
    pub late_joins: Vec<(rustc_middle::mir::Location, usize)>,
    /// The arms (leg labels) of each path that reaches the join of a branch
    /// one of its arms is in (not a loop's), with that arm: the path goes on
    /// past the join, whatever another arm on it (a `?`'s, which has no
    /// join) does.
    pub joining: Vec<(BTreeSet<Leg>, Leg)>,
    /// The locals named by the code of each row that never runs.
    pub dead_row_locals: BTreeMap<usize, BTreeSet<Local>>,
    /// Each branch's number of arms (HIR: an `if` has two, its `else`
    /// implicit or not; a `match` one per arm; a `let … else` two).
    pub arm_counts: BTreeMap<BranchId, usize>,
    /// geoX (M3): each branch's arms that never run (`BodyFacts::dead_arms`:
    /// the edge into them is a constant condition's other edge, or a
    /// pattern's that can't fail).
    pub dead_arms: BTreeMap<BranchId, BTreeSet<usize>>,
    /// Each branch's MIR join row (`PlaceBranch::compiler_join`).
    pub compiler_joins: BTreeMap<BranchId, usize>,
    /// The branches whose MIR join lies past calls that never return
    /// (`NeverReturning`): every arm ends in one, so nothing joins.
    pub cut_joins: BTreeSet<BranchId>,
    /// The calls of local closures that never return (`NeverReturning`).
    pub never_returning_calls: BTreeSet<rustc_middle::mir::Location>,
    /// The arms (branch key, index) every edge of which into the branch's
    /// join lies past such a call: they never reach it.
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
    /// The `for` loops' heads with their last line and the arm that runs
    /// the body (`for_loop_heads`), by key.
    pub loop_body: BTreeMap<BranchId, (usize, usize)>,
    /// The samples of `for` loops' `None` edges, drawn on their loop's last
    /// line (`exit_rows`).
    pub exhaustion_samples: BTreeSet<usize>,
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
        if seen.insert(b) { queue.extend(body.basic_blocks[b].terminator().successors()); }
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
    // (A reborrow of another kind through a temporary reference, `&mut a`
    // passed where `&` is expected, is the compiler's coercion: the written
    // borrow is its own fact.)
    let same_kind = |mutable: bool, through: &[rustc_middle::mir::Location]| through.iter().all(|at| matches!(
        body[at.block].statements.get(at.statement_index).map(|st| &st.kind),
        Some(StatementKind::Assign(a)) if matches!(a.1, Rvalue::Ref(_, kind, _) if matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }) == mutable)));
    let name = |traced: &super::flow::Traced<'tcx>| match &traced.origin {
        Origin::Borrow { mutable, .. } if !same_kind(*mutable, &traced.through) => None,
        Origin::Borrow { mutable, referent, at: borrowed_at } => match &**referent {
            Origin::Place(p) => named(p).map(|(ep, name)| (ep, name, if *mutable { "LendMut" } else { "Lend" }, Some(*p), None)),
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
                        Origin::Place(q) => named(q).map(|(ep, name)| (ep, name, if *mutable { "LendMut" } else { "Lend" }, Some(*q), Some(*inner))),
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
    if let Some(expression) = operator_expression_at(tcx, body, at) { return Some(expression); }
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
            if seen.insert(b) { work.extend(body[b].terminator().successors()); }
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
            && body[up].terminator().successors().any(|s| !reaches(s)) {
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
pub(crate) fn written_through(facts: &BodyFacts, local: Local) -> Vec<String> {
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
    pub init: &'static str,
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
        let init = match init {
            Init::Own => "own", Init::Moved => "moved", Init::Maybe => "maybe",
            Init::Partly => "partly", Init::Unassigned => "unassigned",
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
        matches!(self.init, "own" | "maybe" | "partly")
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
        matches!(self.init, "own" | "maybe" | "partly")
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
pub(crate) struct BodyId {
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
    pub id: EffectId,
    pub row: usize,
    pub route: DropRoute,
    pub place: PlaceId,
    pub label: String,
    #[serde(skip)]
    pub label_phrase: Option<place_wording::PlacePhrase>,
    pub column: Option<String>,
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
    Some(DropRecord { id, row, route: ev.drop_route, place, label, label_phrase, column, how, at_reassign,
        flag, frees_box: ty.is_box() && how != DropHow::NothingToDrop, box_emptied, temporary, generic, extended, scope, lent_with, iterator_rest })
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
    pub merge_cause: Option<&'static str>,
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
        Self { sample: None, ends: Vec::new(), last_uses: Vec::new(), row: 0, leg: Leg::default(), changed: false, selection: Selection::Effect, attachment: None, at: None,
            effects: BTreeSet::new(), drops: Vec::new(), reassigned_value: false,
            structure: "row", arms: Vec::new(), point: None, rank: 0, branch: None, route: None, loans: BTreeSet::new(),
            occurrences: Vec::new(), parent_store: false, assigned_part: None, unbound: false, staged: None, binds: None, looped: None, pass_scope: false, pass_scope_locals: BTreeSet::new(), jumps_to: None, merge: false, entry: false, entering: Vec::new(), looped_exit: None, imaginary: false, merge_cause: None, after_join: None, call: None, never_returns: None, cond_why: None, sites: Vec::new() }
    }
}

/// Body-local compiler identity. Display text is emitted only for diagnostics.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct BranchId(pub u32);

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
pub(crate) struct Leg(pub Vec<(BranchId, usize)>);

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
    fn values_mut(&mut self) -> impl Iterator<Item = &mut PlaceModel> { self.entries.iter_mut() }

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
}

impl PlaceArm {
    /// Whether the arm's path never reaches its branch's join: it leaves
    /// (a `break`, a `return`, `PlaceArm::leaves` and `exits`) and has no
    /// edge into the join (`exit`). An arm one of whose paths leaves, a
    /// `?` in it, still reaches the join on the others.
    pub(crate) fn leaves_branch(&self) -> bool {
        if self.rejoins { return false; }
        if self.latch_row.is_some() { return true; }
        self.exit.is_none() && (!self.leaves.is_empty() || !self.exits.is_empty())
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
/// - it isn't a `for` loop's head (one pass of the body is drawn);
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
) -> BTreeMap<BranchId, PlaceBranch> {
    let arms_of = |key: &BranchId| -> BTreeSet<usize> { legs.keys().flat_map(|l| leg_arm_list(l)).filter(|(b, _)| b == key).map(|(_, i)| i).collect() };
    let through = |leg: &Leg, key: &BranchId| leg_arm_list(leg).iter().any(|(b, _)| b == key);
    let structural = |b: &ModelBoundary| matches!(b.structure, "fork" | "join");
    let part_moved_out = |b: &ModelBoundary| {
        if !b.effects.is_empty() || b.attachment != Some(Attachment::Place) || !b.changed { return false; }
        let Some(ivs) = legs.get(&b.leg) else { return false };
        let (Some(before), Some(after)) = (ivs.iter().filter(|iv| iv.from < b.row).max_by_key(|iv| iv.from), ivs.iter().filter(|iv| iv.from == b.row).last())
            else { return false };
        before.state.init == "own" && !before.state.partial && after.state.partial && live_value(&after.state)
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
    // state only where the exit moves it: its scope end on the way out
    // ends no resource, and is said as a clause of the exit's own marks.)
    // (An exit whose departure no path runs, D15: its code never runs.)
    let never: BTreeSet<exits::ExitId> = routes.exit_points.iter()
        .filter(|e| e.departure.iter().all(|(_, to)| !routes.runs.contains(&to.block))).map(|e| e.id).collect();
    let mut exit_departures = cells::exit_departures(cells, &never);
    // geo7a3: the arms a path ends the place entering, while a sibling's
    // goes on holding it (`cells::entry_departures`).
    let edge_departures = cells::entry_departures(cells);
    if ends_nothing {
        let moves = |row: usize| boundaries.iter().any(|b| b.row == row && b.effects.contains(&EffectKind::Move));
        for rows in exit_departures.values_mut() { rows.retain(|&r| moves(r)); }
        exit_departures.retain(|_, rows| !rows.is_empty());
    }
    if std::env::var_os("RV3_EXIT_FORKS").is_some() {
        for ((b, i), rows) in &exit_departures { eprintln!("RV3_EXIT_DEPARTS {b} {i} rows {rows:?} known {}", keys.contains(b)); }
        for ((b, i), rows) in &edge_departures { eprintln!("RV3_EDGE_DEPARTS {b} {i} rows {rows:?} known {}", keys.contains(b)); }
    }
    for key in keys {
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
            before.is_some_and(|iv| iv.state.init == "own") && after.is_some_and(|iv| iv.state.init == "moved")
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
                    arms.len() > 1 && boundaries.iter().filter(|b| (!b.effects.is_empty() || part_moved_out(b)) && !structural(b))
                        .all(|b| leg_arm_list(&b.leg).iter().find(|(br, _)| *br == key).is_none_or(|(_, i)| *i == on && b.row >= left_by
                            // (a leaving arm's exit path, stated on its exit dot:
                            // a written exit's. geoX, M4: an effect before a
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
        // past a constant condition's edge or a pattern that can't fail)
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
        let (forks, why) = if loop_heads.contains(&key) { (false, "a for loop's head") }
            else if one_arm_runs { (false, "only one arm runs") }
            else if one_path { (false, "one path goes on") }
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
            Some(at) if !forks && !matches!(why, "a for loop's head" | "only one arm runs")
                && fork_cells.get(&key).is_some_and(Permission::has_value)
                // (Nor one whose join row is above the exit's: a `while let`'s
                // match, joined at its head.)
                && join.is_none_or(|j| j >= at) => (true, cells::EXIT_FORK, Some(at)),
            _ => (forks, why, fork),
        };
        // geo7a3: a branch one of whose arms' paths ends the place on its way
        // into the arm (the edge from the branch's fork row into the arm's
        // first row), while a sibling arm's path goes on holding it, divides
        // the place there even where nothing else does: a let-chain binding
        // dropped where a later part of the condition fails, held by the
        // body. No state division either (`cells::EDGE_FORK`): the ending
        // arm's stub runs from the fork to its end's mark.
        let edge_arm = edge_departures.iter().find(|((b, i), (held, end))| *b == key && fork == Some(*held)
            // (geo7b: an arm with no rows of its own, an implicit `else`,
            // is entered at the branch's join: its end is drawn there.)
            && routes.arm_rows.get(&(key.clone(), *i)).map_or(join == Some(*end), |(first, _)| first == end)
            && join.is_none_or(|j| j >= *end)).map(|((_, i), _)| *i);
        let (forks, why) = match edge_arm {
            Some(_) if !forks && !matches!(why, "a for loop's head" | "only one arm runs") => (true, cells::EDGE_FORK),
            _ => (forks, why),
        };
        let parent = legs.keys().find_map(|l| {
            let arms = leg_arm_list(l);
            let at = arms.iter().position(|(b, _)| *b == key)?;
            Some(Leg(arms[..at].to_vec()))
        }).unwrap_or_default();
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
            breaks_to: routes.break_ends.get(&Leg(vec![(key, i)])).copied(),
            rows: routes.arm_rows.get(&(key.clone(), i)).copied(),
            entry: arm_cells.get(&(key.clone(), i)).and_then(|(entry, _)| entry.clone()),
            exit: arm_cells.get(&(key.clone(), i)).and_then(|(_, exit)| exit.clone()),
            rejoins: false,
            latch_row: None,
            // (Only an arm that leaves the branch: one whose path goes on to
            // the join is drawn on the lane the branch leaves.)
            exit_stub: why == cells::EXIT_FORK && fork.is_some_and(|f| exit_departures.get(&(key.clone(), i)).is_some_and(|rows| rows.first() == Some(&f)))
                // (geo7a3: an edge fork's ending arm, which goes on to the
                // join: its lane is the stub.)
                || why == cells::EDGE_FORK && edge_arm == Some(i),
        }).collect();
        if why == cells::EXIT_FORK { for arm in &mut place_arms { arm.exit_stub &= arm.leaves_branch(); } }
        out.insert(key.clone(), PlaceBranch { forks, why, base_why, parent, fork, join, split, deferred, arms: place_arms, join_cell: join_cells.get(&key).cloned(),
            compiler_join: routes.compiler_joins.get(&key).copied(), binds_at_split, lead, lane: None, fork_cell: fork_cells.get(&key).cloned(),
            live_arm, loop_test: routes.loop_tests.contains(&key) });
    }
    out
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
    /// cn2 F6: the cell each row's state is drawn from, by the row it
    /// starts on (`span_cells`, a post-pass over the plan): what the
    /// stroke's text and the contract's lookup both read.
    #[serde(skip)]
    pub cells: Vec<(usize, SpanCell)>,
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
    let end = branch.arms.iter().find(|a| a.index == index).and_then(PlaceArm::exit_row).or(branch.join);
    branch.fork.is_none_or(|f| f <= row) && end.is_none_or(|e| if point { row <= e } else { row < e })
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
pub(crate) fn lane_plan(
    per_leg: &BTreeMap<Leg, Vec<Observation>>, join_sites: &BTreeMap<BranchId, BTreeSet<SiteId>>, exit_sites: &BTreeSet<SiteId>,
    after_loop_sites: &BTreeSet<SiteId>,
    dead_sites: &BTreeSet<SiteId>, dead_rows: &BTreeSet<usize>, run_rows: &BTreeSet<usize>, branches: &mut BTreeMap<BranchId, PlaceBranch>,
    boundaries: &[ModelBoundary], carried: &BTreeMap<Leg, Vec<Carried>>, loop_body: &BTreeMap<BranchId, (usize, usize)>, loops: &[LoopSpan],
    stops: &BTreeSet<usize>, merge_sites: &BTreeSet<SiteId>, site_loans: &BTreeMap<SiteId, BTreeSet<(usize, bool)>>,
) -> BTreeMap<Leg, PlaceLane> {
    // Each dividing branch's lane: its parent leg's lane at the fork (the
    // arms of the branches it forks before the join of), outer branches
    // first.
    let mut order: Vec<BranchId> = branches.iter().filter(|(_, b)| b.forks).map(|(key, _)| key.clone()).collect();
    order.sort_by_key(|key| (leg_arm_list(&branches[key].parent).len(), key.clone()));
    let mut lanes_of: Vec<(BranchId, Leg)> = Vec::new();
    for key in order {
        let b = &branches[&key];
        let at = b.fork.unwrap_or(0);
        let mut lane = Leg::default();
        for (c, i) in leg_arm_list(&b.parent) {
            if branches.get(&c).is_some_and(|pc| pc.forks && pc.lane.as_ref() == Some(&lane)
                && pc.fork.is_none_or(|f| f <= at) && pc.join.is_none_or(|j| at < j)
                // (geo7a2: an exit fork's arm that goes on is on the lane
                // the exit fork leaves.)
                && (!cells::stub_fork(pc.why) || pc.arms.iter().any(|a| a.index == i && a.exit_stub))) {
                lane = arm_lane(&lane, &c, i);
            }
        }
        if let Some(b) = branches.get_mut(&key) { b.lane = Some(lane.clone()); }
        lanes_of.push((key, lane));
    }
    let branches: &BTreeMap<BranchId, PlaceBranch> = branches;
    if debug().lane {
        let st = |p: &Option<Permission>| p.as_ref().map_or("-".to_string(), |p| format!("{}{}{}{}{}", p.init, if p.partial { "P" } else { "" }, if p.shared { "S" } else { "" }, if p.mutable { "M" } else { "" },
            match p.reference_live { Some(true) => "+", Some(false) => "~", None => "" }));
        for (leg, points) in per_leg {
            eprintln!("RV3_LEG [{leg}] {}", points.iter().map(|o| format!("{}@{}={}", o.site.0, o.row, st(&o.state))).collect::<Vec<_>>().join(" "));
        }
        for b in boundaries {
            eprintln!("RV3_BOUNDARY [{}] row {} {:?} {:?} {} sites {:?} route {:?}", b.leg, b.row, b.selection, b.effects, b.structure, b.sites.iter().map(|s| s.0).collect::<Vec<_>>(),
                b.route.as_ref().map(|r| (r.kind, r.leaves_fn, r.site.map(|s| s.from_expansion()))));
        }
        eprintln!("RV3_DEAD sites {:?} rows {:?}", dead_sites.iter().map(|s| s.0).collect::<Vec<_>>(), dead_rows);
        for (k, b) in branches {
            eprintln!("RV3_BRANCH {k} forks {} ({}) fork {:?} join {:?} cjoin {:?} lane {:?} arms {:?}", b.forks, b.why, b.fork, b.join, b.compiler_join, b.lane,
                b.arms.iter().map(|a| (a.index, a.rows, a.exit_row(), a.leaves_branch(), a.breaks_to)).collect::<Vec<_>>());
        }
    }
    // geoR (M2, D30.2): a reference's line ends at its last use on the path
    // where it is used. Where a leg's reference goes from live to dead on a
    // row with no drawn mark of the leg's (a parameter never used, dead
    // from its first point; an end the renderer says nothing of, D12, is
    // trimmed there, `single.rs`), the path never uses it from
    // its last drawn site on: it is dead there on this path, so no stroke
    // runs past the last use. (rustc's liveness is a may-property: live at
    // the fork because the other arm uses it.)
    // (Not across a branch nested in the leg, whose arms carry the live
    // reference in between: the change is on those arms, drawn there.)
    let nested_between = |leg: &Leg, a: usize, b: usize| { let mine = leg_arm_list(leg);
        per_leg.iter().any(|(l, ps)| { let theirs = leg_arm_list(l);
            theirs.len() > mine.len() && mine.iter().all(|x| theirs.contains(x))
                && ps.iter().any(|o| o.row >= a && o.row <= b && o.state.as_ref().is_some_and(|s| s.reference_live == Some(true))) }) };
    let mut per_leg_owned = per_leg.clone();
    for (leg, points) in per_leg_owned.iter_mut() {
        let drawn_at = |row: usize| boundaries.iter().any(|b| b.leg == *leg && b.row == row && painted(b, branches));
        for i in 1..points.len() {
            let (Some(was), Some(now)) = (points[i - 1].state.clone(), points[i].state.clone()) else { continue };
            let unlived = |p: &Permission| Permission { reference_live: None, ..p.clone() };
            if was.reference_live != Some(true) || now.reference_live != Some(false) || unlived(&was) != unlived(&now) { continue; }
            let row = points[i].row;
            if drawn_at(row) || nested_between(leg, points[i - 1].row, row) { continue; }
            let mut j = i;
            while j > 0 && points[j - 1].state.as_ref() == Some(&was) && !(points[j - 1].row < row && drawn_at(points[j - 1].row))
                && !(j < i && nested_between(leg, points[j - 1].row, points[j].row)) {
                if let Some(s) = points[j - 1].state.as_mut() { s.reference_live = Some(false); }
                j -= 1;
            }
        }
    }
    // (t5b, K03: a value that vanishes between two points holding the same
    // state, on one row, with no drawn mark of the leg's at the points in
    // between or where it comes back: MIR moving a staged arm value from one temporary
    // to another, `_7 = copy _8; StorageDead(_8); _5 = &(*_7)`. Nothing
    // happens to the place there; the run goes on in that state.)
    for (leg, points) in per_leg_owned.iter_mut() {
        let painted_at = |site: SiteId| boundaries.iter().any(|b| b.leg == *leg && b.sites.contains(&site) && painted(b, branches));
        let mut i = 1;
        while i < points.len() {
            let Some(held) = points[i - 1].state.clone().filter(Permission::has_value) else { i += 1; continue };
            let mut j = i;
            // (Unassigned, a slot not yet holding the value: a move out is
            // the leg's own effect, never filled.)
            while j < points.len() && points[j].state.as_ref().is_some_and(|s| s.init == "unassigned") { j += 1; }
            // (On one row: a value missing over rows is missing there.)
            if j > i && j < points.len() && points[j].state.as_ref() == Some(&held) && points[i..=j].iter().all(|o| o.row == points[j].row)
                && !points[i..=j].iter().any(|o| painted_at(o.site)) {
                for o in &mut points[i..j] { o.state = Some(held.clone()); }
            }
            i = j.max(i + 1);
        }
    }
    let per_leg = &per_leg_owned;
    let mut out: BTreeMap<Leg, PlaceLane> = BTreeMap::new();
    out.insert(Leg::default(), PlaceLane { parent: None, arm: None, spans: Vec::new() });
    for (key, parent) in &lanes_of {
        // (geo7a2: an exit fork, `EXIT_FORK`, has a lane only for an arm
        // that leaves: the others go on on the lane it leaves.)
        let exit_fork = cells::stub_fork(branches[key].why);
        for arm in branches[key].arms.iter().filter(|a| !exit_fork || a.exit_stub) {
            let label = parent.child(*key, arm.index);
            out.insert(label, PlaceLane { parent: Some(parent.clone()), arm: Some(ArmId { branch: key.clone(), index: arm.index }), spans: Vec::new() });
        }
    }
    // Inside a dividing branch, on the lane it leaves: the arms' rows.
    // (A branch with no join at all, not even MIR's, one of whose arms
    // goes on with no edge into one: a `?` whose Continue arm is drawn on
    // its own lane. That arm's lane holds the rows from the fork on,
    // `arm_drawn_at`, so the lane the branch leaves doesn't run beside it
    // in the state from before the fork.)
    let owned_by_arms = |lane: &Leg, row: usize| lanes_of.iter().any(|(key, l)| l == lane && {
        let b = &branches[key];
        !cells::stub_fork(b.why) && match (b.fork, b.join) {
            (Some(f), Some(j)) => f <= row && row < j,
            (Some(f), None) => f <= row && b.compiler_join.is_none()
                && b.arms.iter().any(|a| !a.leaves_branch() && a.observed && a.exit.is_none()),
            _ => false,
        }
    });
    // On an arm's lane, the rows a sibling arm's code is written on and
    // its own isn't: the arm doesn't run them, whatever its observations
    // span (its inactive stretch is drawn there).
    // (A one-row arm, `Some(t) => f(t),`, owns the stretches into and out
    // of its row.)
    let sibling_row = |lane: &Leg, row: usize| leg_arm_list(lane).iter().any(|(key, index)| {
        let Some(branch) = branches.get(key) else { return false };
        let own = |arm: &PlaceArm| arm.rows.is_some_and(|(lo, hi)| if lo == hi { lo <= row + 1 && row <= lo } else { lo <= row && row < hi });
        branch.arms.iter().any(|a| a.index != *index && own(a)) && !branch.arms.iter().any(|a| a.index == *index && own(a))
    });
    let depth = |leg: &Leg| leg_arm_list(leg).len();
    // (A leg through every arm of `leg` and more: a path nested in it,
    // whatever order the label names the arms in.)
    let extends = |l: &Leg, leg: &Leg| { let (mine, theirs) = (leg_arm_list(leg), leg_arm_list(l));
        theirs.len() > mine.len() && mine.iter().all(|a| theirs.contains(a)) };
    // Task B2 (F1): the runs. Each is one edge of the place's value flow on
    // one route (a leg), from a site to the next site that route reaches:
    // - `Step`: two consecutive observations of the leg;
    // - `Entry`: the observation of the leg a branch leaves just before an
    //   arm's first, to that first one (the switch edge into the arm);
    // - `Exit`: an arm's last observation to the next one of the leg it
    //   rejoins (its edge into the join), for an arm whose path gets there;
    // - `Latch`: a route's last observation in a loop's body to the loop's
    //   closing brace, where the pass goes round (D13: one pass is drawn).
    // A run holds a state over its rows only where its edge carries one:
    // the state its first site leaves is the one its second arrives with
    // (or the change is the first site's own loan end, a reference's
    // liveness, or a CFG merge, below). A `Step` across a branch nested in
    // the leg (its arms observed in between) is `Over`: the arms' runs own
    // those rows, and it holds only rows none of theirs does.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    enum RunKind { Step, Jump, Entry, Exit, Latch, Over, Break }
    struct Run<'a> { leg: &'a Leg, kind: RunKind, from: usize, to: usize, state: Permission, sites: RowSites }
    let mut runs: Vec<Run> = Vec::new();
    // geoM (M1): a `break`'s path to a break target that is a join of its
    // own (`merge_sites`), on the lane it leaves from: drawn beside the
    // code it skips, from the `break` to the join (a jump span).
    let mut break_jumps: Vec<(Leg, usize, usize, Permission, Leg, RowSites)> = Vec::new();
    // (A leg's ancestors, nearest first: the legs its path leaves, one arm
    // at a time.)
    let ancestors = |leg: &Leg| -> Vec<Leg> {
        let arms = leg_arm_list(leg);
        (0..arms.len()).rev().map(|n| Leg(arms[..n].to_vec())).collect()
    };
    let arm_of = |leg: &Leg| leg_arm_list(leg).last().and_then(|(key, index)| branches.get(key)?.arms.iter().find(|a| a.index == *index).cloned());
    for (leg, points) in per_leg {
        // (A path through an arm doesn't run above its branch's fork.)
        let forked_at = leg_arm_list(leg).iter().filter_map(|(c, _)| branches.get(c)?.split).max().unwrap_or(0);
        for (index, pair) in points.windows(2).enumerate() {
            let (o, p) = (&pair[0], &pair[1]);
            let (a, b) = (o.row, p.row);
            let (Some(state), Some(arrives)) = (o.state.as_ref(), p.state.as_ref()) else { continue };
            if a >= b { continue; }
            // (D15: an edge between the path that runs and a row that never
            // runs is no edge either path takes: the runtime path's is its
            // jump below, the checked path's runs between its own rows.)
            let (dead_from, dead_to) = (dead_sites.contains(&o.site), dead_sites.contains(&p.site));
            if dead_from != dead_to { continue; }
            // (A reference dead at one point and live at the next is dead
            // only on a path that ends: see the live-again rule below.)
            let live_again = state.reference_live == Some(false) && arrives.reference_live == Some(true)
                && Permission { reference_live: None, ..state.clone() } == Permission { reference_live: None, ..arrives.clone() };
            // (A loan that ends on the row, a `ref` binding never used, has
            // its end on the leg's boundary there (the place's own, or a
            // field's whose loan restricts it) while the leg's next point
            // is the first to show it: the change is that end's, and the
            // leg goes on from the row in the state it arrives with. Only
            // a loan's end: the place holds the same value, unlent.)
            let unlent = |p: &Permission| Permission { shared: false, mutable: false, ..p.clone() };
            // (rowplan: or the end of a loan on the edge into this arm, on
            // its branch's fork row, which the leg the branch leaves carries
            // (`BorrowEnd@bb20[0]~bb21[0]`, the switch edge into a `match`
            // arm whose holder isn't used there): the fork's mark states it.)
            let arm_fork = leg_arm_list(leg).last().and_then(|(k, _)| branches.get(k)?.split);
            let parent = ancestors(leg).into_iter().next();
            let ended_here = arrives != state && unlent(state) == unlent(arrives) && !arrives.shared && !arrives.mutable
                && boundaries.iter().any(|x| x.row == a && (x.leg == *leg && (x.selection.is_dot()
                    || x.effects.iter().any(|e| matches!(e, EffectKind::BorrowEnd | EffectKind::HoldEnd)))
                    || parent.as_ref() == Some(&x.leg) && arm_fork == Some(a)
                        && x.effects.iter().any(|e| matches!(e, EffectKind::BorrowEnd | EffectKind::HoldEnd))));
            // (rowplan: a branch nested in the leg that forks on the
            // arriving point's own row, after the merge: its arms' points
            // there come after the merge, which is this edge's.)
            let forks_at = |l: &Leg, row: usize| leg_arm_list(l).get(leg_arm_list(leg).len())
                .and_then(|(k, _)| branches.get(k)?.split) == Some(row);
            // (A state that arrives possibly without its value from one that
            // surely had it, or surely hadn't, with nothing of the leg's own
            // between: only a CFG merge makes a place "maybe" initialized (a
            // path that moved or never assigned it meets one that has it, a
            // checked-only one included), and the merge is the next thing
            // this leg reaches.
            // Usability follows the borrow checker (Q5): from the leg's last
            // point on, the run shows the merged state, and its first site
            // is the merge (`merge` rule; the merge's mark states it).)
            // (Not where a path through a further arm runs in between: the
            // change is that nested branch's, drawn on its arms. Nor past a
            // fork or join before the merge's own row: the place's state
            // there is that branch's, not this edge's. Nor across a loop:
            // its rows run in an order that is not the rows' (a `break`'s
            // target sits on the loop's first row), so the next row's
            // point is not the next point the leg reaches.)
            let merges = arrives != state && arrives.init == "maybe" && state.init != "maybe"
                && !per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row <= b && !(o.row == b && forks_at(l, b))))
                && !boundaries.iter().any(|x| matches!(x.structure, "fork" | "join") && x.row >= a && x.row < b)
                && !loops.iter().any(|lp| lp.head <= b && lp.end >= a)
                // (geoM: a break target that is a join site of its own: the
                // merged state starts at its mark, not before it.)
                && !merge_sites.contains(&p.site);
            // (geoM: the edge into a break target that is a join of its own
            // carries the arriving route's state up to the join's mark.)
            let into_merge = merge_sites.contains(&p.site);
            // (geoX: a `break`'s edge to its target's row, the leg's next
            // point, where the paths that leave meet: it carries the state
            // the `break` leaves with up to the merge's mark, the loop's
            // exit row of one whose every path leaves before its latch.)
            // (Not an arm that rejoins a `while` test's join: its edge into
            // that join is its `Exit`.)
            let into_target = arm_of(leg).is_some_and(|arm| arm.exits.contains(&a) && arm.breaks_to == Some(b) && !arm.rejoins);
            // (geoX: a join on the leg's own row the state changes after, to
            // one that may have no value, the borrow checker's merge with a
            // path that never runs: its mark states it, and the run from it
            // holds the merged state.)
            let joined_here = arrives.init == "maybe" && state.init != "maybe"
                && boundaries.iter().any(|x| x.leg == *leg && x.row == a && x.structure == "join")
                && !per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row <= b));
            // (t5b, K41: a loan that arrives on the leg's next point with
            // nothing of the leg's own between, one that only borrowck's
            // imaginary edges make: an or-pattern's alternative that never
            // runs, `(ref x, _) | (_, ref x)`, borrows t.1 as the borrow
            // checker sees it (E0502 on `t.1.push_str` while x is live).
            // Usability follows the borrow checker (Q5): the run holds the
            // state it arrives with from the leg's last point, where the
            // paths meet.)
            // (Also a loan the place's own code made on another path, at or
            // before the leg's last point: an or-pattern's alternative that
            // runs, `(Some(ref x), _) | (_, Some(ref x))`, whose path meets
            // this one where the pattern matches.)
            let none = BTreeSet::new();
            let (had, has) = (site_loans.get(&o.site).unwrap_or(&none), site_loans.get(&p.site).unwrap_or(&none));
            // (A path that has met this one by then: not one of the leg's
            // own ancestors, the same path before it, nor one still observed
            // past the leg's last point, which meets it later, at a join.)
            let mine = leg_arm_list(leg);
            let met = |l: &Leg, ps: &[Observation]| l != leg && !leg_arm_list(l).iter().all(|x| mine.contains(x))
                && !ps.iter().any(|o2| o2.row > a && o2.row <= b);
            // (Or the leg's own earlier point on the same row: alternatives
            // a leg observes one after the other, the first one's binding
            // before the second's.)
            let keeps = |o2: &Observation, loan: usize| site_loans.get(&o2.site).is_some_and(|ls| ls.iter().any(|(l2, _)| *l2 == loan));
            // (Not a loan the leg's own code ended in between, by a
            // boundary of the leg's after the point that kept it: then the
            // next point is another path's, a test the leg goes on to.)
            let ended_between = |from: usize| boundaries.iter().any(|x| x.leg == *leg
                && x.effects.iter().any(|e| matches!(e, EffectKind::BorrowEnd | EffectKind::HoldEnd))
                && x.sites.iter().any(|site| points[from..=index].iter().any(|o2| o2.site == *site)));
            let made_before = |loan: usize| per_leg.iter().filter(|(l, ps)| met(l, ps)).flat_map(|(_, ps)| ps)
                .filter(|o2| keeps(o2, loan)).map(|o2| o2.row).min().is_some_and(|r| r <= a)
                || points[..index].iter().rposition(|o2| o2.row == a && keeps(o2, loan)).is_some_and(|j| !ended_between(j));
            // (A borrow the leg's own code makes after its last point: the
            // run is in the state before it. One before it, an earlier
            // alternative's on the row, is the loan that arrives.)
            let before_o: BTreeSet<SiteId> = points[..=index].iter().map(|o2| o2.site).collect();
            let new_loans: Vec<&(usize, bool)> = has.iter().filter(|x| !had.contains(x)).collect();
            // (Nor past a fork or join before the arrival's row, nor across
            // a loop, as for a merge above.)
            let checked_loan = arrives != state && !new_loans.is_empty() && new_loans.iter().all(|&&(loan, runs)| !runs || made_before(loan))
                && unlent(state) == unlent(arrives)
                // (A fork on the leg's own row whose arms all end on it, a
                // `let … else`'s pattern, is over by then: the arms' paths
                // are the alternatives that met.)
                && !boundaries.iter().any(|x| matches!(x.structure, "fork" | "join") && x.row > a && x.row < b)
                && !loops.iter().any(|lp| lp.head <= b && lp.end >= a)
                && !merge_sites.contains(&p.site)
                && !boundaries.iter().any(|x| x.leg == *leg && x.row >= a && x.row <= b && x.effects.contains(&EffectKind::Borrow)
                    && !x.sites.iter().any(|site| before_o.contains(site)))
                && !per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row <= b));
            if arrives != state && !live_again && !ended_here && !merges && !into_merge && !into_target && !joined_here && !checked_loan { continue; }
            let state = if ended_here || merges || joined_here || checked_loan { arrives } else { state };
            // (Across a branch the leg's path enters from here: one whose
            // fork is at or after this site's row and whose arms the leg's
            // own paths nest in. Not an edge that starts inside one, a
            // `break`'s path going on past the loop.)
            let over = branches.values().any(|br| (br.parent == *leg || extends(&br.parent, leg))
                && br.split.is_some_and(|f| a <= f && f < b) && br.join.is_none_or(|j| j > a))
                && per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > a && o.row < b));
            let rule = if dead_from { "checked" } else if ended_here { "loan_end" } else if merges { "merge" } else if over { "over" } else { "observed" };
            // geoM (M1): a route that leaves a loop from inside its body (a
            // `break`'s path, past the loop to its next observation), on a
            // lane whose rows in the loop another route's pass is drawn on:
            // drawn beside the code it skips, from where it leaves to the
            // loop's exit row (a jump), where the exits meet (the join's
            // mark), and on from there.
            let exit_of = loops.iter().filter(|lp| lp.ends && lp.goes_round && lp.head <= a && a < lp.end && b > lp.end)
                .min_by_key(|lp| lp.end - lp.head).copied();
            let lane_here = lane_of(branches, leg, a, true);
            let shared_rows = exit_of.is_some_and(|lp| per_leg.iter().any(|(l, ps)| l != leg && ps.iter()
                .any(|o2| o2.row > a && o2.row < lp.end && lane_of(branches, l, o2.row, true) == lane_here)));
            // (Only where the exit's state differs from the pass's drawn
            // beside it, D16: otherwise the exit is the lane's own stroke.)
            let unlived = |p: &Permission| Permission { reference_live: None, ..p.clone() };
            // (The pass's state where it reaches the brace: the latest
            // observation of another route on the lane in the loop.)
            let differs = exit_of.is_some_and(|lp| per_leg.iter().filter(|(l, _)| *l != leg)
                .flat_map(|(l, ps)| { let lane_here = &lane_here; ps.iter().filter(move |o2| o2.row > a && o2.row <= lp.end && lane_of(branches, l, o2.row, true) == *lane_here) })
                .max_by_key(|o2| o2.row).is_some_and(|o2| o2.state.as_ref().is_none_or(|s2| unlived(s2) != unlived(state))));
            // (Where the route leaves: a written exit's row, or the loop's head.)
            // (Not a `for` loop's head: one pass of its body is drawn, with
            // no lanes at its head, D13.)
            let for_head = |lp: &LoopSpan| loop_body.keys().any(|k| branches.get(k).and_then(|b| b.fork) == Some(lp.head));
            let leaves_here = exit_of.is_some_and(|lp| a == lp.head && !for_head(&lp) || a != lp.head && branches.values().any(|b| b.arms.iter().any(|arm| arm.exits.contains(&a))));
            if let Some(lp) = exit_of.filter(|_| shared_rows && differs && leaves_here && !dead_from && live_value(state) && live_value(arrives)) {
                break_jumps.push((lane_here, a, lp.end, state.clone(), leg.clone(), RowSites { from: Some(o.site), to: Some(p.site), rule: "loop_exit" }));
                runs.push(Run { leg, kind: RunKind::Step, from: lp.end, to: b, state: state.clone(),
                    sites: RowSites { from: Some(o.site), to: Some(p.site), rule: "loop_exit" } });
                continue;
            }
            runs.push(Run { leg, kind: if over { RunKind::Over } else { RunKind::Step }, from: a.max(forked_at), to: b, state: state.clone(),
                sites: RowSites { from: Some(if merges || checked_loan { p.site } else { o.site }), to: Some(p.site), rule } });
        }
        // D15: a path that jumps over rows that never run (the dead code's
        // observations are the checked path's, `never_runs`): from its last
        // observation before them to its first after, in the state it
        // leaves them with; where it arrives in another, the merge is that
        // site's (its mark states it).
        let live_points: Vec<&Observation> = points.iter().filter(|o| !dead_sites.contains(&o.site)).collect();
        for pair in live_points.windows(2) {
            let (o, p) = (pair[0], pair[1]);
            if o.row >= p.row || !points.iter().any(|d| dead_sites.contains(&d.site) && d.row > o.row && d.row < p.row) { continue; }
            // (geoX: a value stored on the row it leaves from, a `break 'blk
            // c()`'s, which lands when the call returns: the jump carries the
            // value its target receives, the staged value.)
            let staged = || p.state.as_ref().filter(|s| s.has_value() && boundaries.iter()
                .any(|b| b.leg == *leg && b.row == o.row && b.effects.contains(&EffectKind::Init)));
            let Some(state) = o.state.as_ref().filter(|s| s.has_value()).or_else(staged) else { continue };
            runs.push(Run { leg, kind: RunKind::Jump, from: o.row.max(forked_at), to: p.row, state: state.clone(),
                sites: RowSites { from: Some(o.site), to: Some(p.site), rule: "jump" } });
        }
        // (rowplan: a path whose first points are the checked-only code it
        // jumps (an irrefutable `if let`'s dead `else`, reached past the
        // `if c { return; }` arm the path took inside the `if let` body):
        // its jump starts from the nearest leg it leaves, at that leg's last
        // point before the dead rows, and carries the state the path leaves
        // them with.)
        if let (Some(dead), Some(back)) = (points.first().filter(|o| dead_sites.contains(&o.site)),
            points.iter().find(|o| !dead_sites.contains(&o.site))) {
            let from = ancestors(leg).iter().find_map(|anc| per_leg.get(anc)?.iter()
                .rfind(|o| o.row < dead.row && !dead_sites.contains(&o.site)));
            if let Some(o) = from.filter(|o| o.row < back.row && points.iter().take_while(|p| dead_sites.contains(&p.site)).all(|p| p.row > o.row && p.row < back.row)) {
                if let Some(state) = o.state.as_ref().filter(|s| s.has_value()) {
                    runs.push(Run { leg, kind: RunKind::Jump, from: o.row, to: back.row, state: state.clone(),
                        sites: RowSites { from: Some(o.site), to: Some(back.site), rule: "jump" } });
                }
            }
        }
        if leg.is_empty() { continue; }
        let (Some(first), Some(last)) = (points.first(), points.last()) else { continue };
        let ancestors = ancestors(leg);
        // The switch edge into the arm: from the observation of the nearest
        // leg it leaves at the arm's fork (its last there, else before it),
        // to the arm's first. (Not for a guarded arm's attempt reached
        // through a sibling of the same branch, `k.0/k.1`: its edge leaves
        // that sibling's test, not the sibling's rows.)
        let Some((key, _)) = leg_arm_list(leg).last().cloned() else { continue };
        let through_sibling = leg_arm_list(leg).iter().filter(|(b, _)| *b == key).count() > 1;
        let fork = branches.get(&key).and_then(|b| b.split).filter(|f| *f <= first.row).unwrap_or(first.row.saturating_sub(1));
        if let Some(prev) = ancestors.iter().filter(|_| !through_sibling).find_map(|anc| per_leg.get(anc)?.iter().rfind(|o| o.row <= fork && o.row < first.row.max(1))) {
            if let (Some(state), true) = (prev.state.as_ref(), prev.state == first.state) {
                runs.push(Run { leg, kind: RunKind::Entry, from: prev.row.max(forked_at), to: first.row, state: state.clone(),
                    sites: RowSites { from: Some(prev.site), to: Some(first.site), rule: "entry" } });
            } else if let (Some(state), Some(arrives)) = (prev.state.as_ref(), first.state.as_ref()) {
                // (rowplan: an arm entered by paths in different states,
                // with nothing of the arm's own before its first point: an
                // or-pattern's alternatives, `(x, _) | (_, x)`, the one that
                // can't run moving `u.1` as the borrow checker sees it. The
                // CFG merge is the switch edge's, as for a `Step`'s `merge`
                // (Q5): the run shows the merged state from the leg it
                // leaves, and its mark states it.)
                // (Only an arm drawn on the lane it leaves, of a branch that
                // doesn't divide the place: a dividing branch's arm entered
                // from more than one place has its own entry mark, `entry`.)
                if arrives.init == "maybe" && state.init != "maybe" && prev.row < first.row
                    && branches.get(&key).is_some_and(|b| !b.divides())
                    && !boundaries.iter().any(|x| x.leg == *leg && x.row < first.row) {
                    runs.push(Run { leg, kind: RunKind::Entry, from: prev.row.max(forked_at), to: first.row, state: arrives.clone(),
                        sites: RowSites { from: Some(first.site), to: Some(first.site), rule: "merge" } });
                }
            }
        }
        // The arm's edge into its join: from its last observation to the
        // next of the nearest leg it rejoins, in the state the arm leaves
        // (its exit cell, `PlaceArm::exit`), for an arm whose path gets
        // there (not one that leaves its branch).
        // A `break`'s edge: from the arm's last observation to the first of
        // the nearest leg it leaves past the loop or block it breaks out
        // of, the target where its path goes on.
        if let Some(end) = arm_of(leg).filter(PlaceArm::leaves_branch).and_then(|arm| arm.breaks_to) {
            let mut join_row = end;
            // (On the target's row, its join site if it has one: the merged
            // state lands after the row's other points, `loop_exits`.)
            if let Some((anc, next)) = ancestors.iter().find_map(|anc| at_target(per_leg.get(anc)?, end, last.row, merge_sites).map(|o| (anc, o))) {
                let lane = lane_of(branches, leg, last.row, true);
                // (Only from the `break` itself: the arm's last observation
                // is on its exit's row.)
                let at_break = arm_of(leg).is_some_and(|a| a.exits.contains(&last.row));
                if let Some(state) = last.state.as_ref().filter(|s| at_break && live_value(s) && merge_sites.contains(&next.site)
                    && lane == lane_of(branches, anc, next.row, true)) {
                    break_jumps.push((lane, last.row, next.row, state.clone(), leg.clone(),
                        RowSites { from: Some(last.site), to: Some(next.site), rule: "break" }));
                } else if let Some((lp, state)) = loops.iter().find(|lp| lp.end == end && lp.ends && lp.head <= last.row && last.row < lp.end)
                    .zip(last.state.as_ref()).filter(|(lp, s)| at_break && live_value(s) && next.state.as_ref() != Some(*s)
                        // (A place that exists past the loop: not one of its body's.)
                        && next.state.as_ref().is_some_and(|n| n.init != "unassigned" && live_value(n))
                        && lane == lane_of(branches, anc, lp.end, true)) {
                    // (A `break` out of a loop whose exits meet in different
                    // states: beside the code it skips, to the loop's exit row.)
                    break_jumps.push((lane, last.row, lp.end, state.clone(), leg.clone(),
                        RowSites { from: Some(last.site), to: Some(next.site), rule: "loop_exit" }));
                } else if let Some((state, join_site)) = last.state.as_ref().filter(|s| at_break && live_value(s)).and_then(|s| {
                    // geoR (D35 a): a cross-lane break port. A `break` from an
                    // arm nested in a loop test's arm (a `while` body's `if`)
                    // whose lane isn't the one the test's join is on: its
                    // jump goes beside the code it skips, from the `break` on
                    // its own lane, and slants into that join's port.
                    let arms = leg_arm_list(leg);
                    // (The test is the loop's head, its join the loop's
                    // closing brace, and the `break` leaves that loop. geo7e:
                    // that loop is its target: a `break 'outer` leaves the
                    // inner loop too, but its path meets nothing at the inner
                    // loop's brace.)
                    arms[..arms.len().saturating_sub(1)].iter().rev().find_map(|(k, _)| {
                        let b = branches.get(k).filter(|b| b.divides())?;
                        let j = b.join.filter(|&j| j == end && loops.iter().any(|lp| Some(lp.head) == b.fork && lp.end == j))?;
                        let ps = per_leg.get(&b.parent)?;
                        let jo = ps.iter().find(|o| o.row == j && join_sites.get(k).is_some_and(|js| js.contains(&o.site))).or_else(|| ps.iter().find(|o| o.row == j))?;
                        (lane != lane_of(branches, &b.parent, j, true)).then(|| (s.clone(), j, jo.site))
                    })
                }).map(|(s, j, site)| ((s, site), j)).map(|(x, j)| { join_row = j; x }) {
                    break_jumps.push((lane, last.row, join_row, state, leg.clone(),
                        RowSites { from: Some(last.site), to: Some(join_site), rule: "break_port" }));
                } else if let Some(state) = last.state.as_ref().filter(|s| next.state.as_ref() == Some(*s)) {
                    runs.push(Run { leg, kind: RunKind::Break, from: last.row, to: next.row, state: state.clone(),
                        sites: RowSites { from: Some(last.site), to: Some(next.site), rule: "break" } });
                }
            }
        }
        if arm_of(leg).is_some_and(|arm| !arm.leaves_branch()) {
            let joins = join_sites.get(&key);
            // (t5b, K66: a branch with no join at all, not even MIR's, whose
            // arm's path goes on as the leg the branch left, observed there
            // after the arm's last point: a `?` in a `try` block, whose
            // arms both reach the block's end. The arm's edge goes on to
            // that leg's next point, in the state the arm leaves with.)
            // (Only where the arm that leaves comes back: observed past its
            // exit's row, the `?`'s break to the `try` block's end, not a
            // `return`. And only where every arm that goes on arrives in
            // that state: where they differ, the paths merge there, and no
            // single arm's edge carries the place.)
            let comes_back = per_leg.iter().any(|(l, ps)| leg_arm_list(l).last().is_some_and(|(k, _)| *k == key)
                && arm_of(l).is_some_and(|a| a.leaves_branch() && a.exit_row().is_some_and(|e| ps.iter().any(|o| o.row > e))));
            // (Or where it is the only arm that goes on, the others leaving
            // for good: a `let … else` whose pattern has alternatives,
            // `let ((Some(x), _) | (_, Some(x))) = t else { return };`, with
            // no exit sample of its own, so no resumed join. Only a place
            // the arm holds whole: a part moved by one of the alternatives
            // is only maybe moved, which the arm's edge can't say.)
            let only_arm = branches.get(&key).is_some_and(|b| b.arms.iter().filter(|a| !a.leaves_branch()).count() == 1)
                && last.state.as_ref().is_some_and(|s| !s.partial && s.init == "own");
            let unjoined = (comes_back || only_arm) && branches.get(&key).is_some_and(|b| b.join.is_none() && b.compiler_join.is_none());
            let arrivals: Vec<Option<&Permission>> = per_leg.iter()
                .filter(|(l, _)| leg_arm_list(l).last().is_some_and(|(k, _)| *k == key) && arm_of(l).is_some_and(|a| !a.leaves_branch()))
                .filter_map(|(_, ps)| ps.last()).map(|o| o.state.as_ref()).collect();
            if joins.is_none() && unjoined {
                if let Some(next) = ancestors.iter().find_map(|anc| per_leg.get(anc)?.iter().find(|o| o.row > last.row)) {
                    if let Some(state) = last.state.as_ref().filter(|s| next.state.as_ref() == Some(*s) && live_value(s)
                        && arrivals.iter().all(|a| *a == Some(*s))) {
                        runs.push(Run { leg, kind: RunKind::Exit, from: last.row, to: next.row, state: state.clone(),
                            sites: RowSites { from: Some(last.site), to: Some(next.site), rule: "exit" } });
                    }
                }
            }
            if let Some(next) = ancestors.iter().find_map(|anc| per_leg.get(anc)?.iter().find(|o| joins.is_some_and(|j| j.contains(&o.site)))) {
                let exit = arm_of(leg).and_then(|a| a.exit);
                // (geoM: a `break`'s path into its loop's exit join carries
                // the arm's own state there.)
                let rejoins = arm_of(leg).is_some_and(|a| a.rejoins);
                if let Some(state) = last.state.as_ref().filter(|s| next.state.as_ref() == Some(*s) || exit.as_ref() == Some(*s) || rejoins) {
                    if next.row > last.row {
                        runs.push(Run { leg, kind: RunKind::Exit, from: last.row, to: next.row, state: state.clone(),
                            sites: RowSites { from: Some(last.site), to: Some(next.site), rule: "exit" } });
                    }
                }
            }
        }
    }
    // A boundary that gives the place a value with no observation of its
    // own (a parameter's on the signature row, a binding's receipt): its
    // site runs to the next observation its path reaches, on its leg or,
    // where the leg goes on into an arm first, the arm's, in the state the
    // value arrives there with (the receipt's arrival). (The value the row
    // leaves must be the one the next point has: a value whose whole life
    // is the row, a guard's binding, has none.)
    for b in boundaries.iter().filter(|b| b.effects.contains(&EffectKind::Init)) {
        let Some(points) = per_leg.get(&b.leg) else { continue };
        let into_arm = per_leg.iter().filter(|(l, _)| extends(l, &b.leg))
            .filter_map(|(l, ps)| ps.iter().find(|o| o.row > b.row && o.state.is_some()).map(|o| (l, o)))
            .filter(|(_, o)| per_leg.iter().filter(|(l, _)| extends(l, &b.leg)).all(|(_, ps)| ps.iter().all(|p| p.row <= b.row || p.row >= o.row || p.state.is_none())))
            .min_by_key(|(_, o)| o.row);
        let own = points.iter().find(|o| o.row > b.row).map(|o| (&b.leg, o));
        let Some((leg, next)) = (match (own, into_arm) { (Some(own), Some(arm)) if arm.1.row < own.1.row => Some(arm), (own, arm) => own.or(arm) }) else { continue };
        let left = points.iter().rfind(|o| o.row == b.row).map(|o| &o.state);
        if left.is_some_and(|left| *left != next.state) { continue; }
        let Some(state) = next.state.as_ref().filter(|s| live_value(s)) else { continue };
        runs.push(Run { leg, kind: RunKind::Entry, from: b.row, to: next.row, state: state.clone(),
            sites: RowSites { from: b.sites.last().copied(), to: Some(next.site), rule: "receipt" } });
    }
    // A loop is drawn as one pass of its body (D13): a route whose last
    // observation in the body holds a value goes round from there, its
    // back edge drawn to the loop's closing brace. (Not a route that leaves
    // the body before, through its arm's `break`, `continue` or `return`.)
    // (Code after a loop nothing breaks out of never runs: nothing is drawn
    // past its closing brace.)
    let left_by = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(k, i)| branches.get(k)
        .and_then(|b| b.arms.iter().find(|a| a.index == *i)).and_then(PlaceArm::exit_row).is_some_and(|e| e <= row));
    // (Nor an arm's route that goes on into its join: its edge into the
    // join is its `Exit`, and the loop's back edge is the joined path's.
    // Any arm on the route: a leg also names an arm its path went on as
    // past an earlier branch, `break_out_after_move_1156`'s `if c` arms
    // after `if n > 3 { break m; }`, which is not the arm that rejoins.)
    let rejoins = |leg: &Leg| leg_arm_list(leg).iter().any(|(key, index)| branches.get(key)
        .and_then(|b| b.arms.iter().find(|a| a.index == *index)).is_some_and(|a| !a.leaves_branch())
        && join_sites.get(key).is_some_and(|sites| ancestors(leg).iter().any(|anc| per_leg.get(anc).is_some_and(|ps| ps.iter().any(|o| sites.contains(&o.site))))));
    // (Nor a route through the body of a loop nested in this one, a `for`
    // loop's body arm or a `while` test's pass arm: that pass goes round at
    // its own loop's closing brace, never at this one's.)
    // (geo7e: also the pass arm of an inner loop's test, a `while` whose
    // exits meet at its own closing brace, that join an arm's: the branch
    // forks at that loop's head, and the arm doesn't leave by a `break`.)
    let inner_pass = |leg: &Leg, lp: &LoopSpan| leg_arm_list(leg).iter().any(|(k, i)|
        loop_body.get(k).is_some_and(|(end, body)| body == i && *end < lp.end)
            || branches.get(k).is_some_and(|b| b.arms.iter().any(|a| a.index == *i && (a.latch_row.is_some_and(|r| r < lp.end)
                || a.breaks_to.is_none() && loops.iter().any(|inner| inner.ends && inner.goes_round && Some(inner.head) == b.fork
                    && b.join == Some(inner.end) && inner.end < lp.end && lp.head <= inner.head)))));
    for lp in loops.iter().filter(|lp| lp.goes_round) {
        for (leg, points) in per_leg.iter().filter(|(leg, _)| !rejoins(leg) && !inner_pass(leg, lp)) {
            let Some(last) = points.iter().rfind(|o| o.row >= lp.head && o.row < lp.end) else { continue };
            let Some(state) = last.state.as_ref().filter(|s| live_value(s)) else { continue };
            // (A route observed again on the brace's row goes round by its
            // run there. Not a join in the body that may leave the place
            // without its value, whose leg's next points on the brace's row
            // are another path's, the cleanup of a `break`'s path out of the
            // loop (`break_out_after_move_1156`'s m): no run leaves the
            // join, and the pass goes round from it in the merged state.)
            let maybe_join = state.init == "maybe" && join_sites.values().any(|sites| sites.contains(&last.site))
                && !runs.iter().any(|r| r.leg == leg && r.from <= last.row && r.to > last.row);
            if left_by(leg, last.row) || points.iter().any(|o| o.row > last.row && o.row <= lp.end) && !maybe_join { continue; }
            // (Rows on which the place is observed in another state, or with
            // no cell, are not carried over.)
            if per_leg.values().flatten().any(|o| o.row > last.row && o.row < lp.end && o.state.as_ref() != Some(state)) { continue; }
            runs.push(Run { leg, kind: RunKind::Latch, from: last.row, to: lp.end, state: state.clone(),
                sites: RowSites { from: Some(last.site), to: None, rule: "latch" } });
        }
    }
    // D29: a route's last observation that holds a value, with no edge on
    // from it (its leg has nothing after it: an arm past which the place is
    // next seen only at its scope end), runs on to the place's scope end on
    // its path, the first boundary that ends the place on the leg or a leg
    // it goes on as (a `fn_exit`, a scope or storage end, a drop that isn't
    // a reassignment's), when nothing is observed on those legs in between.
    // The line never stops at a row with no mark of its own. (Not a path
    // that stops at a call that never returns, nor one that leaves.)
    let ends_place = |b: &ModelBoundary| b.structure == "fn_exit" && b.route.as_ref().is_some_and(|r| r.leaves_fn)
        || b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead))
        || b.effects.contains(&EffectKind::Drop) && !boundaries.iter().any(|x| x.row == b.row && x.leg == b.leg && x.effects.contains(&EffectKind::Init));
    for (leg, points) in per_leg {
        let Some(last) = points.last() else { continue };
        let Some(state) = last.state.as_ref().filter(|s| live_value(s)) else { continue };
        if stops.contains(&last.row) || left_by(leg, last.row) || dead_sites.contains(&last.site) || dead_rows.contains(&last.row) { continue; }
        // (A leg whose path goes on into an arm, observed there past the
        // row, ends nothing. geoR: an arm whose last point is on the row,
        // the join's, has rejoined the leg there.)
        if per_leg.iter().any(|(l, ps)| extends(l, leg) && ps.iter().any(|o| o.row > last.row)) { continue; }
        if runs.iter().any(|r| r.leg == leg && r.from >= last.row && r.to > last.row) { continue; }
        // (A path that goes on as a leg it rejoins, observed there from
        // this row on, is that leg's from here: its runs draw it.)
        let lineage: Vec<Leg> = std::iter::once(leg.clone()).chain(ancestors(leg)).collect();
        let Some(end) = boundaries.iter().filter(|b| lineage.contains(&b.leg) && b.row >= last.row && ends_place(b)).min_by_key(|b| b.row) else { continue };
        if end.row == last.row || (last.row..end.row).any(|r| dead_rows.contains(&r)) { continue; }
        // (Only a run that would otherwise stop at a row with no mark: one
        // that ends at an effect of the place's ends at that effect's dot.)
        if boundaries.iter().any(|b| lineage.contains(&b.leg) && b.row == last.row && !b.effects.is_empty()) { continue; }
        // (Nor out of a loop the last observation is in: its path goes
        // round from there, the latch's, or leaves by a `break` edge.)
        if loops.iter().any(|lp| lp.head <= last.row && last.row <= lp.end && end.row > lp.end) { continue; }
        if ancestors(leg).iter().any(|l| per_leg.get(l).is_some_and(|ps| ps.iter().any(|o| o.row >= last.row && o.row < end.row))) { continue; }
        runs.push(Run { leg, kind: RunKind::Step, from: last.row, to: end.row, state: state.clone(),
            sites: RowSites { from: Some(last.site), to: end.sites.last().copied(), rule: "to_end" } });
    }
    // Who holds each row of each lane. A run holds the rows from its first
    // site's to its second's on the lane its route is drawn on there (not
    // the rows a dividing branch's arms own on the lane it leaves, nor a
    // sibling arm's rows on an arm's lane). Where several do (the paths D10
    // draws on one lane), the structure decides, in order:
    // - a route that goes on over one that has left (`gone`: through an arm
    //   that left its branch, or leaving a loop on the loop's rows, where
    //   the pass is drawn), unless the one that goes on never had a value
    //   (D10: the stroke continues where another path still holds it);
    // - a path that has the place over one on which it was never assigned;
    // - the route whose code the row is over one that jumps past it (an
    //   undivided arm beside its sibling's code, `foreign`);
    // - a run along its route over one across a branch nested in it
    //   (`Over`), and either over a `break`'s edge past its loop or block
    //   (`Break`: it draws the path only where no other run holds it);
    // - the deepest route (the most specific path), then the run kind in
    //   the order above, then the run from the latest site;
    // - and between runs still tied, the route that held the row before.
    let foreign = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(key, index)| {
        let Some(branch) = branches.get(key).filter(|b| !b.divides()) else { return false };
        let own = |arm: &PlaceArm| arm.rows.is_some_and(|(lo, hi)| if lo == hi { lo <= row + 1 && row <= lo } else { lo <= row && row < hi });
        branch.arms.iter().any(|a| a.index != *index && own(a)) && !branch.arms.iter().any(|a| a.index == *index && own(a))
    });
    // geoX (G2): a route past a `return` it takes holds no row from there
    // on. What its
    // path does below, its cleanup at the closing braces, the exit's marks
    // state on its row (D10); the rows belong to the paths that go on, or
    // to none, where only the borrow checker's path reaches them.
    // (Its own leg's: a path nested in it forked before the exit. Not past
    // the end of a loop or block the exit is written in: another path on
    // the leg, the loop's exit or a `break`'s, comes back there.)
    let comes_back = |e: usize, row: usize| loops.iter().any(|lp| lp.head <= e && e < lp.end && lp.end <= row)
        || branches.values().flat_map(|b| &b.arms).filter_map(|a| a.breaks_to).any(|end| e < end && end <= row);
    // (A path's exit that leaves the function for good: a written `return`.
    // Not a `?` or a call that never returns, which can be on a branch the
    // model doesn't divide, a macro's (`assert!`'s panic): the leg's other
    // paths go on past it.)
    let leaves_fn_at = |x: &ModelBoundary| x.structure == "fn_exit"
        && x.route.as_ref().is_some_and(|r| r.leaves_fn && r.kind == Some(ExitKind::Return));
    let returns_at = |l: &Leg| boundaries.iter().filter(|x| x.leg == *l && leaves_fn_at(x)).map(|x| x.row).min();
    let branch_returns_uncached = |key: &BranchId, b: &PlaceBranch| -> Option<usize> {
        let arms: Vec<&PlaceArm> = b.arms.iter().filter(|a| b.live_arm.is_none_or(|i| a.index == i)).collect();
        let mut last: Option<usize> = None;
        for a in arms {
            // (Each path through the arm: the legs through it no other leg
            // goes on from.)
            let paths: Vec<&Leg> = per_leg.keys().filter(|l| leg_arm_list(l).contains(&(key.to_owned(), a.index))
                && !per_leg.keys().any(|m| extends(m, l))).collect();
            if paths.is_empty() { return None; }
            for l in paths { last = Some(last.unwrap_or(0).max(returns_at(l)?)); }
        }
        last
    };
    // (Memoized per branch: it depends on nothing that changes per row.)
    let returns_memo: std::cell::RefCell<BTreeMap<BranchId, Option<usize>>> = Default::default();
    let branch_returns = |key: &BranchId, b: &PlaceBranch| -> Option<usize> {
        if let Some(known) = returns_memo.borrow().get(key) { return *known; }
        let result = branch_returns_uncached(key, b);
        returns_memo.borrow_mut().insert(key.to_owned(), result);
        result
    };
    // (An arm whose every path leaves the function by its `return`s, past
    // the last of them; or a `return` written on the leg itself.)
    let returned = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(key, index)| branches.get(key)
            .and_then(|b| b.arms.iter().find(|a| a.index == *index))
            .filter(|a| a.returns && a.leaves_branch() && a.latch_row.is_none())
            .and_then(|a| a.exits.iter().max().copied()).is_some_and(|e| e <= row && !comes_back(e, row)))
        || boundaries.iter().any(|b| b.row <= row && b.leg == *leg && leaves_fn_at(b) && !comes_back(b.row, row))
        // (Or past a branch on the leg every path through whose arms that
        // run returns, `return if b { s } else { t };` or `if true { return
        // … }`: the leg goes on past it only on the arms that never run.)
        || branches.iter().any(|(key, b)| b.parent == *leg && branch_returns(key, b).is_some_and(|e| e <= row && !comes_back(e, row)));
    let mut claims: BTreeMap<(Leg, usize), Vec<usize>> = BTreeMap::new();
    for (i, run) in runs.iter().enumerate() {
        for row in run.from..run.to {
            let lane = lane_of(branches, run.leg, row, false);
            // (geo7b: a pass's run to its latch holds the rows it passes
            // beside a sibling arm's code below its own: its path skips
            // that code on its way round, holding the value.)
            if owned_by_arms(&lane, row) || sibling_row(&lane, row) && run.kind != RunKind::Latch || !out.contains_key(&lane) || returned(run.leg, row) { continue; }
            claims.entry((lane, row)).or_default().push(i);
        }
    }
    // (A route through an arm that leaves its branch by a `break` or a
    // `return` has left from the arm's exit on; a `break`'s path goes on
    // again past the loop or block it leaves.)
    let leaving = |leg: &Leg, row: usize| leg_arm_list(leg).iter().any(|(key, index)| branches.get(key)
        .and_then(|b| b.arms.iter().find(|a| a.index == *index)).filter(|a| a.leaves_branch() && !a.goes_round)
        .is_some_and(|a| a.exit_row().is_some_and(|e| row >= e && a.breaks_to.is_none_or(|end| row < end)
            && !loops.iter().any(|lp| lp.head <= e && e < lp.end && row >= lp.end))));
    // (A run that leaves a loop from inside its body, a `break`'s path from
    // its `goes_on` site or to a row past the loop's closing brace, on the
    // loop's rows; a `for` loop's exit path, observed at its head and past
    // it, on its rows.)
    let in_loop_of = |from: usize, row: usize| loops.iter().any(|lp| lp.head <= from && from < lp.end && lp.head <= row && row < lp.end);
    // (#2020: or to a point after the loop's exit that is drawn on its
    // closing row, `Routes::after_loop`.)
    let exits_loop = |r: &Run, row: usize| (r.sites.from.is_some_and(|s| exit_sites.contains(&s))
            || r.sites.to.is_some_and(|s| after_loop_sites.contains(&s))
            || loops.iter().any(|lp| lp.head <= r.from && r.from < lp.end && r.to > lp.end)) && in_loop_of(r.from, row)
        || leg_arm_list(r.leg).iter().any(|(key, index)| loop_body.get(key).is_some_and(|(end, body)| body != index
            && branches.get(key).and_then(|b| b.fork).is_some_and(|head| head <= row && row < *end)));
    let gone = |i: usize, row: usize| leaving(runs[i].leg, row) || exits_loop(&runs[i], row);
    let rank = |i: usize, row: usize, held_by: &[usize]| { let r = &runs[i];
        let yields = gone(i, row) && held_by.iter().any(|&j| !gone(j, row) && runs[j].state.init != "unassigned");
        let unborn = r.state.init == "unassigned" && held_by.iter().any(|&j| runs[j].state.has_value());
        let across = match r.kind { RunKind::Over => 1, RunKind::Break => 2, _ => 0 };
        (yields, unborn, foreign(r.leg, row), across, std::cmp::Reverse(depth(r.leg)), r.kind, std::cmp::Reverse(r.from)) };
    let mut rows: BTreeMap<Leg, BTreeMap<usize, (Permission, Leg, RowSites)>> = BTreeMap::new();
    let mut held: BTreeMap<Leg, usize> = BTreeMap::new();
    let mut held_by_run: BTreeMap<(Leg, usize), usize> = BTreeMap::new();
    for ((lane, row), held_by) in &claims {
        let mut best = held_by.iter().map(|&i| rank(i, *row, held_by)).min().expect("a claim");
        // (A reference is live where a path drawn on the lane still uses it
        // later (rustc's liveness is a may-property): the row's own route
        // may have used it for the last time while another, its sibling
        // arm's jump past the row, goes on using it. The line ends at the
        // last of those uses (D9), on the route that makes it.)
        let dead = |i: usize| runs[i].state.reference_live == Some(false);
        let unlived = |p: &Permission| Permission { reference_live: None, ..p.clone() };
        if held_by.iter().any(|&i| rank(i, *row, held_by) == best && dead(i)) {
            let lives = held_by.iter().copied().filter(|&i| runs[i].state.reference_live == Some(true)
                && held_by.iter().any(|&d| rank(d, *row, held_by) == best && dead(d) && unlived(&runs[d].state) == unlived(&runs[i].state)));
            if let Some(r) = lives.map(|i| rank(i, *row, held_by)).min() { best = r; }
        }
        let tied: Vec<usize> = held_by.iter().copied().filter(|&i| rank(i, *row, held_by) == best).collect();
        let chosen = tied.iter().copied().find(|&i| held.get(lane).is_some_and(|&h| runs[h].leg == runs[i].leg)).unwrap_or(tied[0]);
        if debug().lane {
            let st = |p: &Permission| format!("{}{}{}{}{}", p.init, if p.partial { "P" } else { "" }, if p.shared { "S" } else { "" }, if p.mutable { "M" } else { "" },
                match p.reference_live { Some(true) => "+", Some(false) => "~", None => "" });
            let r = &runs[chosen];
            eprintln!("RV3_LANE_HELD lane {lane:?} row {row} {:?} {:?} {}..{} {} claims {:?} next {:?}", r.leg, r.kind, r.from, r.to, st(&r.state),
                held_by.iter().map(|&i| format!("{}:{:?}:{}:{}", runs[i].leg, runs[i].kind, st(&runs[i].state), runs[i].from)).collect::<Vec<_>>(),
                claims.get(&(lane.clone(), row + 1)).map(|c| c.iter().map(|&i| format!("{}:{:?}:{}", runs[i].leg, runs[i].kind, st(&runs[i].state))).collect::<Vec<_>>()));
        }
        held.insert(lane.clone(), chosen);
        held_by_run.insert((lane.clone(), *row), chosen);
        let run = &runs[chosen];
        rows.entry(lane.clone()).or_default().insert(*row, (run.state.clone(), run.leg.to_owned(), run.sites));
    }
    // A reference drawn dead on a lane and live again later on it, with no
    // new value for it on the lane in between, is dead there only on a
    // path that ends (a `return` the lane outlives): liveness doesn't come
    // back on one path. On the lane, the path that goes on, it is live.
    // (geoR: a new value on an arm's lane nested in it counts: every path
    // the lane's later live rows are on may have taken it, D30.2.)
    let nested_in = |lane: &Leg, l: &Leg| l.starts_with(lane);
    for (lane, by_row) in rows.iter_mut() {
        let new_values: Vec<usize> = boundaries.iter().filter(|b| b.effects.iter().any(|e| matches!(e, EffectKind::Init | EffectKind::Repoint))
            && nested_in(lane, &lane_of(branches, &b.leg, b.row, true))).map(|b| b.row).collect();
        let live_rows_later: Vec<usize> = by_row.iter().filter(|(_, (s, _, _))| s.reference_live == Some(true)).map(|(r, _)| *r).collect();
        for (row, (state, _, _)) in by_row.iter_mut() {
            if state.reference_live == Some(false) && state.has_value()
                && live_rows_later.iter().any(|&r| r > *row && !new_values.iter().any(|&n| n > *row && n <= r)) {
                state.reference_live = Some(true);
            }
        }
    }
    // D15: rows that never run (`dead_rows`: an irrefutable `if let`'s
    // `else`, a block's tail after its `break`) show only what the checked
    // path does there (runs between its own observations, `checked`): no
    // runtime state is painted on them. A path that runs on past them jumps
    // over them, from the row before to the row after, in the state it
    // leaves with: a jump span, drawn beside them.
    let mut jumps: BTreeMap<Leg, Vec<(usize, usize, Permission, Leg, RowSites)>> = BTreeMap::new();
    let observed_rows: BTreeSet<usize> = per_leg.values().flatten().map(|o| o.row).collect();
    // (A block of them: rows that never run, and the rows with no code of
    // the place's between them.)
    let mut blocks: Vec<(usize, usize)> = Vec::new();
    for &row in dead_rows {
        match blocks.last_mut() {
            Some((_, b)) if (*b..row).all(|r| r == *b || !observed_rows.contains(&r) && !dead_rows.contains(&r)) || *b == row => *b = row + 1,
            _ => blocks.push((row, row + 1)),
        }
    }
    // (And on to the next row with code of the place's: the path comes back
    // there. geoX (G1): or to the first row with code that runs, a block's
    // closing row where its `let` finishes: the rows the path jumps are the
    // ones that never run.)
    let last_row = observed_rows.iter().next_back().copied().unwrap_or(0);
    for (_, b) in blocks.iter_mut() {
        while *b < last_row && !observed_rows.contains(b) && !run_rows.contains(b) { *b += 1; }
    }
    for (lane, by_row) in rows.iter_mut() {
        for &(a, b) in &blocks {
            let runtime = |row: usize| held_by_run.get(&(lane.clone(), row)).copied().filter(|&i| runs[i].sites.rule != "checked");
            if let Some(i) = a.checked_sub(1).and_then(runtime).filter(|&i| runs[i].to >= b) {
                let run = &runs[i];
                jumps.entry(lane.clone()).or_default().push((a - 1, b, run.state.clone(), run.leg.to_owned(), RowSites { rule: "jump", ..run.sites }));
                by_row.remove(&(a - 1));
            }
            for row in a..b {
                if runtime(row).is_some() { by_row.remove(&row); }
            }
        }
    }
    for (lane, from, to, state, leg, sites) in break_jumps {
        jumps.entry(lane).or_default().push((from, to, state, leg, sites));
    }
    for (lane, by_row) in rows {
        let Some(entry) = out.get_mut(&lane) else { continue };
        // (t5b, K51: a reference no longer used that is itself borrowed,
        // `v.extend([&s.0])`: the place stays lent until that loan ends,
        // and its line reaches the release.)
        let by_row = by_row.into_iter().filter(|(_, (s, _, _))| live_value(s) || s.has_value() && (s.shared || s.mutable));
        let fork_row = entry.arm.as_ref().and_then(|a| branches.get(&a.branch)).and_then(|b| b.fork);
        let mut spans: Vec<LaneSpan> = Vec::new();
        for (row, (state, leg, sites)) in by_row {
            // (A `break`'s edge is a span of its own: where it passes its
            // loop's end, the loop's exit is marked.)
            if let Some(last) = spans.last_mut().filter(|s| s.to == row && s.state == state && s.sites.rules.contains(&"break") == (sites.rule == "break")) {
                last.to = row + 1;
                // (A run coalesces the observations of its rows: kept, so
                // task B can tell an equal-state run from one connected chain.)
                last.sites.absorb(sites);
                if let Some(site) = sites.from { last.row_sites.push((row, site)); }
                continue;
            }
            let continues = spans.last().is_some_and(|s| s.to == row);
            let dot = boundaries.iter().any(|b| b.row == row && (b.selection.is_dot() || !b.effects.is_empty())
                && lane_of(branches, &b.leg, row, true) == lane);
            let joined = lanes_of.iter().any(|(key, l)| *l == lane && branches[key].join == Some(row));
            let arrival = if dot { Arrival::Boundary }
                else if fork_row == Some(row) { Arrival::Fork }
                else if joined { Arrival::Join }
                else if !continues && carried.get(&leg).is_some_and(|c| c.iter().any(|c| c.row == row)) { Arrival::Carried }
                else { Arrival::Seam };
            spans.push(LaneSpan { from: row, to: row + 1, state, leg, arrival, jump: false, sites: SpanSites::of(sites),
                row_sites: sites.from.map(|s| vec![(row, s)]).unwrap_or_default(), cells: Vec::new() });
        }
        for (from, to, state, leg, sites) in jumps.remove(&lane).unwrap_or_default().into_iter().filter(|(_, _, s, _, _)| live_value(s)) {
            spans.push(LaneSpan { from, to, state, leg, arrival: Arrival::Boundary, jump: true, sites: SpanSites::of(sites),
                row_sites: sites.from.map(|s| vec![(from, s)]).unwrap_or_default(), cells: Vec::new() });
        }
        spans.sort_by_key(|sp| (sp.from, sp.to));
        entry.spans = spans;
    }
    // (A lane none of whose rows is held, only jumped beside.)
    for (lane, list) in jumps {
        let Some(entry) = out.get_mut(&lane) else { continue };
        for (from, to, state, leg, sites) in list.into_iter().filter(|(_, _, s, _, _)| live_value(s)) {
            entry.spans.push(LaneSpan { from, to, state, leg, arrival: Arrival::Boundary, jump: true, sites: SpanSites::of(sites),
                row_sites: sites.from.map(|s| vec![(from, s)]).unwrap_or_default(), cells: Vec::new() });
        }
        entry.spans.sort_by_key(|sp| (sp.from, sp.to));
    }
    // geo7a2 (D48): an exit fork's stub leaves the lane the fork leaves on
    // the exit's row and ends at the exit's mark there (the renderer's
    // slant from the fork into the arm's first mark). Where no run of the
    // exit's path holds a row of the stub, its span is that one row: the
    // exit's path holds the place there, in the state the lane it leaves
    // has at the fork.
    for (key, parent) in &lanes_of {
        let b = &branches[key];
        let Some(fork) = b.fork.filter(|_| cells::stub_fork(b.why)) else { continue };
        let held = out.get(parent).and_then(|l| l.spans.iter().find(|sp| !sp.jump && sp.from <= fork && fork <= sp.to))
            .map(|sp| sp.state.clone()).filter(live_value);
        for arm in b.arms.iter().filter(|a| a.exit_stub) {
            let label = parent.child(*key, arm.index);
            let Some(entry) = out.get_mut(&label) else { continue };
            if entry.spans.iter().any(|sp| sp.from <= fork && fork <= sp.to) { continue; }
            let Some(state) = held.clone() else { continue };
            let leg = arm.legs.first().cloned().unwrap_or_else(|| label.clone());
            // (geo7a3: an edge fork's stub, `cells::EDGE_FORK`, holds the
            // value from the fork to its end's mark on the arm's first row.)
            // (geo7b: an arm with no rows, an implicit `else`, to the join.)
            let to = if b.why == cells::EDGE_FORK { arm.rows.map_or(b.join.unwrap_or(fork), |(first, _)| first).max(fork) } else { fork };
            entry.spans.push(LaneSpan { from: fork, to, state, leg, arrival: Arrival::Fork, jump: false,
                sites: SpanSites { rules: vec!["exit_stub"], ..SpanSites::default() }, row_sites: Vec::new(), cells: Vec::new() });
            entry.spans.sort_by_key(|sp| (sp.from, sp.to));
        }
    }
    out
}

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
fn scope_end_runs(lanes: &mut BTreeMap<Leg, PlaceLane>, boundaries: &[ModelBoundary], cells: &cells::PlaceCells,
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
    let joins: BTreeSet<usize> = boundaries.iter().filter(|b| matches!(b.structure, "join" | "loop_end")).map(|b| b.row).collect();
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
            let Some(from) = joins.range(..row).next_back().copied().filter(|&f| held_at(f)) else { continue };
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
            added.push(LaneSpan { from, to: row, state, leg: leg.clone(), arrival: Arrival::Carried,
                sites: SpanSites { from: prev_to, to: Some(obs.site), through: Vec::new(), rules: vec!["scope_end"] },
                jump: false, row_sites: vec![(from, obs.site)], cells: Vec::new() });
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
                Some((f.ty(tcx, args), None, Some(f.name.to_string())))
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
    /// Bindings given a newly built aggregate, with its operands.
    pub constructions: Vec<transfers::Construction>,
    /// D13's operator/condition-copy exemptions, decided at MIR occurrences.
    pub transfer_exemptions: Vec<(Occurrence, &'static str)>,
    /// Every `Move`, `Copy` and `Borrow` fact (the transfer census's inventory).
    pub transfer_inventory: Vec<InventoryTransfer>,
    /// What the body's calls that never return cut off.
    #[serde(skip)]
    pub never_returning: NeverReturning,
    /// lfM (R2): the ends `reborrow_kill` leaves undrawn (a reborrow through
    /// a reference killed at the reference's `StorageDead` while its holder
    /// keeps the loan it was made through): the base loan's own end, at the
    /// holder's last use, states the release.
    #[serde(skip)]
    pub reborrow_kills: BTreeSet<EffectId>,
    /// The bindings every write of which lies past such a call: they never
    /// get a value. With the rows of those writes that run (the call's).
    #[serde(skip)]
    pub never_initialized: BTreeMap<PlaceId, (String, Vec<usize>)>,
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
    pub stored_in_receiver: BTreeMap<usize, Vec<(String, String)>>,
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
    let forward = |from: rustc_middle::mir::BasicBlock| body[from].terminator().successors().filter(move |&to| !doms.dominates(to, from));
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
            (body.basic_blocks.predecessors()[to.block].len() == 1).then_some(to),
        TerminatorKind::Goto { .. } | TerminatorKind::Drop { .. } | TerminatorKind::Call { .. } => Some(from),
        _ => Some(to),
    }
}

/// A proven referent retains its MIR identity separately from its presentation.
#[derive(Clone, Debug, Serialize)]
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
            && !super::call_stores::nests_itself(tcx, element));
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
    Some(ReferenceTarget { place: EndPlace::new(tcx, Place::from(a.0.local), name.to_owned()), within: false, element: false, caller: false, reborrow: None, constant: true })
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
    if is_macro_expansion(body.source_info(at).span) {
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
                def.non_enum_variant().fields.iter().nth(*f)?.ty(tcx, args),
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
        // The samples the model reads, with the branches MIR decides.
        // (a) Only samples in blocks the start reaches: an unreachable
        // arm's code (`_ => {} 1 => { … }`) never runs and borrowck has no
        // state there, so it observes nothing (no hole, no cell).
        // (b) A leg names only arms of branches with two arms or more: a
        // one-arm `match` (the `match into_iter(..) { mut iter => … }` a
        // `for` loop lowers to) decides nothing, so it is no branch and its
        // arm is no leg (the leg labels then agree with the branch keys,
        // `BodyModel::branches`). (An irrefutable `if let` keeps its
        // checked-only `else`: borrowck checks that path.)
        // (c) Nor past a call that never returns although MIR gives it a
        // return edge, a local closure whose MIR has none (`(|| -> T {
        // panic!() })()`): borrowck checks the code after it, but none of
        // it runs, so no lane goes on past the call (`routes.diverging`
        // ends them there).
        // (Nor the state after such a call: it never completes, so its
        // result is never written and the borrows it was passed never end.)
        let never_returning = NeverReturning::of(tcx, body);
        let body_exec = exec::ExecOrder::build_from_body(body);
        let reachable: BTreeSet<_> = reachable_blocks(body).into_iter().filter(|b| !never_returning.after.contains(b)).collect();
        let one_arm = |b: rustc_hir::HirId| matches!(tcx.hir_node(b), rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, [_], _), .. }));
        let decided: Vec<rustc_hir::HirId> = facts.switches.iter().filter_map(|s| s.branch)
            .chain(facts.legs.samples.iter().flat_map(|s| s.leg.iter().map(|a| a.branch)))
            .fold(Vec::new(), |mut acc, b| {
                if !acc.contains(&b) && !one_arm(b) { acc.push(b); }
                acc
            });
        let samples: Vec<Sample> = facts.legs.samples.iter()
            .filter(|s| point_locations(s.input).iter().chain(point_locations(s.output).iter()).all(|l| reachable.contains(&l.block)))
            .filter(|s| !matches!(s.output, SegmentPoint::After(at) if never_returning.calls.contains(&at)))
            .map(|s| decided_sample(s, &decided)).collect();
        let samples = &samples[..];
        // (The bindings every write of which is cut off, `never_initialized`.)
        let never_initialized: BTreeMap<PlaceId, (String, Vec<usize>)> = {
            let mut inits: BTreeMap<Local, Vec<(usize, bool)>> = BTreeMap::new();
            for row in &facts.rows {
                for ev in row.facts.iter().filter(|ev| matches!(ev.fact, Fact::Init { .. }) && ev.drop_route != DropRoute::Unwind) {
                    let Some(local) = ev.changed_local().filter(|l| facts.bindings.locals.contains_key(l)) else { continue };
                    inits.entry(local).or_default().push((row.line, never_returning.cuts(ev.occurrence, true)));
                }
            }
            // (Said on a row some code of which runs, the call's: on a row
            // none of which runs, nothing is, D15.)
            inits.into_iter().filter(|(_, writes)| writes.iter().all(|(_, cut)| *cut)).map(|(local, writes)| {
                let mut rows: Vec<usize> = writes.into_iter().map(|(row, _)| row).filter(|row| samples.iter().any(|s| s.row == *row)).collect();
                rows.dedup();
                (PlaceId::local(local), (facts.bindings.locals[&local].clone(), rows))
            }).collect()
        };
        let continuing = edge_truth::continuations(body, facts);
        let return_paths = edge_truth::returns(tcx, body, facts);
        // (Nor a path's end past a call that never returns: a `?`'s return
        // on the value the call would give, `stop()?`, never runs.)
        let terminals: Vec<(usize, Vec<SourceArm>, SegmentPoint)> = facts.legs.terminals.iter()
            .filter(|(_, _, point)| !point_locations(*point).iter().any(|l| never_returning.after.contains(&l.block)))
            .map(|(row, leg, point)| (*row, leg.iter().copied().filter(|a| decided.contains(&a.branch)).collect(), *point)).collect();
        // Fact effects, with the samples they occupy.
        // (Each effect's place name, kind, and MIR local when the fact names it.)
        let mut by_sample: BTreeMap<usize, Vec<(String, EffectKind, Option<Local>)>> = BTreeMap::new();
        // M0: the one value-flow service every tracer below asks.
        let flow = ModelFlow::new(tcx, body, facts);
        // (Loans whose reference is stored through another reference, and
        // where: `stored_through_reference`.)
        let mut stored_through: BTreeMap<usize, ReferenceTarget> = BTreeMap::new();
        let mut tied_only: BTreeSet<(usize, PlaceId)> = BTreeSet::new();
        let mut transfers = transfers::collect(tcx, body, facts, &flow);
        let constructions = transfers::constructions(tcx, body, facts, &flow);
        let transfer_exemptions = facts.rows.iter().flat_map(|r| &r.facts).filter_map(|ev| {
            if !matches!(ev.fact, Fact::Copy { .. }) { return None; }
            let at = ev.occurrence.at;
            let data = &body[at.block];
            let reason = match data.statements.get(at.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => match &a.1 {
                    Rvalue::BinaryOp(..) | Rvalue::UnaryOp(..) => "operator",
                    Rvalue::Discriminant(..) => "condition",
                    _ => return None,
                },
                None => match data.terminator().kind {
                    TerminatorKind::Call { call_source: rustc_middle::mir::CallSource::OverloadedOperator, .. } => "operator",
                    TerminatorKind::Call { call_source: rustc_middle::mir::CallSource::MatchCmp, .. }
                        | TerminatorKind::SwitchInt { .. } => "condition",
                    _ => return None,
                },
                _ => return None,
            };
            Some((ev.occurrence, reason))
        }).collect();
        // Each drawn arm's executable edge into its conditional's join, with
        // the init state of every column on it (`Join::incoming`).
        let mut arm_ends: Vec<(SourceArm, usize)> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if arm_ends.iter().any(|(a, _)| a == arm) { continue; }
                if let Some(end) = arm_end_row(tcx, *arm) { arm_ends.push((*arm, end)); }
            }
        }
        // Where each `let` binding with an initializer exists, and where it
        // comes into existence (`LetBindings`).
        let mut let_bindings = LetBindings::default();
        // (From a read of the binding at `(block, from)` on, the reachable
        // statement ranges until its storage ends.)
        let existence = |local: Local, block: rustc_middle::mir::BasicBlock, statement_index: usize, ranges: &mut Vec<(rustc_middle::mir::BasicBlock, usize, usize)>| {
            let mut work = vec![(block, statement_index)];
            while let Some((bb, from)) = work.pop() {
                if ranges.iter().any(|&(b, first, _)| b == bb && first <= from) { continue; }
                let statements = &body.basic_blocks[bb].statements;
                let end = (from..statements.len()).find(|&i| matches!(statements[i].kind, StatementKind::StorageDead(l) if l == local));
                ranges.push((bb, from, end.unwrap_or(statements.len())));
                if end.is_none() { work.extend(body.basic_blocks[bb].terminator().successors().map(|to| (to, 0))); }
            }
        };
        use rustc_hir::{ExprKind, MatchSource};
        let init_kind = |init: &rustc_hir::Expr<'_>| match init.kind {
            ExprKind::If(..) | ExprKind::Match(_, _, MatchSource::Normal) => LetInit::Branch,
            ExprKind::Block(..) => LetInit::Block,
            ExprKind::Loop(_, _, rustc_hir::LoopSource::Loop, _) => LetInit::Loop,
            _ => LetInit::Expr,
        };
        // (The MIR of the initializer expression itself, its span's.)
        let whole_of = |span: rustc_span::Span| -> BTreeSet<rustc_middle::mir::Location> {
            body.basic_blocks.iter_enumerated().flat_map(|(block, data)| (0..=data.statements.len())
                .map(move |statement_index| rustc_middle::mir::Location { block, statement_index }))
                .filter(|&l| body.source_info(l).span.source_callsite() == span).collect()
        };
        let inner_of = |init: &rustc_hir::Expr<'_>| -> BTreeSet<BranchId> {
            facts.switches.iter().filter_map(|switch| switch.branch.filter(|b| *b != init.hir_id))
                .filter(|&branch| tcx.hir_parent_iter(branch).any(|(id, _)| id == init.hir_id)).map(branch_key).collect()
        };
        for (block, data) in body.basic_blocks.iter_enumerated() {
            for (statement_index, statement) in data.statements.iter().enumerate() {
                let StatementKind::FakeRead(read) = &statement.kind else { continue };
                let (rustc_middle::mir::FakeReadCause::ForLet(_), place) = &**read else { continue };
                let Some(local) = place.as_local() else { continue };
                existence(local, block, statement_index, let_bindings.reads.entry(local).or_default());
                // (The read's binding: the declaration of exactly this local,
                // a `let` of a plain binding pattern with an initializer.)
                let at = rustc_middle::mir::Location { block, statement_index };
                let Some(binding) = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes) else { continue };
                if facts.bindings.declarations.get(&binding) != Some(&local) { continue; }
                let Some((_, rustc_hir::Node::LetStmt(stmt))) = tcx.hir_parent_iter(binding).next() else { continue };
                let (Some(init), None) = (stmt.init, stmt.els) else { continue };
                let span = init.span.source_callsite();
                let row = tcx.end_row_of(span).0;
                let done = let_bindings.completions.entry(local).or_insert_with(|| BindingCompletion { reads: Vec::new(), row, init: init_kind(init),
                    pattern: None, whole: whole_of(span), inner: BTreeSet::new() });
                done.reads.push(at);
                done.inner.extend(inner_of(init));
            }
        }
        // A destructuring `let` (`let (a, b) = if …`, a struct, slice or
        // nested pattern): MIR stores the initializer's value into a
        // temporary, then each binding's own store takes its part (the
        // pattern's MIR, whose spans are the pattern's). A binding exists
        // from its store on; a store into the temporary before then
        // stages the pattern's value.
        let mut destructured: BTreeMap<rustc_hir::ItemLocalId, (&rustc_hir::LetStmt<'_>, Vec<(Local, String)>)> = BTreeMap::new();
        for (&local, name) in &facts.bindings.locals {
            let Some(binding) = body.local_decls[local].source_info.scope.lint_root(&body.source_scopes) else { continue };
            if facts.bindings.declarations.get(&binding) != Some(&local) { continue; }
            let Some((_, rustc_hir::Node::LetStmt(stmt))) = tcx.hir_parent_iter(binding)
                .find(|(_, node)| !matches!(node, rustc_hir::Node::Pat(_) | rustc_hir::Node::PatField(_))) else { continue };
            if stmt.init.is_none() || stmt.els.is_some() || matches!(stmt.pat.kind, rustc_hir::PatKind::Binding(.., None)) { continue; }
            destructured.entry(stmt.hir_id.local_id).or_insert_with(|| (stmt, Vec::new())).1.push((local, name.clone()));
        }
        for (_, (stmt, mut bindings)) in destructured {
            let Some(init) = stmt.init else { continue };
            let pat = stmt.pat.span.source_callsite();
            // (In pattern order.)
            let mut order = Vec::new();
            stmt.pat.each_binding(|_, id, _, _| order.push(id));
            bindings.sort_by_key(|(local, _)| order.iter().position(|id| facts.bindings.declarations.get(id) == Some(local)));
            let span = init.span.source_callsite();
            let row = tcx.end_row_of(span).0;
            let pattern = LetPattern(let_bindings.patterns.len());
            let whole = whole_of(span);
            let inner = inner_of(init);
            let mut stored = false;
            for &(local, _) in &bindings {
                let stores: Vec<(rustc_middle::mir::Location, Option<Local>)> = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
                    .flat_map(|(block, data)| data.statements.iter().enumerate().filter_map(move |(statement_index, st)| {
                        let StatementKind::Assign(a) = &st.kind else { return None };
                        if a.0.as_local() != Some(local) || !pat.contains(st.source_info.span.source_callsite()) { return None; }
                        let from = match &a.1 { Rvalue::Use(op) => op.place(), Rvalue::Ref(_, _, p) => Some(*p), _ => None };
                        Some((rustc_middle::mir::Location { block, statement_index },
                            from.map(|p| p.local).filter(|l| !facts.bindings.locals.contains_key(l))))
                    })).collect();
                if stores.is_empty() { continue; }
                stored = true;
                let ranges = let_bindings.reads.entry(local).or_default();
                for &(at, _) in &stores { existence(local, at.block, at.statement_index, ranges); }
                for &(_, slot) in &stores { if let Some(slot) = slot { let_bindings.slots.entry(slot).or_insert(local); } }
                let_bindings.completions.insert(local, BindingCompletion { reads: stores.iter().map(|(at, _)| *at).collect(), row,
                    init: init_kind(init), pattern: Some(pattern), whole: whole.clone(), inner: inner.clone() });
            }
            if !stored { continue; }
            let_bindings.patterns.push(bindings.into_iter().map(|(_, name)| name).collect());
            for (block, data) in body.basic_blocks.iter_enumerated() {
                for statement_index in 0..=data.statements.len() {
                    let at = rustc_middle::mir::Location { block, statement_index };
                    if pat.contains(body.source_info(at).span.source_callsite()) { let_bindings.pattern_rows.insert(at, row); }
                }
            }
        }
        // S2: a transport stored into a `let` binding's slot before the
        // binding exists stages the initializer's value (tr1's `staged`):
        // the binding gets it only where its `let` finishes. (A receipt's
        // local is its store's; an operand's store is `proof.store`, at
        // the transport itself when not staged already. A borrowed
        // temporary's contents, mf2's "holds", name the referent, which
        // exists already: nothing of it is staged.)
        for transfer in transfers.iter_mut().filter(|t| !t.staged && t.how != "holds") {
            let store = if transfer.source_side { transfer.proof.store.as_ref().filter(|p| p.projection.is_empty()).map(|p| p.local) }
                else { Some(transfer.local) };
            if store.is_some_and(|local| let_bindings.staged(local, transfer.at, transfer.row).is_some()) { transfer.staged = true; }
        }
        // Each arm that leaves through the `break` or `continue` it ends with.
        let mut arm_jumps: Vec<(SourceArm, usize)> = Vec::new();
        let mut jump_targets: Vec<(SourceArm, rustc_span::Span)> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if arm_jumps.iter().any(|(a, _)| a == arm) { continue; }
                if let Some((row, target)) = arm_jump_row(tcx, *arm) {
                    arm_jumps.push((*arm, row));
                    jump_targets.push((*arm, target));
                }
            }
        }
        // Field ends inherited from their struct's drop or storage end.
        let mut inherited_ends: BTreeSet<(usize, String)> = BTreeSet::new();
        // Field columns given a value by their parent's new whole value, at
        // that sample (the model's state there is "own").
        let mut reinit_fields: BTreeSet<(usize, String)> = BTreeSet::new();
        // Effects with no sample of their own, at a row: a shared cleanup's
        // inputs (`LegMap::cleanup`, an early exit's drops and storage ends),
        // a parameter's value on entry, and every place still held at a
        // function exit.
        // (Task A: a boundary with no `LegMap` sample keeps its fact effect's
        // identity, `BodyModel::effect_ids`, where it has one.)
        let mut extra: BTreeMap<String, Vec<(usize, EffectKind, &'static str, Option<EffectIx>)>> = BTreeMap::new();
        let cleanup_rows = |at: rustc_middle::mir::Location| -> Vec<usize> {
            let mut rows: Vec<usize> = facts.legs.cleanup.get(&at).into_iter().flatten().map(|c| c.row).collect();
            rows.sort_unstable();
            rows.dedup();
            rows
        };
        let mut coverage = Coverage::default();
        let mut reborrow_kills: BTreeSet<EffectId> = BTreeSet::new();
        let mut arrows = Vec::new();
        let mut arrow_records: Vec<ArrowRecord> = Vec::new();
        let mut borrow_consumers: BTreeMap<rustc_middle::mir::Location, Option<super::call_relationships::CallId>> = BTreeMap::new();
        let spelling = super::borrow_spelling::BorrowSpelling::collect(tcx, function.body.expect_local());
        let mut release_samples = BTreeMap::new();
        let mut end_occurrences = Vec::new();
        let mut end_liveness = super::liveness::Liveness::new(tcx, body, bwf);
        let mut record_locs: Vec<Option<rustc_middle::mir::Location>> = Vec::new();
        // Blocks that run (arrj1's checked-only transfers): from the start,
        // without borrowck's imaginary edges (`FalseEdge`, `FalseUnwind`),
        // a switch on a constant only to its taken target, no cleanup.
        let runs = running_blocks(tcx, body);
        let rpo_order: BTreeMap<rustc_middle::mir::BasicBlock, usize> = body.basic_blocks.reverse_postorder().iter()
            .enumerate().map(|(i, b)| (*b, i)).collect();
        let rpo_of = |block| rpo_order.get(&block).copied().unwrap_or(usize::MAX);
        let typing_env = body.typing_env(tcx);
        let ret_ty = tcx.erase_and_anonymize_regions(body.return_ty());
        let return_is_unit = ret_ty.is_unit();
        let return_is_copy = tcx.type_is_copy_modulo_regions(typing_env, ret_ty);
        let body_name = tcx.def_path_str(function.body);
        let body_id = BodyId::new(function.body, body_name.clone());
        let mut calls: BTreeMap<Location, CallInfo> = BTreeMap::new();
        let mut rc_calls = BTreeMap::new();
        let mut written_calls = BTreeMap::new();
        let mut chained_methods = BTreeSet::new();
        let mut result_types = BTreeMap::new();
        let outer_macro_data = |span: rustc_span::Span| -> Option<(rustc_span::hygiene::ExpnId, String, Option<rustc_hir::def_id::DefId>)> {
            if !span.from_expansion() { return None; }
            let mut expn = span.ctxt().outer_expn();
            let mut data = expn.expn_data();
            if matches!(data.kind, rustc_span::hygiene::ExpnKind::Desugaring(rustc_span::hygiene::DesugaringKind::ForLoop)) {
                return None;
            }
            while data.call_site.from_expansion() {
                let next_expn = data.call_site.ctxt().outer_expn();
                let outer = next_expn.expn_data();
                if !matches!(outer.kind, rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, _)) { break; }
                expn = next_expn;
                data = outer;
            }
            if let rustc_span::hygiene::ExpnKind::Macro(rustc_span::hygiene::MacroKind::Bang, name) = data.kind {
                Some((expn, format!("{name}!"), data.macro_def_id))
            } else { None }
        };
        let mut macro_sites: std::collections::HashMap<rustc_span::hygiene::ExpnId, Location> = std::collections::HashMap::new();
        let mut macro_site_at: BTreeMap<Location, Location> = BTreeMap::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if let TerminatorKind::Call { func, args, fn_span, destination, .. } = &data.terminator().kind {
                let at = body.terminator_loc(block);
                if let Some(name) = written_callee_at(tcx, body, at, &facts.bindings.locals) {
                    if chained_method_at(tcx, body, at) { chained_methods.insert(at); }
                    written_calls.insert(at, name);
                }
                if let Some(name) = result_type_name(tcx, destination.ty(body, tcx).ty) {
                    result_types.insert(at, name);
                }
                if let Some(rc) = func.const_fn_def().and_then(|(def, args)| crate::expr_visitor_utils::rc_call_of_def(&tcx, def, args)) {
                    rc_calls.insert(at, rc);
                }
                let callee = func.const_fn_def().map(|(def, _)| def);
                let macro_info = outer_macro_data(*fn_span);
                let indirect_name = || -> Option<String> {
                    if let Some(operand) = func.place() {
                        if let Some(traced) = flow.value(operand, at) {
                            if let super::flow::Origin::Place(place) = traced.origin {
                                if let Some((name, _)) = resolved_place_label(tcx, body, facts, place) {
                                    return Some(name);
                                }
                            }
                        }
                    }
                    let sm = tcx.sess.source_map();
                    let hid = body.location_to_hir_id(at);
                    if let rustc_hir::Node::Expr(e) = tcx.hir_node(hid) {
                        if !e.span.from_expansion() {
                            match &e.kind {
                                rustc_hir::ExprKind::MethodCall(seg, ..) => return Some(seg.ident.to_string()),
                                rustc_hir::ExprKind::Call(callee, _) => {
                                    if let Ok(t) = sm.span_to_snippet(callee.span) {
                                        let mut s = t.trim();
                                        if !matches!(callee.kind, rustc_hir::ExprKind::Closure(_)) {
                                            while let Some(inner) = s.strip_prefix('(').and_then(|x| x.strip_suffix(')')) {
                                                s = inner.trim();
                                            }
                                        }
                                        return Some(without_generic_args(s));
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    sm.span_to_snippet(*fn_span).ok().map(|t| {
                        let head = t.split('(').next().unwrap_or("").trim();
                        let head = head.rsplit('.').next().unwrap_or(head).trim();
                        without_generic_args(head)
                    }).filter(|s| !s.is_empty())
                };
                let protocol = occurrence_protocol(tcx, body, at);
                let callable_col = (protocol == Some("closure-call")).then(|| callable_column(tcx, body, facts, &flow, at)).flatten();
                let callable_place = callable_col.as_ref().filter(|(_, _, exact)| *exact).map(|(_, p, _)| p.clone());
                let raw_name = if protocol == Some("for-loop") {
                    callee.map(|def| tcx.item_name(def).to_string()).or_else(|| callee_name(tcx, func, *fn_span))
                } else if protocol == Some("closure-call") {
                    callable_col.as_ref().filter(|(_, _, exact)| *exact).map(|(n, _, _)| n.clone())
                        .or_else(indirect_name)
                        .or_else(|| callee_name(tcx, func, *fn_span))
                } else {
                    callee_name(tcx, func, *fn_span).or_else(indirect_name)
                };
                if let Some(raw_name) = raw_name {
                    let is_macro = macro_info.is_some() && raw_name.ends_with('!');
                    let macro_def = if is_macro { macro_info.as_ref().and_then(|(_, _, d)| *d) } else { None };
                    let kind = super::semantics::CallKind::of(tcx, func);
                    let empty_closure_args = protocol == Some("closure-call") && args.get(1).is_some_and(|a| {
                        matches!(a.node.ty(body, tcx).kind(), rustc_middle::ty::TyKind::Tuple(ts) if ts.is_empty())
                    });
                    // Index/IndexMut and compound-assignment calls (`+=`, etc.) are named by
                    // their construct (`the indexing v[0]`, `The compound assignment total += x`)
                    // via `operator_phrase`, not as a bare operator symbol.
                    let is_compound_assign = callee.is_some_and(|def| tcx.item_name(def).as_str().ends_with("_assign"));
                    let name = if protocol == Some("index") || is_compound_assign {
                        callee.map_or(raw_name, |def| tcx.item_name(def).to_string())
                    } else {
                        raw_name
                    };
                    let operator = !is_macro && !is_compound_assign && !matches!(protocol, Some("index" | "closure-call")) && callee.is_some_and(|def| {
                        let item = tcx.item_name(def);
                        operator_symbol(item.as_str()).is_some_and(|sym| sym == name)
                    });
                    if let Some((expn, _, _)) = macro_info.as_ref().filter(|_| is_macro) {
                        let canonical = *macro_sites.entry(*expn).or_insert(at);
                        macro_site_at.insert(at, canonical);
                        calls.entry(canonical).or_insert(CallInfo {
                            callee: None, name: name.clone(), kind: super::semantics::CallKind::Unknown,
                            protocol: None, operator: false, is_macro: true, macro_def, empty_closure_args: false, callable_place: None,
                        });
                        if at != canonical {
                            calls.insert(at, CallInfo {
                                callee, name, kind, protocol, operator, is_macro, macro_def, empty_closure_args, callable_place,
                            });
                        }
                    } else {
                        calls.insert(at, CallInfo {
                            callee, name, kind, protocol, operator, is_macro, macro_def, empty_closure_args, callable_place,
                        });
                    }
                }
            }
        }
        // Record macro borrow statements (`FactDest::Macro(loc)`) under the same
        // canonical invocation `Location` so they coalesce with macro calls.
        let macro_data_at = |loc: Location| {
            if let Some(d) = outer_macro_data(body.source_info(loc).span) {
                return Some(d);
            }
            let hir_id = body.location_to_hir_id(loc);
            let nodes = std::iter::once(tcx.hir_node(hir_id)).chain(tcx.hir_parent_iter(hir_id).map(|(_, n)| n));
            for n in nodes.take(12) {
                let sp = match n {
                    rustc_hir::Node::Expr(e) => e.span,
                    rustc_hir::Node::Stmt(st) => st.span,
                    rustc_hir::Node::Block(b) => b.span,
                    rustc_hir::Node::LetStmt(ls) => ls.span,
                    _ => return None,
                };
                if let Some(d) = outer_macro_data(sp) {
                    return Some(d);
                }
            }
            None
        };
        for row in &facts.rows {
            for ev in &row.facts {
                if let Some(super::schema::FactDest::Macro(loc)) = ev.dest {
                    if let Some((expn, name, macro_def)) = macro_data_at(loc) {
                        let canonical = *macro_sites.entry(expn).or_insert(loc);
                        macro_site_at.insert(loc, canonical);
                        calls.entry(canonical).or_insert(CallInfo {
                            callee: None, name, kind: super::semantics::CallKind::Unknown,
                            protocol: None, operator: false, is_macro: true, macro_def, empty_closure_args: false, callable_place: None,
                        });
                    }
                }
            }
        }
        let call_endpoint = |at: Location| -> Endpoint {
            if let Some(&canonical) = macro_site_at.get(&at) {
                return Endpoint::CallSite(canonical);
            }
            calls.get(&at).and_then(|c| c.callee.map(|callee| Endpoint::Call(super::call_relationships::CallId { callee, at })))
                .unwrap_or(Endpoint::CallSite(at))
        };
        let callee_at = |at: rustc_middle::mir::Location| -> Option<String> {
            let data = body.basic_blocks.get(at.block)?;
            if at.statement_index != data.statements.len() { return None; }
            match &data.terminator().kind {
                TerminatorKind::Call { func, fn_span, .. } => callee_name(tcx, func, *fn_span),
                _ => None,
            }
        };
        // Projection identity uses the same reaching definitions as transfer
        // provenance. An unresolved indirection retains its exact MIR place;
        // it cannot be equated to a displayed column by its spelling.
        let source_place = |place, at| PlaceId::new(tcx,
            referent_place(tcx, body, &flow, place, at).unwrap_or(place));
        let record = |arrow: &Arrow, at: Option<rustc_middle::mir::Location>, edge: Option<MirEdge>, transfer: Option<&'static str>| -> ArrowRecord {
            let moved = at.and_then(|at| transfer_at(body, at));
            let resolved = moved.and_then(|(p, _)| resolved_place_label(tcx, body, facts, p));
            let kind = match arrow {
                Arrow::Release { .. } => "release",
                Arrow::Return { .. } => transfer.or(moved.map(|(_, k)| k)).unwrap_or("return"),
                _ => transfer.or(moved.map(|(_, k)| k)).unwrap_or(match arrow {
                    Arrow::Move { .. } => "move", Arrow::Copy { .. } => "copy",
                    Arrow::Borrow { kind, .. } => kind, _ => "move",
                }),
            };
            let copy_value = moved.map(|(p, _)| {
                let ty = tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty);
                tcx.type_is_copy_modulo_regions(typing_env, ty)
            });
            let loan = match arrow {
                Arrow::Release { loan, .. } => Some(*loan),
                _ => None,
            };
            ArrowRecord {
                consumer_id: None,
                destination_place: at.and_then(|at| assigned_place(body, at)).map(|p| PlaceId::new(tcx, p)),
                to_places: at.and_then(|at| assigned_place(body, at)).and_then(|p| facts.column(&PlaceId::new(tcx, p))).map(|c| c.place.clone()).into_iter().collect(),
                from_places: moved.map_or_else(Vec::new, |(p, _)| source_column_places(tcx, facts, p)),
                arrow: arrow.clone(), ends: Vec::new(), body: body_id.clone(), at,
                place: moved.map(|(p, _)| format!("{p:?}")),
                source_place: moved.zip(at).map(|((p, _), at)| source_place(p, at)),
                coercion_input: false, copied_reference: None, macro_alias: None, receiver_call_row: None, receiver_call_at: None, place_label: resolved.as_ref().map(|(l, _)| l.clone()),
                place_words: moved.and_then(|(p, _)| record_place_phrase(tcx, body, facts, p)),
                // A call may have several operands. Its individual argument
                // records below supply the operand; the first argument alone
                // cannot identify a fact's payload.
                payload_label: moved.filter(|_| at.is_some_and(|at| at.statement_index < body[at.block].statements.len()))
                    .and_then(|(p, _)| payload_phrase(tcx, body, facts, p)),
                result_store: None, destination_stores: Vec::new(), source_stores: Vec::new(),
                destination_label: at.and_then(|at| aggregate_destination_phrase(tcx, body, facts, &flow, at)),
                projected: resolved.is_some_and(|(_, proj)| proj),
                from_columns: moved.map_or_else(Vec::new, |(p, _)| source_columns(tcx, facts, p)),
                transfer: kind, edge, call: at.and_then(&callee_at), from_call: None, consumer: None, from_protocol: None,
                call_result: None, provenance_known: true, tied_lenders: Vec::new(),
                protocol: at.and_then(|at| occurrence_protocol(tcx, body, at).or_else(|| desugared_statement(tcx, body, &flow, at))), via: None, stored_shared: None, stored_keeps: None, stored_by: None, destination_temp: None, loan, copy_value,
                value_type: moved.map(|(p, _)| super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty)), staged_branch_result: false, staged_binding: None,
                release_leg: None, release_condition: None, release_holder_proven: false, release_remaining: Vec::new(),
                effect: None, condition: None, wrapped_in: None, alternative: None,
                operand_of: Vec::new(), destination_part: None, callable: None, callable_place: None, callable_local: None, inline_closure: false, capture_call: None,
            }
        };
        // For the attachment rules: every drawable fact effect, by the MIR
        // locations of its occurrence (instruction, successor, exit).
        let mut ctx = AttachCtx::default();
        let mut effects: Vec<ModelEffect> = Vec::new();
        // Statics: a temporary holding a static's address names the static
        // (`GREETING`, `opaque_reborrow::EMPTY`) wherever it is used.
        let mut statics: BTreeMap<Local, rustc_hir::def_id::DefId> = BTreeMap::new();
        for data in body.basic_blocks.iter() {
            for stmt in &data.statements {
                let StatementKind::Assign(assign) = &stmt.kind else { continue };
                if let Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) = &assign.1 {
                    if let Some(def) = c.check_static_ptr(tcx) {
                        statics.insert(assign.0.local, def);
                    }
                }
            }
        }
        // Temporaries the facts track (`BodyFacts::temps`, which includes
        // every `TempDrop` place): the walk may draw them as synthetic
        // columns.
        let synthetic_locals: BTreeSet<Local> = facts.rows.iter().flat_map(|row| &row.facts)
            .filter_map(|ev| match &ev.fact { Fact::TempDrop { place, .. } => Some(place.local), _ => None })
            .chain(facts.temps.iter().map(|t| t.local)).collect();
        let line_of = |span: rustc_span::Span| tcx.row_of(span.source_callsite()).0;
        let label_of = |location: rustc_middle::mir::Location| {
            let hir = body.location_to_hir_id(location);
            (hir_label(hir), crate::facts::syntax_notes::effect_ancestors(tcx, hir).into_iter().map(hir_label).collect::<Vec<_>>())
        };
        let mut sample_of: BTreeMap<SegmentPoint, Vec<usize>> = BTreeMap::new();
        for (index, sample) in samples.iter().enumerate() {
            sample_of.entry(sample.output).or_default().push(index);
        }
        // (RV3_SITE_CENSUS: every fact effect, with its source row, so the
        // census can tell an effect no mark binds from a clause with no
        // MIR effect.)
        let census = debug().site_census;
        let mut drop_records = Vec::new();
        for row in &facts.rows {
            for ev in &row.facts {
                let caller_end = matches!(ev.fact, Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. }
                    if facts.loans.iter().any(|l| l.loan == loan && l.source == LoanSource::Caller));
                let continued = match ev.fact {
                    Fact::BorrowEnd { loan, .. } => continuing.get(&(loan, ev.occurrence)),
                    _ => None,
                };
                let kind = if caller_end { EffectKind::HoldEnd } else { EffectKind::of(&ev.fact) };
                let fact_effect = EffectId { body: body_id.clone(), occurrence: ev.occurrence,
                    slot: effect_slot(tcx, body, facts, ev, &body_id), role: kind };
                if census {
                    eprintln!("RV3_EFFECT\t{body_name}\t{}\t{}\t{:?}", row.line, sites::effect_token(&fact_effect), ev.drop_route);
                }
                // (Past a call that never returns, `NeverReturning`: the
                // borrow checker checks the effect, but it never happens,
                // so nothing draws or states it.)
                if ev.drop_route != DropRoute::Unwind && never_returning.cuts(ev.occurrence, matches!(ev.fact, Fact::Init { .. })) {
                    coverage.not_drawn += 1;
                    ctx.ids.push((fact_effect, EdgeKind::CheckedOnly, ev.order));
                    continue;
                }
                if let Some(drop) = drop_record(tcx, body, facts, &flow, row.line, ev, fact_effect.clone()) {
                    drop_records.push(drop);
                }
                coverage.effects += 1;
                let places = effect_places(tcx, body, bwf, facts, ev);
                if ev.drop_route == DropRoute::Unwind {
                    coverage.not_drawn += 1;
                    // (M0: an unwind route's effect keeps its identity; it is never drawn.)
                    ctx.ids.push((fact_effect,
                        EdgeKind::Cleanup, ev.order));
                    continue;
                }
                // (lfM, R2: the end of a reborrow through a reference, the
                // `&mut *r` that `vec![r]` makes, where r's storage ends,
                // while every holder of the reborrow still holds the loan r
                // held (`v`, assigned the branch's vector, keeps `&mut a`):
                // nothing the student can use is released there, and the
                // holder doesn't stop using anything. The base loan's own
                // end, at the holder's last use, states the release.)
                if let Fact::BorrowEnd { loan, .. } = &ev.fact {
                    if reborrow_kill(tcx, body, bwf, facts, ev, *loan, &body_exec, &mut end_liveness) {
                        coverage.not_drawn += 1;
                        reborrow_kills.insert(fact_effect.clone());
                        ctx.ids.push((fact_effect, EdgeKind::CheckedOnly, ev.order));
                        continue;
                    }
                }
                let loan = match ev.fact {
                    Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => Some(loan),
                    _ => None,
                };
                let index = ctx.records.len();
                ctx.records.push(EffectRec { kind, places: places.clone(), loan });
                let id = ctx.ids.len();
                let edge = if runs.contains(&ev.occurrence.at.block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
                ctx.ids.push((fact_effect,
                    edge, ev.order));
                for at in [Some(ev.occurrence.at), ev.occurrence.successor, ev.occurrence.exit].into_iter().flatten() {
                    ctx.by_location.entry(at).or_default().push(index);
                }
                let point = effect_point(ev.occurrence);
                let found = sample_of.get(&point)
                    .or_else(|| sample_of.get(&SegmentPoint::After(ev.occurrence.at)))
                    .or_else(|| sample_of.get(&SegmentPoint::Before(ev.occurrence.at)));
                let cleanup = if found.is_none() { cleanup_rows(ev.occurrence.at) } else { Vec::new() };
                let reason = match (places.is_empty(), found) {
                    (true, _) => Some("no displayed compiler place"),
                    (_, None) if cleanup.is_empty() => Some("no MIR sample at the occurrence"),
                    _ => None,
                };
                if let Some(reason) = reason {
                    coverage.unplaced.push(Unplaced { kind, row: row.line, place: raw_names(ev), reason });
                    continue;
                }
                let (hir, ancestors) = label_of(ev.display_location);
                let sample_row = |s: &Sample| match s.boundary {
                    LegBoundary::ArmEntry(arm) => arm_entry_row(tcx, arm).filter(|r| *r <= s.row).unwrap_or(s.row),
                    _ => s.row,
                };
                let drawn_row = found.map_or_else(|| cleanup.first().copied().unwrap_or(row.line), |found| sample_row(&samples[found[0]]));
                for (place, role) in roles(facts, ev) {
                    push_effect(&mut effects, ModelEffect { place, kind: role, row: drawn_row, hir: hir.clone(), ancestors: ancestors.clone() });
                }
                let Some(found) = found else {
                    coverage.placed += 1;
                    // An unsampled destructor keeps its exact occurrence in
                    // DropFacts. The named-drop pass states it at that exit;
                    // a row-only cleanup effect invents an unconditional drop.
                    // (So does a temporary's run on one exit's edge into a
                    // drop block several exits share: its exit states it.)
                    if matches!(ev.fact, Fact::Drop { .. }) || matches!(ev.fact, Fact::TempDrop { .. }) && ev.occurrence.exit.is_some() { continue; }
                    // (t5b, K30: so does a loan's end at a destructor that
                    // only exits run, in a drop block several exits share,
                    // `if c { return } else { return }` with a holder that
                    // needs drop: each exit's drop of the holder is stated
                    // at that exit, the end with it. A row-only end there
                    // is a stray "a borrow ends" mark below code that
                    // never gets there.)
                    let exits_only = |at: rustc_middle::mir::Location| {
                        let drops: Vec<&Ev> = facts.rows.iter().flat_map(|r| &r.facts)
                            .filter(|e| matches!(e.fact, Fact::Drop { .. }) && e.occurrence.at == at && e.drop_route != DropRoute::Unwind).collect();
                        !drops.is_empty() && drops.iter().all(|e| e.occurrence.exit.is_some())
                    };
                    if matches!(ev.fact, Fact::BorrowEnd { .. } | Fact::HoldEnd { .. }) && ev.occurrence.exit.is_none() && exits_only(ev.occurrence.at) { continue; }
                    for place in &places {
                        extra.entry(place.clone()).or_default().extend(cleanup.iter().map(|&r| (r, kind, "cleanup", Some(EffectIx(id as u32)))));
                    }
                    continue;
                };
                coverage.placed += 1;
                // The local of the fact's own path, for the place that is that
                // path's column (same-name bindings are different places).
                let path_column = match &ev.fact {
                    Fact::Init { .. } | Fact::Move { .. } | Fact::Copy { .. }
                    | Fact::Drop { .. } | Fact::ScopeEnd { .. } => ev.place.as_ref().and_then(|p| facts.drawn_column(p)).map(|c| c.name.clone())
                        .or_else(|| ev.changed_local().and_then(|l| facts.bindings.locals.get(&l).cloned())),
                    _ => None,
                };
                // A struct's drop ends its field columns too: a field that
                // needs drop is dropped with it, any other goes out of scope
                // (only where the field still holds a value: the selection
                // rule needs a change or a value).
                let field_ends: Vec<(String, EffectKind)> = match (&ev.fact, &path_column) {
                    // (A whole move moves its fields with it: `r` returned
                    // takes `r.0` and `r.1` along.)
                    (Fact::Move { path, .. }, Some(parent)) if path.trim_start_matches('*') == parent => {
                        let prefix = format!("{parent}.");
                        facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.changed_local())
                            .map(|c| (c.name.clone(), EffectKind::Move)).collect()
                    }
                    // (A new whole value gives its fields new values: the
                    // table's field cells don't take it, `p.taken = Guard(…)`
                    // leaves `p.taken.0` moved there; `reinit_fields` sets
                    // them.)
                    (Fact::Init { path, .. }, Some(parent)) if path.trim_start_matches('*') == parent => {
                        let prefix = format!("{parent}.");
                        facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.changed_local())
                            .map(|c| (c.name.clone(), EffectKind::Init)).collect()
                    }
                    // (A replacement's drop of the old value, `*b = (…)`,
                    // ends nothing: a field with no drop glue is just
                    // overwritten, and the new value's init gives it its own.)
                    (Fact::Drop { at_reassign, .. }, Some(parent)) => {
                        let prefix = format!("{parent}.");
                        facts.columns.iter().filter(|c| c.name.starts_with(&prefix) && Some(c.local) == ev.changed_local())
                            .filter(|c| !*at_reassign || c.needs_drop)
                            .map(|c| (c.name.clone(), if c.needs_drop { EffectKind::Drop } else { EffectKind::StorageDead })).collect()
                    }
                    _ => Vec::new(),
                };
                for &index in found {
                    if matches!(ev.fact, Fact::Init { reassign: true, .. }) {
                        let at = ev.occurrence.at;
                        let data = &body[at.block];
                        let destination = match data.statements.get(at.statement_index).map(|s| &s.kind) {
                            Some(StatementKind::Assign(assign)) => Some(assign.0),
                            None => match &data.terminator().kind {
                                TerminatorKind::Call { destination, .. } => Some(*destination),
                                _ => None,
                            },
                            _ => None,
                        };
                        if let Some(destination) = destination {
                            // (A store into a part leaves the rest of the place
                            // as it was: the place itself isn't reassigned.)
                            if !destination.projection.is_empty() {
                                if let (Some(root), Some((part, true))) = (facts.bindings.locals.get(&destination.local),
                                    resolved_place_label(tcx, body, facts, destination)) {
                                    ctx.part_assignments.entry(index).or_default().insert(root.clone(), part);
                                }
                            }
                            let assigned = ctx.reassignments.entry(index).or_default();
                            if destination.projection.is_empty() {
                                assigned.extend(facts.bindings.locals.get(&destination.local).cloned());
                            }
                            let slot = PlaceId::new(tcx, destination);
                            // Replacing an aggregate assigns its owned fields too,
                            // but does not write through a pointer or prove a variant.
                            assigned.extend(facts.projected_columns.iter()
                                .filter(|(part, _)| slot.contains(part)
                                    && part.projection[slot.projection.len()..].iter().all(|step| matches!(step,
                                        super::schema::EndProjection::Field(_) | super::schema::EndProjection::Index(_)
                                        | super::schema::EndProjection::ConstantIndex { .. })))
                                .map(|(_, column)| column.clone()));
                        }
                    }
                    if let Fact::Drop { how, at_reassign, .. } = &ev.fact {
                        for place in &places {
                            ctx.drops.entry(index).or_default().push((place.clone(), ev.changed_local(),
                                DropEffect { how: *how, at_reassign: *at_reassign,
                                    flag: facts.drop_flags.contains(&ev.location)
                                        || facts.drop_part_flags.contains(&(ev.location, place.clone())),
                                    occurrence: ev.occurrence, place: ev.place.clone(), route: ev.drop_route }));
                        }
                    }
                    for place in &places {
                        let local = ev.changed_local().filter(|_| path_column.as_ref() == Some(place));
                        by_sample.entry(index).or_default().push((place.clone(), kind, local));
                        ctx.sample_ids.entry(index).or_default().push((place.clone(), local, id));
                    }
                    for (field, end) in &field_ends {
                        if *end == EffectKind::Drop {
                            if let Fact::Drop { how, at_reassign, .. } = &ev.fact {
                                ctx.drops.entry(index).or_default().push((field.clone(), ev.changed_local(),
                                    DropEffect { how: *how, at_reassign: *at_reassign,
                                        flag: facts.drop_flags.contains(&ev.location)
                                            || facts.drop_part_flags.contains(&(ev.location, field.clone())),
                                        occurrence: ev.occurrence, place: ev.place.clone(), route: ev.drop_route }));
                            }
                        }
                        by_sample.entry(index).or_default().push((field.clone(), *end, ev.changed_local()));
                        // (The field's end is its parent's effect: one identity.)
                        ctx.sample_ids.entry(index).or_default().push((field.clone(), ev.changed_local(), id));
                        inherited_ends.insert((index, field.clone()));
                        if *end == EffectKind::Init { reinit_fields.insert((index, field.clone())); }
                    }
                }
                let row = samples[found[0]].row;
                let end = release_ends::resolve(tcx, body, bwf, facts, table, function, ev,
                    found[0], row, &mut end_liveness, &runs, &sample_of, continued, &flow).map(|end| {
                        let index = end_occurrences.len();
                        end_occurrences.push(EndOccurrence { columns: places.clone(), effect: Some(EffectIx(id as u32)), ..end });
                        index
                    });
                // The same occurrence drawn at another sample (a loop's exit is
                // sampled at its head and at its closing row): an end record of
                // its own there, resolved on that mark. The arrow stays with
                // the first.
                if end.is_some() {
                    for &other in &found[1..] {
                        if let Some(more) = release_ends::resolve(tcx, body, bwf, facts, table, function, ev,
                            other, samples[other].row, &mut end_liveness, &runs, &sample_of, continued, &flow) {
                            end_occurrences.push(EndOccurrence { columns: places.clone(), effect: Some(EffectIx(id as u32)), ..more });
                        }
                    }

                }
                // R6 (lfP): a loan stored into one drawn field of the holder,
                // `p = P { a: &z, b: &z }`, is released by that field, p.a
                // and p.b each with an arrow of its own, never by the whole
                // p for both (D23: the place that keeps the reference).
                let field_holder = |place: &EndPlace| -> Option<PlaceId> {
                    let Fact::BorrowEnd { loan, .. } = &ev.fact else { return None };
                    let info = facts.loans.iter().find(|i| i.loan == *loan)?;
                    let [store] = info.holder_stores.as_slice() else { return None };
                    (store.complete && store.place.local == place.local
                        && store.place.projection.len() > place.projection.len()
                        && store.place.projection.starts_with(&place.projection)
                        && store.place.projection.iter().all(|p| matches!(p, EndProjection::Field(_)))
                        && facts.columns.iter().any(|c| c.place == store.place.id())
                        // (Nothing else writes the field, or the whole value,
                        // after the store: the field still holds the loan.)
                        && !assigned_between(body, Local::from_usize(place.local), store.occurrence.at, ev.occurrence.at)
                        && !body.basic_blocks.iter_enumerated().any(|(bb, data)| data.statements.iter().enumerate().any(|(i, st)|
                            rustc_middle::mir::Location { block: bb, statement_index: i } != store.occurrence.at
                            && matches!(&st.kind, StatementKind::Assign(a) if a.0.local.index() == store.place.local
                                && !a.0.projection.is_empty() && PlaceId::new(tcx, a.0).projection.starts_with(&store.place.projection)))))
                        .then(|| store.place.id())
                };
                let holder = || end.and_then(|i| match &end_occurrences[i].endpoint {
                    EndEndpoint::Holder(place) => Some(Endpoint::Place(field_holder(place).unwrap_or_else(|| place.id()))),
                    EndEndpoint::LenderOnly => None,
                });
                let lender = |loan| facts.loans.iter().find(|info| info.loan == loan)
                    .and_then(|info| release_lender(tcx, body, bwf, facts, info, ev.occurrence.at).map(|l| match l {
                        // R6 (lfP): a reborrow of what a reference points to,
                        // `*returned` with `returned = &q`, is a loan of that
                        // column's place: its release goes to the root lender
                        // column, when the reference's own loan of it ends
                        // here too (else the root stays restricted by it, and
                        // the reborrow's end is "the data behind returned").
                        Lender::Deref(through) => info.lender_local
                            .filter(|_| borrowed_place(tcx, body, bwf, info).is_some_and(|p| p.projection.as_slice() == [ProjectionElem::Deref]))
                            .zip(info.issue)
                            .and_then(|(local, issue)| argument_referent(tcx, body, &flow, Place::from(local), issue)
                                .filter(|p| p.projection.is_empty())
                                // (Or the reference a call returned into an
                                // immutable binding, whose return lender the
                                // callee's body proves: `returned = just_return(.., &q)`.)
                                .or_else(|| (body.local_decls[local].mutability == rustc_middle::mir::Mutability::Not).then(|| facts.call_relationships.calls.iter()
                                    .find(|c| c.holders.as_ref().and_then(|h| h.result.as_ref())
                                        .is_some_and(|r| r.destination.local == local.index() && r.destination.projection.is_empty())))
                                    .flatten().and_then(|c| c.return_lender.as_ref())
                                    .filter(|l| l.projection.is_empty())
                                    .map(|l| Place::from(Local::from_usize(l.local))))
                                // (`*returned` is q's place itself: the same type,
                                // not a view of q's data, `*first3: str` of a String.)
                                .filter(|p| tcx.erase_and_anonymize_regions(p.ty(body, tcx).ty)
                                    == tcx.erase_and_anonymize_regions(tcx.mk_place_deref(Place::from(local)).ty(body, tcx).ty)))
                            .filter(|p| p.projection.is_empty())
                            .filter(|p| info.made_through.iter().any(|m| facts.loans.iter().any(|o| o.loan == *m
                                && o.lender_local == Some(p.local) && o.end_lines.contains(&row))))
                            .filter(|p| facts.bindings.locals.contains_key(&p.local))
                            .map(|p| Endpoint::Place(PlaceId::new(tcx, p)))
                            .map_or(Lender::Deref(through), Lender::Column),
                        l => l,
                    }));
                let dest_endpoint = |dest: &super::schema::FactDest| -> Endpoint {
                    match dest {
                        super::schema::FactDest::Place(p) | super::schema::FactDest::ClosurePlace(p) => Endpoint::Place(p.clone()),
                        super::schema::FactDest::Temporary(p) => Endpoint::Temporary(p.clone()),
                        super::schema::FactDest::Call(at) => call_endpoint(*at),
                        super::schema::FactDest::ClosureCall(at) => Endpoint::ClosureCall(*at),
                        super::schema::FactDest::Macro(at) => Endpoint::CallSite(*macro_site_at.get(at).unwrap_or(at)),
                        super::schema::FactDest::Return => Endpoint::Caller,
                        super::schema::FactDest::Scrutinee(kind) => Endpoint::Scrutinee(*kind),
                        super::schema::FactDest::Operand(at) => Endpoint::Operand(*at),
                    }
                };
                let place_endpoint = |place: &PlaceId| -> Endpoint {
                    if let Some(&def) = statics.get(&place.local) {
                        Endpoint::Static(def)
                    } else if facts.bindings.locals.contains_key(&place.local) || facts.column(place).is_some() {
                        Endpoint::Place(place.clone())
                    } else {
                        Endpoint::Temporary(place.clone())
                    }
                };
                let transfer = || -> Option<(Endpoint, Endpoint)> {
                    match &ev.fact {
                        Fact::Move { .. } | Fact::Copy { .. } => {
                            let from = place_endpoint(ev.place.as_ref()?);
                            let to = dest_endpoint(ev.dest.as_ref()?);
                            Some((from, to))
                        }
                        Fact::Borrow { loan, .. } => {
                            let from = facts.loans.iter().find(|info| info.loan == *loan)
                                .and_then(|info| borrowed_place(tcx, body, bwf, info).map(|bp| {
                                    let written = super::place_wording::coerced_from(tcx, body, bp)
                                        .filter(|_| spelling.is_deref_coercion(body, ev.occurrence.at)).unwrap_or(bp);
                                    let pid = PlaceId::new(tcx, written);
                                    if facts.bindings.locals.contains_key(&pid.local) || facts.column(&pid).is_some() {
                                        Endpoint::Place(pid)
                                    } else {
                                        place_endpoint(&PlaceId::new(tcx, bp))
                                    }
                                }))
                                .or_else(|| ev.place.as_ref().map(&place_endpoint))?;
                            let to = if ev.loan_holders.len() == 1 {
                                Endpoint::Place(ev.loan_holders.iter().next().unwrap().clone())
                            } else if ev.loan_holders.len() > 1 {
                                let initial = facts.loans.iter().find(|info| info.loan == *loan)
                                    .and_then(|info| info.initial_holder.as_ref());
                                let mut hs: Vec<PlaceId> = Vec::with_capacity(ev.loan_holders.len());
                                if let Some(init) = initial.filter(|p| ev.loan_holders.contains(*p)) {
                                    hs.push(init.clone());
                                }
                                for p in &ev.loan_holders {
                                    if !hs.contains(p) { hs.push(p.clone()); }
                                }
                                Endpoint::Holders(hs)
                            } else {
                                dest_endpoint(ev.dest.as_ref()?)
                            };
                            Some((from, to))
                        }
                        _ => None,
                    }
                };
                if let Some(mut a) = arrow(&ev.fact, row, transfer, holder, lender).filter(|_| runs.contains(&ev.occurrence.at.block)) {
                    // (A borrow whose reference is stored through another
                    // reference into a column's data, `*refs.get_mut(0).unwrap()
                    // = &t1`: that column holds it.)
                    if let (Fact::Borrow { loan, .. }, Arrow::Borrow { holder, .. }) = (&ev.fact, &mut a) {
                        if matches!(holder, Endpoint::Temporary(_)) {
                            if let Some((column, target)) = facts.loans.iter().find(|l| l.loan == *loan)
                                .and_then(|l| stored_through_reference(tcx, body, facts, &flow, l.issue?, l.lender_local)) {
                                *holder = Endpoint::Place(column);
                                stored_through.insert(*loan, target);
                            }
                        }
                    }
                    // (A loan lent again where this path joins one that still
                    // carries it: its end is stated on the lender's and holder's
                    // marks, with the join, not by a release arrow to the lender.)
                    if end.is_some_and(|i| !matches!(end_occurrences[i].reason, EndReason::LoanEnds) || !end_occurrences[i].rejoins.is_empty()) {
                        if let Arrow::Release { lender, .. } = &mut a { *lender = None; }
                    }
                    // T3: a Borrow statement whose MIR LHS is directly `_0`
                    // (`_0 = &(*_1)` in `fn downgrade(s: &mut i32) -> &i32 { s }`)
                    // returns that reborrow to the caller even when `Fact::Borrow`
                    // named another holder.
                    let assigns_return = body.basic_blocks.get(ev.occurrence.at.block)
                        .and_then(|d| d.statements.get(ev.occurrence.at.statement_index))
                        .is_some_and(|st| matches!(&st.kind, StatementKind::Assign(asg) if asg.0.local == rustc_middle::mir::RETURN_PLACE));
                    let mut forced_transfer = None;
                    if let (Fact::Borrow { kind, .. }, true) = (&ev.fact, assigns_return && !return_is_unit) {
                        if let Arrow::Borrow { lender, row, .. } = a {
                            a = Arrow::Return { from: lender, row };
                            forced_transfer = Some(if *kind == FactBorrowKind::Mut { "mut" } else { "shared" });
                        }
                    }
                    // T2 + projected loans through `&mut`: resolve projected
                    // sources (`(opt as Some).0`, `br[_]`, `(*o).0`, `(*self).other`)
                    // to their base column using exact MIR `Place` lookup; the
                    // `ArrowRecord` keeps `place_label` and `projected = true`.
                    let resolved_source = match &ev.fact {
                        Fact::Move { .. } | Fact::Copy { .. } => fact_transfer(tcx, body, ev)
                            .and_then(|(p, _)| facts.column(&PlaceId::new(tcx, p)).map(|c| c.place.clone()))
                            .or_else(|| ev.changed_local().filter(|l| facts.bindings.locals.contains_key(l)).map(PlaceId::local)),
                        Fact::Borrow { loan, .. } => facts.loans.iter().find(|info| info.loan == *loan)
                            .and_then(|info| borrowed_place(tcx, body, bwf, info)
                                .and_then(|p| facts.column(&PlaceId::new(tcx, p)).map(|c| c.place.clone()))
                                .or_else(|| info.lender_place.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone()))),
                        _ => None,
                    };
                    if let Some(base_col) = resolved_source {
                        match &mut a {
                            Arrow::Move { from, .. } | Arrow::Copy { from, .. } | Arrow::Return { from, .. }
                                if !from.is_call() && !from.place().is_some_and(|p| facts.columns.iter().any(|c| c.place == *p)) =>
                            {
                                *from = Endpoint::Place(base_col);
                            }
                            Arrow::Borrow { lender, .. }
                                if !lender.is_call() && !lender.place().is_some_and(|p| facts.columns.iter().any(|c| c.place == *p)) =>
                            {
                                *lender = Endpoint::Place(base_col);
                            }
                            _ => {}
                        }
                    }
                    let edge = ev.occurrence.successor.map(|to| MirEdge { from: ev.occurrence.at, to });
                    let mut rec = record(&a, Some(ev.occurrence.at), edge, forced_transfer);
                    rec.operand_of = staged_operand_call(body, facts, &flow, ev.occurrence.at);
                    let consumers: BTreeSet<_> = rec.operand_of.iter().filter_map(|(occurrence, _)| {
                        let TerminatorKind::Call { func, .. } = &body[occurrence.at.block].terminator().kind else { return None };
                        // Autoderef/index calls produce a staged operand. The
                        // argument store belongs to its eventual consuming call.
                        if matches!(call_protocol(tcx, func), Some("deref" | "index")) { return None; }
                        super::call_relationships::CallId::at(body, occurrence.at)
                    }).collect();
                    if consumers.len() == 1 { rec.consumer_id = consumers.first().copied(); }
                    if rec.consumer_id.is_none() && matches!(ev.fact, Fact::Borrow { .. }) {
                        rec.consumer_id = *borrow_consumers.entry(ev.occurrence.at).or_insert_with(|| {
                            // Follow the freshly issued reference through MIR
                            // staging and aggregates, stopping at named bindings
                            // and ordinary call results. Conditional operands can
                            // reach their consumer in another basic block.
                            let calls: BTreeSet<_> = facts.call_relationships.calls.iter().filter_map(|call| {
                                let at = call.location;
                                let TerminatorKind::Call { func, args, .. } = &body[at.block].terminator().kind else { return None };
                                if matches!(call_protocol(tcx, func), Some("deref" | "index")) { return None; }
                                args.iter().filter_map(|arg| arg.node.place())
                                    .any(|place| flow.flow.carries(place, at, ev.occurrence.at, flow.stop()))
                                    .then(|| super::call_relationships::CallId::at(body, at)).flatten()
                            }).collect();
                            (calls.len() == 1).then(|| *calls.first().unwrap())
                        });
                    }
                    if let Some(end) = end {
                        rec.ends.push(end);
                        rec.from_places = end_occurrences[end].holders.iter().filter_map(|h| facts.column(&h.place.id())).map(|c| c.place.clone()).collect();
                        rec.to_places = end_occurrences[end].borrowed.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone()).into_iter().collect();
                        release_samples.insert(arrow_records.len(), found[0]);
                        let sample = &samples[found[0]];
                        rec.release_leg = Some(leg_label(&sample.leg));
                        rec.release_condition = Some(release_condition(tcx, body, ev.occurrence.at, &sample.leg));
                        rec.release_holder_proven = end_occurrences[end].holders.iter().any(|h| h.live && h.proven);
                        rec.release_remaining = end_occurrences[end].remaining.iter().flatten().map(|l| l.loan).collect();
                    }
                    rec.effect = Some(ctx.ids[id].0.clone());
                    if matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. }) && fact_transfer(tcx, body, ev).is_none() {
                        if let Some(place) = &ev.place {
                            rec.source_place = Some(place.clone());
                            rec.from_places = source_place_columns(facts, place);
                            rec.from_columns = rec.from_places.iter().filter_map(|p| facts.column(p)).map(|c| c.name.clone()).collect();
                            rec.projected = !place.projection.is_empty();
                            rec.place_label = match &ev.fact { Fact::Move { path, .. } | Fact::Copy { path, .. } => Some(path.clone()), _ => None };
                        }
                    }
                    if let Some(destination) = &ev.destination {
                        rec.destination_place = Some(destination.clone());
                        rec.to_places = facts.drawn_column(destination).map(|c| c.place.clone()).into_iter().collect();
                    }
                    if let Some((place, transfer)) = fact_transfer(tcx, body, ev)
                        .filter(|_| matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. })) {
                        let resolved = resolved_place_label(tcx, body, facts, place);
                        rec.place = Some(format!("{place:?}"));
                        rec.source_place = Some(source_place(place, ev.occurrence.at));
                        rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                        rec.place_words = record_place_phrase(tcx, body, facts, place);
                        rec.payload_label = (ev.occurrence.at.statement_index < body[ev.occurrence.at.block].statements.len())
                            .then(|| payload_phrase(tcx, body, facts, place)).flatten();
                        rec.projected = resolved.is_some_and(|(_, proj)| proj);
                        rec.from_columns = source_columns(tcx, facts, place);
                        rec.from_places = source_column_places(tcx, facts, place);
                        rec.transfer = forced_transfer.unwrap_or(transfer);
                        if rec.transfer == "capture" { rec.capture_call = capture_call(body, facts, ev.occurrence.at); }
                        rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, place.ty(body, tcx).ty));
                        rec.copy_value = rec.value_type.map(|t| t.copy);
                    }
                    if let Fact::Borrow { loan, .. } | Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } = ev.fact {
                        rec.loan = Some(loan);
                        if matches!(ev.fact, Fact::Borrow { .. }) {
                            if let Some(info) = facts.loans.iter().find(|info| info.loan == loan) {
                                rec.place_words = info.reference_phrase.clone().or(rec.place_words);
                                rec.destination_place = info.initial_holder.clone().or(rec.destination_place);
                                rec.to_places = info.initial_holder.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone()).into_iter().collect();
                            }
                        }
                        rec.coercion_input = matches!(ev.fact, Fact::Borrow { .. }) && facts.loans.iter()
                            .find(|info| info.loan == loan).is_some_and(|info| info.reference_targets.values()
                                .any(|target| *target == super::ReferenceTarget::Coerced));
                        // (D36: `x = y;` of a shared reference: the copy the
                        // student wrote, where MIR reborrows `*y` at a coercion
                        // site. The holder keeps it whole, as a binding.)
                        if let (Fact::Borrow { .. }, Arrow::Borrow { holder, .. }) = (&ev.fact, &a) {
                            let x = holder.place().and_then(|hp| {
                                facts.loans.iter().find(|info| info.loan == loan).and_then(|info| info.holder_stores.iter()
                                    .find(|s| s.place.id() == *hp && s.place.projection.is_empty()
                                        && facts.bindings.locals.contains_key(&Local::from_usize(s.place.local))))
                                    .map(|s| Local::from_usize(s.place.local))
                            });
                            rec.copied_reference = spelling.implicit_shared_copy(tcx, body, ev.occurrence.at)
                                .filter(|y| Some(*y) != x)
                                .and_then(|y| Some((facts.bindings.locals.get(&y)?.clone(), y, x?)));
                        }
                    }
                    if matches!(a, Arrow::Return { .. }) && matches!(rec.transfer, "shared" | "mut") {
                        rec.copy_value = Some(true);
                        // (bkfix 11, D36: a whole shared reference returned as
                        // written, `largest`, where MIR reborrows `*largest`:
                        // the caller gets a copy of it.)
                        if rec.transfer == "shared" {
                            rec.copied_reference = spelling.implicit_shared_copy(tcx, body, ev.occurrence.at)
                                .and_then(|y| Some((facts.bindings.locals.get(&y)?.clone(), y, rustc_middle::mir::RETURN_PLACE)));
                        }
                    }
                    // (bk1 W4: a loan a `match`'s or `if let`'s scrutinee takes,
                    // `match &opt`: each arm binding that reborrows through it
                    // gets the borrow where it is bound, on its own arm.)
                    let scrutinee_lender = match (&ev.fact, &a) {
                        (Fact::Borrow { .. }, Arrow::Borrow { lender, holder: Endpoint::Scrutinee(_), .. }) => Some(lender.clone()),
                        _ => None,
                    };
                    let loan_kind = match &a { Arrow::Borrow { kind, .. } => *kind, _ => "shared" };
                    arrow_records.push(rec);
                    record_locs.push(Some(ev.occurrence.at));
                    arrows.push(a);
                    if let (Some(lender), Fact::Borrow { loan, .. }) = (scrutinee_lender, &ev.fact) {
                        // (The scrutinee's reference, the issue's own place, and
                        // each binding store that reborrows through it.)
                        let scrutinee = body[ev.occurrence.at.block].statements.get(ev.occurrence.at.statement_index).and_then(|st| match &st.kind {
                            StatementKind::Assign(asg) if matches!(asg.1, Rvalue::Ref(..)) => asg.0.as_local(),
                            _ => None,
                        });
                        let stores: Vec<(rustc_middle::mir::Location, Local)> = scrutinee.into_iter().flat_map(|tmp| body.basic_blocks.iter_enumerated()
                            .filter(|(bb, data)| !data.is_cleanup && runs.contains(bb))
                            .flat_map(move |(block, data)| data.statements.iter().enumerate().filter_map(move |(statement_index, st)| match &st.kind {
                                StatementKind::Assign(asg) if matches!(&asg.1, Rvalue::Ref(_, _, p)
                                    if p.local == tmp && p.projection.first() == Some(&ProjectionElem::Deref)) =>
                                    asg.0.as_local().map(|l| (rustc_middle::mir::Location { block, statement_index }, l)),
                                _ => None,
                            }))).collect();
                        for (at, local) in stores {
                            if !facts.bindings.locals.contains_key(&local) { continue; }
                            let Some(&sample) = sample_of.get(&SegmentPoint::After(at)).and_then(|f| f.first()) else { continue };
                            let arrow = Arrow::Borrow { lender: lender.clone(), holder: Endpoint::Place(PlaceId::local(local)), kind: loan_kind, row: samples[sample].row };
                            if arrows.contains(&arrow) { continue; }
                            let mut rec = record(&arrow, Some(at), None, Some(if loan_kind == "mut" { "mut" } else { "shared" }));
                            rec.loan = Some(*loan);
                            rec.to_places = vec![PlaceId::local(local)];
                            rec.destination_place = Some(PlaceId::local(local));
                            rec.effect = Some(ctx.ids[id].0.clone());
                            arrow_records.push(rec);
                            record_locs.push(Some(at));
                            arrows.push(arrow);
                        }
                    }
                }
            }
        }
        // (bk1 lost arrows: a `for` loop over a collection it takes by value,
        // `for s in v`, gives its binding each element of `v` (the iterator
        // storage proves it, `transfers::collect`). The calls that carry it,
        // `into_iter` and `next`, are the desugaring's (D13), so no fact
        // arrow is drawn; the transfer the student wrote is drawn from the
        // collection's column, as a `for` over `&v` draws its borrow.)
        // (The loop iterators the elements are drawn from, by compiler place.)
        let mut element_sources: BTreeSet<PlaceId> = BTreeSet::new();
        for t in transfers.iter().filter(|t| matches!(t.how, "move" | "copy") && !t.staged && !t.reference) {
            let Some(iter) = facts.iterators.iter().find(|it| it.bindings.iter().any(|b|
                b.at == t.at && b.local == t.local && b.part.as_deref() == Some(""))) else { continue };
            let Some(head) = iter.head.as_ref().and_then(|head| facts.column(&head.place.id())) else { continue };
            if !runs.contains(&t.at.block) { continue; }
            let Some(&sample) = sample_of.get(&SegmentPoint::After(t.at)).and_then(|f| f.first()) else { continue };
            let row = samples[sample].row;
            // (The elements come out of the loop's iterator, which the
            // collection was moved into: where the iterator has a column,
            // the arrow leaves it, not the collection's column, which no
            // longer holds them. The record's source place is the
            // iterator's, which the renderer draws on its column.)
            let iterator = Some(PlaceId::local(iter.storage))
                .filter(|iterator| facts.temps.iter().any(|temp| temp.local == iterator.local && temp.has_cells())
                    && facts.temporary_places().contains(iterator));
            let from = iterator.as_ref().map_or_else(|| Endpoint::Place(head.place.clone()), |it| Endpoint::Temporary(it.clone()));
            let to_place = t.proof.store.as_ref().and_then(|p| facts.column(p)).map(|c| c.place.clone())
                .unwrap_or_else(|| PlaceId::local(t.local));
            let to = Endpoint::Place(to_place);
            let arrow = if t.how == "copy" { Arrow::Copy { from: from.clone(), to: to.clone(), row } }
                else { Arrow::Move { from: from.clone(), to: to.clone(), row } };
            if arrows.iter().any(|a| matches!(a, Arrow::Move { to: existing, row: r, .. } | Arrow::Copy { to: existing, row: r, .. } if *existing == to && *r == row)) { continue; }
            let mut rec = record(&arrow, Some(t.at), None, Some(t.how));
            rec.projected = true;
            rec.payload_label = Some(t.source_phrase.clone());
            match iterator {
                Some(iterator) => {
                    element_sources.insert(iterator.clone());
                    rec.from_places = vec![iterator.clone()];
                    rec.source_place = Some(iterator);
                }
                None => {
                    rec.from_places = vec![head.place.clone()];
                    rec.from_columns = vec![head.name.clone()];
                },
            }
            arrow_records.push(rec);
            record_locs.push(Some(t.at));
            arrows.push(arrow);
        }
        // A transferred projected operand acts on its actual source column
        // even when its exact subplace has no column. This explanatory effect
        // does not turn a field transfer into a whole-owner move. Attach by
        // occurrence, so two field reads on one row both survive.
        for transfer in transfers.iter().filter(|t| t.source_side) {
            if let Some(found) = sample_of.get(&SegmentPoint::After(transfer.at)) {
                let kind = EffectKind::ValueTransfer;
                for &index in found {
                    // An existing effect already supplies the boundary. In
                    // particular, keep terminal moves as moves: an extra
                    // explanatory effect would make the renderer treat them
                    // as continuing through a branch join.
                    if by_sample.get(&index).into_iter().flatten().any(|(column, effect, local)|
                        column == &transfer.column && local.is_none_or(|l| l == transfer.local)
                            && !matches!(effect, EffectKind::StorageDead | EffectKind::ScopeEnd)) { continue; }
                    by_sample.entry(index).or_default().push((transfer.column.clone(), kind, Some(transfer.local)));
                }
            }
        }
        // A column's storage ending is an effect on it too (`StorageDead`,
        // which the facts list only when drop glue runs).
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            for (statement_index, stmt) in data.statements.iter().enumerate() {
                let StatementKind::StorageDead(local) = stmt.kind else { continue };
                let Some(name) = facts.bindings.locals.get(&local) else { continue };
                let at = rustc_middle::mir::Location { block, statement_index };
                coverage.effects += 1;
                // D9: a storage end ends a Copy value's or a reference's
                // line on the line the compiler ends its storage, with no
                // drop (a needs-drop value's Drop is its own fact).
                let (hir, ancestors) = label_of(at);
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "ScopeEnd", row: line_of(stmt.source_info.span), hir, ancestors });
                let cleanup = cleanup_rows(at);
                if sample_of.get(&SegmentPoint::Before(at)).is_none() && !cleanup.is_empty() {
                    coverage.placed += 1;
                    // (Task C: a storage end with no sample has its `EffectId`
                    // too, so the cleanup site shown on its scope's rows names
                    // the MIR statement it stands for, and which exit runs it.)
                    let id = ctx.ids.len();
                    let edge = if runs.contains(&block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
                    ctx.ids.push((EffectId { body: body_id.clone(), occurrence: Occurrence { at, exit: None, successor: None },
                        slot: EffectSlot::Place(PlaceId { local, projection: Vec::new() }), role: EffectKind::StorageDead },
                        edge, (rpo_of(block), statement_index, 0)));
                    extra.entry(name.clone()).or_default().extend(cleanup.iter().map(|&r| (r, EffectKind::StorageDead, "cleanup", Some(EffectIx(id as u32)))));
                    continue;
                }
                match sample_of.get(&SegmentPoint::Before(at)) {
                    Some(found) => {
                        coverage.placed += 1;
                        let id = ctx.ids.len();
                        let edge = if runs.contains(&block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
                        ctx.ids.push((EffectId { body: body_id.clone(), occurrence: Occurrence { at, exit: None, successor: None },
                            slot: EffectSlot::Place(PlaceId { local, projection: Vec::new() }), role: EffectKind::StorageDead },
                            edge, (rpo_of(block), statement_index, 0)));
                        // (The storage of the local's field columns ends
                        // with it: `copy.0` ends where `copy` does.)
                        let prefix = format!("{name}.");
                        let fields: Vec<String> = facts.columns.iter().filter(|c| c.local == local && c.name.starts_with(&prefix))
                            .map(|c| c.name.clone()).collect();
                        for &index in found {
                            by_sample.entry(index).or_default().push((name.clone(), EffectKind::StorageDead, Some(local)));
                            ctx.sample_ids.entry(index).or_default().push((name.clone(), Some(local), id));
                            for field in &fields {
                                ctx.sample_ids.entry(index).or_default().push((field.clone(), Some(local), id));
                                by_sample.entry(index).or_default().push((field.clone(), EffectKind::StorageDead, Some(local)));
                                inherited_ends.insert((index, field.clone()));
                            }
                        }
                    }
                    None => coverage.unplaced.push(Unplaced {
                        kind: EffectKind::StorageDead, row: 0, place: name.clone(), reason: "no MIR sample at the occurrence",
                    }),
                }
            }
        }
        // A temporary's own place (`BodyFacts::temporary_places`) gets its
        // value at its MIR assignment (`TempInfo::created_at`) and loses it,
        // or a part of it, at each move out (`TempInfo::moves`): effects of
        // their own, so its line runs from its creation to its drop.
        let temp_places = facts.temporary_places();
        let mut created_temps: BTreeSet<Local> = BTreeSet::new();
        for temp in facts.temps.iter().filter(|t| t.has_cells()) {
            let root = PlaceId { local: temp.local, projection: Vec::new() };
            if !temp_places.contains(&root) { continue; }
            let creations = temp.created_at.iter().map(|&at| (at, root.clone(), EffectKind::Init));
            // (A move of a part acts on the part's own place, where the model
            // has one, and on the temporary's.)
            let moves = temp.moves.iter().flat_map(|m| [Some(m.from.clone()).filter(|p| *p != root && temp_places.contains(p)), Some(root.clone())]
                .into_iter().flatten().map(move |place| (m.at, place, EffectKind::Move)));
            for (at, place, kind) in creations.chain(moves).collect::<Vec<_>>() {
                let name = synthetic_name(&place);
                coverage.effects += 1;
                let Some(found) = sample_of.get(&SegmentPoint::After(at)) else {
                    coverage.unplaced.push(Unplaced { kind, row: 0, place: name, reason: "no MIR sample at the occurrence" });
                    continue;
                };
                coverage.placed += 1;
                if kind == EffectKind::Init { created_temps.insert(temp.local); }
                let (hir, ancestors) = label_of(at);
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind: if kind == EffectKind::Init { "Init" } else { "Move" },
                    row: samples[found[0]].row, hir, ancestors });
                let id = ctx.ids.len();
                let edge = if runs.contains(&at.block) { EdgeKind::Runtime } else { EdgeKind::CheckedOnly };
                ctx.ids.push((EffectId { body: body_id.clone(), occurrence: Occurrence { at, exit: None, successor: None },
                    slot: EffectSlot::Place(place.clone()), role: kind }, edge, (rpo_of(at.block), at.statement_index, 0)));
                for &index in found {
                    by_sample.entry(index).or_default().push((name.clone(), kind, Some(temp.local)));
                    ctx.sample_ids.entry(index).or_default().push((name.clone(), Some(temp.local), id));
                }
            }
        }
        // Explicit writes from `facts.writes`, plus MIR indirect writes
        // through `&mut` references, carried into the model.
        let mut writes: Vec<ModelWrite> = Vec::new();
        let mut owner_writes: Vec<OwnerWrite> = Vec::new();
        let mut payload_borrows = Vec::new();
        for group in facts.writes.values() {
            for w in group {
                if !w.runs { continue; }
                writes.push(ModelWrite {
                    row: w.row,
                    at: w.at,
                    dest: w.dest.as_ref().map(|d| d.name.clone()),
                    through_ref: None,
                    written_targets: Vec::new(),
                    copy: w.copy,
                    direct: w.direct,
                    replacing_how: w.replacing.as_ref().map(|r| r.how),
                });
            }
        }
        // Stores and call returns, by location (the receipt rule), and the
        // places each call's operands name (arrow endpoints at calls).
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            for (statement_index, stmt) in data.statements.iter().enumerate() {
                let StatementKind::Assign(assign) = &stmt.kind else { continue };
                let at = rustc_middle::mir::Location { block, statement_index };
                ctx.writes.entry(at).or_default().insert(assign.0.local);
                if runs.contains(&block) {
                    if let Rvalue::Ref(_, kind, source) = assign.1 {
                        if !matches!(kind, rustc_middle::mir::BorrowKind::Fake(_)) {
                            if let Some((column, label_phrase)) = column_of_place(tcx, facts, assign.0)
                                .zip(payload_phrase(tcx, body, facts, source))
                            {
                                payload_borrows.push(PayloadBorrow {
                                    at: at, column, label: label_phrase,
                                    mutable: matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }),
                                });
                            }
                        }
                    }
                }
                // Every operand and store of a drawn place is an effect on
                // its column (round C1): the facts record some of these only
                // for whole named places.
                let row = sample_of.get(&SegmentPoint::After(at)).map(|found| samples[found[0]].row)
                    .unwrap_or_else(|| line_of(stmt.source_info.span));
                let mut found: Vec<(String, &'static str)> = Vec::new();
                for (place, kind) in statement_effects(&assign.1) {
                    found.extend(place_columns(tcx, facts, &synthetic_locals, &statics, place).into_iter().map(|c| (c, kind)));
                }
                let lhs = assign.0;
                if let Some(&def) = statics.get(&lhs.local).filter(|_| !lhs.projection.is_empty()) {
                    // A store into a static (`unsafe { COUNT = 1 }`).
                    found.push((tcx.def_path_str(def), "Init"));
                } else if lhs.projection.first() == Some(&ProjectionElem::Deref) && body.local_decls[lhs.local].ty.is_ref() {
                    // A store through a reference changes what it borrows.
                    let targets = written_through(facts, lhs.local);
                    found.extend(targets.iter().cloned().map(|c| (c, "Init")));
                    if runs.contains(&block) {
                        if let Some(ref_col) = facts.bindings.locals.get(&lhs.local).cloned() {
                            let is_copy = super::semantics::ValueType::of(tcx, typing_env, lhs.ty(body, tcx).ty).copy;
                            writes.push(ModelWrite {
                                row,
                                at: at,
                                dest: resolved_place_label(tcx, body, facts, lhs).map(|(l, _)| l),
                                through_ref: Some(ref_col),
                                written_targets: targets,
                                copy: is_copy,
                                direct: false,
                                replacing_how: None,
                            });
                        } else if let Some(w) = owner_write(tcx, body, facts, &flow, lhs, at, row) {
                            found.extend(w.columns.iter().cloned().map(|c| (c, "Init")));
                            owner_writes.push(w);
                        }
                    }
                } else {
                    found.extend(place_columns(tcx, facts, &synthetic_locals, &statics, lhs).into_iter().map(|c| (c, "Init")));
                }
                // Aggregate staging transfers have MIR identities even when
                // their temporary has no column. Record each operand separately;
                // the renderer can use a drawn temporary or the consuming mark.
                if runs.contains(&block) {
                    let operands: Vec<_> = match &assign.1 {
                        Rvalue::Use(op) => vec![(op, lhs)],
                        Rvalue::Aggregate(kind, ops) if matches!(**kind, rustc_middle::mir::AggregateKind::Tuple)
                            || matches!(**kind, rustc_middle::mir::AggregateKind::Adt(def, ..) if tcx.adt_def(def).is_struct()) =>
                            ops.iter().enumerate().map(|(i, op)| (op, tcx.mk_place_field(lhs, i.into(), op.ty(body, tcx)))).collect(),
                        _ => Vec::new(),
                    };
                    for (op, dest) in operands {
                        let Some(source) = op.place() else { continue };
                        let source_temp = facts.temporary(source.local).filter(|t| t.has_cells());
                        let dest_temp = facts.temporary(dest.local).filter(|t| t.has_cells());
                        let value_type = super::semantics::ValueType::of(tcx, typing_env, source.ty(body, tcx).ty);
                        let copy = value_type.copy;
                        let traced = traced_call(tcx, body, facts, &flow, source, at, None);
                        // The result-transfer source below already follows
                        // operands that reach a binding/call. This source fills
                        // the remaining aggregate storage (including discarded
                        // fields), not another route to the same consumer.
                        let incoming = dest_temp.is_some() && !dest.projection.is_empty()
                            && traced.as_ref().is_some_and(|c| facts.value_flow.call_result_destinations(c.at).is_empty());
                        let outgoing = source_temp.is_some() && !source.projection.is_empty()
                            && (traced.is_none() || matches!(assign.1, Rvalue::Aggregate(..)))
                            && facts.column(&PlaceId::new(tcx, dest)).is_some();
                        if !incoming && !outgoing { continue; }
                        let from = if incoming || outgoing && traced.is_some() { call_endpoint(traced.as_ref().unwrap().at) }
                            else { Endpoint::Temporary(PlaceId::new(tcx, Place::from(source.local))) };
                        let to = facts.column(&PlaceId::new(tcx, dest)).map(|c| Endpoint::Place(c.place.clone()))
                            .unwrap_or_else(|| Endpoint::Temporary(PlaceId::new(tcx, Place::from(dest.local))));
                        // An existing fact transfer can name this temporary
                        // by its expression rather than its synthetic column.
                        // Its MIR occurrence and source place still identify
                        // the same operand; keep that record as the sole source.
                        // (The same destination column, by its compiler place.)
                        let dest_column = facts.column(&PlaceId::new(tcx, dest)).map(|c| &c.place);
                        if outgoing && arrow_records.iter().any(|r|
                            r.effect.as_ref().is_some_and(|e| e.occurrence.at == at)
                            && r.source_place.as_ref() == Some(&source_place(source, at))
                            && matches!(&r.arrow, Arrow::Move { .. } | Arrow::Copy { .. })
                            && r.to_places.iter().any(|p| Some(p) == dest_column)) {
                            continue;
                        }
                        let arrow = if copy { Arrow::Copy { from, to, row } } else { Arrow::Move { from, to, row } };
                        let mut rec = record(&arrow, Some(at), None, Some(if copy { "copy" } else { "move" }));
                        rec.source_place = Some(source_place(source, at));
                        rec.place = Some(format!("{source:?}"));
                        rec.value_type = Some(value_type);
                        rec.copy_value = Some(copy);
                        rec.projected = !source.projection.is_empty();
                        rec.destination_label = resolved_place_label(tcx, body, facts, dest).map(|p| place_wording::PlacePhrase::code(p.0));
                        if let Some(traced) = traced.filter(|_| incoming || outgoing) {
                            rec.from_call = Some(traced.callee.clone());
                            rec.call = Some(traced.callee);
                            rec.edge = Some(MirEdge { from: traced.at, to: traced.target.start_location() });
                            rec.from_protocol = traced.protocol;
                            rec.call_result = Some(traced.origin);
                            rec.destination_temp = incoming.then(|| PlaceId::new(tcx, dest));
                        }
                        if outgoing && copy {
                            found.push((synthetic_name(&PlaceId::new(tcx, Place::from(source.local))), "Copy"));
                        }
                        arrow_records.push(rec);
                        record_locs.push(Some(at));
                        arrows.push(arrow);
                    }
                }
                // T1d: pattern/field payload extracted from a temporary that
                // holds a call's result (`if let Some(s) = make().pop()`,
                // `if let Some(x) = o2.as_ref()`, `(_, n) = (z, make_q().name)`,
                // `if let [x, rest @ ..] = v.as_slice()`), with its exact part,
                // into a binding or (a part returned, `make().0`) to the caller.
                if runs.contains(&block) {
                    let to_caller = lhs.local == rustc_middle::mir::RETURN_PLACE;
                    let extracted = match &assign.1 {
                        Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p))
                            if !p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local) => Some((*p, None)),
                        // A reference to part of what a returned reference points to.
                        Rvalue::Ref(_, kind, p) if !matches!(kind, rustc_middle::mir::BorrowKind::Fake(_))
                            && p.projection.first() == Some(&ProjectionElem::Deref) && p.projection.len() > 1
                            && !facts.bindings.locals.contains_key(&p.local) =>
                            Some((*p, Some(if matches!(kind, rustc_middle::mir::BorrowKind::Mut { .. }) { "mut" } else { "shared" }))),
                        _ => None,
                    };
                    let traced = extracted.and_then(|(p, borrowed)| traced_call(tcx, body, facts, &flow, p, at, borrowed));
                    let extracted = extracted.map(|(p, _)| p);
                    let dest_ep = if to_caller { (!return_is_unit).then_some(Endpoint::Caller) }
                        else { facts.column(&PlaceId::new(tcx, lhs)).map(|c| Endpoint::Place(c.place.clone())) };
                    if let (Some(traced), Some(dest_ep)) = (traced, dest_ep) {
                        let TracedCall { at: call_at, callee, protocol: proto, target: target_bb, from_expansion: from_expn, origin } = traced;
                        if !(from_expn && !callee.ends_with('!')) {
                            // (The transported value's exact type: a formed
                            // reference, not the value it reads.)
                            let value_type = super::semantics::ValueType::of(tcx, typing_env, lhs.ty(body, tcx).ty);
                            let is_copy = origin.borrow.is_some() || value_type.copy;
                            let from_ep = call_endpoint(call_at);
                            let arrow = if to_caller {
                                Arrow::Return { from: from_ep, row }
                            } else if is_copy {
                                Arrow::Copy { from: from_ep, to: dest_ep, row }
                            } else {
                                Arrow::Move { from: from_ep, to: dest_ep, row }
                            };
                            let edge = Some(MirEdge { from: call_at, to: target_bb.start_location() });
                            let mut rec = record(&arrow, None, edge, Some(if is_copy { "copy" } else { "move" }));
                            rec.at = Some(at);
                            rec.destination_place = Some(PlaceId::new(tcx, lhs));
                            rec.to_places = facts.drawn_column(&PlaceId::new(tcx, lhs)).map(|c| c.place.clone()).into_iter().collect();
                            rec.call = Some(callee.clone());
                            rec.from_call = Some(callee);
                            rec.from_protocol = proto;
                            rec.protocol = proto;
                            rec.place = extracted.map(|p| format!("{p:?}"));
                            rec.source_place = extracted.map(|p| source_place(p, at));
                            rec.projected = !origin.projection.is_empty();
                            rec.copy_value = Some(is_copy);
                            rec.value_type = Some(value_type);
                            // (A reference result says what it points to only
                            // through an exact callee summary.)
                            rec.provenance_known = !lhs.ty(body, tcx).ty.is_ref() || facts.call_relationships.call(call_at).is_some_and(|c|
                                c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                    sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { within: false, .. }))));
                            // (The whole result, put in a temporary aggregate
                            // and taken out again, keeps its whole-result wording.)
                            rec.call_result = Some(origin).filter(|o| !o.projection.is_empty());
                            arrow_records.push(rec);
                            record_locs.push(Some(at));
                            arrows.push(arrow);
                        }
                    }
                }
                // T3: returns to the caller (`_0 = ...`) through reborrow
                // temporaries, aggregates, or exact callee summaries.
                if runs.contains(&block) && lhs.local == rustc_middle::mir::RETURN_PLACE && !return_is_unit {
                    for origin in return_sources(tcx, body, facts, &flow, &assign.1, at) {
                        let arrow = Arrow::Return { from: origin.from.clone(), row };
                        let already = arrows.iter().any(|existing| *existing == arrow);
                        if already {
                            // (The fact's own Return record may name no
                            // transported place; this operand's exact MIR type
                            // says whether the value is copied.)
                            for rec in arrow_records.iter_mut().filter(|r| r.arrow == arrow && r.value_type.is_none() && r.copy_value.is_none()) {
                                rec.value_type = origin.place.map(|p| super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                                rec.copy_value = origin.copy_value;
                            }
                            continue;
                        }
                        let mut rec = record(&arrow, None, None, Some(origin.transfer));
                        rec.at = Some(at);
                        rec.place = origin.place.map(|p| format!("{p:?}"));
                        rec.source_place = origin.place.map(|p| source_place(p, at));
                        rec.from_columns = origin.place.map_or_else(Vec::new, |p| source_columns(tcx, facts, p));
                        rec.from_places = origin.place.map_or_else(Vec::new, |p| source_column_places(tcx, facts, p));
                        rec.place_label = origin.place_label;
                        rec.place_words = origin.place_words;
                        rec.payload_label = origin.place.and_then(|p| payload_phrase(tcx, body, facts, p));
                        rec.projected = origin.projected;
                        rec.via = origin.via;
                        rec.copy_value = origin.copy_value;
                        rec.value_type = origin.place.map(|p| super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                        arrow_records.push(rec);
                        record_locs.push(Some(at));
                        arrows.push(arrow);
                    }
                }
                if found.is_empty() { continue; }
                let (hir, ancestors) = label_of(at);
                let index = ctx.records.len();
                ctx.records.push(EffectRec { kind: EffectKind::Init, places: found.iter().map(|(c, _)| c.clone()).collect(), loan: None });
                ctx.by_location.entry(at).or_default().push(index);
                for (place, kind) in found {
                    push_effect(&mut effects, ModelEffect { place, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
                }
            }
            let at = body.terminator_loc(block);
            let TerminatorKind::Call { func, args, destination, fn_span, target, .. } = &data.terminator().kind else { continue };
            ctx.writes.entry(at).or_default().insert(destination.local);
            let Some(callee) = callee_name(tcx, func, *fn_span).or_else(|| {
                let operand = func.place()?;
                let traced = flow.value(operand, at)?;
                let super::flow::Origin::Place(place) = traced.origin else { return None };
                resolved_place_label(tcx, body, facts, place).map(|(name, _)| name)
            }) else { continue };
            let row = facts.call_relationships.call(at).map(|call| call.row)
                .or_else(|| sample_of.get(&SegmentPoint::After(at)).map(|found| samples[found[0]].row))
                .unwrap_or_else(|| tcx.row_of(body.source_info(at).span.source_callsite()).0);
            let (hir, ancestors) = label_of(at);
            let to = call_endpoint(at);
            // (A call that never runs, reached only through an imaginary
            // edge, moves nothing at runtime: no arrows for it.)
            let call_runs = runs.contains(&block);
            let protocol = occurrence_protocol(tcx, body, at);
            let macro_internal = fn_span.from_expansion() && !callee.ends_with('!');
            let macro_made = is_macro_expansion(*fn_span) && !callee.ends_with('!');
            // M0: the call's occurrence (its normal return edge) and slots.
            let call_occurrence = Occurrence { at, exit: None, successor: target.map(|t| t.start_location()) };
            let call_effect = |slot: EffectSlot, role: EffectKind| EffectId { body: body_id.clone(), occurrence: call_occurrence, slot, role };
            for (operand, arg) in args.iter().enumerate() {
              // Part of another call's result passed here (`consume(pair().count)`):
              // the producer's exact typed projection, from the value-flow service.
              if call_runs && !macro_internal {
                if let Some(traced) = arg.node.place().and_then(|p| traced_call(tcx, body, facts, &flow, p, at, None))
                    .filter(|c| !c.origin.projection.is_empty() && !(c.from_expansion && !c.callee.ends_with('!')))
                    // A reborrow of the whole returned reference is the
                    // producer's result transfer below, not a second part
                    // transfer. The shared tracer proves this by call identity.
                    .filter(|c| !arg.node.place().is_some_and(|p|
                        flow.flow.contains_result(p, at, c.at, flow.stop()).is_some())) {
                    let value_type = super::semantics::ValueType::of(tcx, typing_env, arg.node.ty(body, tcx));
                    let is_copy = value_type.copy;
                    let from_traced = call_endpoint(traced.at);
                    let arrow = if is_copy { Arrow::Copy { from: from_traced, to: to.clone(), row } }
                        else { Arrow::Move { from: from_traced, to: to.clone(), row } };
                    let edge = Some(MirEdge { from: traced.at, to: traced.target.start_location() });
                    let mut rec = record(&arrow, None, edge, Some(if is_copy { "copy" } else { "move" }));
                    rec.at = Some(at);
                    rec.call = Some(callee.clone());
                    rec.from_call = Some(traced.callee);
                    rec.from_protocol = traced.protocol;
                    rec.protocol = protocol;
                    rec.consumer = Some(at);
                    rec.consumer_id = super::call_relationships::CallId::at(body, at);
                    rec.effect = Some(call_effect(EffectSlot::Operand(operand), if is_copy { EffectKind::Copy } else { EffectKind::Move }));
                    rec.projected = true;
                    rec.copy_value = Some(is_copy);
                    rec.value_type = Some(value_type);
                    rec.call_result = Some(traced.origin);
                    // Preserve a method's adjusted receiver after a trait
                    // deref. The deref's borrow is drawn on the guard, but
                    // the final method receives this projected pointee.
                    if operand == 0 && arg.node.ty(body, tcx).is_ref()
                        && func.const_fn_def().is_some_and(|(def, _)|
                            matches!(tcx.def_kind(def), rustc_hir::def::DefKind::AssocFn)
                                && tcx.associated_item(def).is_method())
                    {
                        rec.place_words = arg.node.place().and_then(|p|
                            deref_projection_phrase(tcx, body, facts, &flow, tcx.mk_place_deref(p), at));
                    }
                    arrow_records.push(rec);
                    record_locs.push(Some(at));
                    arrows.push(arrow);
                    continue;
                }
              }
              for (endpoint, name, how, alternative, origin, loan_at) in operand_names(tcx, body, facts, &flow, &arg.node, at) {
                // (bkfix 1: a reference a macro's expansion hands to its own
                // calls, `Argument::new_display(&*args.1)` for
                // `println!("{}", p.x(), p.y)`, refers to the place the macro
                // borrowed, `p.y`; MIR names it by the enclosing value, `p`,
                // whose own reference no argument is. Where that place's own
                // column has its hand-off to the call on the row, this one
                // is dropped below; a place with no hand-off of its own,
                // `self.data` through `self`, keeps it.)
                let alias = (fn_span.from_expansion() && callee.ends_with('!') && matches!(how, "Lend" | "LendMut"))
                    .then(|| origin.and_then(|p| facts.column(&PlaceId::new(tcx, p))).filter(|c| endpoint.place() != Some(&c.place))
                        .map(|c| c.place.clone())).flatten();
                // (The operand as MIR passes it: a temporary's defining
                // borrow or move names the projected place, `*b`, `v[_]`.)
                let passed = match &arg.node {
                    rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p) => Some(*p),
                    _ => None,
                };
                // Call-into-call arguments are emitted below from the producer
                // call via `value_flow.call_result_destinations` with exact
                // `from_call`, `from_protocol`, `edge` and producer `at`.
                let from_producer_call = passed.is_some_and(|p| p.projection.is_empty()
                    && !facts.bindings.locals.contains_key(&p.local)
                    && flow.value(p, at).is_some_and(|t| matches!(&t.origin,
                        super::flow::Origin::CallResult { projection, .. } if projection.is_empty())));
                if !from_producer_call {
                    let (arrow, kind) = match how {
                        "Move" => (Arrow::Move { from: endpoint.clone(), to: to.clone(), row }, "Move"),
                        "Copy" => (Arrow::Copy { from: endpoint.clone(), to: to.clone(), row }, "Copy"),
                        "LendMut" => (Arrow::Borrow { lender: endpoint.clone(), holder: to.clone(), kind: "mut", row }, "Lend"),
                        _ => (Arrow::Borrow { lender: endpoint.clone(), holder: to.clone(), kind: "shared", row }, "Lend"),
                    };
                    // (The temporary's reaching store, from the value-flow service.)
                    // (Through a temporary's own borrow, `&b` of a reborrow of
                    // `*b`: that borrow, `operand_names`.)
                    let defining = loan_at.or_else(|| passed.filter(|p| p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local))
                        .and_then(|p| flow.value(p, at)).and_then(|t| t.via.first().copied()))
                        .filter(|l| l.statement_index < body[l.block].statements.len());
                    let edge = target.map(|t| MirEdge { from: at, to: t.start_location() });
                    // (Its loan: the borrow its reaching store makes.)
                    let loans: BTreeSet<_> = defining.filter(|l| matches!(body[l.block].statements[l.statement_index].kind,
                        StatementKind::Assign(ref a) if matches!(a.1, Rvalue::Ref(..)))).into_iter()
                        .flat_map(|at| ctx.by_location.get(&at).into_iter().flatten())
                        .map(|&i| &ctx.records[i]).filter(|r| r.kind == EffectKind::Borrow)
                        .filter_map(|r| r.loan).collect();
                    let loan = (loans.len() == 1).then(|| *loans.first().unwrap());
                    let mut rec = record(&arrow, defining.or(Some(at)), edge, None);
                    rec.loan = loan;
                    rec.at = Some(at);
                    rec.call = Some(callee.clone());
                    rec.protocol = protocol;
                    rec.consumer = Some(at);
                    rec.consumer_id = super::call_relationships::CallId::at(body, at);
                    rec.effect = Some(call_effect(EffectSlot::Operand(operand), match kind { "Move" => EffectKind::Move, "Copy" => EffectKind::Copy, _ => EffectKind::Borrow }));
                    rec.alternative = alternative;
                    if defining.is_none() {
                        if let Some(p) = passed {
                            rec.place = Some(format!("{p:?}"));
                            rec.source_place = Some(source_place(p, at));
                            let resolved = resolved_place_label(tcx, body, facts, p);
                            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                            rec.place_words = record_place_phrase(tcx, body, facts, p);
                            rec.payload_label = payload_phrase(tcx, body, facts, p);
                            rec.projected = resolved.is_some_and(|(_, proj)| proj);
                            rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, p.ty(body, tcx).ty));
                            rec.copy_value = rec.value_type.map(|t| t.copy);
                        }
                    }
                    // (The source place the value-flow service found, `(o as
                    // Some).0` read through a guard's reference, names it.)
                    if let Some(p) = origin.filter(|p| !p.projection.is_empty() && defining.is_none()) {
                        rec.place = Some(format!("{p:?}"));
                        let resolved = resolved_place_label(tcx, body, facts, p);
                        rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                        rec.place_words = record_place_phrase(tcx, body, facts, p);
                        rec.projected = resolved.is_some_and(|(_, proj)| proj);
                        rec.from_columns = source_columns(tcx, facts, p);
                        rec.from_places = source_column_places(tcx, facts, p);
                    }
                    // (bkfix 1: the column of the place a macro's own call is
                    // handed, `p.y`, `h7.r`.)
                    rec.macro_alias = alias.clone();
                    // (bkfix 15: the borrow a method's receiver passes, already
                    // drawn where it is made, from its loan, `list.sort_by_key(|r| ..)`'s
                    // `&mut list` on the call's first row: not again on the
                    // row the call's terminator is filed on.)
                    // (Only a method's receiver, the borrow its call makes of
                    // `self`, by the callee's signature: a reference made in an
                    // argument, `take(loop { break ra; })`, is drawn where the
                    // call gets it.)
                    let receiver = operand == 0 && func.const_fn_def().is_some_and(|(def, _)|
                        matches!(tcx.def_kind(def), rustc_hir::def::DefKind::AssocFn) && tcx.associated_item(def).is_method());
                    let issued: Vec<usize> = if receiver && matches!(arrow, Arrow::Borrow { .. }) { passed.map(|p| arrow_records.iter().enumerate().filter(|(_, r)| matches!((&r.arrow, &arrow),
                            (Arrow::Borrow { lender: l1, holder: h1, kind: k1, row: r1 }, Arrow::Borrow { lender: l2, holder: h2, kind: k2, row: r2 })
                                if l1 == l2 && h1 == h2 && k1 == k2 && r1 != r2)
                        && r.loan.and_then(|l| facts.loans.iter().find(|i| i.loan == l)).and_then(|i| i.issue)
                            .is_some_and(|issue| flow.flow.carries(p, at, issue, super::flow::Stop::At(&flow.displayed))))
                        .map(|(i, _)| i).collect()).unwrap_or_default() } else { Vec::new() };
                    let drawn_at_issue = !issued.is_empty();
                    // (lfS, D72.4: the issue row's ƒ then names the row the
                    // call runs on, this terminator's.)
                    if let (true, Arrow::Borrow { row: call_row, .. }) = (call_runs && !macro_made, &arrow) {
                        for i in issued {
                            arrow_records[i].receiver_call_row = Some(*call_row);
                            arrow_records[i].receiver_call_at = Some(at);
                        }
                    }
                    // (D13: a call a macro makes internally, `format_args!`'s
                    // `Argument::new_display`, is not one the student wrote.)
                    if call_runs && !macro_made && !drawn_at_issue {
                        arrow_records.push(rec);
                        record_locs.push(Some(at));
                        arrows.push(arrow);
                    }
                    push_effect(&mut effects, ModelEffect { place: name, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
                } else {
                    let kind = match how { "Move" => "Move", "Copy" => "Copy", _ => "Lend" };
                    push_effect(&mut effects, ModelEffect { place: name, kind, row, hir: hir.clone(), ancestors: ancestors.clone() });
                }
              }
            }
            // T1: the value a returning call produces goes to its traced
            // destination(s): direct `let` init, reassignment (`s = f()`),
            // aggregate payload (`Some(f())`, `(f(), g())`), outer call
            // argument (`Box::new(f())`), or caller return (`return f()`).
            let ret_ty = destination.ty(body, tcx).ty;
            let unit_result = ret_ty.is_unit();
            let ret_copy = tcx.type_is_copy_modulo_regions(typing_env, tcx.erase_and_anonymize_regions(ret_ty));
            if call_runs && !unit_result && !macro_internal {
                if let Some(next_bb) = *target {
                    let edge = Some(MirEdge { from: at, to: next_bb.start_location() });
                    // (D13: a closure call's result comes from the written call `f(x)`.)
                    let callable = (protocol == Some("closure-call")).then(|| callable_column(tcx, body, facts, &flow, at)).flatten().map(|(n, p, _)| (n, p));
                    // (lfQ, R7: a closure written where it is called, `(|| 7)()`:
                    // no binding names it; its definition lies inside the call.)
                    let inline_closure = protocol == Some("closure-call") && callable.is_none() && args.first().is_some_and(|a| matches!(
                        a.node.ty(body, tcx).peel_refs().kind(), rustc_middle::ty::Closure(def, _) if fn_span.contains(tcx.def_span(*def))));
                    let traced = facts.value_flow.call_result_destinations(at);
                    if !traced.is_empty() {
                        for dest in traced {
                            match dest {
                                super::value_flow::ResultDestination::Binding(local, path, store_at) => {
                                    if destination.local != local && whole_result_reaches(body, &flow, at, store_at).is_none() {
                                        continue;
                                    }
                                    // (A binding that takes a field of a temporary aggregate on a
                                    // later row, `(None, n) => ..` of `match (w, make())`, receives
                                    // it there, on that arm's path: T1d's arrow below.)
                                    let from_aggregate_temp = body.basic_blocks[store_at.block].statements.get(store_at.statement_index)
                                        .is_some_and(|st| line_of(st.source_info.span) != row && matches!(&st.kind, StatementKind::Assign(a) if matches!(&a.1,
                                            Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p))
                                                if !p.projection.is_empty() && !facts.bindings.locals.contains_key(&p.local))));
                                    if from_aggregate_temp { continue; }
                                    // (A store of a part of this call's result is the
                                    // extraction's own arrow, T1d's above.)
                                    let extracted = body[store_at.block].statements.get(store_at.statement_index)
                                        .and_then(|st| if let StatementKind::Assign(a) = &st.kind { Some(a) } else { None })
                                        .and_then(|a| match &a.1 {
                                            Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) if !p.projection.is_empty() => Some(*p),
                                            _ => None,
                                        })
                                        .and_then(|p| traced_call(tcx, body, facts, &flow, p, store_at, None));
                                    if extracted.is_some_and(|c| c.at == at) { continue; }
                                    let Some(dest_col_info) = facts.column(&return_path_place(local, &path)) else { continue };
                                    let dest_col = dest_col_info.name.clone();
                                    let result = Arrow::Move { from: to.clone(), to: Endpoint::Place(dest_col_info.place.clone()), row };
                                    let mut rec = record(&result, None, edge.clone(), Some("move"));
                                    rec.at = Some(at);
                                    rec.call = Some(callee.clone());
                                    rec.from_call = Some(callee.clone());
                                    // Reference results can be projected/reborrowed on
                                    // their way to the binding; don't describe those
                                    // as receipt of the whole producer result.
                                    if !ret_ty.is_ref() { rec.result_store = Some(store_at); }
                                    rec.destination_stores = vec![store_at];
                                    let target = return_path_place(local, &path);
                                    rec.to_places = facts.drawn_column(&target).map(|c| c.place.clone()).into_iter().collect();
                                    rec.destination_place = Some(target);
                                    rec.call_result = Some(CallResultOrigin { at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None });
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { within: false, .. }))));
                                    rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                                    rec.from_protocol = protocol;
                                    rec.protocol = protocol;
                                    rec.place = Some(format!("{destination:?}"));
                                    rec.place_label = resolved_place_label(tcx, body, facts, *destination).map(|(l, _)| l);
                                    rec.place_words = record_place_phrase(tcx, body, facts, *destination);
                                    rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                                    rec.destination_part = return_path_part_phrase(facts, local, &path);
                                    rec.callable = callable.as_ref().map(|(name, _)| name.clone());
                                    rec.inline_closure = inline_closure;
                                    rec.callable_place = callable.as_ref().map(|(_, p)| p.clone());
                                    rec.callable_local = callable.as_ref().map(|(_, p)| p.local);
                                    arrow_records.push(rec);
                                    record_locs.push(Some(at));
                                    arrows.push(result);
                                    push_effect(&mut effects, ModelEffect { place: dest_col, kind: "Init", row, hir: hir.clone(), ancestors: ancestors.clone() });
                                }
                                super::value_flow::ResultDestination::Argument(consumer_at, argument_index, field) => {
                                    if !runs.contains(&consumer_at.block) { continue; }
                                    let Some(wrapped) = whole_result_reaches(body, &flow, at, consumer_at) else { continue };
                                    let TerminatorKind::Call { func: cfunc, fn_span: cspan, args: consumer_args, .. } = &body[consumer_at.block].terminator().kind else { continue };
                                    let Some(consumer_callee) = callee_name(tcx, cfunc, *cspan) else { continue };
                                    if cspan.from_expansion() && !consumer_callee.ends_with('!') { continue; }
                                    let consumer_proto = occurrence_protocol(tcx, body, consumer_at);
                                    let consumer_row = facts.call_relationships.call(consumer_at).map(|c| c.row).unwrap_or(row);
                                    let result = Arrow::Move { from: to.clone(), to: call_endpoint(consumer_at), row: consumer_row };
                                    let mut rec = record(&result, None, edge.clone(), Some(if ret_copy { "copy" } else { "move" }));
                                    rec.at = Some(at);
                                    // (A field of the aggregate passed: `Box::new(Cons(2, Box::new(Nil)))`.)
                                    rec.destination_part = field.and_then(|_| consumer_args.get(argument_index))
                                        .and_then(|a| aggregate_noun_phrase(tcx, a.node.ty(body, tcx)))
                                        .map(|noun| noun.with_plain(" passed to ").with_code(consumer_callee.clone()));
                                    rec.callable = callable.as_ref().map(|(name, _)| name.clone());
                                    rec.inline_closure = inline_closure;
                                    rec.callable_place = callable.as_ref().map(|(_, p)| p.clone());
                                    rec.callable_local = callable.as_ref().map(|(_, p)| p.local);
                                    rec.call = Some(consumer_callee);
                                    rec.consumer = Some(consumer_at);
                                    rec.consumer_id = super::call_relationships::CallId::at(body, consumer_at);
                                    if !wrapped.path.is_empty() {
                                        let TerminatorKind::Call { args: cargs, .. } = &body[consumer_at.block].terminator().kind else { continue };
                                        // (The new value the operand is: a variant's
                                        // or a struct's name, a tuple, an array.)
                                        rec.wrapped_in = cargs.iter().filter_map(|a| a.node.place())
                                            .find(|p| flow.flow.contains_result(*p, consumer_at, at, flow.stop()).is_some())
                                            .and_then(|p| flow.value(p, consumer_at))
                                            .and_then(|t| match t.origin { super::flow::Origin::New { at: built, .. } => Some(built), _ => None })
                                            .and_then(|built| match body[built.block].statements.get(built.statement_index).map(|st| &st.kind) {
                                                Some(StatementKind::Assign(a)) => match &a.1 {
                                                    Rvalue::Aggregate(kind, _) => Some(match **kind {
                                                        rustc_middle::mir::AggregateKind::Adt(def, variant, ..) => {
                                                            let adt = tcx.adt_def(def);
                                                            if adt.is_enum() { adt.variant(variant).name.to_string() } else { tcx.item_name(def).to_string() }
                                                        }
                                                        rustc_middle::mir::AggregateKind::Tuple => "tuple".to_owned(),
                                                        rustc_middle::mir::AggregateKind::Array(_) => "array".to_owned(),
                                                        _ => "value".to_owned(),
                                                    }),
                                                    _ => None,
                                                },
                                                _ => None,
                                            });
                                    }
                                    rec.from_call = Some(callee.clone());
                                    // The producer owns this transfer, including
                                    // a reborrow of its returned reference. Keep
                                    // the consumer's exact reference description
                                    // when merging the two records into one arrow.
                                    let reference_origin = if wrapped.path.is_empty() {
                                        let TerminatorKind::Call { args: cargs, .. } = &body[consumer_at.block].terminator().kind else { continue };
                                        cargs.iter().filter_map(|a| a.node.place())
                                            .filter(|p| flow.flow.contains_result(*p, consumer_at, at, flow.stop()).is_some_and(|c| c.path.is_empty()))
                                            .filter_map(|p| traced_call(tcx, body, facts, &flow, p, consumer_at, None))
                                            .find(|c| c.at == at && !c.origin.projection.is_empty())
                                            .map(|c| c.origin)
                                    } else { None };
                                    rec.call_result = Some(reference_origin.unwrap_or(CallResultOrigin {
                                        at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None }));
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { within: false, .. }))));

                                    rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                                    rec.from_protocol = protocol;
                                    rec.protocol = consumer_proto;
                                    rec.place = Some(format!("{destination:?}"));
                                    rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                                    arrow_records.push(rec);
                                    record_locs.push(Some(at));
                                    arrows.push(result);
                                }
                                super::value_flow::ResultDestination::Return(path, _) => {
                                    if return_is_unit { continue; }
                                    if destination.local != rustc_middle::mir::RETURN_PLACE
                                        && !whole_result_returned(body, &flow, at)
                                    {
                                        continue;
                                    }
                                    // A direct return assignment carries its exact
                                    // projection/reborrow above. Do not describe that
                                    // same transfer again as the whole call result.
                                    if path.is_empty() && body.basic_blocks.iter_enumerated().any(|(bb, data)|
                                        runs.contains(&bb) && data.statements.iter().enumerate().any(|(i, st)| {
                                            let StatementKind::Assign(a) = &st.kind else { return false };
                                            let there = rustc_middle::mir::Location { block: bb, statement_index: i };
                                            a.0.local == rustc_middle::mir::RETURN_PLACE && match &a.1 {
                                                Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) if !p.projection.is_empty() =>
                                                    traced_call(tcx, body, facts, &flow, *p, there, None).is_some_and(|c| c.at == at),
                                                _ => false,
                                            }
                                        })) { continue; }
                                    let result = Arrow::Return { from: to.clone(), row };
                                    let mut rec = record(&result, None, edge.clone(), Some("return"));
                                    rec.at = Some(at);
                                    rec.callable = callable.as_ref().map(|(name, _)| name.clone());
                                    rec.inline_closure = inline_closure;
                                    rec.callable_place = callable.as_ref().map(|(_, p)| p.clone());
                                    rec.callable_local = callable.as_ref().map(|(_, p)| p.local);
                                    rec.call = Some(callee.clone());
                                    rec.from_call = Some(callee.clone());
                                    rec.call_result = Some(CallResultOrigin { at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None });
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { within: false, .. }))));
                                    rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                                    rec.from_protocol = protocol;
                                    rec.protocol = protocol;
                                    rec.place = Some(format!("{destination:?}"));
                                    rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                                    arrow_records.push(rec);
                                    record_locs.push(Some(at));
                                    arrows.push(result);
                                }
                            }
                        }
                    } else {
                        let dest = if destination.local == rustc_middle::mir::RETURN_PLACE { Some((Endpoint::Caller, "the caller".to_owned())) }
                            else if destination.projection.is_empty() { facts.bindings.locals.get(&destination.local).map(|n| (Endpoint::Place(PlaceId::local(destination.local)), n.clone())) } else { None };
                        if let Some((dest_ep, dest)) = dest {
                            let result = if dest_ep.is_caller() {
                                Arrow::Return { from: to.clone(), row }
                            } else {
                                Arrow::Move { from: to.clone(), to: dest_ep, row }
                            };
                            let mut rec = record(&result, None, edge, Some(if destination.local == rustc_middle::mir::RETURN_PLACE { "return" } else { "move" }));
                            rec.at = Some(at);
                            rec.call = Some(callee.clone());
                            rec.from_call = Some(callee.clone());
                                    rec.call_result = Some(CallResultOrigin { at: at, row, place: PlaceId::new(tcx, *destination), projection: Vec::new(), borrow: None, part: None });
                                    rec.provenance_known = !ret_ty.is_ref() || facts.call_relationships.call(at).is_some_and(|c|
                                        c.return_lender.is_some() || c.return_sources.as_ref().is_some_and(|sources|
                                            sources.len() == 1 && matches!(sources.first(), Some(super::call_relationships::ReturnSource::Input { within: false, .. }))));
                                    rec.effect = Some(call_effect(EffectSlot::Result, EffectKind::Init));
                            rec.from_protocol = protocol;
                            rec.protocol = protocol;
                            rec.place = Some(format!("{destination:?}"));
                            rec.place_label = resolved_place_label(tcx, body, facts, *destination).map(|(l, _)| l);
                            rec.place_words = record_place_phrase(tcx, body, facts, *destination);
                            rec.copy_value = Some(ret_copy);
                                    rec.value_type = Some(super::semantics::ValueType::of(tcx, typing_env, ret_ty));
                            arrow_records.push(rec);
                            record_locs.push(Some(at));
                            arrows.push(result);
                            push_effect(&mut effects, ModelEffect { place: dest, kind: "Init", row, hir: hir.clone(), ancestors: ancestors.clone() });
                        }
                    }
                }
            }
            // The call's own endpoint: the function the value comes from or goes to.
            push_effect(&mut effects, ModelEffect { place: callee.clone(), kind: "Move", row, hir: hir.clone(), ancestors: ancestors.clone() });
            push_effect(&mut effects, ModelEffect { place: callee, kind: "Init", row, hir, ancestors });
        }
        // T4: loans carried by a call result or stored into a mutable receiver
        // (`t = s.as_str()`, `r = downgrade(&mut s)`, `m = o.as_mut().unwrap()`,
        // `h = holder(&b)`, `k4 = Box::new(r4)`, `first = &people[0].name`,
        // `v.extend(...)`). Driven by borrowck's `call_relationships` and
        // `LoanInfo::via_call`.
        {
            let loan_lender = |info: &LoanInfo| -> (Option<PlaceId>, Option<Place<'tcx>>) {
                let place = borrowed_place(tcx, body, bwf, info);
                let col = place.and_then(|p| facts.column(&PlaceId::new(tcx, p)).map(|c| c.place.clone()))
                    .or_else(|| info.lender_local.filter(|l| facts.bindings.locals.contains_key(l)).map(PlaceId::local));
                (col, place)
            };
            let mut result_slots: BTreeSet<(PlaceId, usize)> = BTreeSet::new();
            // A receiver's region can contain loans from mutually exclusive
            // argument branches. Keep restrictions in the facts, but do not
            // claim both references were stored in the receiver.
            let conditional_stores: BTreeSet<(usize, PlaceId)> = facts.call_relationships.calls.iter()
                .filter_map(|call| call.holders.as_ref()?.receiver.as_ref())
                .flat_map(|recv| recv.operands.iter().filter(|op| op.conditional)
                    .map(|op| (op.loan, recv.place.id()))).collect();
            // A call that writes through a reference variable it is passed
            // (`read_slot(slot, ..)`, `self.push(a)` with `self: &mut Vec<_>`)
            // stores the loan in what the reference points to, not in the
            // reference itself: the holder is `*slot`, `*self`.
            let is_stored_through = |call_loc: rustc_middle::mir::Location, col: &PlaceId| -> bool {
                facts.columns.iter().find(|c| c.place == *col && c.kind == ColumnKind::Var).is_some_and(|c| {
                    let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
                    args.iter().filter_map(|a| a.node.place()).filter_map(|p| argument_referent(tcx, body, &flow, p, call_loc))
                        .any(|r| r.local == c.local && r.projection.as_slice() == [ProjectionElem::Deref])
                })
            };
            let stored_through = |call_loc, col: &PlaceId| -> Endpoint {
                if is_stored_through(call_loc, col) {
                    let mut p = col.clone();
                    p.projection.push(EndProjection::Deref);
                    Endpoint::Place(p)
                } else {
                    Endpoint::Place(col.clone())
                }
            };
            let same_holder = |holder: &Endpoint, target: &PlaceId| -> bool {
                holder.place() == Some(target) || holder.deref_base().as_ref() == Some(target)
            };
            // A mutable argument can retain the loan without returning a
            // value (`keep(&mut container, reference)`). Preserve the
            // existing store relation; unknown return provenance applies
            // to result holders, not to this argument's storage.
            let is_argument_storage = |call_loc: rustc_middle::mir::Location, col: &PlaceId| -> bool {
                facts.columns.iter().find(|c| c.place == *col).is_some_and(|c| {
                    let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
                    args.iter().filter_map(|a| a.node.place())
                        .filter(|p| p.ty(body, tcx).ty.ref_mutability().is_some_and(|m| m.is_mut()))
                        .filter_map(|p| argument_referent(tcx, body, &flow, p, call_loc))
                        .any(|p| p.local == c.local)
                })
            };
            // An item an iterator yields from a call with unknown item
            // provenance (`IteratorStorage::opaque_item_loans`: a custom
            // `DerefMut`, a function returning fresh storage) is restricted
            // by the loan's lifetime but not known to point into the lender.
            let opaque_item = |loan: usize, holder_col: &PlaceId| facts.iterators.iter().any(|it| it.opaque_item_loans.contains(&loan)
                && facts.columns.iter().find(|c| c.place == *holder_col).is_some_and(|c| it.bindings.iter().any(|b| b.local == c.local)));
            // Pass 4A: `call_relationships.calls` -> `holders.result` and `holders.receiver`.
            for call in &facts.call_relationships.calls {
                if !call.can_return || !runs.contains(&call.location.block) { continue; }
                let TerminatorKind::Call { func, args, fn_span, target: Some(next_bb), .. } = &body[call.location.block].terminator().kind else { continue };
                if fn_span.from_expansion() { continue; }
                let proto = call_protocol(tcx, func);
                if matches!(proto, Some("for-loop" | "try" | "closure-call")) { continue; }
                let callee = callee_name(tcx, func, *fn_span);
                let edge = Some(MirEdge { from: call.location, to: next_bb.start_location() });
                let Some(holders) = call.holders.as_ref() else { continue };
                if let Some(result) = holders.result.as_ref() {
                    let carried: BTreeSet<usize> = result.slots.iter()
                        .flat_map(|s| s.loans.intersection(&result.argument_loans).copied()).collect();
                    let superseded: BTreeSet<usize> = carried.iter().filter_map(|&l| facts.loans.iter().find(|i| i.loan == l))
                        .flat_map(|i| i.made_through.iter().copied()).filter(|l0| carried.contains(l0)).collect();
                    for slot in &result.slots {
                        let slot_id = slot.place.id();
                        if !facts.columns.iter().any(|c| c.place == slot_id) { continue; }
                        result_slots.insert((slot_id.clone(), call.row));
                        let referent = slot_referent(tcx, body, &flow, call.location, func, args, result, slot, call.return_sources.as_ref());
                        let provenance_known = referent.is_some();
                        // (D34: a loan of static data, a literal's `*text`,
                        // restricts nothing: no lender to name.)
                        let candidates: Vec<_> = slot.loans.intersection(&result.argument_loans)
                            .filter(|id| !superseded.contains(id) && !static_loan(facts, **id, 0)).collect();
                        // R6 (lfP): a loan made on the call's row that reaches
                        // the call inside a closure argument, `wrap(&a, || &mut
                        // b)`, `keep(|| &mut slot)`. The result is tied to it
                        // by the signature: the facts can't say which
                        // reference it holds, but the loan is kept live while
                        // the result is in use. Such a call still gets an
                        // arrow per loan made on its row: a definite one where
                        // a payload of the callee's body is that argument's
                        // reference, else the lifetime-constraint hedge. A
                        // loan made before the call (`x`'s, inside `slot`)
                        // reaches the result only from inside an argument's
                        // value; its lender's stroke states that, not an arrow.
                        let closure_carried = |info: &LoanInfo| -> bool {
                            let Some(issue) = info.issue else { return false };
                            info.line == call.row && args.iter().filter_map(|a| a.node.place())
                                .filter(|p| p.ty(body, tcx).ty.is_closure())
                                .any(|p| flow.flow.carries(p, call.location, issue, super::flow::Stop::At(&flow.displayed)))
                        };
                        let direct_loan = |info: &LoanInfo| loan_argument_referent(tcx, body, &flow, call.location, info)
                            .is_some_and(|p| Some(p.local) == info.lender_local);
                        let closure_mixed = candidates.len() > 1 && referent.is_none() && candidates.iter().any(|&&id|
                            facts.loans.iter().find(|i| i.loan == id).is_some_and(|i| !direct_loan(i) && closure_carried(i)));
                        // (The loan whose argument a payload of the callee's
                        // body returns, always: `Some((x, f()))`'s field 0.)
                        let payload_proves = |info: &LoanInfo| call.return_payloads.iter().any(|p| p.always_present()
                            && p.sources.len() == 1
                            && p.lender.as_ref().is_some_and(|l| Some(Local::from_usize(l.local)) == info.lender_local))
                            && direct_loan(info);
                        // More than one region loan is a restriction, not a
                        // field-origin proof: no one of them is the result's
                        // referent. G5: each is drawn as a lender the result
                        // can refer to, never as the one it does.
                        let tied: Vec<String> = if closure_mixed { Vec::new() } else if candidates.len() > 1 && referent.is_none() {
                            let roots: Option<BTreeSet<_>> = candidates.iter().map(|&&id|
                                facts.loans.iter().find(|info| info.loan == id)?.lender_local).collect();
                            // (Only loans the call's own arguments carry, each a
                            // reference into its lender: `longest(&a, &b)`. A loan
                            // the result carries from inside an argument's value,
                            // `a1` in `refs.iter()`, is not one it can refer to.)
                            let direct = candidates.iter().all(|&&id| facts.loans.iter().find(|info| info.loan == id)
                                .is_some_and(|info| loan_argument_referent(tcx, body, &flow, call.location, info)
                                    .is_some_and(|p| Some(p.local) == info.lender_local)));
                            if roots.is_some_and(|roots| roots.len() == 1) { Vec::new() } else if !direct { continue } else {
                                let mut lenders: Vec<String> = candidates.iter().filter_map(|&&id| facts.loans.iter()
                                    .find(|i| i.loan == id && i.runs && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked)))
                                    .filter_map(|info| loan_lender(info).0.and_then(|p| facts.column(&p)).map(|c| c.name.clone())).collect();
                                lenders.sort();
                                lenders.dedup();
                                // (A lender this can't name: say nothing of any.)
                                if lenders.len() < 2 { continue; }
                                lenders
                            }
                        } else { Vec::new() };

                        for &loan_id in slot.loans.intersection(&result.argument_loans) {
                            if superseded.contains(&loan_id) || static_loan(facts, loan_id, 0) { continue; }
                            let has_child = result.slots.iter().any(|other| {
                                let oid = other.place.id();
                                oid != slot_id && slot_id.contains(&oid)
                                    && other.loans.contains(&loan_id)
                                    && facts.columns.iter().any(|c| c.place == oid)
                            });
                            if has_child { continue; }
                            let Some(info) = facts.loans.iter().find(|i| i.loan == loan_id && i.runs && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked)) else { continue };
                            if closure_mixed && info.line != call.row { continue; }
                            let (Some(lender_col), original_place) = loan_lender(info) else { continue };
                            let referent = referent.or_else(|| loan_argument_referent(tcx, body, &flow, call.location, info));
                            // (Through an earlier call's result a compiler
                            // temporary holds, `map.entry(word).or_insert(0)`:
                            // the temporary lends nothing; the one loan the
                            // result carries is borrowck's, of its lender.)
                            let through_temporary = referent.is_some_and(|p| Some(p.local) != info.lender_local
                                && !body.local_decls[p.local].is_user_variable()) && candidates.len() == 1;
                            let referent = referent.filter(|_| !through_temporary);
                            if let Some(p) = referent {
                                if Some(p.local) != info.lender_local { continue; }
                                // Different fields of one local must not be cross-paired.
                                if original_place.is_some_and(|q| q.local == p.local
                                    && !p.projection.starts_with(q.projection.as_slice())
                                    && !q.projection.starts_with(p.projection.as_slice())) { continue; }
                            }
                            let lender_place = referent.or(original_place);
                            if lender_col == slot_id || opaque_item(loan_id, &slot_id) { continue; }
                            let lender_ep = Endpoint::Place(lender_col.clone());
                            let holder_ep = Endpoint::Place(slot_id.clone());
                            let arrow = Arrow::Borrow { lender: lender_ep.clone(), holder: holder_ep.clone(), kind: info.kind.as_str(), row: call.row };
                            if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, kind }
                                if lender == &lender_ep && holder == &holder_ep && *row == call.row && *kind == info.kind.as_str())) { continue; }
                            let mut rec = record(&arrow, None, edge.clone(), Some(if info.kind == FactBorrowKind::Mut { "mut" } else { "shared" }));
                            rec.at = Some(call.location);
                            rec.call = callee.clone();
                            rec.protocol = occurrence_protocol(tcx, body, call.location);
                            rec.via = callee.clone();
                            rec.provenance_known = provenance_known || closure_mixed && payload_proves(info);
                            rec.tied_lenders = tied.clone();
                            rec.loan = Some(loan_id);
                            rec.destination_place = Some(slot_id.clone());
                            rec.to_places = facts.column(&slot_id).map(|c| c.place.clone()).into_iter().collect();
                            rec.place = lender_place.map(|p| format!("{p:?}"));
                            rec.source_place = lender_place.map(|p| source_place(p, call.location));
                            let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                            rec.place_words = lender_place.and_then(|p| record_place_phrase(tcx, body, facts, p));
                            rec.projected = resolved.is_some_and(|(_, proj)| proj);
                            arrow_records.push(rec);
                            record_locs.push(Some(call.location));
                            arrows.push(arrow);
                        }
                    }
                }
                if let Some(recv) = holders.receiver.as_ref() {
                    let recv_id = recv.place.id();
                    if !recv.unchanged && facts.columns.iter().any(|c| c.place == recv_id) {
                        for rl in &recv.loans {
                            if !rl.newly_held || conditional_stores.contains(&(rl.loan, recv_id.clone())) { continue; }
                            let Some(info) = facts.loans.iter().find(|i| i.loan == rl.loan && i.runs
                                && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked) && i.line == call.row) else { continue };
                            let (Some(lender_col), lender_place) = loan_lender(info) else { continue };
                            if lender_col == recv_id { continue; }
                            let lender_ep = Endpoint::Place(lender_col.clone());
                            let holder_ep = stored_through(call.location, &recv_id);
                            let arrow = Arrow::Borrow { lender: lender_ep.clone(), holder: holder_ep, kind: info.kind.as_str(), row: call.row };
                            if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, kind }
                                if lender == &lender_ep && same_holder(holder, &recv_id) && *row == call.row && *kind == info.kind.as_str())) { continue; }
                            let mut rec = record(&arrow, None, edge.clone(), Some(if info.kind == FactBorrowKind::Mut { "mut" } else { "shared" }));
                            rec.at = Some(call.location);
                            rec.call = callee.clone();
                            rec.protocol = occurrence_protocol(tcx, body, call.location);
                            rec.via = callee.clone();
                            // (lfQ, 1888: a mutable loan the receiver keeps
                            // through a shared reference: every non-receiver
                            // argument that carries it is a `&T`.)
                            // (agg5, 1732: also a shared borrow of a reference
                            // binding itself, `&q` with `q: &String`, that the
                            // call's result keeps in the receiver,
                            // `nested.push(pick(&mut p, &q, f))`.)
                            rec.stored_by = callee.clone();
                            let binding_lender = lender_place.is_some_and(|p| p.projection.is_empty() && p.ty(body, tcx).ty.is_ref());
                            if info.kind == FactBorrowKind::Mut || binding_lender {
                                // (By value flow; where it can't follow the loan,
                                // through another call's result, every argument
                                // that can hold a reference.)
                                let inputs: Vec<_> = args.iter().skip(1).filter_map(|a| a.node.place()).collect();
                                let traced: Vec<_> = inputs.iter().copied()
                                    .filter(|p| info.issue.is_some_and(|issue| flow.flow.carries(*p, call.location, issue, super::flow::Stop::At(&flow.displayed))))
                                    .collect();
                                let carriers = if traced.is_empty() {
                                    inputs.into_iter().filter(|p| p.ty(body, tcx).ty.walk().any(|g| g.as_region().is_some())).collect()
                                } else { traced };
                                let shared = !carriers.is_empty() && carriers.iter()
                                    .all(|p| p.ty(body, tcx).ty.ref_mutability() == Some(rustc_middle::mir::Mutability::Not));
                                rec.stored_shared = shared.then(|| lender_place.is_some_and(|p| p.projection.is_empty() && p.ty(body, tcx).ty.is_ref()));
                            }
                            rec.loan = Some(rl.loan);
                            rec.destination_place = Some(recv_id.clone());
                            rec.to_places = facts.column(&recv_id).map(|c| c.place.clone()).into_iter().collect();
                            rec.place = lender_place.map(|p| format!("{p:?}"));
                            rec.source_place = lender_place.map(|p| source_place(p, call.location));
                            let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                            rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                            rec.place_words = lender_place.and_then(|p| record_place_phrase(tcx, body, facts, p));
                            rec.projected = resolved.is_some_and(|(_, proj)| proj);
                            arrow_records.push(rec);
                            record_locs.push(Some(call.location));
                            arrows.push(arrow);
                        }
                    }
                }
            }
            // Pass 4B: `facts.loans` with `via_call` not already covered by
            // `call_relationships` (e.g. `let t: &str = s.as_str()` where `t`
            // reborrows the call temp, or `let first = &people[0].name`).
            for info in &facts.loans {
                if !info.runs || !matches!(info.source, LoanSource::Borrow | LoanSource::Untracked) || info.via_call.is_empty() || info.in_macro.is_some() {
                    continue;
                }
                let (Some(lender_col), lender_place) = loan_lender(info) else { continue };
                let row_data = facts.rows.iter().find(|r| r.line == info.line);
                // Calls on this row (excluding D13 protocols).
                let row_calls: Vec<_> = facts.call_relationships.calls.iter()
                    .filter(|c| c.row == info.line && c.can_return && runs.contains(&c.location.block))
                    .filter_map(|c| {
                        let TerminatorKind::Call { func, fn_span, .. } = &body[c.location.block].terminator().kind else { return None };
                        if fn_span.from_expansion() { return None; }
                        let proto = call_protocol(tcx, func);
                        let name = callee_name(tcx, func, *fn_span)?;
                        Some((c, name, proto))
                    }).collect();
                if !row_calls.is_empty() && row_calls.iter().all(|(_, _, p)| matches!(p, Some("for-loop" | "try" | "closure-call"))) {
                    continue;
                }
                // Resolve `via` strictly from MIR: follow the loan's issue
                // assignment forward through single-use temporaries/reborrows
                // to the exact `Call` that consumes this loan (never guess
                // from another call on the same line, e.g. `a.iter_mut().zip(b.iter())`).
                let call_takes_loan = |call_loc: rustc_middle::mir::Location| -> bool {
                    let call_rel = facts.call_relationships.call(call_loc);
                    if call_rel.and_then(|c| c.return_lender.as_ref())
                        .is_some_and(|rl| Some(Local::from_usize(rl.local)) == info.lender_local)
                    {
                        return true;
                    }
                    if call_rel.and_then(|c| c.holders.as_ref()).is_some_and(|h| {
                        h.result.as_ref().is_some_and(|r| r.argument_loans.contains(&info.loan))
                            || h.receiver.as_ref().is_some_and(|r| r.loans.iter().any(|l| l.loan == info.loan))
                    }) {
                        return true;
                    }
                    let Some(issue) = info.issue else { return false };
                    let Some(StatementKind::Assign(asg)) = body.basic_blocks.get(issue.block)
                        .and_then(|d| d.statements.get(issue.statement_index)).map(|s| &s.kind) else { return false };
                    // (The value-flow service follows the issued reference
                    // through temporaries, reborrows and deref/index calls to
                    // the call's operands; its own holder is followed too.)
                    let mut stop = flow.displayed.clone();
                    stop.remove(&asg.0.local);
                    let TerminatorKind::Call { args, .. } = &body[call_loc.block].terminator().kind else { return false };
                    args.iter().filter_map(|a| a.node.place())
                        .any(|p| flow.flow.carries(p, call_loc, issue, super::flow::Stop::At(&stop)))
                };
                let via_call = row_calls.iter()
                    .find(|(c, _, p)| !matches!(p, Some("deref" | "index" | "for-loop" | "try" | "closure-call")) && call_takes_loan(c.location));
                let via_name = via_call.map(|(_, name, _)| name.clone());
                let lender_place = via_call.and_then(|(call, _, _)|
                    loan_argument_referent(tcx, body, &flow, call.location, info)).or(lender_place);
                for holder_place in &info.via_call {
                    let Some(holder_column) = facts.column(holder_place) else { continue };
                    let holder_id = holder_column.place.clone();
                    let holder_col = holder_column.name.clone();
                    let holder_name = &holder_col;
                    if result_slots.contains(&(holder_id.clone(), info.line))
                        || conditional_stores.contains(&(info.loan, holder_id.clone())) { continue; }
                    if holder_id == lender_col || opaque_item(info.loan, &holder_id) { continue; }
                    // Confirm `holder_col` actually receives this loan on `info.line`
                    // (filtering out later copies also listed in `via_call`).
                    // (What the holder's column holds after the row, by the
                    // row's state key for that column.)
                    let holds_after = |loan: usize| row_data.is_some_and(|r|
                        r.after.holds.get(&holder_col).is_some_and(|ls| ls.contains(&loan)));
                    let held_on_row = holds_after(info.loan) || row_data.is_some_and(|r|
                        r.after.lent.values().flatten().any(|l| l.loan == info.loan
                            && (l.holder == *holder_name || l.holder == holder_col)));
                    if !held_on_row { continue; }
                    let superseded = facts.loans.iter().any(|other| other.loan != info.loan && other.runs
                        && other.line == info.line && other.via_call.contains(holder_place)
                        && other.made_through.contains(&info.loan));
                    if superseded { continue; }
                    let lender_ep = Endpoint::Place(lender_col.clone());
                    if arrows.iter().any(|a| matches!(a, Arrow::Borrow { lender, holder, row, kind }
                        if lender == &lender_ep && same_holder(holder, &holder_id) && *row == info.line && *kind == info.kind.as_str())) { continue; }
                    // (K2, lfG1, D2: a `&mut` argument the call leaves as it
                    // was and stores nothing into, `bag.inspect(&inspected)`,
                    // `only_return(&mut slot, &b)`: the signature ties the
                    // loan to it, but it receives no reference. Its stroke
                    // says it stays borrowed while the holder is in use; no
                    // arrow says the holder got the loan.)
                    if via_call.is_some_and(|(call, _, _)| call.holders.as_ref().is_some_and(|h|
                        !h.stores.iter().any(|st| holder_place == &st.holder_place || holder_place == &st.destination.id())
                        && h.result.as_ref().is_none_or(|r| holder_place != &r.destination.id())
                        && match h.receiver.as_ref().filter(|recv| holder_column.place == recv.place.id()) {
                            Some(recv) => recv.unchanged,
                            // (Another argument of a function whose body the
                            // facts summarize, `return_sources`: its stores
                            // are known, and none is into the holder.)
                            None => call.return_sources.is_some(),
                        })) {
                        tied_only.insert((info.loan, holder_column.place.clone()));
                        continue;
                    }
                    let holder = via_call.map_or_else(|| Endpoint::Place(holder_id.clone()), |(call, _, _)| stored_through(call.location, &holder_id));
                    let arrow = Arrow::Borrow { lender: lender_ep, holder, kind: info.kind.as_str(), row: info.line };
                    let mut rec = record(&arrow, None, None, Some(if info.kind == FactBorrowKind::Mut { "mut" } else { "shared" }));
                    rec.at = info.issue;
                    rec.via = via_name.clone();
                    rec.provenance_known = via_call.is_some_and(|(call, _, _)| call.return_lender.is_some()
                        || match &body[call.location.block].terminator().kind {
                            TerminatorKind::Call { func, args, destination, .. } =>
                                call_result_referent(tcx, body, &flow, call.location, func, args, *destination, &[], call.return_sources.as_ref())
                                    .is_some_and(|p| Some(p.local) == info.lender_local
                                        && lender_place.is_none_or(|q| p.projection.starts_with(q.projection.as_slice())
                                            || q.projection.starts_with(p.projection.as_slice()))),
                            _ => false,
                        }
                        || is_stored_through(call.location, &holder_id)
                        || is_argument_storage(call.location, &holder_id)
                        || call.holders.as_ref().and_then(|h| h.receiver.as_ref()).is_some_and(|recv|
                            holder_column.place == recv.place.id() && recv.loans.iter().any(|rl| rl.loan == info.loan && rl.newly_held)));
                    // (agg5, #1570: a shared reborrow through a reference,
                    // `vr.push(r)` with `r: &String` made from `&mut s`,
                    // stored by the call: the mutable loans the reference
                    // held where it was taken (`made_through`, borrowck's
                    // reborrow chain), which the holder holds after the row.
                    // The storer and each lender by their compiler places.)
                    let storer = row_calls.iter().find(|(c, _, _)| c.holders.as_ref().and_then(|h| h.receiver.as_ref())
                        .is_some_and(|recv| holder_column.place == recv.place.id() && !recv.unchanged)).map(|(_, name, _)| name.clone());
                    rec.stored_by = storer.clone();
                    if let (true, Some(storer)) = (info.kind != FactBorrowKind::Mut, storer) {
                        let mut kept: Vec<usize> = Vec::new();
                        for &through in &info.made_through {
                            let Some(made) = facts.loans.iter().find(|i| i.loan == through && i.runs && i.kind == FactBorrowKind::Mut
                                && matches!(i.source, LoanSource::Borrow | LoanSource::Untracked)) else { continue };
                            if !holds_after(through) { continue; }
                            let made_lender = borrowed_place(tcx, body, bwf, made).and_then(|p| facts.column(&PlaceId::new(tcx, p)))
                                .or_else(|| made.lender_local.and_then(|l| facts.column(&PlaceId::local(l))));
                            if made_lender.is_some_and(|c| c.place != holder_column.place) && !kept.contains(&through) { kept.push(through); }
                        }
                        if !kept.is_empty() { rec.stored_keeps = Some((storer, kept)); }
                    }
                    rec.loan = Some(info.loan);
                    rec.to_places = vec![holder_column.place.clone()];
                    rec.destination_place = Some(holder_place.clone());
                    rec.place = lender_place.map(|p| format!("{p:?}"));
                    rec.source_place = lender_place.zip(info.issue).map(|(p, at)| source_place(p, at));
                    let resolved = lender_place.and_then(|p| resolved_place_label(tcx, body, facts, p));
                    rec.place_label = resolved.as_ref().map(|(l, _)| l.clone());
                    rec.place_words = lender_place.and_then(|p| record_place_phrase(tcx, body, facts, p));
                    rec.projected = resolved.is_some_and(|(_, proj)| proj);
                    arrow_records.push(rec);
                    record_locs.push(info.issue);
                    arrows.push(arrow);
                }
            }
        }
        // The row of each branch's first test: where a place that forks
        // there splits.
        let mut fork_rows: Vec<(rustc_hir::HirId, usize)> = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            let span = body.source_info(switch.edge.switch).span.source_callsite();
            let line = tcx.row_of(span).0;
            match fork_rows.iter_mut().find(|(b, _)| *b == branch) {
                Some((_, row)) => *row = (*row).min(line),
                None => fork_rows.push((branch, line)),
            }
        }
        // D9: a parameter has no storage statements. Its scope ends where
        // the function returns, on the line of the `return` terminator (the
        // closing brace), with no drop for a Copy value or a reference.
        let mut return_rows: Vec<usize> = body.basic_blocks.iter().filter(|data| !data.is_cleanup
            && matches!(data.terminator().kind, TerminatorKind::Return)).map(|data| line_of(data.terminator().source_info.span)).collect();
        return_rows.sort_unstable();
        return_rows.dedup();
        // A static the function uses is drawn with it and never dropped: its
        // column ends where the function returns.
        let mut static_defs: Vec<_> = statics.values().copied().collect();
        static_defs.sort_by_key(|def| (def.krate.as_u32(), def.index.as_u32()));
        static_defs.dedup();
        for def in static_defs {
            let name = tcx.def_path_str(def);
            for &row in &return_rows {
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "ScopeEnd", row,
                    hir: hir_label(tcx.local_def_id_to_hir_id(function.body.expect_local())), ancestors: Vec::new() });
            }
        }
        // gd1: a parameter's scope ends at the function's closing brace only
        // where some path gets there without a written exit (a `return` or
        // a `?` states its own scope ends on its row): a body whose every
        // path returns early, or loops until it does, never reaches it. The
        // normal end writes the return place outside every exit expression.
        let param_end_rows: Vec<usize> = {
            struct Exits(Vec<rustc_span::Span>);
            impl<'v> rustc_hir::intravisit::Visitor<'v> for Exits {
                fn visit_expr(&mut self, e: &'v rustc_hir::Expr<'v>) {
                    match e.kind {
                        rustc_hir::ExprKind::Closure(..) => return,
                        rustc_hir::ExprKind::Ret(_) | rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)) => self.0.push(e.span),
                        _ => {}
                    }
                    rustc_hir::intravisit::walk_expr(self, e);
                }
            }
            let mut exits = Exits(Vec::new());
            let value = tcx.hir_body_owned_by(function.body.expect_local()).value;
            rustc_hir::intravisit::Visitor::visit_expr(&mut exits, value);
            let reachable: BTreeSet<rustc_middle::mir::BasicBlock> = rustc_middle::mir::traversal::reachable(body).map(|(bb, _)| bb).collect();
            let outside_exits = |span: rustc_span::Span| !exits.0.iter().any(|x| x.contains(span.source_callsite()));
            let normal_end = body.basic_blocks.iter_enumerated().filter(|(bb, data)| !data.is_cleanup && reachable.contains(bb))
                .any(|(_, data)| data.statements.iter().any(|st| matches!(&st.kind, StatementKind::Assign(a)
                        if a.0.local == rustc_middle::mir::RETURN_PLACE && a.0.projection.is_empty()) && outside_exits(st.source_info.span))
                    || matches!(&data.terminator().kind, TerminatorKind::Call { destination, .. }
                        if destination.local == rustc_middle::mir::RETURN_PLACE && destination.projection.is_empty())
                        && outside_exits(data.terminator().source_info.span));
            // (An exit that is the body's own last expression, `return x;`,
            // leaves at the closing brace: that end stays there.)
            let tail = match value.kind {
                rustc_hir::ExprKind::Block(block, _) => block.expr.or_else(|| match block.stmts.last()?.kind {
                    rustc_hir::StmtKind::Expr(e) | rustc_hir::StmtKind::Semi(e) => Some(e),
                    _ => None,
                }).map(|e| e.span),
                _ => Some(value.span),
            };
            let tail_exit = tail.is_some_and(|t| exits.0.contains(&t));
            if normal_end || exits.0.is_empty() || tail_exit { return_rows.clone() } else { Vec::new() }
        };
        // Parameters hold their values from the function's first line.
        let mut params = BTreeMap::new();
        for arg in body.args_iter() {
            if let Some(name) = facts.bindings.locals.get(&arg) {
                // Only the root MIR parameter gets `fn_entry` (the caller's
                // L-arrow). Its projected field columns (`pair.1`, `p.x`) are
                // initialized as parts of that aggregate (`fn_entry_field`),
                // never as separate copies or parameters from the caller.
                let copy = tcx.type_is_copy_modulo_regions(body.typing_env(tcx), tcx.erase_and_anonymize_regions(body.local_decls[arg].ty));
                params.insert(PlaceId::local(arg), ParamPart { arg: name.clone(), name: name.clone(), place: PlaceId::local(arg), whole: true, copy });
                extra.entry(name.clone()).or_default().push((function.line, EffectKind::Init, "fn_entry", None));
                // (gd1: only where some path reaches the closing brace,
                // `param_end_rows`; mf7: not on a return every path to which drops the
                // parameter on an early exit first, a `?`'s return out of a
                // `loop` with no `break`: its scope ended at that exit's drop
                // (the facts' `Drop.early_exit`), and the closing brace is
                // never reached normally.)
                // (The parameter's own early-exit drops: another place's, a
                // loop body's local dropped at a `break`, marks no exit from the
                // function. A Copy parameter has none, and keeps its end.)
                let exit_drops: BTreeSet<rustc_middle::mir::BasicBlock> = facts.rows.iter().flat_map(|r| &r.facts)
                    .filter(|e| matches!(&e.fact, Fact::Drop { path, early_exit: Some(_), .. } if path == name || path.starts_with(&format!("{name}."))))
                    .map(|e| e.occurrence.at.block).collect();
                let dropped_before = |ret: rustc_middle::mir::BasicBlock| {
                    let predecessors = body.basic_blocks.predecessors();
                    let (mut work, mut seen) = (vec![ret], BTreeSet::new());
                    while let Some(bb) = work.pop() {
                        if !seen.insert(bb) || exit_drops.contains(&bb) { continue; }
                        if bb == rustc_middle::mir::START_BLOCK { return false; }
                        work.extend(predecessors[bb].iter().copied().filter(|p| !body[*p].is_cleanup));
                    }
                    true
                };
                // (Nor on a return only a call that never returns leads to.)
                let exits: Vec<usize> = param_end_rows.iter().copied().filter(|&row| body.basic_blocks.iter_enumerated().any(|(bb, data)| !data.is_cleanup
                    && !never_returning.after.contains(&bb) && matches!(data.terminator().kind, TerminatorKind::Return) && line_of(data.terminator().source_info.span) == row && !dropped_before(bb))).collect();
                extra.entry(name.clone()).or_default().extend(exits.iter().map(|&row| (row, EffectKind::ScopeEnd, "fn_exit", None)));
                let fields: Vec<_> = facts.columns.iter().filter(|c| c.local == arg && c.kind == ColumnKind::Field).collect();
                for column in fields {
                    let field = column.name.clone();
                    params.entry(column.place.clone()).or_insert(ParamPart { arg: name.clone(), name: field.clone(), place: column.place.clone(), whole: false, copy });
                    extra.entry(field.clone()).or_default().push((function.line, EffectKind::Init, "fn_entry_field", None));
                    extra.entry(field).or_default().extend(exits.iter().map(|&row| (row, EffectKind::ScopeEnd, "fn_exit", None)));
                }
            }
        }
        // A loop's arm that continues after it to the function's end is its
        // parent leg going on, not an arm of its own: every arm on the leg
        // of the function's last exit (code after a joined branch runs on
        // the leg the branch left, so only such continuations remain).
        // Loop tests: a branch whose switch lies in a natural loop and
        // dominates the loop's back edge (it decides each pass).
        let loop_branches: Vec<rustc_hir::HirId> = {
            let doms = body.basic_blocks.dominators();
            let back_edges: Vec<(rustc_middle::mir::BasicBlock, rustc_middle::mir::BasicBlock)> = body.basic_blocks.iter_enumerated()
                .flat_map(|(from, data)| data.terminator().successors().map(move |to| (from, to)))
                .filter(|&(from, to)| doms.dominates(to, from)).collect();
            let mut out = Vec::new();
            for switch in &facts.switches {
                let Some(branch) = switch.branch else { continue };
                let at = switch.edge.switch.block;
                if !out.contains(&branch) && back_edges.iter().any(|&(latch, head)| doms.dominates(head, at) && doms.dominates(at, latch)) {
                    out.push(branch);
                }
            }
            out
        };
        // A loop has no join: its arm that continues to the function's end
        // is the parent leg going on, not an arm of its own (the arms on the
        // legs that reach a `return`; code after a joined branch already runs
        // on the leg the branch left). Other branches whose arms leave
        // (`break 'blk`, `else { return }`) keep their arms: see the report.
        let returns: BTreeSet<rustc_middle::mir::Location> = body.basic_blocks.iter_enumerated()
            .filter(|(_, data)| !data.is_cleanup && matches!(data.terminator().kind, TerminatorKind::Return))
            .map(|(block, _)| body.terminator_loc(block)).collect();
        let mut at_exit: Vec<&Sample> = samples.iter().filter(|sample| point_locations(sample.output).iter()
            .chain(point_locations(sample.input).iter()).any(|l| returns.contains(l))).collect();
        if at_exit.is_empty() {
            let last = samples.iter().map(|sample| sample.row).max();
            at_exit = samples.iter().filter(|sample| Some(sample.row) == last).collect();
        }
        let mut continuations: Vec<SourceArm> = Vec::new();
        for sample in at_exit {
            // (Not an arm whose way out is a `return`, written or a `?`'s:
            // it leaves the function, not the loop.)
            for arm in sample.leg.iter().filter(|arm| loop_branches.contains(&arm.branch) && !arm_only_returns(tcx, **arm)) {
                if !continuations.contains(arm) { continuations.push(*arm); }
            }
        }
        // geo7e (#2021): likewise a `while` test's arm on code written after
        // the loop (outside the loop expression's span) before the leg
        // leaves it: a `while` in a block that goes on after it, `else { …;
        // while c { … } let b = …; }`, whose exit path carries the arm until
        // the join of the branch around it. Past the loop it is the leg the
        // loop left going on, as at the function's level. (Only the exit arm
        // of a `while`'s or `while let`'s test, its condition's false edge,
        // which has no rows of its own: a `match` or `if` in a loop keeps its
        // arms past it, and a `break` out of the pass arm is drawn as one.
        // And only a loop test, `loop_branches`: a `while` whose body always
        // leaves never goes round, and its exits don't meet.)
        let while_test = |branch: rustc_hir::HirId| matches!(tcx.hir_node(branch),
            rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Loop(_, _, rustc_hir::LoopSource::While, _), .. }));
        for sample in samples {
            let Some(at) = point_locations(sample.output).first().copied() else { continue };
            if body.basic_blocks[at.block].is_cleanup { continue; }
            let span = body.source_info(at).span.source_callsite();
            if span.is_dummy() { continue; }
            for arm in sample.leg.iter().filter(|arm| while_test(arm.branch) && arm.index == 1 && loop_branches.contains(&arm.branch)) {
                if !tcx.hir_span(arm.branch).source_callsite().contains(span) && !continuations.contains(arm) {
                    continuations.push(*arm);
                }
            }
        }
        // Break targets: in a branch one of whose arms never exits normally
        // (it leaves through `break 'blk`, `return`, `continue` or `?`: it
        // has an arm entry and no arm exit), the arm that exits normally is
        // the parent leg going on after its exit, until the break target
        // where the merged state arrives (`'blk: { if c { break 'blk 1; }
        // drop(s); 2 }`, `let … else { return }`). Before its exit it stays an
        // arm. Loops are handled above.
        let mut resumes: Vec<(SourceArm, rustc_middle::mir::Location)> = Vec::new();
        // Arms that never exit normally (they leave through `return`,
        // `break`, `continue` or `?`).
        let mut leaving_arms: Vec<SourceArm> = Vec::new();
        {
            let mut entered: Vec<SourceArm> = Vec::new();
            let mut exited: Vec<(SourceArm, Option<rustc_middle::mir::Location>)> = Vec::new();
            for sample in samples {
                match sample.boundary {
                    LegBoundary::ArmEntry(arm) if !entered.contains(&arm) => entered.push(arm),
                    LegBoundary::ArmExit(arm) if !exited.iter().any(|(a, _)| *a == arm) => {
                        let to = match sample.output { SegmentPoint::Edge { to, .. } => Some(to), other => point_locations(other).first().copied() };
                        exited.push((arm, to));
                    }
                    _ => {}
                }
            }
            let mut branches_seen: Vec<rustc_hir::HirId> = entered.iter().map(|a| a.branch).collect();
            branches_seen.dedup();
            for branch in branches_seen {
                if loop_branches.contains(&branch) { continue; }
                // (An arm leaves only if it never reaches the branch's MIR join:
                // an or-pattern's arm can lack an arm-exit sample and still
                // join normally.)
                let join = facts.legs.join(branch);
                // (The join can sit after the start of the block the arms
                // jump to: `let s = if c { f() } else { g() };` joins at the
                // binding's read, after the block's first statement.)
                let reaches_join = |arm: &SourceArm| join.is_some_and(|j| samples.iter().any(|s| s.leg.contains(arm)
                    && matches!(s.output, SegmentPoint::Edge { to, .. } if to.block == j.block && to.statement_index <= j.statement_index)));
                // (An arm with no sample past its entry can't be seen to leave.)
                let observed = |arm: &SourceArm| samples.iter().any(|s| s.leg.contains(arm) && s.boundary != LegBoundary::ArmEntry(*arm));
                // (A `?`'s arm that doesn't return is the expression's value:
                // its path goes on in the code around the `?`, which MIR
                // joins nothing to; it never leaves.)
                let try_value = |a: &SourceArm| matches!(tcx.hir_node(a.branch), rustc_hir::Node::Expr(rustc_hir::Expr {
                    kind: rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::TryDesugar(_)), .. })) && !arm_only_returns(tcx, *a);
                let leaving_here: Vec<SourceArm> = entered.iter().copied()
                    .filter(|a| a.branch == branch && !exited.iter().any(|(e, _)| e == a) && !reaches_join(a) && observed(a) && !try_value(a)).collect();
                let leaves = !leaving_here.is_empty();
                // (Its path goes on as the leg the `?` is on from the first
                // point of it outside the arm's code, the `?` expression's
                // use: the arm resumes that leg there.)
                if leaves {
                    for arm in entered.iter().copied().filter(|a| a.branch == branch && try_value(a)) {
                        let resumed = samples.iter().filter(|s| s.leg.contains(&arm)).filter_map(|s| point_locations(s.input).first().copied())
                            .find(|&at| !super::control::enclosing_arms(tcx, body.location_to_hir_id(at), false).contains(&arm)
                                && facts.legs.arm(arm).is_some_and(|_| true));
                        if let Some(to) = resumed { resumes.push((arm, to)); }
                    }
                }
                leaving_arms.extend(leaving_here);
                let mut normal = exited.iter().filter(|(a, _)| a.branch == branch);
                if let (true, Some(&(arm, Some(to))), None) = (leaves, normal.next(), normal.next()) {
                    resumes.push((arm, to));
                }
            }
        }
        // The break targets themselves: where an edge out of a leaving arm
        // meets an edge from a leg without it. The merged state of every
        // incoming edge starts there, on the row of the latest incoming edge
        // (the block's closing brace).
        let mut targets: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)> = Vec::new();
        {
            let leaving: Vec<SourceArm> = resumes.iter().flat_map(|(resumed, _)| samples.iter()
                .filter_map(move |s| match s.boundary { LegBoundary::ArmEntry(a) if a.branch == resumed.branch && a != *resumed => Some(a), _ => None }))
                .collect();
            // (And a branch every arm of which leaves through a `break` out
            // of one labelled block, `'b: { if c { …; break 'b; } else {
            // break 'b; } }`: no arm resumes the leg the branch left, and
            // their edges meet where the block ends, on that leg.)
            let block_breaks: Vec<SourceArm> = leaving_arms.iter().copied().filter(|a| {
                let target = arm_block_target(tcx, *a);
                let siblings: Vec<&SourceArm> = leaving_arms.iter().filter(|b| b.branch == a.branch).collect();
                target.is_some() && siblings.len() == hir_arm_count(tcx, a.branch)
                    && siblings.iter().all(|b| arm_block_target(tcx, **b) == target)
            }).collect();
            for sample in samples {
                let SegmentPoint::Edge { to, .. } = sample.output else { continue };
                let block_break = sample.leg.iter().position(|a| block_breaks.contains(a));
                if !sample.leg.iter().any(|a| leaving.contains(a)) && block_break.is_none() { continue; }
                let incoming: Vec<&Sample> = samples.iter().filter(|o| matches!(o.output, SegmentPoint::Edge { to: t, .. } if t == to)).collect();
                let leg = match incoming.iter().find(|o| !o.leg.iter().any(|a| leaving.contains(a) || block_breaks.contains(a))) {
                    Some(other) => other.leg.clone(),
                    // (Every edge into the target is one of the block's
                    // `break`s: the leg the branch left goes on there.)
                    None => match block_break {
                        Some(i) if incoming.iter().all(|o| o.leg.get(i).is_some_and(|a| block_breaks.contains(a) && a.branch == sample.leg[i].branch)) => sample.leg[..i].to_vec(),
                        _ => continue,
                    },
                };
                // (On the row of the latest incoming edge, or of the code its
                // block runs before it: a storage end MIR gives the block's
                // closing brace runs before the edge into the target.)
                let before_edge = |o: &Sample| match o.output {
                    SegmentPoint::Edge { from, .. } => samples.iter().filter(|s| s.leg == o.leg && point_locations(s.output).first()
                        .is_some_and(|l| l.block == from.block && l.statement_index <= from.statement_index)).map(|s| s.row).max(),
                    _ => None,
                };
                let row = incoming.iter().map(|o| o.row.max(before_edge(o).unwrap_or(0))).max().unwrap_or(sample.row);
                if !targets.iter().any(|(t, _, _, _)| *t == to) {
                    targets.push((to, row, leg, incoming.iter().map(|o| o.output).collect()));
                }
            }
        }
        // Leaving arms whose path ends the function: from the arm's last
        // edge, single successors (gotos, drops, storage ends) reach the
        // `return`.
        let leads_to_return = |block: rustc_middle::mir::BasicBlock| super::flow::single_successor_chain(body, block, false)
            .last().is_some_and(|&b| matches!(body.basic_blocks[b].terminator().kind, TerminatorKind::Return));
        // A branch a macro expands to (`assert_eq!`'s `match` and `if`) is
        // no conditional in the code a student reads: its arms that go on
        // are the leg it left going on, as a loop's are. (Its arms that
        // leave, a `panic!`, stay legs of their own and end.)
        // (An arm goes on when its path can still reach the function's
        // `return`; a `panic!` arm's can't: it diverges.)
        let reaches_return = |from: rustc_middle::mir::BasicBlock| {
            let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
            while let Some(b) = queue.pop() {
                if body.basic_blocks[b].is_cleanup || !seen.insert(b) { continue; }
                if matches!(body.basic_blocks[b].terminator().kind, TerminatorKind::Return) { return true; }
                queue.extend(body.basic_blocks[b].terminator().successors());
            }
            false
        };
        let mut macro_arms: Vec<SourceArm> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if continuations.contains(arm) || macro_arms.contains(arm) || !is_macro_expansion(tcx.hir_span(arm.branch)) { continue; }
                macro_arms.push(*arm);
                let block = samples.iter().filter(|s| s.leg.contains(arm))
                    .find_map(|s| point_locations(s.output).last().map(|l| l.block));
                if block.is_some_and(&reaches_return) { continuations.push(*arm); }
            }
        }
        leaving_arms.retain(|arm| !continuations.contains(arm));
        // The exits written in the body (`break`, `continue`, `return`,
        // `?`), each with the innermost decided arm it is written in.
        let exits = hir_exits(tcx, function.body.expect_local(), &decided);
        let returning_arms: Vec<SourceArm> = leaving_arms.iter().copied().filter(|arm| samples.iter()
            .filter(|s| s.leg.contains(arm)).filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None })
            .last().is_some_and(&leads_to_return)).collect();
        // Leaving arms that `break` or `continue`: the locals whose storage
        // ends on the way out (from the arm's last edge, single successors
        // until the path meets another or returns), of those declared in
        // the loop or block the arm's exit leaves: one declared outside it
        // goes on past the exit.
        let exit_storage_ends: Vec<(SourceArm, Vec<Local>)> = leaving_arms.iter().copied()
            .filter(|arm| !returning_arms.contains(arm)).filter_map(|arm| {
                let block = samples.iter().filter(|s| s.leg.contains(&arm))
                    .filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None }).last()?;
                let mut ended: Vec<Local> = super::flow::single_successor_chain(body, block, true).into_iter()
                    .flat_map(|b| body.basic_blocks[b].statements.iter().filter_map(|st| match st.kind { StatementKind::StorageDead(l) => Some(l), _ => None }))
                    .collect();
                let left: Vec<rustc_span::Span> = exits.iter().filter(|e| e.arm == Some(arm) && matches!(e.kind, ExitKind::Break | ExitKind::Continue))
                    .filter_map(|e| e.target).map(|t| tcx.hir_span(t).source_callsite()).collect();
                if !left.is_empty() {
                    ended.retain(|l| left.iter().any(|t| t.contains(body.local_decls[*l].source_info.span.source_callsite())));
                }
                (!ended.is_empty()).then_some((arm, ended))
            }).collect();
        let depth = |arm: &SourceArm| tcx.hir_parent_iter(arm.branch).count();
        // D10 for `break` and `continue`: an arm that leaves through the one
        // exit written in it (out of the arm, not out of a loop inside it;
        // an arm written with one, `if let Some(b) = o { …; continue; }`,
        // even where the model counts its branch as a loop's test) runs its
        // exit path's drops and storage ends as it leaves. Drop
        // elaboration spans them at their scopes' closing braces (a `for`
        // body's `}`, past the arm's sibling's rows), but on that path they
        // run at the exit: they are drawn on the exit's row.
        let exit_rows_of = |arm: SourceArm| -> Vec<(usize, rustc_hir::HirId)> {
            let mut rows: Vec<(usize, rustc_hir::HirId)> = exits.iter().filter(|e| e.arm == Some(arm) && matches!(e.kind, ExitKind::Break | ExitKind::Continue))
                .filter_map(|e| e.target.filter(|&t| t == arm.branch || tcx.hir_parent_iter(arm.branch).any(|(id, _)| id == t)).map(|t| (e.row, t))).collect();
            rows.sort_by_key(|(row, _)| *row);
            rows.dedup_by_key(|(row, _)| *row);
            rows
        };
        let mut routes = Routes::default();
        routes.loop_tests = loop_branches.iter().map(|b| branch_key(*b)).collect();
        routes.desugared_tests = loop_branches.iter().copied().filter(|b| match tcx.hir_node(*b) {
            rustc_hir::Node::Expr(e) => match e.kind {
                rustc_hir::ExprKind::If(..) => e.span.is_desugaring(rustc_span::DesugaringKind::WhileLoop),
                rustc_hir::ExprKind::Match(_, _, source) => source != rustc_hir::MatchSource::Normal,
                _ => true,
            },
            _ => true,
        }).map(branch_key).collect();
        for (to, ..) in &targets {
            let span = body.source_info(*to).span.source_callsite();
            routes.target_rows.insert(*to, tcx.end_row_of(span).0);
        }
        for sample in samples {
            let SegmentPoint::Edge { to, .. } = sample.output else { continue };
            // (Not a loop's: its arms go round or leave, they have no join.)
            for arm in sample.leg.iter().filter(|a| !loop_branches.contains(&a.branch)
                && facts.legs.join(a.branch).is_some_and(|j| to.block == j.block && to.statement_index <= j.statement_index)) {
                let entry = (sample.leg.iter().map(|a| leg_label(&[*a])).collect(), leg_label(&[*arm]));
                if !routes.joining.contains(&entry) { routes.joining.push(entry); }
            }
        }
        for arm in &returning_arms {
            let Some(block) = samples.iter().filter(|s| s.leg.contains(arm))
                .filter_map(|s| match s.output { SegmentPoint::Edge { to, .. } => Some(to.block), _ => None }).last() else { continue };
            routes.return_chains.insert(leg_label(&[*arm]), super::flow::single_successor_chain(body, block, false).into_iter().collect());
        }
        // Task B: a loop arm that goes on after the loop (`continuations`)
        // is still its own arm on the code written in it (`break k;`'s
        // move of k): MIR's location there is HIR-enclosed by the arm.
        for (index, sample) in samples.iter().enumerate() {
            let Some(at) = point_locations(sample.output).first().copied() else { continue };
            let hir = body.location_to_hir_id(at);
            let enclosing = super::control::enclosing_arms(tcx, hir, false);
            // (Only a conditional written in the loop, `if c { break k; }`:
            // a `for` or `while` loop's own head test is no arm of the
            // code a student reads, and a macro's arms go on as its leg.)
            let written = |arm: &SourceArm| loop_branches.contains(&arm.branch) && match tcx.hir_node(arm.branch) {
                rustc_hir::Node::Expr(e) => match e.kind {
                    rustc_hir::ExprKind::If(..) => !e.span.is_desugaring(rustc_span::DesugaringKind::WhileLoop),
                    rustc_hir::ExprKind::Match(_, _, source) => source == rustc_hir::MatchSource::Normal,
                    _ => false,
                },
                _ => false,
            } && !is_macro_expansion(tcx.hir_span(arm.branch));
            let mut kept: Vec<SourceArm> = sample.leg.iter().copied().filter(|arm| continuations.contains(arm) && written(arm) && enclosing.contains(arm)).collect();
            // (A guarded arm's attempt: its pattern's bindings and its guard,
            // on a path the scrutinee's test sent there and no other arm of
            // the branch has taken; in a `match` written in the code, not a
            // macro's, `matches!(v, P if g)`.)
            if let Some(arm) = super::control::guarded_arm_attempt(tcx, hir, body.source_info(at).span).filter(|arm| decided.contains(&arm.branch)
                && !is_macro_expansion(tcx.hir_span(arm.branch)) && !sample.leg.iter().any(|a| a.branch == arm.branch)) { kept.push(arm); }
            if !kept.is_empty() { routes.in_arm.insert(index, kept); }
        }
        for (index, sample) in samples.iter().enumerate() {
            if !matches!(sample.boundary, LegBoundary::Cleanup(_)) { continue; }
            // (Only the cleanup of the scopes the exit leaves, inside the
            // loop or block it exits: not a drop after it, on the path the
            // exit continues on, `s = String::from("c")` past an inner loop.)
            let inside = |target: rustc_hir::HirId| point_locations(sample.output).iter()
                .all(|&l| tcx.hir_span(target).source_callsite().contains(body.source_info(l).span.source_callsite()));
            // (Not an arm that goes on as the leg it left, a loop's `break`
            // arm: the code after its exit is that leg's own.)
            let leaving = sample.leg.iter().filter(|arm| !returning_arms.contains(arm) && !continuations.contains(arm))
                .filter_map(|arm| match exit_rows_of(*arm)[..] { [(row, target)] if row < sample.row && inside(target) => Some((depth(arm), row)), _ => None })
                .max();
            if let Some((_, row)) = leaving { routes.exit_rows.insert(index, row); }
        }
        // A terminal of a `break` or `continue` ends only the places declared
        // inside the loop or block it leaves: a place declared outside goes
        // on past it (`let s = loop { … break String::from("done"); };`).
        routes.terminal_targets = terminals.iter().map(|(_, _, point)| {
            let at = *point_locations(*point).first()?;
            let hir = body.location_to_hir_id(at);
            let exit = std::iter::once(hir).chain(tcx.hir_parent_iter(hir).map(|(id, _)| id))
                .find_map(|id| exits.iter().find(|e| e.hir == id))?;
            matches!(exit.kind, ExitKind::Break | ExitKind::Continue).then_some(())?;
            exit.target.map(|t| tcx.hir_span(t).source_callsite())
        }).collect();
        routes.bindings = facts.bindings.locals.keys().copied().collect();
        routes.decl_spans = body.local_decls.iter_enumerated().map(|(l, d)| (l, d.source_info.span.source_callsite())).collect();
        // The loops and blocks an arm whose written exits are all `break`s
        // or `continue`s leaves: a path the model counts as returning (the
        // code past the target runs straight on to the function's end)
        // still meets the others there.
        for arm in &leaving_arms {
            let mut written = exits.iter().filter(|e| e.arm == Some(*arm)).peekable();
            if written.peek().is_none() { continue; }
            let targets: Option<Vec<rustc_span::Span>> = written.map(|e| match e.kind {
                ExitKind::Break | ExitKind::Continue => e.target.map(|t| tcx.hir_span(t).source_callsite()),
                _ => None,
            }).collect();
            if let Some(targets) = targets {
                if exits.iter().filter(|e| e.arm == Some(*arm)).all(|e| matches!(e.kind, ExitKind::Break)) {
                    if let Some(end) = targets.iter().map(|t| line_of(t.shrink_to_hi())).max() { routes.break_ends.insert(leg_label(&[*arm]), end); }
                }
                routes.break_targets.insert(leg_label(&[*arm]), targets);
            }
        }
        // Each written exit with the branches it leaves: a `return` or `?`
        // all of them, a `break` or `continue` those inside its target.
        routes.exits = exits.iter().map(|e| {
            let leaves = decided.iter().filter(|b| e.target.is_some_and(|t| t == **b || tcx.hir_parent_iter(**b).any(|(id, _)| id == t)))
                .map(|b| branch_key(*b)).collect();
            (*e, leaves)
        }).collect();
        routes.terminal_exits = terminals.iter().map(|(_, _, point)| {
            let at = *point_locations(*point).first()?;
            let hir = body.location_to_hir_id(at);
            std::iter::once(hir).chain(tcx.hir_parent_iter(hir).map(|(id, _)| id))
                .find_map(|id| exits.iter().position(|e| e.hir == id))
        }).collect();
        routes.runs = runs.clone();
        routes.never_returning_calls = never_returning.calls.clone();
        routes.cut_arms = facts.switches.iter().filter_map(|sw| Some(SourceArm { branch: sw.branch?, index: sw.arm? }))
            .filter(|arm| facts.legs.arm(*arm).is_some_and(|a| !a.exits.is_empty()
                && a.exits.iter().all(|p| point_locations(*p).iter().any(|l| never_returning.after.contains(&l.block)))))
            .map(|arm| (branch_key(arm.branch), arm.index)).collect();
        let loop_heads = for_loop_heads(tcx, &decided);
        routes.loop_heads = loop_heads.keys().cloned().collect();
        routes.loop_body = loop_heads.clone();
        // A `for` loop's `None` edge, where its iterator runs out, is taken
        // after the last pass: it is drawn on the loop's last line, where
        // the loop ends, not on the head row the desugared `match`'s span
        // names (the ends it carries happen there).
        let mut loop_exits: Vec<(rustc_middle::mir::BasicBlock, usize)> = Vec::new();
        for (index, sample) in samples.iter().enumerate() {
            let SegmentPoint::Edge { from, to } = sample.output else { continue };
            // (The `None` arm's `break` is the edge's target where MIR merged
            // that arm into the loop's exit block, or where the arm keeps a
            // block of its own for the iterator's release. Where the edge
            // leaves from that arm's `goto`, a `break` written in the body
            // goes to the same block: the edge names the loop's exit, #2020.
            // A loop with no such edge draws its exit block as before.)
            let merged = crate::facts::iterator_exhaustion(tcx, body, to).is_some();
            let breaks_out = crate::facts::iterator_exhaustion(tcx, body, from).is_some();
            if !merged && !breaks_out { continue; }
            let end = sample.leg.iter().filter_map(|arm| loop_heads.get(&branch_key(arm.branch))
                .filter(|(end, pass)| *pass != arm.index && *end > sample.row).map(|(end, _)| *end)).max();
            if let Some(end) = end {
                if merged {
                    routes.exit_rows.entry(index).or_insert(end);
                    routes.exhaustion_samples.insert(index);
                }
                if breaks_out && !loop_exits.contains(&(to.block, end)) { loop_exits.push((to.block, end)); }
            }
        }
        // #2020: the `None` edge goes to the block every `break` of the loop
        // goes to too, its exit. What that block (and the code it
        // dominates) does runs after the loop, but the desugaring spans its
        // first statements (the iterator's `StorageDead`) at the head: drawn
        // there, the state after the loop would be the head's line, through
        // the body ("may have been moved" above a move that breaks). They
        // are drawn at the loop's end, where they run.
        let dominators = body.basic_blocks.dominators();
        for (index, sample) in samples.iter().enumerate() {
            let Some(at) = point_locations(sample.output).first().copied() else { continue };
            let end = loop_exits.iter().filter(|(exit, end)| *end > sample.row && dominators.is_reachable(at.block)
                && dominators.dominates(*exit, at.block)).map(|(_, end)| *end).max();
            if let Some(end) = end {
                routes.exit_rows.entry(index).or_insert(end);
                routes.after_loop.insert(index);
            }
        }
        routes.loops = body_loops(tcx, function.body.expect_local());
        let def_id = function.body.expect_local();
        routes.cond_falls = cond_falls(tcx, def_id).into_iter().map(|(guard, row, path)| {
            // (A let-chain's or `while`'s loans passed to calls are stated
            // by the walk's notes; only a guard's are read here.)
            let uses = facts.loans.iter().filter(|info| matches!(path, CondPath::Guard(_))
                    && info.runs && info.issue.is_some_and(|at| guard.contains(body.source_info(at).span)))
                .filter_map(|info| {
                    let lender = info.lender_local?;
                    // (A loan of the place itself, not of what it points to.)
                    if info.lender.starts_with('*') { return None; }
                    // (The call the issued reference is passed to: an
                    // argument whose local the issue assigns.)
                    let issue = info.issue?;
                    let StatementKind::Assign(a) = &body[issue.block].statements.get(issue.statement_index)?.kind else { return None };
                    // (A reference stored in a binding, `r = &s` in the guard,
                    // outlives the guard: the binding states it.)
                    if !a.0.projection.is_empty() || body.local_decls[a.0.local].is_user_variable() { return None; }
                    // (Through the copies and reborrows of it MIR makes,
                    // `_9 = &(*_8)`, to an argument.)
                    let mut into: BTreeSet<Local> = BTreeSet::from([a.0.local]);
                    for _ in 0..4 {
                        let before = into.len();
                        for d in body.basic_blocks.iter() {
                            for st in &d.statements {
                                let StatementKind::Assign(b) = &st.kind else { continue };
                                let from = match &b.1 {
                                    Rvalue::Use(rustc_middle::mir::Operand::Copy(p) | rustc_middle::mir::Operand::Move(p)) => Some(p.local),
                                    Rvalue::Ref(_, _, p) if p.projection.first() == Some(&ProjectionElem::Deref) => Some(p.local),
                                    _ => None,
                                };
                                if from.is_some_and(|l| into.contains(&l)) && b.0.projection.is_empty() { into.insert(b.0.local); }
                            }
                        }
                        if into.len() == before { break; }
                    }
                    if into.iter().any(|l| body.local_decls[*l].is_user_variable()) { return None; }
                    let (call_at, receiver) = body.basic_blocks.iter_enumerated().find_map(|(bb, d)| match &d.terminator().kind {
                        TerminatorKind::Call { args, .. } => args.iter().position(|arg| arg.node.place().is_some_and(|p| into.contains(&p.local)))
                            .map(|i| (body.terminator_loc(bb), i == 0)),
                        _ => None,
                    })?;
                    let TerminatorKind::Call { func, fn_span, destination, .. } = &body[call_at.block].terminator().kind else { return None };
                    // (A loan the call's result can keep, `r = first(&v)` in
                    // the guard, outlives the guard: its holder states it,
                    // not the failed guard. Only loans that end in the guard.)
                    if destination.ty(body, tcx).ty.walk().any(|g| g.as_region().is_some()) { return None; }
                    let own_call = receiver && occurrence_protocol(tcx, body, call_at) == Some("closure-call");
                    let to = if own_call { None } else { Some(callee_name(tcx, func, *fn_span)?) };
                    Some(GuardUse { lender, mutable: info.kind == FactBorrowKind::Mut, to })
                }).collect();
            // (The moves and new referents the test's own code makes, by
            // their MIR sites, D82.3.)
            let inside = |ev: &Ev| guard.contains(body.source_info(ev.occurrence.at).span);
            let mut moves = Vec::new();
            let mut repoints = Vec::new();
            // (A test after `at` that can turn out false when it runs: a
            // switch of the test's own code reachable from it, other than one
            // on the variant of a value the test just built, `let Some(z) =
            // Some(k)`, which always matches.)
            let fails_after = |at: rustc_middle::mir::Location| {
                let built = |local: Local| body.basic_blocks.iter().flat_map(|d| &d.statements).any(|st| matches!(&st.kind,
                    StatementKind::Assign(a) if a.0.as_local() == Some(local) && matches!(a.1, Rvalue::Aggregate(..))));
                let known = |block: rustc_middle::mir::BasicBlock| match &body[block].terminator().kind {
                    TerminatorKind::SwitchInt { discr, .. } => discr.place().and_then(|d| body[block].statements.iter().rev().find_map(|st| match &st.kind {
                        StatementKind::Assign(a) if a.0 == d => match &a.1 { Rvalue::Discriminant(p) => Some(p.projection.is_empty() && built(p.local)), _ => Some(false) },
                        _ => None,
                    })).unwrap_or(false),
                    _ => true,
                };
                let mut seen = BTreeSet::new();
                let mut todo = vec![at.block];
                while let Some(block) = todo.pop() {
                    if !seen.insert(block) || !guard.contains(body.source_info(body.terminator_loc(block)).span) && block != at.block { continue; }
                    if matches!(body[block].terminator().kind, TerminatorKind::SwitchInt { .. }) && !known(block) { return true; }
                    todo.extend(body[block].terminator().successors());
                }
                false
            };
            for ev in facts.rows.iter().flat_map(|r| &r.facts).filter(|ev| inside(ev)) {
                match &ev.fact {
                    Fact::Move { path, to, in_macro: None } if !moves.contains(&(path.clone(), to.clone())) && fails_after(ev.occurrence.at) =>
                        moves.push((path.clone(), to.clone())),
                    Fact::Repoint { holder, new, .. } if !repoints.iter().any(|(h, _, _): &(String, Option<String>, BTreeSet<usize>)| h == holder) => {
                        let span = body.source_info(ev.occurrence.at).span;
                        let lenders = facts.loans.iter().filter(|l| new.contains(&l.loan)).filter_map(|l| l.lender_local).map(|l| l.as_usize()).collect();
                        repoints.push((holder.clone(), assigned_expr(tcx, def_id, guard, span), lenders));
                    }
                    _ => {}
                }
            }
            CondFall { path, fail_row: row, uses, moves, repoints }
        }).collect();
        // geoM (M1): an arm of a loop's test (a `for`'s or `while`'s body)
        // whose written exits are all `break`s: its path goes on past the
        // loop it leaves too, where the loop's exits meet.
        {
            let mut arms: Vec<SourceArm> = exits.iter().filter_map(|e| e.arm).filter(|a| !leaving_arms.contains(a)).collect();
            arms.sort_by_key(|a| (a.branch.local_id.as_usize(), a.index));
            arms.dedup();
            for arm in arms {
                let written: Vec<&HirExit> = exits.iter().filter(|e| e.arm == Some(arm)).collect();
                if written.is_empty() || !written.iter().all(|e| matches!(e.kind, ExitKind::Break)) { continue; }
                let Some(targets) = written.iter().map(|e| e.target.map(|t| tcx.hir_span(t).source_callsite())).collect::<Option<Vec<_>>>() else { continue };
                // (Only `break`s out of loops: a labelled block's are above.)
                if !targets.iter().all(|t| routes.loops.iter().any(|lp| lp.span == *t)) { continue; }
                if let Some(end) = targets.iter().map(|t| line_of(t.shrink_to_hi())).max() {
                    routes.break_ends.entry(leg_label(&[arm])).or_insert(end);
                }
            }
        }
        routes.diverging = body.basic_blocks.iter_enumerated().filter(|(b, data)| !data.is_cleanup && runs.contains(b))
            .filter_map(|(bb, data)| match &data.terminator().kind {
                TerminatorKind::Call { target: None, func, fn_span, .. } =>
                    Some((line_of(data.terminator().source_info.span), written_call(tcx, func, *fn_span),
                        body.terminator_loc(bb), starts_panic(tcx, func))),
                // (A call of a local closure whose MIR never returns, `h()`
                // for `let h = || -> String { panic!() }`, has a return edge
                // that never runs: it diverges too. It is named by the
                // closure's name as written, if any: never by `Fn::call`.)
                TerminatorKind::Call { fn_span, .. } if never_returning.calls.contains(&body.terminator_loc(bb)) =>
                    Some((line_of(data.terminator().source_info.span),
                        tcx.sess.source_map().span_to_snippet(*fn_span).ok().and_then(|s| written_callee(&s)).unwrap_or_default(),
                        body.terminator_loc(bb), false)),
                _ => None,
            }).collect();
        // rgap2 (D29, #1553): a call to a `-> !` function that isn't a
        // panic entry point (`fail()`, `quit(1)`, `spin()`, `app.die()`,
        // `process::exit`) ends its path there too, whether it unwinds, ends
        // the program or never ends. The places that still hold something to
        // drop there depart: what its cleanup drops if it can unwind (its
        // unwind drop records), or what that cleanup would drop if it can't
        // (`BodyFacts::never_return_drops`). (Not a place MIR knows holds
        // nothing to drop on that path: `o` of `let Some(x) = o else { … }`
        // is `None` there.) Its mark (`never_returns`) says what happens.
        routes.never_departures = routes.diverging.iter()
            .filter(|(_, _, _, panics)| !*panics)
            .flat_map(|&(_, _, at, _)| drop_records.iter().filter(move |d| d.route == DropRoute::Unwind && d.id.occurrence.exit == Some(at)
                && d.how != DropHow::NothingToDrop && !d.temporary).map(move |d| (at, d.place.local))
                .chain(facts.never_return_drops.iter().filter(move |(l, _)| *l == at).copied()))
            .collect();
        routes.never_on_shared_row = routes.diverging.iter()
            .filter(|(_, _, at, panics)| !*panics && panic_decided_on_its_row(tcx, body, at.block).is_some()).map(|d| d.2).collect();
        routes.panic_departures = routes.diverging.iter()
            .filter(|(_, _, at, panics)| *panics && panic_decided_on_its_row(tcx, body, at.block).is_none())
            .flat_map(|&(_, _, at, _)| drop_records.iter().filter(move |d| d.route == DropRoute::Unwind && d.id.occurrence.exit == Some(at)
                && d.how != DropHow::NothingToDrop && !d.temporary).map(move |d| (at, d.place.local)))
            .collect();
        {
            // (A back edge: an edge into a block that dominates its source.
            // It belongs to the loop whose written span holds the latch.)
            let doms = body.basic_blocks.dominators();
            // (MIR spans a loop's back edge with the loop expression; a
            // `continue`'s with its own, but its target is the loop's head,
            // whose `FalseUnwind` MIR spans with the loop expression.)
            let latches: Vec<(rustc_span::Span, rustc_span::Span, rustc_middle::mir::BasicBlock)> = body.basic_blocks.iter_enumerated()
                .filter(|(from, data)| runs.contains(from) && !data.is_cleanup)
                .filter_map(|(from, data)| data.terminator().successors().find(|to| runs.contains(to) && doms.dominates(*to, from))
                    .map(|to| (data.terminator().source_info.span.source_callsite(), body[to].terminator().source_info.span.source_callsite(), to)))
                .collect();
            for lp in &mut routes.loops {
                let mut heads = latches.iter().filter(|(span, head_span, _)| *span == lp.span || *head_span == lp.span).map(|(_, _, head)| *head);
                lp.head_at = heads.next().map(|head| head.start_location());
                lp.goes_round = lp.head_at.is_some();
                // (A `loop` gets past its end only if a block of it that
                // runs jumps out of it: its natural loop, the head and the
                // blocks that reach a back edge without passing the head,
                // has a running successor outside. One whose `break` no
                // path reaches, after `if true { continue; }`, never ends.
                // A loop with a `return` too keeps the written answer:
                // that exit leaves it as well.)
                if lp.bare && lp.ends && !lp.returns {
                    if let Some(head) = lp.head_at.map(|at| at.block) {
                        let running = |b: &rustc_middle::mir::BasicBlock| runs.contains(b) && !body.basic_blocks[*b].is_cleanup;
                        let preds = body.basic_blocks.predecessors();
                        let mut in_loop: BTreeSet<rustc_middle::mir::BasicBlock> = BTreeSet::from([head]);
                        let mut stack: Vec<rustc_middle::mir::BasicBlock> = preds[head].iter().copied()
                            .filter(|b| running(b) && doms.dominates(head, *b)).collect();
                        while let Some(b) = stack.pop() {
                            if !in_loop.insert(b) { continue; }
                            stack.extend(preds[b].iter().copied().filter(|p| running(p) && !in_loop.contains(p)));
                        }
                        lp.ends = in_loop.iter().any(|b| body.basic_blocks[*b].terminator().successors().any(|s| running(&s) && !in_loop.contains(&s)));
                    }
                }
            }
        }
        // D31 (b): a binding goes out of scope at the end of every pass
        // when its `StorageDead` is followed, to the loop's back edge, by
        // nothing but other scope ends (so the pass ends there), and its
        // `StorageLive` is on every path to that back edge (not in a branch
        // or a nested block that only some passes enter). (Not a `Drop` of
        // a place: that may be an assignment's drop of the old value, and
        // a parameter has no `StorageDead`.)
        {
            use rustc_middle::mir::{BasicBlock, StatementKind as Sk};
            let doms = body.basic_blocks.dominators();
            let mut lives: BTreeMap<Local, Vec<BasicBlock>> = BTreeMap::new();
            for (bb, data) in body.basic_blocks.iter_enumerated() {
                for st in &data.statements {
                    if let Sk::StorageLive(l) = st.kind { lives.entry(l).or_default().push(bb); }
                }
            }
            // (A scope end, or the unit a block hands its enclosing block.)
            let trivial = |stmts: &[rustc_middle::mir::Statement<'tcx>]| stmts.iter().all(|st| match &st.kind {
                Sk::StorageDead(_) | Sk::Nop => true,
                Sk::Assign(b) => matches!(&b.1, Rvalue::Use(rustc_middle::mir::Operand::Constant(c)) if c.const_.ty().is_unit()),
                _ => false,
            });
            let mut deads: BTreeMap<Location, (Local, bool)> = BTreeMap::new();
            for (dead_bb, data) in body.basic_blocks.iter_enumerated().filter(|(b, d)| runs.contains(b) && !d.is_cleanup) {
                for (at, st) in data.statements.iter().enumerate() {
                    let Sk::StorageDead(l) = st.kind else { continue };
                    if !routes.bindings.contains(&l) { continue; }
                    let Some(live) = lives.get(&l) else { continue };
                    // (Walk to the back edge, through scope ends only.)
                    let mut ends: Vec<(BasicBlock, BasicBlock)> = Vec::new();
                    let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
                    let mut stack = vec![dead_bb];
                    let mut ok = trivial(&data.statements[at + 1..]);
                    while ok {
                        let Some(bb) = stack.pop() else { break };
                        let blk = &body.basic_blocks[bb];
                        if bb != dead_bb && !trivial(&blk.statements) { ok = false; break; }
                        let next = match &blk.terminator().kind {
                            TerminatorKind::Goto { target } => *target,
                            TerminatorKind::Drop { target, .. } => *target,
                            TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => *real_target,
                            _ => { ok = false; break; }
                        };
                        if doms.dominates(next, bb) { ends.push((bb, next)); }
                        else if body.basic_blocks[next].is_cleanup || !seen.insert(next) { continue; }
                        else { stack.push(next); }
                    }
                    let ends_pass = ok && !ends.is_empty() && live.iter().all(|lb| ends.iter().all(|(e, _)| doms.dominates(*lb, *e)));
                    deads.insert(Location { block: dead_bb, statement_index: at }, (l, ends_pass));
                    if ends_pass {
                        // (Each local's pass is judged once, at its first
                        // pass-ending storage end.)
                        if !routes.pass_locals.insert(l) { continue; }
                        // D33: does every pass create l? A pass ends at a back
                        // edge of the loop's head, or leaves the loop through
                        // a written exit; one that gets there without passing
                        // l's `StorageLive` never had l.
                        let created = |b: BasicBlock| live.iter().all(|lb| doms.dominates(*lb, b));
                        let heads: BTreeSet<BasicBlock> = ends.iter().map(|(_, h)| *h).collect();
                        let partial = heads.iter().any(|&head| {
                            let real = |b: BasicBlock| runs.contains(&b) && !body.basic_blocks[b].is_cleanup;
                            let sources: Vec<BasicBlock> = body.basic_blocks.iter_enumerated()
                                .filter(|(b, d)| real(*b) && doms.dominates(head, *b) && d.terminator().successors().any(|s| s == head))
                                .map(|(b, _)| b).collect();
                            // (A written exit inside this loop that leaves the pass:
                            // a `return`, a `?`, or a `break`/`continue` of this
                            // loop or an enclosing one, never an inner loop's or
                            // a labeled block's. Its blocks are those whose MIR
                            // source spans lie in the exit expression. The
                            // `break` a `while` or `for` head desugars to isn't
                            // written: running out of items ends no pass.)
                            let lp = routes.loops.iter().find(|lp| lp.head_at.map(|at| at.block) == Some(head));
                            let in_exit = |b: BasicBlock, site: rustc_span::Span| {
                                let data = &body.basic_blocks[b];
                                data.statements.iter().map(|st| st.source_info.span).chain(std::iter::once(data.terminator().source_info.span))
                                    .any(|sp| site.contains(sp.source_callsite().with_parent(None)))
                            };
                            let leaves_by_exit = lp.is_some_and(|lp| routes.exits.iter().any(|(e, _)| {
                                let leaves = match e.kind {
                                    ExitKind::Return | ExitKind::Try | ExitKind::Diverge => true,
                                    ExitKind::Break | ExitKind::Continue => e.target
                                        .is_some_and(|t| tcx.hir_span(t).source_callsite().with_parent(None).contains(lp.span.with_parent(None))),
                                };
                                leaves && lp.body_span.with_parent(None).contains(e.site)
                                    && body.basic_blocks.indices().any(|b| real(b) && doms.dominates(head, b) && in_exit(b, e.site) && !created(b))
                            }));
                            leaves_by_exit || sources.iter().any(|b| !created(*b))
                        });
                        if partial { routes.pass_locals_partial.insert(l); }
                    }
                }
            }
            // txfix2: each location that falls through (no branch, no call)
            // to a binding's judged storage end gets that end's verdict for
            // that binding: a scope end's `Drop` before its `StorageDead`.
            for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(b, d)| runs.contains(b) && !d.is_cleanup) {
                for idx in 0..=data.statements.len() {
                    let (mut block, mut from) = (bb, idx);
                    let mut seen: BTreeSet<BasicBlock> = BTreeSet::new();
                    loop {
                        let blk = &body.basic_blocks[block];
                        for at in from..blk.statements.len() {
                            if let Some(&(l, ends)) = deads.get(&Location { block, statement_index: at }) {
                                routes.pass_deads.entry((Location { block: bb, statement_index: idx }, l)).or_insert(ends);
                            }
                        }
                        let next = match &blk.terminator().kind {
                            TerminatorKind::Goto { target } | TerminatorKind::Drop { target, .. } => *target,
                            TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => *real_target,
                            _ => break,
                        };
                        if body.basic_blocks[next].is_cleanup || !seen.insert(next) || seen.len() > 16 { break; }
                        (block, from) = (next, 0);
                    }
                }
            }
        }
        // Each block's position in reverse postorder (MIR order within a row).
        let mut rpo = vec![usize::MAX; body.basic_blocks.len()];
        for (position, block) in body.basic_blocks.reverse_postorder().iter().enumerate() {
            rpo[block.index()] = position;
        }
        // A branch's join location, and whether a location runs after it
        // (the join dominates it): where a leg's joined state begins.
        let joins_at = |branch: rustc_hir::HirId| facts.legs.join(branch);
        let dominates = |a: rustc_middle::mir::BasicBlock, b: rustc_middle::mir::BasicBlock| dominators.dominates(a, b);
        let after_join = |at: rustc_middle::mir::Location, join: rustc_middle::mir::Location| {
            if at.block == join.block { at.statement_index >= join.statement_index } else { dominators.dominates(join.block, at.block) }
        };
        // Short-circuit merges (`a && b`, `a || b` the facts don't draw as
        // branches): the left operand's switch and the first block both of
        // its successors reach. When they meet on the switch's own row, the
        // row ends in the merged state of the incoming edges.
        let mut short_merges: Vec<(rustc_middle::mir::Location, usize, Vec<SourceArm>, Vec<SegmentPoint>)> = Vec::new();
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            let TerminatorKind::SwitchInt { .. } = data.terminator().kind else { continue };
            let at = body.terminator_loc(block);
            let dbg = debug().model_dump.is_some();
            if facts.switches.iter().any(|s| s.edge.switch == at && s.branch.is_some()) { continue; }
            let hir = body.location_to_hir_id(at);
            let short = std::iter::once((hir, tcx.hir_node(hir))).chain(tcx.hir_parent_iter(hir)).take(4).find_map(|(_, node)| match node {
                rustc_hir::Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Binary(op, _, _)
                    if matches!(op.node, rustc_hir::BinOpKind::And | rustc_hir::BinOpKind::Or)) => Some(e.span),
                _ => None,
            });
            if dbg { eprintln!("DUMP short {at:?} op {short:?}"); }
            let Some(span) = short.filter(|span| !span.from_expansion()) else { continue };
            let reach = |from: rustc_middle::mir::BasicBlock| {
                let (mut seen, mut queue) = (Vec::new(), vec![from]);
                while let Some(b) = queue.pop() {
                    if seen.contains(&b) || body.basic_blocks[b].is_cleanup { continue; }
                    seen.push(b);
                    queue.extend(body.basic_blocks[b].terminator().successors());
                }
                seen
            };
            let succ: Vec<_> = data.terminator().successors().collect();
            let [a, b] = succ.as_slice() else { if dbg { eprintln!("DUMP short {at:?}: {} successors", succ.len()); } continue };
            let (ra, rb) = (reach(*a), reach(*b));
            let Some(&join) = ra.iter().filter(|x| rb.contains(x)).min_by_key(|x| rpo[x.index()]) else { if dbg { eprintln!("DUMP short {at:?}: no join"); } continue };
            // (Drawn where the operator expression ends.)
            let end_row = tcx.end_row_of(span).0;
            // (Only where the operands meet within the expression: in an
            // `if` or `while` condition they meet after the whole branch.)
            let join_data = &body.basic_blocks[join];
            let join_row = join_data.statements.first().map_or(join_data.terminator().source_info.span, |st| st.source_info.span);
            if join_row.from_expansion() || line_of(join_row) > end_row {
                if dbg { eprintln!("DUMP short {at:?}: join row {} past {end_row}", line_of(join_row)); }
                continue;
            }
            // Each incoming path's last sampled point: in the join's
            // predecessor, or up its chain of single predecessors.
            let preds = body.basic_blocks.predecessors();
            let last_in = |b: rustc_middle::mir::BasicBlock| samples.iter()
                .filter_map(|s| point_locations(s.output).last().copied().filter(|l| l.block == b).map(|l| (l.statement_index, s.output)))
                .max_by_key(|(i, _)| *i).map(|(_, p)| p);
            let incoming: Vec<SegmentPoint> = preds[join].iter().filter(|p| !body.basic_blocks[**p].is_cleanup).filter_map(|&p| {
                let (mut b, mut seen) = (p, BTreeSet::from([p]));
                loop {
                    if let Some(point) = last_in(b) { return Some(point); }
                    match preds[b].as_slice() { [only] if seen.insert(*only) => b = *only, _ => return None }
                }
            }).collect();
            // (The leg that runs the switch's block, or the join's.)
            // (The shortest: the leg that goes on past the expression.)
            let in_block = |b: rustc_middle::mir::BasicBlock| samples.iter()
                .filter(|s| point_locations(s.output).iter().chain(point_locations(s.input).iter()).any(|l| l.block == b))
                .map(|s| s.leg.clone()).min_by_key(Vec::len);
            let Some(leg) = in_block(join).or_else(|| in_block(block)) else {
                if dbg { eprintln!("DUMP short {at:?}: no leg"); }
                continue
            };
            if dbg { eprintln!("DUMP short merge {at:?} join {join:?} row {end_row} incoming {incoming:?}"); }
            short_merges.push((join.start_location(), end_row, leg, incoming));
        }
        let targets: Vec<_> = targets.iter().cloned().chain(short_merges).collect();
        // Rows whose code never runs (`BodyFacts::dead_lines`, the `else` of
        // an irrefutable `if let`): no sample observes them. They show the
        // checked path's state (as the facts' rows do), read after the
        // row's last instruction in MIR order.
        let mut dead_points: Vec<(usize, SegmentPoint)> = Vec::new();
        for &row in &facts.dead_lines {
            if samples.iter().any(|s| s.row == row) { continue; }
            let last = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
                .flat_map(|(block, data)| (0..=data.statements.len()).map(move |i| rustc_middle::mir::Location { block, statement_index: i }))
                .filter(|&at| line_of(body.source_info(at).span) == row && !body.source_info(at).span.from_expansion())
                .max_by_key(|at| (rpo[at.block.index()], at.statement_index));
            let Some(at) = last else { continue };
            let point = if at.statement_index < body.basic_blocks[at.block].statements.len() { SegmentPoint::After(at) } else { SegmentPoint::Before(at) };
            dead_points.push((row, point));
        }
        // The locals the code of each such row names (it can assign or move
        // them on the checked path).
        for (block, data) in body.basic_blocks.iter_enumerated() {
            if data.is_cleanup { continue; }
            for (i, stmt) in data.statements.iter().enumerate() {
                let row = line_of(stmt.source_info.span);
                if !dead_points.iter().any(|(r, _)| *r == row) { continue; }
                let mut names = NamedLocals::default();
                rustc_middle::mir::visit::Visitor::visit_statement(&mut names, stmt, rustc_middle::mir::Location { block, statement_index: i });
                routes.dead_row_locals.entry(row).or_default().extend(names.0);
            }
            let row = line_of(data.terminator().source_info.span);
            if dead_points.iter().any(|(r, _)| *r == row) {
                let mut names = NamedLocals::default();
                rustc_middle::mir::visit::Visitor::visit_terminator(&mut names, data.terminator(), body.terminator_loc(block));
                routes.dead_row_locals.entry(row).or_default().extend(names.0);
            }
        }
        // Each branch's depth in the HIR tree: legs list arms outer first.
        let mut nesting: Vec<(rustc_hir::HirId, usize)> = Vec::new();
        for sample in samples {
            for arm in &sample.leg {
                if !nesting.iter().any(|(b, _)| *b == arm.branch) {
                    nesting.push((arm.branch, tcx.hir_parent_iter(arm.branch).count()));
                }
            }
        }
        // Each arm's entry row (`arm_entry_row`).
        let mut arm_rows: Vec<(SourceArm, usize)> = Vec::new();
        for sample in samples {
            if let LegBoundary::ArmEntry(arm) = sample.boundary {
                if arm_rows.iter().any(|(a, _)| *a == arm) { continue; }
                if let Some(row) = arm_entry_row(tcx, arm) { arm_rows.push((arm, row)); }
            }
        }
        // Each branch expression's last row: where its arms meet in the
        // drawing (the `}` of `let v = if … { … } else { … };`).
        let mut end_rows: Vec<(rustc_hir::HirId, usize)> = Vec::new();
        for (branch, _) in &fork_rows {
            if let rustc_hir::Node::Expr(expr) = tcx.hir_node(*branch) {
                if (matches!(expr.kind, rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Match(_, _, rustc_hir::MatchSource::Normal))
                    || facts.short_circuit_branches.contains(branch))
                    && !expr.span.from_expansion()
                {
                    end_rows.push((*branch, tcx.end_row_of(expr.span).0));
                }
            }
        }
        // Each branch's region in MIR: its first switch and its join. A
        // sample strictly inside (dominated by the switch's block, not by
        // the join) runs on one of its arms, even when the facts give it the
        // leg the branch left (an arm's exit path before the join).
        let mut regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)> = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            let Some(join) = facts.legs.join(branch) else { continue };
            if !regions.iter().any(|(b, _, _)| *b == branch) { regions.push((branch, switch.edge.switch.block, join)); }
        }
        // (geo7d: a branch with no join, every arm of which leaves, `match n
        // { 3 => break j, _ => continue }`: its region is what its first
        // switch dominates. Only its bare arm's exit path is read off it
        // below; the others' samples already carry their arms.)
        let mut open_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock)> = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            if facts.legs.join(branch).is_some() || open_regions.iter().any(|(b, _)| *b == branch) { continue; }
            open_regions.push((branch, switch.edge.switch.block));
        }
        // An arm's exit path before the join (its drops and storage ends
        // after the arm's last row): the facts give those samples the leg
        // the branch left. A sample inside the region that only one arm's
        // entries reach runs on that arm.
        let mut exit_paths: BTreeMap<usize, SourceArm> = BTreeMap::new();
        let mut bare_arms: Vec<SourceArm> = Vec::new();
        let all_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, Option<rustc_middle::mir::Location>)> = regions.iter()
            .map(|&(b, s, j)| (b, s, Some(j))).chain(open_regions.iter().map(|&(b, s)| (b, s, None))).collect();
        for (branch, switch_block, join) in &all_regions {
            let mut entries: Vec<(SourceArm, rustc_middle::mir::BasicBlock)> = Vec::new();
            for sample in samples {
                let LegBoundary::ArmEntry(arm) = sample.boundary else { continue };
                if arm.branch != *branch { continue; }
                if let Some(at) = point_locations(sample.output).last() { entries.push((arm, at.block)); }
            }
            let reach = |from: rustc_middle::mir::BasicBlock| {
                let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
                while let Some(b) = queue.pop() {
                    // (Through the join too: a block every arm reaches, such
                    // as the `return` after it, runs on none of them alone.)
                    if body.basic_blocks[b].is_cleanup || !seen.insert(b) { continue; }
                    queue.extend(body.basic_blocks[b].terminator().successors());
                }
                seen
            };
            let reached: Vec<(SourceArm, BTreeSet<rustc_middle::mir::BasicBlock>)> = entries.iter().map(|(arm, b)| (*arm, reach(*b))).collect();
            // (An arm whose body runs no MIR of its own, `Err(_) =>
            // continue`, has no entry sample, and the switch edge into it
            // commits to no arm. When it is the branch's only arm with no
            // entry, the edges that commit to none enter it, up to the
            // branch's other tests and the other arms' entries; a block
            // only that path runs is on it. Its paths are followed on real
            // edges only (a `match` arm's false edge to the next arm's test
            // never runs) and never back through the branch's own switch (a
            // loop's next pass decides the branch again).)
            let arm_count = match tcx.hir_node(*branch) {
                rustc_hir::Node::Expr(e) => match e.kind {
                    rustc_hir::ExprKind::Match(_, arms, rustc_hir::MatchSource::Normal) => arms.len(),
                    rustc_hir::ExprKind::If(..) => 2,
                    _ => 0,
                },
                _ => 0,
            };
            let missing: Vec<usize> = (0..arm_count).filter(|i| !entries.iter().any(|(a, _)| a.index == *i)).collect();
            let mut bare: Option<(SourceArm, Vec<(SourceArm, BTreeSet<rustc_middle::mir::BasicBlock>)>)> = None;
            // (Only an arm that ends in its jump: an empty arm, `[] => {}`,
            // goes on to the join with the others.)
            if let Some(arm) = missing.first().filter(|_| missing.len() == 1).map(|&index| SourceArm { branch: *branch, index })
                .filter(|arm| arm_jump_row(tcx, *arm).is_some()) {
                let tests: BTreeSet<rustc_middle::mir::BasicBlock> = facts.switches.iter().filter(|s| s.branch == Some(*branch))
                    .map(|s| s.edge.switch.block).collect();
                let real_reach = |from: rustc_middle::mir::BasicBlock, stop: &BTreeSet<rustc_middle::mir::BasicBlock>| {
                    let (mut seen, mut queue) = (BTreeSet::new(), vec![from]);
                    while let Some(b) = queue.pop() {
                        if body.basic_blocks[b].is_cleanup || b == *switch_block || stop.contains(&b) || !seen.insert(b) { continue; }
                        queue.extend(super::rows::real_successor_blocks(body, b));
                    }
                    seen
                };
                let mut real: Vec<_> = entries.iter().map(|(a, b)| (*a, real_reach(*b, &BTreeSet::new()))).collect();
                let stop: BTreeSet<_> = tests.iter().copied().chain(entries.iter().map(|(_, b)| *b)).collect();
                for switch in facts.switches.iter().filter(|s| s.branch == Some(*branch) && s.arm.is_none()) {
                    if stop.contains(&switch.edge.successor) { continue; }
                    real.push((arm, real_reach(switch.edge.successor, &stop)));
                }
                bare = Some((arm, real));
            }
            for (index, sample) in samples.iter().enumerate() {
                if sample.leg.iter().any(|a| a.branch == *branch) { continue; }
                let Some(at) = point_locations(sample.output).first().copied() else { continue };
                if !dominates(*switch_block, at.block) || join.is_some_and(|j| after_join(at, j)) || at.block == *switch_block { continue; }
                if let Some((arm, real)) = &bare {
                    if only_reaching(real, &at.block) == Some(*arm) {
                        exit_paths.insert(index, *arm);
                        if !bare_arms.contains(arm) { bare_arms.push(*arm); }
                        continue;
                    }
                }
                if join.is_none() { continue; }
                if let Some(arm) = only_reaching(&reached, &at.block) { exit_paths.insert(index, arm); }
            }
        }
        // (A bare arm's path ends with its jump, `continue`, too.)
        for arm in &bare_arms {
            if arm_jumps.iter().any(|(a, _)| a == arm) { continue; }
            if let Some((row, target)) = arm_jump_row(tcx, *arm) {
                arm_jumps.push((*arm, row));
                jump_targets.push((*arm, target));
            }
        }
        // What runs on an arm's leg after the `break` or `continue` the arm
        // ends with, inside the loop or block it leaves, is that path's way
        // out: its drops and storage ends, which carry the closing braces of
        // the scopes they end, and the jump, which has no span of its own. It
        // runs as the path leaves, on the jump's row (sample -> row). Drawn
        // there, the arm's leg ends where its path leaves. (Code after the
        // loop a `break` leaves runs on its own rows.)
        for (index, sample) in samples.iter().enumerate() {
            let leg = canonical_sample_leg(sample, index, &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm);
            let Some(arm) = leg.last() else { continue };
            let Some(&(_, row)) = arm_jumps.iter().find(|(a, _)| a == arm) else { continue };
            let Some(&(_, target)) = jump_targets.iter().find(|(a, _)| a == arm) else { continue };
            let Some(at) = point_locations(sample.output).first().copied() else { continue };
            let span = body.source_info(at).span;
            if row < sample.row && (span.is_dummy() || target.contains(span.source_callsite())) {
                routes.exit_rows.entry(index).or_insert(row);
            }
        }
        // (The same for a drop the facts run only on one `break`'s or
        // `continue`'s way out (`Drop.early_exit`, its exit's row) on a leg
        // no arm of which ends in that jump, `while let (x, _) | (_, x) = u
        // { ..; break; }`: the value is dropped as the path leaves, so the
        // line ends there, not at the closing brace the drop is spanned at.)
        let early_drops: BTreeMap<rustc_middle::mir::Location, usize> = facts.rows.iter().flat_map(|r| &r.facts)
            .filter_map(|e| match &e.fact { Fact::Drop { early_exit: Some(row), at_reassign: false, .. } => Some((e.occurrence.at, *row)), _ => None }).collect();
        // (Only a `break`'s or `continue`'s: a `return`'s or `?`'s path
        // leaves the function, and its rows are its own.)
        // (And only a drop inside the loop or block the jump leaves, a
        // local of its body: a function local the `break` passes on to the
        // closing brace is dropped there, D47.1.)
        let mut jump_rows: BTreeMap<usize, Vec<rustc_span::Span>> = BTreeMap::new();
        for (x, _) in routes.exits.iter().filter(|(x, _)| matches!(x.kind, ExitKind::Break | ExitKind::Continue)) {
            if let Some(target) = x.target { jump_rows.entry(x.at.0).or_default().push(tcx.hir_span(target)); }
        }
        for (index, sample) in samples.iter().enumerate() {
            let Some(at) = point_locations(sample.output).first().copied() else { continue };
            let span = body.source_info(at).span.source_callsite();
            let Some(&row) = early_drops.get(&at).filter(|&&row| row < sample.row
                && jump_rows.get(&row).is_some_and(|targets| targets.iter().any(|t| t.contains(span)))) else { continue };
            // (Only where no other path ends the same value on the rows in
            // between: a `continue` arm's drop of it on the closing brace
            // keeps them.)
            let ends_local = |l: rustc_middle::mir::Location| -> Option<Local> {
                let data = &body.basic_blocks[l.block];
                match data.statements.get(l.statement_index) {
                    Some(st) => match st.kind { StatementKind::StorageDead(local) => Some(local), _ => None },
                    None => match &data.terminator().kind { TerminatorKind::Drop { place, .. } => Some(place.local), _ => None },
                }
            };
            let Some(local) = ends_local(at) else { continue };
            let others = samples.iter().any(|o| o.row > row && o.row <= sample.row
                && point_locations(o.output).first().is_some_and(|l| dominators.is_reachable(at.block) && dominators.is_reachable(l.block)
                    && !dominators.dominates(at.block, l.block) && ends_local(*l) == Some(local)));
            if !others { routes.exit_rows.entry(index).or_insert(row); }
        }
        // Branch rows for the renderer (see `BodyModel::branch_rows`).
        let mut branch_rows: BTreeMap<BranchId, (Option<usize>, Option<usize>)> = BTreeMap::new();
        for (branch, fork) in &fork_rows {
            let resumed_exit = resumes.iter().find(|(arm, _)| arm.branch == *branch).and_then(|(arm, _)| samples.iter()
                .filter(|s| s.boundary == LegBoundary::ArmExit(*arm)).map(|s| s.row).max());
            // (On the rows the samples are drawn: an arm's way out through
            // its `break` or `continue` is on the jump's row. A branch whose
            // every arm leaves that way has nothing to join.)
            let arms: Vec<SourceArm> = samples.iter().flat_map(|s| s.leg.iter().copied()).filter(|a| a.branch == *branch).collect();
            let all_jump = !arms.is_empty() && arms.iter().all(|a| arm_jumps.iter().any(|(j, _)| j == a));
            let loop_end = (loop_branches.contains(branch) && !all_jump).then(|| samples.iter().enumerate()
                .filter(|(_, s)| s.leg.iter().any(|a| a.branch == *branch && !continuations.contains(a)))
                .map(|(i, s)| routes.exit_rows.get(&i).copied().unwrap_or(s.row)).max()).flatten();
            // (Only where MIR has a join: when every arm returns, nothing joins.
            // Nor where every arm ends in a call that never returns, past
            // which MIR's join lies, `NeverReturning`.)
            let cut = facts.legs.join(*branch).is_some_and(|at| never_returning.after.contains(&at.block));
            if cut { routes.cut_joins.insert(branch_key(*branch)); }
            let end = end_rows.iter().find(|(b, _)| b == branch).map(|(_, end)| *end).filter(|_| facts.legs.join(*branch).is_some());
            let join = table.join_row(function.body, *branch).or(resumed_exit).or(loop_end).or(end).filter(|_| !cut)
                .map(|join| join_below_arms(*branch, join, &arm_ends, &end_rows));
            branch_rows.insert(crate::facts::draw_model::branch_key(*branch), (Some(*fork), join));
        }
        for (branch, _) in &fork_rows {
            let arms = match tcx.hir_node(*branch) {
                rustc_hir::Node::Expr(e) => match e.kind {
                    rustc_hir::ExprKind::Match(_, arms, _) => arms.len(),
                    rustc_hir::ExprKind::If(..) | rustc_hir::ExprKind::Loop(..) => 2,
                    // (A drawn short circuit: its operand runs or is skipped.)
                    rustc_hir::ExprKind::Binary(..) if facts.short_circuit_branches.contains(branch) => {
                        routes.short_circuits.insert(branch_key(*branch));
                        2
                    }
                    _ => 0,
                },
                rustc_hir::Node::LetStmt(_) => 2,
                _ => 0,
            };
            routes.arm_counts.insert(branch_key(*branch), arms);
            if let Some(dead) = table.dead_arms(function, *branch).filter(|d| !d.is_empty()) {
                routes.dead_arms.insert(branch_key(*branch), dead.clone());
            }
            // (geoM: a `match` with a guard: the borrow checker also checks
            // each later arm as reached after an earlier guard fails.)
            if let rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Match(_, match_arms, _), .. }) = tcx.hir_node(*branch) {
                if match_arms.iter().any(|a| a.guard.is_some()) { routes.guarded.insert(branch_key(*branch)); }
            }
            for index in 0..arms {
                if let Some(rows) = arm_own_rows(tcx, SourceArm { branch: *branch, index }) {
                    routes.arm_rows.insert((branch_key(*branch), index), rows);
                }
            }
            let Some(at) = facts.legs.join(*branch).filter(|at| !never_returning.after.contains(&at.block)) else { continue };
            routes.compiler_joins.insert(branch_key(*branch), line_of(body.source_info(at).span));
            let Some((_, Some(join))) = branch_rows.get(&branch_key(*branch)) else { continue };
            // (Only a conditional's join moved below its arms to the
            // expression's last row: a loop's rows past its head are its
            // body's, not code after a join.)
            let moved = !loop_branches.contains(branch) && end_rows.iter().any(|(b, end)| b == branch && end == join);
            if moved && *join > line_of(body.source_info(at).span) { routes.late_joins.push((at, *join)); }
        }
        // geo6 (b): the body's exit points and the routes its samples run on;
        // (a): the order its code runs in for drawing and the row plan read
        // from it. (Step A1: computed and dumped, `RV3_ROUTE_DUMP`; nothing
        // is drawn from them yet.)
        let exec_order = exec::ExecOrder::build(body, &routes.loops);
        let diverging_at: Vec<(rustc_middle::mir::Location, usize)> = routes.diverging.iter().map(|(row, _, at, _)| (*at, *row)).collect();
        let exit_inputs = exits::ExitInputs { tcx, body, legs: &facts.legs, decided: &decided, exits: &exits, loops: &routes.loops,
            diverging: diverging_at, samples, order: &exec_order,
            switches: facts.switches.iter().filter_map(|sw| Some((sw.edge.switch, sw.branch?, sw.arm))).collect() };
        let (mut exit_points, exits_unmapped, normal_paths) = exits::exit_points(&exit_inputs);
        let routed = exits::route_samples(&exit_inputs, &mut exit_points);
        // R2 (lfD): which ends no later code can observe before an early exit.
        let unblocked: Vec<Option<usize>> = end_occurrences.iter().map(|end| release_ends::end_before_exit(tcx, body, &exit_points, end)).collect();
        for (end, exit) in end_occurrences.iter_mut().zip(unblocked) { end.unblocked_exit = exit; }
        // lfI (K11): an end on one of several edges into an `else` (each a
        // failing test of a `&&` chain): on each other edge, the loan's end
        // that dominates that edge's test, which ended it before the test
        // ran (`take(wr)` in `if let Some(x) = o && { take(wr); true } &&
        // x > 5`), with its holder and call.
        {
            let doms = body.basic_blocks.dominators();
            let mut bypassed: Vec<(usize, Vec<(String, Option<String>, Option<String>)>)> = Vec::new();
            for (i, end) in end_occurrences.iter().enumerate() {
                if !end.conditional || !end.path.as_ref().is_some_and(|p| p.kind == PathKind::TestFails) { continue; }
                let at = end.occurrence.at;
                let Some(arm) = facts.entered(at, end.occurrence.successor) else { continue };
                let tests = release_ends::entry_tests(tcx, body, facts, arm);
                if !tests.iter().any(|(switch, _)| *switch == at) { continue; }
                let mut lines = Vec::new();
                for (switch, words) in tests.iter().filter(|(switch, _)| *switch != at) {
                    let earlier = end_occurrences.iter().enumerate().find(|(j, other)| *j != i && other.loan == end.loan
                        && other.reason == EndReason::LoanEnds && other.occurrence.at.block != switch.block
                        && doms.dominates(other.occurrence.at.block, switch.block));
                    if let Some((_, other)) = earlier {
                        let holder = other.holders.iter().find(|h| h.live || h.proven).or(other.holders.first()).map(|h| h.place.name.clone());
                        lines.push((words.clone(), holder, other.call_return.clone()));
                    }
                }
                if !lines.is_empty() { bypassed.push((i, lines)); }
            }
            for (i, lines) in bypassed { end_occurrences[i].bypassed = lines; }
        }
        // lfT (R5, G3): an end after a loop that its exits reach on paths
        // that differ (`take(loop { if c { break ra; } else { break rb; } })`):
        // on some exits the loan had already ended, by an end of it that
        // every path to that exit runs (MIR dominance; an end on a switch
        // edge counts where the edge is its successor's only way in). The
        // end's path is the exits it is live on; `bypassed` names the
        // others, with that earlier end's holder and call.
        {
            let doms = body.basic_blocks.dominators();
            let preds = body.basic_blocks.predecessors();
            let loops = release_ends::loop_break_exits(tcx, body, &runs);
            let reaches = |from: rustc_middle::mir::BasicBlock, to: rustc_middle::mir::BasicBlock| {
                let mut seen = BTreeSet::new();
                let mut work = vec![from];
                while let Some(b) = work.pop() {
                    if b == to { return true; }
                    if !seen.insert(b) { continue; }
                    work.extend(body[b].terminator().successors().filter(|s| runs.contains(s)));
                }
                false
            };
            let mut found: Vec<(usize, PathId, Vec<(String, Option<String>, Option<String>)>)> = Vec::new();
            for (i, end) in end_occurrences.iter().enumerate() {
                if end.reason != EndReason::LoanEnds || end.conditional || end.path.is_some() || !end.bypassed.is_empty() { continue; }
                let at = end.occurrence.at;
                let span = body.source_info(at).span.source_callsite();
                for (id, loop_span, exits) in &loops {
                    // (Exits the end comes after: the end is outside the loop,
                    // reached from every exit.)
                    if exits.len() < 2 || loop_span.source_callsite().contains(span)
                        || !exits.iter().all(|e| reaches(e.block, at.block)) { continue; }
                    let Some(words) = exits.iter().map(|e| release_ends::loop_exit_words(tcx, e.jump, e.exhaustion)).collect::<Option<Vec<_>>>() else { continue };
                    let Some(issue) = facts.loans.iter().find(|l| l.loan == end.loan).and_then(|l| l.issue) else { continue };
                    let mut live = Vec::new();
                    let mut ended = Vec::new();
                    let mut unissued = 0;
                    let mut uncertain = false;
                    for (exit, words) in exits.iter().zip(words) {
                        // (An exit the loan's borrow can't reach was never lent
                        // on (`break &mut third`'s loan, on the other exits);
                        // one it reaches without every path issuing it may or
                        // may not carry it, `ra = if local { &a } else { .. }`:
                        // nothing is said.)
                        if !reaches(issue.block, exit.block) { unissued += 1; continue; }
                        let earlier = end_occurrences.iter().find(|other| other.loan == end.loan && other.occurrence != end.occurrence
                            && other.reason == EndReason::LoanEnds && {
                                let block = match other.occurrence.successor {
                                    Some(to) if preds[to.block].len() == 1 => to.block,
                                    _ => other.occurrence.at.block,
                                };
                                doms.dominates(block, exit.block) && !doms.dominates(block, at.block)
                            });
                        match earlier {
                            Some(other) => {
                                let holder = other.holders.iter().find(|h| h.live || h.proven).or(other.holders.first()).map(|h| h.place.name.clone());
                                ended.push((words, holder, other.call_return.clone()));
                            }
                            None if doms.dominates(issue.block, exit.block) => live.push(words),
                            None => uncertain = true,
                        }
                    }
                    if uncertain || live.is_empty() || ended.is_empty() && unissued == 0 { continue; }
                    let path = PathId { branch: crate::facts::draw_model::branch_key(*id), arm: 0, kind: PathKind::LoopBreak,
                        words: Some(live.join(" or ")) };
                    found.push((i, path, ended));
                    break;
                }
            }
            for (i, path, ended) in found { end_occurrences[i].path = Some(path); end_occurrences[i].bypassed = ended; }
        }
        // (Where a sample's code is written: an arm entry on its arm's entry
        // row, `place`'s `entry_row`.)
        let preferred_row = |sample: &Sample| match sample.boundary {
            LegBoundary::ArmEntry(arm) => {
                let fork = fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r).filter(|fork| sample.row < *fork);
                arm_rows.iter().find(|(a, _)| *a == arm).map(|(_, r)| *r)
                    .filter(|r| *r <= sample.row || fork.is_some()).or(fork).unwrap_or(sample.row)
            }
            _ => sample.row,
        };
        let row_inputs: Vec<exec::RowInput> = routed.iter().filter_map(|r| {
            let sample = &samples[r.sample];
            let at = point_locations(sample.output).first().copied()?;
            Some(exec::RowInput { key: exec::ObservationKey { sample: r.sample, exit: r.exit.map(|e| e.0) }, point: sample.output,
                preferred: preferred_row(sample), route: leg_label(&r.route), pinned: None,
                capture: facts.capture.contains(&at), exempt: facts.floor_exempt.contains(&at) })
        }).collect();
        // (An exit's tail is pinned to the row its departure is drawn on.)
        let departure_row = |e: &exits::ExitPoint, rows: &BTreeMap<exec::ObservationKey, usize>| e.departure_samples.iter()
            .filter_map(|&s| rows.get(&exec::ObservationKey { sample: s, exit: None })).max().copied();
        let drawn_rows = exec::DrawnRows::place(&exec_order, row_inputs, |input, rows| {
            let e = &exit_points[input.key.exit? as usize];
            Some(departure_row(e, rows).unwrap_or(e.row))
        });
        for e in &mut exit_points {
            if let Some(row) = e.departure_samples.iter().filter_map(|&s| drawn_rows.get(exec::ObservationKey { sample: s, exit: None })).max() { e.row = row; }
        }
        if debug().route_dump {
            let loc = |l: &rustc_middle::mir::Location| format!("{l:?}");
            let locs = |ls: &BTreeSet<rustc_middle::mir::Location>| ls.iter().map(loc).collect::<Vec<_>>().join(",");
            eprintln!("RV3_ROUTE fn {body_name} line {} acyclic {} loops {}", function.line, exec_order.acyclic,
                exec_order.loops.iter().map(|lp| format!("{:?}:{}->{:?}", lp.head, lp.blocks.len(), lp.exits)).collect::<Vec<_>>().join(" "));
            for (arm, point) in facts.legs.entries() { eprintln!("RV3_ARM_ENTRY {} {point:?}", leg_label(&[arm])); }
            for (arm, point) in facts.legs.exits() { eprintln!("RV3_ARM_EXIT {} {point:?}", leg_label(&[arm])); }
            for sw in &facts.switches { eprintln!("RV3_SWITCH {:?}->{:?} branch {:?} arm {:?}", sw.edge.switch, sw.edge.successor, sw.branch.map(|b| b.local_id), sw.arm); }
            for e in &exit_points {
                eprintln!("RV3_EXIT {} {:?} L{}:{} row {} target {:?} route [{}] own [{}] departure [{}] samples {:?} tail [{}] stops [{}] code_stop {} hir {:?}",
                    e.id.0, e.kind, e.written.0, e.written.1, e.row, e.target, leg_label(&e.route), locs(&e.own),
                    e.departure.iter().map(|(f, t)| format!("{f:?}->{t:?}")).collect::<Vec<_>>().join(","), e.departure_samples,
                    locs(&e.tail), locs(&e.stops), e.stopped_at_code, e.hir.map(|h| h.local_id));
            }
            for (e, why) in &exits_unmapped {
                eprintln!("{} {:?} L{}:{} {why}", if *why == "never runs" { "RV3_EXIT_DEAD" } else { "RV3_EXIT_UNMAPPED" }, e.kind, e.at.0, e.at.1);
            }
            // (Tails against rows.rs's rule 4: every location a `break`'s,
            // `return`'s or `?`'s path runs there is on its exit's tail.)
            for (at, owners) in &facts.row_exit_paths {
                for x in owners {
                    let exit = exit_points.iter().filter(|e| e.own.contains(x) || e.departure.iter().any(|(f, _)| f == x)).min_by_key(|e| e.own.len());
                    let covered = exit.is_some_and(|e| e.tail.contains(at) || e.own.contains(at));
                    eprintln!("RV3_ROWEXIT {at:?} exit {x:?} {} {} covered {covered}", exit.map_or("none".to_owned(), |e| format!("{:?} {}", e.kind, e.id.0)),
                        if normal_paths.contains(at) { "shared" } else { "own" });
                }
            }
            for r in &routed {
                let s = &samples[r.sample];
                let key = exec::ObservationKey { sample: r.sample, exit: r.exit.map(|e| e.0) };
                let old = canonical_sample_leg(s, r.sample, &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm);
                eprintln!("RV3_OBS {} {:?} {:?} topo {:?} raw [{}] route [{}] exit {} pref {} drawn {} old [{}]{}", r.sample, s.output, s.boundary, exec_order.key(s.output),
                    leg_label(&s.leg), leg_label(&r.route), r.exit.map_or("-".to_owned(), |e| e.0.to_string()), preferred_row(s),
                    drawn_rows.get(key).map_or("-".to_owned(), |r| r.to_string()), leg_label(&old),
                    if exit_paths.contains_key(&r.sample) { " exit_path" } else { "" });
            }
            for (route, a, ra, b, rb) in &drawn_rows.inversions {
                eprintln!("RV3_ROW_ORDER [{route}] {} {:?} row {ra} then {} {:?} row {rb}", a.sample, a.exit, b.sample, b.exit);
            }
        }
        routes.routed = routed.clone();
        routes.exit_points = exit_points.clone();
        // Per place: boundaries, intervals per leg, forks, holes.
        // (Task A: every observation is a site of the body's arena.)
        let mut arena = SiteArena::default();
        let groups: BTreeMap<&str, BTreeSet<PlaceId>> = facts.columns.iter()
            .fold(BTreeMap::new(), |mut acc, c| { acc.entry(c.name.as_str()).or_default().insert(c.place.clone()); acc });
        let mut places = PlaceModels::default();
        let mut places_by_local = PlaceModels::default();
        for (&name, ids) in &groups {
            let ids: Vec<_> = ids.iter().cloned().collect();
            let set: BTreeSet<_> = ids.iter().map(|id| id.local).collect();
            // One place per MIR local: same-name bindings stay apart.
            for id in &ids {
                let only = BTreeSet::from([id.local]);
                let column = RowPlanColumn { places: std::slice::from_ref(id), synthetic: None };
                let model = Self::place(name, column, &only, samples, &by_sample, &ctx, &fork_rows,
                    extra.get(name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &Default::default(), &mut arena);
                if ids.len() == 1 { places.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model.clone()); }
                places_by_local.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
            }
            if ids.len() > 1 {
                // Presentation groups retain the exact set of compiler places.
                let column = RowPlanColumn { places: &ids, synthetic: None };
                let model = Self::place(name, column, &set, samples, &by_sample, &ctx, &fork_rows,
                    extra.get(name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &Default::default(), &mut arena);
                places.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
            }
        }
        // The columns registration draws several locals in: a place for
        // exactly those locals (its column's own, `column_place`).
        let mut places_by_locals = PlaceModels::default();
        for (name, ids) in shared {
            if places.contains_key(ids) || places_by_locals.contains_key(ids) { continue; }
            let set = ids.iter().map(|p| p.local).collect();
            let column = RowPlanColumn { places: ids, synthetic: None };
            let model = Self::place(name, column, &set, samples, &by_sample, &ctx, &fork_rows,
                extra.get(name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &Default::default(), &mut arena);
            places_by_locals.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
        }
        places_by_local.order_for_display();
        places_by_locals.order_for_display();
        // M0: the identity census (`IdentityCensus`).
        let mut identity = IdentityCensus::default();
        // M0 item 4: what each reference column can contain at each cell.
        let column_places: BTreeMap<PlaceId, Place<'tcx>> = facts.columns.iter().filter_map(|c|
            Some((c.place.clone(), mir_place(tcx, body, &c.place)?))).collect();
        // (Each branch's join, by its key: an arm leg's cell on the edge into
        // its own branch's join observes that arm's value, not the join's,
        // which merges every arm's: `edge_value_location`.)
        let branch_joins: BTreeMap<BranchId, rustc_middle::mir::Location> = facts.switches.iter().filter_map(|s| s.branch)
            .filter_map(|branch| Some((branch_key(branch), facts.legs.join(branch)?))).collect();
        // (Only on a row of the arm's own: where a sibling arm is observed on
        // the same row, `if c { &a } else { &b }` on one line, the row's
        // marks state the joined value.)
        let observed_at = |cells: &BTreeMap<(Leg, usize), CellRef>, (leg, row): &(Leg, usize), cref: CellRef| {
            let parent = leg.parent();
            let branch = leg.0.last().map(|(b, _)| b);
            let join = branch.and_then(|b| branch_joins.get(b));
            // (fubatch2 item 1: a sibling arm that leaves for the same join
            // on this row too; not one only entered here, the arm after a
            // guard that turned out false on this row, whose path the arm
            // that matched doesn't carry.)
            let sibling = |((l, r), c): (&(Leg, usize), &CellRef)| r == row && l != leg
                && l.parent() == parent && l.0.last().map(|(b, _)| b) == branch
                && matches!(c, CellRef::Point(SegmentPoint::Edge { to, .. }) if Some(to) == join);
            match cref {
                CellRef::Point(SegmentPoint::Edge { from, to }) if join == Some(&to) && !cells.iter().any(sibling) =>
                    edge_value_location(body, from, to),
                CellRef::Point(point) => point_location(body, point),
                CellRef::Join(branch) => joins_at(branch),
            }
        };
        for model in places.values_mut().chain(places_by_local.values_mut()) {
            let [local] = model.locals.iter().copied().collect::<Vec<_>>()[..] else { continue };
            let Some(&column) = arena.places[model.place_ix.0 as usize].typed.first().and_then(|p| column_places.get(p)) else { continue };
            if !column.ty(body, tcx).ty.is_ref() {
                for (key, cref) in &model.cell_after {
                    let Some(at) = observed_at(&model.cell_after, key, *cref) else { continue };
                    let targets = flow.at(at).reference_targets(column, at, &facts.call_relationships);
                    if targets.iterator && targets.unknown.is_empty() && !targets.targets.is_empty() {
                        let targets: Option<Vec<_>> = targets.targets.iter().map(|target|
                            reference_target(tcx, body, facts, &flow, target, None)).collect();
                        if let Some(targets) = targets { model.iterator_contents.insert(key.clone(), targets); }
                    }
                    let mut stored = Vec::new();
                    for (component, targets) in flow.at(at).reference_components(column, at, &facts.call_relationships) {
                        if !targets.unknown.is_empty() || targets.targets.is_empty() { continue; }
                        let Some(label) = reference_place_phrase(tcx, body, facts, component) else { continue };
                        // A callee summary describes a variant's reference
                        // conditional on that variant existing. Enumerating
                        // both Result payloads does not prove both are stored.
                        let optional = targets.absent || component.projection.iter()
                            .any(|p| matches!(p, ProjectionElem::Downcast(..)));
                        let pointee = component.ty(body, tcx).ty.builtin_deref(true);
                        let targets: Option<Vec<_>> = targets.targets.iter().map(|target|
                            reference_target(tcx, body, facts, &flow, target, pointee)).collect();
                        if let Some(targets) = targets {
                            stored.push(StoredReference { component: EndPlace::with_phrase(tcx, component, label), targets, optional });
                        }
                    }
                    if !stored.is_empty() { model.carried_contents.insert(key.clone(), stored); }
                }
                continue;
            }
            for b in &mut model.boundaries {
                let Some(at) = b.at else { continue };
                if let Some(StatementKind::Assign(a)) = body[at.block].statements.get(at.statement_index).map(|st| &st.kind) {
                    b.parent_store = a.0.local == column.local && a.0.projection.len() < column.projection.len()
                        && !a.0.projection.contains(&ProjectionElem::Deref)
                        && super::flow::encloses_place(&a.0, &column);
                }
            }
            // (A trunk row with arms of its own: its cell after the row is the
            // table's merged state, not one sample.)
            let branching: BTreeSet<usize> = model.cell_after.keys().filter(|(leg, _)| !leg.is_empty()).map(|(_, row)| *row).collect();
            let mut observations: BTreeMap<_, Vec<_>> = model.cell_after.iter().filter(|((leg, row), _)| !leg.is_empty() || !branching.contains(row)).filter_map(|(key, cref)| {
                let at = observed_at(&model.cell_after, key, *cref)?;
                Some((key.clone(), vec![at]))
            }).collect();
            for row in &facts.rows {
                if !row.provenance_points.is_empty() && table.cell(function, &PlaceId::new(tcx, column), row.line, row.line)
                    .is_some_and(|cell| cell.local == Some(local)) {
                    observations.insert((Leg::default(), row.line), row.provenance_points.clone());
                }
            }
            // (What the column can contain at these MIR points, from the
            // value flow, or why it isn't known.)
            let resolve = |points: &[rustc_middle::mir::Location]| {
                let mut targets = super::flow::ReferenceTargets::default();
                let mut raw = super::flow::Provenance::default();
                for &at in points {
                    targets.add(flow.at(at).reference_targets(column, at, &facts.call_relationships));
                    raw.add(flow.at(at).value(column, at, super::flow::Stop::Contents));
                }
                let mut contents = Vec::new();
                // (A constant's data is a referent too, G5's "can refer to
                // "a" or "b"", when every constant is named.)
                let constants: Option<Vec<_>> = targets.constants.iter().map(|&c| constant_target(tcx, body, c)).collect();
                if let Some(constants) = constants.filter(|c| !c.is_empty()) {
                    targets.unknown.remove("constant reference");
                    contents.extend(constants);
                }
                let mut why = targets.unknown.first().copied();
                for target in &targets.targets {
                    let Some(target) = reference_target(tcx, body, facts, &flow, target, column.ty(body, tcx).ty.builtin_deref(true)) else {
                        why = Some("unnamed referent"); continue;
                    };
                    contents.push(target);
                }
                if contents.is_empty() && why.is_none() { why = Some("no reference target"); }
                (why.map_or_else(|| Ok(contents), Err), targets, raw)
            };
            let mut contents: BTreeMap<_, _> = observations.iter().map(|(key, points)| {
                let (contents, targets, raw) = resolve(points);
                if debug().flow_dump {
                    eprintln!("FLOW {} {key:?} at {points:?} {column:?} -> {contents:?} {raw:?}", model.name);
                }
                *identity.contents.entry(contents.as_ref().err().copied().unwrap_or("known").to_owned()).or_default() += 1;
                *identity.provenance.entry(raw.class()).or_default() += 1;
                *identity.reference_provenance.entry(targets.class()).or_default() += 1;
                (key.clone(), contents.ok())
            }).collect();
            // (S2: on a row where an arm stores its value into the binding
            // before its `let` finishes, the row's cell after can be the
            // join's, where every arm's value meets: the marks there state
            // the arm's own value, the contents just after its store.)
            let mut staged: BTreeMap<(Leg, usize), Vec<rustc_middle::mir::Location>> = BTreeMap::new();
            for b in model.boundaries.iter().filter(|b| b.staged.is_some()) {
                if let Some(at) = b.at.and_then(|at| point_location(body, SegmentPoint::After(at))) {
                    staged.entry((b.leg.clone(), b.row)).or_default().push(at);
                }
            }
            for (key, points) in staged {
                if let (Ok(targets), _, _) = resolve(&points) { contents.insert(key, Some(targets)); }
            }
            // (An or-pattern's alternatives each store the binding on one
            // row and leg, `(Some(ref x), _) | (_, Some(ref x))`: the row's
            // cell after is one of them, sampled last; what the binding can
            // refer to after the row is any of theirs.)
            let mut stores: BTreeMap<(Leg, usize), Vec<rustc_middle::mir::Location>> = BTreeMap::new();
            for b in model.boundaries.iter().filter(|b| b.staged.is_none() && (b.effects.contains(&EffectKind::Init) || b.effects.contains(&EffectKind::Repoint))) {
                if let Some(at) = b.at { stores.entry((b.leg.clone(), b.row)).or_default().push(at); }
            }
            // (rtfix1 F5: an alternative tried after an earlier one failed,
            // `Ok(ref mut s) | Err(ref mut s) if …`, is sampled on a leg that
            // extends the first alternative's: it stores the binding on the
            // same row, so the shorter leg's mark can refer to either.)
            let nested: Vec<((Leg, usize), Vec<rustc_middle::mir::Location>)> = stores.iter()
                .map(|((leg, row), _)| ((leg.clone(), *row), stores.iter()
                    .filter(|((other, r), _)| r == row && other.0.len() > leg.0.len() && other.0.starts_with(&leg.0))
                    .flat_map(|(_, more)| more.iter().copied()).collect()))
                .collect();
            // (Each of those stores is how a path into the row's arm gets
            // the binding, the later one after the earlier alternative's
            // guard failed: what the binding can refer to there is any of
            // theirs, even where the CFG lets one store reach the other.)
            let mut tried_after: BTreeSet<(Leg, usize)> = BTreeSet::new();
            for (key, more) in nested {
                if more.is_empty() { continue; }
                if let Some(ats) = stores.get_mut(&key) { ats.extend(more); tried_after.insert(key); }
            }
            for (key, ats) in stores {
                let alternatives = ats.len() > 1 && (tried_after.contains(&key) || ats.iter().enumerate().all(|(i, &a)| ats[i + 1..].iter().all(|&b|
                    !reaches_in_pass(body, a, b) && !reaches_in_pass(body, b, a))));
                if !alternatives { continue; }
                let points: Vec<_> = ats.iter().filter_map(|&at| point_location(body, SegmentPoint::After(at))).collect();
                if points.len() != ats.len() { continue; }
                if let (Ok(targets), _, _) = resolve(&points) {
                    contents.insert(key.clone(), Some(targets));
                    model.alternative_stores.insert(key);
                }
            }
            // (fubatch2 item 1, #1068: an arm whose code is entered by more
            // than one path, an `else` reached both when a let-chain's
            // pattern fails and after its later condition assigned `r = &s`
            // and turned out false, or the arm after a failed guard: a row
            // observed on one of those paths only, before they meet, leaves
            // the lane holding what every path brings to where they meet,
            // the next row's input, which a path that runs reaches without
            // passing that observation.
            // What the reference can refer to over the stroke is then any
            // of theirs, as the failed test's mark says. Not where the next
            // input is at or past the join of a branch the lane is an arm
            // of: there the other paths are the sibling arms', which the
            // arm's own lane doesn't carry.)
            let dominators = body.basic_blocks.dominators();
            let merged: Vec<((Leg, usize), Vec<rustc_middle::mir::Location>)> = contents.keys()
                .filter(|(leg, _)| !leg.is_empty())
                .filter_map(|key| {
                    let (leg, row) = key;
                    let points = observations.get(key)?;
                    let (_, next) = model.cell_before.range((leg.clone(), row + 1)..=(leg.clone(), usize::MAX)).next()?;
                    let next = point_location(body, *next)?;
                    let past_join = leg.0.iter().filter_map(|(b, _)| branch_joins.get(b)).any(|join| join.dominates(next, dominators));
                    (!past_join && !points.is_empty() && reached_around(body, points, next))
                        .then(|| (key.clone(), points.iter().copied().chain([next]).collect()))
                })
                .collect();
            for (key, points) in merged {
                if !matches!(contents.get(&key), Some(Some(_))) || model.alternative_stores.contains(&key) { continue; }
                if let (Ok(targets), _, _) = resolve(&points) { contents.insert(key, Some(targets)); }
            }
            model.contents = contents;
        }
        // Registration can share one column across successive loop bindings
        // with the same spelling. Select the MIR local from each cell before
        // resolving its value; a display name cannot select the reference.
        for model in places.values_mut().chain(places_by_locals.values_mut()).filter(|m| m.locals.len() > 1) {
            for (key, cref) in &model.cell_after {
                let CellRef::Point(point) = *cref else { continue };
                let ids = &arena.places[model.place_ix.0 as usize].typed;
                let column = RowPlanColumn { places: ids, synthetic: None };
                let Some(local) = table.row_plan_cell(function, column, point).and_then(|c| c.cell.ok()).and_then(|c| c.local) else { continue };
                let Some(&column) = ids.iter().find(|p| p.local == local).and_then(|p| column_places.get(p)) else { continue };
                if !column.ty(body, tcx).ty.is_ref() { continue; }
                let Some(at) = observed_at(&model.cell_after, key, *cref) else { continue };
                let targets = flow.at(at).reference_targets(column, at, &facts.call_relationships);
                let contents = (targets.unknown.is_empty() && targets.constants.is_empty() && !targets.targets.is_empty())
                    .then(|| targets.targets.iter().map(|target| reference_target(tcx, body, facts, &flow, target,
                        column.ty(body, tcx).ty.builtin_deref(true))).collect::<Option<Vec<_>>>()).flatten();
                model.contents.insert(key.clone(), contents);
            }
        }
        let synthetic = facts.temporary_places();
        let mut temporaries: BTreeMap<usize, TempPlaceModel> = BTreeMap::new();
        for temp in &facts.temps {
            let place = PlaceId { local: temp.local, projection: Vec::new() };
            let name = synthetic_name(&place);
            let extended = temp.extended || temp.extension.is_some();
            let for_loop_call = temp.created_at.iter().filter_map(|&at| producing_call(body, at))
                .find(|&call| occurrence_protocol(tcx, body, call) == Some("for-loop"));
            temporaries.insert(temp.local.index(), TempPlaceModel {
                local: temp.local.index(),
                name,
                row: temp.created_line,
                extended,
                held_by: temp.held_by.clone(),
                what: temp.what.clone(),
                returned_by: temp.returned_by.clone(),
                returned_by_call: temp.returned_by_call,
                iterator: temp.iterator_binding.is_some(),
                for_loop_call,
                for_loop_inputs: for_loop_call.map(|call| call_operand_stores(body, call)).unwrap_or_default(),
                statement_scope: temp.statement_scope,
                needs_drop: temp.needs_drop,
                created: created_temps.contains(&temp.local),
                created_at: temp.created_at.clone(),
                moves: temp.moves.iter().filter(|m| m.from.local == temp.local).map(|m| TempMoveModel {
                    at: m.at, whole: m.from.projection.is_empty(),
                    part: m.field.clone().filter(|_| !m.from.projection.is_empty()),
                    to: m.to.clone(), after: m.after, staged_in: staged_in(tcx, body, facts, m),
                    staged_takes: staged_takes(tcx, body, facts, m),
                }).collect(),
            });
        }
        let mut synthetic_types = BTreeMap::new();
        for place in &synthetic {
            let name = synthetic_name(place);
            if let Some(ty) = transient_ty(tcx, body, place) {
                synthetic_types.insert(place.clone(), super::semantics::ValueType::of(tcx, typing_env, ty));
            }
            temporaries.entry(place.local.index()).or_insert_with(|| TempPlaceModel {
                local: place.local.index(),
                name: name.clone(),
                row: facts.rows.iter().find_map(|r| r.facts.iter().any(|ev| matches!(&ev.fact, Fact::TempDrop { place: p, .. } if p == place)).then_some(r.line)).unwrap_or(function.line),
                extended: facts.temporary(place.local).is_some_and(|t| t.extended || t.extension.is_some()),
                held_by: facts.temporary(place.local).map_or_else(Vec::new, |t| t.held_by.clone()),
                what: facts.rows.iter().flat_map(|r| &r.facts).find_map(|ev| match &ev.fact {
                    Fact::TempDrop { place: p, what, .. } if p.local == place.local => Some(what.clone()), _ => None,
                }).unwrap_or_default(),
                returned_by: None, returned_by_call: None, iterator: false, for_loop_call: None, for_loop_inputs: Vec::new(), statement_scope: false, needs_drop: true, created: false, moves: Vec::new(),
                created_at: Vec::new(),
            });
            let column = RowPlanColumn { places: std::slice::from_ref(place), synthetic: Some(place) };
            let locals = BTreeSet::from([place.local]);
            // (#2029: the moves out of the temporary that leave nothing in it
            // that needs drop, `TempMove::after`: the root's own remainder.)
            // (And where it is made: a loop's next pass makes it anew.)
            let emptied: (BTreeSet<rustc_middle::mir::Location>, BTreeSet<rustc_middle::mir::Location>) = facts.temporary(place.local)
                .filter(|_| place.projection.is_empty())
                .map(|t| (t.moves.iter().filter(|m| m.from.local == t.local && m.after == super::schema::TempValue::Empty).map(|m| m.at).collect(),
                    t.created_at.iter().copied().collect()))
                .unwrap_or_default();
            let model = Self::place(&name, column, &locals, samples, &by_sample, &ctx, &fork_rows,
                extra.get(&name).map_or(&[][..], Vec::as_slice), &terminals, table, function, &joins_at, &continuations, &rpo, &loop_branches, &resumes, &branch_rows, &targets, &arm_rows, &end_rows, &nesting, &returning_arms, &regions, &dominates, &after_join, &dead_points, &exit_storage_ends, &exit_paths, &inherited_ends, &arm_ends, &arm_jumps, &let_bindings, &reinit_fields, &routes, &emptied, &mut arena);
            places.insert(arena.places[model.place_ix.0 as usize].typed.clone(), model);
        }
        places.order_by(|a, b| a.name.cmp(&b.name));
        places.index = places.entries.iter().enumerate().map(|(i, p)| (arena.places[p.place_ix.0 as usize].typed.clone(), i)).collect();
        // D1: tag arm transfers that write into a conditional's staging
        // temporary when MIR assigns the visible destination only at the
        // common assignment after the branches join (`Join::changes`'s
        // `result_store`). Only transfers whose LHS temporary actually feeds
        // `result_store` are staged (so a direct assignment inside a branch's
        // short-circuit condition, `{ h = H(&a); d }`, is never marked staged).
        let mut join_regions: Vec<(rustc_hir::HirId, rustc_middle::mir::BasicBlock, rustc_middle::mir::Location)> = Vec::new();
        for switch in &facts.switches {
            let Some(branch) = switch.branch else { continue };
            let Some(join) = facts.legs.join(branch) else { continue };
            match join_regions.iter_mut().find(|(b, _, _)| *b == branch) {
                Some((_, sb, _)) if rpo[switch.edge.switch.block.index()] < rpo[sb.index()] => *sb = switch.edge.switch.block,
                Some(_) => {}
                None => join_regions.push((branch, switch.edge.switch.block, join)),
            }
        }
        let mut staged_cache: BTreeMap<rustc_middle::mir::Location, BTreeSet<Local>> = BTreeMap::new();
        let compute_staged_temps = |store: rustc_middle::mir::Location| -> BTreeSet<Local> {
            use rustc_middle::mir::Operand;
            let collect_rv = |rv: &Rvalue<'_>, out: &mut Vec<Local>| {
                let mut op = |o: &Operand<'_>| match o {
                    Operand::Move(p) | Operand::Copy(p) => out.push(p.local),
                    _ => {}
                };
                match rv {
                    Rvalue::Use(o) | Rvalue::Cast(_, o, _) | Rvalue::UnaryOp(_, o) | Rvalue::Repeat(o, _) => op(o),
                    Rvalue::BinaryOp(_, ops) => { op(&ops.0); op(&ops.1); }
                    Rvalue::Aggregate(_, ops) => ops.iter().for_each(op),
                    Rvalue::Ref(_, _, p) | Rvalue::RawPtr(_, p) | Rvalue::Discriminant(p) | Rvalue::CopyForDeref(p) => out.push(p.local),
                    _ => {}
                }
            };
            let is_temp = |l: Local| !facts.bindings.locals.contains_key(&l);
            let mut needed = BTreeSet::new();
            let mut seed = Vec::new();
            if let Some(stmt) = body.basic_blocks[store.block].statements.get(store.statement_index) {
                if let StatementKind::Assign(a) = &stmt.kind { collect_rv(&a.1, &mut seed); }
            } else if let TerminatorKind::Call { args, .. } = &body.basic_blocks[store.block].terminator().kind {
                for arg in args.iter() {
                    if let Operand::Move(p) | Operand::Copy(p) = &arg.node { seed.push(p.local); }
                }
            }
            for l in seed { if is_temp(l) { needed.insert(l); } }
            loop {
                let before = needed.len();
                for data in body.basic_blocks.iter() {
                    if data.is_cleanup { continue; }
                    for stmt in &data.statements {
                        let StatementKind::Assign(a) = &stmt.kind else { continue };
                        if !needed.contains(&a.0.local) { continue; }
                        let mut rhs = Vec::new();
                        collect_rv(&a.1, &mut rhs);
                        for l in rhs { if is_temp(l) { needed.insert(l); } }
                    }
                    if let TerminatorKind::Call { args, destination, .. } = &data.terminator().kind {
                        if needed.contains(&destination.local) {
                            for arg in args.iter() {
                                if let Operand::Move(p) | Operand::Copy(p) = &arg.node {
                                    if is_temp(p.local) { needed.insert(p.local); }
                                }
                            }
                        }
                    }
                }
                if needed.len() == before { break; }
            }
            needed
        };
        // S2: each store into a `let` binding's slot before the binding
        // exists, with the temporaries it reads (a borrow made into a
        // temporary and then stored, `&s` in an arm).
        let staging_stores: Vec<(BTreeSet<Local>, StagedBinding)> = body.basic_blocks.iter_enumerated().filter(|(_, d)| !d.is_cleanup)
            .flat_map(|(block, data)| (0..=data.statements.len()).map(move |statement_index| rustc_middle::mir::Location { block, statement_index }))
            .filter_map(|at| {
                let data = &body.basic_blocks[at.block];
                let lhs = match data.statements.get(at.statement_index).map(|s| &s.kind) {
                    Some(StatementKind::Assign(a)) => a.0,
                    Some(_) => return None,
                    None => match &data.terminator().kind { TerminatorKind::Call { destination, .. } => *destination, _ => return None },
                };
                let row = tcx.row_of(body.source_info(at).span.source_callsite()).0;
                let sb = lhs.as_local().and_then(|l| let_bindings.staged(l, at, row))?;
                Some((compute_staged_temps(at), sb))
            }).collect();
        debug_assert_eq!(arrow_records.len(), record_locs.len(), "one location per arrow record");
        for (rec, loc) in arrow_records.iter_mut().zip(record_locs.iter()) {
            let Some(at) = *loc else { continue };
            let dest = match &rec.arrow {
                Arrow::Borrow { holder, .. } => holder,
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } => to,
                _ => continue,
            };
            if dest.is_call() || dest.is_caller() { continue; }
            let dest_col = rec.to_places.iter().find_map(|p| facts.drawn_column(p)).map(|c| c.name.clone());
            let lhs_local = {
                let data = &body.basic_blocks[at.block];
                if let Some(stmt) = data.statements.get(at.statement_index) {
                    match &stmt.kind { StatementKind::Assign(a) => Some(a.0.local), _ => None }
                } else {
                    match &data.terminator().kind { TerminatorKind::Call { destination, .. } => Some(destination.local), _ => None }
                }
            };
            let Some(lhs) = lhs_local else { continue };
            // S2: a store into a `let` binding's slot before the binding exists.
            let row = match &rec.arrow { Arrow::Borrow { row, .. } | Arrow::Move { row, .. } | Arrow::Copy { row, .. } => *row, _ => continue };
            let staged_binding = let_bindings.staged(lhs, at, row)
                .or_else(|| staging_stores.iter().find(|(temps, _)| temps.contains(&lhs)).map(|(_, sb)| *sb));
            // A destructuring initializer has a compiler temporary for the
            // pattern's whole value, before any individual binding exists.
            // Its pattern identity supplies the destination even when that
            // temporary has no drawn column.
            rec.staged_binding = staged_binding.filter(|sb| dest_col.is_some()
                || sb.pattern.is_some() && matches!(rec.arrow, Arrow::Move { .. } | Arrow::Copy { .. }));
            let Some(dest_col) = dest_col else { continue };
            let in_sample_branch = |branch: rustc_hir::HirId| {
                sample_of.get(&SegmentPoint::After(at)).into_iter().flatten()
                    .chain(sample_of.get(&SegmentPoint::Before(at)).into_iter().flatten())
                    .any(|&idx| samples[idx].leg.iter().any(|arm| arm.branch == branch))
            };
            let staged = join_regions.iter().any(|&(branch, switch_block, join_loc)| {
                let in_arm = in_sample_branch(branch)
                    || (dominates(switch_block, at.block) && at.block != switch_block && !after_join(at, join_loc));
                if !in_arm { return false; }
                let Some(store) = facts.joins.get(&branch).and_then(|j| j.changes.get(&dest_col)).and_then(|c| c.result_store) else { return false };
                staged_cache.entry(store).or_insert_with(|| compute_staged_temps(store)).contains(&lhs)
            });
            if staged { rec.staged_branch_result = true; }
        }
        // (lfS, R8, K9: the same for a staged transfer into a column, by its
        // MIR occurrence's LHS: a call's destination, `_5 = String::from(..)`,
        // or an assignment's.)
        let mut branch_result_transfers = BTreeSet::new();
        for (index, t) in transfers.iter().enumerate().filter(|(_, t)| t.staged) {
            let Some(dest_col) = t.proof.store.as_ref().and_then(|p| facts.column(p)).map(|c| c.name.clone()) else { continue };
            let at = t.at;
            let data = &body.basic_blocks[at.block];
            let lhs = match data.statements.get(at.statement_index).map(|s| &s.kind) {
                Some(StatementKind::Assign(a)) => a.0.local,
                Some(_) => continue,
                None => match &data.terminator().kind { TerminatorKind::Call { destination, .. } => destination.local, _ => continue },
            };
            let in_sample_branch = |branch: rustc_hir::HirId| sample_of.get(&SegmentPoint::After(at)).into_iter().flatten()
                .chain(sample_of.get(&SegmentPoint::Before(at)).into_iter().flatten())
                .any(|&idx| samples[idx].leg.iter().any(|arm| arm.branch == branch));
            let staged = join_regions.iter().any(|&(branch, switch_block, join_loc)| {
                let in_arm = in_sample_branch(branch)
                    || (dominates(switch_block, at.block) && at.block != switch_block && !after_join(at, join_loc));
                if !in_arm { return false; }
                let Some(store) = facts.joins.get(&branch).and_then(|j| j.changes.get(&dest_col)).and_then(|c| c.result_store) else { return false };
                staged_cache.entry(store).or_insert_with(|| compute_staged_temps(store)).contains(&lhs)
            });
            if staged { branch_result_transfers.insert(index); }
        }
        for (&record, &sample) in &release_samples {
            arrow_records[record].release_leg = Some(leg_label(&canonical_sample_leg(
                &samples[sample], sample, &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm)));
            // (A loan that ends on a `break`'s or `continue`'s way out ends
            // where the places' boundaries put that sample: the jump's row.)
            // (A `for` loop's `None` edge only on a lender still in use at
            // the loop's end, as its boundaries are, `drawn_row`.)
            let lender_live = |row: &usize| match &arrow_records[record].arrow {
                Arrow::Release { lender: Some(l), .. } if l.place_endpoint().is_some() =>
                    arrow_records[record].to_places.iter().find_map(|id| places_by_local.get(std::slice::from_ref(id))).and_then(|p| p.live.get(row)).and_then(|l| l.state.as_ref()).is_some_and(live_value),
                _ => true,
            };
            if let Some(&row) = routes.exit_rows.get(&sample).filter(|row| !routes.exhaustion_samples.contains(&sample) || lender_live(row)) {
                let old = arrow_records[record].arrow.clone();
                for a in arrows.iter_mut().filter(|a| **a == old) { set_arrow_row(a, row); }
                set_arrow_row(&mut arrow_records[record].arrow, row);
            }
        }
        // A release on an alternative CFG successor must not act on the
        // holder's selected continuation. Preserve it as an explicitly
        // conditioned lender note, instead of connecting to any same-row dot.
        let mut release_notes = Vec::new();
        let mut off_path = BTreeSet::new();
        for (index, rec) in arrow_records.iter().enumerate() {
            let Arrow::Release { holder, lender, row, .. } = &rec.arrow else { continue };
            if rec.ends.iter().any(|&i| end_occurrences[i].reason != EndReason::LoanEnds) { continue; }
            // D10 folds into a displayed lender. Holder-only HoldEnd facts
            // keep their own explanation; they do not claim a loan release.
            let Some(l) = lender else { continue };
            if l.place_endpoint().is_none() { continue; }
            let Some(leg) = &rec.release_leg else { continue };
            let ids = if holder.is_some() { &rec.from_places } else { &rec.to_places };
            let Some(place) = ids.iter().find_map(|id| places_by_local.get(std::slice::from_ref(id))) else { continue };
            let Some(live) = place.live.get(row) else { continue };
            // Canonical drawing legs can fold macro-internal branches. The
            // selected cell still identifies its exact MIR sample: retain
            // those raw edge choices when deciding whether an end belongs to it.
            let raw_different_arm = release_samples.get(&index).is_some_and(|&release| {
                let Some(CellRef::Point(point)) = place.cell_after.get(&(live.leg.clone(), *row)) else { return false };
                sample_of.get(point).filter(|found| !found.is_empty()).is_some_and(|found| found.iter().all(|&selected|
                    samples[release].leg.iter().any(|arm| samples[selected].leg.iter()
                        .any(|other| arm.branch == other.branch && arm.index != other.index))))
            });
            let different_arm = leg.0.iter().any(|(branch, arm)|
                live.leg.0.iter().any(|(b, a)| b == branch && a != arm));
            // An undivided continuation (e.g. an assertion macro) also must
            // not perform an end confined to one of its internal arms.
            let continuing_trunk = !leg.is_empty() && live.leg.is_empty()
                && live.state.as_ref().is_some_and(|state| state.reference_live == Some(true)
                    || holder.is_none() && (state.shared || state.mutable));
            if !raw_different_arm && !different_arm && !continuing_trunk { continue; }
            // (Task B: a release in a guarded arm's attempt, its guard's own
            // code (`{ v.push(n); v.len() > 2 }`), is on the path its mark
            // is drawn on, the guarded arm's lane, `Routes::in_arm`: not an
            // alternative successor's.)
            // (Nor one in a guarded arm's own pattern or guard code on its
            // own path, past a guard that held: the guard's binding loan
            // ending, `FakeRead(ForGuardBinding)`, before the arm's move.)
            let in_guard = release_samples.get(&index).is_some_and(|&s| routes.in_arm.get(&s)
                .is_some_and(|arms| arms.iter().any(|a| !continuations.contains(a)))
                || point_locations(samples[s].output).first().is_some_and(|&at| super::control::guarded_arm_attempt(tcx, body.location_to_hir_id(at), body.source_info(at).span)
                    .is_some_and(|arm| samples[s].leg.contains(&arm))));
            if in_guard { continue; }
            release_notes.push(ReleaseNote { ends: rec.ends.clone(), body: rec.body.clone(), at: rec.at.clone(), edge: rec.edge.clone(),
                arrow: rec.arrow.clone(), leg: leg.clone(),
                condition: rec.release_condition.clone().expect("release occurrence condition"),
                holder_proven: rec.release_holder_proven });
            for &end in &rec.ends { end_occurrences[end].folded = true; }
            off_path.insert(index);
        }
        // Keep other occurrences of the same arrow, even when drawing folds
        // give the successful and alternative successors the same leg label.
        let mut index = 0;
        arrow_records.retain(|_| { let keep = !off_path.contains(&index); index += 1; keep });
        // Coalesce presentation only when the occurrence and truth conditions
        // agree. Keep every end proof; the representative loan is only an id
        // for the geometry adapter.
        let mut groups: BTreeMap<_, usize> = BTreeMap::new();
        let mut coalesced: Vec<ArrowRecord> = Vec::new();
        for rec in arrow_records {
            if let Arrow::Release { holder, lender, row, .. } = &rec.arrow {
                if let Some(end) = rec.ends.first().map(|&i| &end_occurrences[i]) {
                    let values: Vec<_> = end.holders.iter().map(|h| (h.place.clone(), h.proofs.clone(), h.live, h.last_use, h.proven)).collect();
                    let key = (holder.clone(), lender.clone(), *row, end.occurrence,
                        end.reason.clone(), end.kind, end.remaining.as_ref().map(|loans| loans.iter().map(|l| (l.loan, l.kind, l.holder.clone())).collect::<Vec<_>>()), end.borrowed.clone(), values,
                        (end.region_holder.clone(), end.continuing.clone(), end.fieldless.clone(), end.call_return.clone()));
                    if let Some(&index) = groups.get(&key) {
                        coalesced[index].ends.extend(rec.ends);
                        continue;
                    }
                    groups.insert(key, coalesced.len());
                }
            }
            coalesced.push(rec);
        }
        let mut arrow_records = coalesced;
        // G3: a transfer only one outcome of a boolean test reaches, when a
        // transfer into the same destination is on the other outcome.
        // Compare call/macro destinations by callee/macro DefId (ignoring the
        // per-arm call-site Location so `true => drop(all)` and `false => drop(all)`
        // recognize the same destination `core::mem::drop`).
        #[derive(PartialEq, Eq)]
        enum DestTarget {
            Endpoint(Endpoint),
            Callee(rustc_hir::def_id::DefId),
            Macro(rustc_hir::def_id::DefId),
            ClosureCallee(rustc_hir::def_id::DefId),
        }
        let dest_target = |ep: &Endpoint| match ep {
            Endpoint::Call(c) => DestTarget::Callee(c.callee),
            Endpoint::CallSite(at) => match calls.get(at) {
                Some(c) if c.is_macro => c.macro_def.map_or_else(|| DestTarget::Endpoint(ep.clone()), DestTarget::Macro),
                Some(c) => c.callee.map_or_else(|| DestTarget::Endpoint(ep.clone()), DestTarget::Callee),
                None => DestTarget::Endpoint(ep.clone()),
            },
            Endpoint::ClosureCall(at) => calls.get(at).and_then(|c| c.callee)
                .map_or_else(|| DestTarget::Endpoint(ep.clone()), DestTarget::ClosureCallee),
            _ => DestTarget::Endpoint(ep.clone()),
        };
        let outcomes: Vec<_> = arrow_records.iter().map(|rec| match (&rec.arrow, &rec.effect) {
            (Arrow::Move { to, .. } | Arrow::Copy { to, .. }, Some(id)) =>
                bool_edge(tcx, body, facts, id.occurrence.at.block).map(|edge| (dest_target(to), edge)),
            _ => None,
        }).collect();
        for (rec, outcome) in arrow_records.iter_mut().zip(&outcomes) {
            let Some((to, (switch, name, value))) = outcome else { continue };
            if outcomes.iter().flatten().any(|(other, (s, _, v))| other == to && s == switch && v != value) {
                rec.condition = Some((name.clone(), *value));
            }
        }
        arrow_records.sort();
        arrow_records.dedup();
        // One drawing per equal arrow, but keep every occurrence and loan
        // behind it. A shared display row is not a loan or holder identity.
        let mut arrows: Vec<_> = arrow_records.iter().map(|rec| rec.arrow.clone()).collect();
        arrows.sort();
        arrows.dedup();
        // (arrj1) One release per holder, lender, row and loan kind on the
        // drawing (a mutable and a shared loan ending together are two:
        // `refs.push((&p.0, &mut p.1))`); the records keep every loan and
        // end occurrence behind it.
        let mut seen_releases = BTreeSet::new();
        arrows.retain(|a| match a {
            Arrow::Release { holder: Some(h), lender, row, .. } =>
                seen_releases.insert((h.clone(), lender.clone(), *row, release_kind(&arrow_records, &end_occurrences, a))),
            _ => true,
        });
        for end in &mut end_occurrences {
            let leg = canonical_sample_leg(&samples[end.sample], end.sample,
                &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm);
            end.leg = leg_label(&leg);
            // (G3: an end not on a switch edge, in an arm that shares its
            // row with a sibling, is on its innermost written arm's path.)
            if end.path.is_none() && end.qualify_path {
                end.path = leg.iter().rev().find_map(|&arm| release_ends::arm_path(tcx, arm));
            }
        }
        // Preserve MIR order within each boundary, including distinct ends
        // that happen to have identical display coordinates.
        for place in places.values_mut().chain(places_by_local.values_mut()).chain(places_by_locals.values_mut()) {
            // (lfT, R5: a reference column whose referent's field is a loan's
            // lender, `self.n` captured by `find`'s closure through `self`:
            // the loan's end on this column's sample is an effect on it, its
            // mark, though no other fact acts there. The renderer states a
            // field reached through a reference on the reference's column.)
            let reference = place.locals.iter().any(|l| body.local_decls[*l].ty.is_ref());
            for boundary in &mut place.boundaries {
                boundary.ends = end_occurrences.iter().enumerate().filter(|(_, end)|
                    boundary.sample == Some(end.sample)).map(|(i, _)| i).collect();
                boundary.ends.sort_by_key(|&i| end_occurrences[i].order);
                if reference && boundary.effects.is_empty() && boundary.selection.is_dot() && boundary.ends.iter().any(|&i| {
                    let end = &end_occurrences[i];
                    end.reason == EndReason::LoanEnds && matches!(&end.lender, Some(Lender::Column(l))
                        if l.place().is_some_and(|l| arena.places[place.place_ix.0 as usize].typed.iter().any(|p| p != l && p.contains(l))))
                }) {
                    boundary.effects.insert(EffectKind::BorrowEnd);
                }
            }
        }
        // A late loan end does not erase the holder's true last-use mark.
        // Place that mark at the MIR read, on the read's own sample/leg;
        // the lender-only occurrence remains on its later edge.
        for (id, end) in end_occurrences.iter().enumerate() {
            for holder in end.holders.iter().filter(|h| !h.live && !h.contained_reference) {
                let Some(at) = holder.last_at else { continue };
                let Some(row) = holder.last_use else { continue };
                let point = SegmentPoint::After(at);
                let Some(found) = sample_of.get(&point).or_else(|| sample_of.get(&SegmentPoint::Before(at))) else { continue };
                // The same read can be sampled along multiple outgoing
                // routes. Only a route compatible with this end counts.
                for &sample in found {
                    if samples[sample].leg.iter().any(|arm| samples[end.sample].leg.iter()
                        .any(|other| arm.branch == other.branch && arm.index != other.index)) { continue; }
                    let leg = leg_label(&canonical_sample_leg(&samples[sample], sample,
                        &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm));
                    let holder_models: BTreeSet<_> = arena.places.iter().enumerate()
                        .filter_map(|(i, p)| p.typed.contains(&holder.place.id()).then_some(i)).collect();
                    for place in places.values_mut().chain(places_by_local.values_mut()).chain(places_by_locals.values_mut())
                        .filter(|p| holder_models.contains(&(p.place_ix.0 as usize))) {
                        if let Some(boundary) = place.boundaries.iter_mut().find(|b| b.at == Some(at) && b.leg == leg) {
                            if !boundary.last_uses.contains(&id) { boundary.last_uses.push(id); }
                        } else {
                            let route = arena.route(samples[sample].leg.iter().map(arm_id).collect(), &leg);
                            let site = arena.site(place.place_ix, SiteOrigin::Mir { sample, point: samples[sample].output, phase: Phase::Output },
                                route, row, None, None, Vec::new());
                            let boundary = ModelBoundary { sample: Some(sample), last_uses: vec![id], row, leg: leg.clone(),
                                attachment: Some(Attachment::LivenessEnd), at: Some(at), point: Some(samples[sample].output), sites: vec![site], ..Default::default() };
                            place.push_late_boundary(boundary);
                        }
                    }
                }
            }
        }
        // The live endpoint's own dot states the end (G4: the release arrow
        // starts there). A holder column with no boundary at the end's
        // sample (a projected holder `copy.0`, or `c` read only through
        // `c.x`: the effects are on other places) takes it at the read that
        // made it the endpoint, on that read's own sample.
        for (id, end) in end_occurrences.iter().enumerate() {
            let EndEndpoint::Holder(endpoint) = &end.endpoint else { continue };
            let Some(at) = end.holders.iter().find(|h| &h.place == endpoint).and_then(|h| h.last_at) else { continue };
            let effect = if end.hold_end { EffectKind::HoldEnd } else { EffectKind::BorrowEnd };
            let holder_models: BTreeSet<_> = arena.places.iter().enumerate()
                .filter_map(|(i, p)| p.typed.contains(&endpoint.id()).then_some(i)).collect();
            let holder = |p: &PlaceModel| holder_models.contains(&(p.place_ix.0 as usize));
            if places.values().chain(places_by_local.values()).chain(places_by_locals.values()).filter(|p| holder(p))
                .any(|p| p.boundaries.iter().any(|b| b.ends.contains(&id))) { continue; }
            let Some(found) = sample_of.get(&SegmentPoint::After(at)).or_else(|| sample_of.get(&SegmentPoint::Before(at))) else { continue };
            let Some(&sample) = found.iter().find(|&&s| samples[s].row == end.row && !samples[s].leg.iter().any(|arm|
                samples[end.sample].leg.iter().any(|other| arm.branch == other.branch && arm.index != other.index))) else { continue };
            let leg = leg_label(&canonical_sample_leg(&samples[sample], sample,
                &continuations, &resumes, &exit_paths, &nesting, &after_join, &routes.in_arm));
            for place in places.values_mut().chain(places_by_local.values_mut()).chain(places_by_locals.values_mut()).filter(|p| holder(p)) {
                if let Some(boundary) = place.boundaries.iter_mut().find(|b| b.at == Some(at) && b.row == end.row && b.leg == leg) {
                    boundary.ends.push(id);
                    boundary.effects.insert(effect);
                } else {
                    let route = arena.route(samples[sample].leg.iter().map(arm_id).collect(), &leg);
                    let site = arena.site(place.place_ix, SiteOrigin::Mir { sample, point: samples[sample].output, phase: Phase::Output },
                        route, end.row, None, None, Vec::new());
                    let boundary = ModelBoundary { sample: Some(sample), ends: vec![id], row: end.row, leg: leg.clone(),
                        at: Some(at), effects: BTreeSet::from([effect]), point: Some(samples[sample].output), sites: vec![site], ..Default::default() };
                    place.push_late_boundary(boundary);
                }
            }
        }
        writes.sort();
        writes.dedup();
        if debug().arrow_dump {
            for end in &end_occurrences {
                if let Ok(json) = serde_json::to_string(end) { eprintln!("END {json}"); }
            }
            for rec in &arrow_records {
                if let Ok(json) = serde_json::to_string(rec) { eprintln!("ARROW {json}"); }
            }
            for note in &release_notes {
                if let Ok(json) = serde_json::to_string(note) { eprintln!("RELEASE_NOTE {json}"); }
            }
        }
        // Boundaries the model adds with no fact of their own: the storage
        // end and function exit that end a place (D9: a Copy value's or a
        // reference's scope end, with no drop), a receipt, a liveness end.
        let (fn_hir, fn_ancestors) = (hir_label(tcx.local_def_id_to_hir_id(function.body.expect_local())), Vec::new());
        for place in places.values() {
            let name = &place.name;
            for &(row, at) in &place.borrow_receipts {
                let (hir, ancestors) = label_of(at);
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind: "Borrow", row, hir, ancestors });
            }
            for boundary in place.boundaries.iter().filter(|b| !b.unbound) {
                let kind = match (boundary.structure, boundary.attachment) {
                    ("fn_exit", _) => "ScopeEnd",
                    ("fn_entry" | "fn_entry_field", _) => "Init",
                    (_, Some(Attachment::Receipt)) => "Init",
                    (_, Some(Attachment::LivenessEnd)) => "HolderEnd",
                    _ if boundary.effects.contains(&EffectKind::StorageDead) => "ScopeEnd",
                    _ => continue,
                };
                let (hir, ancestors) = boundary.at.map_or_else(|| (fn_hir.clone(), fn_ancestors.clone()), &label_of);
                push_effect(&mut effects, ModelEffect { place: name.clone(), kind, row: boundary.row, hir, ancestors });
            }
        }
        identity.effects = ctx.ids.len();
        for (id, edge, _) in &ctx.ids {
            match id.slot {
                EffectSlot::Place(_) => identity.with_place += 1,
                EffectSlot::Loan(_) => identity.with_loan += 1,
                _ => identity.untyped += 1,
            }
            if id.occurrence.successor.is_some() { identity.with_edge += 1; }
            if *edge == EdgeKind::CheckedOnly { identity.checked_only += 1; }
            if *edge == EdgeKind::Cleanup { identity.cleanup += 1; }
        }
        let attached: BTreeSet<&EffectId> = places.values().chain(places_by_local.values())
            .flat_map(|p| p.occurrences.values().flatten()).filter(|o| o.before.is_some() && o.after.is_some()).map(|o| &o.id).collect();
        identity.with_cells = ctx.ids.iter().filter(|(id, _, _)| attached.contains(id)).count();
        identity.without_cells = identity.effects - identity.with_cells;
        identity.structural_boundaries = places.values().flat_map(|p| &p.boundaries)
            .filter(|b| !b.effects.is_empty() && b.occurrences.is_empty() && b.at.is_none()).count();
        identity.arrows = arrow_records.len();
        identity.arrows_with_effect = arrow_records.iter().filter(|r| r.effect.is_some()).count();
        identity.call_parts = arrow_records.iter().filter(|r| r.call_result.is_some()).count();
        identity.call_parts_described = arrow_records.iter().filter(|r| r.call_result.as_ref().is_some_and(|c| c.part.is_some())).count();
        identity.alternatives = arrow_records.iter().filter(|r| r.alternative.is_some()).count();
        // (bk1 lost arrows: a copy or move whose source is a desugaring's
        // intermediate, the implicit `index` of `let first = v[0]` or the
        // `?`'s `val` of `let n = s.parse()?`, is drawn from what the
        // model's transfer for that store names as its source: the indexed
        // column (`v[0]` of `v`), or the call that produced the value (the
        // `Ok` payload of what `s.parse` returns). D13 folds the
        // desugaring's calls, not the transfer the student wrote.)
        for i in 0..arrow_records.len() {
            let (from, to, row, copy) = match &arrow_records[i].arrow {
                Arrow::Copy { from, to, row } => (from.clone(), to.clone(), *row, true),
                Arrow::Move { from, to, row } => (from.clone(), to.clone(), *row, false),
                _ => continue,
            };
            if !arrow_records[i].from_places.is_empty() || arrow_records[i].to_places.is_empty() { continue; }
            let index = arrow_records[i].from_protocol == Some("index")
                || from.call_at().and_then(|at| calls.get(&at)).is_some_and(|c| c.operator && c.name == "[]");
            if !index && (arrow_records[i].from_call.is_some() || arrow_records[i].call.is_some()) { continue; }
            let Some(at) = arrow_records[i].at.clone() else { continue };
            // A single aggregate store can receive several call results.
            // Match the transported MIR place as well as its destination;
            // the first transfer into the same column may be another operand.
            let rec = &arrow_records[i];
            let Some(source) = rec.source_place.as_ref() else { continue };
            let Some(t) = transfers.iter().find(|t| t.at == at
                && t.proof.source.as_ref().and_then(|p| mir_place(tcx, body, p))
                    .map(|p| source_place(p, t.at)).as_ref() == Some(source)
                && t.proof.store.as_ref().is_some_and(|p|
                    rec.destination_place.as_ref() == Some(p) || rec.to_places.contains(p))
                && t.how == if copy { "copy" } else { "move" }) else { continue };
            let (new_from, from_call, edge) = if index {
                // Follow the MIR read through the standard Index result to
                // its receiver. A custom Index implementation proves no
                // relationship to that receiver's contents.
                let location = t.at;
                let Some(StatementKind::Assign(assign)) = body[location.block].statements.get(location.statement_index).map(|s| &s.kind) else { continue };
                let Rvalue::Use(operand) = &assign.1 else { continue };
                let source = operand.place().and_then(|p| referent_place(tcx, body, &flow, p, location));
                let Some(source) = source else { continue };
                let Some(column) = facts.drawn_column(&PlaceId::new(tcx, source)) else { continue };
                arrow_records[i].from_places = vec![column.place.clone()];
                (Endpoint::Place(column.place.clone()), None, None)
            } else {
                // (The call that produced the value, as the transfer's
                // producer names its MIR location.)
                let Some(producer) = t.producer.as_ref() else { continue };
                let block = producer.block;
                if *producer != body.terminator_loc(block) { continue; }
                let data = &body[block];
                let TerminatorKind::Call { func, fn_span, target: Some(target), .. } = &data.terminator().kind else { continue };
                if !written_calls.contains_key(producer) { continue; }
                let Some(callee) = callee_name(tcx, func, *fn_span) else { continue };
                (call_endpoint(*producer), Some(callee), Some(MirEdge { from: body.terminator_loc(block), to: target.start_location() }))
            };
            let arrow = if copy { Arrow::Copy { from: new_from, to: to.clone(), row } } else { Arrow::Move { from: new_from, to: to.clone(), row } };
            if arrows.contains(&arrow) { continue; }
            if let Some(k) = arrows.iter().position(|a| *a == arrow_records[i].arrow) {
                if arrow_records.iter().filter(|r| r.arrow == arrow_records[i].arrow).count() == 1 { arrows[k] = arrow.clone(); }
                else { arrows.push(arrow.clone()); }
            }
            let rec = &mut arrow_records[i];
            rec.arrow = arrow;
            rec.projected = true;
            rec.payload_label = Some(t.source_phrase.clone());
            rec.from_protocol = None;
            rec.protocol = None;
            rec.call = from_call.clone();
            rec.from_call = from_call;
            // (No call's result is transferred from an indexed column: the
            // element is read in place, `*index(&v, 0)`.)
            rec.call_result = if index { None } else {
                rec.source_place.as_ref().and_then(|p| mir_place(tcx, body, p))
                    .and_then(|p| traced_call(tcx, body, facts, &flow, p, t.at, None))
                    .filter(|c| t.producer == Some(c.at))
                    .map(|c| c.origin)
            };
            rec.edge = edge;
        }
        let displayed = |ep: &Endpoint| match ep {
            Endpoint::Call(_) | Endpoint::CallSite(_) | Endpoint::ClosureCall(_) | Endpoint::Caller => true,
            Endpoint::Place(p) => facts.columns.iter().any(|c| c.place == *p)
                || ep.deref_base().is_some_and(|b| facts.columns.iter().any(|c| c.place == b)),
            Endpoint::Temporary(p) => element_sources.contains(p),
            _ => false,
        };
        identity.endpoints_unresolved = arrow_records.iter().filter(|r| match &r.arrow {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => !(displayed(from) || r.from_call.is_some() || r.call.is_some()) || !displayed(to),
            Arrow::Borrow { lender, holder, .. } => !displayed(lender) || !displayed(holder),
            Arrow::Return { from, .. } => !(displayed(from) || r.from_call.is_some()),
            Arrow::Release { holder, .. } => holder.as_ref().and_then(Endpoint::place).is_some_and(|h| !facts.columns.iter().any(|c| c.place == *h)),
        }).count();
        // Task A: each registered place's typed MIR places, and each site's
        // value (the definitions reaching its place at its MIR point).
        for i in 0..arena.sites.len() {
            let site = &arena.sites[i];
            let point = match site.after.or(site.before) {
                Some(CellRef::Point(p)) => Some(p),
                _ => arena.point(site.id),
            };
            let Some(point) = point else { continue };
            let place = site.place;
            let mut definitions: Result<Vec<sites::DefinitionId>, &'static str> = Ok(Vec::new());
            for typed in &arena.places[place.0 as usize].typed {
                let Some(mir) = mir_place(tcx, body, typed) else { definitions = Err("no MIR place"); break };
                let at = point_locations(point).first().copied().unwrap_or(rustc_middle::mir::Location::START);
                match flow.at(at).definitions_at(mir, point) {
                    Ok(defs) => if let Ok(all) = definitions.as_mut() {
                        all.extend(defs.into_iter().map(|(at, kind)| sites::DefinitionId { at, kind }));
                    },
                    Err(_) => { definitions = Err("no reaching definition"); break }
                }
            }
            if let Ok(all) = definitions.as_mut() { all.sort(); all.dedup(); }
            arena.sites[i].value = Some(sites::ValueId { place, definitions });
        }
        if debug().site_dump {
            eprintln!("RV3_SITE_DUMP {}:{} {}", function.body.index.as_u32(), tcx.def_path_str(function.body), serde_json::to_string(&arena).unwrap_or_default());
        }
        // Task E: each record's source stores (`ArrowRecord::source_stores`):
        // the value its operand reads (a call's own operand for an operand
        // effect, else every one), traced to the displayed bindings.
        // (Each store into a binding or through a reference, with the
        // stores its value was carried by.)
        let mut stores: Vec<(Location, BTreeSet<Location>)> = Vec::new();
        for (block, data) in body.basic_blocks.iter_enumerated().filter(|(b, _)| runs.contains(b)) {
            for (i, stmt) in data.statements.iter().enumerate() {
                let StatementKind::Assign(assign) = &stmt.kind else { continue };
                if assign.0.projection.is_empty() && !flow.displayed.contains(&assign.0.local) { continue; }
                let at = rustc_middle::mir::Location { block, statement_index: i };
                let read = match &assign.1 {
                    Rvalue::Use(rustc_middle::mir::Operand::Move(p) | rustc_middle::mir::Operand::Copy(p)) | Rvalue::CopyForDeref(p) => Some(*p),
                    _ => None,
                };
                let mut via: BTreeSet<Location> = read.into_iter().flat_map(|p| flow.flow.value(p, at, super::flow::Stop::At(&flow.displayed)).alternatives)
                    .flat_map(|alt| alt.via).collect();
                via.insert(at);
                stores.push((at, via));
            }
        }
        for rec in &mut arrow_records {
            if let Some(at) = rec.at.clone() {
                for (store, via) in &stores {
                    if via.contains(&at) && !rec.destination_stores.contains(store) { rec.destination_stores.push(store.clone()); }
                }
            }
            let Some(at) = rec.at else { continue };
            let data = &body.basic_blocks[at.block];
            let read: Vec<Place<'_>> = match data.statements.get(at.statement_index) {
                Some(_) => transfer_at(body, at).map(|(p, _)| p).into_iter().collect(),
                None => match &data.terminator().kind {
                    TerminatorKind::Call { args, .. } => {
                        let only = rec.effect.as_ref().and_then(|e| match e.slot { EffectSlot::Operand(i) => Some(i), _ => None });
                        args.iter().enumerate().filter(|(i, _)| only.is_none_or(|o| o == *i)).filter_map(|(_, a)| a.node.place()).collect()
                    }
                    _ => Vec::new(),
                },
            };
            // (A reborrow, `&mut (*_2)`, reads the reference it goes
            // through: that reference's stores and the borrows it was
            // made through, and, for a reference a call returns, the
            // stores of the call's arguments it can come from.)
            let mut stores: Vec<rustc_middle::mir::Location> = Vec::new();
            let push = |l: rustc_middle::mir::Location, stores: &mut Vec<rustc_middle::mir::Location>| if !stores.contains(&l) { stores.push(l); };
            for place in read {
                let base = place.projection.iter().position(|e| matches!(e, rustc_middle::mir::ProjectionElem::Deref))
                    .map(|k| Place { local: place.local, projection: tcx.mk_place_elems(&place.projection[..k]) });
                for read in std::iter::once(place).chain(base) {
                    for alt in flow.flow.value(read, at, super::flow::Stop::At(&flow.displayed)).alternatives {
                        for &v in alt.via.iter().chain(&alt.through) { push(v, &mut stores); }
                        let Some(call) = alt.origin.call() else { continue };
                        let TerminatorKind::Call { args, .. } = &body[call.block].terminator().kind else { continue };
                        for arg in args.iter().filter_map(|a| a.node.place()) {
                            for alt in flow.flow.value(arg, call, super::flow::Stop::At(&flow.displayed)).alternatives {
                                for &v in alt.via.iter().chain(&alt.through) { push(v, &mut stores); }
                            }
                        }
                    }
                }
            }
            rec.source_stores = stores;
        }
        let effect_ids: Vec<(EffectId, EdgeKind)> = ctx.ids.iter().map(|(id, edge, _)| (id.clone(), *edge)).collect();
        let arrow_instances = arrow_instances(body, &arrows, &arrow_records, &end_occurrences, &effect_ids, &rpo);
        let record_exec = arrow_records.iter().map(|r| r.at
            .map(|l| (rpo.get(l.block.index()).copied().unwrap_or(usize::MAX), l.statement_index))).collect();
        let record_apart = records_apart(body, &arrow_records);
        if debug().instance_dump {
            for i in &arrow_instances {
                let ats: Vec<_> = i.records.iter().map(|&r| (arrow_records[r].at.clone(), arrow_records[r].from_call.clone(), arrow_records[r].destination_part.clone())).collect();
                eprintln!("RV3_INSTANCE {} {:?} {}/{} {ats:?}", tcx.def_path_str(function.body), arrows[i.arrow], i.slot, i.of);
            }
        }
        let rows = facts.rows.iter().map(|row| row.line);
        // D53: every runtime transfer, typed; a compiler temporary's
        // destination by where the MIR takes the value.
        let param_arrivals = transfer_census::param_arrivals(tcx, body, facts);
        let loan_kind_of = |loan: usize| facts.loans.iter().find(|info| info.loan == loan).map(|info| super::semantics::LoanKind::from(info.kind));
        let mut transfer_inventory: Vec<_> = facts.rows.iter().flat_map(|row| row.facts.iter()
            .filter(|ev| matches!(ev.fact, Fact::Move { .. } | Fact::Copy { .. } | Fact::Borrow { .. } | Fact::BorrowEnd { .. }))
            .filter_map(|ev| {
                let (from, to, how, loan_kind) = match &ev.fact {
                    Fact::Move { path, to, .. } => (path.clone(), to.clone(), "move", None),
                    Fact::Copy { path, to, .. } => (path.clone(), to.clone(), "copy", None),
                    Fact::Borrow { lender, holder, kind, .. } => (lender.clone(), holder.clone(), "borrow", Some(super::semantics::LoanKind::from(*kind))),
                    Fact::BorrowEnd { loan, lender, holder, .. } => (lender.clone(), holder.clone(), "end", loan_kind_of(*loan)),
                    _ => return None,
                };
                let consumer = (how != "end").then(|| transfer_census::consumer(tcx, body, &statics, &facts.bindings.locals, ev.occurrence.at)).flatten();
                Some(InventoryTransfer { row: row.line, from, to, how, loan_kind, id: EffectId {
                    body: body_id.clone(), occurrence: ev.occurrence,
                    slot: effect_slot(tcx, body, facts, ev, &body_id), role: EffectKind::of(&ev.fact),
                }, runs: runs.contains(&ev.occurrence.at.block) && !body[ev.occurrence.at.block].is_cleanup
                    && !never_returning.cuts(ev.occurrence, false), consumer })
            })).collect();
        // (A part of a parameter a pattern binds: its Init, from the caller.)
        for row in &facts.rows {
            for ev in row.facts.iter().filter(|ev| matches!(ev.fact, Fact::Init { .. })) {
                let Fact::Init { path, .. } = &ev.fact else { continue };
                if !param_arrivals.iter().any(|a| a.at == ev.occurrence.at) { continue; }
                transfer_inventory.push(InventoryTransfer { row: row.line, from: "the caller".to_owned(), to: path.clone(), how: "param", loan_kind: None,
                    id: EffectId { body: body_id.clone(), occurrence: ev.occurrence, slot: effect_slot(tcx, body, facts, ev, &body_id), role: EffectKind::Init },
                    runs: true, consumer: None });
            }
        }
        for transfer in transfers.iter_mut().filter(|t| t.source_side) {
            transfer.proof.effects = transfer_inventory.iter().filter(|InventoryTransfer { id, .. }| id.occurrence.at == transfer.at
                && match &id.slot {
                    EffectSlot::Place(p) => transfer.proof.source.as_ref() == Some(p)
                        && matches!(id.role, EffectKind::Move | EffectKind::Copy),
                    EffectSlot::Loan(l) => matches!(transfer.how, "shared" | "mut") && id.role == EffectKind::Borrow
                        && facts.loans.iter().any(|info| info.loan == l.loan && info.issue == Some(transfer.at)),
                    _ => false,
                }).map(|t| t.id.clone()).collect();
        }
        // fubatch3 item 2: a transport after a `loop` runs once the loop has
        // ended, whichever pass's `break` ended it: the loop's arm that goes
        // on after it (`continuations`, the `if i == n { break; }` arm) is
        // not its path there, though the raw leg of its sample still names
        // that arm. Code after `loop { if i == n { break; } … } out` was
        // said "On the If path: out is returned". (Only past the loop
        // expression the arm's branch is in: on the arm's own code, before
        // its `break`, it is still that arm's path.)
        for transfer in transfers.iter_mut() {
            let at_span = body.source_info(transfer.at).span.source_callsite();
            transfer.leg.0.retain(|(key, index)| !continuations.iter().any(|arm| branch_key(arm.branch) == *key && arm.index == *index && {
                let branch = tcx.hir_span(arm.branch).source_callsite();
                routes.loops.iter().filter(|lp| lp.span.contains(branch))
                    .min_by_key(|lp| lp.span.hi() - lp.span.lo())
                    .is_some_and(|lp| !lp.span.contains(at_span))
            }));
        }
        tell_temporaries_apart(body, facts, &mut drop_records);
        let mut place_phrases: BTreeMap<PlaceId, place_wording::PlacePhrase> = facts.loans.iter()
            .filter(|l| l.source == LoanSource::Temporary)
            .filter_map(|l| l.lender_place.as_ref().map(|p| (p.clone(), place_wording::PlacePhrase::code(l.lender.clone()))))
            .chain(facts.bindings.locals.iter().map(|(&l, n)| (PlaceId::local(l), place_wording::PlacePhrase::code(n.clone()))))
            .chain(facts.loans.iter().flat_map(|l| l.place_phrases.iter().map(|(p, w)| (p.clone(), w.clone()))))
            .chain(facts.columns.iter().map(|c| (c.place.clone(), place_wording::PlacePhrase::code(c.name.clone()))))
            .collect();
        let mut add_place_word = |p: &PlaceId| {
            if place_phrases.contains_key(p) { return; }
            let Some(root_name) = facts.bindings.locals.get(&p.local) else { return };
            if let Some(mir) = mir_place(tcx, body, p) {
                let local_name = |l: Local| facts.bindings.locals.get(&l).cloned();
                let spelled = place_wording::spell_phrase(tcx, Root::code(root_name.clone()), body.local_decls[p.local].ty, mir.projection, Style::Code(&local_name))
                    .or_else(|| place_wording::spell_phrase(tcx, Root::code(root_name.clone()), body.local_decls[p.local].ty, mir.projection, Style::Words));
                if let Some(phrase) = spelled {
                    place_phrases.insert(p.clone(), phrase);
                }
            }
        };
        let mut visit_endpoint = |ep: &Endpoint| match ep {
            Endpoint::Place(p) | Endpoint::Temporary(p) => add_place_word(p),
            Endpoint::Holders(ps) => for p in ps { add_place_word(p); },
            _ => {}
        };
        for a in arrows.iter().chain(arrow_records.iter().map(|r| &r.arrow)).chain(release_notes.iter().map(|n| &n.arrow)) {
            match a {
                Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => { visit_endpoint(from); visit_endpoint(to); }
                Arrow::Borrow { lender, holder, .. } => { visit_endpoint(lender); visit_endpoint(holder); }
                Arrow::Release { holder, lender, .. } => {
                    if let Some(h) = holder { visit_endpoint(h); }
                    if let Some(Lender::Column(e) | Lender::Deref(e)) = lender { visit_endpoint(e); }
                }
                Arrow::Return { from, .. } => visit_endpoint(from),
            }
        }
        for end in &end_occurrences {
            if let Some(Lender::Column(e) | Lender::Deref(e)) = &end.lender { visit_endpoint(e); }
        }
        for site in &arena.places {
            for p in &site.typed { add_place_word(p); }
        }
        let place_words: BTreeMap<PlaceId, String> = place_phrases.iter().map(|(p, ph)| (p.clone(), ph.to_plain())).collect();
        let static_words: std::collections::HashMap<rustc_hir::def_id::DefId, String> = statics.values()
            .map(|&def| (def, tcx.def_path_str(def))).collect();
        Self {
            endpoint_columns: endpoint_columns(tcx, body, facts, binding_cache),
            place_words,
            place_phrases,
            static_words,
            sites: arena, effect_ids, exit_points: exit_points.clone(),
            loop_iterators: facts.iterators.iter().map(|it| it.storage.index()).collect(),
            column_places: facts.columns.iter().map(|c| c.place.clone()).collect(),
            drop_notes: facts.bindings.locals.keys()
                .map(|&l| (l, crate::ty_notes::drop_note(tcx, body.local_decls[l].ty)))
                .filter(|(_, note)| !note.is_empty())
                .collect(),
            drop_records, calls, rc_calls, written_calls, chained_methods, result_types, pass_locals: routes.pass_locals.clone(), pass_locals_partial: routes.pass_locals_partial.clone(), pass_deads: routes.pass_deads.clone(), function: tcx.def_path_str(function.body),
            first_line: rows.clone().min().unwrap_or(function.line).min(function.line),
            last_line: rows.max().unwrap_or(function.line),
            ends: end_occurrences, places, places_by_local, arrows, arrow_records, arrow_instances, record_exec, record_apart, release_notes, coverage, fn_line: function.line, effects, branch_rows, arm_rows: routes.arm_rows.clone(),
            return_is_unit, return_is_copy, return_is_ref: ret_ty.is_ref(), return_type: super::semantics::ValueType::of(tcx, typing_env, body.return_ty()), return_paths, params, writes, owner_writes, payload_borrows, temporaries, synthetic_types, identity,
            loop_exit_arms: continuations.iter().filter(|a| loop_branches.contains(&a.branch)).map(|a| (branch_key(a.branch), a.index)).collect(),
            transfers, branch_result_transfers, constructions, transfer_exemptions, transfer_inventory, never_returning, reborrow_kills, never_initialized, param_arrivals, unused_args: transfer_census::unused_args(body), union_reads: transfer_census::union_reads(tcx, body),
            running: runs.iter().copied().filter(|b| !body[*b].is_cleanup).collect(),
            payload_holders: facts.payload_holders.clone(),
            stored_in_receiver: facts.call_relationships.calls.iter().filter_map(|call| {
                    let TerminatorKind::Call { func, fn_span, .. } = &body[call.location.block].terminator().kind else { return None };
                    let callee = callee_name(tcx, func, *fn_span)?;
                    Some((callee.rsplit("::").next().unwrap_or(&callee).to_owned(), call.holders.as_ref()?.receiver.as_ref()?))
                })
                .flat_map(|(callee, receiver)| receiver.loans.iter().filter(|operand| operand.signature_tied && receiver.stored_arguments.contains(&operand.argument))
                    .map(move |operand| (operand.loan, (receiver.place.name.clone(), callee.clone()))))
                .fold(BTreeMap::new(), |mut acc: BTreeMap<usize, Vec<(String, String)>>, (loan, store)| {
                    let stores = acc.entry(loan).or_default();
                    if !stores.contains(&store) { stores.push(store); }
                    acc
                }),
            stored_through,
            tied_only,
            places_by_locals, loop_heads,
            loop_ends: routes.loops.iter().filter(|lp| lp.ends).map(|lp| lp.end).collect(),
            loop_rows: routes.loops.iter().flat_map(|lp| [lp.head, lp.end]).collect(),
            let_patterns: let_bindings.patterns, same_names: same_name_bindings(tcx, body, facts),
            branch_forks: facts.switches.iter().filter_map(|sw| Some((branch_key(sw.branch?), sw.edge.switch)))
                .fold(BTreeMap::new(), |mut acc, (k, loc)| {
                    acc.entry(k).and_modify(|cur| {
                        if exec_order.before(loc, *cur) { *cur = loc; }
                    }).or_insert(loc);
                    acc
                }),
            branch_joins: fork_rows.iter().filter_map(|(b, _)| Some((branch_key(*b), facts.legs.join(*b)?))).collect(),
            exec_order,
        }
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
        // Task A: the place's identity in the body's arena (its MIR locals,
        // or its compiler temporary; the name is only its label).
        let place_ix = arena.place(DrawPlace { locals: locals.iter().map(|l| l.as_usize()).collect(),
            synthetic: column.synthetic.cloned(), typed: column.places.to_vec(), label: name.to_owned() });
        // A `let` binding that doesn't exist at `at` (`_ => unreachable!()`
        // in `let s = match …`, the `?` in `let s = o?;`): no read of the
        // completed binding reaches it, so on that path the binding has no
        // scope to leave.
        let pending = |at: rustc_middle::mir::Location| !locals.is_empty() && locals.iter().all(|local|
            let_bindings.reads.contains_key(local) && !let_bindings.exists(*local, at));
        // S2: a store into the place's slot, drawn on `row`, before its
        // `let` finishes on a later row (every local of the place's).
        let staged = |at: rustc_middle::mir::Location, row: usize| {
            let mut all = locals.iter().map(|local| let_bindings.staged(*local, at, row));
            let first = all.next().flatten()?;
            all.all(|s| s == Some(first)).then_some(first)
        };
        let mut boundaries = Vec::new();
        let mut selections: BTreeMap<Selection, usize> = BTreeMap::new();
        let mut attachments: BTreeMap<Attachment, usize> = BTreeMap::new();
        let mut unexplained = Vec::new();
        let mut borrow_receipts = Vec::new();
        // The place's observations per drawn leg, in row order (task A:
        // each with its MIR location and its site).
        let mut per_leg: BTreeMap<Leg, Vec<Observation>> = BTreeMap::new();
        let mut cell_after: BTreeMap<(Leg, usize), CellRef> = BTreeMap::new();
        let mut checked_loan_cells: BTreeMap<(Leg, usize), CellRef> = BTreeMap::new();
        let mut join_cells: BTreeMap<(Leg, usize), Vec<rustc_hir::HirId>> = BTreeMap::new();
        let mut cell_before: BTreeMap<(Leg, usize), SegmentPoint> = BTreeMap::new();
        let mut boundary_legs: Vec<Vec<rustc_hir::HirId>> = Vec::new();
        // Rows where a leg takes a joined state (a join, a loop exit, a break
        // target, a resumed arm's exit): there the leg the branch left is live.
        let mut join_marks: Vec<(usize, Leg)> = Vec::new();
        let mut reinit_legs: BTreeSet<Leg> = BTreeSet::new();
        let mut carried: BTreeMap<Leg, Vec<Carried>> = BTreeMap::new();
        let mut row_occurrences: BTreeMap<(Leg, usize), Vec<EffectOccurrence>> = BTreeMap::new();
        // Loop exits: (leg the loop leaves, row, state, location).
        let mut loop_exits: Vec<(Leg, usize, Option<Permission>, Option<rustc_middle::mir::Location>, SiteId)> = Vec::new();
        // Task B2: each branch's sites where its arms meet again on the leg
        // it left (its join, or the arm that goes on resuming it): an arm's
        // edge into its join ends there (`lane_plan`).
        let mut join_sites: BTreeMap<BranchId, BTreeSet<SiteId>> = BTreeMap::new();
        // Task B2: the sites where a loop's arm goes on past the loop
        // (`goes_on`): the run from one is that path leaving the loop.
        let mut exit_sites: BTreeSet<SiteId> = BTreeSet::new();
        // #2020: the sites of the samples after a `for` loop's exit
        // (`Routes::after_loop`): the run into one is the path leaving the
        // loop.
        let mut after_loop_sites: BTreeSet<SiteId> = BTreeSet::new();
        // (t5b: the loans each site's cell keeps the place lent by, with
        // whether each is made by code that runs, `LoanInfo::runs`.)
        let mut site_loans: BTreeMap<SiteId, BTreeSet<(usize, bool)>> = BTreeMap::new();
        // geoM (M1): break targets where the incoming routes leave the place
        // in different states: each is a join site (its mark states the merge).
        let mut merge_sites: BTreeSet<SiteId> = BTreeSet::new();
        let mut merge_causes: BTreeMap<SiteId, &'static str> = BTreeMap::new();
        // D15: the observations of rows that never run (`never_runs`).
        let mut dead_sites: BTreeSet<SiteId> = BTreeSet::new();
        let mut seam_tags: Vec<(Leg, usize, &'static str)> = Vec::new();
        let mut loop_heads_at: Vec<(Leg, usize, LoopSpan)> = Vec::new();
        // The legs each branch leaves (a nested branch leaves its arm).
        let mut parents: Vec<(rustc_hir::HirId, Leg)> = Vec::new();
        // (Branches in first-seen order: `HirId` has no order.)
        let mut branches: Vec<(rustc_hir::HirId, Vec<SourceArm>)> = Vec::new();
        // Samples in row order, and within a row in MIR order (reverse
        // postorder of their blocks, then statement): a row's last state is
        // what its last instruction leaves.
        // A loop's exit is drawn after its last pass: a continuation's
        // samples before the end of the loop's body sit on that end row.
        let body_end = |arm: &SourceArm| samples.iter()
            .filter(|s| s.leg.iter().any(|a| a.branch == arm.branch && a != arm)).map(|s| s.row).max();
        // (Not the loop's body arm: a `return` inside the body makes it a
        // path to the function's exit too, but its rows run inside the loop,
        // before the other arms' last row.)
        let head_of = |arm: &SourceArm| fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r);
        let runs_inside = |arm: &SourceArm, end: usize| head_of(arm).is_some_and(|head| samples.iter()
            .any(|s| s.leg.contains(arm) && s.row > head && s.row < end));
        let ends: Vec<(SourceArm, usize)> = continuations.iter().filter(|arm| loop_branches.contains(&arm.branch))
            .filter_map(|arm| Some((*arm, body_end(arm)?))).filter(|(arm, end)| !runs_inside(arm, *end)).collect();
        // An arm-entry sample is the switch edge into the arm: drawn on the
        // arm's entry row, not on its first statement.
        // (Nor above its branch's fork: an edge from an instruction with no
        // source location, the jump from a failed let-chain test into the
        // `else`, has a dummy row.)
        let entry_row = |sample: &Sample| match sample.boundary {
            LegBoundary::ArmEntry(arm) => {
                let fork = head_of(&arm).filter(|fork| sample.row < *fork);
                arm_rows.iter().find(|(a, _)| *a == arm).map(|(_, r)| *r)
                    .filter(|r| *r <= sample.row || fork.is_some()).or(fork).unwrap_or(sample.row)
            }
            _ => sample.row,
        };
        // (Only the exit tested at the loop's head moves: a `break` path's
        // samples inside the body keep their own rows.)
        let head_row = |arm: &SourceArm| fork_rows.iter().find(|(b, _)| *b == arm.branch).map(|(_, r)| *r);
        // (Code that runs after a break target, such as `let (s, n) = loop
        // { … };`'s binding, is drawn no higher than the target's row: the
        // line after the loop doesn't run above it.)
        // (Likewise code after a join drawn below the MIR join's own row,
        // `join_below_arms`: the store of `(x, n) = match k { … };` runs
        // after the arms, on the match's first row.)
        let after_target = |sample: &Sample| point_locations(sample.output).first().copied().map_or(0, |at| targets.iter()
            .filter(|(to, _, _, _)| after_join(at, *to)).map(|(_, row, _, _)| *row)
            .chain(routes.late_joins.iter().filter(|(to, _)| after_join(at, *to)).map(|(_, row)| *row)).max().unwrap_or(0));
        // (A leaving arm's exit path is drawn on its exit's row, `Routes`.)
        // An arm's exit (its edge into the join, and the statement it
        // leaves from) is drawn no higher than the arm's last row: MIR gives
        // the goto that ends the arm the branch expression's span, whose
        // row is the fork's.
        let arm_exit_at: Vec<(rustc_middle::mir::Location, SourceArm)> = samples.iter().filter_map(|s| match s.boundary {
            LegBoundary::ArmExit(arm) => Some((*point_locations(s.input).first()?, arm)),
            _ => None,
        }).collect();
        let arm_exit_row = |sample: &Sample| -> usize {
            let at = point_locations(sample.input).first().copied();
            let arm = match sample.boundary {
                LegBoundary::ArmExit(arm) => Some(arm),
                _ => arm_exit_at.iter().find(|(l, _)| Some(*l) == at).map(|(_, a)| *a),
            };
            arm.and_then(|arm| arm_ends.iter().find(|(a, _)| *a == arm)).map_or(0, |(_, end)| *end)
        };
        // A `for` loop's end-of-pass cleanup (the storage end of the binding
        // each pass declares, `for item in …`'s item) is drawn on the loop's
        // last line, where the pass ends, not on the head row its span
        // names.
        let pass_end_row = |sample: &Sample| -> usize {
            if !matches!(sample.boundary, LegBoundary::Cleanup(_)) { return 0; }
            sample.leg.iter().filter_map(|arm| routes.loop_body.get(&branch_key(arm.branch))
                .filter(|(_, body)| *body == arm.index && head_row(arm).is_some_and(|head| sample.row <= head)).map(|(end, _)| *end))
                .max().unwrap_or(0)
        };
        // (A destructuring pattern's binding stores run once its `let`'s
        // initializer has: drawn no higher than the initializer's last row,
        // `LetBindings::pattern_rows`.)
        let pattern_row = |sample: &Sample| point_locations(sample.output).first()
            .and_then(|at| let_bindings.pattern_rows.get(at)).copied().unwrap_or(0);
        // (A guarded arm's attempt, its pattern's test and its guard,
        // `Routes::in_arm`, runs before the arm's own code: the by-value
        // bindings its pattern makes once the guard holds, on the pattern's
        // row, are drawn no higher than the guard's last row.)
        let mut attempt_ends: Vec<(SourceArm, usize)> = Vec::new();
        for (&i, kept) in &routes.in_arm {
            for arm in kept.iter().filter(|a| !continuations.contains(a)) {
                match attempt_ends.iter_mut().find(|(a, _)| a == arm) {
                    Some((_, row)) => *row = (*row).max(samples[i].row),
                    None => attempt_ends.push((*arm, samples[i].row)),
                }
            }
        }
        let attempt_row = |sample: &Sample| attempt_ends.iter().filter(|(arm, _)| sample.leg.contains(arm)).map(|(_, row)| *row).max().unwrap_or(0);
        // (txfix5: an arm's switch edge whose only effects on the place are
        // loan ends, `None => break` after `match cur.as_mut()`: rustc's
        // region of the loan holds the switch and no point of the arm (NLL
        // `'?3` ∌ bb6), so the loan ends at the match. An arm that goes on
        // as the leg it leaves (a loop's `break` arm, drawn on that leg) has
        // no line of its own to carry the end's mark down to its first row:
        // the mark is on the branch's fork row, in the fork's dot, never
        // floating below it (a `match` in a `loop`, not the loop's test). (An arm with a lane of its own states it on the
        // arm's first row, the arm-entry convention; its lane from the fork
        // is not lent.) The states the lanes are drawn from stay put.)
        let fork_end = |index: usize| -> Option<usize> {
            let LegBoundary::ArmEntry(arm) = samples[index].boundary else { return None };
            // (Not a loop's own test, `while let` / `for`: its exit path is
            // drawn after the loop's last pass, and its mark with it.)
            if routes.desugared_tests.contains(&branch_key(arm.branch))
                || canonical_sample_leg(&samples[index], index, continuations, resumes, exit_paths, nesting, after_join, &routes.in_arm).contains(&arm) { return None; }
            let mut kinds = by_sample.get(&index).into_iter().flatten()
                .filter(|(place, _, local)| place == name && local.is_none_or(|l| locals.contains(&l))).map(|(_, kind, _)| *kind).peekable();
            (kinds.peek().is_some() && kinds.all(|k| matches!(k, EffectKind::BorrowEnd | EffectKind::HoldEnd)))
                .then(|| head_of(&arm)).flatten()
        };
        let drawn_row = |index: usize| {
            let sample = &samples[index];
            // (A `for` loop's `None` edge is drawn at the loop's end only on a
            // place still in use there: a reference whose last use came
            // earlier has no line there, and states the end on its own row.)
            let exit_row = routes.exit_rows.get(&index).copied().filter(|_| !routes.exhaustion_samples.contains(&index)
                || table.row_plan_cell(function, column, sample.input).is_some_and(|c| live_value(&Drawn::of(c.cell).permission())));
            exit_row.unwrap_or_else(|| ends.iter()
                .filter(|(arm, _)| sample.leg.contains(arm) && head_row(arm).is_some_and(|head| sample.row <= head))
                .map(|(_, end)| *end).fold(entry_row(sample), usize::max).max(after_target(sample)).max(arm_exit_row(sample))
                .max(pass_end_row(sample)).max(pattern_row(sample)).max(attempt_row(sample)))
        };
        let mut order: Vec<usize> = (0..samples.len()).collect();
        order.sort_by_key(|&i| {
            let at = point_locations(samples[i].output).first().copied();
            (drawn_row(i), at.map_or(usize::MAX, |l| rpo.get(l.block.index()).copied().unwrap_or(usize::MAX)),
                at.map_or(0, |l| l.statement_index), i)
        });
        // (mf7: the stroke content each leg last observed, `content_changed`.)
        let mut last_content: BTreeMap<Leg, (Option<Vec<String>>, Option<bool>)> = BTreeMap::new();
        for index in order {
            let sample = &samples[index];
            let row = drawn_row(index);
            // The leg as the place's timeline sees it: a loop's arm that
            // continues after it is its parent leg's continuation.
            let sample_leg = canonical_sample_leg(sample, index, continuations, resumes, exit_paths, nesting, after_join, &routes.in_arm);

            for (depth, arm) in sample_leg.iter().enumerate() {
                let parent = leg_label(&sample_leg[..depth]);
                if !parents.iter().any(|(b, p)| *b == arm.branch && *p == parent) { parents.push((arm.branch, parent)); }
                let at = branches.iter().position(|(b, _)| *b == arm.branch).unwrap_or_else(|| {
                    branches.push((arm.branch, Vec::new()));
                    branches.len() - 1
                });
                let arms = &mut branches[at].1;
                if !arms.contains(arm) { arms.push(*arm); }
            }
            let input = table.row_plan_cell(function, column, sample.input);
            let output = table.row_plan_cell(function, column, sample.output);
            // (A sample in code that never runs, reached only by borrowck's
            // imaginary edges, with no cell for the place on either side:
            // nothing runs there for the place's line to stop at, and no
            // state to show. It observes nothing: no hole.)
            if input.is_none() && output.is_none()
                && !point_locations(sample.input).iter().chain(point_locations(sample.output).iter()).all(|l| routes.runs.contains(&l.block)) { continue; }
            let label = leg_label(&sample_leg);
            // Task A: the sample's input and output are sites of their own
            // (whatever their permissions), joined by the instruction.
            let route = arena.route(sample.leg.iter().map(arm_id).collect(), &label);
            let edge_only = sample.input == sample.output && matches!(sample.input, SegmentPoint::Edge { .. });
            let in_site = arena.site(place_ix, SiteOrigin::Mir { sample: index, point: sample.input, phase: if edge_only { Phase::Edge } else { Phase::Input } },
                route, row, input.is_some().then_some(CellRef::Point(sample.input)), input.is_some().then_some(CellRef::Point(sample.input)), Vec::new());
            let out_site = if edge_only { in_site } else {
                arena.site(place_ix, SiteOrigin::Mir { sample: index, point: sample.output, phase: Phase::Output },
                    route, row, output.is_some().then_some(CellRef::Point(sample.output)), output.is_some().then_some(CellRef::Point(sample.output)), Vec::new())
            };
            let (drawn_in, drawn_out) = (input.map(|i| Drawn::of(i.cell)), output.map(|o| Drawn::of(o.cell)));
            let (before, mut after) = (drawn_in.as_ref().map(Drawn::permission), drawn_out.as_ref().map(Drawn::permission));
            // (Until something acts on the field again: the table's later
            // cells keep the stale state too.)
            let acts_here = by_sample.get(&index).into_iter().flatten().any(|(place, kind, _)| place == name && *kind != EffectKind::Init);
            if acts_here || after.as_ref().is_some_and(Permission::has_value) { reinit_legs.remove(&label); }
            let was_active = reinit_legs.contains(&label);
            if reinit_fields.contains(&(index, name.to_owned())) { reinit_legs.insert(label.clone()); }
            let stale = |state: &mut Permission| if matches!(state.init, "moved" | "maybe" | "partly") { state.init = "own"; state.partial = false; };
            let mut before = before;
            if was_active { if let Some(b) = before.as_mut() { stale(b); } }
            if reinit_legs.contains(&label) { if let Some(a) = after.as_mut() { stale(a); } }
            // (Dropping parent-leg samples inside a branch's MIR region was
            // tried: more false strokes, see the report.)
            let _ = (regions, dominates);
            // No-MIR rows (the neighbour rule): nothing runs on this leg
            // between its previous point and this row, so the line arrives
            // here in the state it had (the sample's input). An arm's first
            // point arrives from its fork row in the state it entered with.
            // (Only where no deeper leg runs in between: rows a nested
            // branch's arms run aren't this leg's to carry.)

            let nested_between = |from: usize, to: usize| per_leg.iter()
                .any(|(l, ps)| (label.is_empty() && !l.is_empty() || l != &label && l.starts_with(&label)) && ps.iter().any(|o| o.row > from && o.row < to));
            let nested_fork = |from: usize| nested_between(from, row);
            let nested_effect = per_leg.get(&label).and_then(|ps| ps.last()).is_some_and(|o| nested_between(o.row, row));
            {
                let at_in = point_locations(sample.input).first().copied();
                // (And only when the leg it left had that state at the fork
                // and kept it to this row: a borrow between the fork row and
                // the arm's first sample is the parent's, `v.first()` before
                // a `let … else`.)
                let parent = leg_label(&sample_leg[..sample_leg.len().saturating_sub(1)]);
                let parent_keeps = |fork: usize| per_leg.get(&parent).is_some_and(|ps| {
                    ps.iter().filter(|o| o.row <= fork).last().is_some_and(|o| o.state == before)
                        && ps.iter().filter(|o| o.row > fork && o.row <= row).all(|o| o.state == before)
                });
                let fork_ok = sample_leg.last().and_then(|arm| fork_rows.iter().find(|(b, _)| *b == arm.branch)).map(|(_, f)| *f)
                    .filter(|fork| !nested_fork(*fork) && parent_keeps(*fork));
                // (Task B: a guarded arm's attempt, `Routes::in_arm`, starts
                // where the path that leads there is: the leg it leaves holds
                // the attempt's input up to its first point, the entry edge.)
                if routes.in_arm.get(&index).is_some_and(|kept| kept.iter().any(|a| !continuations.contains(a)))
                    && per_leg.get(&label).is_none_or(|p| p.is_empty()) && input.is_some() {
                    let parent_leg = canonical_sample_leg(sample, index, continuations, resumes, exit_paths, nesting, after_join, &BTreeMap::new());
                    let parent_label = leg_label(&parent_leg);
                    if parent_label != label {
                        let parent_route = arena.route(parent_leg.iter().map(arm_id).collect(), &parent_label);
                        let site = arena.derived(place_ix, "attempt_entry", Some(in_site), parent_route, row);
                        per_leg.entry(parent_label.clone()).or_default().push(Observation { row, state: before.clone(), at: at_in, site });
                        cell_after.entry((parent_label, row)).or_insert(CellRef::Point(sample.input));
                    }
                }
                let points = per_leg.entry(label.clone()).or_default();
                // (The leg's previous observation runs into this sample's
                // input: the compiler proves it where both observe one point.)
                if let Some(prev) = points.last() {
                    let proven = arena.point(prev.site).is_some_and(|p| p == sample.input);
                    arena.edge(prev.site, in_site, FlowRole::Sequence, proven);
                }
                let arrival = match points.last().map(|o| (&o.row, &o.state)) {
                    Some((r, state)) if *r < row && state.is_some() && *state == before && before != after && !nested_effect => Some(vec![row]),
                    // An arm's first point arrives from its fork row in the
                    // state it was entered with (the arm's entry edge, the
                    // state the renderer reads before the arm's first mark).
                    None => fork_ok.filter(|fork| *fork < row && before.as_ref().is_some_and(Permission::has_value))
                        .map(|fork| vec![fork, row]),
                    _ => None,
                };
                let from = points.last().map(|o| o.row);
                let first = points.is_empty();
                // (An arm entered by its switch edge, `ArmEntry`, is lent as
                // the edge leaves it from the fork on: a loan the edge ends,
                // the `None` arm's, restricts nothing on the whole arm, D2.
                // A holder whose own use ends there keeps its line to its
                // end's mark.)
                let entered = if first && matches!(sample.boundary, LegBoundary::ArmEntry(_)) && after.as_ref().is_some_and(Permission::has_value)
                    && after.as_ref().map(|p| p.reference_live) == before.as_ref().map(|p| p.reference_live) {
                    after.clone()
                } else { before.clone() };
                for r in arrival.into_iter().flatten() {
                    // (The input cell carried to the arrival row: a derived
                    // site of the input, not an observation of its own.)
                    let site = arena.derived(place_ix, "arrival", Some(in_site), route, r);
                    points.push(Observation { row: r, state: entered.clone(), at: at_in, site });
                    if input.is_some() {
                        cell_after.entry((label.clone(), r)).or_insert(CellRef::Point(sample.input));
                    }
                    carried.entry(label.clone()).or_default().push(Carried { row: r, from: from.unwrap_or(row), at: at_in,
                        to: if first { "arm entry" } else { "effect" } });
                }
            }
            if input.is_some() {
                cell_before.entry((label.clone(), row)).or_insert(sample.input);
            }
            if output.is_some() {
                cell_after.insert((label.clone(), row), CellRef::Point(sample.output));
            }
            // S2: before its `let` finishes the binding doesn't exist (E0425
            // inside its own initializer): what MIR stores in its slot is the
            // initializer's value, which no stroke of the binding draws. (A
            // branch's arms keep their lanes, D1's staging: they lead to the
            // join, where the binding gets the selected value.)
            // (A row that never runs keeps the checked path's line, whose
            // note says so: `stroke_title` states the staged value there.)
            let staging = point_locations(sample.output).first().and_then(|&at| staged(at, row));
            let dead_row = dead_points.iter().any(|(r, _)| *r == row);
            let shown = if staging.is_some_and(|s| s.init != LetInit::Branch) && !dead_row { None } else { after.clone() };
            if let Some(cell) = output.as_ref().map(|o| match o.cell { Ok(c) => &c.lent, Err(c) => &c.lent }) {
                let loans: BTreeSet<(usize, bool)> = cell.iter().map(|l| (l.loan, table.loan(function, l.loan).is_none_or(|info| info.runs))).collect();
                if loans.iter().any(|(_, runs)| !runs) {
                    checked_loan_cells.entry((label.clone(), row)).or_insert(CellRef::Point(sample.output));
                }
                site_loans.insert(out_site, loans);
            }
            per_leg.entry(label.clone()).or_default().push(Observation { row, state: shown.clone(), at: point_locations(sample.output).first().copied(), site: out_site });
            if routes.after_loop.contains(&index) { after_loop_sites.insert(out_site); }
            // (Task B: a loop arm that goes on after the loop is that path's
            // own arm on its code, `Routes::in_arm`, and the same path is the
            // leg it goes on as: the leg's line runs through the arm's exit
            // to the code after the loop. The point is one MIR point on both,
            // a derived site of the arm's.)
            if routes.in_arm.get(&index).is_some_and(|kept| kept.iter().any(|a| continuations.contains(a))) {
                let goes_on = canonical_sample_leg(sample, index, continuations, resumes, exit_paths, nesting, after_join, &BTreeMap::new());
                let goes_on_label = leg_label(&goes_on);
                if goes_on_label != label {
                    let goes_on_route = arena.route(goes_on.iter().map(arm_id).collect(), &goes_on_label);
                    let site = arena.derived(place_ix, "goes_on", Some(out_site), goes_on_route, row);
                    exit_sites.insert(site);
                    let points = per_leg.entry(goes_on_label.clone()).or_default();
                    if let Some(prev) = points.last() { arena.edge(prev.site, site, FlowRole::Sequence, false); }
                    points.push(Observation { row, state: shown, at: point_locations(sample.output).first().copied(), site });
                    if output.is_some() { cell_after.insert((goes_on_label, row), CellRef::Point(sample.output)); }
                }
            }
            // A branch whose other arms leave: the arm that goes on hands its
            // exit state to the leg the branch left (its only join).
            if let LegBoundary::ArmExit(arm) = sample.boundary {
                if let Some((_, to)) = resumes.iter().find(|(r, _)| *r == arm) {
                    if let Some(depth) = sample_leg.iter().position(|a| *a == arm) {
                        // (Where the branch expression ends, when a leaving
                        // arm's rows come after the resumed one's: the leg
                        // the branch left goes on after them.)
                        let row = end_rows.iter().find(|(b, _)| *b == arm.branch).map_or(row, |(_, end)| row.max(*end));
                        let parent = leg_label(&sample_leg[..depth]);
                        let route = arena.route(sample_leg[..depth].iter().map(arm_id).collect(), &parent);
                        let site = arena.derived(place_ix, "resumed", Some(out_site), route, row);
                        join_sites.entry(branch_key(arm.branch)).or_default().insert(site);
                        loop_exits.push((parent, row, after.clone(), Some(*to), site));
                        seam_tags.push((leg_label(&sample_leg[..depth]), row, "resumed"));
                    }
                }
            }
            let key_changed = match (input, output) {
                (Some(a), Some(b)) => DrawKey::of(a.cell) != DrawKey::of(b.cell),
                (None, None) => false,
                _ => true,
            };
            // (mf7: a statement that changes what the place's stroke states
            // with its permission unchanged, another part moved out of a
            // partly moved place, a ManuallyDrop's contents taken or written
            // again: the stroke must not run on over the change.)
            let content = |cell: super::table::RowCell<'_>| match cell {
                Ok(c) => (c.parts.as_ref().map(|p| p.moved.clone()), c.manually_taken.as_ref().map(|t| t.maybe)),
                Err(_) => (None, None),
            };
            // (Where the table has no cell before the statement, the leg's
            // last observed one: a write through a raw pointer, `ptr::write`.)
            let previous = match input {
                Some(a) => Drawn::of(a.cell).has_value().then(|| content(a.cell)),
                None => last_content.get(&label).cloned(),
            };
            let content_changed = sample.effect && output.is_some_and(|b| Drawn::of(b.cell).has_value()
                && previous.as_ref().is_some_and(|p| *p != content(b.cell)));
            match output {
                Some(b) if Drawn::of(b.cell).has_value() => { last_content.insert(label.clone(), content(b.cell)); }
                Some(_) => { last_content.remove(&label); }
                None => {}
            }
            let effects: BTreeSet<EffectKind> = by_sample.get(&index).into_iter().flatten()
                .filter(|(place, _, local)| place == name && local.is_none_or(|l| locals.contains(&l)))
                .map(|(_, kind, _)| *kind).collect();
            let mut occurrences: Vec<(usize, EffectOccurrence)> = ctx.sample_ids.get(&index).into_iter().flatten()
                .filter(|(place, local, _)| place == name && local.is_none_or(|l| locals.contains(&l)))
                .map(|&(_, _, id)| (id, EffectOccurrence { id: ctx.ids[id].0.clone(), ix: EffectIx(id as u32), edge: ctx.ids[id].1, raw_leg: leg_label(&sample.leg),
                    before: Some(CellRef::Point(sample.input)), after: Some(CellRef::Point(sample.output)) }))
                .collect();
            occurrences.sort_by_key(|(id, _)| (ctx.ids[*id].2, *id));
            occurrences.dedup_by_key(|(id, _)| *id);
            let occurrences: Vec<EffectOccurrence> = occurrences.into_iter().map(|(_, o)| o).collect();
            // Task A: each effect at the sample is a site between its input
            // and output, in MIR order.
            let mut sample_sites = vec![in_site];
            for o in &occurrences {
                let site = arena.site(place_ix, SiteOrigin::Effect { sample: index, effect: o.ix }, route, row, o.before, o.after, vec![o.ix]);
                sample_sites.push(site);
            }
            if out_site != in_site { sample_sites.push(out_site); }
            for pair in sample_sites.windows(2) { arena.edge(pair[0], pair[1], FlowRole::Within, true); }
            row_occurrences.entry((label.clone(), row)).or_default().extend(occurrences.iter().cloned());
            // A changed sample with no fact attached to it on this place:
            // the attachment rules look for the fact that explains it.
            // (A loan of part of a reference's referent starting or ending
            // changes what the stroke states, not its style, #1073.)
            let part_loans = |d: &Drawn| -> Vec<usize> { d.lent.iter().filter(|(_, kind)| kind.starts_with("part")).map(|(loan, _)| *loan).collect() };
            let attachment = match (&drawn_in, &drawn_out) {
                (Some(a), Some(b)) if effects.is_empty() && (before != after || content_changed || part_loans(a) != part_loans(b)) => {
                    let locations: BTreeSet<_> = point_locations(sample.input).into_iter()
                        .chain(point_locations(sample.output)).collect();
                    let records = locations.iter().flat_map(|at| ctx.by_location.get(at).into_iter().flatten())
                        .map(|&i| &ctx.records[i]);
                    let receipt = locations.iter().any(|at| ctx.writes.get(at).is_some_and(|w| !w.is_disjoint(locals)));
                    attach_rule(name, a, b, records, receipt)
                }
                _ => None,
            };
            if let Some(rule) = attachment { *attachments.entry(rule).or_insert(0) += 1; }
            // The place starts holding a loan here: it receives a borrow,
            // whether it is a reference or a value that carries one.
            if let Some(after_cell) = &drawn_out {
                let held_before: BTreeSet<usize> = drawn_in.iter().flat_map(|d| d.holds.iter().copied()).collect();
                if after_cell.holds.iter().any(|loan| !held_before.contains(loan))
                    && !borrow_receipts.iter().any(|(r, _)| *r == row)
                {
                    if let Some(&at) = point_locations(sample.output).first() { borrow_receipts.push((row, at)); }
                }
            }
            // A storage end of an empty slot is no effect a student sees
            // (EmptyStorage); any other fact is.
            let effects = if inherited_ends.contains(&(index, name.to_owned())) {
                // (A move inherited from the parent only on a field the
                // drawing shows, one with a dot of its own: otherwise its
                // column has no line for the move to end.)
                let shown = boundaries.iter().any(|b: &ModelBoundary| b.selection.is_dot() && !b.effects.is_empty());
                inherited_end(effects, before.as_ref().map(Permission::has_value)).into_iter()
                    .filter(|k| *k != EffectKind::Move || shown).collect()
            } else { effects };
            let holds_value = before.as_ref().is_some_and(Permission::has_value) || after.as_ref().is_some_and(Permission::has_value);
            let direct = effects.iter().any(|k| *k != EffectKind::StorageDead) || !effects.is_empty() && holds_value;
            let mut selection = select(before.as_ref(), after.as_ref(), direct || attachment.is_some(), sample.effect, key_changed);
            if content_changed && matches!(selection, Selection::SamePermission | Selection::Unchanged | Selection::Lifetime) { selection = Selection::Unexplained; }
            if debug().model_dump.as_deref().is_some_and(|v| v.strip_suffix('*') == Some(&name[..])) {
                eprintln!("DUMPALL {name} #{index} row {row} (sample row {}) leg [{label}] {:?} in {:?} out {:?} {:?}->{:?} {:?} content {:?} -> {:?} effect {}", sample.row,
                    sample.boundary, sample.input, sample.output, before.as_ref().map(|p| p.init), after.as_ref().map(|p| p.init), effects,
                    input.map(|a| content(a.cell)), output.map(|b| content(b.cell)), sample.effect);
            }
            if debug().model_dump.as_deref().is_some_and(|v| v == &name[..]) && (key_changed || !effects.is_empty()) {
                eprintln!("DUMP {name} row {row} (sample row {}) leg [{label}] {:?} in {:?} out {:?} {:?} {:?}", sample.row,
                    sample.boundary, sample.input, sample.output, effects, selection);
            }
            if selection == Selection::Effect && !effects.is_empty()
                && effects.iter().all(|k| matches!(k, EffectKind::BorrowEnd | EffectKind::HoldEnd))
                // (Or a place with no cell on either side: its storage has
                // ended, it has no line to put the dot on.)
                && (before.as_ref().is_some_and(|b| before == after && !live_value(b)) || before.is_none() && after.is_none())
            {
                selection = Selection::DeadHolderRelease;
            }
            *selections.entry(selection).or_insert(0) += 1;
            if selection == Selection::Unexplained { unexplained.push(row); }
            if selection.is_dot() {
                // A liveness-only change doesn't split the place's own
                // timeline at a branch (it ends a reference's use, D9).
                // (A loan of part of a reference's referent starting or
                // ending is a change too, though not of its style, #1073.)
                let parts = |d: &Option<Drawn>| -> Vec<usize> { d.iter().flat_map(|d| d.lent.iter())
                    .filter(|(_, kind)| kind.starts_with("part")).map(|(loan, _)| *loan).collect() };
                let liveness_only = matches!((&before, &after), (Some(a), Some(b))
                    if Permission { reference_live: None, ..a.clone() } == Permission { reference_live: None, ..b.clone() })
                    && parts(&drawn_in) == parts(&drawn_out);
                if !liveness_only { boundary_legs.push(sample_leg.iter().map(|arm| arm.branch).collect()); }
                let at = point_locations(sample.output).first().copied();
                let drops = ctx.drops.get(&index).into_iter().flatten()
                    .filter(|(path, local, _)| path == name && local.is_some_and(|l| locals.contains(&l)))
                    .map(|(_, _, drop)| drop.clone()).collect();
                let reassigned_value = ctx.reassignments.get(&index).is_some_and(|places| places.contains(name));
                let assigned_part = ctx.part_assignments.get(&index).and_then(|parts| parts.get(name)).cloned()
                    .filter(|part| part != name);
                // (A storage end where the binding doesn't exist, on the way
                // out of its own initializer, ends nothing it has.)
                let unbound = !effects.is_empty() && effects.iter().all(|e| matches!(e, EffectKind::StorageDead | EffectKind::ScopeEnd))
                    && at.is_some_and(&pending);
                // (The loans the facts at this occurrence issue or end on the place.)
                let loans: BTreeSet<usize> = point_locations(sample.output).iter().flat_map(|l| ctx.by_location.get(l).into_iter().flatten())
                    .map(|&i| &ctx.records[i]).filter(|r| r.places.iter().any(|p| p == name)).filter_map(|r| r.loan).collect();
                let staged = staging.filter(|_| effects.iter().any(|e| matches!(e, EffectKind::Init | EffectKind::Borrow | EffectKind::Copy | EffectKind::Move)));
                // (Where the mark would be drawn below the fork: a one-row
                // arm's is on the fork's row already.)
                boundaries.push(ModelBoundary { sample: Some(index), row: fork_end(index).filter(|fork| *fork < row).unwrap_or(row), leg: label, assigned_part, unbound, staged, drops, reassigned_value, changed: key_changed, selection, attachment, at, effects, occurrences,
                    structure: structure(sample.boundary), point: Some(sample.output), loans, sites: sample_sites, ..Default::default() });
            }
        }
        for &(row, effect, structure, effect_ix) in extra {
            // (A parameter's end where the function returns.)
            let route = (structure == "fn_exit").then(|| Route { kind: None, site: None, row, written: None, leaves_fn: true, leaves: Vec::new(), outlived: false });
            let trunk = arena.route(Vec::new(), &Leg::default());
            let site = arena.site(place_ix, SiteOrigin::Structural { what: structure, effect: effect_ix }, trunk, row, None, None, effect_ix.into_iter().collect());
            boundaries.push(ModelBoundary { row, effects: BTreeSet::from([effect]), structure, route, sites: vec![site], ..Default::default() });
        }
        // Exits the place outlives (a `break` out of a loop it was declared
        // before): their leg, row and route.
        let mut passing: Vec<(Leg, usize, Route)> = Vec::new();
        // A function exit ends every place that still has a cell there.
        if debug().model_dump.as_deref().is_some_and(|v| v.strip_suffix('*') == Some(&name[..])) {
            for (row, leg, point) in terminals {
                eprintln!("DUMPALL {name} terminal row {row} leg [{}] {point:?} cell {}", leg_label(leg), table.row_plan_cell(function, column, *point).is_some());
            }
        }
        for (terminal, (row, leg, point)) in terminals.iter().enumerate() {
            // (A `break` or `continue` out of a scope the place outlives.)
            let outlives = routes.terminal_targets.get(terminal).copied().flatten()
                .is_some_and(|target| !locals.iter().any(|l| routes.decl_spans.get(l).is_some_and(|d| target.contains(*d))));
            let unbound = point_locations(*point).first().is_some_and(|&at| pending(at));
            if let Some(cell) = table.row_plan_cell(function, column, *point) {
                let at = point_locations(*point).first().copied();
                // A panic ends its execution path, not the lexical
                // scope of an already-moved binding or the storage of a
                // temporary that ended earlier. Their remaining state cells
                // carry borrowck history, not a value for this call to drop.
                // Pending bindings still need their diverging-initializer
                // path, and non-panic exits keep their own teaching notes.
                if !unbound && !Drawn::of(cell.cell).has_value()
                    && at.is_some_and(|at| routes.diverging.iter().any(|d| d.2 == at && d.3))
                {
                    continue;
                }
                let mut leg: Vec<SourceArm> = leg.iter().copied().filter(|arm| !continuations.contains(arm)
                    && !resumes.iter().any(|(r, to)| r == arm && at.is_some_and(|l| after_join(l, *to)))).collect();
                // (The samples' canonical order.)
                {
                    leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
                        arm.branch.local_id.as_usize(), arm.index));
                }
                // (The place goes on past the exit: no end of its line here,
                // but its arm's path still leaves there, `PlaceArm::leaves`.)
                if outlives {
                    if let Some(route) = routes.terminal_route(terminal, *row) { passing.push((leg_label(&leg), *row, route)); }
                    continue;
                }
                // (In row order: a path that leaves early, a `break 'outer`,
                // reaches its exit on an earlier row than the leg's last.)
                let route = arena.route(leg.iter().map(arm_id).collect(), &leg_label(&leg));
                let site = arena.site(place_ix, SiteOrigin::Terminal { terminal, point: *point }, route, *row,
                    Some(CellRef::Point(*point)), Some(CellRef::Point(*point)), Vec::new());
                let points = per_leg.entry(leg_label(&leg)).or_default();
                let at = points.iter().position(|o| o.row > *row).unwrap_or(points.len());
                let exit_state = Some(Drawn::of(cell.cell).permission());
                // (The neighbour rule at the exit: the line arrives on the
                // exit row in the state it last had, then ends there; an
                // unused reference parameter's line reaches its scope end.)
                let arrival = at.checked_sub(1).and_then(|i| points.get(i)).filter(|o| o.row < *row && o.state.is_some() && o.state != exit_state)
                    .map(|o| (o.state.clone(), o.site));
                let exit_at = point_locations(*point).first().copied();
                if let Some((state, previous)) = arrival {
                    // (The previous observation carried to the exit row.)
                    let carried_site = arena.derived(place_ix, "exit_arrival", Some(previous), route, *row);
                    points.insert(at, Observation { row: *row, state, at: exit_at, site: carried_site });
                    carried.entry(leg_label(&leg)).or_default().push(Carried { row: *row, from: points[at.saturating_sub(1)].row, at: None, to: "exit" });
                    points.insert(at + 1, Observation { row: *row, state: exit_state, at: exit_at, site });
                } else {
                    points.insert(at, Observation { row: *row, state: exit_state, at: exit_at, site });
                }
                cell_before.entry((leg_label(&leg), *row)).or_insert(*point);
                cell_after.entry((leg_label(&leg), *row)).or_insert(CellRef::Point(*point));
                let route = routes.terminal_route(terminal, *row);
                // (A call of a local closure that never returns ends the
                // path as any call that never returns does, but MIR goes on
                // past it: the place's scope doesn't end here; its mark says
                // why its line does, `never_returns`.)
                // (rgap2, D29: so does a `-> !` call's path the place departs
                // by, `Routes::never_departures`: its mark says what happens
                // to the place there, not that its scope ends.)
                let (call, never_returns) = exit_at.and_then(|at| routes.diverging.iter().find(|d| d.2 == at && (routes.never_returning_calls.contains(&at)
                        || !leg.is_empty() && Drawn::of(cell.cell).has_value() && locals.iter().any(|&l| routes.never_departures.contains(&(at, l))))))
                    .map_or((None, None), |(_, call, at, panics)| (Some(call.clone()), Some((*at, *panics))));
                boundaries.push(ModelBoundary { unbound, row: *row, leg: leg_label(&leg), structure: "fn_exit", point: Some(*point), route, call, never_returns,
                    sites: vec![site], ..Default::default() });
            }
        }
        let mut joins = Vec::new();
        let mut arm_joins = Vec::new();
        // (lfN: the branches the model forks this place at, by key.)
        let mut forked_keys: BTreeSet<BranchId> = BTreeSet::new();
        // (The arms a panic leaves with this place dropped, by branch key
        // and arm: `plan_branches` divides the place there.)
        let mut departures: BTreeSet<(BranchId, usize)> = BTreeSet::new();
        // (A compiler temporary whose creation the model states is a place
        // like a variable's from there on: TEMP.)
        let tracked = column.synthetic.is_none() || boundaries.iter().any(|b| b.effects.contains(&EffectKind::Init));
        // The place's own cell at each branch's join (`PlaceBranch::join_cell`).
        let mut own_join_cells: BTreeMap<BranchId, Permission> = BTreeMap::new();
        for (branch, arms) in &branches {
            if let Some(cell) = table.row_plan_join(function, column, *branch) {
                own_join_cells.insert(branch_key(*branch), Drawn::of(cell.cell).permission());
            }
            let exits: Vec<Option<Permission>> = arms.iter()
                .map(|arm| table.row_plan_arm(function, column, *arm, true).map(|cell| Drawn::of(cell.cell).permission())).collect();
            // After the branch, the leg it left continues from the joined
            // cell: its state before the branch doesn't carry across it.
            // (A branch the table has no join row for, such as a match whose
            // value is stored, joins where MIR's join location is.)
            let mir_join_row = joins_at(*branch).and_then(|at| samples.iter()
                .find(|s| point_locations(s.input).contains(&at) || point_locations(s.output).contains(&at)).map(|s| s.row));
            let _ = mir_join_row; // (tried as a fallback join row: more regressions than fixes; see the report)
            // (The join is drawn where the branch expression ends, when that
            // comes before the table's join row.)
            let end_row = end_rows.iter().find(|(b, _)| b == branch).map(|(_, end)| *end).filter(|_| joins_at(*branch).is_some());
            let join_row = match (table.join_row(function.body, *branch), end_row) {
                (Some(row), Some(end)) => Some(row.min(end)),
                (row, end) => row.or(end),
            }.filter(|_| !routes.cut_joins.contains(&branch_key(*branch))).map(|join| join_below_arms(*branch, join, arm_ends, end_rows));
            // A resumed/undivided arm can suppress the geometric join
            // seam, but not the compiler join's explanation on its stroke.
            if let Some(join) = join_row {
                for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                    join_cells.entry((parent.clone(), join)).or_default().push(*branch);
                }
            }
            // (A loop's test whose arm goes on as the leg it left has no join
            // on that leg: the arm's own path is the leg past the loop.)
            let continued = continuations.iter().any(|a| a.branch == *branch);
            if let Some(join) = join_row.filter(|_| !continued && !resumes.iter().any(|(r, _)| r.branch == *branch)) {
                let join_ref = table.row_plan_join(function, column, *branch).map(|_| CellRef::Join(*branch))
                    .or_else(|| joins_at(*branch).and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)).map(|_| CellRef::Point(SegmentPoint::Before(at)))));
                let joined = table.row_plan_join(function, column, *branch).map(|cell| Drawn::of(cell.cell).permission())
                    .or_else(|| joins_at(*branch).and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)))
                        .map(|cell| Drawn::of(cell.cell).permission()))
                    .or_else(|| exits.iter().flatten().next().filter(|first| exits.iter().flatten().all(|e| e == *first)).cloned());
                let join_at = joins_at(*branch);
                for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                    let route = arena.route(leg_arm_list(parent).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), parent);
                    let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(branch_key(*branch)), role: "join", point: join_at.map(SegmentPoint::Before) },
                        route, join, join_ref, join_ref, Vec::new());
                    let points = per_leg.entry(parent.clone()).or_default();
                    // Before the first point after the join (in MIR order on
                    // the join's own row), after every earlier one.
                    let at = (0..points.len()).find(|&i| points[i].row > join
                        || points[i].row == join && points[i].at.zip(join_at).is_some_and(|(l, j)| after_join(l, j)))
                        .unwrap_or(points.len());
                    points.insert(at, Observation { row: join, state: joined.clone(), at: join_at, site });
                    join_sites.entry(branch_key(*branch)).or_default().insert(site);
                    if let Some(cref) = join_ref {
                        cell_after.entry((parent.clone(), join)).or_insert(cref);
                    }
                    join_marks.push((join, parent.clone()));
                    seam_tags.push((parent.clone(), join, "join"));
                }
                // (Where the joined cell's value differs from an arm's edge
                // into the join, whether it holds one or all of it, the join
                // changes the place: a dot of its own, drawn on the lane it
                // is on when the branch doesn't divide it.)
                let changed = tracked && joined.as_ref().is_some_and(|j| exits.iter().flatten().any(|e| (e.init, e.partial) != (j.init, j.partial)));
                if changed {
                    for (_, parent) in parents.iter().filter(|(b, _)| b == branch) {
                        let route = arena.route(leg_arm_list(parent).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), parent);
                        let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(branch_key(*branch)), role: "join", point: join_at.map(SegmentPoint::Before) },
                            route, join, join_ref, join_ref, Vec::new());
                        boundaries.push(ModelBoundary { row: join, leg: parent.clone(), structure: "join", changed: true,
                            branch: Some(branch_key(*branch)), point: join_at.map(SegmentPoint::Before), sites: vec![site], ..Default::default() });
                    }
                }
            }
            // A liveness-only difference between the arms doesn't fork (m167).
            let exits: Vec<Option<Permission>> = exits.into_iter()
                .map(|e| e.map(|p| Permission { reference_live: None, ..p })).collect();
            // (A place no arm's cells mention isn't in this branch at all.)
            if exits.iter().all(Option::is_none) && !boundary_legs.iter().any(|leg| leg.contains(branch)) { continue; }
            // (A variable declared before the branch and assigned in some
            // of its arms, `let s; if c { s = … }`, exists at the fork too: its
            // arms leave it with and without a value, and the join says so.)
            // (Likewise one moved before the branch, `drop(z); match y { _ if
            // { z = …; … } => …, _ => … }`.)
            let declared = tracked && arms.iter().any(|arm| table.row_plan_fork(function, column, *arm)
                .is_some_and(|cell| matches!(Drawn::of(cell.cell).init, "unassigned" | "moved")))
                && exits.iter().flatten().any(Permission::has_value) && exits.iter().flatten().any(|e| !e.has_value());
            // D16: two or more arms that each change the place on their way
            // to the join (each reaches it in a state other than the one it
            // was entered with) are drawn on lanes of their own, so each
            // arm's value has its own stroke to the join, whatever the place
            // held at the fork (`a` moved, then given a value in each arm).
            // (A place first given its value in the arms, `let x = if …`,
            // is divided by the plan's `deferred` rule, with no fork mark.)
            let changing = column.synthetic.is_none() && arms.iter().filter(|arm| {
                let cell = |joining| table.row_plan_arm(function, column, **arm, joining).map(|c| Drawn::of(c.cell).permission());
                matches!((cell(false), cell(true)), (Some(entry), Some(exit)) if entry.init != "unassigned"
                    && (entry.init, entry.partial) != (exit.init, exit.partial))
            }).count() >= 2;
            let on_entry = declared || changing || arms.iter().any(|arm| table.row_plan_fork(function, column, *arm)
                .is_some_and(|cell| Drawn::of(cell.cell).has_value()));
            // (Arms that leave a reference with different loans of parts of
            // its referent, which its style doesn't show, divide it too:
            // each arm's stroke then states its own, #1073.)
            let fork_exits: Vec<Option<(Permission, Vec<usize>)>> = arms.iter().zip(&exits).map(|(arm, exit)| exit.clone().map(|p| {
                let parts = table.row_plan_arm(function, column, *arm, true).map(|cell| Drawn::of(cell.cell).lent.iter()
                    .filter(|(_, kind)| kind.starts_with("part")).map(|(loan, _)| *loan).collect()).unwrap_or_default();
                (p, parts)
            })).collect();
            // D59 (lanerev §3.4, D47/D48 for panics only): an arm that no
            // path leaves by its join but a panic the program writes there,
            // whose unwind drops this place (`Routes::panic_departures`),
            // departs with the place dropped: it ends in another state than
            // the arm that goes on, and the place forks (the drop then ends
            // the arm's lane, and the other arm's goes on to the join).
            // rgap2 (D29): likewise an arm a `-> !` call ends while the place
            // holds a value (`Routes::never_departures`): its lane ends at
            // the call, whose mark says what happens to the place; the
            // exit state only tells that arm from the one that goes on.
            let fork_exits: Vec<Option<(Permission, Vec<usize>)>> = arms.iter().zip(fork_exits).map(|(arm, exit)| exit.or_else(|| {
                let departs = terminals.iter().any(|(_, leg, point)| leg.contains(arm)
                    && point_locations(*point).first().is_some_and(|&at| locals.iter().any(|&l| routes.panic_departures.contains(&(at, l))
                        || routes.never_departures.contains(&(at, l)) && !routes.never_on_shared_row.contains(&at)
                            && table.row_plan_cell(function, column, *point).is_some_and(|c| Drawn::of(c.cell).has_value()))));
                if departs { departures.insert((branch_key(arm.branch), arm.index)); }
                departs.then(|| (Permission { init: "dropped", partial: false, shared: false, mutable: false, reference_live: None, reserved: false }, Vec::new()))
            })).collect();
            if forks(branch, on_entry, &boundary_legs, &fork_exits) {
                forked_keys.insert(branch_key(*branch));
                let join = table.join_row(function.body, *branch).map(|join| join_below_arms(*branch, join, arm_ends, end_rows));
                joins.push(join);
                arm_joins.push(join.or_else(|| branch_rows.get(&crate::facts::draw_model::branch_key(*branch)).and_then(|(_, j)| *j)));
                // The fork and join are dots of this place's own.
                // (lfN, R9/D29: a branch with no switch fact of its own, a
                // `?`'s match, forks on the row the branch's rows give it, as
                // its join falls back to them: a fork is a mark.)
                let fork = fork_rows.iter().find(|(b, _)| b == branch).map(|(_, row)| *row)
                    .or_else(|| branch_rows.get(&crate::facts::draw_model::branch_key(*branch)).and_then(|(f, _)| *f));
                let join = arm_joins.last().copied().flatten();
                for (row, structure) in [(fork, "fork"), (join, "join")] {
                    let Some(row) = row else { continue };
                    // (The branch's own fork or join: a control site of the
                    // place, on no leg of its own until the plan gives it one.)
                    let route = arena.route(Vec::new(), &Leg::default());
                    let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(branch_key(*branch)), role: structure, point: None },
                        route, row, None, None, Vec::new());
                    boundaries.push(ModelBoundary { row, structure, branch: Some(branch_key(*branch)), sites: vec![site], ..Default::default() });
                }
            }
        }
        // Break targets: the merged cell on the leg that goes on.
        // (The place's completed binding occurrence, `BindingCompletion`:
        // every local of the place's binds there.)
        let completion = locals.first().and_then(|first| let_bindings.completions.get(first))
            .filter(|done| locals.iter().all(|l| let_bindings.completions.get(l).is_some_and(|d| d.reads == done.reads)));
        for (to, row, leg, incoming) in targets {
            let at = Some(*to);
            // (A break target that is the binding's completed read, `let s =
            // 'b: { … };`, is where the initializer ends.)
            let row = &completion.filter(|done| done.reads.contains(to)).map_or(*row, |done| done.row.max(*row));
            // (The leg that goes on arrives last, by its own edge, on a row
            // above the target's: its line keeps that edge's loans down to
            // the row where the loop or block ends and the routes meet. The
            // other routes' loans don't hold on its own rows, F014.)
            let arriving = samples.iter().find(|s| s.row == *row && s.leg == *leg && incoming.contains(&s.output)
                && matches!(s.output, SegmentPoint::Edge { to: t, .. } if t == *to));
            let target_row = arriving.and(routes.target_rows.get(to).copied()).filter(|target| target > row);
            let own = target_row.and(arriving).and_then(|s| table.row_plan_cell(function, column, s.output)).map(|c| Drawn::of(c.cell).permission());
            // (At the target the resumed arm is over: the leg is its parent's.)
            let mut leg: Vec<SourceArm> = leg.iter().copied().filter(|arm| !continuations.contains(arm)
                && !resumes.iter().any(|(r, _)| r == arm)).collect();
            // (The samples' canonical order.)
            {
                leg.sort_by_key(|arm| (nesting.iter().find(|(b, _)| *b == arm.branch).map_or(usize::MAX, |(_, d)| *d),
                    arm.branch.local_id.as_usize(), arm.index));
            }
            let merged = table.row_plan_cell(function, column, SegmentPoint::Before(*to)).map(|c| Drawn::of(c.cell).permission())
                .or_else(|| merge_permissions(&incoming.iter()
                    .filter_map(|&p| table.row_plan_cell(function, column, p).map(|c| Drawn::of(c.cell).permission())).collect::<Vec<_>>()));
            if merged.is_none() { continue; }
            // (Only its loans: a move on another route still makes the place
            // maybe moved from the arrival on, and is drawn so.)
            let own = own.filter(|own| merged.as_ref().is_some_and(|m| m.init == own.init && m.partial == own.partial && m != own));
            // geoM (M1): where the incoming edges leave the place in different
            // states (a `break` that skips a move, a value given on one route
            // only), the routes meet where the block or loop ends: the merge
            // is a join of its own there, which the `break`'s path reaches
            // beside the code it skips (`lane_plan`'s break jump).
            let incoming_cells: Vec<Permission> = incoming.iter()
                .filter_map(|&p| table.row_plan_cell(function, column, p).map(|c| Drawn::of(c.cell).permission())).collect();
            let differs = incoming_cells.iter().any(|c| (c.init, c.partial) != (incoming_cells[0].init, incoming_cells[0].partial));
            // (Where the block or loop the `break`s leave ends: the last row
            // written for it, `Routes::break_ends`.)
            let break_end = incoming.iter().filter_map(|&p| samples.iter().find(|s| s.output == p)).flat_map(|s| s.leg.iter())
                .filter_map(|a| routes.break_ends.get(&leg_label(&[*a])).copied()).max();
            let merge_row = break_end.filter(|t| differs && *t >= *row && own.is_none());
            let row = &merge_row.or(own.as_ref().and(target_row)).unwrap_or(*row);
            let target_cell = table.row_plan_cell(function, column, SegmentPoint::Before(*to)).is_some().then_some(CellRef::Point(SegmentPoint::Before(*to)));
            if let Some(cref) = target_cell {
                cell_after.entry((leg_label(&leg), *row)).or_insert(cref);
            }
            let route = arena.route(leg.iter().map(arm_id).collect(), &leg_label(&leg));
            let site = arena.site(place_ix, SiteOrigin::Point { point: SegmentPoint::Before(*to), why: "break_target" }, route, *row, target_cell, target_cell, Vec::new());
            loop_exits.push((leg_label(&leg), *row, merged, at, site));
            if merge_row.is_some() {
                merge_sites.insert(site);
                let moved = incoming_cells.iter().any(|c| c.init == "moved");
                let unassigned = incoming_cells.iter().any(|c| c.init == "unassigned");
                if moved != unassigned { merge_causes.insert(site, if moved { "moved" } else { "unassigned" }); }
            }
            // (Inserted after the merged state, so before it: an exit lands
            // ahead of the target row's points after the join.)
            if own.is_some() {
                let carried = arena.derived(place_ix, "arrival", Some(site), route, *row);
                loop_exits.push((leg_label(&leg), *row, own, at, carried));
            }
            seam_tags.push((leg_label(&leg), *row, "break_target"));
        }
        for (parent, row, state, exit_at, site) in loop_exits {
            let points = per_leg.entry(parent.clone()).or_default();
            let at = (0..points.len()).find(|&i| points[i].row > row
                || points[i].row == row && points[i].at.zip(exit_at).is_some_and(|(l, j)| after_join(l, j)))
                .unwrap_or(points.len());
            points.insert(at, Observation { row, state, at: exit_at, site });
            join_marks.push((row, parent.clone()));
        }
        // S2: where a staged binding comes into existence, its `let`'s end:
        // on the leg of its first point there with a value (the join, the
        // break target, the code after the initializer). The boundary there
        // (a join's) states it, else a dot of its own.
        if let Some(done) = completion.filter(|_| boundaries.iter().any(|b| b.staged.is_some())) {
            let first = per_leg.iter().filter_map(|(label, points)| points.iter()
                .find(|o| o.row >= done.row && o.state.as_ref().is_some_and(Permission::has_value))
                .map(|o| (o.row, label.len(), label.clone()))).min();
            // (A store on the `let`'s last row already gives the binding its
            // value where it comes into existence.)
            let stored_there = boundaries.iter().any(|b| b.row == done.row && b.staged.is_none() && b.effects.contains(&EffectKind::Init));
            if let Some((first_row, _, leg)) = first.filter(|_| !stored_there) {
                let row = done.row;
                // (No MIR of the place's on the `let`'s last row, `};` after
                // a loop: the binding's line starts there, in the state its
                // completed read sees.)
                // (The completed read is the binding's site: the arena's
                // observation of the place where its `let` finishes.)
                let at = done.reads.first().copied();
                let read_cell = at.and_then(|at| table.row_plan_cell(function, column, SegmentPoint::Before(at)));
                let read_ref = at.filter(|_| read_cell.is_some()).map(|at| CellRef::Point(SegmentPoint::Before(at)));
                let route = arena.route(leg_arm_list(&leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &leg);
                let site = at.map(|at| arena.site(place_ix, SiteOrigin::Point { point: SegmentPoint::Before(at), why: "binding_completion" },
                    route, row, read_ref, read_ref, Vec::new()));
                if first_row > row {
                    let points = per_leg.entry(leg.clone()).or_default();
                    let state = read_cell.map(|c| Drawn::of(c.cell).permission())
                        .or_else(|| points.iter().find(|o| o.row == first_row).and_then(|o| o.state.clone()));
                    let index = points.iter().position(|o| o.row > row).unwrap_or(points.len());
                    let site = site.unwrap_or_else(|| arena.derived(place_ix, "binding_completion", None, route, row));
                    points.insert(index, Observation { row, state, at, site });
                    if let Some(cref) = read_ref {
                        cell_after.entry((leg.clone(), row)).or_insert(cref);
                    }
                }
                match boundaries.iter_mut().find(|b| b.row == row && b.leg == leg && (b.structure == "join" || b.selection.is_dot() && !b.effects.is_empty())) {
                    Some(b) => b.binds = Some(done.init),
                    None => {
                        boundaries.push(ModelBoundary { row, leg, structure: "bind", binds: Some(done.init), changed: true, at,
                            point: at.map(SegmentPoint::Before), sites: site.into_iter().collect(), ..Default::default() });
                    }
                }
            }
        }
        // A loop's head, where the state the loop is entered with and the
        // state its body goes round with meet: the merged cell from the
        // loop's first line on, on the leg that observes the head.
        for lp in routes.loops.iter().filter(|lp| lp.goes_round) {
            let Some(head) = lp.head_at else { continue };
            // (The leg of the head's own observation, else of the edge that
            // enters the loop.)
            let entry = samples.iter().find_map(|s| match s.output {
                SegmentPoint::Edge { from, to } if to == head && !dominates(head.block, from.block) => Some(from),
                _ => None,
            });
            let observes = |ats: &Vec<Observation>, at| ats.iter().any(|o| o.at == Some(at));
            let Some(label) = per_leg.iter().find(|(_, ats)| observes(ats, head))
                .or_else(|| entry.and_then(|from| per_leg.iter().find(|(_, ats)| observes(ats, from))))
                .map(|(l, _)| l.clone()) else { continue };
            // (Its incoming edges: the one that enters the loop, with a
            // value, and the back edges; where one of these goes round with
            // the value moved out, the place may have been moved at the head.)
            let cell_of = |s: &&Sample| table.row_plan_cell(function, column, s.output).map(|c| Drawn::of(c.cell).permission());
            let incoming: Vec<&Sample> = samples.iter().filter(|s| matches!(s.output, SegmentPoint::Edge { to, .. } if to == head)).collect();
            let back = |s: &&&Sample| matches!(s.output, SegmentPoint::Edge { from, .. } if dominates(head.block, from.block));
            let entered = incoming.iter().filter(|s| !back(s)).filter_map(cell_of).collect::<Vec<_>>();
            let round = incoming.iter().filter(back).filter_map(cell_of).collect::<Vec<_>>();
            // (A merge that may leave the place without its value: one
            // moved round, or given round to a place entered without one.
            // geo7d: or a part moved round to a place entered whole, `p.name`
            // moved at the end of the body: from the second pass on the part
            // may have been moved out, and the rest is still usable.)
            if entered.is_empty() || round.is_empty() { continue; }
            let Some(merged) = merge_permissions(&entered.iter().chain(&round).cloned().collect::<Vec<_>>()) else { continue };
            let part_round = merged.partial && merged.has_value() && entered.iter().all(|p| p.init == "own" && !p.partial)
                && round.iter().any(|p| p.partial);
            if !part_round && (merged.init != "maybe" || merged.partial) || entered.iter().any(|p| p.init == "maybe") { continue; }
            let route = arena.route(leg_arm_list(&label).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &label);
            let site = arena.site(place_ix, SiteOrigin::Point { point: SegmentPoint::Before(head), why: "loop_head" }, route, lp.head, None, None, Vec::new());
            let points = per_leg.entry(label.clone()).or_default();
            let at = (0..points.len()).find(|&i| points[i].row > lp.head).unwrap_or(points.len());
            // (geo7d: the part moved round is said with the cell the leg
            // reaches next, which names what may have been moved out: the
            // line from the head reads it, as the join's mark does.)
            if part_round {
                if let Some(cref) = points.get(at).and_then(|next| cell_after.get(&(label.clone(), next.row))).copied() {
                    cell_after.insert((label.clone(), lp.head), cref);
                }
            }
            points.insert(at, Observation { row: lp.head, state: Some(merged), at: Some(head), site });
            boundaries.push(ModelBoundary { row: lp.head, leg: label.clone(), structure: "join", changed: true, looped: Some(*lp), sites: vec![site], ..Default::default() });
            loop_heads_at.push((label, lp.head, *lp));
        }
        // A row that never runs, inside a leg's span: the checked path's
        // state there, on the deepest leg that spans it.
        for &(row, point) in dead_points {
            if per_leg.values().flatten().any(|o| o.row == row) { continue; }
            // (With no cell there and no code of the row naming the place,
            // nothing is claimed: no point, so the line takes its
            // neighbours' state across, as on a row with no MIR; stopping it
            // drew the place gone where it isn't. Code that names it can
            // assign or move it on the checked path: the line stops.)
            let cell = table.row_plan_cell(function, column, point).map(|cell| Drawn::of(cell.cell).permission());
            let names_it = routes.dead_row_locals.get(&row).is_some_and(|named| !named.is_disjoint(locals));
            if cell.is_none() && !names_it { continue; }
            // (S2: inside a staged initializer, where the binding's points
            // before its `let` finishes are no line: its staged stores.)
            let staged_before = boundaries.iter().any(|b| b.row < row && b.staged.is_some_and(|sb| row < sb.row));
            let spans = |points: &Vec<Observation>| points.iter().any(|o| o.row < row && o.state.is_some())
                && points.iter().any(|o| o.row > row);
            let Some(label) = per_leg.iter().filter(|(_, p)| spans(p) || staged_before && p.iter().any(|o| o.row > row)).map(|(l, _)| l.clone())
                .max_by_key(|l| l.len()) else { continue };
            let route = arena.route(leg_arm_list(&label).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &label);
            let cref = cell.is_some().then_some(CellRef::Point(point));
            let site = arena.site(place_ix, SiteOrigin::Point { point, why: "never_runs" }, route, row, cref, cref, Vec::new());
            dead_sites.insert(site);
            let points = per_leg.get_mut(&label).expect("leg");
            // (Inside a staged initializer the checked path's line leaves the
            // last staged store's dot, which it stages the value from.)
            if !spans(points) {
                let from = boundaries.iter().filter(|b| b.row < row && b.staged.is_some_and(|sb| row < sb.row)).map(|b| b.row).max();
                if let Some(i) = from.and_then(|from| points.iter().rposition(|o| o.row == from && o.state.is_none())) { points[i].state = cell.clone(); }
            }
            let at = (0..points.len()).find(|&i| points[i].row > row).unwrap_or(points.len());
            points.insert(at, Observation { row, state: cell, at: point_locations(point).first().copied(), site });
            cell_after.entry((label, row)).or_insert(CellRef::Point(point));
        }
        if debug().model_dump.as_deref().is_some_and(|v| v == &name[..]) {
            for (label, points) in &per_leg {
                eprintln!("DUMP {name} leg [{label}] points {:?}", points.iter().map(|o| (o.row, o.state.as_ref().map(|p| p.init))).collect::<Vec<_>>());
            }
            eprintln!("DUMP {name} dead {:?} cells {:?}", dead_points, dead_points.iter().map(|(_, p)| table.row_plan_cell(function, column, *p).map(|c| Drawn::of(c.cell).permission().init)).collect::<Vec<_>>());
            eprintln!("DUMP {name} rowcells {:?}", table.row_cells(function, column, &[]).map(|(line, i, o, _, b)| (line, i.map(|c| Drawn::of(c.cell).permission().init), o.map(|c| Drawn::of(c.cell).permission().init), b)).collect::<Vec<_>>());
            eprintln!("DUMP {name} resumes {:?} targets {:?}", resumes.iter().map(|(a, _)| leg_label(&[*a])).collect::<Vec<_>>(),
                targets.iter().map(|(t, r, l, _)| (*t, *r, leg_label(l))).collect::<Vec<_>>());
        }
        let mut holes = Vec::new();
        let mut legs = BTreeMap::new();
        let row_points = leg_row_states(&per_leg);
        // D9/D10 terminal: a leg whose last arm returns from the function
        // ends the place there; a scope-end boundary at its last row, unless
        // one is there already.
        for (label, points) in &per_leg {
            let Some(last_arm) = label.0.last().map(|&a| Leg(vec![a])) else { continue };
            // (Or one that breaks or continues past the end of the place's
            // storage.)
            let breaks_out = exit_storage_ends.iter().any(|(a, ended)| leg_label(&[*a]) == last_arm && ended.iter().any(|l| locals.contains(l)));
            let returning = returning_arms.iter().any(|a| leg_label(&[*a]) == last_arm);
            if !returning && !breaks_out { continue; }
            // (Its last row that runs where the place is still in scope
            // after it: a row that never runs, the `else` of an irrefutable
            // `if let` after the arm returned, is no point where the path
            // ends when another path observes the place below it.)
            let dead = |o: &Observation| dead_points.iter().any(|(r, _)| *r == o.row);
            let Some(tail) = points.last() else { continue };
            let outlives = dead(tail) && per_leg.values().flatten().any(|o| o.row > tail.row && !dead(o) && o.state.is_some());
            let Some(last) = (if outlives { points.iter().rev().find(|o| !dead(o)) } else { Some(tail) }) else { continue };
            let row = last.row;
            if last.state.is_none() { continue; }
            let unbound = last.at.is_some_and(&pending);
            // (Only where the path ends: a leg the place goes on from, on a
            // deeper arm such as a `?`'s continuing arm, isn't left here.)
            if !path_ends(&row_points, label, row) { continue; }
            // (Nor where the path ends at the join of a branch one of its
            // arms is in, a `?`'s continuing arm inside or before an `if`'s:
            // a leg label's last arm is not its innermost, and the path goes
            // on past that join.)
            if routes.joining.iter().any(|(arms, joined)| label.0.iter().any(|a| joined.0.as_slice() == std::slice::from_ref(a))
                && label.0.iter().all(|a| arms.contains(&Leg(vec![*a])))) { continue; }
            // (Nor where the path runs on into the place's own line: the
            // end of a `try` block, or the code after a branch near the
            // function's end, is the next thing a shorter leg observes. The
            // place's scope ends where that line's does.)
            let arms: BTreeSet<&(BranchId, usize)> = label.0.iter().collect();
            let shorter = per_leg.iter().filter(|(other, _)| {
                let theirs: BTreeSet<&(BranchId, usize)> = other.0.iter().collect();
                theirs.len() < arms.len() && theirs.is_subset(&arms)
            });
            let next = shorter.flat_map(|(_, points)| points.iter().filter(|o| o.row > row)).map(|o| o.row).min();
            let rejoins = next.is_some_and(|next| routes.return_chains.get(&last_arm).is_some_and(|chain|
                per_leg.iter().filter(|(other, _)| {
                    let theirs: BTreeSet<&(BranchId, usize)> = other.0.iter().collect();
                    theirs.len() < arms.len() && theirs.is_subset(&arms)
                }).flat_map(|(_, points)| points.iter().filter(|o| o.row == next))
                    .any(|o| o.at.is_some_and(|at| chain.contains(&at.block)))));
            if returning && !breaks_out && rejoins { continue; }
            let ends = |b: &ModelBoundary| b.row == row && b.leg == *label && (b.structure == "fn_exit"
                || b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop)));
            if !boundaries.iter().any(ends) {
                // (Its route: the exit written in the arm, a `return` for a
                // returning arm whose exit is no written one.)
                let mut route = routes.arm_route(&last_arm, row, returning);
                // (The place's scope ends on the path only where the exit
                // leaves it: a place declared outside the loop or block a
                // `break` leaves goes on past it, on that path too.)
                let outlives = routes.break_targets.get(&last_arm).is_some_and(|targets| !locals.iter()
                    .any(|l| routes.decl_spans.get(l).is_some_and(|d| targets.iter().any(|t| t.contains(*d)))));
                if let Some(route) = route.as_mut() { route.outlived = outlives; }
                let effects = if outlives { BTreeSet::new() } else { BTreeSet::from([EffectKind::ScopeEnd]) };
                // (The path's end after its last observation: a derived site
                // of it, at the leg's last row.)
                let site = arena.derived(place_ix, "path_end", Some(last.site), arena.get(last.site).route, row);
                boundaries.push(ModelBoundary { unbound, row, leg: label.clone(), effects, structure: "fn_exit", route, sites: vec![site], ..Default::default() });
            }
        }
        // A leg whose last arm ends with a `break` or `continue` of its own
        // leaves on that row, whatever it drops on the way out: the exit
        // (no effect of its own) marks where its path ends.
        for (label, points) in &per_leg {
            let Some(last_arm) = label.0.last().map(|&a| Leg(vec![a])) else { continue };
            let Some(row) = arm_jumps.iter().find(|(a, _)| leg_label(&[*a]) == last_arm).map(|(_, row)| *row) else { continue };
            let Some(last_obs) = points.last() else { continue };
            let last = last_obs.row;
            if last > row || !path_ends(&row_points, label, last)
                || boundaries.iter().any(|b: &ModelBoundary| b.row == row && b.leg == *label && b.structure == "fn_exit") { continue; }
            let site = arena.derived(place_ix, "arm_jump", Some(last_obs.site), arena.get(last_obs.site).route, row);
            boundaries.push(ModelBoundary { row, leg: label.clone(), structure: "fn_exit", route: routes.arm_route(&last_arm, row, false), sites: vec![site], ..Default::default() });
        }
        // Full sampling: a run of points with no cell between two equal
        // states with a value is the place unchanged where the table has no
        // cell of its own (an edge, a switch); nothing acts on it there.
        // (Not across a row that never runs.)
        let dead_rows: Vec<usize> = dead_points.iter().map(|(row, _)| *row).collect();
        for points in per_leg.values_mut() { fill_unobserved_observations(points, &dead_rows, arena, place_ix); }
        // D9 between samples: a reference whose liveness ends with no sample
        // of its own (no use after its last row, `&mut self` never used)
        // ends its line on its last live row, with that end as a dot. (And
        // one whose last use on a row, `println!("{}", c.x)`, changes no
        // drawn key: the use ends its liveness, with no other dot there.)
        let selected_forks: BTreeSet<BranchId> = boundaries.iter().filter(|b| b.structure == "fork")
            .filter_map(|b| b.branch.clone()).collect();
        for (label, points) in &per_leg {
            for pair in points.windows(2) {
                let ((r1, Some(a)), (r2, Some(b))) = ((&pair[0].row, &pair[0].state), (&pair[1].row, &pair[1].state)) else { continue };
                if r1 > r2 || a.reference_live != Some(true) || b.reference_live != Some(false) { continue; }
                if (Permission { reference_live: None, ..a.clone() }) != (Permission { reference_live: None, ..b.clone() }) { continue; }
                // Consecutive observations on a parent leg can straddle
                // a whole drawn branch. Ending that leg at its selected
                // fork isn't a last use when a successor still needs the
                // reference. Undivided paths retain their own endpoints.
                // Use the switch location and its borrowck edge cells;
                // the display rows alone cannot establish a liveness end.
                if pair[0].at.is_some_and(|at|
                    samples.iter().filter(|s| matches!(s.boundary, LegBoundary::ArmEntry(arm)
                        if selected_forks.contains(&branch_key(arm.branch)))
                        && matches!(s.output, SegmentPoint::Edge { from, .. } if from == at)).any(|s|
                        table.row_plan_cell(function, column, s.output)
                            .is_some_and(|c| c.reference_live() == Some(true)))) { continue; }
                if boundaries.iter().any(|x: &ModelBoundary| x.leg == *label && x.row == *r1 && x.selection.is_dot()) { continue; }
                boundaries.push(ModelBoundary { row: *r1, leg: label.clone(), changed: true, attachment: Some(Attachment::LivenessEnd), sites: vec![pair[0].site, pair[1].site], ..Default::default() });
            }
        }
        let row_points = leg_row_states(&per_leg);
        let live = live_rows(&row_points, &join_marks);
        // (The points as the lanes read them, `lane_plan`'s D11 per lane.)
        let mut lane_points = per_leg.clone();
        let live_within: BTreeSet<usize> = per_leg.values().flatten().filter(|o| o.state.as_ref().is_some_and(live_value)).map(|o| o.row).collect();
        let mut unobserved_rows = BTreeMap::new();
        for (label, points) in row_points {
            let gaps = unobserved(&points, Permission::has_value);
            if !gaps.is_empty() { unobserved_rows.insert(label.clone(), gaps); }
            holes.extend(self::holes(&points, Permission::has_value));
            legs.insert(label, intervals(&without_row_transients(&points)));
        }
        holes.sort_unstable();
        holes.dedup();
        // Typed identities: each boundary's arms (from its leg's components,
        // which are branch keys and arm indices) and its MIR order on its row.
        let mut ranks: BTreeMap<(usize, Leg), usize> = BTreeMap::new();
        for b in &mut boundaries {
            b.arms = leg_arm_list(&b.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect();
            let rank = ranks.entry((b.row, b.leg.clone())).or_insert(0);
            b.rank = *rank;
            *rank += 1;
        }
        // Each arm's entry and exit cells for the place, every arm of the
        // branches its legs pass (`PlaceArm::entry`, `exit`).
        let mut arm_cells: BTreeMap<(BranchId, usize), (Option<Permission>, Option<Permission>)> = BTreeMap::new();
        let mut fork_cells: BTreeMap<BranchId, Permission> = BTreeMap::new();
        for (branch, seen) in &branches {
            if let Some(cell) = seen.first().and_then(|arm| table.row_plan_fork(function, column, *arm)) {
                fork_cells.insert(branch_key(*branch), Drawn::of(cell.cell).permission());
            }
            let count = routes.arm_counts.get(&branch_key(*branch)).copied().unwrap_or(0).max(seen.iter().map(|a| a.index + 1).max().unwrap_or(0));
            for index in 0..count {
                let arm = SourceArm { branch: *branch, index };
                // (No edge into the join from an arm that ends in a call
                // that never returns, `Routes::cut_arms`.)
                let cut = routes.cut_arms.contains(&(branch_key(*branch), index));
                let cell = |joining| table.row_plan_arm(function, column, arm, joining).filter(|_| !joining || !cut).map(|c| Drawn::of(c.cell).permission());
                arm_cells.insert((branch_key(*branch), index), (cell(false), cell(true)));
            }
        }
        // geo7core: the place's cell table, from every routed sample (an
        // exit's tail on that exit's own path), on the rows `drawn_row`
        // gives, with the state table's cells at each sample's input and
        // output.
        let cell_inputs: Vec<cells::CellInput> = routes.routed.iter().filter_map(|r| {
            let sample = &samples[r.sample];
            let input = table.row_plan_cell(function, column, sample.input);
            let output = table.row_plan_cell(function, column, sample.output);
            // (Code only borrowck's imaginary edges reach, with no cell for
            // the place on either side, observes nothing; with one, it is a
            // checked-only cell, `Cell::runs` false.)
            let runs = point_locations(sample.output).iter().all(|l| routes.runs.contains(&l.block));
            if input.is_none() && output.is_none() && !runs { return None; }
            // (geo7c: no cell on a row above the function's: a location whose
            // span lies outside the body, row 1 of the file, is on no row
            // the body draws.)
            if drawn_row(r.sample) < function.line { return None; }
            let at = point_locations(sample.output).first().copied();
            // (The path has left an arm the model's leg rules say it has
            // (`canonical_sample_leg`): a loop arm that goes on after its
            // loop, except on its own code (`Routes::in_arm`), and an arm
            // past its exit edge into the code after it where its branch has
            // no join because the other arms leave (`resumes`).)
            let kept = routes.in_arm.get(&r.sample);
            let mut route: Vec<SourceArm> = r.route.iter().copied()
                .filter(|arm| (!continuations.contains(arm) || kept.is_some_and(|k| k.contains(arm)))
                    && !resumes.iter().any(|(a, to)| a == arm && at.is_some_and(|l| after_join(l, *to)))).collect();
            for arm in kept.into_iter().flatten() { if !route.contains(arm) { route.push(*arm); } }
            if std::env::var("RV3_CELLS_DUMP").is_ok_and(|n| n == name) {
                eprintln!("RV3_CELL_ROUTE {} row {} at {:?} raw [{}] routed [{}] cell [{}] exit {:?} cont [{}] resumes [{}]", r.sample, sample.row, sample.output, leg_label(&sample.leg), leg_label(&r.route), leg_label(&route), r.exit,
                    leg_label(continuations), resumes.iter().map(|(a, to)| format!("{}@{to:?}", leg_label(&[*a]))).collect::<Vec<_>>().join(" "));
            }
            Some(cells::CellInput { sample: r.sample, path: cells::PathKey { route: leg_label(&route), exit: r.exit }, row: drawn_row(r.sample),
                order: (at.map_or(usize::MAX, |l| rpo.get(l.block.index()).copied().unwrap_or(usize::MAX)), at.map_or(0, |l| l.statement_index), 0),
                before: input.map(|i| Drawn::of(i.cell).permission()), after: output.map(|o| Drawn::of(o.cell).permission()), runs })
        }).collect();
        let cells = cells::PlaceCells::build(cell_inputs, &routes.exit_points, routes.loops.iter().map(|lp| (lp.head, lp.end)).collect());
        cells::dump(name, &cells);
        let mut plan_branches = plan_branches(&legs, &boundaries, &passing, &arm_joins, &forked_keys, branch_rows, &routes.loop_heads, &own_join_cells, routes, &arm_cells, &fork_cells, &departures, &cells,
            table.place_value_type(function, column.places).is_some_and(|t| t.copy || t.reference.is_some()));
        // intG2 (D37.2): a loop test's own join on the loop's closing row
        // (a `while` whose test divides the place, joined at the compiler's
        // join row) is where the loop's exits meet: the test's false edge
        // and every `break`. Its mark states the state they merge into
        // (text only: `looped_exit` is read by the dot's sentence).
        for b in boundaries.iter_mut().filter(|b| b.structure == "join" && !b.merge && b.looped_exit.is_none()) {
            let Some(pb) = b.branch.as_ref().and_then(|key| plan_branches.get(key)) else { continue };
            b.looped_exit = routes.loops.iter().find(|lp| lp.ends && !lp.bare && Some(lp.head) == pb.fork && lp.end == b.row).copied();
        }
        let cover = cover_spans(&legs, &plan_branches, &unobserved_rows, &cell_after, &carried);
        // geoM (M1): a loop's test that divides the place (`while`, `while
        // let`) has no join in the source: its arms meet where the loop's
        // exits meet, its closing brace (D30.3). The exit arm joins there,
        // and so does an arm whose way out is a `break` out of the loop; the
        // pass arm goes round there instead (D13). The join's cell merges
        // what arrives: the exit's and the `break`s'.
        if tracked {
            let keys: Vec<BranchId> = plan_branches.iter().filter(|(_, b)| b.divides() && b.join.is_none()).map(|(k, _)| k.clone()).collect();
            for key in keys {
                let pb = &plan_branches[&key];
                // (geo7d, tag M: also a branch in a loop's body every arm of
                // which breaks out of that loop, `if c { drop(t); break; }
                // else { …; break; }`: its arms meet where the loop's exits
                // do, the loop's closing brace, in the state they bring.)
                let target = pb.arms.first().and_then(|a| a.breaks_to).filter(|t| pb.arms.len() > 1 && pb.arms.iter().all(|a| a.breaks_to == Some(*t)));
                let at_head = routes.loops.iter().any(|lp| lp.ends && Some(lp.head) == pb.fork);
                let Some(lp) = routes.loops.iter().find(|lp| lp.ends && Some(lp.head) == pb.fork)
                    .or_else(|| target.and_then(|t| routes.loops.iter().filter(|lp| lp.ends && lp.end == t && pb.fork.is_some_and(|f| lp.head <= f && f < lp.end))
                        .min_by_key(|lp| lp.end - lp.head))).copied() else { continue };
                let parent = pb.parent.clone();
                // (The state the parent leg goes on with past the loop, and
                // each rejoining arm's last state in the loop.)
                let Some(after) = lane_points.get(&parent).and_then(|ps| ps.iter().find(|o| o.row >= lp.end)).cloned() else { continue };
                // (For a branch in the body, only where what the place meets
                // next past the loop is its own scope-end cleanup, on the
                // closing row: a line that would otherwise start at its drop.
                // Code past the loop that observes the place is drawn as it is.)
                if !at_head && !boundaries.iter().filter(|b| b.leg == parent && b.row == after.row).all(|b| matches!(b.structure, "cleanup" | "fn_exit")
                    && b.effects.iter().all(|e| matches!(e, EffectKind::Drop | EffectKind::ScopeEnd | EffectKind::StorageDead))) { continue; }
                let mut incoming: Vec<Permission> = after.state.iter().cloned().collect();
                let mut arms_upd: Vec<(usize, bool, Option<usize>)> = Vec::new();
                for arm in &pb.arms {
                    let in_body = arm.legs.iter().any(|l| lane_points.get(l).is_some_and(|ps| ps.iter().any(|o| o.row > lp.head && o.row <= lp.end)));
                    if arm.breaks_to == Some(lp.end) {
                        let last = arm.legs.iter().filter_map(|l| lane_points.get(l)?.iter().rfind(|o| o.row <= lp.end)).max_by_key(|o| o.row);
                        incoming.extend(last.and_then(|o| o.state.clone()));
                        arms_upd.push((arm.index, true, None));
                    } else if in_body && arm.breaks_to.is_none() && lp.goes_round {
                        arms_upd.push((arm.index, false, Some(lp.end)));
                    }
                }
                let Some(merged) = merge_permissions(&incoming.iter().map(|p| Permission { reference_live: None, ..p.clone() }).collect::<Vec<_>>()) else { continue };
                // (geo7d, tag M: for a branch in the body, only a merge that
                // may leave the place without its value; where every `break`
                // brings it, the after-loop line already says so.)
                if !at_head && merged.init != "maybe" { continue; }
                // (Why it may have none, where the paths without it agree: a
                // `break` past a move, `state_maybe`'s cause.)
                let causes: BTreeSet<&'static str> = incoming.iter().filter(|p| !p.has_value()).map(|p| p.init).collect();
                let cause = (!at_head).then(|| causes.iter().copied().next().filter(|c| causes.len() == 1 && matches!(*c, "moved" | "unassigned"))).flatten();
                if let Some(pb) = plan_branches.get_mut(&key) {
                    pb.join = Some(lp.end);
                    for (index, rejoins, latch) in arms_upd {
                        if let Some(a) = pb.arms.iter_mut().find(|a| a.index == index) { a.rejoins = rejoins; a.latch_row = latch; }
                    }
                }
                let route = arena.route(leg_arm_list(&parent).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &parent);
                let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(key.clone()), role: "join", point: None }, route, lp.end, None, None, Vec::new());
                let points = lane_points.get_mut(&parent).expect("leg");
                let at = points.iter().position(|o| o.row >= lp.end).unwrap_or(points.len());
                points.insert(at, Observation { row: lp.end, state: Some(Permission { reference_live: after.state.as_ref().and_then(|s| s.reference_live), ..merged }), at: None, site });
                join_sites.entry(key.clone()).or_default().insert(site);
                boundaries.push(ModelBoundary { row: lp.end, leg: parent.clone(), structure: "join", branch: Some(key.clone()), changed: true, merge: true,
                    looped_exit: Some(lp), merge_cause: cause, sites: vec![site], ..Default::default() });
            }
        }
        // geo7b (item 1): a branch in a loop's body that divides the place,
        // one of whose arms leaves the loop (a `break` past it, a `return`),
        // and after whose arms nothing of the body runs (the cell table has
        // no cell of the place that runs on a row between the arms' last row
        // and the loop's closing brace): its arms meet nowhere in the body.
        // An arm with no written exit goes round at the loop's closing brace,
        // its latch (D13), as a `while` test's pass arm does (geoM): its lane
        // runs there and ends with the goes-round mark (`loop_end`). (geoM's
        // rule covers only a test that is the loop's head; this one reads
        // the cells, which know the rows each path runs.)
        if tracked {
            let keys: Vec<BranchId> = plan_branches.iter().filter(|(_, b)| b.divides()).map(|(k, _)| k.clone()).collect();
            for key in keys {
                let pb = &plan_branches[&key];
                let Some(fork) = pb.fork else { continue };
                let Some(lp) = routes.loops.iter().filter(|lp| lp.goes_round && lp.head <= fork && fork < lp.end).min_by_key(|lp| lp.end - lp.head).copied() else { continue };
                let Some(last) = pb.arms.iter().filter_map(|a| a.rows.map(|r| r.1)).max() else { continue };
                // (A join on the closing brace is where the arms meet and the
                // pass goes round: drawn as it is.)
                if !pb.join.is_some_and(|j| j < lp.end) || last >= lp.end { continue; }
                if cells.cells.iter().any(|((_, r), c)| c.runs && *r > last && *r < lp.end) { continue; }
                // (The arms that leave the loop, by their rows: an arm whose
                // code is above one of theirs can't reach the join but past
                // that arm's code, which its path skips.)
                let leaving: Vec<(usize, usize)> = pb.arms.iter().filter(|a| a.returns || a.breaks_to.is_some_and(|t| t >= lp.end)).filter_map(|a| a.rows).collect();
                if let Some(pb) = plan_branches.get_mut(&key) {
                    for a in pb.arms.iter_mut().filter(|a| a.observed && a.exits.is_empty() && a.leaves.is_empty() && !a.rejoins && a.latch_row.is_none()
                        && a.rows.is_some_and(|(_, hi)| leaving.iter().any(|(lo, _)| *lo > hi))) {
                        if debug().lane { eprintln!("RV3_LATCH {name} branch {key} arm {} latch {}", a.index, lp.end); }
                        a.latch_row = Some(lp.end);
                    }
                }
            }
        }
        // lfQ: an empty `loop {}` nothing leaves has no code, so no row of
        // it is observed. A place whose last observation is on the code row
        // just before it, still holding its value (no end, move or drop of
        // its own there), stays in scope while the loop keeps running: its
        // line runs on to the loop's closing brace, where the loop_end
        // boundary below says so.
        if tracked {
            for lp in routes.loops.iter().filter(|lp| lp.empty && !lp.ends && !lp.returns && lp.goes_round) {
                let Some((leg, last)) = lane_points.iter().filter_map(|(leg, ps)| Some((leg.clone(), ps.last()?.clone()))).max_by_key(|(_, o)| o.row) else { continue };
                if last.row >= lp.head || (last.row + 1..lp.head).any(|r| table.run_line(function, r)) { continue; }
                if !last.state.as_ref().is_some_and(|st| st.init == "own") { continue; }
                let ends_here = boundaries.iter().any(|b| b.row == last.row && b.effects.iter()
                    .any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop | EffectKind::Move | EffectKind::TempDrop)));
                if ends_here { continue; }
                let route = arena.route(leg_arm_list(&leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &leg);
                let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "loop_end", point: None }, route, lp.end, None, None, Vec::new());
                arena.edge(last.site, site, FlowRole::Derived, false);
                if let Some(points) = lane_points.get_mut(&leg) {
                    points.push(Observation { row: lp.end, state: last.state.clone(), at: None, site });
                }
            }
        }
        // geoM (M1): an arm of a branch that divides the place, entered by
        // several edges that leave the place in different states (a
        // let-chain's `else`, entered from each test that fails): an entry
        // join on its first row, in the state merged from all of them; its
        // lane starts there, from that join's mark.
        if tracked {
            for (key, pb) in plan_branches.iter().filter(|(_, b)| b.divides()) {
                for arm in &pb.arms {
                    let Some((first, _)) = arm.rows else { continue };
                    // (The arm's entry edges, `ArmEntry` samples, on every
                    // path into it: from each test that fails, a guard's
                    // failure included; the join is on the arm's own leg.)
                    let entry_samples: Vec<_> = samples.iter().filter(|s| matches!(s.boundary, LegBoundary::ArmEntry(a)
                            if branch_key(a.branch) == *key && a.index == arm.index)).collect();
                    let entry_points: Vec<SegmentPoint> = entry_samples.iter().map(|s| s.output).collect();
                    let entering: Vec<Permission> = entry_samples.into_iter()
                        .filter_map(|s| table.row_plan_cell(function, column, s.output).map(|c| Drawn::of(c.cell).permission())).collect();
                    let own_leg = arm.legs.iter().filter(|l| leg_arm_list(l).last() == Some(&(key.clone(), arm.index)) && lane_points.contains_key(*l))
                        .min_by_key(|l| leg_arm_list(l).len()).cloned();
                    for leg in own_leg.iter() {
                        let Some(points) = lane_points.get(leg) else { continue };
                        let distinct = entering.iter().any(|p| (p.init, p.partial, p.shared, p.mutable) != (entering[0].init, entering[0].partial, entering[0].shared, entering[0].mutable));
                        // (A guarded `match`'s later arm, where a loan the
                        // arm's own code doesn't take, absent where the
                        // branch is entered and on the arm's first row, holds
                        // further down with nothing taking it in between: the
                        // borrow checker's path from an earlier arm's failed
                        // guard brings it, its imaginary edge, an entry too.)
                        let mut entering = entering.clone();
                        let mut imaginary = false;
                        if (entering.len() < 2 || !distinct) && routes.guarded.contains(key) && arm.index > 0 {
                            let first_state = points.iter().filter(|o| o.row >= first).find_map(|o| o.state.clone());
                            let fork_cell = pb.fork_cell.clone();
                            let gains = |p: &Permission, q: &Permission| p.shared && !q.shared || p.mutable && !q.mutable;
                            if let Some(fs) = first_state.filter(|fs| fork_cell.as_ref().is_none_or(|fc| !gains(fs, fc))) {
                                let later = points.iter().filter(|o| o.row > first).find(|o| o.state.as_ref().is_some_and(|s| gains(s, &fs)));
                                let borrowed = |row: usize| boundaries.iter().any(|b| b.leg == *leg && b.row >= first && b.row <= row && b.effects.contains(&EffectKind::Borrow));
                                // (Where the later state gains a loan over the fork's too:
                                // the borrow checker's imaginary way in from the earlier
                                // guard brings it even then; `match_guard_assigns_ref_603`.)
                                if let Some(ls) = later.filter(|o| !borrowed(o.row))
                                    .and_then(|o| o.state.clone()).filter(|ls| (ls.init, ls.partial) == (fs.init, fs.partial)) {
                                    entering = vec![fs, ls];
                                    imaginary = true;
                                }
                            }
                        }
                        let distinct = entering.iter().any(|p| (p.init, p.partial, p.shared, p.mutable) != (entering[0].init, entering[0].partial, entering[0].shared, entering[0].mutable));
                        if entering.len() < 2 || !distinct || !entering.iter().any(Permission::has_value) { continue; }
                        let Some(merged) = merge_permissions(&entering.iter().map(|p| Permission { reference_live: None, ..p.clone() }).collect::<Vec<_>>()) else { continue };
                        // (Only where a line goes on from it: a merged state
                        // with no value has nothing to draw on the arm.)
                        if !merged.has_value() || merged.init == "maybe" && !points.iter().any(|o| o.row >= first && o.state.as_ref().is_some_and(live_value)) { continue; }
                        // (After the row's own points, unless an effect of the
                        // arm's is on it: the join comes before that.)
                        let effect_there = boundaries.iter().any(|b| b.leg == *leg && b.row == first && !b.effects.is_empty());
                        let at = if effect_there { points.iter().position(|o| o.row >= first) } else { points.iter().position(|o| o.row > first) }.unwrap_or(points.len());
                        let route = arena.route(leg_arm_list(leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), leg);
                        let site = arena.site(place_ix, SiteOrigin::Control { branch: Some(key.clone()), role: "entry_join", point: None }, route, first, None, None, Vec::new());
                        let next_live = points.get(at).and_then(|o| o.state.as_ref()).map(|s| s.reference_live);
                        let fork = pb.fork;
                        let points = lane_points.get_mut(leg).expect("leg");
                        points.insert(at, Observation { row: first, state: Some(Permission { reference_live: next_live.flatten(), ..merged }), at: None, site });
                        // (The lane starts at its entry join: the paths into
                        // the arm before it run on another arm's rows, a guard
                        // that fails, and are drawn there.)
                        points.retain(|o| !fork.is_some_and(|f| f < o.row && o.row < first));
                        let (moved, unassigned) = (entering.iter().any(|p| p.init == "moved"), entering.iter().any(|p| p.init == "unassigned"));
                        let merge_cause = (moved != unassigned).then_some(if moved { "moved" } else { "unassigned" });
                        boundaries.push(ModelBoundary { row: first, leg: leg.clone(), structure: "join", changed: true, merge: true, entry: true, imaginary,
                            entering: if imaginary { Vec::new() } else { entry_points.clone() }, merge_cause, sites: vec![site], ..Default::default() });
                    }
                }
            }
        }
        if debug().lane { eprintln!("RV3_LANE_PLACE {name} {} body {}", function.line, function.body.index.as_u32()); }
        // (D15: the rows whose code never runs, `BodyFacts::dead_lines`,
        // and those with code that runs.)
        let span = lane_points.values().flatten().map(|o| o.row).min().zip(lane_points.values().flatten().map(|o| o.row).max());
        let never_rows: BTreeSet<usize> = span.map(|(lo, hi)| (lo..=hi).filter(|&row| table.dead_line(function, row)).collect()).unwrap_or_default();
        let run_rows: BTreeSet<usize> = span.map(|(lo, hi)| (lo..=hi).filter(|&row| table.run_line(function, row)).collect()).unwrap_or_default();
        // geoX (M3, rule 3): a loan's end in the cleanup on a leg where the
        // place has no cell at all (a loop body's local, past the loop's
        // `break`s, whose closing brace runs only as their way out: a loop
        // whose every path leaves before its latch) ends nothing of the
        // place's there: its own exit marks state its end.
        boundaries.retain(|b| !(b.structure == "cleanup" && !b.effects.is_empty() && b.effects.iter().all(|e| *e == EffectKind::BorrowEnd)
            && lane_points.get(&b.leg).is_some_and(|ps| ps.iter().filter(|o| o.row <= b.row).all(|o| o.state.is_none())
                && ps.iter().any(|o| o.row > b.row) && ps.iter().filter(|o| o.row > b.row).take(1).all(|o| o.state.is_none()))));
        // geoX (M3): an observation on a row none of whose code runs (a join
        // only a checked arm reaches) is the checked path's: no runtime run
        // starts or ends there (D15). (On a row with code that runs, the
        // row is the runtime path's, G1.)
        for o in lane_points.values().flatten() {
            if never_rows.contains(&o.row) { dead_sites.insert(o.site); }
        }
        // #2029 (bk1 W6 for a compiler temporary): a move out of it that
        // leaves nothing in it that needs drop (`TempMove::after` is Empty:
        // `if let Ok(s) = make_res()` takes the `Ok` payload, all the
        // `Result` held that needs drop) ends its line at the move. On that
        // path the temporary holds nothing usable (it has no name) and
        // nothing to drop: drop elaboration drops nothing of it there, so its
        // scope end has no fact and no mark. Its partly-moved state at a
        // point every path to which runs that move (MIR dominance), while
        // nothing borrows it, is drawn as moved, on every leg (the arms of a
        // branch nested after the move too): no stroke runs past the move's
        // dot to a row with no mark. (Not past a making of the temporary
        // after the move: a loop's next pass holds a new value.)
        if !emptied.0.is_empty() {
            let (moves, made) = emptied;
            let before = |a: rustc_middle::mir::Location, b: rustc_middle::mir::Location|
                if a.block == b.block { a.statement_index <= b.statement_index } else { dominates(a.block, b.block) };
            // (A point every path to which runs such a move, and no making
            // of the temporary after it.)
            let empty_at = |at: rustc_middle::mir::Location| moves.iter().any(|&m| before(m, at)
                && !made.iter().any(|&c| c != m && before(m, c) && before(c, at)));
            // (Per leg. Not on a leg that shares its lane with a path that
            // still holds the value further down: a sibling arm of a branch
            // that doesn't divide the place, drawn on the same lane, whose
            // path holds the temporary on a row below the move,
            // `n > 0 && let Ok(u) = res()`'s `else` path, a `while let`'s
            // exit. The lane is that path's there, and its drop's mark is
            // reached by it.)
            // (Two legs share a lane where every branch they part at, an arm
            // one takes and the other doesn't, leaves the place undivided.)
            let shares_lane = |a: &Leg, b: &Leg| {
                let (la, lb) = (leg_arm_list(a), leg_arm_list(b));
                let differ: Vec<&BranchId> = la.iter().filter(|x| !lb.contains(x)).chain(lb.iter().filter(|x| !la.contains(x))).map(|(k, _)| k).collect();
                !differ.is_empty() && differ.iter().all(|k| plan_branches.get(*k).is_some_and(|pb| !pb.divides()))
            };
            // (Each leg's points so emptied; a path still holds the value
            // where it has a value that isn't one of them.)
            let hits: BTreeMap<Leg, BTreeSet<usize>> = lane_points.iter().map(|(leg, ps)| (leg.clone(), ps.iter().enumerate()
                .filter(|(_, o)| o.state.as_ref().is_some_and(|s| s.init == "partly" && !s.shared && !s.mutable) && o.at.is_some_and(empty_at))
                .map(|(i, _)| i).collect())).collect();
            let holds = |leg: &Leg, from: usize, by_row: bool| lane_points[leg].iter().enumerate()
                .any(|(i, o)| (if by_row { o.row > from } else { i > from }) && !hits[leg].contains(&i)
                    && o.state.as_ref().is_some_and(Permission::has_value));
            let mut emptied_legs = Vec::new();
            for (leg, mine) in &hits {
                let Some(&first) = mine.first() else { continue };
                let lo = lane_points[leg][first].row;
                // (Nor on a leg that holds a value again further on without
                // the temporary being made anew: another path drawn as this
                // leg, `while let Ok(s) = make_res()`'s exit, still holds it.)
                if holds(leg, first, false) || hits.keys().any(|other| other != leg && shares_lane(leg, other) && holds(other, lo, true)) { continue; }
                emptied_legs.push(leg.clone());
            }
            for leg in emptied_legs {
                let points = lane_points.get_mut(&leg).expect("leg");
                for &i in &hits[&leg] {
                    if let Some(s) = points[i].state.as_mut() { s.init = "moved"; }
                }
            }
        }
        let mut lanes = lane_plan(&lane_points, &join_sites, &exit_sites, &after_loop_sites, &dead_sites, &never_rows, &run_rows, &mut plan_branches, &boundaries, &carried, &routes.loop_body, &routes.loops, &routes.diverging.iter().map(|d| d.0).collect(), &merge_sites, &site_loans);
        // geo7a2 (D48): no exit fork where the lane its stub would leave
        // has no stroke going on past the exit's row (a `?` in a `while let` body whose
        // path the model draws on the lane the loop's test divides): a stub
        // from no line. Its plan is the one it had (`base_why`, its own
        // fork row).
        {
            let ends_something = |row: usize| boundaries.iter().any(|b| b.row == row && (b.effects.contains(&EffectKind::Move)
                || b.effects.iter().any(|e| matches!(e, EffectKind::Drop | EffectKind::TempDrop))
                    && b.drops.iter().any(|d| d.how != DropHow::NothingToDrop && d.route != DropRoute::Unwind)));
            let folded: Vec<BranchId> = plan_branches.iter().filter(|(_, pb)| cells::stub_fork(pb.why) && pb.fork.is_some_and(|r|
                !pb.lane.as_ref().and_then(|lane| lanes.get(lane)).is_some_and(|l| l.spans.iter()
                    .any(|sp| !sp.jump && sp.from <= r && r < sp.to && live_value(&sp.state)
                        // (Nor a stub from a line in a partly moved state
                        // that the exit ends with nothing dropped: a struct
                        // whose fields have all been moved out has no line
                        // drawn there.)
                        && !(sp.state.partial && !ends_something(r))))))
                .map(|(key, _)| key.clone()).collect();
            for key in folded {
                lanes.retain(|_, l| !l.arm.as_ref().is_some_and(|a| a.branch == key));
                if let Some(pb) = plan_branches.get_mut(&key) {
                    pb.forks = false;
                    pb.why = pb.base_why;
                    pb.fork = pb.split;
                    pb.lane = None;
                    for arm in &mut pb.arms { arm.exit_stub = false; }
                }
            }
        }
        // geoR (M2): a place's own end in the cleanup on the join row of a
        // branch that divides it, on an arm that goes on into the join, when
        // the place has a value on the leg the branch leaves at its fork: the
        // cleanup runs after the arms meet (the place outlives the arms), so
        // the join precedes it in the band (its mark is the join's).
        // (Also one on the leg the branch leaves, on that row: stated after
        // the join's clause in the join's dot.)
        let held_at_fork = |pb: &PlaceBranch| pb.fork.is_some_and(|f| lane_points.get(&pb.parent)
            .is_some_and(|ps| ps.iter().any(|o| o.row <= f && o.state.as_ref().is_some_and(Permission::has_value))));
        for b in boundaries.iter_mut().filter(|b| b.structure == "cleanup" && painted(b, &plan_branches)
            && b.effects.iter().all(|e| matches!(e, EffectKind::Drop | EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::TempDrop))) {
            // (The outermost such branch's: the lane it leaves.)
            b.after_join = leg_arm_list(&b.leg).iter().find(|(key, index)| plan_branches.get(key).is_some_and(|pb| pb.divides() && pb.join == Some(b.row)
                && pb.arms.iter().any(|a| a.index == *index && !a.leaves_branch()) && held_at_fork(pb)))
                .and_then(|(key, _)| plan_branches.get(key)?.lane.clone())
                .or_else(|| plan_branches.values().any(|pb| pb.divides() && pb.join == Some(b.row) && pb.parent == b.leg && held_at_fork(pb))
                    .then(|| lane_of(&plan_branches, &b.leg, b.row, true)));
        }
        // geoM (M1): a `break`'s jump to a break target that is a join of its
        // own: a mark where the path leaves (the `break`, stating what it
        // carries on), and the join's mark where it arrives (the merged
        // state), unless one is there already.
        for (lane, l) in lanes.iter().filter(|_| tracked) {
            for sp in l.spans.iter().filter(|sp| sp.jump && (sp.sites.rules == ["break"] || sp.sites.rules == ["loop_exit"] || sp.sites.rules == ["break_port"])) {
                let on_lane = |b: &ModelBoundary, row: usize| b.row == row && (b.selection.is_dot() || !b.effects.is_empty() || b.changed
                    || matches!(b.structure, "break_jump" | "join")) && lane_of(&plan_branches, &b.leg, b.row, true) == *lane;
                let route = arena.route(leg_arm_list(&sp.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &sp.leg);
                if !boundaries.iter().any(|b| on_lane(b, sp.from) && b.structure == "break_jump") {
                    let site = arena.derived(place_ix, "break_jump", sp.sites.from, route, sp.from);
                    let looped = routes.loops.iter().find(|lp| lp.end == sp.to && lp.head <= sp.from).copied().filter(|_| sp.sites.rules == ["loop_exit"] || sp.sites.rules == ["break_port"]);
                    boundaries.push(ModelBoundary { row: sp.from, leg: sp.leg.clone(), structure: "break_jump", changed: true,
                        jumps_to: Some(sp.to), looped, sites: vec![site], ..Default::default() });
                }
                // (A loop's exit row: the join where its exits meet.)
                // (Not where every exit keeps the whole value: the loop's
                // exit mark, `loop_exit`, states that.)
                let next = l.spans.iter().find(|n| !n.jump && n.from == sp.to);
                let kept = next.is_some_and(|n| n.state.init == "own" && !n.state.partial);
                if sp.sites.rules == ["loop_exit"] && kept && !boundaries.iter().any(|b| on_lane(b, sp.to) && (b.changed || b.structure == "loop_exit")) {
                    if let (Some(n), Some(lp)) = (next, routes.loops.iter().find(|lp| lp.end == sp.to && lp.head <= sp.from)) {
                        let site = arena.derived(place_ix, "loop_exit", sp.sites.to, route, sp.to);
                        boundaries.push(ModelBoundary { row: sp.to, leg: n.leg.clone(), structure: "loop_exit", changed: true, looped: Some(*lp), sites: vec![site], ..Default::default() });
                    }
                }
                if sp.sites.rules == ["loop_exit"] && !kept && !boundaries.iter().any(|b| on_lane(b, sp.to) && b.structure == "join" && b.changed) {
                    let site = arena.derived(place_ix, "loop_exit_join", sp.sites.to, route, sp.to);
                    let looped = routes.loops.iter().find(|lp| lp.end == sp.to && lp.head <= sp.from).copied();
                    // (Its cell: the trunk's first observation past the loop,
                    // where the exits' merged state is the table's.)
                    let point = sp.sites.to.and_then(|s| arena.point(s));
                    boundaries.push(ModelBoundary { row: sp.to, leg: sp.leg.clone(), structure: "join", changed: true, merge: true,
                        looped_exit: looped, point, sites: vec![site], ..Default::default() });
                }
            }
        }
        // (Each break target that is a join of its own and that a line
        // starts from, or a `break`'s jump ends at: the join's mark.)
        for (target_leg, ps) in lane_points.iter().filter(|_| tracked) {
            for o in ps.iter().filter(|o| merge_sites.contains(&o.site)) {
                let lane = lane_of(&plan_branches, target_leg, o.row, true);
                let Some(l) = lanes.get(&lane) else { continue };
                if !l.spans.iter().any(|sp| sp.from == o.row && !sp.jump || sp.jump && sp.to == o.row && sp.sites.to == Some(o.site)) { continue; }
                // (A storage boundary with nothing to state draws no dot:
                // geoR's `painted`.)
                if boundaries.iter().any(|b| b.row == o.row && (b.structure == "join" || b.selection.is_dot() && painted(b, &plan_branches)) && lane_of(&plan_branches, &b.leg, b.row, true) == lane) { continue; }
                let point = arena.point(o.site);
                let cref = point.map(CellRef::Point).or_else(|| cell_after.get(&(target_leg.clone(), o.row)).copied());
                let route = arena.route(leg_arm_list(target_leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), target_leg);
                let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "merge", point }, route, o.row, cref, cref, Vec::new());
                arena.edge(o.site, site, FlowRole::Derived, false);
                boundaries.push(ModelBoundary { row: o.row, leg: target_leg.clone(), structure: "join", changed: true, point, merge: true,
                    merge_cause: merge_causes.get(&o.site).copied(), sites: vec![site], ..Default::default() });
            }
        }
        // A lane whose line starts, or goes on in a state that may have no
        // value (or only part of it), on a seam with no boundary of its own
        // (where paths with different states meet: an or-pattern's
        // alternatives, a loop's exits, a branch the place isn't divided at):
        // a merge boundary there, with the merged cell.
        for (lane, l) in lanes.iter().filter(|_| tracked) {
            for (i, sp) in l.spans.iter().enumerate() {
                // (A line that starts holding its value on a loop's last
                // line, where the loop's exits meet, or one that a `break`'s
                // edge carries past it: a loop exit of its own.)
                let starts = sp.arrival == Arrival::Seam && !(i > 0 && l.spans[i - 1].to == sp.from);
                let broken = |lp: &&LoopSpan| sp.sites.rules == ["break"] && lp.head <= sp.from && sp.from < lp.end && lp.end <= sp.to;
                let exit = routes.loops.iter().filter(|lp| lp.ends && (lp.end == sp.from && starts || broken(lp))).last();
                if let Some(lp) = exit.filter(|_| sp.state.init == "own" && !sp.state.partial) {
                    let at = if broken(&lp) { lp.end } else { sp.from };
                    let marked = boundaries.iter().any(|b| b.row == at && (b.selection.is_dot() || !b.effects.is_empty() || b.changed)
                        && lane_of(&plan_branches, &b.leg, b.row, true) == *lane || b.row == at && b.structure == "loop_exit");
                    if !marked {
                        // (Its site: the lane's run's first site, the seam,
                        // or the `break`'s edge it is on.)
                        let route = arena.route(leg_arm_list(&sp.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &sp.leg);
                        let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "loop_exit", point: lp.head_at.map(SegmentPoint::Before) },
                            route, at, None, None, Vec::new());
                        if let Some(from) = sp.sites.from { arena.edge(from, site, FlowRole::Derived, false); }
                        boundaries.push(ModelBoundary { row: at, leg: sp.leg.clone(), structure: "loop_exit", changed: true, looped: Some(*lp), sites: vec![site], ..Default::default() });
                    }
                    continue;
                }
                // (Or a line that goes on from a loop's closing row in another
                // state than the pass drawn up to it: a nested loop's exits
                // meet there, the pass goes round, and the line past the
                // loop is the merged state, D13.)
                // (#2020: or a line whose state is first read after the
                // loop's exit, on its closing row, `Routes::after_loop`: a
                // loop every pass of which leaves by a `break` has no pass
                // drawn up to the brace.)
                let exit_row = routes.loops.iter().any(|lp| lp.ends && lp.end == sp.from)
                    && (i > 0 && l.spans[i - 1].to == sp.from && !l.spans[i - 1].jump
                        || sp.sites.from.is_some_and(|s| after_loop_sites.contains(&s)));
                if sp.arrival != Arrival::Seam && !exit_row || !matches!(sp.state.init, "maybe" | "partly") && !sp.state.partial { continue; }
                // (D15: where a jump over rows that never run comes back, the
                // path that runs meets the checked one: the join's mark
                // states the merge.)
                let prev = i.checked_sub(1).map(|j| &l.spans[j]).filter(|p| p.to == sp.from && !p.jump);
                if prev.is_some_and(|p| (p.state.init, p.state.partial) == (sp.state.init, sp.state.partial)) { continue; }
                let marked = boundaries.iter().any(|b| b.row == sp.from && (b.selection.is_dot() || !b.effects.is_empty() || b.changed)
                    && lane_of(&plan_branches, &b.leg, b.row, true) == *lane);
                if marked { continue; }
                // (The cell the merged state is read from: the row's last
                // observation on the leg, or the point where the merged
                // state arrives, a break target's or a join's.)
                let same = |p: &Permission| (p.init, p.partial) == (sp.state.init, sp.state.partial);
                let arrives = lane_points.get(&sp.leg).and_then(|ps| ps.iter()
                    .filter(|o| o.row == sp.from && o.state.as_ref().is_some_and(same)).filter_map(|o| o.at).last());
                // (A run the lane plan starts at a merge, `merge`: the merged
                // state is read at the merge's own site, the leg's next point.)
                // (Likewise a loop's exit row, read at the run's own first
                // site: the edge out of the loop the merged state arrives by.)
                let merge_point = (sp.sites.rules.contains(&"merge") || exit_row).then(|| sp.sites.from.and_then(|s| arena.point(s))).flatten()
                    .filter(|p| table.row_plan_cell(function, column, *p).is_some_and(|c| same(&Drawn::of(c.cell).permission())));
                let (point, branch) = match cell_after.get(&(sp.leg.clone(), sp.from)) {
                    _ if merge_point.is_some() => (merge_point, None),
                    Some(CellRef::Join(b)) => (None, Some(branch_key(*b))),
                    Some(CellRef::Point(p)) if table.row_plan_cell(function, column, *p).is_some_and(|c| same(&Drawn::of(c.cell).permission())) => (Some(*p), None),
                    _ => match arrives.map(SegmentPoint::Before).filter(|p| table.row_plan_cell(function, column, *p).is_some_and(|c| same(&Drawn::of(c.cell).permission()))) {
                        Some(p) => (Some(p), None),
                        None => continue,
                    },
                };
                let looped = loop_heads_at.iter().find(|(l, r, _)| *l == sp.leg && *r == sp.from).map(|(_, _, lp)| *lp);
                let route = arena.route(leg_arm_list(&sp.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &sp.leg);
                let cref = point.map(CellRef::Point).or_else(|| cell_after.get(&(sp.leg.clone(), sp.from)).copied());
                let site = arena.site(place_ix, SiteOrigin::Control { branch: branch.clone(), role: "merge", point }, route, sp.from, cref, cref, Vec::new());
                if let Some(from) = sp.sites.from { arena.edge(from, site, FlowRole::Derived, false); }
                // (At a loop's exit row, that loop is where the exits meet.)
                let looped_exit = exit_row.then(|| routes.loops.iter().filter(|lp| lp.ends && lp.end == sp.from).min_by_key(|lp| lp.end - lp.head).copied()).flatten()
                    .filter(|_| sp.arrival != Arrival::Seam || branch.is_none());
                boundaries.push(ModelBoundary { row: sp.from, leg: sp.leg.clone(), structure: "join", changed: true, point, branch, looped, looped_exit, sites: vec![site], ..Default::default() });
            }
        }
        // lfQ (D44), D82.3: a test that moves, lends or gives a reference a
        // new referent and then turns out false (a match guard, an `if`'s or a
        // `while`'s condition) sends control on with that effect done: where
        // the false path goes on (the next arm, the `else`, past the `if` or
        // the loop), the place's mark on that row and lane says why the place
        // holds what it holds there. A mark of its own there when the place
        // has none on that row and lane.
        for fall in &routes.cond_falls {
            let row = fall.fail_row;
            let mut uses: Vec<(bool, Option<String>)> = fall.uses.iter().filter(|u| locals.contains(&u.lender)).map(|u| (u.mutable, u.to.clone())).collect();
            uses.dedup();
            let part = |path: &str| path == name || path.strip_prefix(name).is_some_and(|rest| rest.starts_with(['.', '[']));
            let mut moved_to: Vec<String> = fall.moves.iter().filter(|(path, _)| part(path)).map(|(_, to)| to.trim_end_matches("()").to_owned()).collect();
            moved_to.dedup();
            let repoint = fall.repoints.iter().find(|(holder, _, _)| holder == name).map(|(_, rhs, lenders)| (rhs.clone(), lenders.clone()));
            if uses.is_empty() && moved_to.is_empty() && repoint.is_none() { continue; }
            let (path, guard_row) = match fall.path {
                CondPath::Guard(line) => (CondPathKind::Guard, line),
                CondPath::Else => (CondPathKind::Else, 0),
                CondPath::NoElse => (CondPathKind::NoElse, 0),
                CondPath::While => (CondPathKind::While, 0),
            };
            // (The lanes the false path goes on on: an arm that starts on the
            // row, the next arm's or the `else`'s; else a lane through it.)
            let mut lanes_at: Vec<Leg> = plan_branches.values().filter(|pb| pb.divides()).flat_map(|pb| &pb.arms)
                .filter(|a| matches!(path, CondPathKind::Guard | CondPathKind::Else) && a.rows.is_some_and(|(from, _)| from == row))
                .filter_map(|a| a.legs.first()).map(|leg| lane_of(&plan_branches, leg, row, true)).collect();
            if lanes_at.is_empty() {
                lanes_at = lanes.iter().filter(|(_, l)| l.spans.iter().any(|sp| sp.from <= row && sp.to > row)).map(|(lane, _)| lane.clone()).collect();
            }
            lanes_at.sort();
            lanes_at.dedup();
            for lane in lanes_at {
                let Some(span) = lanes.get(&lane).and_then(|l| l.spans.iter().find(|sp| sp.from <= row && sp.to > row)) else { continue };
                // (A move explains only a place that may have been moved there:
                // the paths that failed the test before it left it whole.)
                let moved_to = if span.state.init == "maybe" { moved_to.clone() } else { Vec::new() };
                if uses.is_empty() && moved_to.is_empty() && repoint.is_none() { continue; }
                let why = CondWhy { path: Some(path), guard_row, uses: uses.clone(), moved_to, repoint: repoint.clone() };
                // (The place's mark already on the row and lane says it.)
                let here: Vec<usize> = boundaries.iter().enumerate()
                    .filter(|(_, b)| b.row == row && lane_of(&plan_branches, &b.leg, b.row, true) == lane).map(|(i, _)| i).collect();
                if let Some(&i) = here.iter().find(|&&i| boundaries[i].structure == "join").or(here.first()) {
                    boundaries[i].cond_why = Some(why);
                    continue;
                }
                let route = arena.route(leg_arm_list(&span.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &span.leg);
                let site = arena.derived(place_ix, "guard_fail", span.sites.from, route, row);
                boundaries.push(ModelBoundary { row, leg: span.leg.clone(), structure: "guard_fail", cond_why: Some(why), sites: vec![site], ..Default::default() });
            }
        }
        // A call that never returns, on the row a lane's line ends on with
        // no mark of its own: the place's path ends there (the code after
        // the call never runs).
        for (row, call, at, panics) in &routes.diverging {
            for (lane, l) in &lanes {
                // (Only a line whose route reaches the call: its last run
                // ends at a site of the call's row, not one cut short there
                // beside a sibling arm's code.)
                let Some(span) = l.spans.iter().find(|sp| sp.to == *row && sp.sites.to.is_some_and(|s| arena.get(s).preferred_row == *row)) else { continue };
                if l.spans.iter().any(|n| n.from == *row) { continue; }
                // (A storage boundary with nothing to state, a cell that
                // starts or ends with no effect on the row, draws no dot.)
                // (geoR: `painted`, the one notion of a drawn mark.)
                let marked = boundaries.iter().any(|b| b.row == *row && painted(b, &plan_branches) && (b.selection.is_dot() || !b.effects.is_empty() || b.changed || b.call.is_some())
                    && lane_of(&plan_branches, &b.leg, b.row, true) == *lane);
                // (A local closure's call that never returns: MIR goes on past
                // it, so a mark of the row, the place's lend to the call, says
                // nothing of the end. Its mark says why the line ends.)
                let stated = boundaries.iter().any(|b| b.row == *row && b.never_returns.is_some() && lane_of(&plan_branches, &b.leg, b.row, true) == *lane);
                if stated || marked && !routes.never_returning_calls.contains(at) { continue; }
                let route = arena.route(leg_arm_list(&span.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &span.leg);
                let site = arena.derived(place_ix, "never_returns", span.sites.to.or(span.sites.from), route, *row);
                boundaries.push(ModelBoundary { row: *row, leg: span.leg.clone(), structure: "never_returns", call: Some(call.clone()),
                    never_returns: Some((*at, *panics)), sites: vec![site], ..Default::default() });
            }
        }
        // A loop's closing brace where a lane's line ends with no mark of
        // its own: the pass goes round again from there, or (for a loop
        // nothing breaks out of) the code after it never runs. A boundary
        // of its own says so.
        for lp in routes.loops.iter().filter(|lp| lp.goes_round) {
            for (lane, l) in &lanes {
                let Some(span) = l.spans.iter().find(|sp| sp.to == lp.end && !l.spans.iter().any(|n| n.from == lp.end)) else { continue };
                // (An arm's lane that ends where its branch joins, or before
                // the loop starts, ends there: only a loop inside the arm.)
                let arm_branch = l.arm.as_ref().and_then(|a| plan_branches.get(&a.branch));
                // (geoM: a loop test's pass arm goes round at the brace.)
                let pass_arm = l.arm.as_ref().zip(arm_branch).and_then(|(a, b)| b.arms.iter().find(|x| x.index == a.index)).is_some_and(|x| x.latch_row == Some(lp.end));
                if !pass_arm && arm_branch.is_some_and(|b| b.join.is_some_and(|j| j <= lp.end) || b.fork.is_some_and(|f| f >= lp.head)) { continue; }
                let on_lane = |b: &ModelBoundary| lane_of(&plan_branches, &b.leg, b.row, true) == *lane;
                // (D31: a binding declared inside the loop's body, a `for`
                // pattern or a `let` in the block: its storage ends with
                // each pass. A temporary, or a place declared before the
                // loop, goes round with the loop.)
                let pass_scope_locals: BTreeSet<Local> = locals.iter().copied().filter(|l| routes.bindings.contains(l)
                    && routes.decl_spans.get(l).is_some_and(|d| lp.span.contains(*d))).collect();
                let pass_scope = !pass_scope_locals.is_empty();
                // (A place declared before a loop no normal path leaves has
                // no scope end at the loop's closing brace: the pass goes
                // round there, and the code after the loop never runs. A
                // cleanup the brace's row is given there is its exits', which
                // their own marks state (`return`, `?`): it ends nothing of
                // the pass.)
                let exits_cleanup = |b: &ModelBoundary| !lp.ends && !pass_scope && b.row == lp.end && b.structure == "cleanup"
                    && !b.effects.is_empty() && b.effects.iter().all(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::Drop));
                // (A storage boundary with nothing to state draws no dot, nor
                // the fork or join of a branch that doesn't divide the place:
                // geoR's `painted`.)
                let marked = boundaries.iter().any(|b| b.row == lp.end && painted(b, &plan_branches) && (b.selection.is_dot() || !b.effects.is_empty() || b.looped.is_some()) && on_lane(b) && !exits_cleanup(b));
                // (Nor where the line ends before, at the place's scope end
                // on the lane: the rest of the run isn't drawn.)
                // (A drop on an exit's path, on an arm that leaves, ends
                // that path only.)
                let exit_path = |b: &ModelBoundary| leg_arm_list(&b.leg).iter().any(|(k, i)| plan_branches.get(k)
                    .and_then(|pb| pb.arms.iter().find(|a| a.index == *i)).is_some_and(PlaceArm::leaves_branch));
                // (A drop of the old value where the place is assigned
                // again ends nothing: the new value goes round.)
                let reassigned = |b: &ModelBoundary| boundaries.iter().any(|x| x.row == b.row && x.leg == b.leg && x.effects.contains(&EffectKind::Init));
                // (A temporary's drop ends it: nothing assigns a temporary
                // again. A nested `for` loop's iterator, dropped where that
                // loop ends, holds nothing at the outer loop's brace.)
                let ended = boundaries.iter().any(|b| b.row >= span.from && b.row <= lp.end && on_lane(b) && !exit_path(b) && !exits_cleanup(b)
                    && (b.effects.iter().any(|e| matches!(e, EffectKind::ScopeEnd | EffectKind::StorageDead | EffectKind::TempDrop))
                        || b.effects.contains(&EffectKind::Drop) && !reassigned(b)));
                // (The dot says the place still holds its value at the
                // brace (D13, D30), so only where the run reaching the brace
                // owns a whole value: not a temporary whose payload a pattern
                // moved out.)
                if debug().lane {
                    eprintln!("RV3_LOOP_END {name} lane {lane:?} end {} span {}..{} {} marked {marked} ended {ended} ends {}", lp.end, span.from, span.to, span.state.init, lp.ends);
                }
                if marked || ended || span.state.init != "own" { continue; }
                let route = arena.route(leg_arm_list(&span.leg).into_iter().map(|(branch, index)| ArmId { branch, index }).collect(), &span.leg);
                let site = arena.site(place_ix, SiteOrigin::Control { branch: None, role: "loop_end", point: lp.head_at.map(SegmentPoint::Before) }, route, lp.end, None, None, Vec::new());
                if let Some(from) = span.sites.from { arena.edge(from, site, FlowRole::Derived, false); }
                boundaries.push(ModelBoundary { row: lp.end, leg: span.leg.clone(), structure: "loop_end", looped: Some(*lp), pass_scope, pass_scope_locals, sites: vec![site], ..Default::default() });
            }
        }
        if debug().seam_census {
            for (lane, l) in &lanes {
                for (i, sp) in l.spans.iter().enumerate() {
                    if sp.arrival != Arrival::Seam || i > 0 && l.spans[i - 1].to == sp.from { continue; }
                    let tags: Vec<&str> = seam_tags.iter().filter(|(lg, r, _)| *r == sp.from && (lg == &sp.leg || lg.is_empty())).map(|(_, _, t)| *t).collect();
                    let kinds: Vec<String> = samples.iter().filter(|smp| smp.row == sp.from && leg_label(&smp.leg) == sp.leg).map(|smp| format!("{:?}", smp.boundary).split('(').next().unwrap_or("").to_owned()).collect::<BTreeSet<_>>().into_iter().collect();
                    eprintln!("RV3_SEAM\t{name}\t{}\t{lane}\t{}\t{}\t{:?}\t{:?}", sp.from, sp.state.init, sp.leg, tags, kinds);
                }
                for (i, sp) in l.spans.iter().enumerate() {
                    if l.spans.get(i + 1).is_some_and(|n| n.from == sp.to) { continue; }
                    let next = lane_points.get(&sp.leg).and_then(|ps| ps.iter().find(|o| o.row >= sp.to)).map(|o| (o.row, o.state.as_ref().map(|s| s.init)));
                    let tags: Vec<&str> = seam_tags.iter().filter(|(_, r, _)| *r == sp.to).map(|(_, _, t)| *t).collect();
                    let kinds: Vec<String> = samples.iter().filter(|smp| smp.row == sp.to && leg_label(&smp.leg) == sp.leg).map(|smp| format!("{:?}", smp.boundary).split('(').next().unwrap_or("").to_owned()).collect::<BTreeSet<_>>().into_iter().collect();
                    let bnds: Vec<String> = boundaries.iter().filter(|b| b.row == sp.to).map(|b| format!("{}:{}:{:?}", b.leg, b.structure, b.effects)).collect();
                    eprintln!("RV3_END\t{name}\t{}\t{lane}\t{}\t{}\t{:?}\t{:?}\t{:?}\t{:?}", sp.to, sp.state.init, sp.leg, next, tags, kinds, bnds);
                }
            }
        }
        // geo7c: scope-end runs before geo7b's loop-exit-start pass, so a
        // scope-end run never re-introduces a mid-air stroke starting on an
        // unmarked row inside a loop (`loop_back_edge_move_992` `u@L86-87`).
        scope_end_runs(&mut lanes, &boundaries, &cells, &plan_branches, &lane_points);
        // geo7b (item 2): the line past a loop starts on the first row past
        // it, where the loop's exits land, never inside the loop. A stroke
        // that starts on a row of the loop after its head (up to its closing
        // brace) with no mark of the place there, and passes rows inside the
        // loop where no path drawn on its lane holds a value in use (no
        // running cell below its first row: the rows a `break`, or the
        // head's exit, skips), starts on the first row past the loop instead
        // (or at the first mark of the place on the lane in the loop below
        // its row); one that ends inside the loop is no stroke at all. (Not
        // an arm's lane leaving its fork, nor a lane whose arms rejoin it on
        // the row, nor a pass's run to its latch.)
        if tracked {
            // (Not the join of a branch no arm of which reaches it: no dot
            // is drawn there.)
            let unreached = |b: &ModelBoundary| b.structure == "join" && b.branch.as_ref().and_then(|k| plan_branches.get(k))
                .is_some_and(|pb| pb.arms.iter().all(PlaceArm::leaves_branch));
            let marked = |lane: &Leg, row: usize| boundaries.iter().any(|b| b.row == row && painted(b, &plan_branches) && !unreached(b)
                && (b.selection.is_dot() || !b.effects.is_empty() || b.changed || b.looped.is_some() || b.looped_exit.is_some())
                && mark_lane(&plan_branches, b) == *lane);
            let dead_rows_in = |a: usize, b: usize| never_rows.range(a..=b).next().is_some();
            for (lane, l) in lanes.iter_mut() {
                let arm_fork = l.arm.as_ref().and_then(|a| plan_branches.get(&a.branch)).and_then(|pb| pb.fork);
                let mut out: Vec<LaneSpan> = Vec::new();
                // (A stroke that goes on from another on the lane, a jump's
                // landing included, starts nothing.)
                let ends: BTreeSet<(usize, usize)> = l.spans.iter().map(|o| (o.from, o.to)).collect();
                for sp in std::mem::take(&mut l.spans) {
                    // (Not a pass's run to its latch, `latch`: it goes round.)
                    let starts = !sp.jump && sp.state.has_value() && arm_fork != Some(sp.from) && !sp.sites.rules.contains(&"latch")
                        && !ends.iter().any(|&(f, t)| f < sp.from && sp.from <= t);
                    let rejoined = plan_branches.values().any(|pb| pb.divides() && pb.lane.as_ref() == Some(lane) && pb.join == Some(sp.from)
                        && pb.arms.iter().any(|a| !a.leaves_branch()));
                    let lp = routes.loops.iter().filter(|lp| lp.ends && lp.head < sp.from && sp.from <= lp.end).min_by_key(|lp| lp.end - lp.head).copied();
                    // (A row only the borrow checker's imaginary edges reach
                    // is code that never runs, which its note's stroke says:
                    // not a skipped row.)
                    let skipped = |lp: &LoopSpan| !cells.cells.iter().any(|((p, r), c)| (!c.runs || c.live()) && *r > sp.from && *r < lp.end
                        && cells::drawn_lane_of(&plan_branches, &p.arms(), *r) == *lane)
                        && !dead_rows_in(sp.from, lp.end);
                    if debug().lane && starts && lp.is_some() {
                        eprintln!("RV3_LOOP_EXIT_TRY {name} lane {lane} {}..{} rejoined {rejoined} marked {} skipped {}", sp.from, sp.to, marked(lane, sp.from), lp.is_some_and(|lp| skipped(&lp)));
                    }
                    // (On an arm's lane, only a stroke that goes on past the
                    // loop: one inside it may follow the arm's inactive stretch.)
                    let past = |lp: &LoopSpan| l.arm.is_none() || sp.to > lp.end;
                    // (It starts at the first mark of the place on the lane
                    // below its row, if one is in the loop: a value the
                    // loop's `break` gives, received on the closing row.)
                    let first_mark = |lp: &LoopSpan| (sp.from + 1..=lp.end).find(|&r| marked(lane, r)).unwrap_or(lp.end + 1);
                    match lp.filter(|lp| starts && !rejoined && past(lp) && !marked(lane, sp.from) && skipped(lp)) {
                        Some(lp) if sp.to > first_mark(&lp) => {
                            let from = first_mark(&lp);
                            if debug().lane { eprintln!("RV3_LOOP_EXIT_START {name} lane {lane} {}..{} -> {from}", sp.from, sp.to); }
                            let row_sites = sp.row_sites.iter().filter(|(r, _)| *r >= from).copied().collect();
                            out.push(LaneSpan { from, row_sites, ..sp });
                        }
                        Some(lp) => { if debug().lane { eprintln!("RV3_LOOP_EXIT_START {name} lane {lane} {}..{} dropped (loop end {})", sp.from, sp.to, lp.end); } }
                        None => out.push(sp),
                    }
                }
                l.spans = out;
            }
            // geo7b (item 3): an arm whose path goes round its loop by a
            // `continue` (every exit written in it is one) and whose lane's stroke
            // stops on a row above its exit's, where its exit's mark is
            // drawn on the lane: the stroke runs on to that mark, where the
            // cell table has the path that lane draws still holding the
            // value in use leaving the row the stroke stops on (its end is
            // the exit's, on the way out: a `continue`'s scope end).
            for (lane, l) in lanes.iter_mut() {
                let Some(arm) = l.arm.as_ref().and_then(|a| plan_branches.get(&a.branch)?.arms.iter().find(|x| x.index == a.index)) else { continue };
                let Some(exit) = arm.exit_row().filter(|_| arm.leaves_branch() && arm.latch_row.is_none() && arm.goes_round) else { continue };
                let Some(last) = l.spans.iter_mut().filter(|sp| !sp.jump).max_by_key(|sp| sp.to) else { continue };
                let row = last.to;
                // (Nor across a loop nested in the arm: its rows are its own
                // lanes'.)
                if row >= exit || !live_value(&last.state) || !marked(lane, exit) || routes.loops.iter().any(|lp| row < lp.head && lp.head <= exit) { continue; }
                let on_lane = |p: &cells::PathKey, r: usize| cells::drawn_lane_of(&plan_branches, &p.arms(), r) == *lane;
                let held = cells.cells.iter().any(|((p, r), c)| *r == row && c.runs && on_lane(p, *r) && c.after.as_ref().is_some_and(live_value));
                let ended = cells.cells.iter().any(|((p, r), c)| *r == row && c.runs && on_lane(p, *r) && !c.after.as_ref().is_some_and(Permission::has_value));
                if !held || ended { continue; }
                if debug().lane { eprintln!("RV3_EXIT_REACH {name} lane {lane} {}..{} -> {exit}", last.from, row); }
                last.to = exit;
            }
        }
        // S2: a join inside a staged binding's initializer (a nested
        // branch's) joins the arms' values, not yet the binding's.
        let mut staged_branches = BTreeMap::new();
        if let Some(done) = completion.filter(|_| boundaries.iter().any(|b| b.staged.is_some())) {
            let staging = StagedBinding { row: done.row, at: done.reads.first().copied(), init: done.init, pattern: done.pattern };
            for b in boundaries.iter_mut().filter(|b| b.structure == "join" && b.row < done.row) {
                let at = b.point.and_then(|p| point_locations(p).first().copied());
                if b.branch.as_ref().is_some_and(|key| done.inner.contains(key)) || at.is_some_and(|at| staged(at, b.row).is_some()) {
                    b.staged = Some(staging);
                }
            }
            staged_branches = done.inner.iter().map(|key| (key.clone(), staging)).collect();
        }
        // cn2 F6: each span row's cell, from its run's first site.
        let mut lanes = lanes;
        span_cells(arena, &mut lanes);
        let plan = PlacePlan { branches: plan_branches, cover, lanes };
        PlaceModel { name: name.to_owned(), place_ix, observations: lane_points, local: (locals.len() == 1).then(|| locals.iter().next().map(|l| l.index())).flatten(), locals: locals.clone(), cell_after, checked_loan_cells, join_cells, cell_before, legs, selections, attachments, unexplained, borrow_receipts, boundaries, forks: joins, holes, arm_forks: arm_joins, unobserved: unobserved_rows, live, carried, live_within, plan,
            contents: BTreeMap::new(), carried_contents: BTreeMap::new(), iterator_contents: BTreeMap::new(), occurrences: row_occurrences, staged_branches,
            alternative_stores: BTreeSet::new(), cells }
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

    fn perm(init: &'static str, shared: bool, live: Option<bool>) -> Permission {
        Permission { init, partial: false, shared, mutable: false, reference_live: live, reserved: false }
    }

    #[test]
    fn the_selection_rule_keeps_dots_for_effects_and_statement_changes() {
        let (own, lent) = (perm("own", false, None), perm("own", true, None));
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
        let (live, dead) = (perm("own", false, Some(true)), perm("own", false, Some(false)));
        assert_eq!(select(Some(&live), Some(&dead), false, true, true), Selection::Unexplained);
        assert_eq!(select(Some(&own), Some(&own), false, true, false), Selection::Unchanged);
        assert!([Selection::Effect, Selection::Lifetime, Selection::Unexplained].iter().all(|s| s.is_dot()));
        assert!([Selection::Seam, Selection::SamePermission, Selection::Unchanged].iter().all(|s| !s.is_dot()));
    }

    fn drawn(init: &'static str, lent: &[(usize, &'static str)], live: Option<bool>, holds: &[usize]) -> Drawn {
        Drawn { init, partial: false, lent: lent.to_vec(), reference_live: live, holds: holds.to_vec() }
    }

    fn rec(places: &[&str], loan: Option<usize>) -> EffectRec {
        EffectRec { kind: EffectKind::Move, places: places.iter().map(|p| p.to_string()).collect(), loan }
    }

    #[test]
    fn a_storage_end_of_an_empty_slot_is_no_dot() {
        let (moved, unassigned) = (perm("moved", false, None), perm("unassigned", false, None));
        assert_eq!(select(Some(&moved), Some(&unassigned), false, true, true), Selection::EmptyStorage);
        assert!(!Selection::EmptyStorage.is_dot());
    }

    #[test]
    fn a_fact_on_the_place_tree_explains_its_relatives() {
        assert!(related_places("s", "s") && related_places("s.a", "s") && related_places("s", "s.a.b"));
        assert!(related_places("*r", "r") && related_places("v[_]", "v"));
        assert!(!related_places("s", "st") && !related_places("s.a", "s.b"));
        let (own, partly) = (drawn("own", &[], None, &[]), drawn("partly", &[], None, &[]));
        // A move of `s.a` makes `s` partly moved.
        assert_eq!(attach_rule("s", &own, &partly, [rec(&["s.a"], None)].iter(), false), Some(Attachment::Place));
        assert_eq!(attach_rule("t", &own, &partly, [rec(&["s.a"], None)].iter(), false), None);
    }

    #[test]
    fn a_loan_fact_explains_every_place_that_gains_or_loses_it() {
        let (lent, free) = (drawn("own", &[(4, "shared")], None, &[]), drawn("own", &[], None, &[]));
        assert_eq!(loan_changes(&lent, &free), BTreeSet::from([4]));
        // The release of loan 4 names other places, but `x` loses it.
        assert_eq!(attach_rule("x", &lent, &free, [rec(&["r"], Some(4))].iter(), false), Some(Attachment::Loan));
        // Another loan doesn't.
        assert_eq!(attach_rule("x", &lent, &free, [rec(&["r"], Some(5))].iter(), false), None);
        // A holder's hold counts too.
        let (held, dropped) = (drawn("own", &[], Some(true), &[4]), drawn("own", &[], Some(true), &[]));
        assert_eq!(attach_rule("r", &held, &dropped, [rec(&["q"], Some(4))].iter(), false), Some(Attachment::Loan));
    }

    #[test]
    fn receipts_activations_and_liveness_ends_attach() {
        let (empty, own) = (drawn("unassigned", &[], None, &[]), drawn("own", &[], None, &[]));
        assert_eq!(attach_rule("x", &empty, &own, std::iter::empty(), true), Some(Attachment::Receipt));
        assert_eq!(attach_rule("x", &empty, &own, std::iter::empty(), false), None);
        let (reserved, active) = (drawn("own", &[(2, "shared")], None, &[]), drawn("own", &[(2, "mut")], None, &[]));
        assert!(activates(&reserved, &active));
        assert_eq!(attach_rule("v", &reserved, &active, std::iter::empty(), false), Some(Attachment::Activation));
        let (live, dead) = (drawn("own", &[], Some(true), &[1]), drawn("own", &[], Some(false), &[]));
        assert!(liveness_end(&live, &dead));
        assert_eq!(attach_rule("r", &live, &dead, std::iter::empty(), false), Some(Attachment::LivenessEnd));
        // Liveness plus a lost value is not just a liveness end.
        assert!(!liveness_end(&live, &drawn("moved", &[], Some(false), &[])));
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
        assert!(live_value(&perm("own", false, Some(true))) && live_value(&perm("own", true, None)));
        assert!(!live_value(&perm("own", false, Some(false))) && !live_value(&perm("moved", false, None)));
        assert!(!Selection::DeadHolderRelease.is_dot());
    }

    #[test]
    fn a_break_target_merges_its_incoming_paths() {
        let (own, moved, lent) = (perm("own", false, None), perm("moved", false, None), perm("own", true, None));
        assert_eq!(merge_permissions(&[own.clone(), own.clone()]), Some(own.clone()));
        assert_eq!(merge_permissions(&[own.clone(), moved.clone()]).map(|p| p.init), Some("maybe"));
        assert_eq!(merge_permissions(&[moved.clone(), moved.clone()]).map(|p| p.init), Some("moved"));
        assert!(merge_permissions(&[own.clone(), lent]).is_some_and(|p| p.shared));
        // Partly moved on one path: the whole can't be used after the join.
        assert_eq!(merge_permissions(&[own.clone(), perm("partly", false, None)]).map(|p| p.init), Some("partly"));
        assert_eq!(merge_permissions(&[]), None);
    }

    #[test]
    fn a_closures_unique_capture_is_an_exclusive_loan() {
        let p = drawn("own", &[(1, "unique")], None, &[]).permission();
        assert!(p.mutable && !p.shared);
        let p = drawn("own", &[(1, "shared")], None, &[]).permission();
        assert!(p.shared && !p.mutable);
    }

    #[test]
    fn a_rows_transient_states_are_no_interval() {
        // A two-phase borrow: reserved (shared) then activated (mutable) on L18.
        let points = vec![(17, Some("own")), (18, Some("own")), (18, Some("shared")), (18, Some("mut")), (20, Some("mut"))];
        assert_eq!(without_row_transients(&points), vec![(17, Some("own")), (18, Some("own")), (18, Some("mut")), (20, Some("mut"))]);
        // A drop and a new value on one row: the drop stays.
        let points = vec![(36, Some("own")), (37, Some("own")), (37, Some("moved")), (37, Some("moved")), (37, Some("own")), (37, Some("own"))];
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
        let per_leg: BTreeMap<Leg, Vec<(usize, Option<&str>)>> = BTreeMap::from([
            (Leg(vec![(BranchId(15), 0)]), vec![(7, Some("own")), (8, Some("own"))]),
            (Leg(vec![(BranchId(15), 0), (BranchId(29), 0)]), vec![(8, Some("own"))]),
            (Leg(vec![(BranchId(15), 0), (BranchId(29), 1)]), vec![(8, Some("own")), (9, Some("own"))]),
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
        let own = perm("own", false, None);
        let lent = perm("own", true, None);
        let legs = BTreeMap::from([
            (Leg::default(), vec![Interval { from: 1, to: 2, state: own.clone() }, Interval { from: 5, to: 6, state: own.clone() }]),
            (Leg(vec![(BranchId(7), 0)]), vec![Interval { from: 2, to: 3, state: own.clone() }, Interval { from: 3, to: 4, state: lent }]),
            (Leg(vec![(BranchId(7), 1)]), vec![Interval { from: 2, to: 4, state: own.clone() }]),
        ]);
        let rows = BTreeMap::from([(BranchId(7), (Some(2), Some(5)))]);
        let plan = |b: ModelBoundary| plan_branches(&legs, &[b], &[], &[Some(5)], &BTreeSet::from([BranchId(7)]), &rows, &BTreeSet::new(), &BTreeMap::new(), &Routes::default(), &BTreeMap::new(), &BTreeMap::new(), &BTreeSet::new(), &cells::PlaceCells::default(), false);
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
            &BTreeSet::from([BranchId(7)]), &BTreeMap::new(), &Routes::default(), &BTreeMap::new(), &BTreeMap::new(), &BTreeSet::new(), &cells::PlaceCells::default(), false);
        assert!(!head[&BranchId(7)].forks);
    }

    #[test]
    fn a_dividing_branch_owns_its_rows() {
        let own = perm("own", false, None);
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
        PlaceArm { index, observed: true, nested: Vec::new(), legs: Vec::new(), leaves: Vec::new(), exits, goes_round: false, returns: false, breaks_to: None, rows, entry: None, exit, rejoins: false, latch_row: None, exit_stub: false }
    }

    #[test]
    fn an_arm_is_drawn_up_to_its_join_or_its_exit() {
        let own = perm("own", false, None);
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
        let own = perm("own", false, None);
        let moved = Permission { init: "moved", ..own.clone() };
        let per_leg = BTreeMap::from([(Leg::default(), vec![(1, Some(own.clone())), (2, Some(own.clone())), (3, Some(moved)), (5, Some(own.clone())), (6, Some(own.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::from([SiteId(3)]), &BTreeSet::from([3]), &BTreeSet::new(), &mut BTreeMap::new(), &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new());
        let spans: Vec<(usize, usize, bool)> = lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.jump)).collect();
        assert_eq!(spans, vec![(1, 2, false), (2, 5, true), (5, 6, false)]);
        // Without the dead site the move is the leg's own: its line stops
        // at its last observation in its value.
        let per_leg = BTreeMap::from([(Leg::default(), vec![(1, Some(own.clone())), (2, Some(own.clone())), (3, Some(Permission { init: "moved", ..own.clone() })), (5, Some(own.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut BTreeMap::new(), &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new());
        assert_eq!(lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.jump)).collect::<Vec<_>>(), vec![(1, 2, false)]);
    }

    #[test]
    fn a_lane_is_stroked_only_where_its_state_arrives() {
        let (own, maybe, lent) = (perm("own", false, None), perm("own", false, None), perm("own", true, None));
        let maybe = Permission { init: "maybe", ..maybe };
        let mut branches = BTreeMap::new();
        // Own after L2, own arriving at L3: stroked. Own after L3, lent
        // arriving at L5 with nothing between: the state changed on an edge
        // the leg doesn't observe, so L3-L5 isn't stroked.
        let per_leg = BTreeMap::from([(Leg::default(), vec![(2, Some(own.clone())), (3, Some(own.clone())), (5, Some(lent.clone())), (6, Some(lent.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new());
        let rows: Vec<(usize, usize, bool)> = lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.state.shared)).collect();
        assert_eq!(rows, vec![(2, 3, false), (5, 6, true)]);
        // Task B: maybe arriving at L5 from own with nothing between is a
        // CFG merge (only a merge makes a place maybe initialized): the
        // leg's run goes on from L3 in the merged state, its first site the
        // merge (`merge`), not stopped in empty space.
        let per_leg = BTreeMap::from([(Leg::default(), vec![(2, Some(own.clone())), (3, Some(own.clone())), (5, Some(maybe.clone())), (6, Some(maybe.clone()))])]);
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new());
        let rows: Vec<(usize, usize, &str)> = lanes[&Leg::default()].spans.iter().map(|s| (s.from, s.to, s.state.init)).collect();
        assert_eq!(rows, vec![(2, 3, "own"), (3, 6, "maybe")]);
        assert!(lanes[&Leg::default()].spans[1].sites.rules.contains(&"merge"));
    }

    #[test]
    fn a_dividing_branch_has_a_lane_per_arm_and_its_rows_are_theirs() {
        let own = perm("own", false, None);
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
        let lanes = lane_plan(&observed(per_leg), &joins, &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new());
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
        let lanes = lane_plan(&observed(per_leg), &BTreeMap::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &BTreeSet::new(), &mut branches, &[], &BTreeMap::new(), &BTreeMap::new(), &[], &BTreeSet::new(), &BTreeSet::new(), &BTreeMap::new());
        assert_eq!(lanes[&Leg(vec![(BranchId(7), 0)])].spans.iter().map(|s| (s.from, s.to)).collect::<Vec<_>>(), vec![(3, 4)]);
    }

    #[test]
    fn a_gap_between_equal_states_is_filled() {
        let mut points = vec![(1, Some("own")), (2, None), (3, None), (4, Some("own")), (5, None), (6, Some("moved")), (7, None), (8, Some("moved"))];
        fill_unobserved(&mut points, |s| *s == "own", &[]);
        assert_eq!(points, vec![(1, Some("own")), (2, Some("own")), (3, Some("own")), (4, Some("own")), (5, None), (6, Some("moved")), (7, None), (8, Some("moved"))]);
        // A row that never runs stays a gap.
        let mut points = vec![(1, Some("own")), (2, None), (3, Some("own"))];
        fill_unobserved(&mut points, |s| *s == "own", &[2]);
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
