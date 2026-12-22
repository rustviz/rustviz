//! Structured `data-rv-*` attributes on every hoverable element of a
//! figure, so a client (telemetry, a replay viewer) can say which
//! element a learner hovered without parsing the tooltip's English,
//! which changes between versions. They change no pixels and no
//! tooltip. The vocabulary is documented in
//! `rustviz-plugin/docs/element-ids.md`; keep the two in sync.
//!
//! The timeline panel's renderers describe each element by an `Rv`: its
//! kind, events or state, ends, the *visual rows* it sits on, and what it
//! stands for (`Identity`), all typed. `Drawing::slot` keeps the `Rv` and
//! puts a slot into the element's text. `finalize` then runs once over the
//! finished timeline SVG: it prints each slot's attributes (rows as the
//! line numbers the code panel shows, a `data-rv-id`, unique) and hands
//! over the page's marks as a typed list (`facts::marks`). No attribute is
//! ever read back from the SVG here. The code panel writes its attributes
//! directly (`code_line_attrs`).

use crate::expr_visitor_utils::display_text;
use crate::facts::effects::EffectId;
use crate::facts::draw_model::{sites::{effect_token, SiteId}, BodyModel, Leg, SpanSites};
use crate::facts::marks::{self, End, LineState as Shown, Mark, MarkKind, Marks, Shows, Without};
use crate::facts::PlaceId;
use crate::svg_generator::data::{AltRuntime, LineState, ResourceAccessPoint, ResourceTy, State};
use crate::row_space::{ModelRow, SvgRow, SvgRows};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};

/// Element kinds (`data-rv-kind`).
pub const HEADER: &str = "header";
pub const DOT: &str = "dot";
pub const CALL: &str = "call";
pub const FN: &str = "fn";
pub const ARROW: &str = "arrow";
pub const LINE: &str = "line";
pub const BRANCH_LINE: &str = "branch_line";
pub const STOP_BAR: &str = "stop_bar";
pub const BRACKET: &str = "bracket";
pub const CODE_LINE: &str = "code_line";
pub const STATIC: &str = "note";
pub const FRAME: &str = "closure_frame";

/// One end of an element's mark: what stands there, the name the figure
/// shows for it, and where another column has that name too, one that is
/// this column's alone (`RenderCtx::column_ids`).
#[derive(Clone, Debug)]
struct Party {
    what: Stands,
    name: String,
    unique: Option<String>,
}

impl Party {
    /// The name in the element's id.
    fn key(&self) -> &str { self.unique.as_deref().unwrap_or(&self.name) }

    /// The name shown, where the id has another.
    fn label(&self) -> Option<&str> { self.unique.is_some().then_some(&*self.name) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stands {
    Column(u64),
    Function,
    Caller,
    /// A returned value without a column.
    Returned,
    /// A value without a column.
    Unnamed,
    Static,
    Frame,
}

/// The structured description of one hoverable SVG node.
#[derive(Clone, Debug, Default)]
pub struct Rv {
    kind: &'static str,
    events: Vec<&'static str>,
    state: Option<State>,
    on: Option<Party>,
    to: Option<Party>,
    rows: Option<(usize, usize)>,
    part: Option<&'static str>,
    /// A dot drawn with the drop mark (the column's value is dropped
    /// here).
    drop: bool,
    /// Nodes with the same base id and the same `at` are parts of one
    /// element (a branch segment's lines and its hover polygon), and
    /// share its number when ids are made unique. Without it every node
    /// is an element of its own.
    at: Option<String>,
    /// Task A (single renderer only): what the element stands for.
    identity: Identity,
    leg: Leg,
    /// The element's text already has the identity's attributes.
    apart: bool,
    /// Its mark, where whoever draws it has it already.
    given: Option<Mark>,
}

/// The identity attributes (`data-rv-{name}`) the single renderer writes
/// on its marks: the sites (`{body}:{site}` tokens of the body's site
/// arena), effects (`draw_model::sites::effect_token`) and loans
/// (borrowck indices) a mark stands for, a stroke's or arrow's endpoint
/// sites, the source of a clause with no site, a stroke's planner rules,
/// and the decision that folds an arrow's transfers. The default renderer
/// writes none.
pub const IDENTITY_ATTRS: [&str; 24] =
    ["site", "effect", "loan", "from-site", "to-site", "origin", "rule", "fold", "stmt", "mark", "body", "claim", "jump", "v2", "shape", "v2-local", "v2-capture", "v2-temp", "v2-call", "v2-return", "v2-static", "v2-stem", "v2-exit-spur", "v2-exit-junction"];

/// Where a clause with no site of its own comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Named(&'static str),
    /// A stroke no site bounds: the planner's rules that placed it.
    UnboundStroke(Vec<&'static str>),
}

/// What a mark stands for in the model: collected while the drawing is
/// planned, from wherever its parts come together.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Identity {
    /// Sites, each with its body (its `DefIndex`).
    pub sites: Vec<(u32, SiteId)>,
    pub effects: Vec<EffectId>,
    pub loans: Vec<usize>,
    pub from: Vec<(u32, SiteId)>,
    pub to: Vec<(u32, SiteId)>,
    pub origins: Vec<Origin>,
    pub rules: Vec<&'static str>,
    /// The line goes around code its path doesn't run.
    pub jump: bool,
    /// Attributes that only today's text stage and the contract check read
    /// (`IDENTITY_ATTRS`): their tokens, escaped. The mark list has none
    /// of them.
    also: Vec<(&'static str, Vec<String>)>,
}

fn add<T: PartialEq + Clone>(to: &mut Vec<T>, from: &[T]) {
    for x in from { if !to.contains(x) { to.push(x.clone()); } }
}

impl Identity {
    /// A stroke's identity: the sites its run is drawn from, and the
    /// planner rules that placed it. A stroke no site bounds (an arm's
    /// untouched stretch between rows with no observation of the place)
    /// says so: its origin is its rules.
    pub(crate) fn span(body: u32, sites: &SpanSites) -> Self {
        let unbound = sites.from.is_none() && sites.to.is_none() && sites.through.is_empty();
        Identity {
            from: sites.from.iter().map(|s| (body, *s)).collect(),
            to: sites.to.iter().map(|s| (body, *s)).collect(),
            sites: sites.through.iter().map(|s| (body, *s)).collect(),
            origins: if unbound { vec![Origin::UnboundStroke(sites.rules.clone())] } else { Vec::new() },
            rules: sites.rules.clone(),
            ..Default::default()
        }
    }

    /// One more attribute for today's text stage or the contract check.
    pub(crate) fn also(&mut self, name: &'static str, value: impl std::fmt::Display) {
        debug_assert!(IDENTITY_ATTRS.contains(&name), "{name} is no identity attribute");
        self.push(name, vec![escape(&value.to_string())]);
    }

    pub(crate) fn with(mut self, name: &'static str, value: impl std::fmt::Display) -> Self {
        self.also(name, value);
        self
    }

    /// (`tokens` are escaped.)
    fn push(&mut self, name: &'static str, tokens: Vec<String>) {
        let tokens = tokens.into_iter().filter(|t| !t.is_empty());
        match self.also.iter_mut().find(|(n, _)| *n == name) {
            Some((_, have)) => have.extend(tokens),
            None => self.also.push((name, tokens.collect())),
        }
    }

    /// The mark's contract handle (`contract::MarkHandle`), where one is
    /// recorded.
    pub(crate) fn marked(self, handle: &Option<super::timeline_panel::single::contract::MarkHandle>) -> Self {
        match handle { Some(h) => self.with("mark", h.token()), None => self }
    }

    /// Its effects, as `data-rv-effect` prints them.
    pub(crate) fn effect_tokens(&self) -> String {
        self.effects.iter().map(effect_token).collect::<Vec<_>>().join(" ")
    }

    fn has(&self, name: &str) -> bool { self.also.iter().any(|(n, _)| *n == name) }

    pub(crate) fn without(mut self, name: &str) -> Self {
        self.also.retain(|(n, _)| *n != name);
        self
    }

    /// The segments of its text (`text_claims`).
    pub(crate) fn claims(&mut self, segs: &[super::statement::Seg]) {
        if !segs.is_empty() { self.push("claim", super::text_claims::entries(segs)); }
    }

    /// S5 (`RV3_CONTRACT=1` only): adds statement segments
    /// (`statement::Seg`) to an element's `data-rv-stmt`.
    pub(crate) fn stmts(&mut self, segs: &[super::statement::Seg], contract_enabled: bool) {
        self.claims(segs);
        let add = super::statement::stmt_attr(segs);
        if add.is_empty() || !contract_enabled { return; }
        let have: Vec<String> = self.also.iter().find(|(n, _)| *n == "stmt").map(|(_, t)| t.clone()).unwrap_or_default();
        self.push("stmt", add.split(' ').map(escape).filter(|t| !have.contains(t)).collect());
    }

    /// Task A: one mark's identity from several marks' (a call icon
    /// standing for every call that passes the column there, a joint
    /// between two segments): each part once, in order.
    pub(crate) fn merge(parts: impl IntoIterator<Item = Identity>) -> Self {
        let mut all = Identity::default();
        for p in parts {
            add(&mut all.sites, &p.sites);
            add(&mut all.effects, &p.effects);
            add(&mut all.loans, &p.loans);
            add(&mut all.from, &p.from);
            add(&mut all.to, &p.to);
            add(&mut all.origins, &p.origins);
            add(&mut all.rules, &p.rules);
            all.jump |= p.jump;
            for (name, tokens) in p.also {
                let have = all.also.iter().find(|(n, _)| *n == name).map(|(_, t)| t.clone()).unwrap_or_default();
                all.push(name, tokens.into_iter().filter(|t| !have.contains(t)).collect());
            }
        }
        all
    }

    /// The attribute's value, escaped; empty when there is nothing to say.
    fn value(&self, name: &str) -> String {
        let sites = |s: &[(u32, SiteId)]| s.iter().map(|(b, s)| format!("{b}:{}", s.0)).collect::<Vec<_>>().join(" ");
        match name {
            "site" => sites(&self.sites),
            "from-site" => sites(&self.from),
            "to-site" => sites(&self.to),
            "effect" => escape(&self.effect_tokens()),
            "loan" => self.loans.iter().map(usize::to_string).collect::<Vec<_>>().join(" "),
            "origin" => self.origins.iter().map(|o| match o {
                Origin::Named(o) => (*o).to_owned(),
                Origin::UnboundStroke(rules) => format!("unbound_stroke:{}", rules.join("+")),
            }).collect::<Vec<_>>().join(" "),
            "rule" => self.rules.join(" "),
            "jump" => if self.jump { "true".to_owned() } else { String::new() },
            _ => self.also.iter().find(|(n, _)| *n == name).map(|(_, t)| t.join(" ")).unwrap_or_default(),
        }
    }

    fn attrs(&self, names: &[&str]) -> String {
        names.iter().map(|n| (n, self.value(n))).filter(|(_, v)| !v.is_empty()).map(|(n, v)| format!(" data-rv-{n}=\"{v}\"")).collect()
    }
}

/// What a segment of an arm's column stands for, and the lane it is on.
#[derive(Clone, Debug, Default)]
pub(crate) struct Provenance {
    pub leg: Leg,
    /// The slant into an arm from its fork.
    pub incoming: bool,
    pub identity: Identity,
}

impl Provenance {
    pub(crate) fn lane(leg: &Leg) -> Self {
        Provenance { leg: leg.clone(), ..Default::default() }
    }

    pub(crate) fn of(leg: &Leg, identity: Identity) -> Self {
        Provenance { leg: leg.clone(), incoming: false, identity }
    }

    /// Its attributes, beside the segment's `Rv` (`Rv::apart`).
    pub(crate) fn attrs(&self) -> String {
        let jump = if self.identity.jump { " data-rv-jump=\"true\"" } else { "" };
        let incoming = if self.incoming { " data-rv-incoming=\"true\"" } else { "" };
        format!(" data-rv-leg=\"{}\"{jump}{incoming}{}", self.leg,
            self.identity.attrs(&["from-site", "to-site", "site", "origin", "rule", "mark", "claim", "stmt"]))
    }
}

impl Rv {
    pub fn new(kind: &'static str) -> Self {
        Rv { kind, ..Default::default() }
    }

    pub fn event(mut self, e: &'static str) -> Self {
        self.events.push(e);
        self
    }

    pub fn events(mut self, es: &[&'static str]) -> Self {
        for e in es {
            if !self.events.contains(e) {
                self.events.push(e);
            }
        }
        self
    }

    pub fn state(mut self, s: &State) -> Self {
        self.state = Some(s.clone());
        self
    }

    /// What it stands on, by the name the figure shows.
    pub fn on(mut self, what: Stands, name: &str) -> Self {
        self.on = Some(Party { what, name: display_text(name), unique: None });
        self
    }

    /// A column, by the name its header shows.
    pub fn var_for(mut self, hash: u64, name: &str, column_ids: &BTreeMap<u64, String>) -> Self {
        self.on = Some(Party { what: Stands::Column(hash), name: display_text(name), unique: column_ids.get(&hash).cloned() });
        self
    }

    pub fn var_party(mut self, party: &ResourceTy, column_ids: &BTreeMap<u64, String>) -> Self {
        self.on = Some(Party::of(party, column_ids));
        self
    }

    /// Where an arrow points (it is `on` where it starts).
    pub fn to(mut self, what: Stands, name: &str) -> Self {
        self.to = Some(Party { what, name: display_text(name), unique: None });
        self
    }

    pub fn to_for(mut self, hash: u64, name: &str, column_ids: &BTreeMap<u64, String>) -> Self {
        self.to = Some(Party { what: Stands::Column(hash), name: display_text(name), unique: column_ids.get(&hash).cloned() });
        self
    }

    pub fn to_party(mut self, party: &ResourceTy, column_ids: &BTreeMap<u64, String>) -> Self {
        self.to = Some(Party::of(party, column_ids));
        self
    }

    /// The mark it draws, said by whoever planned it.
    pub(crate) fn standing_for(mut self, mark: Option<Mark>) -> Self {
        self.given = mark;
        self
    }

    pub fn row(self, r: usize) -> Self {
        self.rows(r, r)
    }

    pub fn rows(mut self, a: usize, b: usize) -> Self {
        self.rows = Some((a.min(b), a.max(b)));
        self
    }

    pub fn drop(mut self, d: bool) -> Self {
        self.drop = d;
        self
    }

    pub fn part(mut self, p: &'static str) -> Self {
        self.part = Some(p);
        self
    }

    pub fn at(mut self, key: String) -> Self {
        self.at = Some(key);
        self
    }

    /// What it stands for.
    pub(crate) fn identity(mut self, identity: &Identity) -> Self {
        self.identity = identity.clone();
        self
    }

    /// The lane it is on.
    pub(crate) fn leg(mut self, leg: &Leg) -> Self {
        self.leg = leg.clone();
        self
    }

    pub(crate) fn identity_mut(&mut self) -> &mut Identity { &mut self.identity }

    /// What it stands for, printed elsewhere in the element's text
    /// (`Provenance::attrs`).
    pub(crate) fn apart(mut self, p: Provenance) -> Self {
        self.identity = p.identity;
        self.leg = p.leg;
        self.apart = true;
        self
    }

    /// S5 (`RV3_CONTRACT=1` only): what each serialized tooltip line states
    /// (`statement::stmt_attr`), as `data-rv-stmt`, for the contract check.
    /// Nothing without contract recording, so the drawing is unchanged.
    pub fn stmts(mut self, segs: &[super::statement::Seg], contract_enabled: bool) -> Self {
        if self.identity.has("stmt") { self.identity.claims(segs); } else { self.identity.stmts(segs, contract_enabled); }
        self
    }

    /// The label alone, for a connector that stands for nothing.
    pub(crate) fn label_attr(&self) -> String {
        let label = self.on.as_ref().and_then(Party::label);
        label.map(|l| format!(" data-rv-label=\"{}\"", escape(l))).unwrap_or_default()
    }

    fn mark(&self, rows: Option<&SvgRows>, page: &Page<'_>) -> Mark {
        if let Some(mark) = &self.given { return mark.clone(); }
        let i = &self.identity;
        let on = self.on.as_ref().map(|p| p.end(page));
        let to = self.to.as_ref().map(|p| p.end(page));
        let cuts = |s: &[(u32, SiteId)]| s.iter().filter_map(|(b, s)| (page.model)(*b)?.cut(*s)).collect();
        let without = |w: Without, holds: bool| holds.then_some(w);
        Mark {
            kind: match self.kind {
                DOT => MarkKind::Dot,
                CALL => MarkKind::Call,
                FN => MarkKind::Function,
                ARROW => MarkKind::Arrow,
                LINE => MarkKind::Line { beside: false },
                BRANCH_LINE => MarkKind::Line { beside: true },
                STOP_BAR => MarkKind::StopBar,
                BRACKET => MarkKind::Bracket,
                HEADER => MarkKind::Header,
                STATIC => MarkKind::Static,
                FRAME => MarkKind::Frame,
                other => unreachable!("no kind of mark: {other}"),
            },
            body: on.as_ref().and_then(End::column).and_then(|c| c.body)
                .or_else(|| [&i.from, &i.to, &i.sites].into_iter().find_map(|s| s.first()).map(|s| s.0))
                .or_else(|| i.effects.first().map(|e| e.body.def_index()))
                .or_else(|| to.as_ref().and_then(End::column).and_then(|c| c.body)),
            on, to,
            rows: self.rows.zip(rows).map(|((a, b), rows)| (rows.model_row(SvgRow(a)), rows.model_row(SvgRow(b)))),
            events: i.effects.clone(),
            path: marks::Path { arms: self.leg.0.iter().map(|(b, index)| marks::Arm { branch: b.0, index: *index }).collect(), from: cuts(&i.from), on: cuts(&i.sites), to: cuts(&i.to) },
            state: self.state.as_ref().map(shown),
            without: [
                without(Without::ParameterArrives, i.origins.contains(&Origin::Named("argument"))),
                without(Without::FieldReady, self.events.contains(&"field_prepared")),
                without(Without::ScopeEnds, self.events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope"))),
            ].into_iter().flatten().collect(),
        }
    }
}

impl Party {
    fn of(party: &ResourceTy, column_ids: &BTreeMap<u64, String>) -> Self {
        let rap = party.extract_rap();
        Party {
            what: match (rap, party) {
                (Some(rap), _) if rap.is_fn() => Stands::Function,
                (Some(rap), _) => Stands::Column(*rap.hash()),
                (None, ResourceTy::Caller) => Stands::Caller,
                (None, _) => Stands::Unnamed,
            },
            name: display_text(&party_name(party)),
            unique: rap.and_then(|r| column_ids.get(r.hash()).cloned()),
        }
    }

    fn end(&self, page: &Page<'_>) -> End {
        match self.what {
            Stands::Column(hash) => {
                let known = page.columns.get(&hash);
                End::Column(marks::Column { hash, body: known.map(|c| c.0), places: known.map(|c| c.1.clone()).unwrap_or_default(),
                    label: self.name.clone() })
            }
            Stands::Function => End::Function(self.name.clone()),
            Stands::Caller => End::Caller,
            Stands::Returned => End::Returned,
            Stands::Unnamed => End::Unnamed,
            Stands::Static => End::Static(self.name.clone()),
            Stands::Frame => End::Frame(self.name.clone()),
        }
    }
}

/// What a line in this state shows.
fn shown(s: &State) -> Shown {
    let waits = |s: &LineState| matches!(s, LineState::Gray);
    let (shows, waits) = match s {
        State::FullPrivilege { s: LineState::Uninit } => (Shows::NoValue, false),
        State::FullPrivilege { s } => (Shows::All, waits(s)),
        State::PartialPrivilege { s } => (Shows::ReadOnly, waits(s)),
        State::RevokedPrivilege => (Shows::Lent, false),
        State::ManuallyTaken { wrapper } => (Shows::TakenOut {
            lent: matches!(**wrapper, State::RevokedPrivilege), read: matches!(**wrapper, State::PartialPrivilege { .. }) }, false),
    };
    Shown { shows, waits }
}

/// The page's columns (each one's body and places) and its bodies' models,
/// to say in the compiler's terms what a mark stands for.
pub(crate) struct Page<'a> {
    pub columns: &'a BTreeMap<u64, (u32, Vec<PlaceId>)>,
    pub model: &'a dyn Fn(u32) -> Option<&'a BodyModel>,
}

/// The elements described so far. (A pass that only measures describes
/// elements too; `finalize` lists those that are on the page.)
#[derive(Debug, Default)]
pub(crate) struct Drawing(RefCell<Vec<Rv>>);

/// A slot: these two around the index into `Drawing`. Neither can be in an
/// XML text.
const OPEN: char = '\u{1}';
const CLOSE: char = '\u{2}';
/// The longest base of an id; the suffixes keep it within 128.
const BASE_MAX: usize = 112;

impl Drawing {
    /// Keeps the description; the slot goes where the element's attributes
    /// belong.
    pub(crate) fn slot(&self, rv: Rv) -> String {
        let mut all = self.0.borrow_mut();
        all.push(rv);
        format!("{OPEN}{}{CLOSE}", all.len() - 1)
    }
}

/// XML-escapes an attribute value.
pub(super) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

pub const MOVE: &str = "move";

/// A note on a transfer belonging to an exit the runtime skips.
pub const SKIPPED_EXIT: &str = "skipped_exit";

/// `data-rv-event` of an arrow, call icon or function logo: the
/// `ExternalEvent` variant, in snake_case.
pub fn given_arrow_event_name(e: &crate::svg_generator::data::GivenArrow) -> &'static str {
    use crate::svg_generator::data::GivenArrow;
    match e {
        GivenArrow::Move { break_alt, .. } | GivenArrow::Copy { break_alt, .. }
        | GivenArrow::StaticBorrow { break_alt, .. } | GivenArrow::MutableBorrow { break_alt, .. }
            if break_alt.as_ref().is_some_and(|alt| alt.runtime == AltRuntime::Skipped) => SKIPPED_EXIT,
        GivenArrow::InitParam { .. } => "init_ref_param",
        GivenArrow::Copy { .. } => "copy",
        GivenArrow::Move { .. } => MOVE,
        GivenArrow::StaticBorrow { .. } => "static_borrow",
        GivenArrow::MutableBorrow { .. } => "mutable_borrow",
        GivenArrow::StaticDie { .. } => "static_die",
        GivenArrow::MutableDie { .. } => "mutable_die",
        GivenArrow::PassByStaticReference { .. } => "pass_by_static_reference",
        GivenArrow::PassByMutableReference { .. } => "pass_by_mutable_reference",
    }
}

/// `data-rv-state` of a column segment: the `State` variant in
/// snake_case, then `_gray` (a conditional's arm that isn't the one
/// running on these rows, drawn dashed) or `_uninit` (no value yet).
pub fn state_name(s: &State) -> String {
    let (name, ls) = match s {
        State::FullPrivilege { s } => ("full_privilege", Some(s)),
        State::PartialPrivilege { s } => ("partial_privilege", Some(s)),
        State::RevokedPrivilege => ("revoked_privilege", None),
        State::ManuallyTaken { wrapper } => return match wrapper.as_ref() {
            State::PartialPrivilege { .. } => "manually_taken_shared",
            State::RevokedPrivilege => "manually_taken_mut",
            _ => "manually_taken",
        }.to_owned(),
    };
    match ls {
        Some(LineState::Gray) => format!("{}_gray", name),
        Some(LineState::Uninit) => format!("{}_uninit", name),
        Some(LineState::Full) | None => name.to_owned(),
    }
}

/// The column an arrow end is drawn on: the variable's name, `caller`
/// for the function's caller, `temp` for a value with no column.
pub fn party_name(r: &ResourceTy) -> String {
    match r {
        ResourceTy::Value(rap) => rap_name(rap),
        ResourceTy::Caller => "caller".to_owned(),
        ResourceTy::Anonymous => "temp".to_owned(),
    }
}

pub fn rap_name(rap: &ResourceAccessPoint) -> String {
    display_text(rap.name())
}

/// The attributes of the code panel's line `line` (as its gutter
/// numbers it).
pub fn code_line_attrs(line: usize) -> String {
    format!(" data-rv-id=\"{}\" data-rv-kind=\"{CODE_LINE}\" data-rv-line=\"{line}\"", code_line_id(line))
}

fn code_line_id(line: usize) -> String { format!("code:L{line}") }

/// The code panel's marks: its lines, and the words in them.
pub(crate) fn code_marks(code: &crate::annotated_source_gen::words::CodeLines, rows: &SvgRows, page: &Page<'_>, marks: &mut Marks) {
    let printed = rows.printed();
    for (&row, line) in &code.0 {
        let Some(number) = printed.get(&row) else { continue };
        let mark = |kind, on: Option<End>| Mark { kind, body: on.as_ref().and_then(End::column).and_then(|c| c.body), on, to: None,
            rows: Some((ModelRow(row), ModelRow(row))), events: Vec::new(), path: Default::default(), state: None, without: Vec::new() };
        marks.elements.push((code_line_id(*number), marks.list.len()));
        marks.list.push(mark(MarkKind::CodeLine, None));
        for w in &line.words {
            let text = line.text[w.from..w.to].to_owned();
            let on = if w.function { Some(End::Function(text)) } else {
                page.columns.get(&w.hash).map(|(body, places)| End::Column(marks::Column { hash: w.hash, body: Some(*body), places: places.clone(), label: text }))
            };
            marks.list.push(mark(MarkKind::CodeWord { from: w.from, to: w.to }, on));
        }
    }
}

/// Prints each slot's attributes (`Drawing::slot`), and lists the marks.
/// `rows` gives the line the code panel numbers each SVG
/// row with (for a row it adds, the nearest numbered row's: blank rows
/// around a conditional or before a function, rows arrows are stacked
/// on); a figure with no numbered row gets no line numbers.
///
/// Each element gets `data-rv-id`:
///
///   * `hdr:<var>` for a column header;
///   * else `<var>[><to>]@L<line>[-<end>]:<kind>[:<detail>]`, the detail
///     being the events joined by `+`, or the state.
///
/// When several elements would get the same id, the second gets `#2`
/// appended, the third `#3`, in document order (so the same program
/// gives the same ids every time). A node that is part of an element
/// (`data-rv-part`) gets `/<part>` after that.
pub(crate) fn finalize(svg: &str, drawing: &Drawing, rows: Option<&SvgRows>, page: &Page<'_>) -> (String, Marks) {
    let drawing = drawing.0.borrow();
    let mut out = String::with_capacity(svg.len() + svg.len() / 2);
    let mut marks = Marks::default();
    let mut rest = svg;
    // base id -> the elements (by `at` key) seen with it, in order, and
    // the mark each one draws.
    let mut seen: HashMap<String, Vec<(Option<String>, usize)>> = HashMap::new();
    while let Some(i) = rest.find(OPEN) {
        out.push_str(&rest[..i]);
        let slot = rest[i + 1..].split_once(CLOSE).and_then(|(n, after)| Some((drawing.get(n.parse::<usize>().ok()?)?, after)));
        let Some((rv, after)) = slot else { rest = &rest[i + 1..]; continue };
        rest = after;
        let kind = rv.kind;
        let var = rv.on.as_ref().map(|p| escape(p.key()));
        let to = rv.to.as_ref().map(|p| escape(p.key()));
        let events = rv.events.join(" ");
        let state = rv.state.as_ref().map(state_name);
        let lines = rv.rows.zip(rows).map(|((a, b), rows)| (rows.panel_line(SvgRow(a)).0, rows.panel_line(SvgRow(b)).0));
        let detail = if events.is_empty() { state.clone() } else { Some(rv.events.join("+")) };
        let base = if kind == HEADER {
            format!("hdr:{}", var.as_deref().unwrap_or(""))
        } else {
            let mut b = var.clone().unwrap_or_default();
            if let Some(to) = &to {
                b.push('>');
                b.push_str(to);
            }
            if let Some((a, e)) = lines {
                b.push_str(&format!("@L{}", a));
                if e != a {
                    b.push_str(&format!("-{}", e));
                }
            }
            b.push(':');
            b.push_str(kind);
            if let Some(d) = &detail {
                b.push(':');
                b.push_str(d);
            }
            b
        };
        // Ids are tokens: no whitespace, and at most 128 characters with
        // the suffixes below (a dot with many events, a long name).
        let mut base = id_token(&base);
        if base.chars().count() > BASE_MAX {
            base = base.chars().take(BASE_MAX).collect();
            // Not in the middle of an entity (`&lt;`).
            if let Some(amp) = base.rfind('&').filter(|&i| !base[i..].contains(';')) {
                base.truncate(amp);
            }
        }
        let elems = seen.entry(base.clone()).or_default();
        let known = elems.iter().position(|(at, _)| at.is_some() && *at == rv.at);
        let n = known.unwrap_or_else(|| {
            elems.push((rv.at.clone(), marks.list.len()));
            marks.list.push(rv.mark(rows, page));
            elems.len() - 1
        });
        let mut id = base;
        if n > 0 {
            id.push_str(&format!("#{}", n + 1));
        }
        if let Some(p) = rv.part {
            id.push('/');
            id.push_str(p);
        }
        out.push_str(&format!(" data-rv-id=\"{}\" data-rv-kind=\"{}\"", id, kind));
        let label = |p: &Option<Party>| p.as_ref().and_then(Party::label).map(escape);
        for (name, value) in [("event", (!events.is_empty()).then_some(events)), ("state", state), ("var", var), ("to", to),
            ("label", label(&rv.on)), ("to-label", label(&rv.to))] {
            if let Some(v) = value {
                out.push_str(&format!(" data-rv-{}=\"{}\"", name, v));
            }
        }
        if let Some((a, e)) = lines {
            out.push_str(&format!(" data-rv-line=\"{}\"", a));
            if e != a {
                out.push_str(&format!(" data-rv-line-end=\"{}\"", e));
            }
        }
        if let Some(p) = rv.part { out.push_str(&format!(" data-rv-part=\"{p}\"")); }
        if rv.drop { out.push_str(" data-rv-drop=\"true\""); }
        if !rv.apart { out.push_str(&rv.identity.attrs(&IDENTITY_ATTRS)); }
        marks.elements.push((unescape(&id), elems[n].1));
    }
    out.push_str(rest);
    (out, marks)
}

/// An id as a reader of the page has it (`escape` undone).
fn unescape(s: &str) -> String {
    s.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&")
}

/// Occurrences added after `finalize` use the same token spelling as
/// the original drawing. Display names keep their spaces.
pub(crate) fn id_token(name: &str) -> String {
    name.replace(char::is_whitespace, "_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row_space::{ModelRow, PanelLine};

    fn test_rows(lines: &[Option<usize>]) -> Option<SvgRows> {
        SvgRows::new(lines.iter().map(|l| l.map(|l| (ModelRow(l), PanelLine(l)))).collect())
    }

    fn page() -> Page<'static> {
        static NONE: BTreeMap<u64, (u32, Vec<PlaceId>)> = BTreeMap::new();
        Page { columns: &NONE, model: &|_| None }
    }

    #[test]
    fn ids_are_built_and_made_unique() {
        let rows = test_rows(&[None, Some(1), Some(2), None, Some(3)]);
        let d = Drawing::default();
        let svg = format!(
            "<circle{}/><circle{}/><g{}/><line{}/><polygon{}/><polygon{}/><text{}/>",
            d.slot(Rv::new(DOT).event("move").on(Stands::Column(1), "s").row(2)),
            d.slot(Rv::new(DOT).event("move").on(Stands::Column(1), "s").row(2)),
            d.slot(Rv::new(ARROW).event("move").on(Stands::Column(1), "s").to(Stands::Column(2), "t<u>").row(3)),
            d.slot(Rv::new(BRANCH_LINE).state(&State::FullPrivilege { s: LineState::Gray }).on(Stands::Column(1), "s").rows(1, 4).part("line").at("a".into())),
            d.slot(Rv::new(BRANCH_LINE).state(&State::FullPrivilege { s: LineState::Gray }).on(Stands::Column(1), "s").rows(1, 4).at("a".into())),
            d.slot(Rv::new(BRANCH_LINE).state(&State::FullPrivilege { s: LineState::Gray }).on(Stands::Column(1), "s").rows(1, 4).at("b".into())),
            d.slot(Rv::new(HEADER).on(Stands::Column(1), "s")),
        );
        let out = finalize(&svg, &d, rows.as_ref(), &page()).0;
        let ids: Vec<&str> = out.split("data-rv-id=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
        assert_eq!(ids, [
            "s@L2:dot:move",
            "s@L2:dot:move#2",
            "s>t&lt;u&gt;@L2:arrow:move",
            "s@L1-3:branch_line:full_privilege_gray/line",
            "s@L1-3:branch_line:full_privilege_gray",
            "s@L1-3:branch_line:full_privilege_gray#2",
            "hdr:s",
        ]);
        assert!(out.contains(" data-rv-line=\"1\" data-rv-line-end=\"3\" data-rv-part=\"line\""));
        assert!(!out.contains("data-rv-row") && !out.contains("data-rv-at"));
    }

    /// The list has a mark once, however many elements draw it, and only
    /// what is on the page.
    #[test]
    fn the_list_is_what_the_page_shows() {
        let rows = test_rows(&[None, Some(1), Some(2)]);
        let d = Drawing::default();
        let columns = BTreeMap::from([(7, (3, vec![PlaceId { local: rustc_middle::mir::Local::from_usize(2), projection: Vec::new() }]))]);
        let page = Page { columns: &columns, model: &|_| None };
        let names = BTreeMap::from([(7, "s@b3_p0".to_owned())]);
        let line = |part| {
            let rv = Rv::new(BRANCH_LINE).state(&State::PartialPrivilege { s: LineState::Gray }).var_for(7, "s", &names).rows(1, 2).at("a".into());
            if let Some(part) = part { rv.part(part) } else { rv }
        };
        let _measured = d.slot(Rv::new(DOT).var_for(7, "s", &names).row(1));
        let svg = format!("<line{}/><line{}/><polygon{}/><g{}/>", d.slot(line(Some("side1"))), d.slot(line(Some("side2"))), d.slot(line(None)),
            d.slot(Rv::new(ARROW).event("move").var_for(7, "s", &names).to(Stands::Caller, "caller").row(2)));
        let (out, marks) = finalize(&svg, &d, rows.as_ref(), &page);
        assert!(!out.contains(OPEN) && !out.contains(CLOSE));
        assert_eq!(marks.elements.iter().map(|(id, m)| (id.as_str(), *m)).collect::<Vec<_>>(), [
            ("s@b3_p0@L1-2:branch_line:partial_privilege_gray/side1", 0),
            ("s@b3_p0@L1-2:branch_line:partial_privilege_gray/side2", 0),
            ("s@b3_p0@L1-2:branch_line:partial_privilege_gray", 0),
            ("s@b3_p0>caller@L2:arrow:move", 1),
        ]);
        let [l, a] = &marks.list[..] else { panic!("{:?}", marks.list) };
        assert_eq!((l.kind, l.state), (MarkKind::Line { beside: true }, Some(Shown { shows: Shows::ReadOnly, waits: true })));
        let column = l.column().unwrap();
        assert_eq!((column.label.as_str(), &column.places, l.body), ("s", &columns[&7].1, Some(3)));
        assert_eq!((a.column().map(|c| c.hash), &a.to), (Some(7), &Some(End::Caller)));
    }

    #[test]
    fn long_ids_are_cut_and_stay_unique() {
        let rows = test_rows(&[None, Some(1)]);
        let many = ["static_lend", "static_reacquire", "mutable_lend", "mutable_reacquire",
                    "owner_drop_at_reassign", "acquire", "pass_by_mutable_reference"];
        let d = Drawing::default();
        let dot = || d.slot(Rv::new(DOT).events(&many).on(Stands::Column(1), "a very_long_name<T>").row(1));
        let out = finalize(&format!("<circle{}/><circle{}/>", dot(), dot()), &d, rows.as_ref(), &page()).0;
        let ids: Vec<&str> = out.split("data-rv-id=\"").skip(1).map(|s| s.split('"').next().unwrap()).collect();
        assert_eq!(ids.len(), 2);
        assert_ne!(ids[0], ids[1]);
        for id in &ids {
            assert!(id.chars().count() <= 128 && !id.contains(' '), "{:?}", id);
        }
        assert!(ids[0].starts_with("a_very_long_name&lt;T&gt;@L1:dot:static_lend+"));
        // The full list is still in data-rv-event.
        assert!(out.contains(&format!("data-rv-event=\"{}\"", many.join(" "))));
    }
}
