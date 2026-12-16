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

use crate::facts::draw_model::{BranchId, Leg};
use rustc_middle::mir::Location;
use crate::row_space::RowOf;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;

use super::*;
use crate::facts::draw_model::{Arrow, ArrowRecord, EffectKind as Fx, EndEndpoint, EndReason, Lender, ModelBoundary, Permission};
use crate::facts::schema::{Fact, LoanInfo};
use crate::facts::table::Cell;
use crate::svg_generator::hover_messages as hm;

#[path = "contract_evidence.rs"]
mod evidence;

#[path = "contract_marks.rs"]
mod marks;
pub(crate) use marks::{ArrowRef, MarkHandle};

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
    /// A dot's resolved loan-end qualifiers (the place, then each end that
    /// really ends a loan this place holds): what a "…'s borrow ends"
    /// clause may describe, for every continuing-loan rule.
    #[serde(skip)]
    pub end_args: Vec<String>,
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
    pub effect: Option<crate::facts::draw_model::EffectId>,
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
    pub vars: Vec<VarLite>,
    /// Every fact by row.
    /// Every fact by row, with its full MIR occurrence (M0 identity).
    pub facts: BTreeMap<usize, Vec<(Fact, crate::facts::Occurrence, Vec<String>)>>,
    pub dead_lines: BTreeSet<usize>,
    /// The regions of code that never run (`facts::notes::DeadRegion`).
    pub dead_regions: Vec<(usize, usize)>,
    /// Each loop's first and last line.
    pub loops: Vec<(usize, usize)>,
    /// Each `let … else` binding's store that runs: the row it is drawn
    /// on and the place it binds.
    pub let_else: Vec<(usize, Vec<String>)>,
    /// Each branch's join: whether only the borrow checker reaches it, and
    /// each incoming edge's states (`JoinEdge`: runs, place -> state).
    pub joins: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, (bool, Vec<(bool, BTreeMap<String, &'static str>)>)>,
}

/// The parts of a `VarInfo` the rules read.
#[derive(Clone)]
pub(crate) struct VarLite { pub name: String, pub local: usize, pub copy: bool, pub needs_drop: bool }

/// Explicit per-render coverage contract state (replaces `INDEX`, `OUT`,
/// and `SUPPRESSED` thread-locals).
#[derive(Default)]
pub(crate) struct ContractState {
    index: Vec<BodyIndex>,
    out: Output,
    suppressed: bool,
    /// geo7c: each drawn place's cell check, judged once the final SVG's
    /// strokes are known (`cells_from_svg`).
    pending_cells: Vec<PendingCells>,
}

/// geo7c: one drawn place's cell table, its branches and what the check
/// needs of its body, waiting for the strokes the final SVG draws for its
/// column (`hash`: the stroke handles' `h`).
pub(crate) struct PendingCells {
    pub hash: u64,
    pub function: String,
    pub place: String,
    pub cells: crate::facts::draw_model::cells::PlaceCells,
    pub branches: BTreeMap<crate::facts::draw_model::BranchId, crate::facts::draw_model::PlaceBranch>,
    pub cx: crate::facts::draw_model::cells::CheckContext,
}

impl ContractState {
pub(crate) fn enabled(&self) -> bool {
    !self.suppressed
        && std::env::var_os("RV3_CONTRACT").is_some_and(|v| v == "1")
}

/// geo7c: one drawn place's cell check, judged by `cells_from_svg`
/// (contract mode only).
pub(crate) fn push_cell_check(&mut self, check: PendingCells) {
    if self.enabled() { self.pending_cells.push(check); }
}

/// geo7c: judges each pending cell check against the strokes `svg` (the
/// final timeline) draws for its column (`marks::drawn_strokes`),
/// and records its report.
pub(crate) fn cells_from_svg(&mut self, svg: &str) {
    use crate::facts::draw_model::cells;
    if !self.enabled() { self.pending_cells.clear(); return; }
    let drawn = marks::drawn_strokes(svg);
    for p in std::mem::take(&mut self.pending_cells) {
        let strokes = drawn.get(&p.hash).map_or(&[][..], Vec::as_slice);
        let (found, accepted) = cells::consistency(&p.cells, &p.branches, strokes, &p.cx);
        self.out.cells.push(cells::CellReport::new(p.function, p.place, &p.cells, found, accepted));
    }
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
            vars: b.vars.iter().map(|v| VarLite { name: v.name.clone(), local: v.local, copy: v.copy, needs_drop: v.needs_drop }).collect(),
            facts: by_row,
            dead_lines: b.dead_lines.clone(),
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
                use crate::facts::draw_model::{EffectId, EffectSlot, EffectKind};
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
                let effect = EffectId { body: crate::facts::draw_model::BodyId::new(ix.def_id, ix.body_name.clone()), occurrence: ev.occurrence,
                    slot: slot.map_or(EffectSlot::Structural("unresolved drop place"), EffectSlot::Place), role: if matches!(ev.fact, Fact::TempDrop { .. }) { EffectKind::TempDrop } else { EffectKind::Drop } };
                if out.census.iter().any(|c| c.rule == "CENSUS.DROP" && c.effect.as_ref() == Some(&effect)) { continue; }
                // (D41, D46.3: a closure body's unwind-only drop is an
                // optional note while `RV_UNWIND_NOTES` is off, as in a
                // modeled body; cn2 N2.)
                let optional = !modeled && route == "unwind" && !super::single::unwind_notes();
                // (D46.2: a drop past a call that never returns never runs.)
                let not_runtime = ix.evidence.diverged_blocks.contains(&ev.occurrence.at.block);
                let optional = optional || not_runtime;
                // (F8, D46.3: a closure body's drop is stated in the enclosing
                // body, on the closure expression's row, in that body's words:
                // its own label isn't owed there. S5: found by its token.)
                let required = (!no_op && !optional).then(|| req("CENSUS.DROP", "census:drop", "drop_outcome", &[how.as_str(), route, if modeled { &label } else { "" }, ""]));
                let targets = Vec::new();
                let disposition = if no_op { "proven_no_op".to_owned() } else if not_runtime { "exempt:not_runtime".to_owned() }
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

/// A tooltip sentence as the student reads it: no markup, entities
/// decoded, whitespace collapsed.
pub(crate) fn plain_text(html: &str) -> String {
    let unescape = |t: &str| t.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&#x27;", "'").replace("&amp;", "&");
    let html = unescape(html);
    let mut out = String::new();
    let mut tag = false;
    for c in html.chars() {
        match c { '<' => tag = true, '>' if tag => tag = false, _ if !tag => out.push(c), _ => {} }
    }
    let out = out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&#x27;", "'").replace("&amp;", "&");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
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

/// Name a fact endpoint using the canonical MIR classifier. Source spelling
/// and the printed row do not decide whether a call was written.
fn named_endpoint(body: &SingleBody, name: &str, occurrence: crate::facts::Occurrence) -> Result<String, &'static str> {
    // (D19: an overloaded operator's call is named by its expression as
    // written, `s1 + &s2`, never by its method `add()`.)
    if name.ends_with("()") { if let Some(expression) = operator_endpoint(body, Some(&occurrence.at)) { return Ok(expression); } }
    let shown = endpoint(name).ok_or("unnamed")?;
    if name.ends_with("()") {
        if let Some((_, why)) = body.model.transfer_exemptions.iter().find(|(at, _)| *at == occurrence) { return Err(why); }
        if let Some(protocol) = body.model.arrow_records.iter()
            .filter(|r| r.effect.as_ref().is_some_and(|e| e.occurrence == occurrence))
            .find_map(|r| r.protocol.or(r.from_protocol).or_else(|| match &r.arrow {
                Arrow::Move { to, .. } | Arrow::Copy { to, .. } | Arrow::Borrow { holder: to, .. } =>
                    to.call_at().and_then(|at| body.model.calls.get(&at)).and_then(|c| c.protocol),
                _ => None,
            })) { return Err(protocol); }
    }
    Ok(shown)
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

/// A place of `column` that is a part of it (a field, a payload, an
/// element, its pointee), not all of it.
fn is_part_of(path: &str, column: &str) -> bool {
    path != column && root_of(path) == root_of(column) && path.len() > column.len()
        && (path.starts_with(&format!("{column}.")) || path.starts_with(&format!("{column}["))
            || path.starts_with(&format!("*{column}")) || path.starts_with(&format!("({column} as "))
            || path.starts_with(&format!("(*{column} as ")))
}

/// The words a text names a part with: the field path as written
/// (`p.name`, `*b`, `v[_]` as `v[`), or for an enum payload the payload.
fn part_words(path: &str) -> String {
    if path.starts_with('(') && path.contains(" as ") { return "<payload>".to_owned(); }
    path.split("[_]").next().unwrap_or(path).to_owned()
}

// (A synthetic record for a reference to a constant, `LoanInfo::is_constant`:
// borrowck issues no loan for it and no place is borrowed, so no text owes
// (or may state) a lender, a loan or its end for it; cal1o C001/C007/C033,
// c6_10.)

/// The lender a text names for a loan: its place's variable, the caller,
/// a constant or a temporary (`LoanInfo.source`).
fn lender_words(info: &LoanInfo) -> String {
    match info.source {
        crate::facts::schema::LoanSource::Caller => "<caller>".to_owned(),
        crate::facts::schema::LoanSource::Static => "<static>".to_owned(),
        crate::facts::schema::LoanSource::Temporary => "<temporary>".to_owned(),
        _ => crate::expr_visitor_utils::display_text(&root_of(&info.lender)),
    }
}

// ---------------------------------------------------------------------------
// What the drawn place is.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct PlaceKind { reference: bool, mutable_ref: bool, needs_drop: bool, resource: bool, copy: bool, field: bool }

impl ContractState {
fn place_kind(&self, ctx: &Ctx<'_>) -> PlaceKind {
    let name = ctx.rap.name();
    let var = self.with_index(ctx.body.function.body, |ix| ix.vars.iter()
        .find(|v| v.name == *name && ctx.place.local.is_none_or(|l| l == v.local)).cloned()).flatten();
    // (A compiler temporary's place has its MIR type in the model.)
    let ty = ctx.table.place_value_type(ctx.body.function, ctx.column_key().places)
        .or_else(|| ctx.column_key().synthetic.and_then(|id| ctx.body.model.synthetic_types.get(id).copied()));
    let needs_drop = ty.map(|t| t.needs_drop)
        .or(var.as_ref().map(|v| v.needs_drop)).unwrap_or(!ctx.rap.never_drops());
    PlaceKind {
        reference: ctx.rap.is_ref(),
        mutable_ref: ctx.rap.is_mutref(),
        needs_drop,
        resource: ty.is_some_and(|t| t.resource),
        copy: var.as_ref().map_or(ctx.rap.is_copy_owner(), |v| v.copy),
        field: name.contains('.'),
    }
}
}

/// The holders a set of loans restricts a place for, as the text names
/// them (D2's region holder where no variable carries the loan).
/// fx9 (tr3 follow-up 1, D23): the construct that holds a cell's loans of a
/// scrutinee wherever the arm's binding `holder` doesn't yet (`the match`),
/// by holder name. A stroke may name either; naming neither is still wrong.
pub(super) fn construct_holders(ctx: &Ctx<'_>, cell: &Cell) -> BTreeMap<String, &'static str> {
    cell.lent.iter().filter_map(|lent| ctx.body.scrutinee_loans.get(&lent.loan)
        .and_then(|w| endpoint(&lent.holder).map(|h| (h, *w)))).collect()
}

/// The OWN.C1 requirement for holder `h`: its name, or the construct that
/// holds the scrutinee's loan (fx9).
/// (D19/D52: or a desugared call's construct, "the indexing `v[0]`", which
/// the text names instead of its method, `index`.)
pub(super) fn holder_req(ctx: &Ctx<'_>, cell: Option<&Cell>, kind: &'static str, h: &str) -> Req {
    if let Some(w) = cell.and_then(|c| construct_holders(ctx, c).get(h).copied()) {
        return req("OWN.C1", kind, "holder_name", &[h, w]);
    }
    match cell.and_then(|c| c.lent.iter().filter(|l| endpoint(&l.holder).as_deref() == Some(h)).find_map(|l| construct_words(ctx.body, l.loan))) {
        Some(w) => req("OWN.C1", kind, "holder_name", &[h, &w]),
        None => req("OWN.C1", kind, "name", &[h]),
    }
}

/// D52: the words of the construct a desugared call that took `loan` is
/// (`super::protocol_construct`), without its expression: "the indexing".
fn construct_words(body: &SingleBody, loan: usize) -> Option<String> {
    let c = super::protocol_construct(body, loan)?;
    Some(c.split('`').next().unwrap_or(&c).trim().to_owned()).filter(|w| !w.is_empty())
}

impl ContractState {
fn holders(&self, ctx: &Ctx<'_>, cell: &Cell, row: usize, leg: &Leg) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for lent in &cell.lent {
        // (rgap2: on a one-row conditional's join row, the holder the loan
        // moved to, as the stroke's text reads it.)
        let lent = super::one_row_join_keeper(ctx.body, ctx.table, ctx.column_key(), lent, row);
        let info = ctx.table.loan(ctx.body.function, lent.loan);
        // (The `for` loop's iterator holds it only inside the loop.)
        let iterator = self.with_index(ctx.body.function.body, |ix| ix.evidence.iterator_names.get(&lent.loan).cloned()
            .filter(|_| ix.evidence.in_iterator_rows(lent.loan, row))).flatten();
        if let Some(names) = iterator {
            let holder = crate::expr_visitor_utils::display_text(&lent.holder);
            let moved = super::iterator_holder_moved(ctx.body, ctx.table, lent, row, leg);
            let written = !moved && self.with_index(ctx.body.function.body, |ix| ix.vars.iter().any(|v| v.name == lent.holder)
                && !ix.evidence.iterator_items.contains(&lent.holder)).unwrap_or(false);
            out.insert(if !moved && (names.contains(&holder) || written) { holder } else { "<iterator>".to_owned() });
        } else if let Some(region) = info.and_then(|i| i.region_holder.as_ref().and_then(|p| i.place_wording(p))) {
            out.insert(crate::expr_visitor_utils::display_text(region));
        } else if let Some(h) = endpoint(&lent.holder) {
            // (lv1 item 2: never a holder that never reads the loan, a
            // binding nobody uses: the loan ends where it gets it.)
            // (A scrutinee's loan stays the construct's, "the match", which
            // the text names instead, `single::unused_holder_construct`.)
            let never = lent.holder_place.as_ref().is_some_and(|p| super::holder_never_uses(ctx.body, lent.loan, p));
            if never && super::unused_holder_construct(ctx.body, lent, row).is_none() { continue }
            // (hfix1 C4: nor one rustc doesn't count as using the loan after
            // the row, which the stroke doesn't name, `single::nll_stale_keeper`;
            // a construct named in its place, above, stays.)
            if !never && super::nll_stale_keeper(ctx.body, ctx.table, lent, ctx.place, row, false).is_some() { continue }
            out.insert(h);
        }
    }
    out
}
}

/// lv1 item 2: the names of `loan`'s holders that never read it
/// (`single::holder_never_uses`): no clause names them as keeping it.
fn unused_holder_names(ctx: &Ctx<'_>, loan: usize) -> BTreeSet<String> {
    ctx.table.loan(ctx.body.function, loan).into_iter().flat_map(|info| info.holders.iter()
        .filter(|p| super::holder_never_uses(ctx.body, loan, p)).filter_map(|p| info.place_wording(p)).filter_map(endpoint))
        .collect()
}

/// The lenders a cell's value keeps borrowed (`Cell.holds`), as the text
/// names them.
fn lenders(ctx: &Ctx<'_>, holds: &[usize]) -> BTreeSet<String> {
    // (A reborrow's chain, the loans it was made through, is said through
    // its own lender: `&*r` names r.)
    let infos: Vec<&LoanInfo> = holds.iter().filter_map(|&l| ctx.table.loan(ctx.body.function, l)).collect();
    let through: BTreeSet<usize> = infos.iter().flat_map(|i| i.made_through.iter().copied()).collect();
    // (A constant's "static" loan lends no place: no text names it as a
    // lender, `titles::display_loan_sources`.)
    // (D34: nor static data reborrowed through a constant's reference.)
    infos.into_iter().filter(|i| !through.contains(&i.loan) && !ctx.table.static_data(ctx.body.function, i.loan)).map(lender_words)
        .filter(|w| *w != *ctx.rap.name()).collect()
}

fn reference_lender_words(ctx: &Ctx<'_>, leg: &Leg, row: usize) -> BTreeSet<String> {
    super::reference_contents_at(ctx.place, leg, row).flatten().into_iter().flatten().map(|target|
        if target.caller { "<caller>".to_owned() } else { target.place.name.clone() }).collect()
}

fn usable(p: &Permission) -> &'static str {
    if p.init == "moved" { "moved" }
    else if p.init == "unassigned" { "unassigned" }
    else if p.init == "maybe" { "maybe" }
    else if p.init == "partly" || p.partial { "partial" }
    else if p.mutable { "unusable" }
    else if p.shared { "readonly" }
    else { "full" }
}

// ---------------------------------------------------------------------------
// Strokes and brackets.
// ---------------------------------------------------------------------------

/// The rules for a stroke (or a reference's bracket) from `row` on `leg`
/// in the drawn state `state`.
impl ContractState {
#[allow(clippy::too_many_arguments)]
fn stroke(
    &mut self,
    ctx: &Ctx<'_>, elem: &'static str, leg: &Leg, row: usize, source_end: usize, state: Option<&Permission>, detail: String,
    lines: (usize, usize), hash: u64, inactive_label: Option<&str>,
) {
    let name = ctx.rap.name().clone();
    let k = self.place_kind(ctx);
    let mut m = Mark {
        elem, var: crate::expr_visitor_utils::display_text(&name), line: lines.0, line_end: (lines.1 != lines.0).then_some(lines.1),
        detail, hash: Some(hash), leg: (elem != rv_attrs::BRACKET).then(|| leg.to_owned()),
        fn_line: ctx.body.fn_line, ..Default::default()
    };
    let var = m.var.clone();
    if let Some(label) = inactive_label {
        m.kinds.push("lane:inactive");
        m.required.push(req("LANE.R1", "lane:inactive", "path", &[label]));
        self.general_forbidden(&mut m, "lane:inactive", lines.1, Some(ctx.body.function.body), &mir_spelled_bindings(ctx.body));
        self.push_mark(m);
        return;
    }
    // (A parameter's bracket starts on its signature row, where the place
    // has no cell yet: its first observed one.)
    let synthetic = self.with_index(ctx.body.function.body, |ix| ix.evidence.synthetic_places.get(&ctx.place.name).cloned()).flatten();
    let observation = |r| {
        if let Some(place) = &synthetic {
            let column = RowPlanColumn { synthetic: Some(place), ..ctx.column_key() };
            ctx.place.cell_after.get(&(leg.to_owned(), r)).and_then(|&site|
                super::resolve_cell(ctx.table, ctx.body.function, column, site))
        } else { ctx.cell_after_at(leg, r) }
    };
    // (cn2 F6: a reference stroke's span cell, whose observation its text
    // reads what it refers to at; a bracket spans several strokes.)
    let spanned = state.filter(|_| elem != rv_attrs::BRACKET && synthetic.is_none() && k.reference)
        .and_then(|st| super::span_cell(ctx.body, ctx.table, ctx.place, ctx.column_key(), leg, row, st));
    let assigned_at_end = source_end > row && ctx.place.boundaries.iter().any(|b| b.leg == *leg && b.row == source_end
        && (b.effects.contains(&Fx::Init) || b.effects.contains(&Fx::Repoint)));
    let observed_row = (row..if assigned_at_end { source_end } else { source_end + 1 })
        .find(|&r| observation(r).is_some());
    let observed = observed_row.and_then(observation).or_else(|| {
        assigned_at_end.then(|| ctx.place.cell_before.get(&(leg.to_owned(), source_end))
            .and_then(|&pt| ctx.table.row_plan_cell(ctx.body.function, ctx.column_key(), pt)))
            .flatten()
    });
    let cell = observed.and_then(|o| o.cell.ok());
    // A temporary can leave a routing diagonal after its destructor. The
    // exact synthetic cell has no value then; the diagonal owes path
    // information, not ownership of an already destroyed condition value.
    if observed.is_some_and(|o| o.cell.is_err_and(|c| matches!(c.init,
        crate::facts::table::Init::Moved | crate::facts::table::Init::Unassigned))) {
        m.kinds.push("lane:inactive");
        for (branch, arm) in leg_arms(leg) {
            if let Some(label) = ctx.body.path_labels.get(&branch).and_then(|labels| labels.get(arm)) {
                m.required.push(req("LANE.R1", "lane:inactive", "exact_path", &[path_label_words(label)]));
            }
        }
        m.info.push("routing after the compiler temporary ceased to hold a value".to_owned());
        self.general_forbidden(&mut m, "lane:inactive", lines.1, Some(ctx.body.function.body), &mir_spelled_bindings(ctx.body));
        self.push_mark(m);
        return;
    }
    // (A synthetic cell, a temporary's, has its loans too.)
    let (_holds, lent): (Vec<usize>, Vec<crate::facts::schema::Lent>) = match observed.map(|o| o.cell) {
        Some(Ok(c)) => (c.holds.clone(), c.lent.clone()),
        Some(Err(c)) => (c.holds.iter().copied().collect(), c.lent.clone()),
        None => (Vec::new(), Vec::new()),
    };
    let param = ctx.place.boundaries.iter().any(|b| b.structure == "fn_entry");
    let Some(state) = state.cloned().or_else(|| observed.map(|o| super::permission_of(o.cell))) else {
        m.kinds.push(if k.reference { "stroke:ref" } else { "stroke:own" });
        m.info.push("no cell on the stroke's rows".to_owned());
        self.push_mark(m);
        return;
    };
    let state = &state;
    if k.reference {
        let kind = "stroke:ref";
        m.kinds.push(kind);
        m.required.push(req("REF.R1", kind, "reference", &[if k.mutable_ref { "mut" } else { "shared" }]));
        // (M0: the loans the reference can contain, from the model's value
        // flow, not every loan borrowck keeps through its lifetime; a cell
        // whose contents the model doesn't know asks for no referent.)
        // (A bracket ending where the reference is given a new value
        // describes the old one: the new value's cell is the next
        // interval's, C005.)
        let last = row + lines.1.saturating_sub(lines.0);
        let assigned_last = last > row && self.with_index(ctx.body.function.body, |ix| ix.facts.get(&last).into_iter().flatten()
            .any(|(f, _, _)| matches!(f, Fact::Init { path, .. } if *path == name) || matches!(f, Fact::Repoint { holder, .. } if *holder == name)))
            .unwrap_or(false);
        let rows = if elem == rv_attrs::BRACKET { row..=if assigned_last { last - 1 } else { last } } else { let r = observed_row.unwrap_or(row); r..=r };
        // (cn2 F6: a stroke reads what its text reads: its own rows'
        // contents, `row..source_end`, else its span cell's observation's.)
        let own: Vec<_> = if elem == rv_attrs::BRACKET { Vec::new() }
            else { (row..source_end.max(row + 1)).filter_map(|r| super::reference_contents_at(ctx.place, leg, r)).collect() };
        let contents: Vec<_> = match &spanned {
            _ if !own.is_empty() => own,
            Some((_, at)) if super::span_contents(ctx.place, at).is_some() => super::span_contents(ctx.place, at).into_iter().collect(),
            _ => rows.filter_map(|r| super::reference_contents_at(ctx.place, leg, r)).collect(),
        };
        let unknown = contents.iter().any(Option::is_none);
        let ls: BTreeSet<String> = if unknown { BTreeSet::new() } else {
            contents.iter().flatten().flat_map(|targets| targets.iter()).map(|target|
                if target.caller { "<caller>".to_owned() } else { target.place.name.clone() }).collect()
        };
        if unknown {
            m.info.push("REF.R2: what it refers to is not known here (value flow)".to_owned());
        } else if !ls.is_empty() {
            let args: Vec<&str> = ls.iter().map(String::as_str).collect();
            m.required.push(req("REF.R2", kind, "names_all", &args));
        } else if param {
            // (A reference parameter refers to the caller's value.)
            m.required.push(req("REF.R2", kind, "names_all", &["<caller>"]));
        } else {
            m.info.push("REF.R2: no loan held here (lender not statically known)".to_owned());
        }
        // (A bracket spans a run of strokes; they carry its states.)
        if !lent.is_empty() && elem != rv_attrs::BRACKET {
            m.required.push(req("REF.C1", kind, "usable", &[usable(state)]));
        }
        if cell.is_some_and(|c| c.value_type.is_some_and(|t| t.referent_resource == Some(false))) {
            m.forbidden.push(req("G2", kind, "resource_any", &[]));
        }
        m.forbidden.push(req("REF.F1", kind, "owner_word", &[&var]));
        m.forbidden.push(req("DROP.F1", kind, "drop_word", &[&var]));
    } else {
        let kind = "stroke:own";
        m.kinds.push(kind);
        let u = if usable(state) == "maybe"
            && cell.is_some_and(|c| c.borrowck_maybe && c.cause != Some("unassigned"))
            && !super::entry_join_maybe(ctx.body, ctx.table, ctx.place, leg, row,
                &|l, r| crate::facts::draw_model::lane_of(&ctx.place.plan.branches, l, r, true))
        {
            "moved"
        } else {
            usable(state)
        };
        // (A maybe-moved or partly moved stroke states that instead.)
        if matches!(u, "full" | "readonly" | "unusable") {
            m.required.push(req("OWN.R1", kind, if k.resource { "resource" } else { "value" }, &[]));
        }
        if u != "full" { m.required.push(req("OWN.R2", kind, "usable", &[u])); }
        if let Some(cell) = cell {
            if state.shared || state.mutable {
                let hs = self.holders(ctx, cell, row, leg);
                if hs.len() == 1 {
                    let h = hs.iter().next().cloned().unwrap_or_default();
                    m.required.push(holder_req(ctx, Some(cell), kind, &h));
                }
            }
            if let Some(parts) = &cell.parts {
                if u == "partial" {
                    // (A Box whose payload `*b` moved as a whole: the payload's
                    // fields, the columns `b.0`, went with it, and "b's
                    // contents were moved out" states them, cn2 N3.)
                    let payload = format!("*{name}");
                    let whole_payload = parts.moved.contains(&payload);
                    for p in parts.moved.iter().filter(|p| !(whole_payload && p.strip_prefix(name.as_str()).is_some_and(|f| f.starts_with('.')))) {
                        m.required.push(req("OWN.C2", kind, "part", &[&part_words(p)]));
                    }
                }
            }
            if state.init == "maybe" {
                // (The cell's own state where it records no cause: a stroke
                // drawn "maybe" over a cell that is unassigned on its path
                // owes "not assigned", not "moved", M18.)
                // (A point's cell that records no cause takes its row's:
                // the same dataflow's "moved", "unassigned" (E0381,
                // possibly-uninitialized, never E0382) or "imaginary" after
                // the row, where that row is "maybe" too, cn2 N1.)
                // (cn2 F1: else the join's `JoinWhy`, which the stroke's
                // text reads too; the E0381 rule below, N1, is only the
                // last resort for a cell no join explains.)
                let cause = cell.cause.or_else(|| ctx.table.cell(ctx.body.function, &cell.place, row, row)
                    .filter(|c| c.init == crate::facts::table::Init::Maybe).and_then(|c| c.cause))
                    .or_else(|| super::join_why(ctx.body, ctx.table, ctx.place, ctx.rap, row, state));
                let why = if cause == Some("imaginary") { "checked" }
                    else if cause == Some("unassigned") || cause.is_none() && cell.init == crate::facts::table::Init::Unassigned { "unassigned" }
                    else { "moved" };
                m.required.push(req("OWN.C3", kind, "maybe_why", &[why]));
            }
            let source = ctx.place.plan.lanes.get(leg).and_then(|lp| {
                lp.spans.iter().find(|sp| sp.from == row && sp.to == source_end)
                    .or_else(|| lp.spans.iter().find(|sp| sp.from <= row && row < sp.to))
                    .map(|sp| &sp.leg)
            });
            let lane_of = |l: &Leg, r: usize| crate::facts::draw_model::lane_of(&ctx.place.plan.branches, l, r, true);
            let span_empty = super::stroke_cell(
                ctx.body, ctx.table, ctx.place, leg, row, state, &lane_of, source, false, false,
            )
            .and_then(|c| c.cell.ok())
            .is_some_and(|c| matches!(c.occupancy, crate::facts::semantics::Occupancy::Empty));
            if !matches!(cell.occupancy, crate::facts::semantics::Occupancy::Empty) && !span_empty {
                let ls = lenders(ctx, &cell.holds);
                if !ls.is_empty() {
                    let args: Vec<&str> = ls.iter().map(String::as_str).collect();
                    m.required.push(req("OWN.C4", kind, "names_all", &args));
                }
            }
        }
        if u == "partial" { m.forbidden.push(req("OWN.F1", kind, "owner_word", &[&var])); }
        if !k.resource { m.forbidden.push(req("G2", kind, "resource_word", &[&var])); }
    }
    if !k.copy && !k.reference { m.forbidden.push(req("G2", m.kinds[0], "copyable_word", &[&var])); }
    let kind = m.kinds[0];
    evidence::stroke(self, ctx, &mut m, cell, leg, row, source_end.saturating_sub(row));
    self.general_forbidden(&mut m, kind, lines.1, Some(ctx.body.function.body), &mir_spelled_bindings(ctx.body));
    self.push_mark(m);
}

/// G1 and G6, on every mark.
fn general_forbidden(&self, m: &mut Mark, kind: &'static str, last_line: usize, body: Option<rustc_hir::def_id::DefId>, bindings: &[String]) {
    m.forbidden.push(req("G1", kind, "mir_name", &bindings.iter().map(String::as_str).collect::<Vec<_>>()));
    if let Some(body) = body { self.enum_forbidden(m, kind, body); }
    m.forbidden.push(req("G6", kind, "later_row", &[&last_line.to_string()]));
}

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
fn end_requirements(&self, body: &SingleBody, end: &crate::facts::draw_model::EndOccurrence, m: &mut Mark, kind: &'static str,
    own_mark: &dyn Fn(&crate::facts::draw_model::EndHolder) -> bool) {
    if self.with_index(body.function.body, |ix| ix.evidence.unrun_blocks.contains(&end.occurrence.at.block)).unwrap_or(false) { return; }
    self.end_path_requirements(body, end, m, kind);
    // (txfix25 C083: owed where the region holder is why the loan ends here,
    // `EndWhy::Region`: not where it ends past that holder's last read.)
    if let Some(region) = end.region_holder.as_ref().and_then(|p| body.model.place_wording(p))
        .filter(|_| end.why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Region(_)))) {
        m.required.push(req("REL.C3", kind, "region_end", &[region]));
    }
    // (fubatch2 item 2: a loan in one field of a tuple lasts while another
    // part of it is used: that is why it ends here.)
    for why in &end.why {
        if let crate::facts::draw_model::EndWhy::TupleWhole(_, tuple, _) = why {
            m.required.push(req("REL.C3", kind, "tuple_whole", &[tuple]));
        }
    }
    let protocol = self.with_index(body.function.body, |ix| ix.evidence.protocol_calls.contains(&end.occurrence.at)).unwrap_or(false);
    // (D19: an operator the student wrote is named by its expression, `item > largest`.)
    let operator = end.why.iter().find_map(|why| match why {
        crate::facts::draw_model::EndWhy::CallReturns(_, Some(phrase)) => Some(phrase.split('`').nth(1).unwrap_or(phrase).to_owned()),
        _ => None,
    });
    let call = end.call_return.as_ref().filter(|_| !protocol)
        .map(|c| format!("call:{}", operator.clone().unwrap_or_else(|| c.trim_end_matches("()").to_owned())));
    if end.region_holder.is_none() && end.holders.is_empty() {
        if let Some(call) = &call { m.required.push(req("REL.C3", kind, "end_reason", &[call])); }
    }
    for h in &end.holders {
        // (bkfix 10: owed on that holder's own mark, never this one.)
        if own_mark(h) { continue; }
        // (txfix6 item 1: not a holder whose borrow another place it
        // flowed into reads later on the path, `superseded`: its last read
        // is not the borrow's last use, and the later reader's is owed.)
        // (txfix20: nor one whose last use only the paths that run give,
        // on an end only the borrow checker's paths reach: no row is owed.)
        if h.last_use.is_some() && !h.last_use_runtime_only && (h.proven || h.live) && !h.superseded && end.region_holder.is_none() {
            let last = format!("last_use:{}", h.place.name);
            // (hfix1 C1/C2: or the last use the end states, checked against
            // rustc's facts: the whole local's (`copy`, for a loan held in
            // `copy.0`), or a later holder's, `release_ends::nll_last_uses`.)
            let stated: Vec<String> = end.why.iter().filter_map(|w| match w {
                crate::facts::draw_model::EndWhy::LastUse(p, _) | crate::facts::draw_model::EndWhy::LastUsedAt(p, _) => Some(format!("last_use:{}", p.name)),
                crate::facts::draw_model::EndWhy::Region(r) => Some(format!("last_use:{r}")),
                _ => None,
            }).collect();
            let mut alternatives = vec![last.as_str()];
            alternatives.extend(stated.iter().map(String::as_str));
            alternatives.extend(call.as_deref());
            m.required.push(req("REL.C3", kind, "end_reason", &alternatives));
        } else if h.last_use.is_none() && (self.with_index(body.function.body, |ix|
            ix.evidence.definitions.get(&end.occurrence.at).is_some_and(|p| p.local.index() == h.place.local && p.projection == h.place.projection)
                && end.occurrence.successor == Some(end.occurrence.at.successor_within_block())).unwrap_or(false)
            // (Or the end is the statement right after the holder's own
            // definition, by its proof: an unused `let x2 = &s2;`, P03.)
            || h.proofs.iter().any(|p| p.slot.local == h.place.local && p.slot.projection == h.place.projection
                && p.definition.is_some_and(|d| d.at.successor_within_block() == end.occurrence.at)))
            && end.reason == EndReason::LoanEnds
            // (Not where the store overwrites the reference the loan was
            // reborrowed through, `slice = &mut slice[1..]`: the holder is
            // used later; the overwrite ends the loan, `EndWhy::Overwritten`.)
            && !end.why.iter().any(|w| matches!(w, crate::facts::draw_model::EndWhy::Overwritten(p) if *p == h.place)) {
            // (An earlier store replaced the reference that held it: the
            // holder's variable's one lifetime kept it, `EndWhy::Region`.)
            match end.why.iter().find_map(|w| match w { crate::facts::draw_model::EndWhy::Region(r) => Some(r), _ => None }) {
                Some(r) if end.region_holder.is_none() => m.required.push(req("REL.C3", kind, "region_end", &[r])),
                _ => m.required.push(req("REL.C3", kind, "unused_holder", &[&h.place.name])),
            }
        }
    }
    match &end.reason {
        EndReason::Returned => m.required.push(req("REL.C2", kind, "returned_loan", &[])),
        EndReason::ForwardedTo(places) => for p in places {
            m.required.push(req("REL.C2", kind, "continuing_holder", &[&p.name]));
        },
        _ => {}
    }
    // (A loan that ends on this path and is lent again at a join, where
    // another path still carries it: the join's mark names the carriers,
    // below; this end is the path's own.)
    for p in &end.continuing {
        m.required.push(req("REL.C2", kind, "continuing_holder", &[&p.name]));
    }
    if end.reason != EndReason::LoanEnds
        && end.holders.iter().any(|h| crate::expr_visitor_utils::display_text(&h.place.name) == m.var) {
        if let Some(Lender::Column(name @ crate::facts::draw_model::Endpoint::Place(_)) | Lender::Deref(name @ crate::facts::draw_model::Endpoint::Place(_))) = &end.lender {
            m.required.push(req("REL.C2", kind, "name", &[body.model.endpoint_wording(name)]));
        }
    }
}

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
fn row_facts(&self, ctx: &Ctx<'_>, row: usize, members: &[&ModelBoundary]) -> Vec<(Fact, crate::facts::Occurrence, Vec<String>)> {
    let name = ctx.rap.name().clone();
    let effects: BTreeSet<Fx> = members.iter().flat_map(|b| b.effects.iter().copied()).collect();
    self.with_index(ctx.body.function.body, |ix| {
        ix.facts.get(&row).into_iter().flatten().filter(|(fact, at, ends)| {
            // (Nothing is owed for an effect in code that never runs, after
            // a call that never returns: `running_blocks`.)
            if ix.evidence.diverged_blocks.contains(&at.at.block) && matches!(fact, Fact::Borrow { .. } | Fact::BorrowEnd { .. }
                | Fact::HoldEnd { .. } | Fact::Repoint { .. } | Fact::Move { .. } | Fact::Copy { .. } | Fact::Init { .. }
                | Fact::Drop { .. } | Fact::ScopeEnd { .. }) { return false; }
            let mine = |p: &str| p == name || is_part_of(p, &name);
            // (A field column's value comes, goes and ends with its
            // variable's: `inherited_end`.)
            let whole = |p: &str| name.starts_with(&format!("{p}.")) || name.starts_with(&format!("{p}["));
            let about = match fact {
                Fact::Init { path, .. } | Fact::Drop { path, .. } | Fact::ScopeEnd { path, .. } => mine(path) || whole(path),
                Fact::Move { path, to, .. } | Fact::Copy { path, to, .. } => mine(path) || whole(path) || *to == name,
                Fact::Borrow { lender, holder, .. } => mine(lender) || *holder == name,
                Fact::BorrowEnd { lender, holder, .. } => mine(lender) || *holder == name || ends.contains(&name),
                Fact::HoldEnd { holder, .. } | Fact::Repoint { holder, .. } => *holder == name || ends.contains(&name),
                Fact::TempDrop { .. } => false,
            };
            let kind = match fact {
                Fact::Init { .. } => Fx::Init, Fact::Move { .. } => Fx::Move, Fact::Copy { .. } => Fx::Copy,
                Fact::Borrow { .. } => Fx::Borrow, Fact::BorrowEnd { .. } => Fx::BorrowEnd, Fact::HoldEnd { .. } => Fx::HoldEnd,
                Fact::Repoint { .. } => Fx::Repoint, Fact::Drop { .. } => Fx::Drop, Fact::ScopeEnd { .. } => Fx::ScopeEnd,
                Fact::TempDrop { .. } => Fx::TempDrop,
            };
            // (A fork or join with no effect of its own says only the
            // split or the merge.)
            let structural = !members.is_empty() && members.iter().all(|b| matches!(b.structure, "fork" | "join"));
            // (A drop the mark's boundaries record is one of its own: an
            // exit path's drop on the row isn't a reassignment's, F007.)
            let drops: Vec<_> = members.iter().flat_map(|b| &b.drops).collect();
            let own_drop = !matches!(fact, Fact::Drop { .. }) || drops.is_empty() || at.exit.is_none() || drops.iter().any(|d| d.occurrence == *at);
            about && own_drop && (effects.is_empty() && !structural || effects.contains(&kind))
        }).map(|(f, at, ends)| (f.clone(), *at, ends.clone())).collect::<Vec<_>>()
    }).unwrap_or_default()
}

/// Stage 1 of `Contract::dot`: classifies the row's MIR facts (`Init`, `Move`,
/// `Copy`, `Borrow`, `Repoint`, `Drop`, `ScopeEnd`) into dot kinds and
/// required/forbidden contract clauses, returning whether any `Init` applied.
#[allow(clippy::too_many_arguments)]
fn dot_fact_rules(
    &self,
    ctx: &Ctx<'_>,
    leg: &Leg,
    row: usize,
    name: &str,
    var: &str,
    k: &PlaceKind,
    facts: &[(Fact, crate::facts::Occurrence, Vec<String>)],
    members: &[&ModelBoundary],
    m: &mut Mark,
) -> bool {
    let dead = self.with_index(ctx.body.function.body, |ix| ix.dead_lines.contains(&row)).unwrap_or(false);
    let exits = ctx.body.exits.get(&row).cloned().unwrap_or_default();
    let borrows_in = facts.iter().any(|(f, _, _)| matches!(f, Fact::Borrow { holder, .. } if holder == name)
        || matches!(f, Fact::Repoint { holder, .. } if holder == name));
    let moved_in: Vec<_> = facts.iter().filter_map(|(f, at, _)| match f { Fact::Move { path, to, .. } if to == name => Some((path, *at)), _ => None }).collect();
    let copied_in: Vec<_> = facts.iter().filter_map(|(f, at, _)| match f { Fact::Copy { path, to, .. } if to == name => Some((path, *at)), _ => None }).collect();
    let mut any_init = false;
    // (A field column takes part in its variable's init, move and drop.)
    let whole = |p: &str| name.starts_with(&format!("{p}.")) || name.starts_with(&format!("{p}["));
    for (fact, occurrence, _) in facts {
        match fact {
            Fact::Init { path, from, reassign, .. } if path == name || whole(path) => {
                any_init = true;
                if *reassign {
                    let kind = "dot:reassign";
                    m.kinds.push(kind);
                    m.required.push(req("REASSIGN.R1", kind, "new_value", &[]));
                    let hows: Vec<crate::facts::schema::DropHow> = facts.iter().filter_map(|(f, _, _)| match f { Fact::Drop { path, how, at_reassign: true, .. } if path == name || is_part_of(path, name) => Some(*how), _ => None }).collect();
                    let drop = hows.iter().find(|h| **h != crate::facts::schema::DropHow::NothingToDrop).or(hows.first()).copied();
                    if k.needs_drop && !k.reference {
                        match drop {
                            Some(how) => {
                                m.required.push(req("REASSIGN.R2", kind, "dropped", &[how.as_str()]));
                                if how == crate::facts::schema::DropHow::NothingToDrop { m.forbidden.push(req("REASSIGN.F2", kind, "prev_dropped", &[])); }
                            }
                            None => m.info.push("REASSIGN.R2: no drop fact at the reassignment".to_owned()),
                        }
                    }
                } else if borrows_in {
                    // The holder's side of the borrow start (below).
                } else if let Some((src, source_at)) = moved_in.first() {
                    let kind = "dot:move_in";
                    m.kinds.push(kind);
                    m.required.push(req("MOVEIN.R1", kind, if k.resource && !k.reference { "resource" } else { "value" }, &[]));
                    match named_endpoint(ctx.body, src, *source_at) {
                        Ok(e) => m.required.push(req("MOVEIN.R2", kind, "name", &[&e])),
                        Err(why) => m.info.push(format!("MOVEIN.R2: source {src:?} ({why})")),
                    }
                    // (A moved reference names what it refers to.)
                    if k.reference {
                        let ls = reference_lender_words(ctx, leg, row);
                        let args: Vec<&str> = ls.iter().map(String::as_str).collect();
                        if !args.is_empty() { m.required.push(req("MOVEIN.C1", kind, "names_all", &args)); }
                    }
                } else {
                    let kind = "dot:init";
                    m.kinds.push(kind);
                    m.required.push(req("INIT.R1", kind, if k.resource && !k.reference { "resource" } else { "value" }, &[]));
                    let origin = copied_in.first().and_then(|(p, at)| named_endpoint(ctx.body, p, *at).ok())
                        .or_else(|| init_source(from).filter(|f| !f.ends_with('!'))
                            .and_then(|f| if from.ends_with("()") { named_endpoint(ctx.body, &format!("{f}()"), *occurrence).ok() } else { Some(f) }));
                    // A closure call can name a shadowed binding. Require
                    // the receiver's MIR column, just as the receipt does.
                    let origin = origin.map(|written| {
                        if from.ends_with("()") {
                            if let Some(p) = ctx.body.model.calls.get(&occurrence.at).and_then(|c| c.callable_place.as_ref())
                                .filter(|p| p.projection.is_empty() && ctx.body.model.place_at(p).is_some()) {
                                return ctx.body.model.endpoint_wording(&crate::facts::draw_model::Endpoint::Place(p.clone())).to_owned();
                            }
                        }
                        written
                    });
                    match origin {
                        Some(s) => m.required.push(req("INIT.R2", kind, "name", &[&s])),
                        None => m.info.push(format!("INIT.R2: source {from:?} isn't nameable")),
                    }
                    // (A reference: what it refers to, as for a borrow's holder.)
                    if k.reference {
                        let ls = reference_lender_words(ctx, leg, row);
                        let args: Vec<&str> = ls.iter().map(String::as_str).collect();
                        if !args.is_empty() { m.required.push(req("INIT.C1", kind, "names_all", &args)); }
                    }
                }
            }
            Fact::Move { path, to, .. } if path == name || is_part_of(path, name) || whole(path) => {
                // A field column's own move, or a part of this column: a
                // partial move. The parent is the column (or the field's
                // variable). (A field moved with its whole variable isn't.)
                let part = !whole(path) && (path != name || k.field);
                let kind = if part { "dot:partial" } else { "dot:move_out" };
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                let dest_rule = if part {
                    let parent = if path == name { name.rsplit_once('.').map_or_else(|| name.to_owned(), |(p, _)| p.to_owned()) } else { name.to_owned() };
                    m.required.push(req("PART.R1", kind, "part", &[&part_words(path)]));
                    // (No partly moved parent outlives this row where its
                    // scope ends here (a return's or a cleanup's terminal
                    // transfer, C008/C036: after a store into the return
                    // place only cleanup and `Return` run) or the row stores
                    // into it again (a self-swap, C011).)
                    let terminal = endpoint(to).as_deref() == Some("<caller>") || facts.iter().any(|(f, _, _)| match f {
                        Fact::Drop { path: p, at_reassign: false, .. } | Fact::ScopeEnd { path: p, .. } => p == name || whole(p),
                        Fact::Init { path: p, .. } => p == name || whole(p) || p == path || is_part_of(path, p),
                        _ => false,
                    });
                    if !terminal { m.required.push(req("PART.R2", kind, "usable", &["partial"])); }
                    m.forbidden.push(req("PART.F1", kind, "whole_move", &[&crate::expr_visitor_utils::display_text(&parent)]));
                    if path.starts_with('*') && ctx.table.is_box(ctx.body.function, ctx.column_key().places) {
                        m.required.push(req("PART.C1", kind, "box_freed", &[]));
                    }
                    "PART.R3"
                } else {
                    m.required.push(req("MOVE.R1", kind, "moved", &[]));
                    if k.mutable_ref { m.required.push(req("MOVE.C1", kind, "reference", &["mut"])); }
                    "MOVE.R3"
                };
                // (F3: an operand moved into a temporary aggregate goes into
                // it; each of its parts goes on to the bindings that take it
                // at runtime, or is dropped with the temporary.)
                // (Where no binding takes the whole operand, a part's, a
                // residue's or the tuple's words; else the move's own.)
                let component = ctx.body.component_dests.iter().find(|c| c.at == occurrence.at && c.part == name && root_of(path) == c.source)
                    .filter(|c| !c.dests.is_empty() && !c.around && c.dests.len() == 1 || c.part != c.source && c.residue_line.is_some() || c.part == c.source && c.dests.is_empty() && c.through_part && c.tuple);
                if let Some(c) = component {
                    if !c.dests.is_empty() {
                        let dests: Vec<&str> = c.dests.iter().map(String::as_str).collect();
                        m.required.push(req(dest_rule, kind, "names_all", &dests));
                    } else if c.residue_line.is_some() {
                        m.required.push(req(dest_rule, kind, "dropped", &["drops"]));
                    } else {
                        m.required.push(req(dest_rule, kind, "name", &["tuple"]));
                    }
                } else { match named_endpoint(ctx.body, to, *occurrence) {
                    Ok(dest) => {
                        // (A store through a reference, `**pp = s4`: the value
                        // goes to the referent, not into the reference slot
                        // `pp`, whose own value is unchanged, S059. A Box owns
                        // its contents: `*b = u` does move u into b's value.)
                        if to.starts_with('*') && dest != "<caller>" && !ctx.table.is_box(ctx.body.function, &ctx.body.model.arrow_records.iter().filter(|r| r.effect.as_ref().is_some_and(|id| id.occurrence == *occurrence)).flat_map(|r| r.to_places.iter().map(|p| crate::facts::PlaceId::local(p.local))).collect::<Vec<_>>()) {
                            m.forbidden.push(req("MOVE.F3", kind, "moved_to_slot", &[&dest]));
                        }
                        m.required.push(req(dest_rule, kind, "name", &[&dest]))
                    }
                    Err(why) => m.info.push(format!("{dest_rule}: destination {to:?} ({why})")),
                } }
                if dead { m.forbidden.push(req("MOVE.F2", kind, "moved_as_fact", &[])); }
            }
            Fact::Copy { path, to, .. } if path == name || is_part_of(path, name) => {
                let kind = "dot:copy";
                // Copies into an operator or a condition: no required fact
                // (answer 3, folded by D13).
                // (D19/D52: a copy into an operator's or a protocol's call,
                // `i` into the `Range` of `s[0..i]`, goes into its construct.)
                let into_construct = to.ends_with("()").then(|| operator_borrow_at(ctx.body, occurrence.at, to))
                    .flatten().and_then(|(_, e)| e.clone());
                let Ok(dest) = into_construct.ok_or("unnamed").or_else(|_| named_endpoint(ctx.body, to, *occurrence)) else {
                    if !m.kinds.contains(&"dot:copy_folded") { m.kinds.push("dot:copy_folded"); }
                    continue;
                };
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                m.required.push(req("COPY.R1", kind, "copied", &[]));
                if path.starts_with('*') { m.required.push(req("COPY.R2", kind, "pointee", &[var])); }
                else if path != name { m.required.push(req("COPY.R2", kind, "part", &[&part_words(path)])); }
                m.required.push(req("COPY.R3", kind, "name", &[&dest]));
            }
            Fact::Borrow { lender, holder, kind: lk, loan } => {
                let kind = "dot:borrow";
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                // (A closure's unique capture excludes other code, as `mut` does: E0501.)
                let exclusive = crate::facts::semantics::LoanKind::from(*lk).exclusive();
                let lk = if exclusive { "mut" } else { "shared" };
                if holder == name {
                    m.required.push(req("HOLD.R1", kind, "reference", &[lk]));
                    let info = ctx.table.loan(ctx.body.function, *loan);
                    let who = info.map(lender_words).unwrap_or_else(|| endpoint(lender).unwrap_or_default());
                    if who != var && !info.is_some_and(|i| ctx.table.static_data(ctx.body.function, i.loan)) { m.required.push(req("HOLD.R2", kind, "name", &[&who])); }
                } else if !members.is_empty() && members.iter().all(|b| b.structure == "fn_exit") && ctx.place.boundaries.iter()
                    .any(|b| b.row == row && b.structure != "fn_exit" && b.effects.contains(&Fx::Borrow)) {
                    // (F4 K2/K3: an early exit's dot on the row, `?` returning
                    // early, owes the end of the borrow on its path; the lend
                    // and who keeps it on the path that goes on are the row's
                    // own dot's.)
                    m.info.push("LEND: stated by the row's own dot; this exit owes its end".to_owned());
                } else if ctx.table.loan(ctx.body.function, *loan).is_some_and(|i| i.to_raw_ptr) {
                    // A temporary reference coerced to a raw pointer (`*const T` / `*mut T`)
                    // for a call parameter ends at the coercion; it does not keep the place
                    // borrowed or read-only/unusable while the call runs.
                    m.info.push("LEND: coerced to a raw pointer parameter (borrow ends at coercion)".to_owned());
                    if let Ok(h) = named_endpoint(ctx.body, holder, *occurrence) {
                        if h != var && !h.contains('|') { m.required.push(req("LEND.R2", kind, "name", &[&h])); }
                    }
                } else {
                    m.required.push(req("LEND.R1", kind, "borrowed", &[lk]));
                    // (D19: an operator's call is the expression written, `v[i]`, or the
                    // operation it is, never the trait's method.)
                    // (A tooltip names it by the expression, or by the operator itself.)
                    let operator: Option<Vec<String>> = operator_borrow_at(ctx.body, occurrence.at, holder)
                        .map(|(method, expression)| {
                            let mut names = vec![expression.clone().unwrap_or_else(|| crate::svg_generator::hover_messages::operator_borrower(method, None))];
                            names.extend(crate::facts::draw_model::operator_symbol_of(method).map(str::to_owned));
                            names
                        });
                    // (D34: a reborrow of static data, `*text` of a string
                    // literal's reference: no holder clause is owed.)
                    if ctx.table.static_data(ctx.body.function, *loan) {
                        m.info.push("LEND.R2: static data (D34)".to_owned());
                    } else { match named_endpoint(ctx.body, holder, *occurrence) {
                        Ok(_) if operator.is_some() => {
                            let names: Vec<&str> = operator.iter().flatten().map(String::as_str).collect();
                            m.required.push(req("LEND.R2", kind, "names_any", &names))
                        }
                        // (A union of holders names those that hold this loan.)
                        Ok(h) if h.contains('|') => {
                            // (This place is one of them: the mark is its own, and what it
                            // owes is the others. C28: not the literal union `x|y`.)
                            let current = super::current_holders(ctx.body, ctx.table, ctx.body.function, &h, &BTreeSet::from([*loan]))
                                .into_iter().filter(|holder| holder != var).collect::<Vec<_>>().join("|");
                            if !current.is_empty() { m.required.push(req("LEND.R2", kind, "name", &[&current])) }
                        }
                        Ok(h) if h != var && unused_holder_names(ctx, *loan).contains(&h) => m.info.push(format!("LEND.R2: {h} never reads this loan (lv1)")),
                        Ok(h) if h != var => m.required.push(req("LEND.R2", kind, "name", &[&h])),
                        Ok(_) => {}
                        // (F2: a match guard's binding, MIR's `RefForGuard`, holds
                        // the borrow while the guard runs: named by the binding.)
                        Err(_) if ctx.table.loan(ctx.body.function, *loan).is_some_and(|i| i.guard.is_some()) => {
                            let guard = ctx.table.loan(ctx.body.function, *loan).and_then(|i| i.guard.clone()).unwrap_or_default();
                            m.required.push(req("LEND.R2", kind, "name", &[&guard.0]));
                        }
                        Err(why) => {
                            m.info.push(format!("LEND.R2: holder {holder:?} ({why})"));
                            // (A reference a call or an implicit dereference makes and a place
                            // keeps, `let maybe = if c { v.first() } else { None }`: the
                            // signature ties the result to the lender, so the lender stays
                            // borrowed while that place is in use, P12 and D23.)
                            let keeper = ctx.table.loan(ctx.body.function, *loan).filter(|_| why == "deref").and_then(|info|
                                info.direct_holders.iter().chain(&info.via_call).find_map(|h| info.place_wording(h)))
                                .and_then(|h| endpoint(h)).filter(|k| k != var && !unused_holder_names(ctx, *loan).contains(k));
                            if let Some(keeper) = keeper { m.required.push(req("LEND.R2", kind, "name", &[&keeper])) }
                        }
                    } }
                    if lender != name { m.required.push(req("LEND.R1", kind, "part", &[&part_words(lender)])); }
                    m.required.push(req("LEND.R3", kind, "usable", &[if exclusive { "unusable" } else { "readonly" }]));
                }
            }
            // A reference given another loan: what it refers to now.
            Fact::Repoint { holder, new, .. } if holder == name => {
                let kind = "dot:reassign";
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                m.required.push(req("REASSIGN.R1", kind, "new_value", &[]));
                let infos: Vec<&LoanInfo> = new.iter().filter_map(|&l| ctx.table.loan(ctx.body.function, l)).collect();
                let through: BTreeSet<usize> = infos.iter().flat_map(|i| i.made_through.iter().copied()).collect();
                let ls: BTreeSet<String> = infos.into_iter().filter(|i| !through.contains(&i.loan) && !ctx.table.static_data(ctx.body.function, i.loan)).map(lender_words).filter(|w| w != var).collect();
                let args: Vec<&str> = ls.iter().map(String::as_str).collect();
                if !args.is_empty() { m.required.push(req("REASSIGN.C1", kind, "names_all", &args)); }
            }
            Fact::Drop { path, how, at_reassign: false, early_exit, .. } if path == name || whole(path) => {
                let kind = "dot:drop";
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                // (txfix3 item 5, maintainer 12-11: a drop as a panic unwinds
                // is no end of scope; the mark says what is dropped, DROP.R2.)
                let unwind = ctx.body.model.drop_records.iter().any(|d| d.id.occurrence == *occurrence && d.route == crate::facts::schema::DropRoute::Unwind);
                if !unwind { m.required.push(req("DROP.R1", kind, "scope_end", &[])); }
                // (Of several drops on the row, one per path, a dot states
                // the one that drops something; a field is dropped whole
                // with its variable.)
                let drops_something = facts.iter().any(|(f, _, _)| matches!(f, Fact::Drop { path: p, how: h, at_reassign: false, .. } if (p == name || whole(p)) && *h != crate::facts::schema::DropHow::NothingToDrop));
                let how = if whole(path) && *how != crate::facts::schema::DropHow::NothingToDrop { crate::facts::schema::DropHow::Drops } else { *how };
                // (S5d: not for a drop in code no path runs, a loop's closing
                // brace every pass leaves before: what is dropped is stated
                // where it is, the exits' own drop dots.)
                let unrun = self.with_index(ctx.body.function.body, |ix| ix.evidence.unrun_blocks.contains(&occurrence.at.block)).unwrap_or(false);
                if unrun {
                    m.info.push("DROP.R2: the drop's block never runs".to_owned());
                } else if k.needs_drop && !k.reference && (how != crate::facts::schema::DropHow::NothingToDrop || !drops_something) {
                    m.required.push(req("DROP.R2", kind, "dropped", &[how.as_str()]));
                }
                // D10: an exit path's drop on a line that goes on (the
                // column isn't divided there), or a row with several exits.
                let goes_on = ctx.place.legs.values().flatten().any(|iv| iv.to > row && iv.state.has_value());
                if early_exit.is_some() && leg.is_empty() && goes_on || exits.len() > 1 {
                    m.required.push(req("DROP.C1", kind, "exit_path", &[]));
                }
            }
            Fact::ScopeEnd { path, .. } if path == name || whole(path) => {
                let kind = "dot:drop";
                if !m.kinds.contains(&kind) { m.kinds.push(kind); m.required.push(req("DROP.R1", kind, "scope_end", &[])); }
            }
            _ => {}
        }
    }
    any_init
}

/// Stage 2 of `Contract::dot`: emits release (`dot:release`) and last-use
/// (`dot:last_use`) contract requirements and metadata from each member
/// boundary's resolved `ends` and `last_uses`.
fn dot_release_rules(
    &self,
    ctx: &Ctx<'_>,
    row: usize,
    name: &str,
    var: &str,
    members: &[&ModelBoundary],
    m: &mut Mark,
) {
    // Releases, per end occurrence on this mark (its boundaries' `ends`),
    // as the model resolved it: who acts, why the loan ends or goes on.
    // A holder's read before a later lender-only end (D12) is its last
    // use there; the end itself is the lender's.
    let is_here = |p: &crate::facts::EndPlace| p.name == name && ctx.place.locals.contains(&rustc_middle::mir::Local::from_usize(p.local));
    m.loan_ends = members.iter().flat_map(|b| b.ends.iter()).map(|&i| {
        let end = &ctx.body.model.ends[i];
        serde_json::json!({ "body": ctx.body.model.function, "occurrence": end.occurrence,
            "loan": end.loan, "hold_end": end.hold_end, "reason": end.reason,
            "held": end.holders.iter().any(|h| (h.live || h.proven) && is_here(&h.place)),
            "leg": end.leg, "end": end })
    }).collect();
    let allowed_ends: Vec<String> = members.iter().flat_map(|b| b.ends.iter().map(move |&i| (b, &ctx.body.model.ends[i])))
        .filter(|(b, end)| end.reason == EndReason::LoanEnds && !(end.folded && b.row == end.row)
            && end.holders.iter().any(|h| (h.live || h.proven) && is_here(&h.place)))
        .flat_map(|(_, end)| {
            let mut allowed = Vec::new();
            // (The renderer's own path qualifier for this end, G3.)
            let (t, meta, _) = super::on_end_path_meta(ctx.body, ctx.table, end, m.line, String::new(), super::LineMeta::default());
            let qualifier = super::rendered_line(&t, &meta);
            if !qualifier.is_empty() { allowed.push(qualifier); }
            if let Some(info) = ctx.table.loan(ctx.body.function, end.loan) {
                // A qualifier identifies the resolved borrowed place, not
                // merely its root variable (v and the data behind v differ).
                let lender = info.projected.as_ref().map(hm::projected_place_html).unwrap_or_else(|| match &end.lender {
                    Some(Lender::Column(l @ crate::facts::draw_model::Endpoint::Place(_))) => styled_name_html(ctx.body.model.endpoint_wording(l)),
                    Some(Lender::Deref(l @ crate::facts::draw_model::Endpoint::Place(_))) => format!("the data behind {}", styled_name_html(ctx.body.model.endpoint_wording(l))),
                    _ => String::new(),
                });
                if !lender.is_empty() { allowed.push(format!("loan:{lender}")); }
            }
            allowed
        }).collect();
    let mut end_args = vec![var];
    end_args.extend(allowed_ends.iter().map(String::as_str));
    m.end_args = end_args.iter().map(|a| (*a).to_owned()).collect();
    // (fubatch2 item 2: the tuples whose unread field's loan ends on this
    // mark because another part of the tuple is used, `EndWhy::TupleWhole`.)
    let tuple_ends: Vec<usize> = members.iter().flat_map(|b| &b.ends).flat_map(|&i| &ctx.body.model.ends[i].why)
        .filter_map(|w| match w { crate::facts::draw_model::EndWhy::TupleWhole(h, ..) => Some(h.local), _ => None }).collect();
    for b in members {
        for &i in &b.ends {
            let end = &ctx.body.model.ends[i];
            // (A constant's synthetic record: no loan ends, so nothing is
            // owed about one; `static_claims` forbids stating one.)
            if ctx.table.loan(ctx.body.function, end.loan).is_some_and(LoanInfo::is_constant) { continue; }
            // (txfix8 item 1: a copy of a reference passed by value, `Box::new(rx)`'s
            // implicit `&*rx`: no call took a borrow, so the reference's
            // mark owes no end of one. A holder's mark still owes its own.)
            if ctx.table.loan(ctx.body.function, end.loan).is_some_and(|i| i.by_value_argument)
                && !end.holders.iter().any(|h| (h.live || h.proven) && is_here(&h.place)) { continue; }
            // (D34: nor is anything owed, by its holder, about a reborrow of
            // static data, `*text` of a string literal's reference. The
            // lender's side, a call borrowing through it, still owes its end.)
            if ctx.table.static_data(ctx.body.function, end.loan)
                && !(matches!(&end.lender, Some(Lender::Column(l) | Lender::Deref(l)) if ctx.body.model.endpoint_is(l, ctx.place)) || end.lent_columns.iter().any(|c| c == name)) { continue; }
            if macro_panic_end(ctx.body, end) { continue; }
            let kind = "dot:release";
            // The arrow chooses one endpoint, but the occurrence can end
            // several holders' uses and release several restricted columns.
            // Each drawn mark still owes those facts, including a proven
            // former holder whose end explicitly names its earlier last use.
            let holder = end.holders.iter().find(|h| (h.live || h.proven) && is_here(&h.place));
            let lender = matches!(&end.lender, Some(Lender::Column(l) | Lender::Deref(l)) if ctx.body.model.endpoint_is(l, ctx.place))
                || end.lent_columns.iter().any(|c| c == name);
            // (Folded off this row's path: the lender's note states it.)
            let folded = end.folded && b.row == end.row;
            if !folded && (holder.is_some() || lender || end.columns.iter().any(|c| c == name)) {
                // (fubatch2 item 2: on the lender's mark beside such an end,
                // another field of that tuple stopping while the loan goes on
                // (a reborrow keeps it) is that field's own mark's (REL.H2):
                // "slots.0 uses this borrow for the last time" there reads as
                // the reason the other field's loan ended, which is false; the
                // tuple's use is, `tuple_whole`.)
                let tuple_part = |h: &crate::facts::draw_model::EndHolder| lender && end.reason != EndReason::LoanEnds
                    && !h.place.projection.is_empty() && tuple_ends.contains(&h.place.local);
                self.end_requirements(ctx.body, end, m, kind, &|h| ctx.holder_states_its_own_end(end, lender, b.row, &b.ends, h) || tuple_part(h));
            }
            if let Some(h) = holder.filter(|_| !folded) {
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                if end.reason == EndReason::LoanEnds {
                    m.required.push(req("REL.H1", kind, "released", &[]));
                    let who = ctx.table.loan(ctx.body.function, end.loan).map(lender_words).unwrap_or_default();
                    if !who.is_empty() && who != var && who != "<caller>" && who != "<static>" { m.required.push(req("REL.H1", kind, "name", &[&who])); }
                    if h.proven { m.forbidden.push(req("REL.F1", kind, "hedge", &[])); }
                } else {
                    // Handed on, returned, or a caller's loan: the borrow goes on.
                    m.required.push(req("REL.C2", kind, "still_borrowed", &[]));
                    m.forbidden.push(req("REL.F2", kind, "borrow_ends", &end_args));
                }
            } else if lender && end.reason == EndReason::LoanEnds
                // (No release is owed in code that never runs: `running_blocks`.)
                && !self.with_index(ctx.body.function.body, |ix| ix.evidence.diverged_blocks.contains(&end.occurrence.at.block)).unwrap_or(false) {
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                m.required.push(req("REL.R1", kind, "released", &[]));
                if folded { continue; }
                // Whose borrow ended: the holder acting here, else (D12) the
                // holders last used earlier.
                // holders the facts prove (or last used earlier), else the call
                // the loan was given to.
                let whose: Vec<String> = match &end.endpoint {
                    EndEndpoint::Holder(p) => vec![p.name.clone()],
                    EndEndpoint::LenderOnly => {
                        let named: Vec<String> = end.holders.iter().filter(|h| h.proven || h.last_use.is_some())
                            .map(|h| h.place.name.clone()).collect();
                        let consumers = self.with_index(ctx.body.function.body, |ix| ix.evidence.protocol_consumers.get(&(end.loan, end.occurrence.at)).cloned()).flatten();
                        // (The binding that keeps the consumer's result, and
                        // with it this loan, is its holder, not the call that
                        // made it: `it` for `&mut v.iter()`, C026.)
                        // (A binding the end's occurrence finds live, else the
                        // loan's one binding; several former holders don't
                        // say which kept it here.)
                        let ever = ctx.table.loan(ctx.body.function, end.loan).map(|info| info.holders.clone()).unwrap_or_default();
                        let live: Vec<String> = ever.iter().filter(|p| end.holders.iter().any(|h| h.live && h.place.id() == **p)).filter_map(|p| ctx.body.model.place_wording(p).map(str::to_owned)).collect();
                        // (Not a binding never bound on the end's path: the `else`
                        // of `if let Some(x) = v.first()`, where the call's
                        // borrow ends, below.)
                        let scrutinee = end.holders.is_empty() && ctx.body.scrutinee_loans.contains_key(&end.loan);
                        let bound: Vec<String> = ever.iter().filter(|h| !scrutinee && super::bound_place_on_path(ctx.body, h, &end.leg)).filter_map(|p| ctx.body.model.place_wording(p).map(str::to_owned)).collect();
                        let unbound = !ever.is_empty() && bound.is_empty();
                        let ever = bound;
                        let kept = if !live.is_empty() { live } else if end.holders.is_empty() && ever.len() == 1 { ever } else { Vec::new() };
                        if named.is_empty() && consumers.is_some() && !kept.is_empty() {
                            kept
                        } else if named.is_empty() && consumers.is_some() {
                            consumers.unwrap().into_iter().collect()
                        } else if named.is_empty() && !self.with_index(ctx.body.function.body,
                            |ix| ix.evidence.protocol_calls.contains(&end.occurrence.at)).unwrap_or(false) {
                            ctx.table.loan(ctx.body.function, end.loan).and_then(|info| info.to_call.clone())
                                .or_else(|| unbound.then(|| super::loan_call(ctx.body, end.loan)).flatten()).into_iter().collect()
                        } else { named }
                    }
                };
                for w in whose.iter().filter(|w| w.as_str() != "<iterator>").map(|w| crate::expr_visitor_utils::display_text(w)) {
                    // (An operator's call: its symbol names it as well, `&` for `bitand`.)
                    // (D52: a desugared protocol's call is named by its construct.)
                    let construct = match w.as_str() { "index" | "index_mut" => Some("indexing"), "deref" | "deref_mut" => Some("dereference"), _ => None };
                    match crate::facts::draw_model::operator_symbol_of(&w) {
                        Some(symbol) if w != var => m.required.push(req("REL.R2", kind, "names_any", &[&w, symbol, construct.unwrap_or(symbol)])),
                        _ if w != var && construct.is_some() => m.required.push(req("REL.R2", kind, "names_any", &[&w, construct.unwrap_or_default()])),
                        _ if w != var => m.required.push(req("REL.R2", kind, "name", &[&w])),
                        _ => {}
                    }
                }
                if end.remaining.as_ref().is_some_and(|loans| !loans.is_empty()) {
                    m.required.push(req("REL.C1", kind, "still_borrowed", &[]));
                    for (l, h) in end.remaining.iter().flatten().filter_map(|l| shown(&l.holder).map(|h| (l, h))).filter(|(_, h)| h != var) {
                        // (D22: a loan the `for` loop's iterator holds inside its
                        // loop may be named by that iterator, as OWN.C1's.)
                        let iterator = self.with_index(ctx.body.function.body,
                            |ix| ix.evidence.iterator_loans.contains(&l.loan) && ix.evidence.in_iterator_rows(l.loan, row)).unwrap_or(false);
                        // (D52: a desugared call by its construct, as the text names it.)
                        let construct = construct_words(ctx.body, l.loan);
                        m.required.push(if iterator { req("REL.C1", kind, "names_any", &[&h, "<iterator>"]) }
                            else if let Some(w) = &construct { req("REL.C1", kind, "holder_name", &[&h, w]) }
                            else { req("REL.C1", kind, "name", &[&h]) });
                    }
                }
            } else if !folded && end.columns.iter().any(|c| c == name) {
                // An attached projected base need not be a proved holder or
                // the direct lender. The exact end still requires a generic
                // end/continuation clause, without inventing either role.
                if !m.kinds.contains(&kind) { m.kinds.push(kind); }
                let (rule, claim) = if end.reason == EndReason::LoanEnds { ("REL.R1", "released") }
                    else { ("REL.C2", "still_borrowed") };
                m.required.push(req(rule, kind, claim, &[]));
            }
        }
        if !b.last_uses.is_empty() {
            let kind = "dot:last_use";
            if !m.kinds.contains(&kind) { m.kinds.push(kind); }
            m.required.push(req("REL.H2", kind, "last_use", &[]));
            m.forbidden.push(req("REL.F2", kind, "borrow_ends", &end_args));
        }
    }
}

/// Stage 3 of `Contract::dot`: emits structural dot rules for parameter entry,
/// reference writes (`dot:write`), binding completions, branch joins
/// (`dot:join`), implicit scope ends (`fn_exit`/`cleanup`), `process::exit`,
/// forks, and temporary scope-end exemptions, returning whether `dot:write`
/// fired.
#[allow(clippy::too_many_arguments)]
fn dot_structure_rules(
    &self,
    ctx: &Ctx<'_>,
    row: usize,
    name: &str,
    var: &str,
    k: &PlaceKind,
    any_init: bool,
    structures: &BTreeSet<&str>,
    events: &[&str],
    locations: &BTreeSet<rustc_middle::mir::Location>,
    members: &[&ModelBoundary],
    m: &mut Mark,
) -> bool {
    // A parameter's entry: its value comes from the caller.
    if structures.contains("fn_entry") && !any_init && m.kinds.is_empty() {
        let kind = "dot:init";
        m.kinds.push(kind);
        m.required.push(req("INIT.R1", kind, if k.resource && !k.reference { "resource" } else { "value" }, &[]));
        m.required.push(req("INIT.R2", kind, "name", &["<caller>"]));
    }
    // A write through a reference (MIR's store `(*r) = …`, from the value
    // flow's reference writes).
    // Locations come from the selected display dot, including writes
    // without another boundary. A fork sharing its row is not the store.
    let ref_writes: Vec<_> = ctx.body.writes.iter().map(|(w, _)| w)
        .filter(|w| w.column == name && locations.contains(&w.site.at) && ctx.place.locals.contains(&w.local)).collect();
    let ref_write = !ref_writes.is_empty();
    if ref_write {
        let kind = "dot:write";
        m.kinds.retain(|k| *k != "dot:reassign");
        m.required.retain(|r| r.kind != "dot:reassign");
        m.kinds.push(kind);
        m.required.push(req("WRITE.R1", kind, "write", &[var]));
        for write in &ref_writes {
            // The exact stored projection, not the union of loans retained
            // in the reference's region (which can name an intermediate holder).
            if let Some(target) = &write.referent {
                m.required.push(req("WRITE.R2", kind, "name", &[target]));
            } else {
                m.info.push(format!("WRITE.R2: no definite named target for {} at {:?}", write.place, write.site.at));
            }
            if write.caller_referent { m.required.push(req("WRITE.R2", kind, "name", &["<caller>"])); }
            if write.drops_old { m.required.push(req("WRITE.C1", kind, "dropped", &["drops"])); }
        }
        // A separate reference binding and its pointee write can share a
        // dot. Its true holder clause is not a description of the store.
        let binding = k.reference && members.iter().any(|b| b.effects.contains(&Fx::Init) && b.at.is_some()
            && !ref_writes.iter().any(|w| Some(w.site.at) == b.at));
        m.forbidden.push(req("WRITE.F1", kind, "write_misread", &[var, if binding { "binding" } else { "" }]));
    }
    // S2: the binding comes into existence here, where its `let` finishes
    // (`BindingCompletion`): it now owns a resource or holds a value. (The
    // store into its slot before then, on an earlier row, stages the
    // initializer's value: that row's Init fact is the store's.)
    if !any_init && members.iter().any(|b| b.binds.is_some()) {
        let kind = "dot:init";
        m.kinds.push(kind);
        m.required.push(req("INIT.R1", kind, if k.resource && !k.reference { "resource" } else { "value" }, &[]));
    }
    // A join of a branch (and the deferred branch value's join).
    if structures.contains("join") || events.contains(&"branch_join") {
        let kind = "dot:join";
        m.kinds.push(kind);
        // (The joined branches: the ones the dot's join boundaries name,
        // else those joining on the row, the deferred value's join. Each
        // read as the place's own join cell, `PlaceBranch::join_cell`.)
        let mut joined: Vec<&BranchId> = members.iter().filter(|b| b.structure == "join").filter_map(|b| b.branch.as_ref()).collect();
        if joined.is_empty() {
            joined = ctx.body.branches.iter().filter(|(_, (_, join))| *join == Some(row)).map(|(key, _)| key).collect();
        }
        let joined_rows = |key: &BranchId| ctx.body.branches.get(key).copied();
        let state = joined.iter().find_map(|key| ctx.place.plan.branches.get(*key).and_then(|b| b.join_cell.as_ref()));
        if let Some(p) = state.filter(|p| p.has_value()) {
            let u = usable(p);
            m.required.push(req("JOIN.R1", kind, if u == "full" { if k.reference { "reference_any" } else if k.resource { "resource" } else { "value" } } else { "usable" }, &[u]));
        }
        let moved_in_branch = joined.iter().any(|key| {
            let fork_at = ctx.body.model.branch_forks.get(*key).copied();
            let join_at = ctx.body.model.branch_joins.get(*key).copied();
            match (fork_at, join_at) {
                (Some(f), Some(j)) => self.with_index(ctx.body.function.body, |ix| ix.facts.values().flatten()
                    .any(|(fact, occ, _)| matches!(fact, Fact::Move { path, .. } if path == name || is_part_of(path, name))
                        && ctx.body.model.exec_order.can_reach(f, occ.at)
                        && ctx.body.model.exec_order.strictly_acyclic_reaches(occ.at, j))).unwrap_or(false),
                _ => joined_rows(key).and_then(|(fork, _)| fork).is_some_and(|f| self.with_index(ctx.body.function.body, |ix| ix.facts.range(f..row).flat_map(|(_, fs)| fs)
                    .any(|(fact, _, _)| matches!(fact, Fact::Move { path, .. } if path == name || is_part_of(path, name)))).unwrap_or(false)),
            }
        });
        // The incoming paths differ: the edges' states, or a move in a
        // branch that the join's state doesn't show (its branch left).
        let differ = joined.iter().filter_map(|key| ctx.body.branch_hirs.get(*key))
            .filter_map(|hir| self.with_index(ctx.body.function.body, |ix| ix.joins.get(hir).map(|(_, edges)| {
                edges.iter().filter_map(|(_, st)| st.get(name).copied()).collect::<BTreeSet<_>>().len() > 1
            })).flatten())
            .any(|d| d) || moved_in_branch && state.is_some_and(|p| p.init == "own");
        if differ { m.required.push(req("JOIN.R2", kind, "join_why", &[])); }
        if moved_in_branch { m.forbidden.push(req("JOIN.F1", kind, "not_moved_in_branches", &[])); }
        // (A lender whose loan ended on an incoming path and is lent again
        // here: the carriers on the other path, `EndOccurrence::rejoins`.)
        for end in ctx.body.model.ends.iter().filter(|end| end.reason == EndReason::LoanEnds && end.row != row
            && (matches!(&end.lender, Some(Lender::Column(l) | Lender::Deref(l)) if ctx.body.model.endpoint_is(l, ctx.place)) || end.lent_columns.iter().any(|c| c == name))
            && end.rejoins.iter().any(|r| r.branch.as_ref().is_some_and(|b| joined.contains(&b)))) {
            for p in &end.later_continuing {
                m.required.push(req("REL.C2", kind, "continuing_holder", &[&p.name]));
            }
        }
    }
    // A scope end with no fact of its own: a parameter's at the return
    // (MIR has no `StorageDead` for arguments), a shared cleanup.
    // (Not a path's end at a local closure's call that never returns:
    // no scope ends there, `never_returns`.)
    // (agg5, 1682: nor a nothing-to-drop place's path end at a call that
    // never returns, which the mark states as that call's, `quiet_never_return`.)
    let exits_fn = members.iter().any(|b| b.structure == "fn_exit" && b.never_returns.is_none()
        && super::single::quiet_never_return(ctx.body, ctx.rap, b).is_none()
        // (fubatch3 item 1: nor a path's end at a call that never returns
        // with nothing after it on the lane, `never_exit_call`.)
        && super::single::never_exit_call(ctx.body, ctx.place, b).is_none());
    if (exits_fn || structures.contains("cleanup")) && !m.kinds.contains(&"dot:drop")
        && events.iter().any(|e| e.ends_with("go_out_of_scope"))
    {
        m.kinds.push("dot:drop");
        m.required.push(req("DROP.R1", "dot:drop", "scope_end", &[]));
    }
    // (R12, lfP: nor at a call that ends the process, `process::exit`: no
    // scope ends there; the mark says the program ends.)
    if members.iter().any(|b| process_exit_at(ctx.body, b).is_some()) {
        m.required.retain(|q| !(q.rule == "DROP.R1" && q.fact == "scope_end"));
    }
    if structures.contains("fork") && m.kinds.is_empty() { m.kinds.push("dot:fork"); }
    if m.kinds.is_empty() { m.kinds.push("dot:other"); }
    // D27: a temporary has no binding and no scope the student can see.
    // Its drop dot says the temporary is dropped here, and why (the end of
    // its statement, or of its extended lifetime), never "goes out of
    // scope": no scope-end sentence is owed for a temporary place.
    if ctx.place.locals.first().is_some_and(|l| ctx.body.model.temporaries.get(&l.index()).is_some_and(|t| t.name == ctx.place.name)) {
        m.required.retain(|q| !(q.rule == "DROP.R1" && q.fact == "scope_end"));
    }
    ref_write
}

/// Stage 4 of `Contract::dot`: attaches the universal dot forbidden claims
/// (`REASSIGN.F1`, `REASSIGN.F3`, `DROP.F1`..`DROP.F3`, `G2`, `REF.F1`) from
/// the place kind, execution-order history, row facts, and member boundaries.
#[allow(clippy::too_many_arguments)]
fn dot_forbidden_rules(
    &self,
    ctx: &Ctx<'_>,
    row: usize,
    name: &str,
    var: &str,
    k: &PlaceKind,
    any_init: bool,
    ref_write: bool,
    facts: &[(Fact, crate::facts::Occurrence, Vec<String>)],
    structures: &BTreeSet<&str>,
    members: &[&ModelBoundary],
    m: &mut Mark,
) {
    let whole = |p: &str| name.starts_with(&format!("{p}.")) || name.starts_with(&format!("{p}["));
    // Forbidden claims every dot is checked for.
    let kind = m.kinds[0];
    // (On a write through r an assignment does run, to the referent: only
    // a claim that r itself gets a new value is false there.)
    // (Nor on a store into a part, `*b = …`, `grid[1][0] = 7`: a
    // replacement is stored in that part; only a claim that the place
    // itself gets a new value is false there.)
    // (Through any number of derefs: `**b = …`.)
    let part_init = facts.iter().any(|(f, _, _)| matches!(f, Fact::Init { path, .. }
        if is_part_of(path, name) || path.starts_with('*') && is_part_of(&format!("*{}", path.trim_start_matches('*')), name)))
        // (Or a store through a reference no variable holds into what this
        // column owns, `v[0] = …`, `OwnerWrite`.)
        || ctx.body.model.owner_writes.iter().any(|w| w.row == row && w.columns.iter().any(|c| c == name));
    // (An assignment the model draws on another row than its span's, a
    // store after a late join, runs where its boundary is: the members'
    // own MIR locations.)
    let own_init = self.with_index(ctx.body.function.body, |ix| ix.facts.values().flatten()
        .any(|(f, at, _)| matches!(f, Fact::Init { path, .. } if path == name) && members.iter().any(|b| b.at == Some(at.at))))
        .unwrap_or(false);
    // (A loop's exit mark explains the state it has there by the
    // assignment that runs earlier in each pass, before every `break`
    // (F004/F026): an assignment in that loop runs, if not on this row.)
    let loop_assigned = structures.contains("loop_exit") && {
        let heads: Vec<_> = members.iter().filter_map(|b| b.looped.and_then(|lp| lp.head_at)).collect();
        self.with_index(ctx.body.function.body, |ix| {
            if !heads.is_empty() {
                ix.facts.values().flatten().any(|(f, occ, _)|
                    matches!(f, Fact::Init { path, .. } if path == name || is_part_of(name, path))
                        && heads.iter().any(|&head| ctx.body.model.exec_order.in_loop(head.block, occ.at)))
            } else {
                ix.loops.iter().filter(|(first, last)| *first <= row && row <= *last)
                    .any(|(first, last)| ix.facts.range(*first..=*last).flat_map(|(_, fs)| fs)
                        // (An assignment to the whole, `p = P {..}`, gives its fields
                        // `p.name` and `p.n` new values too, F011/F016.)
                        .any(|(f, _, _)| matches!(f, Fact::Init { path, .. } if path == name || is_part_of(name, path))))
            }
        }).unwrap_or(false)
    };
    // (A store into a whole the column is an owned field of, `*bp = P {..}`
    // for `bp.b`, assigns the field too: the model's `reassigned_value`,
    // from the MIR destination's place prefix, F019.)
    let whole_assigned = members.iter().any(|b| b.reassigned_value);
    if !any_init && !own_init && !loop_assigned && !whole_assigned && !facts.iter().any(|(f, _, _)| matches!(f, Fact::Repoint { .. })) {
        m.forbidden.push(req("REASSIGN.F1", kind, if ref_write || part_init { "reassign_self" } else { "reassign_word" }, &[var]));
    }
    // D5: "only if no branch above moved it" is false where nothing moved
    // it before, or an assignment after a move can refill it (the drop
    // flag is set again).
    let member_pos: Vec<_> = members.iter().filter_map(|b| ctx.body.model.boundary_pos(b)).collect();
    let (first_move, refill) = self.with_index(ctx.body.function.body, |ix| {
        if !member_pos.is_empty() {
            let moves: Vec<_> = ix.facts.values().flatten()
                .filter(|(f, occ, _)| matches!(f, Fact::Move { path, .. } if path == name || is_part_of(path, name))
                    && member_pos.iter().any(|&mp| ctx.body.model.exec_order.can_reach(occ.at, mp)))
                .map(|(_, occ, _)| occ.at).collect();
            let first = moves.iter().copied().min_by_key(|&at| ctx.body.model.exec_order.key(at));
            let refill = first.is_some_and(|m_at| ix.facts.values().flatten()
                .any(|(fact, occ, _)| matches!(fact, Fact::Init { path, .. } if path == name)
                    && member_pos.iter().any(|&mp| ctx.body.model.exec_order.between(m_at, occ.at, mp))));
            (first.map(|_| row), refill)
        } else {
            let first = ix.facts.range(..=row).find(|(_, fs)| fs.iter().any(|(f, _, _)| matches!(f, Fact::Move { path, .. } if path == name || is_part_of(path, name))))
                .map(|(r, _)| *r);
            let refill = first.is_some_and(|f| ix.facts.range(f..=row).flat_map(|(_, fs)| fs)
                .any(|(fact, _, _)| matches!(fact, Fact::Init { path, .. } if path == name)));
            (first, refill)
        }
    }).unwrap_or((None, false));
    if first_move.is_none() || refill { m.forbidden.push(req("REASSIGN.F3", kind, "nothing_above", &[])); }
    if !k.needs_drop || k.reference { m.forbidden.push(req("DROP.F1", kind, "drop_word", &[var])); }
    // (A call that never returns: as a panic unwinds out of it, every
    // place of the frame goes out of scope there.)
    // (D31: a loop body's own binding goes out of scope at the end of each
    // pass, which its loop-end dot states.)
    let ends_here = members.iter().any(|b| b.effects.iter().any(|e| matches!(e, Fx::Drop | Fx::ScopeEnd | Fx::StorageDead)) || b.pass_scope)
        || structures.contains("fn_exit") || structures.contains("cleanup") || structures.contains("never_returns")
        || members.iter().any(|b| b.at.is_some_and(|at| ctx.body.diverging.contains_key(&at)));
    // (S5d: nor where the place's scope ends on this row on some path, an
    // exit's: the mark may say so on that path, as an exit fold does. Was
    // `scope_end_stated`, the renderer's record that it said so.)
    let exit_end = self.with_index(ctx.body.function.body, |ix| ix.facts.get(&row).into_iter().flatten().any(|(f, occ, _)| match f {
        Fact::ScopeEnd { path, .. } => path == name || whole(path),
        Fact::Drop { path, at_reassign: false, .. } => (path == name || whole(path)) && occ.exit.is_some(),
        _ => false,
    })).unwrap_or(false);
    if !ends_here && !exit_end { m.forbidden.push(req("DROP.F2", kind, "out_of_scope", &[var])); }
    let had_value = self.with_index(ctx.body.function.body, |ix| {
        if !member_pos.is_empty() {
            ix.facts.iter().flat_map(|(&r, fs)| fs.iter().map(move |item| (r, item)))
                .any(|(r, (f, occ, _))| matches!(f, Fact::Init { path, .. } if path == name)
                    && r != row
                    && member_pos.iter().any(|&mp| ctx.body.model.exec_order.strictly_can_reach(occ.at, mp)))
        } else {
            ix.facts.range(..row).flat_map(|(_, fs)| fs)
                .any(|(f, _, _)| matches!(f, Fact::Init { path, .. } if path == name))
        }
    }).unwrap_or(false)
        || ctx.place.boundaries.iter().any(|b| b.structure == "fn_entry"
            && if !member_pos.is_empty() {
                ctx.body.model.boundary_pos(b).is_some_and(|bp| b.row != row
                    && member_pos.iter().any(|&mp| ctx.body.model.exec_order.strictly_acyclic_reaches(bp, mp)))
            } else { b.row < row });
    if had_value { m.forbidden.push(req("DROP.F3", kind, "never_assigned", &[])); }
    if !k.resource && !k.reference { m.forbidden.push(req("G2", kind, "resource_word", &[var])); }
    if !k.copy && !k.reference { m.forbidden.push(req("G2", kind, "copyable_word", &[var])); }
    if k.reference { m.forbidden.push(req("REF.F1", kind, "owner_word", &[var])); }
}

/// The rules for a dot: its place's facts on its row, classified into the
/// contract's dot kinds (a dot can be several: a move and a scope end).
#[allow(clippy::too_many_arguments)]
fn dot(
    &mut self,
    ctx: &Ctx<'_>, leg: &Leg, row: usize, line: usize, hash: u64, events: &[&str],
    locations: &BTreeSet<rustc_middle::mir::Location>, members: &[&ModelBoundary],
) {
    let name = ctx.rap.name().clone();
    let var = crate::expr_visitor_utils::display_text(&name);
    let k = self.place_kind(ctx);
    let mut m = Mark {
        elem: rv_attrs::DOT, var: var.clone(), line, detail: events.join(" "), hash: Some(hash), fn_line: ctx.body.fn_line,
        ..Default::default()
    };
    let facts = self.row_facts(ctx, row, members);
    let before = ctx.cell_before_at(leg, row, members.iter().find_map(|b| ctx.body.model.boundary_pos(b))).and_then(|o| o.cell.ok());
    let after = ctx.cell_after_at(leg, row).and_then(|o| o.cell.ok());
    let structures: BTreeSet<&str> = members.iter().map(|b| b.structure).collect();

    let any_init = self.dot_fact_rules(ctx, leg, row, &name, &var, &k, &facts, members, &mut m);
    self.dot_release_rules(ctx, row, &name, &var, members, &mut m);
    let ref_write = self.dot_structure_rules(ctx, row, &name, &var, &k, any_init, &structures, events, locations, members, &mut m);
    self.dot_forbidden_rules(ctx, row, &name, &var, &k, any_init, ref_write, &facts, &structures, members, &mut m);

    let kind = m.kinds[0];
    evidence::dot(self, ctx, &mut m, leg, row, members, before, after);
    self.general_forbidden(&mut m, kind, line, Some(ctx.body.function.body), &mir_spelled_bindings(ctx.body));
    m.required.sort();
    m.required.dedup();
    self.push_mark(m);
}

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

/// The source an `Init`'s `from` names: a call's function, the place a
/// reference or a copy is made of. A literal or an aggregate names none.
fn init_source(from: &str) -> Option<String> {
    let from = from.trim();
    if let Some(call) = from.strip_suffix("()") {
        return Some(call.rsplit('.').next().unwrap_or(call).to_owned());
    }
    let bare = from.trim_start_matches("&mut ").trim_start_matches('&').trim();
    (!bare.is_empty() && bare.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.'))
        .then(|| root_of(bare)).filter(|r| !r.chars().next().is_some_and(|c| c.is_ascii_digit()))
}

/// A stop bar: an arm that never reaches its join. The contract asks
/// nothing of it beyond G1/G6.
impl ContractState {
fn stop_bar(&mut self, ctx: &Ctx<'_>, line: usize, hash: u64) {
    let var = crate::expr_visitor_utils::display_text(ctx.rap.name());
    let mut m = Mark { elem: rv_attrs::STOP_BAR, var: var.clone(), line, hash: Some(hash), fn_line: ctx.body.fn_line, ..Default::default() };
    m.kinds.push("exit_bar");
    self.general_forbidden(&mut m, "exit_bar", line, Some(ctx.body.function.body), &mir_spelled_bindings(ctx.body));
    self.push_mark(m);
}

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
                from: None, to: endpoint(to), status: Some(format!("{class} exempt:temporary_source")), effect: Some(id.clone()),
                disposition: Some("exempt:temporary_source".to_owned()), why: None, targets: Vec::new(), target: None, producer: None, home: None, stmt: None, token: None, limitation: None, fold_dest: None, roles: Vec::new(), ..Default::default()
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
                e.occurrence == *call && e.slot == crate::facts::draw_model::EffectSlot::Operand(*operand))))
            .collect();
        let recs: Vec<&ArrowRecord> = own.iter().copied().chain(consumer.iter().copied()).collect();
        // G4: a transport of this effect (the flow service's, by its fact
        // effects) owes its clause on the statement tagged with it
        // (`transport_targets`). S5e: built from the model; whether its
        // statement was placed is the final SVG's (`homes_from_svg` falls
        // back to the item built without it when none was).
        let transports = transport_targets(body, |t| t.proof.effects.contains(id));
        let build = |transport: Option<Vec<FoldTarget>>| -> Census {
        let exemption = body.model.transfer_exemptions.iter().find(|(at, _)| *at == id.occurrence).map(|(_, why)| *why);
        let mut why = None;
        let status = match (&t, &written) {
            _ if !runs => "exempt:not_runtime".to_owned(),
            // (An operator's or a condition's operand copy, by its MIR
            // statement or call source: no teaching fact, answer 3.)
            _ if exemption.is_some() => format!("exempt:{}", exemption.unwrap_or_default()),
            // (D51: a Copy operand fed to `?`, `Try::branch`'s argument, is
            // an operator's operand too.)
            _ if transfer == "copy" && self.with_index(body.function.body, |ix| ix.evidence.try_branch_calls.contains(&id.occurrence.at)).unwrap_or(false) => "exempt:operator".to_owned(),
            // (The same, where the copy goes into a temporary the operator,
            // the condition or the `?` then reads.)
            _ if let (true, Some(Consumer::Operand(why))) = (transfer == "copy", consumed) => format!("exempt:{why}"),
            // (A copy nothing reads, the value of `o?;`: it goes to no place.)
            _ if transfer == "copy" && matches!(consumed, Some(Consumer::Discarded)) => "exempt:discarded".to_owned(),
            // (fx9: the source is a variable the fixture leaves undrawn.)
            _ if own.iter().filter_map(|r| r.source_place.as_ref()).any(undrawn) => "exempt:undrawn_source".to_owned(),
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
            crate::facts::draw_model::EffectSlot::Loan(l) => Some(l.loan), _ => None }).next();
        let keepers = if loan_kind.is_some() {
            let calls = recs.iter().filter(|r| r.loan == loan).filter_map(|r| match &r.arrow {
                Arrow::Borrow { holder, .. } => holder.call_at(),
                _ => None,
            }).collect::<BTreeSet<_>>();
            stored_keepers(body, row, &calls, loan)
        } else { Vec::new() };
        let kept_elsewhere = !keepers.is_empty() && t.as_ref().is_none_or(|t| !keepers.contains(t));
        let exempt = (status.starts_with("exempt:")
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
                crate::facts::draw_model::EffectSlot::Loan(l) => Some(l.loan), _ => None }).find_map(|l| body.scrutinee_loans.get(&l)) {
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
                crate::facts::draw_model::EffectSlot::Place(p) => Some(p), _ => None });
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
            else if status.starts_with("folded:") || status.starts_with("exempt:") { status.clone() }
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
    for (arrow_id, r) in body.model.arrow_records.iter().enumerate().filter(|(_, r)| r.effect.as_ref().is_none_or(|e| matches!(e.slot, crate::facts::draw_model::EffectSlot::Result)) && r.from_call.is_some() && r.call_result.is_some()) {
        let row = super::arrow_row(&r.arrow);
        let (callee, to) = match &r.arrow {
            Arrow::Move { from, to, .. } | Arrow::Copy { from, to, .. } => (body.model.endpoint_wording(from).to_owned(), body.model.endpoint_wording(to).to_owned()),
            Arrow::Return { from, .. } => (body.model.endpoint_wording(from).to_owned(), "<return>".to_owned()),
            _ => continue,
        };
        let t = endpoint(&to);
        let macro_name = |n: &str| n.trim_end_matches("()").ends_with('!') || n.starts_with("$crate");
        // (D46.2: the result of a call that never returns is never stored.)
        let never = r.at.as_ref().is_some_and(|at| body.model.never_returning.calls.iter().any(|c| c == at));
        let status = if drawn.contains(&r.arrow) { "drawn".to_owned() }
            else if never { "exempt:not_runtime".to_owned() }
            else if r.callable.is_some() { "folded:closure-call".to_owned() }
            else if macro_name(&callee) && macro_name(&to) { "folded:macro_internal".to_owned() }
            else if let Some(p) = r.from_protocol.filter(|p| *p != "closure-call") { format!("folded:{p}") }
            else if r.staged_branch_result { "folded:staged".to_owned() }
            // (CR16, D13: a result handed to a string literal pattern's
            // comparison, `s.as_str()` into MIR's `eq`: the construct, not
            // a call, receives it.)
            else if r.protocol == Some("pattern") { "folded:pattern".to_owned() }
            else { format!("not_drawn:{}", skipped.get(&r.arrow).copied().unwrap_or("not_converted")) };
        let exempt = matches!(status.as_str(), "drawn" | "exempt:not_runtime" | "folded:macro_internal" | "folded:index" | "folded:deref" | "folded:for-loop" | "folded:try" | "folded:pattern");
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
    id: &crate::facts::draw_model::EffectId, runs: bool, census_req: &dyn Fn(&'static str, &[&str]) -> Req) {
    let loan = match &id.slot { crate::facts::draw_model::EffectSlot::Loan(l) => Some(l.loan), _ => None };
    let ends: Vec<usize> = body.model.ends.iter().enumerate().filter(|(_, e)| e.occurrence == id.occurrence && Some(e.loan) == loan).map(|(i, _)| i).collect();
    // (Where the drawing puts it: the row of the boundary the model
    // attaches it to, else its occurrence's, else the fact's.)
    let end_row = body.model.places.values().flat_map(|p| &p.boundaries).find(|b| b.ends.iter().any(|i| ends.contains(i))).map(|b| b.row)
        .or_else(|| ends.first().map(|&i| body.model.ends[i].row)).unwrap_or(row);
    let arrow = body.model.arrow_records.iter().any(|r| matches!(r.arrow, Arrow::Release { .. }) && r.ends.iter().any(|i| ends.contains(i)) && drawn.contains(&r.arrow));
    let (lender, holder) = (endpoint(from).filter(|l| !l.starts_with('<')), endpoint(to).filter(|h| !h.starts_with('<')));
    // (D14: a caller's loan doesn't end in the callee; there, the holder
    // stops using it, or never uses it, and the caller's borrow goes on.)
    let caller = matches!(&id.slot, crate::facts::draw_model::EffectSlot::Loan(l) if l.origin == "caller");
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
    let status = if !runs || excluded { "exempt:not_runtime" } else if constant { "exempt:constant" } else if raw_ptr_coercion { "exempt:raw_ptr_coercion" }
        else if by_value { "exempt:by_value_copy" } else if body.model.reborrow_kills.contains(id) { "exempt:reborrow_kill" } else if arrow { "drawn" }
        else if panic_leg { "exempt:unwind_note_off" }
        else if roles.is_empty() { "exempt:temporaries" } else { "folded:statement" };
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
    if status.starts_with("exempt:") { roles.clear(); }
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
    id: &crate::facts::draw_model::EffectId, census_req: &dyn Fn(&'static str, &[&str]) -> Req) {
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

fn try_stmt(body: &SingleBody, id: &crate::facts::draw_model::EffectId) -> String {
    crate::facts::draw_model::sites::try_stmt(body.function.body.index.as_u32(), id)
}

fn result_stmt(body: &SingleBody, arrow: &Arrow) -> Option<String> {
    crate::facts::draw_model::sites::result_stmt(body.function.body.index.as_u32(), &body.model.arrow_records, arrow)
}

use crate::facts::draw_model::sites::{note_stmt, scope_stmt};

/// D46.2: whether a transport runs (a store in code that never runs, or
/// past a call that never returns, is no runtime transfer), by its fact
/// effects, else by its block.
pub(crate) fn v2_transport(body:&SingleBody,t:&crate::facts::draw_model::transfers::Transfer)->bool{
    !super::transport_restated(body,t) && transport_runs(body,t)
}

fn transport_runs(body: &SingleBody, transfer: &crate::facts::draw_model::transfers::Transfer) -> bool {
    let effects: Vec<_> = body.model.transfer_inventory.iter().filter(|i| transfer.proof.effects.contains(&i.id)).collect();
    (if effects.is_empty() { body.model.running.contains(&transfer.at.block) } else { effects.iter().any(|i| i.runs) })
        && !body.model.never_returning.cuts_transfer(transfer)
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
