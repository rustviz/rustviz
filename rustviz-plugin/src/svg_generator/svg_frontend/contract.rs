//! `RV3_CONTRACT=1`: the teaching-contract coverage
//! check's model side (cov1). For every mark the single-source renderer
//! draws, the facts the teaching contract (`docs/rustviz3/teaching-contract.md`
//! in the maintainer tools, adopted 12-02) requires it to state, and the
//! claims it forbids, from the drawing model and the fact layer only: the
//! mark's place, rows and leg, its boundaries' effects, the cells, loans and
//! `Fact`s there. Never from the renderer's wording. Plus the model-side
//! censuses (answer 5): every drop is stated somewhere, every true transfer
//! is drawn or deliberately folded (D13).
//!
//! S5d: the renderer calls no per-mark hook. Each mark it paints carries a
//! `data-rv-mark` handle of model identities (contract mode only), and
//! `marks_from_svg` (`contract_marks.rs`) builds the mark records from the
//! final SVG's handles, after serialization. The census entry points and
//! the home/no-home records below are still the renderer's. The records go
//! to the plugin's fact dump as `facts["contract"]`;
//! `rustviz-lib/tests/common/contract.rs` reads the SVG's tooltips against
//! them (phrase families, one per fact key) and reports per mark kind. S5: what each tooltip line states is no record
//! here: the line carries its effects in the SVG (`data-rv-stmt`, contract
//! mode only), and the check judges the census's roles there.
//!
//! Each requirement is named after its contract rule (`RULES`). A fact the
//! model doesn't have (an aggregate's destination, per-leg definite
//! occupancy) is no requirement: the record says so in `info`.

use crate::facts::draw_model::{Leg};
use rustc_middle::mir::Location;
use crate::row_space::RowOf;
use std::collections::{BTreeMap, BTreeSet};
use serde::Serialize;
use super::*;
use crate::facts::draw_model::{Arrow, ArrowRecord, EndReason, };
use crate::facts::schema::{Fact};
pub(crate) use marks::{ArrowRef, MarkHandle};
use crate::facts::draw_model::sites::{note_stmt};

#[path = "contract_evidence.rs"]
mod evidence;

#[path = "contract_marks.rs"]
mod marks;

/// The contract's rules, by id: (id, mark kind, what it asks).
pub(crate) const RULES: &[(&str, &str, &str)] = &[
    ("G1", "*", "no MIR names (`_3`, `bb2`, `(o as Some).0`)"),
    ("G2", "*", "\"resource\" only for a type that needs drop; \"copyable\" only for a Copy type"),
    ("G3", "*", "say which path a mark is about where its row doesn't show it"),
    ("G6", "*", "a mark describes its own row and interval, never a later effect"),
    ("OWN.R1", "stroke:own", "owns a resource or holds a value"),
    ("OWN.R2", "stroke:own", "what the place can do now (Permission)"),
    ("OWN.C1", "stroke:own", "borrowed: by whom (one live holder, or D2's region holder)"),
    ("OWN.C2", "stroke:own", "partly moved: which part left"),
    ("OWN.C3", "stroke:own", "maybe: why (moved, unassigned, the borrow checker's path)"),
    ("OWN.C4", "stroke:own", "its value holds references: which places it keeps borrowed"),
    ("OWN.F1", "stroke:own", "no \"owner\" for a partly moved place"),
    ("REF.R1", "stroke:ref", "it is a reference, shared or mutable"),
    ("REF.R2", "stroke:ref", "what it refers to, when the model knows (answer 1)"),
    ("REF.C1", "stroke:ref", "reborrowed: what it can do now"),
    ("REF.F1", "stroke:ref", "a reference never owns"),
    ("LANE.R1", "lane:inactive", "which path the lane is"),
    ("INIT.R1", "dot:init", "it now owns a resource or holds a value"),
    ("INIT.R2", "dot:init", "where the value comes from"),
    ("INIT.C1", "dot:init", "a reference: what it refers to"),
    ("MOVEIN.R1", "dot:move_in", "it takes ownership"),
    ("MOVEIN.R2", "dot:move_in", "from which place"),
    ("MOVEIN.C1", "dot:move_in", "a moved reference names what it refers to"),
    ("MOVE.R1", "dot:move_out", "the value is moved, not copied"),
    ("MOVE.R2", "dot:move_out", "what left: which part, for a projection"),
    ("MOVE.R3", "dot:move_out", "where it went"),
    ("MOVE.C1", "dot:move_out", "a `&mut` moved: the reference is moved, not what it points to"),
    ("MOVE.F1", "dot:move_out", "no whole-value move when only a part moved"),
    ("MOVE.F2", "dot:move_out", "no move stated as fact on a path that never runs"),
    ("COPY.R1", "dot:copy", "a copy is made"),
    ("COPY.R2", "dot:copy", "what is copied (`*r` vs the reference)"),
    ("COPY.R3", "dot:copy", "where to"),
    ("PART.R1", "dot:partial", "which part left"),
    ("PART.R2", "dot:partial", "the parent is partly moved"),
    ("PART.R3", "dot:partial", "where the part went"),
    ("PART.C1", "dot:partial", "a Box's contents moved: its allocation is freed at its drop"),
    ("PART.F1", "dot:partial", "no \"x is moved\"/\"x's resource is moved\" for a part"),
    ("LEND.R1", "dot:borrow", "lender: it is borrowed, shared or mutable"),
    ("LEND.R2", "dot:borrow", "lender: by whom"),
    ("LEND.R3", "dot:borrow", "lender: what it can do meanwhile"),
    ("HOLD.R1", "dot:borrow", "holder: it now holds a reference, shared or mutable"),
    ("HOLD.R2", "dot:borrow", "holder: to what (the exact lender)"),
    ("REL.R1", "dot:release", "lender: no longer borrowed by this loan"),
    ("REL.R2", "dot:release", "lender: whose borrow ended"),
    ("REL.H1", "dot:release", "holder: its borrow of the lender ends"),
    ("REL.H2", "dot:last_use", "holder: its last use, where a later end is the lender's (D12)"),
    ("REL.C1", "dot:release", "still borrowed by another loan"),
    ("REL.C2", "dot:release", "the reference is passed on (HoldEnd): who keeps it"),
    ("REL.C3", "*:release", "why this occurrence ends: last use, unused holder, call return or lifetime carrier"),
    ("REL.F1", "dot:release", "no \"If x holds …\" hedge when the model knows"),
    ("REL.F2", "dot:release", "no \"the borrow ends\" for a reference passed on or returned"),
    ("WRITE.R1", "dot:write", "the value r points to changes"),
    ("WRITE.R2", "dot:write", "which place, when the model knows one lender"),
    ("WRITE.C1", "dot:write", "the old value needs drop: it is dropped and the new one stored"),
    ("WRITE.F1", "dot:write", "no \"(moved from x)\", \"r borrows\" or \"r is given a copy\" for a write"),
    ("REASSIGN.R1", "dot:reassign", "it gets a new value"),
    ("REASSIGN.R2", "dot:reassign", "what happened to the old value"),
    ("REASSIGN.C1", "dot:reassign", "a reference repointed: what it refers to now"),
    ("REASSIGN.F1", "dot:*", "no reassignment wording on a row where no assignment runs"),
    ("REASSIGN.F2", "dot:reassign", "no \"previous resource is dropped\" when nothing is dropped"),
    ("REASSIGN.F3", "dot:*", "no \"only if no branch above moved it\" (D5)"),
    ("DROP.R1", "dot:drop", "it goes out of scope"),
    ("DROP.R2", "dot:drop", "for a type that needs drop: what is dropped"),
    ("DROP.C1", "dot:drop", "on an exit path: which path (D10)"),
    ("DROP.F1", "dot:*", "no \"dropped\" for a Copy value or a reference"),
    ("DROP.F2", "dot:*", "no \"goes out of scope\" where its scope doesn't end"),
    ("DROP.F3", "dot:*", "no \"never assigned a value\" for a binding that had one"),
    ("JOIN.R1", "dot:join", "the state after the join"),
    ("JOIN.R2", "dot:join", "why, when the incoming paths differ"),
    ("JOIN.F1", "dot:join", "no \"isn't moved in any of the branches above\" when a branch moved it"),
    ("ARROW.R1", "arrow:*", "the transfer's kind (move, copy, shared/mutable borrow, release)"),
    ("ARROW.R2", "arrow:*", "its exact source"),
    ("ARROW.R3", "arrow:*", "its destination"),
    ("ARROW.F1", "arrow:*", "no \"If x holds …\" hedge on a release the model knows"),
    ("NOTE.UNREACHABLE", "note:unreachable", "code that never runs says so (answer 4)"),
    ("NOTE.LOOP", "note:loop", "RustViz draws one pass of the loop"),
    ("NOTE.CHECKED", "note:checked", "which path the text describes, where that path isn't drawn"),
    ("CENSUS.DROP", "census:drop", "every drop that drops something is stated on some mark"),
    ("CENSUS.TRANSFER", "census:transfer", "every true transfer is drawn or deliberately folded (D13)"),
    ("CENSUS.RESULT", "census:result", "every call result's transport is drawn or stated where it goes (T2)"),
    ("CENSUS.FOLD", "census:fold_target", "a transfer or result folded into a mark is folded where that mark is: the written place's own borrow on the desugared call's row, the destination's dot on the result's row (CR14)"),
    ("CENSUS.STORE", "census:receipt", "a transport the flow service names (selected operand, call or iterator result) is stated on its exact receiving mark"),
    ("INIT.F1", "*", "no binding claim inside its unfinished initializer (D1)"),
    ("INIT.F2", "dot:init", "an aggregate is not a copy of one of its operands"),
    ("G5.F1", "stroke:*", "possible or region-only loans do not prove actual contents"),
    ("G6.F1", "stroke:own", "no present borrowed state before the interval's first restriction"),
    ("G3.F1", "dot:*", "a transfer on one incoming edge is not unconditional"),
    ("LEND.F1", "dot:borrow", "a reborrow of a referent does not borrow the reference slot"),
    ("LEND.F2", "dot:borrow", "the borrow kind agrees with the issued loan"),
    ("PART.F2", "dot:partial", "a complete field move is not a move of a value inside that field"),
    ("ARROW.F2", "arrow:*", "a single-field variant's payload is not a field inside that payload"),
    ("ARROW.F3", "arrow:*", "a projected call result is not the complete return value"),
    ("ARROW.F4", "arrow:return", "a shared reference result is not a moved mutable reference"),
    ("REL.F3", "*:release", "no unrestricted lender or loan end while a carrier still restricts it"),
    ("REL.F4", "dot:release", "a reference parameter's last use does not end the caller's loan (D14)"),
    ("DROP.F4", "dot:drop", "no unconditional destructor claim across different drop routes"),
    ("DROP.F5", "dot:reassign", "no old-value drop without the possible-uninitialized guard"),
    ("DROP.F6", "dot:drop", "scope end agrees with the compiler's storage boundary"),
    ("OWN.C5", "stroke:own", "a closure names the variables it captures"),
    ("OWN.F2", "stroke:own", "a closure capture count includes copied by-value captures"),
    ("JOIN.F2", "dot:join", "no definite initialization when the join may have no value"),
    ("STATIC.F1", "*", "no loan, lender or loan end stated for a constant (a promoted literal has no loan)"),
    ("MOVE.F3", "dot:move_out", "a move into a referent names the projected destination, not the reference slot"),
];

/// D53: the transfer census's listed limitations: classes of runtime
/// transfer, each keyed to a fact, that the renderer doesn't state yet. An
/// unstated transfer of one is reported as `limitation:<id>` (each needs a
/// `limitation` issue); any other unstated transfer is a census failure.
pub(crate) const TRANSFER_LIMITATIONS: &[(&str, &str)] = &[
    ("try_value", "a `?`'s success value (the desugaring's `Continue(val)` binding) passed on through a temporary (`b?.to_string()`, `s.push_str(a?)`): the `?`'s statement doesn't say where it goes"),
    ("union_field", "a copy read out of a union field (`unsafe { w.u.a }`): the union's column has no mark for the read"),
    ("caller_hold_unmarked", "a reference parameter (or what it passed the caller's loan to) stops using the caller's loan on a path whose marks don't say so (a `break`, the loop's end, an arm's exit edge, a move into a tuple): D14's holder end isn't stated there"),
    ("no_home", "D46.4, D58.4: a statement with no mark of its function on its row that D58.4 doesn't home (its class isn't homed, its function draws nothing and nothing calls it, or a temporary's drop whose paths or operands RustViz can't name) and that no caller's mark implies: no element rv3 draws carries it (`no_homes` lists each, with why)"),
];

/// One required or forbidden fact: the contract rule, the mark kind it
/// applies to, the fact key (the test's phrase family) and its arguments
/// (place names as the drawing shows them, a loan kind, a drop's `how`).
#[derive(Clone, Debug, Serialize, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Req {
    pub rule: &'static str,
    pub kind: &'static str,
    pub fact: &'static str,
    pub args: Vec<String>,
}

/// One mark as the SVG shows it (its `data-rv-*` attributes, for the
/// test to find it) and what the contract asks of it.
#[derive(Debug, Serialize, Default)]
pub(crate) struct Mark {
    pub loan_ends: Vec<serde_json::Value>,
    pub elem: &'static str,
    pub var: String,
    pub to: Option<String>,
    pub line: usize,
    pub line_end: Option<usize>,
    pub detail: String,
    pub hash: Option<u64>,
    pub leg: Option<Leg>,
    /// S5d: which of the SVG's marks sharing its key this record is (the
    /// `#n` of its element's `data-rv-id`, 1 without one).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ordinal: Option<usize>,
    pub fn_line: usize,
    pub kinds: Vec<&'static str>,
    pub required: Vec<Req>,
    pub forbidden: Vec<Req>,
    /// Requirements the model can't decide yet (the contract's "facts the
    /// model doesn't have"), for the report.
    pub info: Vec<String>,
    /// S5e (item 2, measured only): for an event requirement of a dot
    /// (MOVE.R1, COPY.R1, LEND.R1, DROP.R2, REL.R1), the statement tags of
    /// the model effects it is about (the dot's own MIR locations, its
    /// column's locals, the event's role). The checker reports how a reading
    /// of only the clauses carrying them compares with the phrase reading.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub stmts: BTreeMap<&'static str, Vec<String>>,
}

/// A model-side census item (answer 5): a fact some mark must state
/// (`var`'s marks on `lines`, or any mark on those lines with `var` empty),
/// or a transfer and whether it is drawn or folded.
#[derive(Debug, Serialize, Default)]
pub(crate) struct Census {
    /// V2 scores parameter arrivals by local, even for shadowed names.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub argument: Option<crate::facts::PlaceId>,
    /// Some projected returns have a call record but no result effect.
    /// V2 keeps the exact body and arrow identity for those rows.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result_arrow: Option<(u32, usize)>,
    /// When a placement fallback replaces the presentation of an
    /// effect, retain its pre-fallback identity for the V2 audit.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_stmt: Option<String>,
    pub rule: &'static str,
    pub fn_line: usize,
    pub var: String,
    pub lines: Vec<usize>,
    pub required: Option<Req>,
    /// For a transfer: its endpoints as the arrow names them, and
    /// "drawn", "folded:<why>", "not_drawn", "no_model_arrow" or
    /// "dest_unnamed" (D53: no destination the model names; its kind is
    /// still owed).
    pub from: Option<String>,
    pub to: Option<String>,
    pub status: Option<String>,
    /// For a transfer the drawing doesn't show: what the arrow pass did
    /// with its model arrow.
    pub why: Option<String>,
    /// For a folded transfer: the marks that must state it.
    pub targets: Vec<FoldTarget>,
    /// M0 item 7: the transfer's semantic identity and its disposition by
    /// that identity ("emitted", "folded:<why>", "unresolved:<why>").
    #[serde(skip_serializing_if = "Option::is_none")]
    pub effect: Option<crate::facts::effects::EffectId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub disposition: Option<String>,
    /// Exact carrying SVG element (kind, column hash, event detail). A
    /// fork and a receipt can share a column and row; notes have no hash.
    pub target: Option<(&'static str, Option<u64>, String)>,
    /// For a transport (`CENSUS.STORE`): the MIR call that produced the
    /// value, which the call-result census (`CENSUS.RESULT`) folds into.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[serde(serialize_with = "crate::facts::draw_model::serialize_optional_location")]
    pub producer: Option<Location>,
    /// D46: the mark the statement went to when it isn't the item's own.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<Home>,
    /// D53: the effect's identity token, as the marks that carry it give
    /// it (`data-rv-effect`): where the drawing states it, whatever row.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// S5: the tag the SVG's `data-rv-stmt` gives a statement of this item
    /// (`sites::effect_stmt`, or `body_stmt` for a parameter's arrival).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stmt: Option<String>,
    /// D53: the listed limitation (`TRANSFER_LIMITATIONS`) the transfer
    /// belongs to, if it goes unstated.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limitation: Option<&'static str>,
    /// tr2: the roles of the effect a sentence tagged with its token must
    /// name (`Statement`), each by the names that may stand for it. Empty:
    /// the item is drawn, exempt or checked another way.
    /// CR14: for a transfer folded into a mark (`folded:*`) whose
    /// destination is a drawn place: that place and the panel line the
    /// fold states it on. The destination's own mark must be on that row
    /// (a fold into a mark on another place's column or row leaves the
    /// destination unstated); the coverage check verifies it on the SVG.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fold_dest: Option<(String, usize)>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<RoleReq>,
    /// S5e: the statement tags that may state the item where its own
    /// `stmt` doesn't: a note's (`note:<kind>@<line>` on each of its lines),
    /// a call result's own statement (`result:<record>`, D46's home, was the
    /// renderer's `home`). The checker reads the final SVG's statements
    /// carrying one.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub stmts: Vec<String>,
    /// S5e: the item as it reads when every transport it folds into
    /// (`targets` with a `stmt`) is declared unplaced in the final SVG
    /// (`data-rv-unplaced`): what the census said of it when no transport
    /// was placed. `homes_from_svg` picks one.
    #[serde(skip)]
    pub fallback: Option<Box<Census>>,
    /// S5e: the tags of the final SVG's `data-rv-unplaced` declaration that
    /// made this item's `no_home` limitation or `omitted:implied_by`
    /// disposition (`homes_from_svg`): the checker confirms the SVG declares
    /// them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unplaced_by: Vec<String>,
    /// S5e: a loop's exemptions, decided once the final SVG shows whether
    /// its note went anywhere (`homes_from_svg`).
    #[serde(skip)]
    pub loop_home: Option<LoopHome>,
}

/// tr2: one role of a transfer's effect (`source`, `destination`,
/// `lender`, `holder`, `callee`) and the names that stand for it. S5: which
/// sentences name it is decided by the checker on the final SVG: a line
/// whose `data-rv-stmt` entry carries the effect's token and whose text
/// names one of `names`. `stated` lists only the effect's own drawn arrow
/// (`arrow`, its line and the name its end gives), which the checker
/// verifies against the SVG's arrows.
#[derive(Debug, Serialize, Clone)]
pub(crate) struct RoleReq {
    pub role: &'static str,
    pub names: Vec<String>,
    pub stated: Vec<(String, String, usize, String)>,
}

/// S5e: what decides a loop's NOTE.LOOP exemptions when no statement of
/// its note is in the final SVG: D58.4's loop that draws nothing (one that
/// always runs and has no code that never runs: `silent_rows`, its panel
/// lines, on which the final SVG then has no dot of its body), and vfix8's
/// loop whose body lies wholly in code that never runs (`never_runs`).
#[derive(Debug, Clone)]
pub(crate) struct LoopHome {
    pub body: u32,
    pub silent_rows: Option<Vec<usize>>,
    pub never_runs: bool,
}

/// D46: where a statement with no mark of its own on its row went: a
/// column's dot (`dot`) or stroke across the row (`line`), or a call's
/// icon (`call`) or logo (`fn`) on `line` (any one there when `var` is
/// empty). D46.4: a call's logo on another row than the statement's own
/// line `at` states it as "At L<at>: …"; D58.1: so does a mark of another
/// row of its function, and a caller's call's ƒ, for a function that
/// draws nothing (`inside`, the function's name), as "Inside `f`: …". The
/// coverage check reads the statement there.
#[derive(Debug, Serialize, Clone, PartialEq)]
pub(crate) struct Home {
    pub elem: &'static str,
    pub var: String,
    pub line: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside: Option<String>,
}

/// M0's effect-identity census for one body: how many effects carry each
/// handle, and the provenance results the model could and couldn't decide.
#[derive(Debug, Serialize, Default)]
pub(crate) struct Identity {
    pub fn_line: usize,
    pub body: String,
    pub census: crate::facts::draw_model::IdentityCensus,
}

/// A fold target's place as the drawing names its column: the exact place
/// (`u.email`) where it has a plain name, else its variable (`r` for `*r`).
fn target_var(path: &str, root: &str) -> String {
    let place = crate::expr_visitor_utils::display_text(path);
    if place.contains(['(', '*', '[', ' ']) || place.is_empty() { root.to_owned() } else { place }
}

/// A transfer folded into a mark (D13, G4): the place whose dot on the
/// transfer's row (with its arrows and the stroke it starts) must state
/// `facts`. The coverage check credits the transfer when one target does.
#[derive(Debug, Serialize, Default)]
pub(crate) struct FoldTarget {
    pub var: String,
    /// The dot's row when it isn't the transfer's (a panel line).
    pub line: Option<usize>,
    pub facts: Vec<Req>,
    /// The exact carrying SVG element (kind, column hash, event detail)
    /// when the renderer attached the transport there (`transport`): only
    /// that mark, by itself, can state it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mark: Option<(&'static str, Option<u64>, String)>,
    /// D46: the statement's home, when it went to no mark of `var`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub home: Option<Home>,
    /// S5e: the tag of the statement that must state `facts`, wherever the
    /// final SVG put it (a transport's `transport:<index>`, a call result's
    /// `result:<record>`): the checker reads the statements carrying it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stmt: Option<String>,
}

#[derive(Default, Serialize)]
pub(crate) struct Output {
    pub rules: Vec<(&'static str, &'static str, &'static str)>,
    /// D53: the transfer census's listed limitations, by id, with why.
    pub limitations: Vec<(&'static str, &'static str)>,
    pub marks: Vec<Mark>,
    pub census: Vec<Census>,
    pub identity: Vec<Identity>,
    /// D46.4: each statement with no home (`no_home`), as the census lists
    /// it. S5e: read from the final SVG's declaration (`data-rv-unplaced`,
    /// `homes_from_svg`), not recorded by the renderer.
    pub no_homes: Vec<NoHome>,
    /// D58.4: each statement left out because the caller's mark for its
    /// function's call implies it (`omitted:implied_by`), with that mark.
    /// S5e: likewise read from the final SVG's declaration.
    pub implied: Vec<Implied>,
    /// S5e: the tags of every statement the final SVG declares unplaced
    /// (no home or implied), for the drops `take` adds after the SVG pass.
    #[serde(skip)]
    pub unplaced_tags: BTreeSet<String>,
    /// S5d: `data-rv-mark` handles of the final SVG that name no model
    /// identity (`marks_from_svg`): each is a mark judged without records.
    pub unresolved_marks: Vec<String>,
    /// S5d: handles found on another kind of mark than their own (an
    /// arrow's on a call's icon), by `k=<handle kind>@<mark kind>`: no
    /// record is built for them.
    pub handles_elsewhere: BTreeMap<String, usize>,
    /// geo7core: each drawn place's cell-table inventory and where today's
    /// lanes disagree with it (`cells::consistency`).
    pub cells: Vec<crate::facts::draw_model::cells::CellReport>,
    /// geo7c: the drawing conventions the cell check accepts, by name, with
    /// why (`cells::ACCEPTED`).
    pub cell_conventions: Vec<(&'static str, &'static str)>,
}

/// D58.4: a statement recorded as omitted: what `NoHome` records, its
/// nhprop class (`W-ref`, `T-const`, …) and the mark that implies it.
#[derive(Debug, Serialize, Clone)]
pub(crate) struct Implied {
    pub fn_line: usize,
    pub line: usize,
    pub kind: String,
    pub class: String,
    pub text: String,
    /// A `_` parameter's census token (`wild:<position>`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    pub by: Home,
}

impl Home {
    /// `omitted:implied_by <mark>`: the mark as the drawing names it.
    pub(crate) fn implied_by(&self) -> String {
        if self.var.is_empty() { format!("omitted:implied_by {}@L{}", self.elem, self.line) }
        else { format!("omitted:implied_by {}:{}@L{}", self.elem, self.var, self.line) }
    }
}

/// D46.4: a statement with no home: its body, its line, its kind (the note
/// kind of its margin entry: `note:result`, `note:transfer`, `note:drop`,
/// `note:wild`, …), its text and why it has none (D58.1).
#[derive(Debug, Serialize, Clone)]
pub(crate) struct NoHome {
    pub fn_line: usize,
    pub line: usize,
    pub kind: String,
    pub text: String,
    pub why: String,
}

/// What the fact layer says about one body, beside its model.
pub(crate) struct BodyIndex {
    pub def_id: rustc_hir::def_id::DefId,
    evidence: evidence::Evidence,
    pub body_name: String,
    pub drops: Vec<(usize, crate::facts::schema::Ev)>,
    /// The regions of code that never run (`facts::notes::DeadRegion`).
    pub dead_regions: Vec<(usize, usize)>,
    /// Each loop's first and last line.
    pub loops: Vec<(usize, usize)>,
    /// Each `let … else` binding's store that runs: the row it is drawn
    /// on and the place it binds.
    pub let_else: Vec<(usize, Vec<String>)>,
    /// Each branch's join: whether only the borrow checker reaches it, and
    /// each incoming edge's states (`JoinEdge`: runs, place -> state).
    pub joins: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, (bool, Vec<(bool, BTreeMap<String, crate::facts::table::Init>)>)>,
}

/// Explicit per-render coverage contract state (replaces `INDEX`, `OUT`,
/// and `SUPPRESSED` thread-locals).
#[derive(Default)]
pub(crate) struct ContractState {
    index: Vec<BodyIndex>,
    out: Output,
    suppressed: bool,
}

impl ContractState {
pub(crate) fn enabled(&self) -> bool {
    !self.suppressed
        && std::env::var_os("RV3_CONTRACT").is_some_and(|v| v == "1")
}

pub(crate) fn replace_suppressed(&mut self, value: bool) -> bool {
    std::mem::replace(&mut self.suppressed, value)
}

/// Indexes the crate's facts for the hooks (called once, before rendering).
pub(crate) fn set_facts(&mut self, tcx: rustc_middle::ty::TyCtxt<'_>, facts: &crate::facts::CrateFacts, bindings: &crate::expr_visitor_utils::BindingNameCache) {
    if !self.enabled() { return; }
    let index = facts.bodies.iter().map(|b| {
        let mut by_row: BTreeMap<usize, Vec<(Fact, crate::facts::Occurrence, Vec<String>)>> = BTreeMap::new();
        for row in &b.rows {
            // (Unwind drops are never drawn, by design.)
            for ev in row.facts.iter().filter(|ev| ev.drop_route != crate::facts::schema::DropRoute::Unwind) {
                by_row.entry(row.line).or_default().push((ev.fact.clone(), ev.occurrence, ev.end_places.iter().map(|p| p.name.clone()).collect()));
            }
        }
        let loops = b.def_id.as_local().map(|d| hir_loops(tcx, d)).unwrap_or_default();
        let mut let_else: Vec<(usize, Vec<String>)> = Vec::new();
        for store in &b.let_else_stores {
            let Some(name) = b.bindings.locals.get(&store.local) else { continue };
            match let_else.iter_mut().find(|(row, _)| *row == store.row) {
                Some((_, names)) => if !names.contains(name) { names.push(name.clone()) },
                None => let_else.push((store.row, vec![name.clone()])),
            }
        }
        BodyIndex {
            def_id: b.def_id,
            evidence: evidence::Evidence::new(tcx, b, bindings),
            body_name: tcx.def_path_str(b.def_id),
            drops: b.rows.iter().flat_map(|r| r.facts.iter().filter(|ev| matches!(ev.fact, Fact::Drop { .. } | Fact::TempDrop { .. }))
                .map(move |ev| (r.line, ev.clone()))).collect(),
            
            
            
            dead_regions: b.dead_regions.iter().map(|r| r.rows).collect(),
            loops,
            let_else,
            joins: b.joins.iter().map(|(hir, j)| (*hir, (j.checked_only, j.incoming.iter().map(|e| (e.runs, e.state.clone())).collect()))).collect(),
        }
    }).collect();
    self.index = index;
    self.out = Output { rules: RULES.to_vec(), limitations: TRANSFER_LIMITATIONS.to_vec(),
        cell_conventions: crate::facts::draw_model::cells::ACCEPTED.to_vec(), ..Output::default() };
}

/// The records so far, as JSON (and cleared).
pub(crate) fn take(&mut self) -> Option<serde_json::Value> {
    if !self.enabled() { return None; }
    let mut out = std::mem::take(&mut self.out);
    // Drops without a model record are explicit unresolved census entries,
    // including closure/hidden bodies and unsupported projected places.
    {
        for ix in &self.index {
            let modeled = out.identity.iter().any(|i| i.body == ix.body_name);
            for (row, ev) in &ix.drops {
                use crate::facts::effects::{EffectId, EffectSlot, EffectKind};
                use crate::facts::schema::{DropHow, TempValue};
                let (label, how, slot) = match &ev.fact {
                    Fact::Drop { path, how, .. } => (crate::expr_visitor_utils::display_text(path), *how, ev.place.clone()),
                    Fact::TempDrop { place, what, remainder, .. } => (format!("the temporary created by {}", crate::facts::draw_model::temporary_source_words(what)), match remainder.value {
                        TempValue::Whole => DropHow::Drops, TempValue::Remaining => DropHow::DropsRest,
                        TempValue::Conditional => DropHow::DropsIfInit, TempValue::Empty => DropHow::NothingToDrop,
                    }, Some(place.clone())),
                    _ => continue,
                };
                let no_op = how == DropHow::NothingToDrop;
                let route = if ev.drop_route == crate::facts::schema::DropRoute::Unwind { "unwind" } else { "normal" };
                let effect = EffectId { body: crate::facts::effects::BodyId::new(ix.def_id, ix.body_name.clone()), occurrence: ev.occurrence,
                    slot: slot.map_or(EffectSlot::Structural("unresolved drop place"), EffectSlot::Place), role: if matches!(ev.fact, Fact::TempDrop { .. }) { EffectKind::TempDrop } else { EffectKind::Drop } };
                if out.census.iter().any(|c| c.rule == "CENSUS.DROP" && c.effect.as_ref() == Some(&effect)) { continue; }
                // (D41, D46.3: a closure body's unwind-only drop is an
                // optional note while `RV_UNWIND_NOTES` is off, as in a
                // modeled body; cn2 N2.)
                let optional = !modeled && route == "unwind" && !super::single::unwind_notes();
                // (D46.2: a drop past a call that never returns never runs.)
                // (F8, D46.3: a closure body's drop is stated in the enclosing
                // body, on the closure expression's row, in that body's words:
                // its own label isn't owed there. S5: found by its token.)
                let required = (!no_op && !optional).then(|| req("CENSUS.DROP", "census:drop", "drop_outcome", &[how.as_str(), route, if modeled { &label } else { "" }, ""]));
                let targets = Vec::new();
                let disposition = if no_op { "proven_no_op".to_owned() }
                    else if optional { "optional:unwind_note_off".to_owned() }
                    else if modeled { "owed:no_drop_record".to_owned() } else { "owed:no_body_model".to_owned() };
                let (stmt, token) = (crate::facts::draw_model::sites::effect_stmt(&effect), crate::facts::draw_model::sites::effect_token(&effect));
                // (D46.4: whether its statement has no home in the enclosing
                // body: the final SVG's declaration, `homes_from_svg`.)
                let no_home = out.unplaced_tags.contains(&stmt);
                out.census.push(Census { rule: "CENSUS.DROP", fn_line: 0, var: label.clone(), lines: vec![*row],
                    required, from: None, to: None, status: None, why: Some(format!("route:{route};no selected drop record")), targets,
                    effect: Some(effect), disposition: Some(disposition),
                    target: None, producer: None, home: None,
                    stmt: Some(stmt.clone()), token: Some(token),
                    // (D46.4: whether its statement has no home in the
                    // enclosing body is read from the final SVG,
                    // `homes_from_svg`.)
                    limitation: no_home.then_some("no_home"), fold_dest: None, roles: Vec::new(), unplaced_by: if no_home { vec![stmt.clone()] } else { Vec::new() }, ..Default::default() });
            }
        }
    }
    // (S5: a census item's roles are judged on the final SVG, by the
    // `data-rv-stmt` entries of its lines, `rustviz-lib/tests/common/contract.rs`.)
    serde_json::to_value(out).ok()
}
}

/// Loops' line spans, from the HIR: every loop the student wrote is owed
/// a note.
fn hir_loops(tcx: rustc_middle::ty::TyCtxt<'_>, def_id: rustc_span::def_id::LocalDefId) -> Vec<(usize, usize)> {
    struct V<'tcx> { tcx: rustc_middle::ty::TyCtxt<'tcx>, loops: Vec<(usize, usize)> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V<'tcx> {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            if let rustc_hir::ExprKind::Loop(..) = e.kind {
                let sm = self.tcx.sess.source_map();
                let span = e.span.source_callsite();
                self.loops.push((sm.row_of(span).0, sm.end_row_of(span).0));
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let mut v = V { tcx, loops: Vec::new() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    v.loops
}

impl ContractState {
fn with_index<R>(&self, def_id: rustc_hir::def_id::DefId, f: impl FnOnce(&BodyIndex) -> R) -> Option<R> {
    self.index.iter().find(|b| b.def_id == def_id).map(f)
}

fn push_mark(&mut self, mark: Mark) {
    self.out.marks.push(mark);
}
}

/// tr2: a role requirement, with what a drawn arrow of the effect itself
/// already names.
fn role(role: &'static str, names: Vec<String>) -> RoleReq {
    // (As the student reads them: a code span's backticks aren't in the text.)
    let mut names: Vec<String> = names.into_iter().map(|n| n.replace('`', "")).collect();
    names.retain(|n| !n.is_empty());
    names.sort();
    names.dedup();
    RoleReq { role, names, stated: Vec::new() }
}

impl ContractState {
fn push_census(&mut self, mut c: Census) {
    if let Some(e) = &c.effect {
        c.token = Some(crate::facts::draw_model::sites::effect_token(e));
        c.stmt = Some(crate::facts::draw_model::sites::effect_stmt(e));
    }
    self.out.census.push(c);
}
}

fn req(rule: &'static str, kind: &'static str, fact: &'static str, args: &[&str]) -> Req {
    Req { rule, kind, fact, args: args.iter().map(|a| crate::expr_visitor_utils::display_text(a)).collect() }
}

// ---------------------------------------------------------------------------
// Names (G1: as the student wrote them).
// ---------------------------------------------------------------------------

/// The variable a fact place belongs to: `r` for `*r`, `o` for
/// `(o as Some).0`, `v` for `v[_]`, `p` for `p.a`.
pub(crate) fn root_of(path: &str) -> String {
    let mut p = path.trim_start_matches('*');
    if let Some(inner) = p.strip_prefix('(') {
        p = inner.split(" as ").next().unwrap_or(inner).trim_start_matches('*');
    }
    p.split(['.', '[', ')']).next().unwrap_or(p).to_owned()
}

/// How a text names a fact endpoint: a column by its name, a call by its
/// function (`f` for `f()`, `println!` for `println!()`), the caller.
/// `None` for an endpoint the program never names (`<temp>`, a MIR local).
/// G1: the body's bindings the student spelled like a MIR local (`_0`,
/// `_1`): G1's `mir_name` doesn't forbid them as words (a compiler place
/// is spelled `%N`, `draw_model::synthetic_name`, which it forbids).
pub(crate) fn mir_spelled_bindings(body: &SingleBody) -> Vec<String> {
    let names: BTreeSet<&str> = body.model.places_by_local.values().map(|p| p.name.as_str()).collect();
    names.into_iter().filter(|n| n.strip_prefix('_').is_some_and(|d| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))).map(str::to_owned).collect()
}

/// A compiler place (`draw_model::compiler_place`) is no endpoint the
/// program names; the return place is the caller.
pub(crate) fn endpoint(name: &str) -> Option<String> {
    let name = name.strip_prefix("closure ").unwrap_or(name);
    match name {
        "<return>" | "the caller" | "caller" | "Caller" | crate::facts::draw_model::RETURN_PLACE_NAME => Some("<caller>".to_owned()),
        _ if name.starts_with('<') => None,
        _ if crate::facts::draw_model::compiler_place(name) => None,
        _ if name.ends_with("()") => Some(name.trim_end_matches("()").rsplit('.').next().unwrap_or(name).to_owned()),
        _ => Some(crate::expr_visitor_utils::display_text(&root_of(name)))
            .filter(|r| !r.is_empty() && !r.contains(['(', ' ', '{', '"'])),
    }
}

/// D19: the expression of the overloaded operator's call at `at` (a MIR
/// location's `{:?}`), or of the one a move at `at` goes into
/// (`SingleBody::operator_moves`), as the text names it.
fn operator_endpoint(body: &SingleBody, at: Option<&Location>) -> Option<String> {
    let at = at?;
    body.operator_moves.get(at).cloned()
        .or_else(|| body.model.written_calls.get(at).and_then(|w| crate::facts::draw_model::operator_written(w)).map(str::to_owned))
}

fn operator_borrow_at<'a>(body: &'a SingleBody, at: rustc_middle::mir::Location, name: &str) -> Option<&'a (String, Option<String>)> {
    let bare = name.trim_end_matches("()");
    body.operator_borrows_at.iter()
        .find(|((loc, ep), (method, _))| *loc == at && (
            body.model.endpoint_wording(ep) == bare
            || method == bare
            || crate::facts::draw_model::operator_symbol_of(method) == Some(bare)
        ))
        .map(|(_, v)| v)
}

/// D19/D52: the expression of the operator's or protocol's call a value
/// is moved or copied into (`SingleBody::operator_borrows_at`), as the
/// arrow and the dot name it: `s[0..i]` for `index()`.
fn operator_destination(body: &SingleBody, rec: Option<&ArrowRecord>, to: &crate::facts::draw_model::Endpoint) -> Option<String> {
    // (A call the facts name by its operator's symbol, `+`, keeps it: the
    // arrow and the logo say "The + operator", as COPY.R3's `()` test
    // keeps it for copies. D52's symbol match, `[]`, is for the lend and
    // release sentences, cx-rv3-intR4.)
    let callee = super::endpoint_callee(&body.model, to)?;
    if !callee.chars().all(|c| c.is_alphanumeric() || c == '_') { return None; }
    let rec = rec?;
    rec.at.iter().cloned().chain(rec.effect.as_ref().map(|e| e.occurrence.at))
        .find_map(|at| body.operator_borrows_at.get(&(at, to.clone())))
        .and_then(|(_, expression)| expression.clone())
}

// (A synthetic record for a reference to a constant, `LoanInfo::is_constant`:
// borrowck issues no loan for it and no place is borrowed, so no text owes
// (or may state) a lender, a loan or its end for it; cal1o C001/C007/C033,
// c6_10.)

// ---------------------------------------------------------------------------
// What the drawn place is.
// ---------------------------------------------------------------------------

impl ContractState {
}

impl ContractState {
}

// ---------------------------------------------------------------------------
// Strokes and brackets.
// ---------------------------------------------------------------------------

/// The rules for a stroke (or a reference's bracket) from `row` on `leg`
/// in the drawn state `state`.
impl ContractState {

}

/// End obligations belong to the resolved occurrence, including its path.
/// A generic end sentence cannot substitute for the reason or identify a
/// different outgoing edge on a combined mark.
/// D41.1: an end only a macro's own panicking leg reaches (`assert_eq!`'s
/// failure path and its unwind) is unwind narration: nothing is owed about
/// it unless `RV_UNWIND_NOTES=1` (`single::panic_leg_note`).
fn macro_panic_end(body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence) -> bool {
    !super::unwind_notes() && super::on_panic_leg(body, end) && (super::in_macro(end) || body.model.release_notes.iter()
        .any(|n| n.ends.iter().any(|&i| std::ptr::eq(&body.model.ends[i], end)) && matches!(n.condition, crate::facts::draw_model::ReleaseCondition::MacroAlternative)))
}

impl ContractState {

fn end_path_requirements(&self, body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, m: &mut Mark, kind: &'static str) {
    if self.with_index(body.function.body, |ix| ix.evidence.unrun_blocks.contains(&end.occurrence.at.block)).unwrap_or(false) { return; }
    // A switch result placed on the source test's row needs a condition;
    // an end placed inside its selected arm is already located by that row.
    let shared_boundary = self.with_index(body.function.body, |ix|
        ix.evidence.decision_rows.get(&end.occurrence.at) == Some(&m.line)).unwrap_or(false);
    if end.path.as_ref().is_some_and(|p| p.kind == crate::facts::draw_model::PathKind::IteratorExhausted) {
        m.required.push(req("G3", kind, "end_path", &["iterator", "exhausted"]));
        return;
    }
    // (F2: a guard's false edge is named by the guard, never by the arm
    // whose guard it is: that arm is the path not taken.)
    if let Some(words) = end.path.as_ref().filter(|p| p.kind == crate::facts::draw_model::PathKind::TestFails).and_then(|p| p.words.as_deref()) {
        let test = words.split('`').nth(1).unwrap_or("guard");
        m.required.push(req("G3", kind, "end_path", &[test]));
        return;
    }
    if end.qualify_path || end.conditional && shared_boundary {
        let arms = leg_arms(&end.leg);
        let mut labels: Vec<_> = arms.iter().filter_map(|(branch, arm)|
            body.path_labels.get(branch)?.get(*arm).cloned()).collect();
        // An unambiguous inner arm already identifies the route. Retain
        // ancestors only when another branch on this row uses that label.
        if let (Some((branch, _)), Some(label)) = (arms.last(), labels.last()) {
            let ambiguous = body.path_labels.iter().any(|(other, paths)| other != branch
                && body.model.branch_rows.get(other).is_some_and(|(fork, _)| *fork == Some(m.line))
                && paths.contains(label));
            if !ambiguous { labels = vec![label.clone()]; }
        }
        if !labels.is_empty() {
            m.required.push(req("G3", kind, "end_path", &labels.iter().map(|l| path_label_words(l)).collect::<Vec<_>>()));
        } else {
            m.info.push("G3: outgoing edge has no source path label".to_owned());
        }
    }
}
}

/// What a sentence names an arm's path by: its label, or for an `if` with
/// no `else` (D71.3) its clause, "If the condition is false" ("If the
/// pattern doesn't match" for an `if let`).
fn path_label_words(label: &str) -> &str {
    crate::svg_generator::data::no_else_case(label).map_or(label, |case| case.strip_prefix("the ").unwrap_or(case))
}

// ---------------------------------------------------------------------------
// Dots.
// ---------------------------------------------------------------------------

/// The facts on `row` about this dot's place, of the effect kinds its
/// boundaries draw (`members`' effects; all of them for a dot with none,
/// a join's or a fork's).
impl ContractState {

/// G1: no field of an enum-typed place in the body (S072/S080: `o.0` for
/// the Some payload of `o: Option<&mut String>`), by the MIR types of the
/// mark's body.
fn enum_forbidden(&self, m: &mut Mark, kind: &'static str, body: rustc_hir::def_id::DefId) {
    let paths: Vec<String> = self.with_index(body, |ix| ix.evidence.enum_paths.iter().cloned().collect()).unwrap_or_default();
    if !paths.is_empty() {
        m.forbidden.push(req("G1", kind, "enum_field", &paths.iter().map(String::as_str).collect::<Vec<_>>()));
    }
}

}

/// A stop bar: an arm that never reaches its join. The contract asks
/// nothing of it beyond G1/G6.
impl ContractState {

// ---------------------------------------------------------------------------
// Arrows.
// ---------------------------------------------------------------------------

/// A drawn arrow: the model's `arrow` (with its MIR record) as the arrow
/// pass draws it, between `from` and `to` as the SVG names them.
fn arrow(&mut self, body: &SingleBody, arrow: &Arrow, rec: Option<&ArrowRecord>, from: &str, to: &str, line: usize, copied: bool, table: &crate::facts::table::StateTable) {
    let caller = to == "the caller" || matches!(arrow, Arrow::Return { .. });
    let (kind, fact, args): (&'static str, &'static str, Vec<String>) = match arrow {
        _ if caller => ("arrow:return", if copied { "copied" } else { "moved_or_ref" }, vec![]),
        Arrow::Move { .. } if copied => ("arrow:copy", "copied", vec![]),
        Arrow::Move { .. } => ("arrow:move", "moved", vec![]),
        Arrow::Copy { .. } => ("arrow:copy", "copied", vec![]),
        // (D36: `x = y;` of a shared reference reads as the copy it is.)
        Arrow::Borrow { .. } if rec.is_some_and(|r| r.copied_reference.is_some()) => ("arrow:copy", "copied", vec![]),
        // (sp2: a closure's unique capture of `*r` is its mutable reborrow of
        // what r points to, `&mut (*r)`; a unique capture of the binding
        // itself, `p[] -> UniqueImmutable`, is immutable.)
        Arrow::Borrow { kind, .. } => ("arrow:borrow", "reference", vec![if *kind == "mut"
            || *kind == "unique" && rec.and_then(|r| r.place_label.as_deref()).is_some_and(|l| l.starts_with('*')) { "mut".to_owned() } else { "shared".to_owned() }]),
        Arrow::Release { .. } => ("arrow:release", "released", vec![]),
        Arrow::Return { .. } => ("arrow:return", "moved_or_ref", vec![]),
    };
    let mut m = Mark {
        elem: rv_attrs::ARROW, var: crate::expr_visitor_utils::display_text(from), to: Some(crate::expr_visitor_utils::display_text(to)),
        line, fn_line: body.fn_line, ..Default::default()
    };
    if let Some(rec) = rec.filter(|r| !r.ends.is_empty()) {
        let ends: Vec<_> = rec.ends.iter().map(|&i| &body.model.ends[i]).collect();
        m.info.push(format!("REL.arrow {}", serde_json::json!({
            "body": rec.body, "effect": rec.effect, "ends": ends,
        })));
        for end in ends { self.end_path_requirements(body, end, &mut m, kind); }
    }
    m.kinds.push(kind);
    // (A call's result into a variable or back to the caller: what the
    // call returns is the source; moved or copied says nothing more there.)
    let from_call = rec.is_some_and(|r| r.from_call.is_some());
    if from_call && !matches!(arrow, Arrow::Release { .. } | Arrow::Borrow { .. }) {
        m.required.push(req("ARROW.R1", kind, "result", &[]));
    } else {
        m.required.push(Req { rule: "ARROW.R1", kind, fact, args });
    }
    // The exact source: the projected place the record names (`*r`, `p.a`).
    let source = match rec.and_then(|r| r.place_label.as_deref()).filter(|_| rec.is_some_and(|r| r.projected)) {
        Some(label) if label.starts_with('*') && matches!(arrow, Arrow::Copy { .. } | Arrow::Move { .. }) => Some(("pointee", label.trim_start_matches('*').to_owned())),
        _ => None,
    };
    match source {
        Some((fact, arg)) => m.required.push(req("ARROW.R2", kind, fact, &[&arg])),
        None => if let Some(e) = operator_endpoint(body, rec.and_then(|r| r.producer_at())).filter(|_| from_call)
            .or_else(|| endpoint(from)).filter(|_| !matches!(arrow, Arrow::Release { .. })) { m.required.push(req("ARROW.R2", kind, "name", &[&e])); },
    }
    match arrow {
        Arrow::Release { holder, lender, .. } => {
            if let Some(h) = holder.as_ref().and_then(|h| endpoint(body.model.endpoint_wording(h))) { m.required.push(req("ARROW.R2", kind, "name", &[&h])); }
            use crate::facts::draw_model::{Endpoint, Lender};
            let lender = match lender {
                Some(Lender::Column(c @ Endpoint::Place(_)) | Lender::Deref(c @ Endpoint::Place(_))) => endpoint(body.model.endpoint_wording(c)),
                Some(l) if l.is_caller() => Some("<caller>".to_owned()),
                _ => None,
            };
            if let Some(l) = lender { m.required.push(req("ARROW.R3", kind, "name", &[&l])); }
            if let Arrow::Release { holder: Some(holder), .. } = arrow {
                // (Known only where the holder can hold this loan alone: one
                // lender among what it holds, G5.)
                // (A holder's old value overwritten on this row, which the
                // facts don't prove held this loan, may refer to either
                // lender: a definite new loan stored on the same row proves
                // nothing about it, and the hedge is justified, F025/F038.)
                let live: Vec<_> = body.model.records_of(arrow)
                    .flat_map(|r| &r.ends).flat_map(|&i| body.model.ends[i].holders.iter())
                    .filter(|h| holder.place() == Some(&h.place.id()) && h.live).collect();
                let held = live.iter().any(|h| h.proven) && !live.iter().any(|h| h.reassigned_here && !h.proven);
                // (lfM, R1/G5: nor where the holder can refer to one of
                // several lenders ending together, `1 => q = &e` beside the
                // `_` arm that keeps `&d`: proven on one path only, each
                // lender's end keeps the hedge, as the renderer's
                // `possible_lenders`.)
                let end_row = body.model.records_of(arrow).flat_map(|r| &r.ends).map(|&i| body.model.ends[i].row).next();
                let holder_places: Vec<_> = live.iter().map(|h| h.place.id()).collect();
                let alternatives = end_row.is_some_and(|r| !super::single::possible_lenders(body, table, body.model.endpoint_wording(holder), &holder_places, false, r, true).is_empty());
                if held && !alternatives { m.forbidden.push(req("ARROW.F1", kind, "hedge", &[])); }
            }
        }
        _ if caller => m.required.push(req("ARROW.R3", kind, "name", &["<caller>"])),
        // (D19/D52: into an operator's or a protocol's call, its construct.)
        Arrow::Move { to: into, .. } | Arrow::Copy { to: into, .. } if operator_destination(body, rec, into).is_some() =>
            m.required.push(req("ARROW.R3", kind, "name", &[&operator_destination(body, rec, into).unwrap_or_default()])),
        _ => if let Some(e) = endpoint(to) { m.required.push(req("ARROW.R3", kind, "name", &[&e])); },
    }
    m.forbidden.push(req("G1", kind, "mir_name", &mir_spelled_bindings(body).iter().map(String::as_str).collect::<Vec<_>>()));
    self.enum_forbidden(&mut m, kind, body.function.body);
    m.forbidden.push(req("G6", kind, "later_row", &[&line.to_string()]));
    evidence::arrow(self, body, arrow, rec, table, &mut m);
    self.push_mark(m);
}

/// A parameter's entry arrow: its value comes from the caller.
fn param_arrow(&mut self, body: &SingleBody, param: &str, line: usize) {
    let var = crate::expr_visitor_utils::display_text(param);
    let mut m = Mark { elem: rv_attrs::ARROW, var: "caller".to_owned(), to: Some(var.clone()), line, fn_line: body.fn_line, ..Default::default() };
    m.kinds.push("arrow:param");
    m.required.push(req("ARROW.R2", "arrow:param", "name", &["<caller>"]));
    m.required.push(req("ARROW.R3", "arrow:param", "name", &[&var]));
    m.forbidden.push(req("G1", "arrow:param", "mir_name", &mir_spelled_bindings(body).iter().map(String::as_str).collect::<Vec<_>>()));
    self.push_mark(m);
}

/// The transfer census for one body (D53): every runtime transfer the
/// model inventories (`BodyModel::transfer_inventory`, by effect identity),
/// by class: a move, a copy, a store into a static, a loan's start, its end,
/// and a parameter's part arriving from the caller. Each owes a typed
/// statement. Against the model's arrows for it (`ArrowRecord::effect`, and
/// the call it stages an operand for, `ArrowRecord::operand_of`) and what the
/// arrow pass did with each (`drawn`; `skipped`, and why): a drawn arrow
/// states it. Exempt: code that never runs (D46.2) and a `Copy` operand of an
/// operator, a condition or `?` (answer 3, D51), decided at its MIR
/// occurrence or at the MIR use of the temporary it is copied into. Any other
/// transfer is folded: a mark must state its kind and, where the model knows
/// it, its other endpoint (G4, D13), on its row or where D46's homes put it,
/// which the coverage check verifies. A transport the renderer attached to
/// its exact carrying mark (`transport`) is checked on that mark only.
pub(super) fn transfers(&mut self, body: &SingleBody, table: &StateTable, drawn: &BTreeSet<Arrow>, skipped: &BTreeMap<Arrow, &'static str>, panel: &dyn Fn(usize) -> Option<usize>, undrawn: &dyn Fn(&crate::facts::PlaceId) -> bool) {
    use crate::facts::draw_model::transfer_census::Consumer;
    let census_req = |fact: &'static str, args: &[&str]| req("CENSUS.TRANSFER", "census:transfer", fact, args);

    for crate::facts::draw_model::InventoryTransfer { row, from, to, how: transfer, loan_kind, id, runs, consumer } in &body.model.transfer_inventory {
        let (row, transfer, loan_kind) = (*row, *transfer, *loan_kind);
        // (clos1: the code of a closure created only where nothing runs
        // never runs.)
        let runs = &(*runs && !body.never_created);
        match transfer {
            "end" => { self.loan_end(body, table, drawn, panel, row, from, to, id, *runs, &census_req); continue }
            "param" => { self.param_arrival(body, panel, row, to, id, &census_req); continue }
            _ => {}
        }
        // (A value the fact layer gives to a compiler temporary: where the
        // MIR takes it, `Consumer`.)
        let consumed = consumer.as_ref();
        let class = if matches!(consumed, Some(Consumer::Static { .. })) { "store" } else { transfer };
        let Some(f) = endpoint(from) else {
            // (A compiler temporary's own value: a call's result or an
            // expression's, which the result and store censuses state.)
            self.push_census(Census {
                rule: "CENSUS.TRANSFER", fn_line: body.fn_line, var: String::new(), lines: panel(row).into_iter().collect(), required: None,
                from: None, to: endpoint(to), status: Some(format!("{class} placement:temporary_source")), effect: Some(id.clone()),
                disposition: Some("placement:temporary_source".to_owned()), why: None, targets: Vec::new(), target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles: Vec::new(), ..Default::default()
                });
            continue
        };
        let t = match consumed {
            Some(Consumer::Static { name, .. }) => Some(crate::expr_visitor_utils::display_text(name)),
            Some(Consumer::Caller) => Some("<caller>".to_owned()),
            Some(Consumer::Call(callee)) => endpoint(&format!("{callee}()")),
            _ => endpoint(to),
        };
        let own: Vec<&ArrowRecord> = body.model.arrow_records.iter().filter(|r| r.effect.as_ref() == Some(id)).collect();
        // (A call the desugaring makes, by this effect's own records' MIR
        // protocol: the student wrote its source, not the call.)
        let written: Result<String, &'static str> = match own.iter().find_map(|r| r.protocol.or(r.from_protocol)) {
            Some(protocol) if to.ends_with("()") => Err(protocol),
            _ => match consumed {
                Some(Consumer::Protocol(tag)) => Err(*tag),
                _ => t.clone().ok_or("unnamed"),
            },
        };
        // (An operand staged for a call is the call's own transfer.)
        let consumer: Vec<&ArrowRecord> = own.iter().flat_map(|r| &r.operand_of)
            .flat_map(|(call, operand)| body.model.arrow_records.iter().filter(move |c| c.effect.as_ref().is_some_and(|e|
                e.occurrence == *call && e.slot == crate::facts::effects::EffectSlot::Operand(*operand))))
            .collect();
        let recs: Vec<&ArrowRecord> = own.iter().copied().chain(consumer.iter().copied()).collect();
        // G4: a transport of this effect (the flow service's, by its fact
        // effects) owes its clause on the statement tagged with it
        // (`transport_targets`). S5e: built from the model; whether its
        // statement was placed is the final SVG's (`homes_from_svg` falls
        // back to the item built without it when none was).
        let transports = transport_targets(body, |t| t.proof.effects.contains(id));
        let build = |transport: Option<Vec<FoldTarget>>| -> Census {
        // A missing V1 transfer arrow says nothing about whether the
        // effect needs text. Only a Copy operator input qualifies for
        // C2. In particular conditions are required in V2.
        let operand_placement = |reason: &str| {
            if transfer == "copy" && reason == "operator" {
                "exempt:operator".to_owned()
            } else {
                format!("placement:{reason}")
            }
        };
        let exemption = body.model.transfer_exemptions.iter().find(|(at, _)| *at == id.occurrence).map(|(_, why)| *why);
        let mut why = None;
        let status = match (&t, &written) {
            _ if !runs => "exempt:not_runtime".to_owned(),
            // (An operator's or a condition's operand copy, by its MIR
            // statement or call source: no teaching fact, answer 3.)
            _ if let Some(reason) = exemption => operand_placement(reason),
            // (D51: a Copy operand fed to `?`, `Try::branch`'s argument, is
            // an operator's operand too.)
            _ if transfer == "copy" && self.with_index(body.function.body, |ix| ix.evidence.try_branch_calls.contains(&id.occurrence.at)).unwrap_or(false) => "exempt:operator".to_owned(),
            // (The same, where the copy goes into a temporary the operator,
            // the condition or the `?` then reads.)
            _ if let (true, Some(Consumer::Operand(why))) = (transfer == "copy", consumed) => operand_placement(why),
            // (A copy nothing reads, the value of `o?;`: it goes to no place.)
            _ if transfer == "copy" && matches!(consumed, Some(Consumer::Discarded)) => "placement:discarded".to_owned(),
            // (fx9: the source is a variable the fixture leaves undrawn.)
            _ if own.iter().filter_map(|r| r.source_place.as_ref()).any(undrawn) => "placement:undrawn_source".to_owned(),
            _ if matches!(consumed, Some(Consumer::SelfCall)) => "folded:self_call".to_owned(),
            (None, _) => "dest_unnamed".to_owned(),
            (Some(t), _) if *t == f => "folded:self_call".to_owned(),
            (Some(_), _) if recs.iter().any(|r| drawn.contains(&r.arrow)) => "drawn".to_owned(),
            (Some(t), _) if t == "<caller>" && body.model.return_is_unit => "folded:unit_return".to_owned(),
            _ if transport.is_some() => "folded:transport".to_owned(),
            (Some(t), _) if t.ends_with('!') => "folded:macro".to_owned(),
            (Some(_), Err(why)) => format!("folded:{why}"),
            (Some(_), Ok(_)) => {
                if let Some(p) = recs.iter().find_map(|r| r.protocol) {
                    format!("folded:{p}")
                } else if super::protocol_in(body, recs.iter().copied(), row, to).is_some() || super::protocol_in(body, recs.iter().copied(), row, from).is_some() {
                    "folded:protocol".to_owned()
                } else if recs.iter().any(|r| r.staged_branch_result) {
                    "folded:staged".to_owned()
                } else if recs.is_empty() {
                    "no_model_arrow".to_owned()
                } else {
                    why = Some(recs.iter().find_map(|r| skipped.get(&r.arrow)).copied().unwrap_or("not_converted").to_owned());
                    "not_drawn".to_owned()
                }
            }
        };
        // tr2: where the reference a borrow makes is kept, when that isn't
        // its written destination (`stored_keepers`): the holder role.
        let loan = recs.iter().filter_map(|r| r.loan).chain(match &id.slot {
            crate::facts::effects::EffectSlot::Loan(l) => Some(l.loan), _ => None }).next();
        let keepers = if loan_kind.is_some() {
            let calls = recs.iter().filter(|r| r.loan == loan).filter_map(|r| match &r.arrow {
                Arrow::Borrow { holder, .. } => holder.call_at(),
                _ => None,
            }).collect::<BTreeSet<_>>();
            stored_keepers(body, row, &calls, loan)
        } else { Vec::new() };
        let kept_elsewhere = !keepers.is_empty() && t.as_ref().is_none_or(|t| !keepers.contains(t));
        let exempt = ((status.starts_with("exempt:") || status.starts_with("placement:"))
            || matches!(status.as_str(), "drawn" | "folded:self_call" | "folded:unit_return"))
            && !(status == "drawn" && kept_elsewhere);
        let (src_role, dst_role) = if loan_kind.is_some() { ("lender", "holder") } else { ("source", "destination") };
        // (tr3, D22: a `?`'s success value, the desugaring's `Continue(val)`
        // binding, is stated on the `?`'s note, which names the construct
        // and where the value goes, never the binding.)
        let try_payload = own.iter().any(|r| r.source_place.as_ref().is_some_and(|p| p.projection.is_empty() && body.try_payloads.contains_key(&p.local)));
        let kind = match loan_kind {
            Some(k) => census_req("borrowed", &[if k.exclusive() { "mut" } else { "shared" }]),
            None => census_req(if transfer == "move" { "moved" } else { "copied" }, &[]),
        };
        // tr2: a transfer owes a sentence tagged with its effect naming each
        // of its roles (`RoleReq`), not a phrase on a nearby mark; only a
        // transport the renderer attached to its exact carrying mark is
        // still checked on that mark.
        let mut roles: Vec<RoleReq> = Vec::new();
        let targets = if exempt { Vec::new() } else if let Some(transport) = transport { transport }
        else if let (true, Some(t)) = (try_payload && status == "folded:try", t.as_ref().filter(|t| to.ends_with("()") || t.starts_with('<'))) {
            // (The `?`'s own note names the construct and where the value goes.)
            let _ = &kind;
            roles = vec![role(src_role, vec!["`?`".to_owned(), "?".to_owned(), f.clone()]), role(dst_role, vec![t.clone()])];
            Vec::new()
        }
        else if let Some(protocol) = written.as_ref().err().copied().filter(|p| status == format!("folded:{p}")) {
            // (A desugared protocol's call: the student wrote its source,
            // not the call. Its source's mark states it in those terms.)
            // (tr2: its source, and the construct that takes it.)
            let construct: &[&str] = match protocol {
                "for-loop" => &["`for` loop", "iterator", "each element"],
                "try" => &["`?`", "?"],
                "closure-call" => &["closure call", "call to", "the call"],
                "index" => &["indexing", "index", "element"],
                "deref" if transfer == "move" => &[],
                "deref" => &["Deref", "DerefMut", "deref coercion", "dereferences"],
                _ => &[],
            };
            let _ = census_req("protocol_transport", &[&f, transfer, protocol]);
            roles = vec![role(src_role, vec![f.clone()])];
            if !construct.is_empty() { roles.push(role("callee", construct.iter().map(|c| (*c).to_owned()).collect())); }
            Vec::new()
        } else {
            // The words a dot names the other endpoint with: the place or
            // call, or the aggregate it goes into (`a tuple`). None known:
            // the kind alone (say less).
            let mut destinations: Vec<String> = t.iter().cloned().collect();
            // (The caller, in words: "returned to the caller", clos1.)
            if t.as_deref() == Some("<caller>") { destinations.push("caller".to_owned()); }
            if let Some(Consumer::Aggregate(built)) = consumed { destinations.push(built.clone()); }
            // (A destination the facts name in words, `the Some payload of
            // o`: those words.)
            if t.is_none() && !to.is_empty() && !to.starts_with('<') { destinations.push(crate::expr_visitor_utils::display_text(to)); }
            // (D23: a loan a `match` or `if let` makes for its scrutinee is
            // held by that construct where no binding holds it yet.)
            if let Some(construct) = recs.iter().filter_map(|r| r.loan).chain(match &id.slot {
                crate::facts::effects::EffectSlot::Loan(l) => Some(l.loan), _ => None }).find_map(|l| body.scrutinee_loans.get(&l)) {
                destinations.push((*construct).to_owned());
            }
            // (D19: an operator's borrow, named by the expression written.)
            if let Some((method, expression)) = loan_kind.and_then(|_| operator_borrow_at(body, id.occurrence.at, &if to.ends_with("()") { to.clone() } else { format!("{to}()") })) {
                destinations = vec![expression.clone().unwrap_or_else(|| crate::svg_generator::hover_messages::operator_borrower(method, None))];
                destinations.extend(crate::facts::draw_model::operator_symbol_of(method).map(str::to_owned));
            }
            destinations.extend(recs.iter().filter_map(|r| r.destination_label.as_ref().map(|p| p.to_plain())));
            // (A union of holders names those that hold this loan.)
            let loans: BTreeSet<usize> = recs.iter().filter_map(|r| r.loan).collect();
            for d in &mut destinations {
                if d.contains('|') && !loans.is_empty() {
                    *d = super::current_holders(body, table, body.function, d, &loans).join("|");
                }
            }
            destinations.sort();
            destinations.dedup();
            // (tr2: its source, and where it goes: the place a borrow's
            // reference is kept, `stored_keepers`, where that isn't the
            // written destination. A value `?` or a `for` loop hands over
            // comes from the written construct, not the compiler's binding.)
            let mut sources = vec![f.clone()];
            if matches!(status.as_str(), "folded:try" | "folded:for-loop") {
                sources.extend(["`?`", "payload", "iterator", "item"].map(str::to_owned));
            }
            let _ = &kind;
            roles = vec![role(src_role, sources)];
            let destinations = if kept_elsewhere { keepers.clone() } else { destinations };
            if !destinations.is_empty() { roles.push(role(dst_role, destinations)); }
            Vec::new()
        };
        // (tr2: a drawn arrow of the effect names its own two ends. S5e: on
        // the line the final SVG draws it, `homes_from_svg`.)
        if status == "drawn" {
            let line = panel(row).unwrap_or(0);
            for r in roles.iter_mut() {
                let by_arrow = if r.role == src_role { Some(f.clone()) } else { t.clone() };
                if let Some(n) = by_arrow.filter(|n| r.names.contains(n)) { r.stated.push(("arrow".to_owned(), f.clone(), line, n)); }
            }
        }
        // (D53: a listed limitation, by its fact: the source is the `?`
        // desugaring's binding, or the read goes through a union's field.)
        // (Only where no destination is named: a named one, a model arrow
        // not drawn, stays owed.)
        let limitation = (status == "dest_unnamed").then(|| {
            let source = own.iter().find_map(|r| r.source_place.as_ref()).or(match &id.slot {
                crate::facts::effects::EffectSlot::Place(p) => Some(p), _ => None });
            if source.is_some_and(|p| body.try_payloads.contains_key(&p.local)) { Some("try_value") }
            else if body.model.union_reads.contains(&id.occurrence.at) { Some("union_field") }
            else { None }
        }).flatten();
        // CR14 (O23): a transfer folded into a mark (the indexing's ƒ, a
        // protocol's source dot) whose destination is a drawn place is
        // stated where that place is: its own mark on the transfer's row.
        // A fold whose destination has no mark there (`&v\n[0]`, whose
        // `[]` ƒ was on v's column a row above first's) is unresolved.
        let fold_dest = (status.starts_with("folded:") && !matches!(status.as_str(), "folded:self_call" | "folded:unit_return" | "folded:transport"))
            .then(|| t.clone()).flatten()
            .filter(|_| own.iter().any(|r| body.model.destination_model(r).is_some()) && !own.iter().flat_map(|r| &r.to_places).any(undrawn))
            .and_then(|t| Some((t, panel(row)?)));
        let off_target = fold_dest.as_ref().is_some_and(|_| !own.iter().filter_map(|r| body.model.destination_model(r)).any(|p| p.boundaries.iter().any(|b| b.row == row)));
        let disposition = if status == "drawn" { "emitted".to_owned() }
            else if off_target { format!("unresolved:fold_target({status})") }
            else if status.starts_with("folded:") || (status.starts_with("exempt:") || status.starts_with("placement:")) { status.clone() }
            else { format!("unresolved:{status}") };
        Census {
            rule: "CENSUS.TRANSFER", fn_line: body.fn_line, var: f.clone(), lines: panel(row).into_iter().collect(), required: None,
            from: Some(f.clone()), to: t.clone(), status: Some(format!("{class} {status}")),
            effect: Some(id.clone()), disposition: Some(disposition),
            why, targets, target: None, producer: None, home: None, stmt: None, token: None, limitation, fold_dest, roles, ..Default::default()
            }
        };
        let mut c = build((!transports.is_empty()).then_some(transports));
        if c.status.as_deref().is_some_and(|s| s.ends_with(" folded:transport")) { c.fallback = Some(Box::new(build(None))); }
        self.push_census(c);
    }
    // (D53: a parameter the drawing shows whole has its own arrow from the
    // caller, `param_arrow`; one with no arrow drawn owes the statement on
    // its first dot.)
    for param in body.model.params.values().filter(|p| p.whole) {
        let name = &param.name;
        let Some(entry) = body.model.place_at(&param.place).and_then(|p| p.boundaries.iter().find(|b| b.structure == "fn_entry")) else { continue };
        let Some(line) = panel(entry.row) else { continue };
        let var = crate::expr_visitor_utils::display_text(name);
        let arrow = self.out.marks.iter().any(|m| m.fn_line == body.fn_line && m.kinds.contains(&"arrow:param") && m.to.as_deref() == Some(var.as_str()));
        // (The arrow is recorded where the renderer makes it; the check
        // finds it drawn, else reads the parameter's first dot.)
        let status = if arrow { "drawn" } else { "folded:statement" };
        // (tr2: a whole parameter's arrival has no fact effect of its own:
        // its entry dot's sentences are tagged `param:<name>`, the
        // `argument` origin of its identity.)
        let _ = census_req("from_caller", &[]);
        let targets: Vec<FoldTarget> = Vec::new();
        let mut roles = vec![role("source", vec!["caller".to_owned()]), role("destination", vec![var.clone()])];
        if arrow { for r in roles.iter_mut() { let n = r.names[0].clone(); r.stated.push(("arrow".to_owned(), var.clone(), line, n)); } }
        self.push_census(Census {
            rule: "CENSUS.TRANSFER", fn_line: body.fn_line, var: var.clone(), lines: vec![line], required: None,
            argument: crate::text_oracle::v2::enabled().then(||param.place.clone()),
            from: Some("<caller>".to_owned()), to: Some(var.clone()), status: Some(format!("param {status}")), effect: None,
            disposition: Some(if arrow { "emitted".to_owned() } else { status.to_owned() }), why: None, targets, target: None, producer: None, home: None, stmt: Some(crate::facts::draw_model::sites::body_stmt(body.function.body.index.as_u32(), &format!("param:{var}"))), token: Some(format!("param:{var}")), limitation: None, fold_dest: None, roles, ..Default::default()
            });
    }
    // (tr2: a `_` parameter's argument arrives from the caller with no
    // binding and no column: its header note, tagged `wild:<position>`.)
    for (position, _, _) in &body.wild_params {
        // (D58.4: or left out, implied by the caller's mark for the call, or
        // with no home: the final SVG's declaration, `homes_from_svg`.)
        let roles = vec![role("source", vec!["caller".to_owned()]), role("destination", vec!["`_`".to_owned(), "_".to_owned()])];
        self.push_census(Census {
            rule: "CENSUS.TRANSFER", fn_line: body.fn_line, var: "_".to_owned(), lines: vec![body.fn_line], required: None,
            from: Some("<caller>".to_owned()), to: Some("_".to_owned()), status: Some("param folded:statement".to_owned()), effect: None,
            disposition: Some("folded:statement".to_owned()), why: Some("wildcard parameter".to_owned()), targets: Vec::new(), target: None, producer: None, home: None,
            stmt: Some(crate::facts::draw_model::sites::body_stmt(body.function.body.index.as_u32(), &format!("wild:{position}"))), token: Some(format!("wild:{position}")), limitation: None, fold_dest: None, roles, ..Default::default()
            });
    }
    // Call results (the model's T1 transport, with no fact of their own):
    // each is drawn or stated at its destination's bind, or at the written
    // call's mark for a closure call (D13). Exempt: a macro's result its own
    // expansion takes (`format_args!` into `println!`), and a desugared
    // call's (`index`, `deref`, `next`, `branch`): the transfer census has
    // the written place's own effect.
    for (arrow_id, r) in body.model.arrow_records.iter().enumerate().filter(|(_, r)| r.effect.as_ref().is_none_or(|e| matches!(e.slot, crate::facts::effects::EffectSlot::Result)) && r.from_call.is_some() && r.call_result.is_some()) {
        let row = super::arrow_row(&r.arrow);
        let (callee, to) = match &r.arrow {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => (body.model.endpoint_wording(from).to_owned(), body.model.endpoint_wording(to).to_owned()),
            Arrow::Return { from, .. } => (body.model.endpoint_wording(from).to_owned(), "<return>".to_owned()),
            _ => continue,
        };
        let t = endpoint(&to);
        let macro_name = |n: &str| n.trim_end_matches("()").ends_with('!') || n.starts_with("$crate");
        let status = if drawn.contains(&r.arrow) { "drawn".to_owned() }
            else if r.callable.is_some() { "folded:closure-call".to_owned() }
            else if macro_name(&callee) && macro_name(&to) { "folded:macro_internal".to_owned() }
            else if let Some(p) = r.from_protocol.filter(|p| *p != "closure-call") { format!("folded:{p}") }
            else if r.staged_branch_result { "folded:staged".to_owned() }
            // (CR16, D13: a result handed to a string literal pattern's
            // comparison, `s.as_str()` into MIR's `eq`: the construct, not
            // a call, receives it.)
            else if r.protocol == Some("pattern") { "folded:pattern".to_owned() }
            else { format!("not_drawn:{}", skipped.get(&r.arrow).copied().unwrap_or("not_converted")) };
        let exempt = matches!(status.as_str(), "drawn" | "folded:macro_internal" | "folded:index" | "folded:deref" | "folded:for-loop" | "folded:try" | "folded:pattern");
        let mut targets = Vec::new();
        if !exempt {
            let producer = callee.rsplit("::").next().unwrap_or(&callee).to_owned();
            if let Some(c) = &r.callable {
                targets.push(FoldTarget { var: crate::expr_visitor_utils::display_text(c), line: None, mark: None, home: None, stmt: None, facts: vec![
                    req("CENSUS.RESULT", "census:result", "result", &[]),
                    Req { rule: "CENSUS.RESULT", kind: "census:result", fact: "names_any", args: vec![t.clone().unwrap_or_default()] },
                ] });
            }
            if let Some(t) = t.as_ref().filter(|t| !t.starts_with('<') && !to.ends_with("()")) {
                // (Its bind: at the store, which a multiline literal puts on
                // another row than the call.)
                let store_row = r.result_store.as_ref().and_then(|at| body.model.destination_model(r)
                    .and_then(|p| p.boundaries.iter().find(|b| b.at.is_some_and(|l| l == *at)))).map(|b| b.row)
                    .filter(|r| *r != row).and_then(panel);
                targets.push(FoldTarget { var: target_var(&to, t), line: store_row, mark: None, home: None, stmt: None, facts: vec![
                    req("CENSUS.RESULT", "census:result", "result", &[]),
                    Req { rule: "CENSUS.RESULT", kind: "census:result", fact: "names_any", args: vec![producer, "closure call".to_owned()] },
                ] });
            }
            // (Or the flow service's receipt of this call's result, on the
            // statement tagged with it, a staged producer's note included.)
            let at = r.call_result.as_ref().map(|o| &o.at);
            targets.extend(transport_targets(body, |t| t.producer.as_ref() == at));
        }
        // (D46: the call result's own statement, wherever it went: tagged
        // `result:<record>`. S5e: was the renderer's `home` record.)
        let home_stmt = result_stmt(body, &r.arrow);
        // Aggregate storage can be column-less. Verify its result statement
        // where D46 put it, including the producer and the exact temporary
        // expression, just as a named receiver's receipt is checked. (Only
        // where the final SVG has that statement, `homes_from_svg`.)
        if let Some((temp, stmt)) = r.destination_temp.as_ref().zip(home_stmt.as_ref()) {
            if let Some(source) = body.temp_sources.get(&temp.local) {
                // A store through a temporary reference names the actual
                // pointee when the entire Vec projection is known.
                let args = match r.at.and_then(|at| body.flow.slice_destination(&body.model, at, str::to_owned)) {
                    Some(place) => vec![callee.clone(), place],
                    None => vec![callee.clone(), "temporary".to_owned(), source.clone()],
                };
                targets.push(FoldTarget { var: String::new(), line: None, mark: None, home: None, stmt: Some(stmt.clone()), facts: vec![
                    req("CENSUS.RESULT", "census:result", "result", &[]),
                    Req { rule: "CENSUS.RESULT", kind: "census:result", fact: "names_all", args },
                ] });
            }
        }
        // (D58.4: whether the receipt it folds into is left out, implied by
        // the caller's mark for the call, is the final SVG's declaration:
        // `homes_from_svg`.)
        let (disposition, home): (String, Option<Home>) = (status.clone(), None);
        // CR14 (O23): a desugared call's result folds into the written
        // place's own transfer (`&v[0]`: v's borrow, which MIR takes in the
        // call's block for its receiver). That fold is resolved only where
        // the borrow is on the call's row, so the two are one statement
        // (a borrow on another row, `&v` and `[0]` on two lines, leaves the
        // call's result stated nowhere). The result's destination may be
        // bound on a later row (a slice pattern's `[x, rest @ ..]` in its
        // arm); its dot must be on the result's row (`fold_dest`, judged by
        // the test checker).
        let fold_target = matches!(status.as_str(), "folded:index" | "folded:deref").then(|| {
            let block = r.call_result.as_ref().map(|o| o.at.block);
            let row_lines: Vec<usize> = r.call_result.as_ref().and_then(|o| panel(o.row)).into_iter().collect();
            let rows: Vec<Vec<usize>> = self.out.census.iter()
                .filter(|c| c.rule == "CENSUS.TRANSFER" && c.fn_line == body.fn_line && c.status.as_deref().is_some_and(|s| s.starts_with("borrow"))
                    && c.effect.as_ref().is_some_and(|e| block == Some(e.occurrence.at.block)))
                .map(|c| c.lines.clone()).collect();
            // (A deref's result goes to the call it autoderefs for, `v.first()`:
            // its destination is that call, not a binding with a dot.)
            (!rows.is_empty() && !rows.contains(&row_lines), t.as_ref().filter(|_| status == "folded:index" && body.model.destination_model(r).is_some())
                .and_then(|t| Some((t.clone(), panel(row)?))))
        });
        let disposition = match &fold_target { Some((true, _)) => format!("unresolved:fold_target({status})"), _ => disposition };
        let fold_dest = fold_target.and_then(|(_, d)| d);
        self.push_census(Census {
            result_arrow: (r.effect.is_none() && crate::text_oracle::v2::enabled()).then_some((body.function.body.index.as_u32(), arrow_id)),
            rule: "CENSUS.RESULT", fn_line: body.fn_line, var: callee.clone(), lines: panel(row).into_iter().collect(), required: None,
            from: Some(callee), to: t, status: Some(format!("{} {status}", r.transfer)), effect: r.effect.clone(), disposition: Some(disposition), why: None, targets, target: None, producer: None,
            // (D46: a result no receiving call's mark on its row states, where it went.)
            // (D46.4: whether it, or the receipt it folds into, has none is
            // the final SVG's declaration, `homes_from_svg`.)
            home, stmt: None, token: None, limitation: None, fold_dest, roles: Vec::new(), stmts: home_stmt.into_iter().collect(), ..Default::default()
            });
    }
}

/// D53: a loan's end (a `BorrowEnd` fact) is stated on its lender's or
/// its holder's mark where the drawing puts the end, or where D46's homes
/// put its statement; a drawn release arrow states it. An end between two
/// compiler temporaries has no place of the program to state it on: the
/// temporaries' own census items (results, drops) cover them.
#[allow(clippy::too_many_arguments)]
fn loan_end(&mut self, body: &SingleBody, table: &StateTable, drawn: &BTreeSet<Arrow>, panel: &dyn Fn(usize) -> Option<usize>, row: usize, from: &str, to: &str,
    id: &crate::facts::effects::EffectId, runs: bool, census_req: &dyn Fn(&'static str, &[&str]) -> Req) {
    let loan = match &id.slot { crate::facts::effects::EffectSlot::Loan(l) => Some(l.loan), _ => None };
    let ends: Vec<usize> = body.model.ends.iter().enumerate().filter(|(_, e)| e.occurrence == id.occurrence && Some(e.loan) == loan).map(|(i, _)| i).collect();
    // (Where the drawing puts it: the row of the boundary the model
    // attaches it to, else its occurrence's, else the fact's.)
    let end_row = body.model.places.values().flat_map(|p| &p.boundaries).find(|b| b.ends.iter().any(|i| ends.contains(i))).map(|b| b.row)
        .or_else(|| ends.first().map(|&i| body.model.ends[i].row)).unwrap_or(row);
    let arrow = body.model.arrow_records.iter().any(|r| matches!(r.arrow, Arrow::Release { .. }) && r.ends.iter().any(|i| ends.contains(i)) && drawn.contains(&r.arrow));
    let (lender, holder) = (endpoint(from).filter(|l| !l.starts_with('<')), endpoint(to).filter(|h| !h.starts_with('<')));
    // (D14: a caller's loan doesn't end in the callee; there, the holder
    // stops using it, or never uses it, and the caller's borrow goes on.)
    let caller = matches!(&id.slot, crate::facts::effects::EffectSlot::Loan(l) if l.origin == "caller");
    // (STATIC.F1, D34: a constant's reference is no loan; nothing ends.)
    // (tr2: also a reborrow through a reference to constant data only,
    // `longest(.., string2)` with `string2 = "xyz"`: no variable is lent.)
    let constant = loan.and_then(|l| table.loan(body.function, l)).is_some_and(|info| info.is_constant())
        || ends.iter().any(|&i| matches!(&body.model.ends[i].lender, Some(crate::facts::draw_model::Lender::Deref(r))
            if body.model.ends[i].borrowed.as_ref().and_then(|p| super::reference_targets(body, p, row)).is_some_and(|(_, t)| !t.is_empty() && t.iter().all(|t| t.constant))));
    let ended = census_req(if caller { "caller_hold_end" } else { "loan_end" }, &[]);
    // (The holders the end resolves to, `EndOccurrence::holders`, else the
    // fact's own: a union `a|b` names several.)
    let mut holders: Vec<(String, String)> = ends.iter().flat_map(|&i| &body.model.ends[i].holders).filter(|h| !h.unused_store)
        .filter_map(|h| endpoint(&h.place.name).filter(|n| !n.starts_with('<')).map(|n| (h.place.name.clone(), n))).collect();
    // (A union of holders, the facts' `a|b`: each.)
    holders.extend(to.split('|').filter(|h| !h.ends_with("()") && !h.ends_with('!'))
        .filter_map(|h| endpoint(h).filter(|n| !n.starts_with('<')).map(|n| (h.to_owned(), n))));
    // (D14: a caller's loan is the holder's to stop using; its lender's
    // loan doesn't end here.)
    let lenders: Vec<(String, String)> = lender.iter().filter(|_| !caller && !from.ends_with("()") && !from.ends_with('!')).map(|l| (from.to_owned(), l.clone())).collect();
    // tr2: an end owes a sentence tagged with it naming its lender (the
    // caller, for a caller's loan, D14) and its holder: a place that held
    // the loan, the call it was passed to (it ends when that returns), or
    // the place whose use, store or drop ends it (`EndWhy`).
    let _ = &ended;
    let _ = &holders;
    // s4fix1 (Class 2): when every end at this occurrence is a pattern-failure
    // `LenderOnly` end whose direct holder binding was never initialized on
    // this path, do not require the tooltip to falsely name that unbound holder.
    let all_unbound = !ends.is_empty()
        && ends.iter().all(|&i| body.unbound_loan_ends.contains(&(body.model.ends[i].loan, body.model.ends[i].occurrence)));
    let mut holder_names: Vec<String> = if all_unbound {
        Vec::new()
    } else {
        ends.iter().flat_map(|&i| super::end_holder_names(body, table, &body.model.ends[i]))
            .filter_map(|h| endpoint(&h)).collect()
    };
    if !all_unbound && (to.ends_with("()") || to.ends_with('!')) {
        holder_names.extend(endpoint(to));
        // (A call as written, `(w.f)()`.)
        holder_names.push(crate::expr_visitor_utils::display_text(to.trim_end_matches("()")));
    }
    if !all_unbound {
        for &i in &ends {
            use crate::facts::draw_model::EndWhy;
            for why in &body.model.ends[i].why {
                match why {
                    EndWhy::Region(h) => holder_names.extend(endpoint(h)),
                    EndWhy::LastUse(h, _) | EndWhy::LastUsedAt(h, _) | EndWhy::Named(h, _) | EndWhy::Unused(h) | EndWhy::Replaced(h)
                        | EndWhy::Overwritten(h) | EndWhy::Dead(h) | EndWhy::Held(h) | EndWhy::Dropped(h, ..) | EndWhy::Exhausted(h) | EndWhy::TupleWhole(h, ..) | EndWhy::Killed(_, h, ..) => holder_names.extend(endpoint(&h.name)),
                    EndWhy::CallReturns(call, words) => { holder_names.extend(endpoint(call)); holder_names.extend(words.clone()); }
                }
            }
            if let Some(call) = &body.model.ends[i].call_return { holder_names.extend(endpoint(call)); }
        }
    }
    // (A loan a `for` loop's iterator keeps: the iterator holds it.)
    if loan.is_some_and(|l| table.loop_long_loans(body.function).contains(&l)) {
        holder_names.extend(["`for` loop's iterator", "iterator"].map(str::to_owned));
    }
    // (A desugared protocol's call by its construct, D52: `index_mut` is
    // the indexing, `next` the `for` loop.)
    let constructs: Vec<String> = holder_names.iter().flat_map(|h| match h.as_str() {
        "index" | "index_mut" => &["indexing"][..],
        "deref" | "deref_mut" => &["dereference", "deref"][..],
        "next" | "into_iter" => &["`for` loop", "iterator"][..],
        "branch" | "from_residual" => &["`?`"][..],
        "call" | "call_mut" | "call_once" => &["call"][..],
        _ => &[][..],
    }).map(|w| (*w).to_owned()).collect();
    holder_names.extend(constructs);
    // (A macro's own loan: the invocation, "inside this macro invocation".)
    if holder_names.iter().any(|h| h.ends_with('!')) { holder_names.push("macro".to_owned()); }
    holder_names.retain(|h| !h.starts_with('<') && !h.is_empty());
    // (The lender as its columns: a loan of `**d` borrows what d reaches,
    // the columns the end frees, `lent_columns`.)
    let mut lender_names: Vec<String> = lenders.iter().map(|(_, n)| n.clone()).collect();
    if !lender_names.is_empty() {
        lender_names.extend(ends.iter().flat_map(|&i| &body.model.ends[i].lent_columns).filter_map(|c| endpoint(c)));
        lender_names.extend(loan.and_then(|l| table.loan(body.function, l)).into_iter().flat_map(|i| &i.columns).filter_map(|p| body.model.place_model(p)).filter_map(|p| endpoint(&p.name)));
        // (A loan through a reference, `Lender::Deref`: the columns its end
        // frees, the places that reference reaches, as the end's sample
        // attaches them.)
        if ends.iter().any(|&i| matches!(body.model.ends[i].lender, Some(crate::facts::draw_model::Lender::Deref(_)))) {
            let held: BTreeSet<String> = holder_names.iter().cloned().collect();
            lender_names.extend(ends.iter().flat_map(|&i| &body.model.ends[i].columns).filter_map(|c| endpoint(c)).filter(|c| !held.contains(c)));
        }
        // (A loan through a reference: what that reference points to.)
        if let Some((_, targets)) = ends.iter().filter_map(|&i| body.model.ends[i].borrowed.as_ref()).find_map(|p| super::reference_targets(body, p, end_row)) {
            lender_names.extend(targets.iter().filter_map(|t| endpoint(&t.place.name)));
        }
    }
    let mut roles: Vec<RoleReq> = Vec::new();
    if caller { roles.push(role("lender", vec!["caller".to_owned()])); }
    else if !lender_names.is_empty() { roles.push(role("lender", lender_names)); }
    if !holder_names.is_empty() { roles.push(role("holder", holder_names)); }
    let targets: Vec<FoldTarget> = Vec::new();
    // (D41.1: an end only a macro's own panicking leg reaches, `assert_eq!`'s
    // failure path and its unwind, is unwind narration: stated only with
    // `RV_UNWIND_NOTES=1`, `single::panic_leg_note`.)
    let panic_leg = !ends.is_empty() && ends.iter().all(|&i| macro_panic_end(body, &body.model.ends[i]));
    // (lfM, R2: a reborrow through a reference killed at the reference's
    // storage end while its holder keeps the loan it was made through:
    // nothing is released; the base loan's end states it.)
    let raw_ptr_coercion = loan.and_then(|l| table.loan(body.function, l)).is_some_and(|i| i.to_raw_ptr);
    // (txfix8 item 1: a copy of a reference passed by value, `r.into_iter()`'s
    // implicit `&*r`: no call took a borrow; its end is no teaching fact.)
    let by_value = loan.and_then(|l| table.loan(body.function, l)).is_some_and(|i| i.by_value_argument);
    // The edge can run without this loan (None), but the issuing
    // constructor forces a different successor (Some). Keep the
    // effect in the census. It has no runtime release to describe.
    let excluded = !ends.is_empty() && ends.iter().all(|&i| body.model.ends[i].excluded_issue);
    let status = if !runs || excluded { "exempt:not_runtime" } else if constant { "exempt:constant" } else if raw_ptr_coercion { "placement:raw_ptr_coercion" }
        else if by_value { "placement:by_value_copy" } else if body.model.reborrow_kills.contains(id) { "placement:reborrow_kill" } else if arrow { "drawn" }
        else if panic_leg { "placement:unwind_note_off" }
        else if roles.is_empty() { "placement:temporaries" } else { "folded:statement" };
    // (A drawn release arrow names the holder it starts at and the lender
    // it ends at.)
    if arrow {
        let line = panel(end_row).unwrap_or(0);
        for r in roles.iter_mut() {
            let by_arrow = if r.role == "lender" { lender.clone() } else { holder.clone() };
            if let Some(n) = by_arrow.filter(|n| r.names.contains(n)) { r.stated.push(("arrow".to_owned(), n.clone(), line, n)); }
        }
    }
    // (D53's listed limitation: a caller's loan's holder end, D14, where
    // no mark on its row says it.)
    let unmarked = caller && status == "folded:statement";
    if status.starts_with("exempt:") || status.starts_with("placement:") { roles.clear(); }
    // (A co-holder given the loan's reference on the end's block and never
    // read, `x1` of `[x1, rest @ ..] => {}`: its borrow ends unused, here.)
    let unused: Vec<String> = ends.iter().flat_map(|&i| &body.model.ends[i].holders).filter(|h| h.unused_store)
        .map(|h| crate::expr_visitor_utils::display_text(&h.place.name)).collect();
    for h in unused.iter().filter(|_| status == "folded:statement" || status == "drawn") {
        let _ = census_req("unused_holder", &[h]);
        let targets: Vec<FoldTarget> = Vec::new();
        let roles = vec![role("holder", vec![h.clone()])];
        self.push_census(Census {
            rule: "CENSUS.TRANSFER", fn_line: body.fn_line, var: h.clone(), lines: panel(end_row).into_iter().collect(), required: None,
            from: Some(h.clone()), to: lender.clone(), status: Some("end folded:statement".to_owned()), effect: Some(id.clone()),
            disposition: Some("folded:statement".to_owned()), why: Some("unused co-holder".to_owned()), targets, target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles, ..Default::default()
        });
    }
    // (Named as its release arrow is drawn: from the holder to the lender.)
    self.push_census(Census {
        rule: "CENSUS.TRANSFER", fn_line: body.fn_line, var: lender.clone().or(holder.clone()).unwrap_or_default(), lines: panel(end_row).into_iter().collect(), required: None,
        from: holder.or_else(|| endpoint(to)), to: lender, status: Some(format!("end {status}")), effect: Some(id.clone()),
        disposition: Some(if status == "drawn" { "emitted".to_owned() } else { status.to_owned() }), why: None, targets, target: None, producer: None, home: None, stmt: None, token: None,
        // (D46.4: or `no_home`, by the final SVG's declaration, `homes_from_svg`.)
        limitation: unmarked.then_some("caller_hold_unmarked"), fold_dest: None, roles, ..Default::default()
        });
}

/// D53: a part of a parameter a pattern binds (`fn f(P { name, .. }: P)`)
/// arrives from the caller: its binding's mark on its row says so, or the
/// mark D46's homes put the statement on.
fn param_arrival(&mut self, body: &SingleBody, panel: &dyn Fn(usize) -> Option<usize>, row: usize, to: &str,
    id: &crate::facts::effects::EffectId, census_req: &dyn Fn(&'static str, &[&str]) -> Req) {
    let var = crate::expr_visitor_utils::display_text(to);
    // (tr2: a sentence tagged with it names the binding and the caller.)
    let _ = census_req("from_caller", &[]);
    let targets: Vec<FoldTarget> = Vec::new();
    let roles = vec![role("source", vec!["caller".to_owned()]), role("destination", vec![var.clone()])];
    self.push_census(Census {
        rule: "CENSUS.TRANSFER", fn_line: body.fn_line, var: var.clone(), lines: panel(row).into_iter().collect(), required: None,
        from: Some("<caller>".to_owned()), to: Some(var), status: Some("param folded:statement".to_owned()), effect: Some(id.clone()),
        disposition: Some("folded:statement".to_owned()), why: None, targets, target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles, ..Default::default()
        });
}
}

/// tr2: where the reference a borrow makes is kept when that isn't its
/// written destination: the receiver a call stores it in, by the call's
/// signature (`rows.push(&row)`, `w.push(first(rx))`: `rows`, `w`), or
/// what the reference it is stored through points to (`*el = &t1`: refs;
/// `*q = &v`: z). Empty where the destination keeps it.
fn stored_keepers(body: &SingleBody, row: usize, calls: &BTreeSet<Location>, loan: Option<usize>) -> Vec<String> {
    // Prefer the receiver of the actual borrowing call. A distinct
    // later call can store a returned reference in its own receiver.
    if let Some(stores) = loan.and_then(|l| body.model.stored_in_receiver.get(&l)) {
        let exact = stores.iter().any(|s| calls.contains(&s.at));
        let keepers: BTreeSet<_> = stores.iter().filter(|s| if exact { calls.contains(&s.at) }
            else { calls.iter().any(|&at| body.model.exec_order.strictly_can_reach(at, s.at)) })
            .filter_map(|s| endpoint(&s.receiver)).collect();
        if !keepers.is_empty() { return keepers.into_iter().collect(); }
    }
    let Some((_, targets)) = super::deref_store_targets(body, &body.model.arrow_records.iter().filter(|r| r.loan == loan && super::arrow_row(&r.arrow) == row).filter_map(|r| r.destination_place.clone()).collect::<Vec<_>>(), row) else { return Vec::new() };
    let mut out: Vec<String> = targets.iter().filter_map(|t| endpoint(&t.place.name)).collect();
    out.sort();
    out.dedup();
    out
}

/// S5e: the statement tags (`sites::transport_stmt` and its siblings) as
/// the census and the renderer spell them for a body.
pub(crate) fn transport_stmt(body: &SingleBody, index: usize) -> String {
    crate::facts::draw_model::sites::transport_stmt(body.function.body.index.as_u32(), index)
}

fn try_stmt(body: &SingleBody, id: &crate::facts::effects::EffectId) -> String {
    crate::facts::draw_model::sites::try_stmt(body.function.body.index.as_u32(), id)
}

fn result_stmt(body: &SingleBody, arrow: &Arrow) -> Option<String> {
    crate::facts::draw_model::sites::result_stmt(body.function.body.index.as_u32(), &body.model.arrow_records, arrow)
}

fn transport_runs(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer) -> bool {
    let effects: Vec<_> = body.model.transfer_inventory.iter().filter(|i| transfer.proof.effects.contains(&i.id)).collect();
    if effects.is_empty() { body.model.running.contains(&transfer.at.block) } else { effects.iter().any(|i| i.runs) }
}

/// The flow service's clause a transport owes: its kind, its source as its
/// statement names it (by type, D46.4) and its destination.
fn transport_req(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer) -> Req {
    // The MIR identity retains shadowed locals. The teaching words use the
    // renderer's display spelling of those locals.
    let source = super::typed_source(body, transfer, &|n: &str| n.to_owned()).unwrap_or_else(|| crate::expr_visitor_utils::display_text(&transfer.source));
    // (A destination's code spans, the `for` loop, are set in code font: no backticks in the text.)
    let destination = crate::expr_visitor_utils::display_text(&transfer.destination).replace('`', "");
    let (source, destination) = if super::aggregate_successes(body, transfer).is_some() {
        (super::successful_operand(&source), super::successful_operand(&destination))
    } else { (source, destination) };
    req("CENSUS.STORE", "census:receipt", "transport_clause", &[transfer.how, &source, &destination])
}

/// Every transport of the body (the flow service's, `BodyModel::transfers`,
/// and the `?` success values the census states as transports,
/// `super::try_transports`): its statement tag, the transfer and its row.
fn all_transports(body: &SingleBody) -> Vec<(String, crate::facts::draw_model::transfers::Transfer)> {
    let mut out: Vec<(String, crate::facts::draw_model::transfers::Transfer)> = body.model.transfers.iter().enumerate()
        .filter(|(_, t)| !super::transport_restated(body, t))
        .map(|(i, t)| (transport_stmt(body, i), t.clone())).collect();
    for t in super::try_transports(body) {
        let Some(id) = t.proof.effects.first() else { continue };
        out.push((try_stmt(body, id), t));
    }
    out
}

/// The runtime transports `select` picks, as fold targets: the statement
/// carrying each one's tag must state its clause.
fn transport_targets(body: &SingleBody, select: impl Fn(&crate::facts::draw_model::transfers::Transfer) -> bool) -> Vec<FoldTarget> {
    all_transports(body).into_iter().filter(|(_, t)| transport_runs(body, t) && select(t))
        .map(|(stmt, t)| FoldTarget { var: crate::expr_visitor_utils::display_text(&t.column), line: None, facts: vec![transport_req(body, &t)], stmt: Some(stmt), ..Default::default() })
        .collect()
}

impl ContractState {
/// CENSUS.STORE (S5e): every transport of the body owes its clause
/// (`transport_clause`) on the statement tagged with it, wherever the final
/// SVG put it. Built from the model; where the statement went is the
/// checker's to find (`data-rv-stmt`), and a statement left unplaced is
/// the final SVG's declaration (`data-rv-unplaced`, `homes_from_svg`).
pub(super) fn stores(&mut self, body: &SingleBody, panel: &dyn Fn(usize) -> Option<usize>) {
    for (stmt, transfer) in all_transports(body) {
        let required = transport_req(body, &transfer);
        let runs = transport_runs(body, &transfer);
        let (from, to) = (required.args[1].clone(), required.args[2].clone());
        let c = Census { rule: "CENSUS.STORE", fn_line: body.fn_line,
            var: crate::expr_visitor_utils::display_text(&transfer.column), lines: panel(transfer.row).into_iter().collect(), required: Some(required),
            from: Some(from), to: Some(to), status: Some(format!("{:?}", transfer.at)), effect: transfer.proof.effects.first().cloned(),
            disposition: Some(if runs { "verify:tagged" } else { "exempt:not_runtime" }.to_owned()),
            producer: transfer.producer.clone(), stmts: vec![stmt], ..Default::default() };
        self.push_census(c);
    }
}

/// The drop census and the note requirements for one body: every drop
/// that drops something must be stated on its place's marks at its row
/// (or exit row); a temporary's on that row's marks; each dead region,
/// loop and `let … else` gets its note (answers 4 and 5).
pub(super) fn body_census(&mut self, body: &SingleBody, table: &crate::facts::table::StateTable, panel: &dyn Fn(usize) -> Option<usize>) {
    self.out.identity.push(Identity {
        fn_line: body.fn_line, body: body.model.function.clone(), census: body.model.identity.clone(),
    });
    let panel_lines = |lines: Vec<usize>| -> Vec<usize> { lines.into_iter().filter_map(panel).collect() };
    let Some((regions, loops, let_else, checked)) = self.with_index(body.function.body, |ix| {
        let checked: Vec<rustc_hir::HirId> = ix.joins.iter().filter(|(_, (only, _))| *only).map(|(hir, _)| *hir).collect();
        (ix.dead_regions.clone(), ix.loops.clone(), ix.let_else.clone(), checked)
    }) else { return };
    for drop in &body.model.drop_records {
        let no_op = drop.how == crate::facts::schema::DropHow::NothingToDrop;
        let route = if drop.route == crate::facts::schema::DropRoute::Unwind { "unwind" } else { "normal" };
        let label = if drop.scope.is_some() || body.teaching.guard_drops.contains_key(&drop.id.occurrence.at) { "".to_owned() }
            else { crate::expr_visitor_utils::display_text(&drop.label).split_whitespace().collect::<Vec<_>>().join(" ") };
        // A scope fold states its refined outcome. Moving a no-glue field
        // can leave the raw fact partial while every droppable field remains.
        let how = drop.scope.as_ref().map_or(drop.how, |end| match end.effect {
            crate::facts::schema::ScopeDrop::Whole => crate::facts::schema::DropHow::Drops,
            crate::facts::schema::ScopeDrop::Remaining => crate::facts::schema::DropHow::DropsRest,
            crate::facts::schema::ScopeDrop::Conditional | crate::facts::schema::ScopeDrop::ByPath => crate::facts::schema::DropHow::DropsIfInit,
            _ => drop.how,
        });
        // D41: a drop only an unwind reaches is an optional note, off by
        // default: required only with `RV_UNWIND_NOTES=1`, or where the
        // unwind is the path's only way on (a panic the student wrote, not
        // one decided inside its own macro invocation, `assert!`).
        let written_panic = drop.id.occurrence.exit.and_then(|at| body.diverging.get(&at))
            .is_some_and(|(_, panics, checked)| *panics && checked.is_none());
        let optional = drop.route == crate::facts::schema::DropRoute::Unwind && !written_panic && !super::single::unwind_notes();
        let required = (!no_op && !optional).then(|| req("CENSUS.DROP", "census:drop", "drop_outcome",
            &[how.as_str(), route, &label, if drop.frees_box { "box" } else { "" }]));
        // (S5: where the drawing states it is no record of the renderer's:
        // the check finds the statements tagged with the drop's effect.
        // S5e: a drop only exits run, `ExitOnly`, the fact layer's drop at
        // the function's end that each early exit reaches, is stated by its
        // exits' own occurrences of that drop, as their exit dots say it.)
        let targets = Vec::new();
        let exit_stmts: Vec<String> = if drop.route == crate::facts::schema::DropRoute::ExitOnly {
            body.model.effect_ids.iter().map(|(e, _)| e).filter(|e| e.role == drop.id.role && e.slot == drop.id.slot
                && e.occurrence.at == drop.id.occurrence.at && e.occurrence.exit.is_some())
                .map(crate::facts::draw_model::sites::effect_stmt).collect()
        } else { Vec::new() };
        let disposition = if no_op && drop.static_use && crate::text_oracle::v2::enabled() { "checked_drop_use".to_owned() }
            else if no_op { "proven_no_op".to_owned() }
            else if optional { "optional:unwind_note_off".to_owned() }
            else { "owed".to_owned() };
        self.push_census(Census {
            rule: "CENSUS.DROP", fn_line: body.fn_line, var: crate::expr_visitor_utils::display_text(&drop.label),
            lines: panel_lines(vec![drop.row]), required, targets,
            from: None, to: None, status: None, effect: Some(drop.id.clone()),
            disposition: Some(disposition), why: Some(format!("route:{route};flag:{};projection:{:?}", drop.flag, drop.place.projection)), target: None, producer: None, home: None, stmt: None, token: None,
            limitation: None, fold_dest: None, roles: Vec::new(), stmts: exit_stmts, ..Default::default()
            });
    }
    // Dead regions: each connected region of checked code that never runs,
    // with the rows above and below it (a column's stroke or dot there is
    // beside it).

    for &(a, b) in &regions {
        let lines = panel_lines((a.saturating_sub(1)..=b + 1).collect());
        // (S5e: its note, wherever the final SVG put it, carries
        // `note:unreachable@<line>` for its own line.)
        let stmts = lines.iter().map(|&l| note_stmt(body.function.body.index.as_u32(), "note:unreachable", l)).collect();
        self.push_census(Census {
            rule: "NOTE.UNREACHABLE", fn_line: body.fn_line, var: String::new(), lines,
            required: Some(req("NOTE.UNREACHABLE", "note:unreachable", "never_runs", &[])), from: None, to: None, status: None,
            effect: None, disposition: None, why: None, targets: Vec::new(), target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles: Vec::new(), stmts, ..Default::default()
            });
    }
    for (a, b) in loops {
        let lines = panel_lines((a..=b).collect());
        let stmts = lines.iter().map(|&l| note_stmt(body.function.body.index.as_u32(), "note:loop", l)).collect();
        // (D58.4: a loop that draws nothing has nothing a pass of it shows:
        // one that always runs, with no code that never runs in it, whose
        // rows have no dot of its body in the final SVG, `homes_from_svg`.)
        let silent_rows = body.loop_notes.iter().find(|lp| lp.head == a && lp.always_enters)
            .filter(|lp| !body.dead_regions.iter().any(|r| lp.head <= r.rows.0 && r.rows.1 <= lp.end))
            .map(|lp| panel_lines((lp.head..=lp.end).collect()));
        // (vfix8, as D58.4's loops that draw nothing: a loop no pass of
        // which runs, its body's rows (the rows between its head and its
        // `}`, else all of it) wholly inside one region of code that never
        // runs. No pass happens to draw; that region's note says so.)
        let inner = if a + 1 < b { (a + 1, b - 1) } else { (a, b) };
        let never_runs = regions.iter().any(|&(lo, hi)| lo <= inner.0 && inner.1 <= hi);
        self.push_census(Census {
            rule: "NOTE.LOOP", fn_line: body.fn_line, var: String::new(), lines,
            required: Some(req("NOTE.LOOP", "note:loop", "one_pass", &[])), from: None, to: None, status: None,
            effect: None, disposition: None, why: None, targets: Vec::new(), target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles: Vec::new(), stmts,
            loop_home: Some(LoopHome { body: body.function.body.index.as_u32(), silent_rows, never_runs }), ..Default::default()
            });
    }
    for (line, names) in let_else {
        for n in names {
            self.push_census(Census {
                rule: "NOTE.CHECKED", fn_line: body.fn_line, var: n, lines: panel_lines(vec![line]),
                required: Some(req("NOTE.CHECKED", "note:checked", "checked", &["let_else"])), from: None, to: None, status: None,
                effect: None, disposition: None, why: None, targets: Vec::new(), target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles: Vec::new(), ..Default::default()
                });
        }
    }
    for line in checked.into_iter().filter_map(|hir| table.join_row(body.function.body, hir)) {
        // (A join in or beside a region that never runs: the region's
        // note, beside it, says so.)
        let lines = match regions.iter().find(|(a, b)| (a.saturating_sub(1)..=*b + 1).contains(&line)) {
            Some(&(a, b)) => (a.saturating_sub(1)..=b + 1).collect(),
            None => vec![line],
        };
        let lines = panel_lines(lines);
        // (Or the region's note beside it, which says the borrow checker
        // still checks that code.)
        let stmts = ["note:checked", "note:unreachable"].iter().flat_map(|k| lines.iter().map(move |&l| note_stmt(body.function.body.index.as_u32(), k, l))).collect();
        self.push_census(Census {
            rule: "NOTE.CHECKED", fn_line: body.fn_line, var: String::new(), lines,
            required: Some(req("NOTE.CHECKED", "note:checked", "checked", &["checked_join"])), from: None, to: None, status: None,
            effect: None, disposition: None, why: None, targets: Vec::new(), target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles: Vec::new(), stmts, ..Default::default()
            });
    }
}

}
