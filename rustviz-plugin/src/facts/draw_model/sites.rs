//! Task A of the geometry redesign (`codexfix-cx-rv3-georev`): the
//! body-owned site arena.
//!
//! The drawing projection used to reduce every MIR observation of a place
//! to `(row, permission)` pairs, with the observation's MIR location in a
//! parallel array, before anything downstream (`lane_plan`, the renderer's
//! `(lane, row)` dot map, arrow endpoints) could see which observation, edge
//! or phase a mark stood for. This module keeps that identity: every
//! observation the model consumes is a `Site` in one arena per body, keyed
//! by compiler identities (the `LegMap` sample and its `SegmentPoint`, the
//! effect's `EffectId`, the terminal or branch it sits on), never by a name
//! or a source row. A source row is only a site's `preferred_row`, a layout
//! preference.
//!
//! Task A changed no drawing. Task B2's planner (`lane_plan`) builds each
//! lane from runs between these sites, one value-flow edge each. What the
//! model derives rather than observes (a sample's input carried to its
//! row, a filled hole, a loop exit's state) is a `SiteOrigin::Derived`
//! site that names the rule and the observation it copies.
//! `FlowEdge::proven` says which edges the compiler establishes (an
//! instruction's input to its output, or two observations of the same MIR
//! point) and which are only the leg's row-order adjacency.
//!
//! The renderer writes the ids on every mark it paints
//! (`data-rv-site`, `data-rv-effect`, `data-rv-loan`, `data-rv-from-site`,
//! `data-rv-to-site`), and `RV3_SITE_DUMP=1` prints each body's arena as
//! JSON on stderr, so a checker binds a mark to its exact sites, effects
//! and loans. See `rustviz-plugin/docs/element-ids.md`.

use crate::facts::draw_model::{BranchId, Leg};
use super::{ArmId, CellRef, EffectId, EffectSlot};
use crate::facts::flow::DefKind;
use crate::facts::{SegmentPoint, PlaceId, SourceArm};
use rustc_middle::mir::Location;
use serde::Serialize;
use rustc_data_structures::fx::FxHashMap;
use std::collections::{hash_map::Entry, BTreeMap};

/// A site: an index into its body's arena (`SiteArena::sites`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct SiteId(pub u32);

/// An edge between two sites of one place (`SiteArena::edges`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub struct EdgeId(pub u32);

/// A registered place (`SiteArena::places`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub(crate) struct PlaceIx(pub u32);

/// An interned route (`SiteArena::routes`): the CFG leg a site is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub(crate) struct RouteId(pub u32);

/// A fact effect of the body, by its index in `BodyModel::effect_ids`
/// (one per fact `Ev`, shared by every place the fact acts on).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub(crate) struct EffectIx(pub u32);

/// A place the model draws, by its compiler identity: the MIR locals it
/// stands for and, for a compiler temporary without a binding, its typed
/// place. `typed` contains the MIR places before interning; `label` is only the column's
/// display name, never compared.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct DrawPlace {
    pub locals: Vec<usize>,
    pub synthetic: Option<PlaceId>,
    pub typed: Vec<PlaceId>,
    pub label: String,
}

impl DrawPlace {
    fn key(&self) -> Vec<PlaceId> {
        self.typed.clone()
    }
}

/// A reaching definition of a site's place (`Flow`'s fixed point).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct DefinitionId {
    #[serde(serialize_with = "location")]
    pub at: Location,
    #[serde(serialize_with = "def_kind")]
    pub kind: DefKind,
}

/// The value a site observes: its place and the definitions that supply
/// it there. Moving a value out and assigning a new one of the same
/// permission gives two sites with different definitions.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct ValueId {
    pub place: PlaceIx,
    pub definitions: Result<Vec<DefinitionId>, &'static str>,
}

/// Where in an instruction's execution a site observes its place (an
/// effect between them is a `SiteOrigin::Effect` site; `Edge` is a sample
/// read on a CFG edge, whose input and output are the same point).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub(crate) enum Phase { Input, Output, Edge }

/// What a site is, by compiler identity.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
pub(crate) enum SiteOrigin {
    /// A `LegMap` sample's input or output point.
    Mir {
        sample: usize,
        #[serde(serialize_with = "ser_point")]
        point: SegmentPoint,
        phase: Phase,
    },
    /// One fact effect at a sample, between its input and output.
    Effect {
        sample: usize,
        effect: EffectIx,
    },
    /// A path's end (`LegMap::terminals`).
    Terminal {
        terminal: usize,
        #[serde(serialize_with = "ser_point")]
        point: SegmentPoint,
    },
    /// A branch's fork or join, a loop's exit or closing brace, a seam
    /// where paths merge: the branch (`branch_key`), the boundary's
    /// structure, and the MIR point it is read at, when it has one.
    Control {
        branch: Option<BranchId>,
        role: &'static str,
        #[serde(serialize_with = "ser_opt_point")]
        point: Option<SegmentPoint>,
    },
    /// A MIR point the model observes that is no `LegMap` sample: a break
    /// target, a loop's head, a row only the borrow checker reaches.
    Point {
        #[serde(serialize_with = "ser_point")]
        point: SegmentPoint,
        why: &'static str,
    },
    /// A boundary with no `LegMap` sample (a parameter's value on entry, a
    /// scope end at the function's exit, a call that never returns, a
    /// cleanup shown on its scope's rows): the fact effect it stands for,
    /// when there is one.
    Structural { what: &'static str, effect: Option<EffectIx> },
    /// An observation the model derives from another (`of`): a sample's
    /// input carried to the row it arrives on, a hole filled from a
    /// neighbour, a loop exit's state, a path's end. Not a compiler
    /// observation (task B2's runs connect them by their edges).
    Derived { rule: &'static str, of: Option<SiteId> },
}

/// One observation of one place.
#[derive(Clone, Debug, Serialize)]
pub(crate) struct Site {
    pub id: SiteId,
    pub place: PlaceIx,
    pub value: Option<Box<ValueId>>,
    pub origin: SiteOrigin,
    pub route: RouteId,
    pub effects: Box<[EffectIx]>,
    #[serde(flatten)]
    cells: SiteCells,
    /// A layout preference, never identity.
    pub preferred_row: u32,
}

/// The cells a site sees before and after. (A function has a site for each
/// column at each point: most see the cell of their own point or none.)
#[derive(Clone, Debug, Serialize)]
enum SiteCells {
    /// The one at the site's own point, if it is there.
    Own(bool),
    Other(Box<(Option<CellRef>, Option<CellRef>)>),
}
impl Site {
    fn cell(&self) -> Option<CellRef> { if let SiteOrigin::Mir { point, .. } = self.origin { Some(CellRef::Point(point)) } else { None } }
    pub fn before(&self) -> Option<CellRef> { match &self.cells { SiteCells::Own(there) => self.cell().filter(|_| *there), SiteCells::Other(c) => c.0 } }
    pub fn after(&self) -> Option<CellRef> { match &self.cells { SiteCells::Own(there) => self.cell().filter(|_| *there), SiteCells::Other(c) => c.1 } }
}
impl SiteCells {
    fn new(origin: &SiteOrigin, before: Option<CellRef>, after: Option<CellRef>) -> Self {
        let own = |c: &Option<CellRef>| matches!((c, origin), (Some(CellRef::Point(p)), SiteOrigin::Mir { point, .. }) if p == point);
        if before.is_none() && after.is_none() { SiteCells::Own(false) }
        else if own(&before) && own(&after) { SiteCells::Own(true) }
        else { SiteCells::Other(Box::new((before, after))) }
    }
}

/// How two sites of one place are connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum FlowRole {
    /// Within one instruction: its input, its effects in MIR order, its
    /// output.
    Within,
    /// The next observation of the place on the same drawn leg, in the
    /// planner's row order.
    Sequence,
    /// A derived observation from the site it copies.
    Derived,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct FlowEdge {
    pub id: EdgeId,
    pub from: SiteId,
    pub to: SiteId,
    pub role: FlowRole,
    /// The compiler establishes the connection (one instruction, or the
    /// same MIR point observed twice); otherwise it is only the planner's
    /// adjacency, which task B must prove or report.
    pub proven: bool,
}

/// A site's route: the raw sampled CFG leg (its arms, outer first) and the
/// leg the drawing canonicalised it to.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct Route {
    pub raw: Vec<ArmId>,
    pub drawn: Leg,
}

/// The body's arena.
#[derive(Clone, Debug, Default, Serialize)]
pub(crate) struct SiteArena {
    /// Provenance for the claim reader only. The arena's public contract
    /// and ordinals stay independent of whether claims are requested.
    #[serde(skip)]
    pub exits: BTreeMap<(rustc_middle::mir::Local, usize), Vec<Location>>,
    #[serde(skip)]
    pub arm_edges: BTreeMap<(BranchId, usize), Vec<(Location, Location)>>,
    #[serde(skip)]
    pub arrivals: BTreeMap<SiteId, SiteId>,
    /// Filling an unobserved cell copies a state but keeps the
    /// destination observation's own compiler point.
    #[serde(skip)]
    pub fill_homes: BTreeMap<SiteId, SiteId>,
    #[serde(skip)]
    pub exit_inputs: BTreeMap<SiteId, SiteId>,
    pub places: Vec<DrawPlace>,
    pub sites: Vec<Site>,
    pub edges: Vec<FlowEdge>,
    pub routes: Vec<Route>,
    #[serde(skip)]
    place_index: BTreeMap<Vec<PlaceId>, PlaceIx>,
    #[serde(skip)]
    sample_routes: FxHashMap<usize, (Leg, RouteId)>,
    #[serde(skip)]
    route_index: BTreeMap<Route, RouteId>,
    #[serde(skip)]
    site_index: FxHashMap<(PlaceIx, SiteOrigin, RouteId, usize), SiteId>,
    /// Per place, each sample's own two sites: its input (or edge) and its
    /// output. (`u32::MAX`: none yet.)
    #[serde(skip)]
    sample_sites: Vec<Vec<[u32; 2]>>,
    /// Whether anybody reads how the sites are connected and which values
    /// they see: the claims and the contract do, the page doesn't.
    #[serde(skip)]
    pub proof: bool,
    #[serde(skip)]
    edge_index: BTreeMap<(SiteId, SiteId, FlowRole), EdgeId>,
    /// Each place's sites, in arena order (`of_place`).
    #[serde(skip)]
    place_sites: BTreeMap<PlaceIx, Vec<SiteId>>,
}

impl SiteArena {
    /// The place's index, registering it the first time.
    pub(crate) fn place(&mut self, place: DrawPlace) -> PlaceIx {
        let key = place.key();
        if let Some(&ix) = self.place_index.get(&key) { return ix; }
        let ix = PlaceIx(self.places.len() as u32);
        self.places.push(place);
        self.place_index.insert(key, ix);
        ix
    }

    pub(crate) fn route(&mut self, raw: Vec<ArmId>, drawn: &Leg) -> RouteId {
        let route = Route { raw, drawn: drawn.to_owned() };
        if let Some(&id) = self.route_index.get(&route) { return id; }
        let id = RouteId(self.routes.len() as u32);
        self.routes.push(route.clone());
        self.route_index.insert(route, id);
        id
    }

    /// The route of a sample on this drawn leg: nearly every place asks for
    /// the same.
    pub(crate) fn route_of(&mut self, sample: usize, raw: &[SourceArm], drawn: &Leg) -> RouteId {
        if let Some((_, id)) = self.sample_routes.get(&sample).filter(|(leg, _)| leg == drawn) { return *id; }
        let id = self.route(raw.iter().map(super::arm_id).collect(), drawn);
        self.sample_routes.insert(sample, (drawn.clone(), id));
        id
    }

    /// The place's site with this origin at this row, creating it the
    /// first time (one observation is one site, however many consumers
    /// ask for it).
    #[expect(clippy::too_many_arguments, reason = "a site's fields")]
    pub(crate) fn site(&mut self, place: PlaceIx, origin: SiteOrigin, route: RouteId, row: usize,
        before: Option<CellRef>, after: Option<CellRef>, effects: Vec<EffectIx>) -> SiteId {
        crate::work::work(crate::work::Work::Site, 1);
        // (A compiler observation is one site whatever row or route asks
        // for it; a control, structural or derived site is the route's and
        // the row's.)
        let key = match origin {
            SiteOrigin::Mir { .. } | SiteOrigin::Effect { .. } | SiteOrigin::Terminal { .. } => (place, origin, RouteId(u32::MAX), 0),
            SiteOrigin::Point { .. } | SiteOrigin::Control { .. } => (place, origin, route, 0),
            SiteOrigin::Structural { .. } | SiteOrigin::Derived { .. } => (place, origin, route, row),
        };
        if let SiteOrigin::Mir { sample, phase, .. } = key.1 {
            let all = &mut self.sample_sites;
            if all.len() <= place.0 as usize { all.resize_with(place.0 as usize + 1, Vec::new); }
            let own = &mut all[place.0 as usize];
            if own.len() <= sample { own.resize(sample + 1, [u32::MAX; 2]); }
            let slot = &mut own[sample][usize::from(phase == Phase::Output)];
            if *slot != u32::MAX { return SiteId(*slot); }
            let id = SiteId(self.sites.len() as u32);
            *slot = id.0;
            let cells = SiteCells::new(&key.1, before, after);
            self.sites.push(Site { id, place, value: None, origin: key.1, route, effects: effects.into(), cells, preferred_row: row as u32 });
            self.place_sites.entry(place).or_default().push(id);
            return id;
        }
        let entry = match self.site_index.entry(key) {
            Entry::Occupied(site) => return *site.get(),
            Entry::Vacant(slot) => slot,
        };
        let id = SiteId(self.sites.len() as u32);
        let origin = entry.key().1.clone();
        let cells = SiteCells::new(&origin, before, after);
        self.sites.push(Site { id, place, value: None, origin, route, effects: effects.into(), cells, preferred_row: row as u32 });
        self.place_sites.entry(place).or_default().push(id);
        entry.insert(id);
        id
    }

    /// The place's sites, in arena order (as filtering `sites` by place).
    pub(crate) fn of_place(&self, place: PlaceIx) -> impl Iterator<Item = &Site> + '_ {
        self.place_sites.get(&place).into_iter().flatten().map(|id| &self.sites[id.0 as usize])
    }

    /// A site the planner derives from `of` (`SiteOrigin::Derived`), with
    /// its edge from `of`.
    pub(crate) fn derived(&mut self, place: PlaceIx, rule: &'static str, of: Option<SiteId>, route: RouteId, row: usize) -> SiteId {
        let cells = of.map(|s| (self.sites[s.0 as usize].after(), self.sites[s.0 as usize].after())).unwrap_or((None, None));
        let id = self.site(place, SiteOrigin::Derived { rule, of }, route, row, cells.0, cells.1, Vec::new());
        if let Some(of) = of { self.edge(of, id, FlowRole::Derived, false); }
        id
    }

    pub(crate) fn edge(&mut self, from: SiteId, to: SiteId, role: FlowRole, proven: bool) -> EdgeId {
        if !self.proof { return EdgeId(u32::MAX); }
        *self.edge_index.entry((from, to, role)).or_insert_with(|| {
            let id = EdgeId(self.edges.len() as u32);
            self.edges.push(FlowEdge { id, from, to, role, proven });
            id
        })
    }

    pub(crate) fn get(&self, id: SiteId) -> &Site {
        &self.sites[id.0 as usize]
    }

    /// The MIR point a site observes (`None` for a structural or derived
    /// site, or an effect site, whose point is its effect's occurrence).
    pub(crate) fn point(&self, id: SiteId) -> Option<SegmentPoint> {
        match &self.get(id).origin {
            SiteOrigin::Mir { point, .. } | SiteOrigin::Terminal { point, .. } | SiteOrigin::Point { point, .. } => Some(*point),
            _ => None,
        }
    }

    /// Resolve a site (including `Control` and `Derived` chains) to its
    /// underlying MIR `SegmentPoint`, if any.
    pub(crate) fn resolved_point(&self, mut id: SiteId) -> Option<SegmentPoint> {
        for _ in 0..8 {
            match &self.get(id).origin {
                SiteOrigin::Mir { point, .. }
                | SiteOrigin::Terminal { point, .. }
                | SiteOrigin::Point { point, .. } => return Some(*point),
                SiteOrigin::Control { point: Some(point), .. } => return Some(*point),
                SiteOrigin::Derived { of: Some(of), .. } => id = *of,
                _ => return None,
            }
        }
        None
    }
}

/// S5: an effect as the contract check finds it in the SVG's
/// `data-rv-stmt` and in its census item (`stmt`): its body's def index and
/// its `effect_token`.
pub(crate) fn effect_stmt(id: &EffectId) -> String {
    body_stmt(id.body.def_index(), &effect_token(id))
}

/// S5: a census token of a body with no fact effect (`param:x`, `wild:1`),
/// tagged with that body's def index.
pub(crate) fn body_stmt(def_index: u32, token: &str) -> String {
    format!("{def_index}#{token}")
}

/// S5e: the statement tags of a body that aren't a fact effect's, written on
/// the statements in the final SVG (`data-rv-stmt`, contract mode only) and
/// read by the contract check wherever the drawing put them: a transport's
/// (`transport:<index into BodyModel::transfers>`), a `?` success value's
/// (`try:<effect token>`), a call result's (`result:<index of its arrow's
/// first record in BodyModel::arrow_records>`), a note's
/// (`<note kind>@<panel line>`) and a binding's scope note
/// (`scope:<local>`).
pub(crate) fn transport_stmt(def_index: u32, index: usize) -> String {
    body_stmt(def_index, &format!("transport:{index}"))
}

pub(crate) fn try_stmt(def_index: u32, id: &EffectId) -> String {
    body_stmt(def_index, &format!("try:{}", effect_token(id)))
}

pub(crate) fn result_stmt(def_index: u32, records: &[super::ArrowRecord], arrow: &super::Arrow) -> Option<String> {
    let i = records.iter().position(|r| r.arrow == *arrow)?;
    Some(body_stmt(def_index, &format!("result:{i}")))
}

pub(crate) fn note_stmt(def_index: u32, kind: &str, line: usize) -> String {
    body_stmt(def_index, &format!("{kind}@{line}"))
}

pub(crate) fn scope_stmt(def_index: u32, local: rustc_middle::mir::Local) -> String {
    body_stmt(def_index, &format!("scope:{}", local.as_usize()))
}

/// An `EffectId` as an attribute token, without its body (the mark's
/// column names the body): `{role}@{location}[~{successor}][^{exit}]/{slot}`,
/// e.g. `Move@bb3[4]/_2` or `BorrowEnd@bb5[0]~bb6[0]/loan3`.
pub(crate) fn effect_token(id: &EffectId) -> String {
    let mut s = format!("{:?}@{:?}", id.role, id.occurrence.at);
    if let Some(next) = id.occurrence.successor { s.push_str(&format!("~{next:?}")); }
    if let Some(exit) = id.occurrence.exit { s.push_str(&format!("^{exit:?}")); }
    s.push('/');
    s.push_str(&match &id.slot {
        EffectSlot::Place(p) => place_token(p),
        EffectSlot::Operand(i) => format!("op{i}"),
        EffectSlot::Result => "result".to_owned(),
        EffectSlot::Loan(loan) if loan.origin == "borrowck" => format!("loan{}", loan.loan),
        EffectSlot::Loan(loan) => format!("loan{}:{}", loan.loan, loan.origin),
        EffectSlot::Structural(what) => format!("structural:{what}"),
    });
    token(&s)
}

/// A typed MIR place as a token: `_2`, `_2.0`, `(*_3).1`.
pub(crate) fn place_token(p: &PlaceId) -> String {
    use crate::facts::EndProjection as P;
    let mut s = format!("_{}", p.local.as_usize());
    for elem in &p.projection {
        s = match elem {
            P::Deref => format!("(*{s})"),
            P::Field(i) => format!("{s}.{i}"),
            P::Index(l) => format!("{s}[_{l}]"),
            P::ConstantIndex { offset, from_end, .. } => format!("{s}[{}{offset}]", if *from_end { "-" } else { "" }),
            P::Subslice { from, to, from_end } => format!("{s}[{from}:{}{to}]", if *from_end { "-" } else { "" }),
            P::Downcast(v) => format!("({s}@{v})"),
            P::OpaqueCast(_) | P::UnwrapUnsafeBinder(_) => format!("({s}as)"),
        };
    }
    s
}

impl crate::facts::draw_model::BodyModel {
    /// The point of the graph a site stands at, and its row. A derived site
    /// stands where the one it was derived from does; an effect's site
    /// stands behind the effect, on the edge it took if it took one.
    pub(crate) fn cut(&self, id: SiteId) -> Option<crate::facts::marks::Cut> {
        let row = self.sites.sites.get(id.0 as usize)?.preferred_row as usize;
        let mut id = id;
        for _ in 0..9 {
            let at = match &self.sites.sites.get(id.0 as usize)?.origin {
                SiteOrigin::Mir { point, .. } | SiteOrigin::Terminal { point, .. } | SiteOrigin::Point { point, .. } => *point,
                SiteOrigin::Control { point, .. } => (*point)?,
                SiteOrigin::Effect { effect, .. } | SiteOrigin::Structural { effect: Some(effect), .. } => {
                    let o = &self.effect_ids.get(effect.0 as usize)?.0.occurrence;
                    match o.successor { Some(to) => SegmentPoint::Edge { from: o.at, to }, None => SegmentPoint::After(o.at) }
                }
                SiteOrigin::Derived { of: Some(of), .. } => { id = *of; continue; }
                _ => return None,
            };
            return Some(crate::facts::marks::Cut { at, row });
        }
        None
    }
}

/// No whitespace, quotes or markup in an attribute token.
fn token(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).map(|c| match c { '"' | '<' | '&' => '_', c => c }).collect()
}

fn location<S: serde::Serializer>(at: &Location, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{at:?}"))
}

fn def_kind<S: serde::Serializer>(kind: &DefKind, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{kind:?}"))
}

fn ser_point<S: serde::Serializer>(p: &SegmentPoint, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&format!("{p:?}"))
}

fn ser_opt_point<S: serde::Serializer>(p: &Option<SegmentPoint>, s: S) -> Result<S::Ok, S::Error> {
    match p { Some(p) => s.serialize_str(&format!("{p:?}")), None => s.serialize_none() }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(label: &str) -> DrawPlace {
        DrawPlace { locals: vec![1], synthetic: None,
            typed: vec![PlaceId::local(rustc_middle::mir::Local::from_usize(1))], label: label.to_owned() }
    }

    #[test]
    fn one_observation_is_one_site() {
        let mut arena = SiteArena { proof: true, ..Default::default() };
        let p = arena.place(place("s"));
        assert_eq!(arena.place(place("s")), p);
        let mut field = place("s.0");
        field.typed[0].projection.push(crate::facts::EndProjection::Field(0));
        let q = arena.place(field);
        assert_ne!(p, q);
        let route = arena.route(Vec::new(), &Leg::default());
        let at = SegmentPoint::After(Location::START);
        let origin = SiteOrigin::Mir { sample: 0, point: at, phase: Phase::Output };
        let a = arena.site(p, origin.clone(), route, 3, None, None, Vec::new());
        assert_eq!(arena.site(p, origin.clone(), route, 3, None, None, Vec::new()), a);
        // (Another place's observation of the same point is its own site.)
        assert_ne!(arena.site(q, origin, route, 3, None, None, Vec::new()), a);
        // (Input and output phases of one sample stay apart, even at one point.)
        let input = arena.site(p, SiteOrigin::Mir { sample: 0, point: at, phase: Phase::Input }, route, 3, None, None, Vec::new());
        assert_ne!(input, a);
        let d = arena.derived(p, "arrival", Some(a), route, 2);
        assert!(matches!(arena.get(d).origin, SiteOrigin::Derived { rule: "arrival", of: Some(of) } if of == a));
        assert!(arena.edges.iter().any(|e| e.from == a && e.to == d && !e.proven));
        assert_eq!(arena.point(a), Some(at));
        assert_eq!(arena.point(d), None);
    }

    #[test]
    fn place_identity_is_independent_of_display() {
        let mut arena = SiteArena { proof: true, ..Default::default() };
        let original = arena.place(place("s"));
        assert_eq!(original, arena.place(place("renamed")));
        let mut shadow = place("s");
        shadow.locals = vec![2];
        shadow.typed[0].local = rustc_middle::mir::Local::from_usize(2);
        assert_ne!(original, arena.place(shadow));
        let mut projection = place("s");
        projection.typed[0].projection.push(crate::facts::EndProjection::Deref);
        assert_ne!(original, arena.place(projection));
    }

}
