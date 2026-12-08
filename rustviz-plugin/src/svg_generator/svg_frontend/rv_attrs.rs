//! Structured `data-rv-*` attributes on every hoverable element of a
//! figure, so a client (telemetry, a replay viewer) can say which
//! element a learner hovered without parsing the tooltip's English,
//! which changes between versions. They change no pixels and no
//! tooltip. The vocabulary is documented in
//! `rustviz-plugin/docs/element-ids.md`; keep the two in sync.
//!
//! The timeline panel's renderers write each element's attributes in an
//! internal form (`Rv::attrs`): the kind, events or state, column names,
//! and the *visual rows* the element sits on. `finalize` then runs once
//! over the finished timeline SVG: it maps rows to the line numbers the
//! code panel shows, gives each element its `data-rv-id`, and makes the
//! ids unique. The code panel writes its final attributes directly
//! (`code_line_attrs`).

use crate::expr_visitor_utils::display_text;
use crate::svg_generator::data::{AltRuntime, BreakAlt, Event, ExternalEvent, LineState, MaybeMovedAt, ResourceAccessPoint, ResourceTy, State, VisualizationData};
use crate::row_space::{PanelLine, SvgRow, SvgRows};
use std::collections::{BTreeMap, HashMap};

thread_local! {
    static COLUMN_IDS: std::cell::RefCell<BTreeMap<u64, String>> = const { std::cell::RefCell::new(BTreeMap::new()) };
}

/// Figure-local serialization aliases for distinct columns with the same
/// displayed label. The caller supplies identities from the MIR place arena.
pub(super) struct ColumnIdSession;

impl ColumnIdSession {
    pub(super) fn begin(ids: BTreeMap<u64, String>) -> Self {
        COLUMN_IDS.with(|cell| *cell.borrow_mut() = ids);
        Self
    }
}

impl Drop for ColumnIdSession {
    fn drop(&mut self) { COLUMN_IDS.with(|cell| cell.borrow_mut().clear()); }
}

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
/// A margin note (◆) where no column carries the statement.
pub const NOTE: &str = "note";

/// The structured description of one hoverable SVG node.
#[derive(Clone, Default)]
pub struct Rv {
    kind: &'static str,
    events: Vec<&'static str>,
    state: Option<String>,
    var: Option<String>,
    to: Option<String>,
    label: Option<String>,
    to_label: Option<String>,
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
    /// Task A (single renderer only): the model identities the element
    /// stands for, as ready `data-rv-*` attributes (`IDENTITY_ATTRS`).
    identity: String,
}

/// The identity attributes (`data-rv-{name}`) the single renderer writes
/// on its marks: the sites (`{body}:{site}` tokens of the body's site
/// arena), effects (`draw_model::sites::effect_token`) and loans
/// (borrowck indices) a mark stands for, a stroke's or arrow's endpoint
/// sites, the source of a clause with no site, a stroke's planner rules,
/// and the decision that folds an arrow's transfers. The default renderer
/// writes none.
pub const IDENTITY_ATTRS: [&str; 8] = ["site", "effect", "loan", "from-site", "to-site", "origin", "rule", "fold"];

/// The identity attributes for `Rv::identity`, each written only when it
/// has a value.
pub fn identity_attrs(pairs: &[(&str, String)]) -> String {
    let mut s = String::new();
    for (name, value) in pairs {
        if value.is_empty() { continue; }
        debug_assert!(IDENTITY_ATTRS.contains(name), "{name} is no identity attribute");
        s.push_str(&format!(" data-rv-{name}=\"{}\"", escape(value)));
    }
    s
}

/// Task A: one mark's identity from several marks' `identity_attrs` (a
/// call icon standing for every call that passes the column there, a
/// joint between two segments): each identity attribute's tokens, each
/// once, in order. Other attributes in `parts` are ignored.
pub fn merge_identity<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    let mut merged: Vec<(String, Vec<String>)> = Vec::new();
    for part in parts {
        for chunk in part.split(" data-rv-").skip(1) {
            let Some((name, rest)) = chunk.split_once("=\"") else { continue };
            if !IDENTITY_ATTRS.contains(&name) { continue; }
            let value = rest.strip_suffix('"').unwrap_or(rest);
            let i = merged.iter().position(|(n, _)| n == name).unwrap_or_else(|| { merged.push((name.to_owned(), Vec::new())); merged.len() - 1 });
            for token in value.split(' ').filter(|t| !t.is_empty()) {
                if !merged[i].1.iter().any(|t| t == token) { merged[i].1.push(token.to_owned()); }
            }
        }
    }
    merged.into_iter().map(|(name, tokens)| format!(" data-rv-{name}=\"{}\"", tokens.join(" "))).collect()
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
        self.state = Some(state_name(s));
        self
    }

    /// A column, by the name its header shows.
    pub fn var(mut self, name: &str) -> Self {
        self.var = Some(display_text(name));
        self
    }

    pub fn var_for(mut self, hash: u64, name: &str) -> Self {
        self = self.var(name);
        if let Some(id) = COLUMN_IDS.with(|cell| cell.borrow().get(&hash).cloned()) {
            self.label = self.var.replace(id);
        }
        self
    }

    pub fn var_party(self, party: &ResourceTy) -> Self {
        match party.extract_rap() {
            Some(rap) => self.var_for(*rap.hash(), &party_name(party)),
            None => self.var(&party_name(party)),
        }
    }

    /// Where an arrow points (its `var` is where it starts).
    pub fn to(mut self, name: &str) -> Self {
        self.to = Some(display_text(name));
        self
    }

    pub fn to_for(mut self, hash: u64, name: &str) -> Self {
        self = self.to(name);
        if let Some(id) = COLUMN_IDS.with(|cell| cell.borrow().get(&hash).cloned()) {
            self.to_label = self.to.replace(id);
        }
        self
    }

    pub fn to_party(self, party: &ResourceTy) -> Self {
        match party.extract_rap() {
            Some(rap) => self.to_for(*rap.hash(), &party_name(party)),
            None => self.to(&party_name(party)),
        }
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

    /// Identity attributes (`identity_attrs`), written last.
    pub fn identity(mut self, attrs: &str) -> Self {
        self.identity.push_str(attrs);
        self
    }

    /// The internal attributes, with a leading space, for `finalize`.
    pub fn attrs(&self) -> String {
        let mut s = format!(" data-rv-kind=\"{}\"", self.kind);
        if !self.events.is_empty() {
            s.push_str(&format!(" data-rv-event=\"{}\"", self.events.join(" ")));
        }
        if let Some(st) = &self.state {
            s.push_str(&format!(" data-rv-state=\"{}\"", st));
        }
        if let Some(v) = &self.var {
            s.push_str(&format!(" data-rv-var=\"{}\"", escape(v)));
        }
        if let Some(v) = &self.to {
            s.push_str(&format!(" data-rv-to=\"{}\"", escape(v)));
        }
        if let Some(label) = &self.label { s.push_str(&format!(" data-rv-label=\"{}\"", escape(label))); }
        if let Some(label) = &self.to_label { s.push_str(&format!(" data-rv-to-label=\"{}\"", escape(label))); }
        if let Some((a, b)) = self.rows {
            s.push_str(&format!(" data-rv-row=\"{} {}\"", a, b));
        }
        if let Some(p) = self.part {
            s.push_str(&format!(" data-rv-part=\"{}\"", p));
        }
        if self.drop {
            s.push_str(" data-rv-drop=\"true\"");
        }
        if let Some(k) = &self.at {
            s.push_str(&format!(" data-rv-at=\"{}\"", escape(k)));
        }
        s.push_str(&self.identity);
        s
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

/// `data-rv-event` of an event dot: the `Event` variant, in snake_case.
/// Exhaustive on purpose: a new variant needs a name here (and in
/// `docs/element-ids.md`).
pub fn event_name(e: &Event) -> &'static str {
    match e {
        Event::Move { break_alt: Some(BreakAlt { runtime: AltRuntime::Skipped, .. }), .. }
        | Event::Duplicate { break_alt: Some(BreakAlt { runtime: AltRuntime::Skipped, .. }), .. } => SKIPPED_EXIT,
        Event::Acquire { .. } => "acquire",
        Event::Duplicate { .. } => "duplicate",
        Event::Copy { .. } => "copy",
        Event::Move { .. } => MOVE,
        Event::Branch { .. } => "branch",
        Event::MutableLend { .. } => "mutable_lend",
        Event::MutableBorrow { .. } => "mutable_borrow",
        Event::MutableDie { .. } => "mutable_die",
        Event::MutableReacquire { .. } => "mutable_reacquire",
        Event::StaticLend { .. } => "static_lend",
        Event::StaticBorrow { .. } => "static_borrow",
        Event::StaticDie { .. } => "static_die",
        Event::StaticReacquire { .. } => "static_reacquire",
        Event::RefDie { .. } => "ref_die",
        Event::OwnerGoOutOfScope { .. } => "owner_go_out_of_scope",
        Event::RefGoOutOfScope { .. } => "ref_go_out_of_scope",
        Event::OwnerDropAtReassign { skipped: true, .. } => "skipped_assignment",
        Event::OwnerDropAtReassign { parts: Some(parts), .. } if parts.empty && parts.drops_nothing() => "reassign_empty",
        Event::OwnerDropAtReassign { parts: Some(parts), .. } if parts.drops_nothing() => "reassign_no_drop",
        Event::OwnerDropAtReassign { .. } => "owner_drop_at_reassign",
        Event::ManuallyDropByHand => "manually_drop_by_hand",
        Event::TemporaryDrop { .. } => "temporary_drop",
        Event::LoopIteratorDrop { .. } => "loop_iterator_drop",
        Event::LoopMaybeInit { .. } => "loop_maybe_init",
        Event::LoopExitKept { .. } => "loop_exit_kept",
        Event::LoopExitMove { at: MaybeMovedAt::LoopPartial, .. } => "loop_partial_move",
        Event::LoopExitMove { .. } => "loop_exit_move",
        Event::OwnerDropIfTryReturns { .. } => "owner_drop_if_try_returns",
        Event::OwnerDropUnlessReturned { is_break: true } => "owner_drop_unless_break_value",
        Event::OwnerDropUnlessReturned { .. } => "owner_drop_unless_returned",
        Event::TupleTempDrop { .. } => "tuple_temp_drop",
        Event::OrAltMove { .. } => "or_alt_move",
        Event::OrAltLend { .. } => "or_alt_lend",
        Event::OrAltBorrow { .. } => "or_alt_borrow",
        Event::ChainFailAssign { .. } => "chain_fail_assign",
        Event::ChainFailUse { .. } => "chain_fail_use",
        Event::TiedParamNote { .. } => "tied_param_note",
        Event::ReslicedInPlace { .. } => "resliced_in_place",
        Event::AssignmentJoin { .. } => BRANCH_JOIN,
        Event::DeadElseNote => "dead_else_note",
        Event::PassRestDrop { .. } => "pass_rest_drop",
        Event::LentWithParent { .. } => "lent_with_parent",
        Event::DeadLoanNote { .. } => "dead_loan_note",
        Event::InitRefParam { .. } => "init_ref_param",
        Event::ClosureCall { .. } => "closure_call",
    }
}

/// The join dot of a conditional (`Event::Branch`'s merge point); its
/// split dot is `branch`.
pub const BRANCH_JOIN: &str = "branch_join";

pub const MOVE: &str = "move";

/// An arm note about a value already moved by the conditional's test.
pub const SCRUTINEE_TRANSFER: &str = "scrutinee_transfer";

/// A note on a transfer belonging to an exit the runtime skips.
pub const SKIPPED_EXIT: &str = "skipped_exit";

/// `data-rv-event` of an arrow, call icon or function logo: the
/// `ExternalEvent` variant, in snake_case.
pub fn external_event_name(e: &ExternalEvent) -> &'static str {
    match e {
        ExternalEvent::Move { break_alt, .. } | ExternalEvent::Copy { break_alt, .. }
        | ExternalEvent::StaticBorrow { break_alt, .. } | ExternalEvent::MutableBorrow { break_alt, .. }
            if break_alt.as_ref().is_some_and(|alt| alt.runtime == AltRuntime::Skipped) => SKIPPED_EXIT,
        ExternalEvent::Bind { .. } => "bind",
        ExternalEvent::Copy { .. } => "copy",
        ExternalEvent::Move { .. } => MOVE,
        ExternalEvent::StaticBorrow { .. } => "static_borrow",
        ExternalEvent::MutableBorrow { .. } => "mutable_borrow",
        ExternalEvent::StaticDie { .. } => "static_die",
        ExternalEvent::MutableDie { .. } => "mutable_die",
        ExternalEvent::RefDie { .. } => "ref_die",
        ExternalEvent::PassByStaticReference { .. } => "pass_by_static_reference",
        ExternalEvent::PassByMutableReference { .. } => "pass_by_mutable_reference",
        ExternalEvent::GoOutOfScope { .. } => "go_out_of_scope",
        ExternalEvent::OwnerDropAtReassign { skipped: true, .. } => "skipped_assignment",
        ExternalEvent::OwnerDropAtReassign { parts: Some(parts), .. } if parts.empty && parts.drops_nothing() => "reassign_empty",
        ExternalEvent::OwnerDropAtReassign { parts: Some(parts), .. } if parts.drops_nothing() => "reassign_no_drop",
        ExternalEvent::OwnerDropAtReassign { .. } => "owner_drop_at_reassign",
        ExternalEvent::ManuallyDropByHand { .. } => "manually_drop_by_hand",
        ExternalEvent::TemporaryDrop { .. } => "temporary_drop",
        ExternalEvent::LoopIteratorDrop { .. } => "loop_iterator_drop",
        ExternalEvent::LoopMaybeInit { .. } => "loop_maybe_init",
        ExternalEvent::LoopExitKept { .. } => "loop_exit_kept",
        ExternalEvent::LoopExitMove { at: MaybeMovedAt::LoopPartial, .. } => "loop_partial_move",
        ExternalEvent::LoopExitMove { .. } => "loop_exit_move",
        ExternalEvent::OwnerDropIfTryReturns { .. } => "owner_drop_if_try_returns",
        ExternalEvent::OwnerDropUnlessReturned { is_break: true, .. } => "owner_drop_unless_break_value",
        ExternalEvent::OwnerDropUnlessReturned { .. } => "owner_drop_unless_returned",
        ExternalEvent::TupleTempDrop { .. } => "tuple_temp_drop",
        ExternalEvent::OrAltMove { .. } => "or_alt_move",
        ExternalEvent::OrAltBorrow { .. } => "or_alt_borrow",
        ExternalEvent::ChainFailAssign { .. } => "chain_fail_assign",
        ExternalEvent::ChainFailUse { .. } => "chain_fail_use",
        ExternalEvent::TiedParamNote { .. } => "tied_param_note",
        ExternalEvent::ReslicedInPlace { .. } => "resliced_in_place",
        ExternalEvent::AssignmentJoin { .. } => BRANCH_JOIN,
        ExternalEvent::DeadElseNote { .. } => "dead_else_note",
        ExternalEvent::PassRestDrop { .. } => "pass_rest_drop",
        ExternalEvent::DeadLoanNote { .. } => "dead_loan_note",
        ExternalEvent::InitRefParam { .. } => "init_ref_param",
        ExternalEvent::ClosureCall { .. } => "closure_call",
        ExternalEvent::Branch { .. } => "branch",
    }
}

/// `data-rv-state` of a column segment: the `State` variant in
/// snake_case, then `_gray` (a conditional's arm that isn't the one
/// running on these rows, drawn dashed) or `_uninit` (no value yet).
pub fn state_name(s: &State) -> String {
    let (name, ls) = match s {
        State::OutOfScope => ("out_of_scope", None),
        State::ResourceMoved { .. } => ("resource_moved", None),
        State::FullPrivilege { s } => ("full_privilege", Some(s)),
        State::PartialPrivilege { s } => ("partial_privilege", Some(s)),
        State::RevokedPrivilege { .. } => ("revoked_privilege", None),
        State::ManuallyTaken { wrapper } => return match wrapper.as_ref() {
            State::PartialPrivilege { .. } => "manually_taken_shared",
            State::RevokedPrivilege { .. } => "manually_taken_mut",
            _ => "manually_taken",
        }.to_owned(),
    };
    match ls {
        Some(LineState::ConditionalRemainder) => "conditional_remainder".to_owned(),
        Some(LineState::Gray) => format!("{}_gray", name),
        Some(LineState::Uninit) => format!("{}_uninit", name),
        Some(LineState::ReferenceEnded) => "reference_ended".to_owned(),
        Some(LineState::Full) | None => name.to_owned(),
    }
}

/// The column an arrow end is drawn on: the variable's name, `caller`
/// for the function's caller, `temp` for a value with no column.
pub fn party_name(r: &ResourceTy) -> String {
    match r {
        ResourceTy::Value(rap) | ResourceTy::Deref(rap)
        | ResourceTy::Index(rap, _, _) | ResourceTy::DerefField(rap, _, _, _) => rap_name(rap),
        ResourceTy::Caller => "caller".to_owned(),
        ResourceTy::Anonymous | ResourceTy::Temporary { .. } => "temp".to_owned(),
    }
}

pub fn rap_name(rap: &ResourceAccessPoint) -> String {
    display_text(rap.name())
}

/// The attributes of the code panel's line `line` (as its gutter
/// numbers it).
pub fn code_line_attrs(line: usize) -> String {
    format!(" data-rv-id=\"code:L{line}\" data-rv-kind=\"{CODE_LINE}\" data-rv-line=\"{line}\"")
}

/// Rewrites the internal attributes `Rv::attrs` wrote into the final
/// ones, in place. `rows` gives the line the code panel numbers each SVG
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
pub fn finalize(svg: &str, rows: Option<&SvgRows>) -> String {
    const KEY: &str = " data-rv-kind=\"";
    let mut out = String::with_capacity(svg.len() + svg.len() / 4);
    let mut rest = svg;
    // base id -> the elements (by `at` key) seen with it, in order.
    let mut seen: HashMap<String, Vec<String>> = HashMap::new();
    let mut node = 0usize;
    while let Some(i) = rest.find(KEY) {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        // Parse the run of ` data-rv-NAME="VALUE"` attributes.
        let mut attrs: Vec<(&str, &str)> = Vec::new();
        while let Some(after) = rest.strip_prefix(" data-rv-") {
            let Some(eq) = after.find("=\"") else { break };
            let name = &after[..eq];
            let val_start = &after[eq + 2..];
            let Some(end) = val_start.find('"') else { break };
            attrs.push((name, &val_start[..end]));
            rest = &val_start[end + 1..];
        }
        let get = |n: &str| attrs.iter().find(|(k, _)| *k == n).map(|(_, v)| *v);
        let kind = get("kind").unwrap_or("");
        let lines = get("row").and_then(|r| {
            let mut it = r.split(' ').filter_map(|x| x.parse::<usize>().ok());
            let (a, b) = (it.next()?, it.next()?);
            let rows = rows?;
            Some((rows.panel_line(SvgRow(a)).0, rows.panel_line(SvgRow(b)).0))
        });
        let detail = get("event").map(|e| e.replace(' ', "+")).or_else(|| get("state").map(str::to_owned));
        let base = if kind == HEADER {
            format!("hdr:{}", get("var").unwrap_or(""))
        } else {
            let mut b = get("var").unwrap_or("").to_owned();
            if let Some(to) = get("to") {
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
        let mut base: String = base.chars().map(|c| if c.is_whitespace() { '_' } else { c }).collect();
        if base.chars().count() > BASE_MAX {
            base = base.chars().take(BASE_MAX).collect();
            // Not in the middle of an entity (`&lt;`).
            if let Some(amp) = base.rfind('&').filter(|&i| !base[i..].contains(';')) {
                base.truncate(amp);
            }
        }
        let at = get("at").map(str::to_owned).unwrap_or_else(|| format!("#node{}", node));
        node += 1;
        let elems = seen.entry(base.clone()).or_default();
        let n = match elems.iter().position(|k| *k == at) {
            Some(p) => p + 1,
            None => {
                elems.push(at);
                elems.len()
            }
        };
        let mut id = base;
        if n > 1 {
            id.push_str(&format!("#{}", n));
        }
        if let Some(p) = get("part") {
            id.push('/');
            id.push_str(p);
        }
        out.push_str(&format!(" data-rv-id=\"{}\" data-rv-kind=\"{}\"", id, kind));
        for name in ["event", "state", "var", "to", "label", "to-label"] {
            if let Some(v) = get(name) {
                out.push_str(&format!(" data-rv-{}=\"{}\"", name, v));
            }
        }
        if let Some((a, e)) = lines {
            out.push_str(&format!(" data-rv-line=\"{}\"", a));
            if e != a {
                out.push_str(&format!(" data-rv-line-end=\"{}\"", e));
            }
        }
        for name in ["part", "drop", "cell"].into_iter().chain(IDENTITY_ATTRS) {
            if let Some(v) = get(name) {
                out.push_str(&format!(" data-rv-{}=\"{}\"", name, v));
            }
        }
    }
    out.push_str(rest);
    out
}

/// Report an exact receipt or transfer whose recorded MIR point cannot
/// resolve the pictured place in the table. Ambiguous marks carry no
/// exact link and make no claim under this check.
pub fn fact_boundaries_attr(vd: &VisualizationData, rows: Option<&SvgRows>) -> String {
    fn walk(vd: &VisualizationData, rap: &ResourceAccessPoint, history: &[(usize, Event)],
        rows: Option<&SvgRows>, out: &mut Vec<String>,
    ) {
        let Some(&function) = vd.fn_source_lines.get(rap.hash()) else { return };
        let synthetic = vd.row_layout.synthetic_places.get(rap.hash());
        for (row, event) in history {
            if let Event::Branch { branch_history, .. } = event {
                for arm in branch_history {
                    walk(vd, rap, &arm.e_data, rows, out);
                }
                continue;
            }
            let id = event.get_id();
            let boundary = match event {
                Event::Acquire { .. } | Event::Copy { .. } | Event::StaticBorrow { .. }
                | Event::MutableBorrow { .. } => vd.row_layout.direct_receipts.get(&id)
                    .map(|&point| ("receipt", point,
                        event.boundary_place().and_then(ResourceAccessPoint::scope_local))),
                Event::Move { .. } => vd.row_layout.direct_moves.get(&id)
                    .map(|&(local, point)| ("transfer", point, Some(local))),
                _ => None,
            };
            let Some((kind, point, local)) = boundary else { continue };
            let found = if let Some(place) = synthetic {
                vd.state_table.synthetic_point_cell(function, place, point).is_some()
            } else {
                vd.row_layout.column_places.get(rap.hash()).into_iter().flatten().any(|place|
                    vd.state_table.segment_point_cell(function, place, point)
                        .is_some_and(|cell| local.is_none_or(|local| cell.local == Some(local))))
            };
            if !found {
                if let Some(PanelLine(line)) = rows.map(|rows| rows.panel_line(SvgRow(*row))) {
                    let name = escape(&display_text(rap.name()));
                    out.push(format!("{name}@L{line}:{kind}"));
                }
            }
        }
    }
    let mut missing = Vec::new();
    for timeline in vd.timelines.values().filter(|t| !t.resource_access_point.is_fn()) {
        walk(vd, &timeline.resource_access_point, &timeline.history, rows, &mut missing);
    }
    missing.sort();
    missing.dedup();
    if missing.is_empty() {
        String::new()
    } else {
        format!(" data-rv-fact-boundary=\"{}\"", missing.join(" "))
    }
}

/// Longest `data-rv-id` before the `#n` and `/part` suffixes, so that an
/// id stays within 128 characters (a telemetry event's `element_id`).
/// Longer ones are cut; making ids unique comes after, so a cut id is
/// still unique.
const BASE_MAX: usize = 112;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row_space::ModelRow;

    fn test_rows(lines: &[Option<usize>]) -> Option<SvgRows> {
        SvgRows::new(lines.iter().map(|l| l.map(|l| (ModelRow(l), PanelLine(l)))).collect())
    }

    #[test]
    fn ids_are_built_and_made_unique() {
        let rows = test_rows(&[None, Some(1), Some(2), None, Some(3)]);
        let svg = format!(
            "<circle{}/><circle{}/><g{}/><line{}/><polygon{}/><polygon{}/><text{}/>",
            Rv::new(DOT).event("move").var("s").row(2).attrs(),
            Rv::new(DOT).event("move").var("s").row(2).attrs(),
            Rv::new(ARROW).event("move").var("s").to("t<u>").row(3).attrs(),
            Rv::new(BRANCH_LINE).state(&State::FullPrivilege { s: LineState::Gray }).var("s").rows(1, 4).part("line").at("a".into()).attrs(),
            Rv::new(BRANCH_LINE).state(&State::FullPrivilege { s: LineState::Gray }).var("s").rows(1, 4).at("a".into()).attrs(),
            Rv::new(BRANCH_LINE).state(&State::FullPrivilege { s: LineState::Gray }).var("s").rows(1, 4).at("b".into()).attrs(),
            Rv::new(HEADER).var("s").attrs(),
        );
        let out = finalize(&svg, rows.as_ref());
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

    #[test]
    fn long_ids_are_cut_and_stay_unique() {
        let rows = test_rows(&[None, Some(1)]);
        let many = ["static_lend", "static_reacquire", "mutable_lend", "mutable_reacquire",
                    "owner_drop_at_reassign", "acquire", "pass_by_mutable_reference"];
        let dot = Rv::new(DOT).events(&many).var("a very_long_name<T>").row(1).attrs();
        let out = finalize(&format!("<circle{}/><circle{}/>", dot, dot), rows.as_ref());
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
