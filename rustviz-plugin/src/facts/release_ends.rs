//! Release semantics, resolved once at the fact's actual CFG occurrence.
//! Display rows and intervals never prove that a holder is alive.
use crate::facts::draw_model::{BranchId, Leg};
use crate::row_space::RowOf;
use super::*;
use crate::facts::liveness::Liveness;
use crate::facts::schema::HolderEndProof;
use rustc_middle::mir::{Location, Operand, RETURN_PLACE};
use rustc_middle::mir::visit::{MutatingUseContext, PlaceContext, Visitor};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EndReason {
    LoanEnds,
    HolderStopsUsing,
    ForwardedTo(Vec<EndPlace>),
    /// txfix13 item 5: the holder is borrowed itself here (`let q = &mut z`
    /// borrows z, not z's referent): it still holds its reference, which
    /// the destination can reach through it (`**q`). Nothing is passed on.
    BorrowedBy(Vec<EndPlace>),
    Returned,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct EndHolder {
    pub place: EndPlace,
    /// The value generation(s), and the actual reads that prove provenance.
    pub proofs: Vec<HolderEndProof>,
    pub live: bool,
    /// The displayed container stands for a reference slot inside an enum
    /// payload. Its slot's end does not prove a whole-container last use.
    #[serde(skip)]
    pub contained_reference: bool,
    pub last_use: Option<usize>,
    /// txfix20: the end is on an edge that never runs, and the borrow
    /// checker's paths into it (never-run edges included) don't agree on
    /// `last_use`, which only the paths that run give: "was last used at
    /// L<n>" isn't said (`EndWhy::Dead` instead).
    #[serde(skip)]
    pub last_use_runtime_only: bool,
    #[serde(skip)]
    pub last_at: Option<Location>,
    pub proven: bool,
    /// A store gives the holder a new value later on this mark (`best =
    /// match … { _ => best }`), maybe the same reference again.
    pub reassigned_here: bool,
    /// The end's own store gives the holder this loan (`h.r = &u`), by the
    /// stored value's provenance.
    pub stores_loan: bool,
    /// The holder's value before the end's store carries the loan, so the
    /// store replaces the reference that held it (`h.r = &t; h.r = &u`).
    pub held_before: bool,
    pub before: CellRef,
    pub after: CellRef,
    /// The holder keeps the loan only through its referent (`it = &mut
    /// v.iter()`: the iterator it points to holds v's loan), not as the
    /// reference the loan made or one derived from it.
    pub through_referent: bool,
    /// An indirect store reaches this iterator item's reference slot.
    #[serde(skip)]
    pub item_written: bool,
    /// mf7: a store every path to the end runs gave the holder another
    /// reference (`Fact::Repoint`), and no fact proves it holds this loan.
    pub repointed_away: bool,
    /// D53 (intR1 T082): the holder was given the loan's reference earlier
    /// in the end's own block (`[x1, rest @ ..] => {}`), and nothing reads it
    /// after that store: it never keeps the loan live, so its borrow ends at
    /// once, with the loan's.
    pub unused_store: bool,
    /// K2/K3 (lfG1): the loans whose references the holder's slot can
    /// contain at the end, by MIR value flow over every reaching value
    /// (`Flow::value`, `Stop::Contents`): `None` where a reaching value isn't
    /// a borrow made in this body (a call's result, a parameter, a
    /// constant) or the flow is incomplete. Two or more: what the holder
    /// refers to depends on the path (G5); one: it refers to that loan's
    /// referent; a loan not among them is kept only by the holder's
    /// lifetime (D2), not by its reference.
    #[serde(skip)]
    pub contents: Option<BTreeSet<usize>>,
    /// fubatch1 item 1: a store through a reference into the holder
    /// (`mem::swap(&mut r1, &mut r2)`, `*r2 = &mut b` with `r2 = &mut
    /// r1`; `slot_writes`) gave it another value, which by MIR value flow
    /// (`contents`) isn't this loan's: the borrow checker keeps the loan by
    /// the holder's lifetime alone (D2), not by its reference. (txfix16:
    /// also a field holder none of whose values at the end carries the
    /// loan, by MIR value flow: it was given other references on every
    /// path, `h.r = &c` in both arms.)
    #[serde(skip)]
    pub rewritten: bool,
    /// txfix6 item 1: another place this borrow flowed into (a copy of the
    /// holder's reference, a reborrow through it) reads it later on the
    /// end's path, by MIR order within one pass and MIR value flow: the
    /// holder's last read is not the borrow's last use, so it is no reason
    /// for the end (`let mut cur = list;` then `match cur`).
    #[serde(skip)]
    pub superseded: bool,
    /// txfix15 C076: some assignment to the holder's slot in this body
    /// leaves it carrying this loan, by MIR value flow (`x = &b;` before
    /// `x = y;`): "x held this borrow" is true of it even where it refers
    /// elsewhere by the end. False for a holder the loan only reaches by
    /// its lifetime (`pair.left` of `swapped(&a, &b)`, which holds `&b`).
    #[serde(skip)]
    pub ever_carried: bool,
    /// r57k2 B1: by MIR value flow, the holder's values at the end are all
    /// traced, and some carry this loan while others don't
    /// (`Flow::carries_on_some_paths`): `let mut r = &t; if c { r = &s; }`
    /// before `println!("{r}")`. Its read there uses this borrow only on
    /// the paths whose value carries it.
    #[serde(skip)]
    pub carried_on_some_paths: bool,
    /// r57k2 B1: MIR reads the holder's value again after its last read
    /// before this end (`last_at`), on a path that doesn't reach the end
    /// (by liveness after that read: `let r = &*m; if c { drop(m); return;
    /// }`): that read is its last use on the end's paths only.
    #[serde(skip)]
    pub read_on_other_paths: bool,
    /// sp2: the paths on which MIR reads the holder's value again after its
    /// last read before this end (`last_at`), each by the arms it takes
    /// (`Liveness::later_read_arms`; `None`: not traced). A drawn leg one of
    /// them agrees with names a path on which that read isn't the holder's
    /// last use: a `let … else`'s `else` that reads it and returns is on the
    /// `if`'s path of an end after the let-else's join.
    #[serde(skip)]
    pub later_read_arms: Option<Vec<Vec<(BranchId, usize)>>>,
    /// r57k2: a loan of the holder itself (`let rd2 = &rd;`, `let g = ||
    /// f();` capturing f by reference) is in scope after its last read
    /// (`last_at`): what holds that loan reads the holder's reference
    /// through it later, so that read isn't the holder's last use.
    #[serde(skip)]
    pub lent_itself_after: bool,
}

/// REL.C3: why an end happens where it does, resolved once from the facts
/// that place it (the holders' MIR reads and stores, the call the loan is
/// passed to, borrowck's region), never from the wording: D2's region,
/// the call, then one reason per holder the facts prove. A reason the
/// facts don't establish is not stated.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EndWhy {
    /// D2: the borrow checker keeps the loan until this region holder's
    /// last use (one lifetime covers every reference the holder held).
    Region(String),
    /// The holder uses the loan for the last time on this mark: its read's
    /// line (a mark drawn on another row, a loop's exit at its closing
    /// row, says when).
    LastUse(EndPlace, usize),
    /// The holder last used the loan on an earlier row (D12): its line.
    LastUsedAt(EndPlace, usize),
    /// A holder the facts name for the end without proving it held the
    /// loan, by its last read: stated only where no holder acts (D12).
    Named(EndPlace, usize),
    /// The holder is given the reference here and isn't used while it
    /// holds it: the loan ends right after the store.
    Unused(EndPlace),
    /// The store here gives the holder another reference, replacing the
    /// one that held the loan, and nothing uses the loan after it
    /// (`h.r = &t; h.r = &u;`: the loan of `t` lasts until the second
    /// store, a use of `h`, then ends).
    Replaced(EndPlace),
    /// The loan borrowed through the holder itself (`*slice`) and the store
    /// that gives the holder a new reference overwrites it (`slice = &mut
    /// slice[1..]`): the borrow checker kills a loan of the data behind a
    /// reference when the reference is assigned, whatever is used later.
    Overwritten(EndPlace),
    /// A holder the facts prove held the loan isn't used again, with no
    /// single earlier read reaching the end.
    Dead(EndPlace),
    /// txfix8 item 3: a holder that held the loan whose last read isn't
    /// the loan's last use: a place its value went into (a copy, a reborrow,
    /// a call's result its signature ties to it) reads it later on the path
    /// (`EndHolder::superseded`). Named as whose borrow ended, with no
    /// "last used at".
    Held(EndPlace),
    /// mf7: the end is the drop of the holder, or of the value it is part
    /// of (`h` for `h.0`): the destructor's use of the reference is the
    /// loan's last. The dropped place's name, whether the drop is of the old
    /// value at a reassignment, and whether a runtime drop flag decides it.
    Dropped(EndPlace, String, bool, bool),
    /// The `for` loop's iterator holds the loan and the end is on the
    /// loop's `None` edge (`iterator_exhaustion`): the iterator runs out of
    /// items, and that ends its use of the loan.
    Exhausted(EndPlace),
    /// The call the loan is passed to returns; for an operator the student
    /// wrote, its words (D19: `the comparison `a == b``).
    CallReturns(String, Option<String>),
    /// fubatch2 item 2: the holder is a field of a tuple variable that
    /// nothing reads after it got the loan, and the end is at a use of
    /// another part of that tuple (`let slots = (&v, &v); let c =
    /// &*slots.0;`: the loan in `slots.1` ends there). NLL keeps every
    /// region in a local's type live while the local is, so the loan
    /// lasts while the tuple is in use. The tuple's name. hfix1 C1: also a
    /// field of a struct or array variable whose last use, through another
    /// part, is the loan's (`nll_last_uses`); whether it is a tuple.
    TupleWhole(EndPlace, String, bool),
    /// hfix1 C3: the loan of the data behind the first place's reference
    /// (`*r`) is killed here, because `r` is given another reference
    /// (`false`) or goes out of scope (`true`), but the second, which holds
    /// the reborrow, still uses it after the end (by rustc's facts): what
    /// `r` pointed to stays borrowed through it. (Not the line of that
    /// use: a mark speaks for its own row, G6.)
    Killed(EndPlace, EndPlace, bool),
}

/// G3: the path an end is on, by compiler identity: the arm a switch edge
/// enters (`SwitchExit`) for an end on that edge, or the arm the end's
/// sample runs in where a sibling arm shares its row. The renderer names
/// an arm by its label (`path_labels`); a loop's test by where its edge
/// goes. A switch with no committed arm (a guard still to run, a macro's
/// internal test) has no path: nothing is said about it.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) struct PathId {
    /// The body-local compiler branch identity.
    pub branch: BranchId,
    pub arm: usize,
    pub kind: PathKind,
    /// A `Chain` path's words ("`c` is true"): the test the part runs after.
    pub words: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum PathKind {
    /// An `if`/`else`, `if let`, `match` arm or `?` outcome.
    Arm,
    /// A loop's test leaves the loop (a `for` loop's `None`, a `while`
    /// condition that is false).
    LoopExit,
    IteratorExhausted,
    /// A loop's test runs the loop's body.
    LoopPass,
    /// A `let … else`'s pattern matches, or doesn't (its `else` runs).
    LetElseMatches,
    LetElseFails,
    /// An arm of a macro's own branch (`assert_eq!`'s test): no path the
    /// student wrote, only one inside the invocation.
    InMacro,
    /// The right side of a `&&` or `||` the student wrote: it runs only
    /// where the left side is true (`&&`) or false (`||`).
    Chain,
    /// F2 (cn2): a match guard's false edge, the test that commits to no
    /// arm (the match goes on to the next arm's test). Its words name the
    /// guard ("the guard `x < 0` is false").
    TestFails,
    /// lfT (R5, G3): an end after a loop, reached from its exits on
    /// paths that differ: the exits on which the loan is still live
    /// here ("the loop ended with `break ra`"); the others, where it had
    /// already ended, are the end's `bypassed` lines.
    LoopBreak,
}

/// lfT (R5): a loop exit, a `break` (written, or a `while` / `for`
/// head's desugared one, `exhaustion`) and a running block of its own
/// code: a MIR location whose HIR node is the `break` or inside it.
pub(crate) struct BreakExit { pub jump: rustc_hir::HirId, pub block: rustc_middle::mir::BasicBlock, pub exhaustion: bool }

/// lfT (R5): each loop of the body (not in a closure) with its exits.
pub(crate) fn loop_break_exits(tcx: TyCtxt<'_>, body: &Body<'_>, runs: &BTreeSet<rustc_middle::mir::BasicBlock>)
    -> Vec<(rustc_hir::HirId, rustc_span::Span, Vec<BreakExit>)> {
    use rustc_hir::ExprKind;
    struct V { loops: Vec<(rustc_hir::HirId, rustc_span::Span)>, breaks: rustc_data_structures::fx::FxIndexMap<rustc_hir::HirId, (rustc_hir::HirId, bool)> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for V {
        fn visit_expr(&mut self, e: &'tcx rustc_hir::Expr<'tcx>) {
            match e.kind {
                ExprKind::Closure(..) => return,
                ExprKind::Loop(..) => self.loops.push((e.hir_id, e.span)),
                ExprKind::Break(dest, _) => if let Ok(target) = dest.target_id {
                    let exhaustion = matches!(e.span.desugaring_kind(),
                        Some(rustc_span::DesugaringKind::ForLoop | rustc_span::DesugaringKind::WhileLoop));
                    self.breaks.insert(e.hir_id, (target, exhaustion));
                },
                _ => {}
            }
            rustc_hir::intravisit::walk_expr(self, e);
        }
    }
    let Some(def_id) = body.source.def_id().as_local() else { return Vec::new() };
    let mut v = V { loops: Vec::new(), breaks: Default::default() };
    rustc_hir::intravisit::Visitor::visit_body(&mut v, tcx.hir_body_owned_by(def_id));
    // (The `break`'s own jump where there is one, a `goto` of its code,
    // after its value: else any block of its code.)
    let mut blocks: rustc_data_structures::fx::FxHashMap<rustc_hir::HirId, (bool, rustc_middle::mir::BasicBlock)> = Default::default();
    for (bb, data) in body.basic_blocks.iter_enumerated().filter(|(bb, data)| runs.contains(bb) && !data.is_cleanup) {
        for index in 0..=data.statements.len() {
            let id = body.location_to_hir_id(Location { block: bb, statement_index: index });
            if let Some(jump) = std::iter::once(id).chain(tcx.hir_parent_id_iter(id)).find(|id| v.breaks.contains_key(id)) {
                let goto = index == data.statements.len() && matches!(data.terminator().kind, TerminatorKind::Goto { .. });
                let entry = blocks.entry(jump).or_insert((goto, bb));
                if goto && !entry.0 { *entry = (true, bb); }
            }
        }
    }
    let blocks: rustc_data_structures::fx::FxHashMap<_, _> = blocks.into_iter().map(|(k, (_, b))| (k, b)).collect();
    v.loops.into_iter().map(|(id, span)| {
        let exits = v.breaks.iter().filter(|(_, (target, _))| *target == id)
            .filter_map(|(&jump, &(_, exhaustion))| Some(BreakExit { jump, block: *blocks.get(&jump)?, exhaustion })).collect();
        (id, span, exits)
    }).collect()
}

/// lfT (R5): how a loop's exit leaves it, as the condition a path takes
/// ("the loop ended with `break ra`"): a written `break` by its source
/// (or its line, where that is long), a `while`'s false condition, a
/// `for` loop's exhausted iterator.
pub(crate) fn loop_exit_words(tcx: TyCtxt<'_>, jump: rustc_hir::HirId, exhaustion: bool) -> Option<String> {
    use rustc_hir::{ExprKind, LoopSource, Node};
    let Node::Expr(brk) = tcx.hir_node(jump) else { return None };
    let ExprKind::Break(dest, _) = brk.kind else { return None };
    let Node::Expr(lp) = tcx.hir_node(dest.target_id.ok()?) else { return None };
    let ExprKind::Loop(_, _, source, _) = lp.kind else { return None };
    if super::is_macro_expansion(lp.span) { return None; }
    if exhaustion {
        return match source {
            LoopSource::While => Some("the loop's condition was false".to_owned()),
            LoopSource::ForLoop => Some("the loop's iterator ran out of items".to_owned()),
            LoopSource::Loop => None,
        };
    }
    if brk.span.from_expansion() { return None; }
    let snippet = tcx.sess.source_map().span_to_snippet(brk.span).ok()
        .map(|t| crate::utils::one_line(&t))
        .filter(|t| t.len() <= 30 && !t.contains('`'));
    Some(match snippet {
        Some(text) => format!("the loop ended with `{text}`"),
        None => format!("the loop ended with the `break` at L{}", tcx.row_of(brk.span).0),
    })
}

/// The path of a switch successor edge (`at` -> `to`), when the switch
/// commits to one arm there.
/// txfix27 C012: an end on the real edge of the `falseEdge` an arm is
/// entered through after its pattern's test (`if let Some(_) = o`: MIR
/// `switchInt(discriminant(o)) -> [1: bb4, ..]`, `bb4: falseEdge -> [real:
/// bb5, imaginary: bb9]`) happens on that arm's path, as one on the
/// switch's own edge does: borrowck's imaginary edge into the next arm
/// keeps the loan there. The switch edge it is on: the block's one
/// predecessor's `SwitchInt`, into this block. Only for an arm the student
/// wrote, of an `if let` or a `match`: a `for` or `while let`'s desugared
/// match words its paths by the loop (`switch_path`), from the edge itself.
pub(crate) fn arm_entry_switch_edge(tcx: TyCtxt<'_>, body: &Body<'_>, facts: &BodyFacts, at: Location, to: Option<Location>) -> Option<(Location, Location)> {
    use rustc_hir::{ExprKind, MatchSource, Node};
    if at != body.terminator_loc(at.block) { return None; }
    let TerminatorKind::FalseEdge { real_target, .. } = body[at.block].terminator().kind else { return None };
    if to != Some(real_target.start_location()) || !body[at.block].statements.is_empty() { return None; }
    let [pred] = body.basic_blocks.predecessors()[at.block].as_slice() else { return None };
    if !matches!(body[*pred].terminator().kind, TerminatorKind::SwitchInt { .. }) { return None; }
    let (switch, entry) = (body.terminator_loc(*pred), at.block.start_location());
    let arm = facts.entered(switch, Some(entry))?;
    let Node::Expr(expr) = tcx.hir_node(arm.branch) else { return None };
    (matches!(expr.kind, ExprKind::If(..) | ExprKind::Match(_, _, MatchSource::Normal)) && !super::is_macro_expansion(expr.span))
        .then_some((switch, entry))
}

pub(crate) fn switch_path(tcx: TyCtxt<'_>, body: &Body<'_>, facts: &BodyFacts, at: Location, to: Option<Location>) -> Option<PathId> {
    use rustc_hir::{ExprKind, LoopSource, MatchSource, Node};
    if at != body.terminator_loc(at.block) || !matches!(body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. }) { return None; }
    let Some(arm) = facts.entered(at, to) else { return guard_fails(tcx, body, at, to) };
    // (lfI, K11: one of several edges into an `else`, each a failing test
    // of a `&&` chain: that test is the path, not the arm.)
    if let Some((_, words)) = entry_tests(tcx, body, facts, arm).into_iter().find(|(switch, _)| *switch == at) {
        return Some(PathId { branch: crate::facts::draw_model::branch_key(arm.branch), arm: arm.index, kind: PathKind::TestFails, words: Some(words) });
    }
    // (A `let … else`'s test: its second arm is the match, its first the
    // `else` block, `control::switch_exits`.)
    if let Node::LetStmt(stmt) = tcx.hir_node(arm.branch) {
        if stmt.els.is_none() || super::is_macro_expansion(stmt.span) { return None; }
        let kind = if arm.index == 1 { PathKind::LetElseMatches } else { PathKind::LetElseFails };
        return Some(PathId { branch: crate::facts::draw_model::branch_key(arm.branch), arm: arm.index, kind, words: None });
    }
    let Node::Expr(expr) = tcx.hir_node(arm.branch) else { return None };
    let kind = match expr.kind {
        // (A macro's own test, `assert_eq!`'s `if`, is no branch the
        // student wrote: only that the path is inside the invocation.)
        _ if super::is_macro_expansion(expr.span) => PathKind::InMacro,
        // (`while`'s test: its first arm runs the body, its second breaks.)
        ExprKind::Loop(_, _, LoopSource::While, _) => if arm.index == 0 { PathKind::LoopPass } else { PathKind::LoopExit },
        ExprKind::Match(_, _, MatchSource::ForLoopDesugar) =>
            if to.and_then(|to| crate::facts::iterator_exhaustion(tcx, body, to)).is_some() { PathKind::LoopExit } else { PathKind::LoopPass },
        _ => return arm_path(tcx, arm),
    };
    Some(PathId { branch: crate::facts::draw_model::branch_key(arm.branch), arm: arm.index, kind, words: None })
}

/// lfI (K11): an `if`'s `else` entered by more than one switch edge, one
/// per test of its `&&` chain that can fail (`if let Some(x) = o && x > 5
/// { … } else { … }`): each edge's switch and its words ("`o` doesn't
/// match `Some(x)`", "`x > 5` is false"). Empty where the `else` has one
/// entry. A test whose source is long or has no words is left out.
pub(crate) fn entry_tests(tcx: TyCtxt<'_>, body: &Body<'_>, facts: &BodyFacts, arm: SourceArm) -> Vec<(Location, String)> {
    use rustc_hir::{BinOpKind, ExprKind, Node};
    if arm.index != 1 { return Vec::new(); }
    let Node::Expr(expr) = tcx.hir_node(arm.branch) else { return Vec::new() };
    let ExprKind::If(cond, _, _) = expr.kind else { return Vec::new() };
    if super::is_macro_expansion(expr.span) { return Vec::new(); }
    let mut cond = cond;
    while let ExprKind::DropTemps(inner) = cond.kind { cond = inner; }
    if !matches!(cond.kind, ExprKind::Binary(op, ..) if op.node == BinOpKind::And) { return Vec::new(); }
    // (The chain's tests, left to right.)
    fn leaves<'a>(e: &'a rustc_hir::Expr<'a>, out: &mut Vec<&'a rustc_hir::Expr<'a>>) {
        match e.kind {
            rustc_hir::ExprKind::Binary(op, l, r) if op.node == rustc_hir::BinOpKind::And => { leaves(l, out); leaves(r, out); }
            rustc_hir::ExprKind::DropTemps(inner) => leaves(inner, out),
            _ => out.push(e),
        }
    }
    let mut tests = Vec::new();
    leaves(cond, &mut tests);
    let snippet = |span| code_snippet(tcx, span);
    let mut switches: Vec<Location> = facts.switches.iter()
        .filter(|s| s.branch == Some(arm.branch) && s.arm == Some(arm.index)).map(|s| s.edge.switch).collect();
    switches.sort();
    switches.dedup();
    if switches.len() < 2 { return Vec::new(); }
    switches.into_iter().filter_map(|switch| {
        let span = body.source_info(switch).span.source_callsite();
        let test = tests.iter().find(|t| t.span.contains(span))?;
        // (A test that is a constant, `{ …; true }`, never fails: its edge
        // into the `else` never runs.)
        let mut value = *test;
        while let ExprKind::Block(block, _) = value.kind { value = block.expr?; }
        if matches!(value.kind, ExprKind::Lit(_)) { return None; }
        let words = match test.kind {
            ExprKind::Let(l) => format!("`{}` doesn't match `{}`", snippet(l.init.span)?, snippet(l.pat.span)?),
            _ => format!("`{}` is false", snippet(test.span)?),
        };
        Some((switch, words))
    }).collect()
}

/// F2 (cn2): a switch edge that enters no arm, where the switch tests a
/// match guard the student wrote and the edge is its false one (the
/// `0` target of the guard's `bool` switch): `TestFails`, worded by the
/// guard's source (at most 30 characters; else "the guard").
fn guard_fails(tcx: TyCtxt<'_>, body: &Body<'_>, at: Location, to: Option<Location>) -> Option<PathId> {
    use rustc_hir::Node;
    // (A `bool` switch: one value, `0`, its false target.)
    let TerminatorKind::SwitchInt { targets, .. } = &body[at.block].terminator().kind else { return None };
    if targets.iter().map(|(v, _)| v).collect::<Vec<_>>() != [0] || targets.target_for_value(0) != to?.block { return None; }
    let start = body.location_to_hir_id(at);
    let mut child = start;
    for (parent, node) in tcx.hir_parent_iter(start) {
        match node {
            Node::Arm(arm) if arm.guard.is_some_and(|g| g.hir_id == child) => {
                let guard = arm.guard?;
                if super::is_macro_expansion(guard.span) || guard.span.from_expansion() { return None; }
                let words = match code_snippet(tcx, guard.span) {
                    Some(t) => format!("the guard `{t}` is false"),
                    None => "the guard is false".to_owned(),
                };
                return Some(PathId { branch: crate::facts::draw_model::branch_key(parent), arm: 0, kind: PathKind::TestFails, words: Some(words) });
            }
            Node::Expr(e) if matches!(e.kind, rustc_hir::ExprKind::Closure(..)) => return None,
            Node::Item(_) | Node::ImplItem(_) | Node::TraitItem(_) => return None,
            _ => {}
        }
        child = parent;
    }
    None
}

/// F2 (cn2): a borrow made for a match guard's binding (`RefForGuard`:
/// the guard reads the binding through a reference to the scrutinee's
/// place): the binding's name and the guard's source (at most 30
/// characters).
pub(crate) fn guard_binding_loan(tcx: TyCtxt<'_>, body: &Body<'_>, at: Location, assigned: rustc_middle::mir::Place<'_>) -> Option<(String, Option<String>)> {
    if !assigned.projection.is_empty() || !body.local_decls[assigned.local].is_ref_for_guard() { return None; }
    let name = body.var_debug_info.iter().find(|v| matches!(v.value, rustc_middle::mir::VarDebugInfoContents::Place(p) if p.local == assigned.local))?.name.to_string();
    // (The borrow's span is the binding's, in the arm's pattern.)
    let span = body.source_info(at).span;
    struct Arms<'tcx> { span: rustc_span::Span, found: Option<&'tcx rustc_hir::Arm<'tcx>> }
    impl<'tcx> rustc_hir::intravisit::Visitor<'tcx> for Arms<'tcx> {
        fn visit_arm(&mut self, arm: &'tcx rustc_hir::Arm<'tcx>) {
            if arm.guard.is_some() && arm.pat.span.contains(self.span) { self.found = Some(arm); }
            rustc_hir::intravisit::walk_arm(self, arm);
        }
    }
    let mut arms = Arms { span, found: None };
    rustc_hir::intravisit::Visitor::visit_body(&mut arms, tcx.hir_body_owned_by(body.source.def_id().as_local()?));
    let guard = arms.found?.guard?;
    if guard.span.from_expansion() { return None; }
    Some((name, code_snippet(tcx, guard.span)))
}

/// r57k3 F8: a match guard's `RefForGuard` local (`guard_binding_loan`)
/// that the guard never reads, `Some(ref s) if n > 2`: the borrow MIR makes
/// for it ends where it is made (NLL's region `{bb5[3]}`), so nothing is
/// borrowed while the guard runs.
pub(crate) fn guard_binding_unread(body: &Body<'_>, assigned: rustc_middle::mir::Place<'_>) -> bool {
    struct Reads { local: rustc_middle::mir::Local, found: bool }
    impl<'tcx> Visitor<'tcx> for Reads {
        fn visit_local(&mut self, local: rustc_middle::mir::Local, context: PlaceContext, _: Location) {
            if local == self.local && context.is_use() && !context.is_place_assignment() && !context.is_storage_marker()
                && !matches!(context, PlaceContext::MutatingUse(MutatingUseContext::Drop)) { self.found = true; }
        }
    }
    if !assigned.projection.is_empty() || !body.local_decls[assigned.local].is_ref_for_guard() { return false; }
    let mut reads = Reads { local: assigned.local, found: false };
    reads.visit_body(body);
    !reads.found
}

/// The path of a written branch's arm (an `if`/`else`, an `if let`, a
/// `match` arm, a `?`'s outcome).
pub(crate) fn arm_path(tcx: TyCtxt<'_>, arm: SourceArm) -> Option<PathId> {
    use rustc_hir::{ExprKind, MatchSource, Node};
    // (sp2: a `let … else`'s arm, as `switch_path` names its edges: its
    // second arm is the match, its first the `else` block.)
    if let Node::LetStmt(stmt) = tcx.hir_node(arm.branch) {
        if stmt.els.is_none() || super::is_macro_expansion(stmt.span) { return None; }
        let kind = if arm.index == 1 { PathKind::LetElseMatches } else { PathKind::LetElseFails };
        return Some(PathId { branch: crate::facts::draw_model::branch_key(arm.branch), arm: arm.index, kind, words: None });
    }
    let Node::Expr(expr) = tcx.hir_node(arm.branch) else { return None };
    let kind = if super::is_macro_expansion(expr.span) { PathKind::InMacro } else { PathKind::Arm };
    matches!(expr.kind, ExprKind::If(..) | ExprKind::Match(_, _, MatchSource::Normal | MatchSource::TryDesugar(_)))
        .then(|| PathId { branch: crate::facts::draw_model::branch_key(arm.branch), arm: arm.index, kind, words: None })
}

/// lfO: whether the chain part `path` (`chain_path` at `at`) is a
/// let-chain's.
pub(crate) fn in_let_chain(tcx: TyCtxt<'_>, body: &Body<'_>, at: Location, path: &PathId) -> bool {
    path.kind == PathKind::Chain
        && tcx.hir_parent_iter(body.location_to_hir_id(at)).any(|(id, node)| crate::facts::draw_model::branch_key(id) == path.branch
            && matches!(node, rustc_hir::Node::Expr(rustc_hir::Expr { kind: rustc_hir::ExprKind::Binary(_, l, _), .. }) if contains_let(l)))
}

/// A short piece of code as the student wrote it, on one line, for a
/// condition's words (`x > 5`): none if it's long, written by a macro, or
/// holds a backtick.
fn code_snippet(tcx: TyCtxt<'_>, span: rustc_span::Span) -> Option<String> {
    if span.from_expansion() { return None; }
    tcx.sess.source_map().span_to_snippet(span).ok()
        .map(|t| crate::utils::one_line(&t))
        .filter(|t| t.len() <= 30 && !t.contains('`'))
}

/// A condition's right side can itself branch. Only committed MIR
/// arms dominating the effect can add a test. HIR supplies its wording
/// and distinguishes inner tests from the chain's eventual outcome.
pub(crate) fn chain_effect_words(tcx: TyCtxt<'_>, path: PathId, required: &[SourceArm]) -> Option<String> {
    use rustc_hir::{ExprKind, Node};
    let mut words = path.words?;
    for arm in required {
        let Node::Expr(expr) = tcx.hir_node(arm.branch) else { continue };
        let ExprKind::If(test, ..) = expr.kind else { continue };
        if contains_let(test) || !tcx.hir_parent_id_iter(arm.branch)
            .any(|id| crate::facts::draw_model::branch_key(id) == path.branch) { continue; }
        let Some(code) = code_snippet(tcx, test.span) else { continue };
        words.push_str(&format!(" and `{code}` is {}", arm.index == 0));
    }
    Some(words)
}

/// CR23: whether the chain part `path` (`chain_path` at `at`) is a part
/// of an `if`'s boolean condition (`if a && s == "x"`, no `let`): it runs
/// before either arm is entered, on the way into the `else` too, so no
/// arm's label is its path.
pub(crate) fn in_condition(tcx: TyCtxt<'_>, body: &Body<'_>, at: Location, path: &PathId) -> bool {
    use rustc_hir::{BinOpKind, ExprKind, Node};
    if path.kind != PathKind::Chain { return false; }
    let mut chain = None;
    for (id, node) in tcx.hir_parent_iter(body.location_to_hir_id(at)) {
        if chain.is_none() {
            if crate::facts::draw_model::branch_key(id) == path.branch { chain = Some(id); }
            continue;
        }
        let Node::Expr(e) = node else { return false };
        match e.kind {
            // (The condition's own `&&`/`||`, `!` and drop scope.)
            ExprKind::Binary(op, ..) if matches!(op.node, BinOpKind::And | BinOpKind::Or) => {}
            ExprKind::Unary(rustc_hir::UnOp::Not, _) | ExprKind::DropTemps(_) => {}
            // (A let chain's parts are `in_let_chain`'s, lfO: `x.is_some()
            // && let Some(a) = &x` keeps #509's wording.)
            ExprKind::If(cond, ..) => {
                let cond = match cond.kind { ExprKind::DropTemps(inner) => inner, _ => cond };
                return !contains_let(cond) && cond.span.contains(tcx.hir_span(chain.unwrap()));
            }
            _ => return false,
        }
    }
    false
}

/// vfix5: whether the chain part `path` (`chain_path` at `at`) is in a
/// chain with a `let` anywhere in it, `c && let Some(x) = o` or `let
/// Some(x) = o && (a && f(s))`: a let chain's binding runs only where its
/// pattern matches too, so a `&&`'s words alone don't say when it runs.
/// Its parts keep #969's wording (`in_let_chain`, the arm's label).
pub(crate) fn in_any_let_chain(tcx: TyCtxt<'_>, body: &Body<'_>, at: Location, path: &PathId) -> bool {
    use rustc_hir::{BinOpKind, ExprKind, Node};
    if path.kind != PathKind::Chain { return false; }
    let mut top: Option<&rustc_hir::Expr<'_>> = None;
    for (id, node) in tcx.hir_parent_iter(body.location_to_hir_id(at)) {
        let Node::Expr(e) = node else { if top.is_some() { break; } continue };
        if top.is_none() {
            if crate::facts::draw_model::branch_key(id) == path.branch { top = Some(e); }
            continue;
        }
        match e.kind {
            ExprKind::Binary(op, ..) if matches!(op.node, BinOpKind::And | BinOpKind::Or) => top = Some(e),
            ExprKind::Unary(rustc_hir::UnOp::Not, _) | ExprKind::DropTemps(_) => {}
            _ => break,
        }
    }
    top.is_some_and(contains_let)
}

fn contains_let(e: &rustc_hir::Expr<'_>) -> bool {
    use rustc_hir::{BinOpKind, ExprKind};
    match e.kind {
        ExprKind::Let(..) => true,
        ExprKind::Binary(op, l, r) if matches!(op.node, BinOpKind::And | BinOpKind::Or) => contains_let(l) || contains_let(r),
        _ => false,
    }
}

/// The `&&`/`||` part an instruction is in, as a path: the innermost
/// chain the student wrote whose right side contains it. A let-chain's part
/// is on the path where every part before it succeeded (lfO, #1884).
pub(crate) fn chain_path(tcx: TyCtxt<'_>, body: &Body<'_>, at: Location) -> Option<PathId> {
    use rustc_hir::{BinOpKind, ExprKind, Node};
    let start = body.location_to_hir_id(at);
    let mut child = start;
    // (The innermost `&&`/`||` whose right side holds `at`, then the
    // conditions of the chains around it whose right side holds that one:
    // intR12, `n > 0 && (stop && { s = … })` assigns s only if both hold.)
    let mut innermost: Option<rustc_hir::HirId> = None;
    let mut conditions: Vec<String> = Vec::new();
    for (parent, node) in tcx.hir_parent_iter(start) {
        if let Node::Expr(e) = node {
            match e.kind {
                ExprKind::Closure(..) => break,
                ExprKind::Binary(op, lhs, rhs) if matches!(op.node, BinOpKind::And | BinOpKind::Or) && rhs.hir_id == child => {
                    if super::is_macro_expansion(e.span) || contains_let(e) {
                        if innermost.is_some() { break; }
                        if super::is_macro_expansion(e.span) { return None; }
                        // lfO (#1884): a let-chain's part runs once every part
                        // before it succeeded, on the way into the `if` arm and
                        // into its `else` (a later part can still fail): its path
                        // is those parts, never the `If` arm's.
                        let words = let_chain_words(tcx, lhs).unwrap_or_else(|| "the earlier parts of the condition succeed".to_owned());
                        return Some(PathId { branch: crate::facts::draw_model::branch_key(parent), arm: 0, kind: PathKind::Chain, words: Some(words) });
                    }
                    let and = op.node == BinOpKind::And;
                    let (side, operator) = (if and { "true" } else { "false" }, if and { "&&" } else { "||" });
                    conditions.push(match code_snippet(tcx, lhs.span) {
                        Some(t) => format!("`{t}` is {side}"),
                        None => format!("the left side of the `{operator}` is {side}"),
                    });
                    innermost.get_or_insert(parent);
                }
                _ => {}
            }
        }
        child = parent;
    }
    let parent = innermost?;
    conditions.reverse();
    return Some(PathId { branch: crate::facts::draw_model::branch_key(parent), arm: 0, kind: PathKind::Chain, words: Some(conditions.join(" and ")) });
}

/// The words for a let-chain's parts `e` (all of them hold): "`o`
/// matches `Some(x)`", "`x > 5` is true", joined by "and".
fn let_chain_words(tcx: TyCtxt<'_>, e: &rustc_hir::Expr<'_>) -> Option<String> {
    use rustc_hir::{BinOpKind, ExprKind};
    let snippet = |span| code_snippet(tcx, span);
    match e.kind {
        ExprKind::Let(l) => Some(format!("`{}` matches `{}`", snippet(l.init.span)?, snippet(l.pat.span)?)),
        ExprKind::Binary(op, l, r) if op.node == BinOpKind::And => Some(format!("{} and {}", let_chain_words(tcx, l)?, let_chain_words(tcx, r)?)),
        _ => Some(format!("`{}` is true", snippet(e.span)?)),
    }
}

/// s4fix1 (Class 1): for a pattern binding declared in a `let`-chain condition
/// or guarded `match` arm, the condition under which the binding WAS bound and
/// then goes out of scope because a later part of the condition / guard failed.
/// Returns `(words, is_guard_false)`.
pub(crate) fn binding_chain_condition<'tcx>(tcx: TyCtxt<'tcx>, pat_hir: rustc_hir::HirId) -> Option<(String, bool)> {
    use rustc_hir::{BinOpKind, ExprKind, Node, PatKind};
    fn flatten_and<'tcx>(e: &'tcx rustc_hir::Expr<'tcx>, out: &mut Vec<&'tcx rustc_hir::Expr<'tcx>>) {
        if let ExprKind::Binary(op, lhs, rhs) = e.kind {
            if op.node == BinOpKind::And {
                flatten_and(lhs, out);
                flatten_and(rhs, out);
                return;
            }
        }
        out.push(e);
    }

    let mut let_expr_id: Option<rustc_hir::HirId> = None;
    let mut chain_root: Option<&rustc_hir::Expr<'tcx>> = None;
    let mut child = pat_hir;
    for (parent, node) in tcx.hir_parent_iter(pat_hir) {
        match node {
            Node::Expr(e) => match e.kind {
                ExprKind::Closure(..) => break,
                ExprKind::Let(_) if let_expr_id.is_none() => {
                    let_expr_id = Some(e.hir_id);
                    chain_root = Some(e);
                }
                ExprKind::Binary(op, ..) if op.node == BinOpKind::And && let_expr_id.is_some() => {
                    chain_root = Some(e);
                }
                ExprKind::If(cond, ..) if chain_root.is_some_and(|r| r.hir_id == cond.hir_id) => {
                    let let_id = let_expr_id?;
                    let mut parts = Vec::new();
                    flatten_and(cond, &mut parts);
                    let idx = parts.iter().position(|p| p.hir_id == let_id)?;
                    if idx + 1 >= parts.len() { return None; }
                    let prefix: Vec<String> = parts[..=idx].iter().map(|p| let_chain_words(tcx, p)).collect::<Option<_>>()?;
                    return Some((format!("{} and a later part of the condition is false", prefix.join(" and ")), false));
                }
                _ if chain_root.is_some() => break,
                _ => {}
            },
            Node::Arm(arm) => {
                if let Some(guard) = arm.guard {
                    if let (Some(let_id), Some(root)) = (let_expr_id, chain_root) {
                        if root.hir_id == guard.hir_id {
                            let mut parts = Vec::new();
                            flatten_and(guard, &mut parts);
                            let idx = parts.iter().position(|p| p.hir_id == let_id)?;
                            if idx + 1 >= parts.len() { return None; }
                            let prefix: Vec<String> = parts[..=idx].iter().map(|p| let_chain_words(tcx, p)).collect::<Option<_>>()?;
                            let arm_prefix = if !matches!(arm.pat.kind, PatKind::Wild) {
                                let pat_s = code_snippet(tcx, arm.pat.span);
                                let scrut_s = tcx.hir_parent_iter(parent).find_map(|(_, n)| match n {
                                    Node::Expr(e) => match e.kind {
                                        ExprKind::Match(scrut, ..) => code_snippet(tcx, scrut.span),
                                        _ => None,
                                    },
                                    _ => None,
                                });
                                match (scrut_s, pat_s) {
                                    (Some(s), Some(p)) => format!("`{s}` matches `{p}` and "),
                                    _ => String::new(),
                                }
                            } else { String::new() };
                            return Some((format!("{arm_prefix}{} and a later part of the guard is false", prefix.join(" and ")), false));
                        }
                    } else if child == arm.pat.hir_id {
                        let g = code_snippet(tcx, guard.span)?;
                        return Some((g, true));
                    }
                }
                break;
            }
            _ => {}
        }
        child = parent;
    }
    None
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EndEndpoint {
    Holder(EndPlace),
    LenderOnly,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(crate) struct Rejoin {
    pub row: usize,
    /// `draw_model::branch_key` of the branch it joins, when it is one.
    pub branch: Option<BranchId>,
    /// txfix23 (C026): the MIR point where the loan is lent again, so a
    /// join mark that isn't a written branch's (the entry of an `else`
    /// two failed tests reach) is found by its location, not by `row`,
    /// which is that point's span's row.
    #[serde(skip)]
    pub at: rustc_middle::mir::Location,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct EndOccurrence {
    pub loan: usize,
    pub occurrence: Occurrence,
    pub reason: EndReason,
    /// The fact is a `HoldEnd` (else a `BorrowEnd`).
    pub hold_end: bool,
    pub kind: crate::facts::semantics::LoanKind,
    pub holders: Vec<EndHolder>,
    pub endpoint: EndEndpoint,
    pub lender: Option<Lender>,
    pub borrowed: Option<PlaceId>,
    /// None means no exact successor cell; it does not mean unrestricted.
    pub remaining: Option<Vec<crate::facts::schema::Lent>>,
    /// txfix28 C039: some path into that successor cell skips issuing the
    /// loans `remaining` lists (the cell's `may_lend`): they may be live.
    #[serde(skip)]
    pub remaining_maybe: bool,
    pub continuing: Vec<EndPlace>,
    /// The loan ends on this path but is lent again where it joins a path
    /// that still carries it: the carriers there (`edge_truth::continuations`).
    pub later_continuing: Vec<EndPlace>,
    /// Those joins: the row, and the written branch whose join it is.
    pub rejoins: Vec<Rejoin>,
    pub region_holder: Option<PlaceId>,
    /// A whole-holder replacement drop separates this issue from the
    /// later use. The previous value need not share its lifetime.
    #[serde(skip)]
    pub region_replaced: bool,
    pub fieldless: Option<EndPlace>,
    pub call_return: Option<String>,
    /// The fact's loop iterator keeps the loan live past this holder.
    pub continuing_iterator: bool,
    /// Columns the loan restricts that this end frees: the borrowed place's
    /// column and the loan's other restricted columns (a borrow of `p.x`
    /// restricts `p`).
    pub lent_columns: Vec<String>,
    /// Every column the end's sample attaches it to (holders, lenders and
    /// the places neither role names, a projected base).
    pub columns: Vec<String>,
    /// The end is on one SwitchInt successor: it happens on one outgoing
    /// branch, not unconditionally at the fork.
    pub conditional: bool,
    pub sample: usize,
    pub row: usize,
    pub leg: Leg,
    pub folded: bool,
    pub qualify_path: bool,
    pub order: (usize, usize, u8),
    /// REL.C3: why the end is here, per holder (`EndWhy`).
    pub why: Vec<EndWhy>,
    /// G3: the path it is on, where its row doesn't show it (a switch
    /// edge, or an arm sharing its row with a sibling).
    pub path: Option<PathId>,
    /// lfI (K11): on an end on one of several edges into an `else`
    /// (`entry_tests`), each other edge on which the loan already ended
    /// before its test: the test's words, that end's holder and the call
    /// whose return ended it.
    pub bypassed: Vec<(String, Option<String>, Option<String>)>,
    /// Its fact effect's identity (`BodyModel::effect_ids`), once the
    /// body's effects are numbered.
    pub effect: Option<super::EffectIx>,
    /// R2 (lfD): the early `return` (by its index in
    /// `BodyModel::exit_points`) whose way out the
    /// end is on, when nothing the loan forbids happens between the end and
    /// the function's exit (`end_before_exit`): no later code can tell the
    /// borrow ended.
    #[serde(skip)]
    pub unblocked_exit: Option<usize>,
    /// fubatch3 item 3: a two-phase borrow that ends here only reserved,
    /// on a path its activation (the call that takes it) never reaches:
    /// `out.push(a.parse()?)`'s early return. No borrow started there.
    pub reserved_only: bool,
    /// txfix20: a path from the function's entry reaches the end without
    /// passing the loan's issue (`issued_on_some_paths`): `let t = if c {
    /// s.as_str() } else { "" };` ends s's loan where t is last used, on
    /// the paths that made it only.
    pub issued_on_some_paths: bool,
    /// Some predecessor leaves the borrowck scope before this join.
    #[serde(skip)]
    pub ended_earlier: bool,
    /// The issuing arm and the asserted end are incompatible.
    #[serde(skip)]
    pub excluded_issue: bool,
    /// The successor call still needs the reference derived from this loan.
    #[serde(skip)]
    pub pending_argument: bool,
    /// Fields of these Option locals may be absent on first entry.
    #[serde(skip)]
    pub empty_at_entry: BTreeSet<Local>,
    /// Raw access invalidates a positive claim about the slot's contents.
    #[serde(skip)]
    pub raw_slots: BTreeSet<Local>,
}

/// Walk backwards up to the most recent issue. Borrowck's may-set
/// can contain the loan again after a join even if a predecessor left
/// scope. Check the intervening points, not just the release edge.
fn earlier_end(body: &Body<'_>, info: &LoanInfo, at: Location, runs: &BTreeSet<rustc_middle::mir::BasicBlock>) -> bool {
    let Some(issue) = info.issue else { return false };
    if !info.trace.live.contains(&at) { return false; }
    let mut todo = vec![at];
    let mut seen = BTreeSet::new();
    while let Some(end) = todo.pop() {
        if !seen.insert(end.block) { continue; }
        let first = if end.block == issue.block && issue.statement_index <= end.statement_index {
            issue.statement_index + 1
        } else { 0 };
        if (first..=end.statement_index).any(|statement_index| !info.trace.live.contains(&Location { statement_index, ..end })) {
            return true;
        }
        if first != 0 { continue; }
        for &pred in &body.basic_blocks.predecessors()[end.block] {
            if !runs.contains(&pred) || body[pred].is_cleanup { continue; }
            if matches!(body[pred].terminator().kind, TerminatorKind::FalseEdge { real_target, .. }
                | TerminatorKind::FalseUnwind { real_target, .. } if real_target != end.block) { continue; }
            todo.push(body.terminator_loc(pred));
        }
    }
    false
}

/// The issuing block is entered on one boolean outcome and goes
/// directly to a retest of the same local. Neither copy can observe
/// an intervening write or a different loop iteration.
fn opposite_retest(body: &Body<'_>, issue: Location, edge: Occurrence) -> Option<bool> {
    let to = edge.successor?.block;
    let [pred] = body.basic_blocks.predecessors()[issue.block].as_slice() else { return None };
    if !matches!(body[issue.block].terminator().kind, TerminatorKind::Goto { target } if target == edge.at.block) { return None; }
    let test = |bb: rustc_middle::mir::BasicBlock, target| {
        let block = &body.basic_blocks[bb];
        let TerminatorKind::SwitchInt { discr, targets } = &block.terminator().kind else { return None };
        let StatementKind::Assign(a) = &block.statements.last()?.kind else { return None };
        if discr.place()? != a.0 || targets.target_for_value(0) == targets.target_for_value(1) { return None; }
        let Rvalue::Use(Operand::Copy(p)) = a.1 else { return None };
        let l = p.as_local()?;
        if !body.local_decls[l].ty.is_bool() || a.0.local == l { return None; }
        Some((l, targets.target_for_value(1) == target))
    };
    let (l, selected) = test(*pred, issue.block)?;
    if test(edge.at.block, to)? != (l, !selected) { return None; }
    if [issue.block, edge.at.block].iter().flat_map(|&bb| &body[bb].statements)
        .any(|s| matches!(&s.kind, StatementKind::Assign(a) if a.0.local == l || a.0.is_indirect())) { return None; }
    let mut todo: Vec<_> = body[edge.at.block].terminator().successors().collect();
    let mut seen = BTreeSet::new();
    while let Some(bb) = todo.pop() {
        if bb == edge.at.block { return None; }
        if seen.insert(bb) { todo.extend(body[bb].terminator().successors()); }
    }
    Some(true)
}

/// Recognize an enum constructor followed by a direct jump to a tag
/// test. Nothing can change the tag in between. A loop back into the
/// test would need a new proof about the value on re-entry.
fn excludes_issue<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, issue: Location, edge: Occurrence) -> Option<bool> {
    use rustc_middle::mir::{AggregateKind, Rvalue, StatementKind};
    let next = edge.successor?;
    if edge.at != body.terminator_loc(edge.at.block) { return None; }
    if next.block == issue.block && next.statement_index < issue.statement_index
        && body.basic_blocks.predecessors()[issue.block].as_slice() == [edge.at.block] {
        return crate::facts::runtime::single_range_arm(tcx, body, edge.at.block, next.block);
    }
    if opposite_retest(body, issue, edge) == Some(true) { return Some(true); }
    let test = &body[edge.at.block];
    let TerminatorKind::SwitchInt { discr, targets } = &test.terminator().kind else { return None };

    let arm = &body[issue.block];
    if !matches!(arm.terminator().kind, TerminatorKind::Goto { target } if target == edge.at.block) { return None; }
    let quiet = |s: &rustc_middle::mir::Statement<'_>| matches!(s.kind,
        StatementKind::StorageDead(_) | StatementKind::StorageLive(_) | StatementKind::FakeRead(..)
            | StatementKind::PlaceMention(..) | StatementKind::AscribeUserType(..) | StatementKind::Nop);
    let mut statements = test.statements.iter().filter(|s| !quiet(s));
    let StatementKind::Assign(a) = &statements.next()?.kind else { return None };
    if statements.next().is_some() || Some(a.0) != discr.place() { return None; }
    let Rvalue::Discriminant(place) = a.1 else { return None };
    let local = place.as_local()?;
    let StatementKind::Assign(store) = &arm.statements[issue.statement_index..].iter().rev()
        .find(|s| !quiet(s))?.kind else { return None };
    if store.0.as_local() != Some(local) { return None; }
    let Rvalue::Aggregate(kind, _) = &store.1 else { return None };
    let AggregateKind::Adt(id, variant, ..) = **kind else { return None };
    let adt = tcx.adt_def(id);
    if !adt.is_enum() { return None; }
    let selected = targets.target_for_value(adt.discriminant_for_variant(tcx, variant).val);
    if next.block == selected { return Some(false); }
    let mut work = vec![selected];
    let mut seen = BTreeSet::new();
    while let Some(bb) = work.pop() {
        if bb == edge.at.block { return None; }
        if seen.insert(bb) { work.extend(body[bb].terminator().successors()); }
    }
    Some(true)
}

/// A coercion borrows a slot, then immediately reborrows through
/// that temporary for a call. Only the first loan ends at this edge.
fn pending_argument(body: &Body<'_>, issue: Location, at: Location) -> bool {
    use rustc_middle::mir::{Rvalue, StatementKind};
    if issue.block != at.block || issue.statement_index + 1 != at.statement_index
        || at.statement_index + 1 != body[at.block].statements.len() { return false; }
    let StatementKind::Assign(first) = &body[issue.block].statements[issue.statement_index].kind else { return false };
    let StatementKind::Assign(arg) = &body[at.block].statements[at.statement_index].kind else { return false };
    matches!(arg.1, Rvalue::Ref(_, _, p) if p.is_indirect() && first.0.as_local() == Some(p.local))
        && matches!(&body[at.block].terminator().kind, TerminatorKind::Call { args, .. }
            if args.iter().any(|a| a.node.place() == Some(arg.0)))
}

/// fubatch3 item 3: whether a two-phase loan's end at `at` is on a path that
/// never activated it: no path from its activation (the call that takes the
/// reference, MIR's `TwoPhaseActivation::ActivatedAt`) reaches `at` without
/// first passing its issue, where it is reserved anew (a loop's next pass).
pub(crate) fn reserved_only(body: &Body<'_>, info: &crate::facts::schema::LoanInfo, at: Location) -> bool {
    let (true, Some(act), Some(issue)) = (info.two_phase, info.activation, info.issue) else { return false };
    if act == at { return false; }
    // (Later in the activation's own block, unless reserved anew between.)
    if act.block == at.block && act.statement_index < at.statement_index
        && !(issue.block == at.block && act.statement_index < issue.statement_index && issue.statement_index <= at.statement_index) {
        return false;
    }
    let mut seen = BTreeSet::new();
    let mut work: Vec<_> = body.basic_blocks[act.block].terminator().successors().collect();
    while let Some(bb) = work.pop() {
        if !seen.insert(bb) { continue; }
        let reissued_before = |index: usize| issue.block == bb && issue.statement_index < index;
        if bb == at.block && !reissued_before(at.statement_index) { return false; }
        if issue.block == bb { continue; }
        work.extend(body.basic_blocks[bb].terminator().successors());
    }
    true
}

/// txfix20: whether some path that runs, from the function's entry, reaches
/// `at` without passing the loan's issue: the loan then reaches its end on
/// some paths only. Like `last_read`, it follows only blocks that run and a
/// `FalseEdge`'s real target, so a path only the borrow checker imagines
/// (`(ref x, _) | (_, ref x)`'s second alternative of an irrefutable first)
/// doesn't hedge a statement that is true of every path that runs. A loan
/// with no issue in this body (a caller's, a constant's) is never so.
pub(crate) fn issued_on_some_paths(body: &Body<'_>, info: &crate::facts::schema::LoanInfo, at: Location,
    runs: &BTreeSet<rustc_middle::mir::BasicBlock>) -> bool {
    let Some(issue) = info.issue else { return false };
    if issue.block == at.block && issue.statement_index < at.statement_index { return false; }
    let predecessors = body.basic_blocks.predecessors();
    let mut seen = BTreeSet::new();
    let mut work = vec![at.block];
    while let Some(bb) = work.pop() {
        if bb == rustc_middle::mir::START_BLOCK { return true; }
        for &pred in &predecessors[bb] {
            let real = match body[pred].terminator().kind {
                TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => real_target == bb,
                _ => true,
            };
            if real && runs.contains(&pred) && pred != issue.block && seen.insert(pred) { work.push(pred); }
        }
    }
    false
}

/// R2 (lfD): the early `return` (its index in `exits`) `end` is on the
/// way out of, when
/// every path from the end reaches that exit's own code and then the
/// function's return without an access the loan forbids: a write, move,
/// drop, storage end or mutable borrow of the borrowed place, or for an
/// exclusive (or not yet known) loan any use of it. A shared loan never
/// forbids a read. `None` when a path from the end goes anywhere else.
pub(crate) fn end_before_exit<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, exits: &[super::exits::ExitPoint], end: &EndOccurrence) -> Option<usize> {
    use rustc_middle::mir::visit::NonUseContext;
    use super::ExitKind;
    // (A caller's loan: nothing in this body but its holder reaches the
    // caller's data, so nothing here can conflict with it.)
    let caller = end.lender.as_ref().is_some_and(Lender::is_caller);
    let none = PlaceId { local: Local::from_usize(body.local_decls.len()), projection: Vec::new() };
    let borrowed = match &end.borrowed { Some(b) => b, None if caller => &none, None => return None };
    let exclusive = !matches!(end.kind, crate::facts::semantics::LoanKind::Shared);
    struct Blocked<'a, 'tcx> { tcx: TyCtxt<'tcx>, borrowed: &'a PlaceId, exclusive: bool, found: bool }
    impl<'tcx> Visitor<'tcx> for Blocked<'_, 'tcx> {
        fn visit_place(&mut self, p: &Place<'tcx>, context: PlaceContext, location: Location) {
            if p.local == self.borrowed.local {
                let path = PlaceId::new(self.tcx, *p);
                let overlaps = path.projection.starts_with(&self.borrowed.projection) || self.borrowed.projection.starts_with(&path.projection);
                // (The reference a reborrow goes through, not the data
                // behind it: only an exclusive loan forbids moving or
                // changing it.)
                let pointer = self.borrowed.projection.len() > path.projection.len()
                    && self.borrowed.projection[path.projection.len()..].contains(&EndProjection::Deref);
                let writes = matches!(context, PlaceContext::MutatingUse(_) | PlaceContext::NonMutatingUse(rustc_middle::mir::visit::NonMutatingUseContext::Move));
                let forbidden = match context {
                    PlaceContext::NonUse(_) => false,
                    _ if pointer => self.exclusive && writes,
                    _ if writes => true,
                    PlaceContext::NonMutatingUse(_) => self.exclusive,
                    PlaceContext::MutatingUse(_) => true,
                };
                self.found |= overlaps && forbidden;
            }
            self.super_place(p, context, location);
        }
        fn visit_local(&mut self, local: Local, context: PlaceContext, _: Location) {
            // (A storage end frees the borrowed data only when it is the
            // local's own, not data behind a reference in it.)
            self.found |= local == self.borrowed.local && matches!(context, PlaceContext::NonUse(NonUseContext::StorageDead))
                && !self.borrowed.projection.contains(&EndProjection::Deref);
        }
    }
    let start = match end.occurrence.successor {
        Some(to) => to,
        None => end.occurrence.at.successor_within_block(),
    };
    for (index, x) in exits.iter().enumerate().filter(|(_, x)| matches!(x.kind, ExitKind::Return) && !x.own.is_empty()) {
        let mut work = vec![(start, false)];
        let mut seen = BTreeSet::new();
        let mut ok = true;
        while let Some((at, past_own)) = work.pop() {
            if !seen.insert((at, past_own)) { continue; }
            if seen.len() > 512 { ok = false; break; }
            let past_own = past_own || x.own.contains(&at);
            let data = &body.basic_blocks[at.block];
            let mut visit = Blocked { tcx, borrowed, exclusive, found: false };
            match data.statements.get(at.statement_index) {
                Some(statement) => {
                    visit.visit_statement(statement, at);
                    if visit.found { ok = false; break; }
                    work.push((at.successor_within_block(), past_own));
                }
                None => {
                    let terminator = data.terminator();
                    visit.visit_terminator(terminator, at);
                    if visit.found { ok = false; break; }
                    // (A path that returns without this exit's code is another way out.)
                    if matches!(terminator.kind, TerminatorKind::Return) {
                        if !past_own { ok = false; break; }
                        continue;
                    }
                    // (A call that never returns ends the path here.)
                    let next: Vec<_> = terminator.successors().filter(|b| !body.basic_blocks[*b].is_cleanup).collect();
                    if next.is_empty() && !past_own { ok = false; break; }
                    for b in next { work.push((Location { block: b, statement_index: 0 }, past_own)); }
                }
            }
        }
        if ok && seen.iter().any(|(_, past)| *past) { return Some(index); }
    }
    None
}

/// Reverse CFG search, stopping at the first actual use or value definition
/// on each path, and never walking past `stop` (the loan's issue location: a
/// read before a loan was issued cannot be a use of that loan). Report a line
/// only if all paths agree on the same MIR read. A sibling arm cannot supply a
/// read merely because it shares a source row.
fn last_read<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, slot: &EndPlace, at: Location, runs: &BTreeSet<rustc_middle::mir::BasicBlock>, stop: Option<Location>, skip_non_lifetime_subfields: bool) -> Option<Location> {
    struct Read<'a, 'tcx> { tcx: TyCtxt<'tcx>, body: &'a Body<'tcx>, slot: &'a EndPlace, skip_non_lifetime_subfields: bool, read: bool, defined: bool }
    impl<'tcx> Visitor<'tcx> for Read<'_, 'tcx> {
        fn visit_place(&mut self, p: &Place<'tcx>, context: PlaceContext, _: Location) {
            if p.local.index() != self.slot.local { return; }
            // Root liveness is sufficient for whole holders; for projected
            // holders only an equal/ancestor field read is evidence.
            let path = PlaceId::new(self.tcx, *p);
            let defines_slot = self.slot.projection.starts_with(&path.projection);
            if !defines_slot && !path.projection.starts_with(&self.slot.projection) { return; }
            if matches!(context, PlaceContext::MutatingUse(MutatingUseContext::Drop)) {
                // A destructor is not evidence that an earlier explicit
                // read was the value's last use. Its initialized input is
                // checked separately when choosing the end endpoint.
                self.defined = true;
            } else if matches!(context, PlaceContext::MutatingUse(MutatingUseContext::Store | MutatingUseContext::Call))
                && !p.projection.contains(&ProjectionElem::Deref) { self.defined |= defines_slot; }
            else if context.is_use() && !matches!(context, PlaceContext::MutatingUse(MutatingUseContext::Drop)) {
                // When checking whether a derived container supersedes an
                // earlier holder (`mark_superseded_holders`), reading an
                // unrelated non-lifetime field (e.g. `h.n: i32`) does not
                // supersede the reference field's earlier holder. For direct
                // end-holder evaluation (`evaluate_end_holder`), reading `x.n`
                // still keeps `x: E<'a>` live under NLL.
                if self.skip_non_lifetime_subfields
                    && path.projection.len() > self.slot.projection.len()
                    && !p.projection.contains(&ProjectionElem::Deref)
                    && !p.ty(&self.body.local_decls, self.tcx).ty.walk()
                        .any(|g| matches!(g.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)))
                {
                    return;
                }
                self.read = true;
            }
        }
    }
    let mut work = vec![at];
    let mut seen = BTreeSet::new();
    let mut reads = BTreeSet::new();
    while let Some(at) = work.pop() {
        if Some(at) == stop { return None; }
        if !seen.insert(at) { continue; }
        let data = &body[at.block];
        let mut visit = Read { tcx, body, slot, skip_non_lifetime_subfields, read: false, defined: false };
        if let Some(statement) = data.statements.get(at.statement_index) {
            // (txfix15 C001: a `PlaceMention`, `let _ = *a;`, is a use to
            // the borrow checker (E0506 "borrow later used here" points at
            // it), so it can be a holder's last read. A `FakeRead` isn't.)
            if !matches!(&statement.kind, StatementKind::FakeRead(_)) {
                visit.visit_statement(statement, at);
            }
        }
        else { visit.visit_terminator(data.terminator(), at); }
        if visit.read { reads.insert(at); continue; }
        if visit.defined { return None; }
        if at.statement_index > 0 {
            work.push(Location { statement_index: at.statement_index - 1, ..at });
        } else {
            let predecessors: Vec<_> = body.basic_blocks.predecessors()[at.block].iter().copied()
                .filter(|b| runs.contains(b)).filter(|b| match body[*b].terminator().kind {
                    TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => real_target == at.block,
                    _ => true,
                }).collect();
            if predecessors.is_empty() { return None; }
            work.extend(predecessors.into_iter().map(|b| body.terminator_loc(b)));
        }
    }
    (reads.len() == 1).then(|| *reads.first().unwrap())
}

/// The store that next defines `slot` from `from` on, following the single
/// real successor of each terminator, if no MIR use of `slot` comes first.
fn first_store<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, slot: &EndPlace, from: Location) -> Option<Location> {
    struct Access<'a, 'tcx> { tcx: TyCtxt<'tcx>, slot: &'a EndPlace, used: bool }
    impl<'tcx> Visitor<'tcx> for Access<'_, 'tcx> {
        fn visit_place(&mut self, p: &Place<'tcx>, context: PlaceContext, _: Location) {
            if p.local.index() != self.slot.local || !context.is_use() { return; }
            let path = PlaceId::new(self.tcx, *p);
            if path.projection.starts_with(&self.slot.projection) || self.slot.projection.starts_with(&path.projection) {
                self.used = true;
            }
        }
    }
    let mut at = from;
    let mut seen = BTreeSet::new();
    while seen.insert(at) {
        let data = &body[at.block];
        if let Some(statement) = data.statements.get(at.statement_index) {
            match &statement.kind {
                StatementKind::Assign(a) if slot.matches(tcx, a.0) => {
                    let mut access = Access { tcx, slot, used: false };
                    access.visit_rvalue(&a.1, at);
                    return (!access.used).then_some(at);
                }
                StatementKind::StorageDead(local) if local.index() == slot.local => return None,
                StatementKind::FakeRead(_) | StatementKind::PlaceMention(_) | StatementKind::StorageLive(_)
                | StatementKind::StorageDead(_) => {}
                _ => {
                    let mut access = Access { tcx, slot, used: false };
                    access.visit_statement(statement, at);
                    if access.used { return None; }
                }
            }
            at = Location { statement_index: at.statement_index + 1, ..at };
            continue;
        }
        let mut access = Access { tcx, slot, used: false };
        if let TerminatorKind::Call { func, args, destination, .. } = &data.terminator().kind {
            access.visit_operand(func, at);
            for arg in args { access.visit_operand(&arg.node, at); }
            if access.used { return None; }
            if slot.matches(tcx, *destination) { return Some(at); }
        } else {
            access.visit_terminator(data.terminator(), at);
        }
        if access.used { return None; }
        let next = match &data.terminator().kind {
            TerminatorKind::Goto { target } | TerminatorKind::Call { target: Some(target), .. }
            | TerminatorKind::Drop { target, .. } => *target,
            TerminatorKind::FalseEdge { real_target, .. } | TerminatorKind::FalseUnwind { real_target, .. } => *real_target,
            _ => return None,
        };
        at = next.start_location();
    }
    None
}

/// Shared read-only compiler and fact-layer context for the stages of `resolve`.
struct ResolveCtx<'a, 'tcx> {
    tcx: TyCtxt<'tcx>,
    body: &'a Body<'tcx>,
    bwf: &'a BodyWithBorrowckFacts<'tcx>,
    facts: &'a BodyFacts,
    table: &'a StateTable,
    function: FunctionStart,
    ev: &'a Ev,
    info: &'a LoanInfo,
    loan: usize,
    at: Location,
    before: SegmentPoint,
    after: SegmentPoint,
    sample: usize,
    row: usize,
    runs: &'a BTreeSet<rustc_middle::mir::BasicBlock>,
    sample_of: &'a BTreeMap<SegmentPoint, Vec<usize>>,
    flow: &'a ModelFlow<'a, 'tcx>,
    borrowed: Option<Place<'tcx>>,
}

/// Output of stage 1 (`collect_end_candidates`): the candidate holder places for
/// an end occurrence, separated into direct candidates, unused coholders, and
/// a whole-binding call-result fallback.
struct EndCandidates {
    candidates: Vec<EndPlace>,
    unused_coholders: Vec<EndPlace>,
    through_result: Option<EndPlace>,
}

/// Stage 1 of `resolve`: collects candidate holder places, D53 unused coholders,
/// and any whole-binding call-result fallback from `ev`, `info`, `facts`, `body`,
/// `live`, `runs`, and `flow`.
fn collect_end_candidates<'tcx>(
    ctx: &ResolveCtx<'_, 'tcx>,
    live: &mut Liveness<'_, 'tcx>,
) -> EndCandidates {
    let mut candidates = ctx.ev.end_places.clone();
    if let Some(slot) = &ctx.ev.caller_slot {
        if !candidates.contains(slot) { candidates.push(slot.clone()); }
    }
    if let Some(receiver) = stored_receiver(ctx.body, ctx.facts, ctx.loan, ctx.ev.occurrence) {
        if !candidates.contains(receiver) { candidates.push(receiver.clone()); }
    }
    // The fact's own holder, as a whole binding that holds the loan in its
    // own storage, not through a dereference: a MIR store installed the
    // loan's reference in it (`LoanInfo::holder_stores`: `k` for `let k =
    // [a, b, c]`, which holds b's reborrow in an element no end place
    // names), or a value that isn't a reference carries it from a call's
    // result (`v1_iter = v1.iter()`), or a reference whose every value here
    // is a call's result that the callee's signature ties to the loan's
    // reference (`r = id(&s)`), or a borrow of a temporary holding one
    // (`it = &mut v.iter()`: it holds the loan through its referent). A
    // reference to a place that holds it (`*z = &c`) is not its holder.
    // (The holder through a call's result is named only where no other
    // holder acts here: the call's result may be held by another place that
    // outlives it, a `for` loop's iterator over `bytes.iter()`.)
    let mut through_result = None;
    // A set of possible prior holders does not select an additional endpoint.
    // Only one identified holder can supply this whole-binding fallback;
    // the exact end places above cover endpoints proved by the MIR edge.
    for slot in ctx.ev.loan_holders.iter().filter(|_| ctx.ev.loan_holders.len() == 1) {
        let Some(column) = ctx.facts.column(slot) else { continue };
        let local = column.local;
        if !column.place.projection.is_empty() { continue; }
        let stored = ctx.info.holder_stores.iter().any(|store| store.place.local == local.index()
            && !store.place.projection.contains(&crate::facts::EndProjection::Deref));
        let ty = ctx.body.local_decls[local].ty;
        let carried = !ty.is_ref() && !ty.is_raw_ptr() && ctx.info.holders.contains(&column.place);
        let through_call = ty.is_ref() && ctx.info.holders.contains(&column.place) && ctx.info.issue.is_some_and(|issue|
            ctx.flow.flow.always_carries(Place::from(local), ctx.at, issue, crate::facts::flow::Stop::Contents));
        if !candidates.iter().any(|c| c.local == local.index()) {
            let place = EndPlace { local: local.index(), projection: Vec::new(), name: column.name.clone(), phrase: None };
            // A constant's global lifetime can remain after a call writes
            // through a mutable reference to this binding. That unknown
            // value cannot justify a new fallback naming its old constant.
            // Use the last read: the region can end after StorageDead.
            let clobbered_constant = ctx.info.is_constant() && {
                let read = last_read(ctx.tcx, ctx.body, &place, ctx.at, ctx.runs, None, false).unwrap_or(ctx.at);
                ctx.flow.flow.value(Place::from(local), read, crate::facts::flow::Stop::Contents).unknown.iter()
                    .any(|why| matches!(why, crate::facts::flow::Unknown::Clobbered(_)))
            };
            if !clobbered_constant {
                if stored || carried { candidates.push(place); } else if through_call { through_result = Some(place); }
            }
        }
    }
    // D53: a binding of the same pattern or statement given this loan's
    // reference earlier in the end's block and never read after (`x1` of
    // `[x1, rest @ ..] => {}`, beside `rest`, whose store the end follows):
    // a holder too, whose borrow ends here unused.
    let unused_coholders: Vec<EndPlace> = if matches!(ctx.ev.fact, Fact::BorrowEnd { .. }) && ctx.info.source != LoanSource::Caller
        && ctx.ev.occurrence.successor == Some(ctx.at.successor_within_block()) {
        ctx.info.holders.iter().filter(|p| p.projection.is_empty()).filter_map(|slot| {
            let local = slot.local;
            let name = ctx.info.place_wording(slot)?.to_owned();
            if candidates.iter().any(|c| c.local == local.index()) { return None; }
            let stored = ctx.body[ctx.at.block].statements[..ctx.at.statement_index.min(ctx.body[ctx.at.block].statements.len())].iter()
                .any(|st| matches!(&st.kind, StatementKind::Assign(a) if a.0 == Place::from(local)));
            let carried = ctx.info.issue.is_some_and(|issue| ctx.flow.flow.carries(Place::from(local), ctx.at, issue, crate::facts::flow::Stop::Contents)
                || ctx.flow.flow.always_carries(Place::from(local), ctx.at, issue, crate::facts::flow::Stop::Contents));
            let place = EndPlace { local: local.index(), projection: Vec::new(), name: name.clone(), phrase: None };
            let unread = last_read(ctx.tcx, ctx.body, &place, ctx.at, ctx.runs, ctx.info.issue, false).is_none()
                && !ctx.ev.occurrence.successor.is_some_and(|to| live.read_later(local, &[], true, Some(to)) || live.lent_under(local, &[], true, Some(to)));
            (stored && carried && unread).then_some(place)
        }).collect()
    } else { Vec::new() };
    EndCandidates { candidates, unused_coholders, through_result }
}

/// Stage 2 of `resolve`: evaluates a single candidate `EndPlace` into an
/// `EndHolder`, computing availability, last read, provenance, overwrite/repoint
/// status, and MIR value-flow contents from `ctx`, `ending`, `ending_issues`,
/// and `live`.
fn evaluate_end_holder<'tcx>(
    ctx: &ResolveCtx<'_, 'tcx>,
    ending: &BTreeSet<usize>,
    ending_issues: &BTreeSet<Location>,
    live: &mut Liveness<'_, 'tcx>,
    place: EndPlace,
) -> EndHolder {
    let tcx = ctx.tcx;
    let body = ctx.body;
    let facts = ctx.facts;
    let table = ctx.table;
    let ev = ctx.ev;
    let info = ctx.info;
    let loan = ctx.loan;
    let at = ctx.at;
    let samples = &facts.legs.samples;
    let on_mark = |loc: Location| [SegmentPoint::After(loc), SegmentPoint::Before(loc)].iter()
        .filter_map(|point| ctx.sample_of.get(point)).flatten().any(|&s| samples[s].row == ctx.row
            && !samples[s].leg.iter().any(|arm| samples[ctx.sample].leg.iter()
                .any(|other| arm.branch == other.branch && arm.index != other.index)));

    let local = Local::from_usize(place.local);
    let col = RowPlanColumn { places: &[place.id()], synthetic: None };
    let installed = stored_receiver(body, facts, loan, ev.occurrence) == Some(&place)
        || body[at.block].statements.get(at.statement_index).is_some_and(|st|
            matches!(&st.kind, StatementKind::Assign(a) if place.matches(tcx, a.0)))
            && table.row_plan_cell(ctx.function, col, SegmentPoint::After(at)).is_some_and(|obs|
                Drawn::of(obs.cell).holds.contains(&loan));
    let before = if installed { SegmentPoint::After(at) } else { ctx.before };
    let input = table.row_plan_cell(ctx.function, col, before);
    let has_value = input.is_some_and(|o| matches!(Drawn::of(o.cell).init, "own" | "partly"));
    let last = last_read(tcx, body, &place, at, ctx.runs, info.issue, false);
    // At a fork, before-location liveness includes sibling successors.
    // Only a read in this instruction or liveness on this selected edge
    // can authorize a holder endpoint.
    // MaybeLiveLocals cannot distinguish sibling fields. For a
    // projected holder, only its actual MIR read proves availability;
    // a later read of another field must not authorize this endpoint.
    let read_after = place.projection.is_empty() && ev.occurrence.successor.is_some_and(|to|
        live.read_later(local, &[], true, Some(to)) || live.lent_under(local, &[], true, Some(to)));
    // (Dropping the holder's value, or the value it is a field of: the
    // destructor gets the field too.)
    let dropped_here = at == body.terminator_loc(at.block)
        && matches!(body[at.block].terminator().kind, TerminatorKind::Drop { place: p, .. } if p.local.index() == place.local
            && place.projection.starts_with(&PlaceId::new(tcx, p).projection))
        && input.is_some_and(|o| Drawn::of(o.cell).init == "own");
    // The holder's proven last read can lie on the end's own mark: a
    // read on this row whose value the row's call or format arguments
    // keep borrowed until the end (`println!("{}", r)`). The holder
    // acts on that mark, so it is the endpoint there; D12's lender-only
    // end is for a read on an earlier mark.
    let read_on_mark = last.is_some_and(on_mark);
    // The holder's own overwrite (`r = &s`) ends its old loan: borrowck
    // ends it on the edge into the store when nothing reads the old
    // value first. The holder acts on the store's mark.
    let reassigned_here = ev.occurrence.successor.into_iter().chain([at])
        .find_map(|from| first_store(tcx, body, &place, from))
        .is_some_and(on_mark);
    let overwritten = !installed && reassigned_here;
    // (lfT, R5: a reborrow made through the holder ends on this same
    // edge, `take(loop { … break ra … })`: the holder was lent to the
    // call until it returned, and its own loan ends with that reborrow.
    // The holder acts on this mark, the end of its lend, as a call that
    // reads it on its own row does: not D12's dead holder.)
    // (Only a reborrow no variable holds, the call's own argument, on
    // the call's return edge: one a variable keeps, `result =
    // longest(.., s)`, ends where that variable stops, not here.)
    let returns_here = at == body.terminator_loc(at.block) && matches!(&body[at.block].terminator().kind,
        TerminatorKind::Call { target: Some(target), .. } if ev.occurrence.successor == Some(target.start_location()));
    // (And a holder whose every value here is this loan's own borrow:
    // `ra = if local { &a } else { promoted() }` may hold no borrow of
    // a, so it isn't said to end one.)
    let holds_only_this = || mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() })
        .is_some_and(|slot| ctx.flow.flow.value(slot, at, crate::facts::flow::Stop::Contents).complete().is_some_and(|values|
            !values.is_empty() && values.iter().all(|v| matches!(&v.origin,
                crate::facts::flow::Origin::Borrow { at: issued, .. } if info.issue == Some(*issued)))));
    let lent_ends_here = returns_here && ending.iter().any(|&other| other != loan && facts.loans.iter().any(|o| o.loan == other
        && o.holders.is_empty() && o.made_through.contains(&loan) && o.through.as_deref() == Some(place.name.as_str())))
        && holds_only_this();
    let used_on_edge = last == Some(at) || read_after || dropped_here || read_on_mark || overwritten || lent_ends_here;
    // A HoldEnd can name the containing value while the reference that
    // continues is in an enum payload. That payload's end alone proves
    // neither a whole-container last use nor a reference endpoint.
    let contained = matches!(ev.fact, Fact::HoldEnd { .. })
        && !ev.loan_holders.contains(&place.id())
        && ev.loan_holders.iter().any(|slot| place.id().contains(slot)
            && slot.projection[place.projection.len()..].iter().any(|step| matches!(step, crate::facts::EndProjection::Downcast(_)))
            && slot.projection[place.projection.len()..].iter().all(|step| matches!(step, crate::facts::EndProjection::Downcast(_) | crate::facts::EndProjection::Field(_))));
    let available = !contained && release_holder(facts, &place).is_some() && (installed || has_value
        && used_on_edge);
    let proofs: Vec<_> = ev.holder_proofs.iter().filter(|p| p.slot == place).cloned().collect();
    // Alternative borrow occurrences can establish the same holder /
    // lender relationship (both arms assign `q = &p`). Prove that
    // relationship with the shared flow service over every reaching
    // value, never with one earlier read on just one incoming path.
    let same_lender = available && mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() })
        .zip(ctx.borrowed).is_some_and(|(slot, borrowed)| {
            let values = ctx.flow.flow.value(slot, at, crate::facts::flow::Stop::Contents);
            values.complete().is_some_and(|values| !values.is_empty() && values.iter().all(|v| {
                matches!(&v.origin, crate::facts::flow::Origin::Borrow { at: issued, mutable, referent }
                    if matches!(info.kind, FactBorrowKind::Mut | FactBorrowKind::Shared) && *mutable == (info.kind == FactBorrowKind::Mut)
                        && (ending_issues.contains(issued) || v.through.iter().any(|at| ending_issues.contains(at)))
                        && matches!(&**referent, crate::facts::flow::Origin::Place(p) if *p == borrowed))
            }))
        });
    let proven = ev.wording_end_places.contains(&place) || proofs.iter().any(|p| !p.retains && p.input == at)
        || same_lender;
    // (mf7, D12: a holder no fact proves holds this loan here, repointed
    // away from it, `h.r = &t` after `h.r = &s`, by a store every path to
    // the end runs (MIR dominance), doesn't hold it: it neither ends it
    // nor is its last use. The loan still ends here, where borrowck's
    // region for it does.)
    // (Only where the holder is read after that store: the read is of its
    // new reference. A holder overwritten unread ends the loan itself.)
    let dominators = body.basic_blocks.dominators();
    let before_loc = |a: Location, b: Location| a.block == b.block && a.statement_index < b.statement_index
        || a.block != b.block && dominators.dominates(a.block, b.block);
    let repointed_away = !proven && matches!(ev.fact, Fact::BorrowEnd { .. }) && info.source != LoanSource::Caller && last.is_some_and(|read| facts.rows.iter().flat_map(|r| &r.facts)
        .any(|e| matches!(&e.fact, Fact::Repoint { holder, old, new, .. }
            if *holder == place.name && old.contains(&loan) && !new.contains(&loan))
            && before_loc(e.occurrence.at, read) && before_loc(e.occurrence.at, at)));
    let last_at = last.filter(|_| !read_after && !repointed_away);
    // (txfix20, Astra v3 C002: an end on an edge that never runs, the skip
    // edge of `debug_assert_eq!`'s `if cfg!(debug_assertions)`, is on a
    // path only the borrow checker considers; on that path the earlier
    // constant tests are skipped too (`debug_assert!` at L9: its last use
    // is then L8). Its last use is stated only where the borrow checker's
    // own paths, never-run edges included, agree on it.)
    let never_run_edge = ev.occurrence.successor.is_some_and(|s| !ctx.runs.contains(&s.block));
    let every_block: BTreeSet<_> = if never_run_edge { body.basic_blocks.indices().collect() } else { BTreeSet::new() };
    let last_use_runtime_only = never_run_edge && last_at.is_some()
        && last_read(tcx, body, &place, at, &every_block, info.issue, false) != last_at;
    let last_use = last_at.map(|at| tcx.row_of(body.source_info(at).span.source_callsite()).0);
    let available = available && !repointed_away;
    // (Replacing: the holder's value before the store carries the loan,
    // the stored one doesn't, through any call either.)
    let carries = |p: Place<'tcx>, issue| ctx.flow.flow.carries(p, at, issue, crate::facts::flow::Stop::Contents)
        || ctx.flow.flow.always_carries(p, at, issue, crate::facts::flow::Stop::Contents);
    let held_before = info.issue.zip(mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() }))
        .is_some_and(|(issue, slot)| issue != at && carries(slot, issue));
    let stores_loan = body[at.block].statements.get(at.statement_index).is_none_or(|st| match &st.kind {
        StatementKind::Assign(a) if place.matches(tcx, a.0) => match (&a.1, info.issue) {
            (Rvalue::Ref(..), Some(issue)) => issue == at,
            (Rvalue::Use(Operand::Copy(p) | Operand::Move(p)), Some(issue)) => carries(*p, issue),
            _ => true,
        },
        _ => true,
    });
    let contents = mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() }).and_then(|slot| {
        let values = ctx.flow.flow.value(slot, at, crate::facts::flow::Stop::Contents);
        let values = values.complete()?;
        let mut loans = BTreeSet::new();
        for v in values {
            let crate::facts::flow::Origin::Borrow { at: issued, .. } = &v.origin else { return None };
            let made: Vec<usize> = facts.loans.iter().filter(|l| l.issue == Some(*issued)).map(|l| l.loan).collect();
            if made.is_empty() { return None; }
            loans.extend(made);
        }
        (!loans.is_empty()).then_some(loans)
    });
    // (fubatch1 item 1: given another value by a store through a
    // reference, one of the slot's reaching definitions here.)
    // (What it holds, by MIR value flow: no loan of this one, or only
    // references to places other than this loan's, `&mut *_5` with `_5
    // = &mut b` stored for a loan of a.)
    let elsewhere = || mir_place(tcx, body, &PlaceId { local, projection: Vec::new() }).zip(ctx.borrowed).is_some_and(|(slot, borrowed)| {
        let values = ctx.flow.flow.value(slot, at, crate::facts::flow::Stop::Contents);
        values.complete().is_some_and(|values| values.iter().all(|v| matches!(&v.origin,
            crate::facts::flow::Origin::Borrow { referent, .. } if matches!(&**referent,
                crate::facts::flow::Origin::Place(p) if !crate::facts::flow::encloses_place(p, &borrowed)
                    && !crate::facts::flow::encloses_place(&borrowed, p)))))
    });
    let rewritten = !proven && matches!(ev.fact, Fact::BorrowEnd { .. }) && place.projection.is_empty()
        && (contents.as_ref().is_some_and(|c| !c.contains(&loan)) || contents.is_none() && elsewhere())
        && mir_place(tcx, body, &PlaceId { local, projection: Vec::new() }).is_some_and(|slot|
            ctx.flow.flow.definitions_at(slot, SegmentPoint::Before(at)).is_ok_and(|defs|
                defs.iter().any(|(_, kind)| *kind == crate::facts::flow::DefKind::Through)));
    let ever_carried = info.issue.zip(mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() })).is_some_and(|(issue, slot)|
        body.basic_blocks.iter_enumerated().any(|(block, data)| data.statements.iter().enumerate().any(|(i, st)|
            matches!(&st.kind, StatementKind::Assign(a) if a.0.local == slot.local)
                && { let after = Location { block, statement_index: i + 1 };
                    ctx.flow.flow.carries(slot, after, issue, crate::facts::flow::Stop::Contents)
                        || ctx.flow.flow.always_carries(slot, after, issue, crate::facts::flow::Stop::Contents) })));
    // (txfix16 C012: a field holder given other references on every path,
    // `if flag { h.r = pick(&b, &c, flag) } else { h.r = &a }` after `h.r
    // = pick(&a, &b, flag)`: by MIR value flow no value h.r can hold here
    // carries this loan, through any call either. The borrow checker keeps
    // the loan by h's one lifetime (D2), until h.r's use here; h.r doesn't
    // use it. A whole local given another value is dead in between, so its
    // loan ends at the store instead; so does a field stored to on this
    // mark: `h.r = longest(&s2, &s)` with h unused after it, Unused. And
    // only where the holder's own last read is on the end's row: after
    // `let q = h.r; h.r = &c; read(h.r);`, `read(q)` ends the old loan
    // through q's region, not at h's last use.)
    let row_of = |l: Location| tcx.row_of(body.source_info(l).span.source_callsite()).0;
    let not_carried = !proven && !reassigned_here && matches!(ev.fact, Fact::BorrowEnd { .. }) && info.source != LoanSource::Caller
        && !place.projection.is_empty()
        && last.is_some_and(|read| row_of(read) == row_of(at))
        && info.issue.zip(mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() }))
            .is_some_and(|(issue, slot)| issue != at && ctx.flow.flow.never_carries(slot, at, issue, crate::facts::flow::Stop::Contents));
    // (sp4, C2033: "the reference h held before" needs one: a holder whose
    // local only one store ever writes, outside any cycle, `let r2 =
    // g(&w.0)`, never held another value; its field not carrying the loan
    // is a reborrow's, not a replacement.)
    let not_carried = not_carried && !stored_once(body, local);
    let rewritten = rewritten || not_carried;
    let read_on_other_paths = last.is_some_and(|read| read != at && if place.projection.is_empty() {
        live.read_later(local, &[read], true, None)
    } else {
        mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() }).is_some_and(|slot| live.field_read_later(slot, &[read], true, None))
    });
    let later_read_arms = (place.projection.is_empty() && read_on_other_paths).then(|| last.and_then(|read|
        live.later_read_arms(local, read, &|bb| crate::facts::location_arms(tcx, body, facts, bb.start_location()).into_iter()
            .map(|a| (crate::facts::draw_model::branch_key(a.branch), a.index)).collect(), 20_000))).flatten();
    let lent_itself_after = place.projection.is_empty() && last.is_some_and(|read|
        live.lent_itself_beyond(local, read, at, ev.occurrence.successor,
            ev.occurrence.successor.is_some() && at == body.terminator_loc(at.block) && matches!(body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. }),
            &|l: Location| tcx.row_of(body.source_info(l).span.source_callsite()).0));
    let carried_on_some_paths = info.issue.zip(mir_place(tcx, body, &PlaceId { local, projection: place.projection.clone() }))
        .is_some_and(|(issue, slot)| issue != at && ctx.flow.flow.carries_on_some_paths(slot, at, issue, crate::facts::flow::Stop::Contents));
    let item_written = ev.continuing_iterator.is_some() && place.projection.is_empty()
        && ctx.flow.flow.definitions_at(Place::from(local), SegmentPoint::Before(at)).is_ok_and(|defs|
            defs.iter().any(|(_, kind)| *kind == crate::facts::flow::DefKind::Through));
    EndHolder { place, proofs, item_written, live: available, contained_reference: contained, last_use, last_use_runtime_only, last_at, proven, reassigned_here, stores_loan, held_before,
        before: CellRef::Point(before), after: CellRef::Point(ctx.after), through_referent: false, repointed_away: repointed_away || rewritten,
        unused_store: false, contents, rewritten, superseded: false, ever_carried, carried_on_some_paths, read_on_other_paths, later_read_arms, lent_itself_after }
}

/// Stage 3 of `resolve`: determines the `EndReason` (`Returned`, `LoanEnds`,
/// `ForwardedTo`, or `HolderStopsUsing`) from `ctx` and the MIR statement /
/// terminator at `ctx.at`.
fn resolve_end_reason<'tcx>(ctx: &ResolveCtx<'_, 'tcx>) -> EndReason {
    let returned = ctx.facts.returned_reference_loans.get(&ctx.at).is_some_and(|ls| ls.contains(&ctx.loan))
        || ctx.at == ctx.body.terminator_loc(ctx.at.block) && matches!(ctx.body[ctx.at.block].terminator().kind, TerminatorKind::Return)
            && ctx.facts.returned_operand_loans.contains(&ctx.loan);
    // A caller's loan lives in a region the signature gives the body: it
    // outlives every point of the body, so where the parameter (or what
    // carries the loan) stops using it, the caller's value stays
    // borrowed. That is the holder stopping, not the loan ending.
    let caller_loan = ctx.info.source == LoanSource::Caller;
    if returned {
        EndReason::Returned
    } else if matches!(ctx.ev.fact, Fact::BorrowEnd { .. }) && !caller_loan {
        EndReason::LoanEnds
    } else {
        let forwarded = ctx.body[ctx.at.block].statements.get(ctx.at.statement_index).and_then(|st| {
            let StatementKind::Assign(a) = &st.kind else { return None };
            let source = match &a.1 {
                Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) | Rvalue::Ref(_, _, p) => *p,
                _ => return None,
            };
            let source_path = PlaceId::new(ctx.tcx, source);
            let from_holder = ctx.ev.end_places.iter().any(|p| p.local == source.local.index()
                && source_path.projection.starts_with(&p.projection));
            // (bk1 W3: only a result that can hold a reference passes the
            // loan on: `self.n` of `fn get(&self) -> i32` is a copy of the
            // integer, and the caller's borrow ends when `get` returns.)
            let carries = |ty: rustc_middle::ty::Ty<'tcx>| ty.walk().any(|g| matches!(g.kind(), rustc_middle::ty::GenericArgKind::Lifetime(_)));
            if a.0.local == RETURN_PLACE && from_holder {
                // (nfix1, F3: a caller's loan goes on in the returned value
                // only where the signature makes the caller keep it: some
                // region of the return type that the parameter's region
                // must outlive, as borrowck's region relations say. `&self
                // -> &'a str` returning `self.part` copies a reference
                // `*self` only stores; the caller's borrow of `*self` ends
                // with the call. `&self -> &str`, by elision, keeps it.)
                let tied = !caller_loan || caller_loan_tied_to_result(ctx.bwf, ctx.info.lender_local);
                if tied && (carries(ctx.body.local_decls[RETURN_PLACE].ty) || matches!(&a.1, Rvalue::Ref(..))) { return Some(EndReason::Returned); }
                return None;
            }
            if !ctx.ev.end_places.iter().any(|p| p.matches(ctx.tcx, source)) { return None; }
            // (txfix23 C078: a borrow of the holder into a temporary that the
            // block then reborrows into a named place, `_18 = &y; rx =
            // &(*_18)` for `else { &y }`: that place borrows the holder.)
            let dest = if matches!(&a.1, Rvalue::Ref(..)) && resolved_place_label(ctx.tcx, ctx.body, ctx.facts, a.0).is_none() && a.0.projection.is_empty() {
                ctx.body[ctx.at.block].statements[ctx.at.statement_index + 1..].iter().find_map(|st| match &st.kind {
                    StatementKind::Assign(b) if matches!(&b.1, Rvalue::Ref(_, _, p) if p.local == a.0.local && p.projection.as_slice() == [ProjectionElem::Deref])
                        || matches!(&b.1, Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) if *p == a.0) => Some(b.0),
                    _ => None,
                }).unwrap_or(a.0)
            } else { a.0 };
            let (name, _) = resolved_place_label(ctx.tcx, ctx.body, ctx.facts, dest)?;
            // (txfix13 item 5: the source is the holder itself, so a borrow
            // of it, `&mut z`, makes a reference to the holder, not a copy
            // of its reference: the holder keeps its reference.)
            if matches!(&a.1, Rvalue::Ref(..)) { return Some(EndReason::BorrowedBy(vec![EndPlace::new(ctx.tcx, dest, name)])); }
            Some(EndReason::ForwardedTo(vec![EndPlace::new(ctx.tcx, a.0, name)]))
        });
        forwarded.unwrap_or(EndReason::HolderStopsUsing)
    }
}

/// Stage 4 of `resolve`: computes the loan/reborrow family and flowed reads
/// from `ctx.facts.loans`, `ctx.flow`, and `ctx.body`, and marks `superseded`
/// on any holder whose last read is followed by a later read of a derived place
/// (txfix6 item 1).
fn mark_superseded_holders<'tcx>(
    ctx: &ResolveCtx<'_, 'tcx>,
    reason: &EndReason,
    holders: &mut [EndHolder],
) {
    // (txfix6 item 1: the reads, on this path before the end, of the
    // places this borrow flowed into, each with the locals its value there
    // comes from (MIR value flow): the end's holders, and, where the loan
    // goes on past this end (a holder stops, a caller's loan), every place
    // that holds it (copies, moves, through a reborrow) and the holders of
    // each reborrow made through it (borrowck's `made_through`): using a
    // reborrow uses the borrow it was made through. Where the loan ends
    // here, borrowck's region for it ended after its reborrows' did; the
    // reborrows' own ends say when.)
    let mut family: BTreeSet<usize> = if *reason == EndReason::LoanEnds { BTreeSet::new() } else { BTreeSet::from([ctx.loan]) };
    while !family.is_empty() {
        let before = family.len();
        for l in &ctx.facts.loans {
            if l.made_through.iter().any(|m| family.contains(m)) { family.insert(l.loan); }
        }
        if family.len() == before { break; }
    }
    // (txfix8 item 3: and, wherever it ends, the places that hold this very
    // loan (borrowck's origins): `r` of `let (l, r) = inner.split_at(1)`
    // holds the loan `inner` took, through split_at's result.)
    let family_places: BTreeSet<&PlaceId> = ctx.facts.loans.iter().filter(|l| family.contains(&l.loan))
        .flat_map(|l| l.holders.iter().chain(&l.direct_holders))
        .chain(ctx.info.holders.iter().filter(|p| p.projection.is_empty())).collect();
    // (Traced back to the nearest of these places, or a parameter's
    // incoming value: the stops are every holder but the one read.)
    let places: BTreeSet<Local> = holders.iter().map(|h| Local::from_usize(h.place.local)).chain(family_places.iter().map(|p| p.local)).collect();
    let derived_from = |p: &PlaceId, read: Location| -> BTreeSet<usize> {
        let mut out = BTreeSet::new();
        let stops: BTreeSet<Local> = places.iter().copied().filter(|&l| l != p.local).collect();
        if let Some(slot) = mir_place(ctx.tcx, ctx.body, p) {
            let mut seen = BTreeSet::new();
            for v in &ctx.flow.flow.value(slot, read, crate::facts::flow::Stop::At(&stops)).alternatives {
                origin_locals(ctx, &stops, &v.origin, &mut out, &mut seen);
            }
        }
        out
    };
    let mut flowed_reads: Vec<(PlaceId, Location, BTreeSet<usize>)> = holders.iter()
        .filter(|g| !g.rewritten && (g.live || g.proven))
        .filter_map(|g| g.last_at.map(|read| (g.place.id(), read, derived_from(&g.place.id(), read)))).collect();
    for p in &family_places {
        if flowed_reads.iter().any(|(q, ..)| q == *p) { continue; }
        let slot = EndPlace { local: p.local.index(), projection: p.projection.clone(), name: String::new(), phrase: None };
        if let Some(read) = last_read(ctx.tcx, ctx.body, &slot, ctx.at, ctx.runs, ctx.info.issue, true) { flowed_reads.push(((*p).clone(), read, derived_from(p, read))); }
    }
    // (A holder or derived place dropped at `ctx.at` — e.g. a boxed closure
    // `Box<dyn Fn>` whose drop ends the borrow — is used by its destructor at
    // `ctx.at`, superseding earlier reads of the place it captured.)
    if ctx.at == ctx.body.terminator_loc(ctx.at.block) {
        if let TerminatorKind::Drop { place: dropped, .. } = &ctx.body[ctx.at.block].terminator().kind {
            let dropped_id = PlaceId::new(ctx.tcx, *dropped);
            let drop_places: Vec<PlaceId> = holders.iter().map(|h| h.place.id())
                .chain(family_places.iter().map(|p| (*p).clone()))
                .filter(|p| p.local == dropped_id.local && p.projection.starts_with(&dropped_id.projection))
                .collect();
            for p in drop_places {
                if !flowed_reads.iter().any(|(q, loc, _)| *q == p && *loc == ctx.at) {
                    flowed_reads.push((p.clone(), ctx.at, derived_from(&p, ctx.at)));
                }
            }
        }
    }
    // (Only a place whose value there comes from h's, directly or through
    // another such place: `best = &list[0]` read in `*other > *best`
    // doesn't use other's borrow. Later by MIR order within one pass of
    // every loop.)
    let later = |h_at: Location, g_at: Location| super::reaches_in_pass(ctx.body, h_at, g_at) && !super::reaches_in_pass(ctx.body, g_at, h_at);
    // (r57k2 B1: and another variable holding this same end's loan, by
    // the facts, that reads it later on the path (a field of h's own
    // variable is `TupleWhole`'s, NLL tracking the variable as a whole): `for x in xs { … use(x) }` with the
    // caller's loan held by xs and by x, which the iterator's `next` gives
    // a reference derived from it. That read uses this borrow after h's
    // last one, whatever value flow can trace between them.)
    let co_reads: Vec<(PlaceId, Location)> = holders.iter().filter(|g| !g.rewritten && (g.live || g.proven))
        .filter_map(|g| g.last_at.map(|at| (g.place.id(), at))).collect();
    for h in holders {
        let Some(h_at) = h.last_at else { continue };
        let mut derived = BTreeSet::from([h.place.local]);
        loop {
            let before = derived.len();
            for (p, _, from) in &flowed_reads { if from.iter().any(|l| derived.contains(l)) { derived.insert(p.local.index()); } }
            if derived.len() == before { break; }
        }
        h.superseded = flowed_reads.iter().any(|(p, g_at, from)| *p != h.place.id() && from.iter().any(|l| derived.contains(l)) && later(h_at, *g_at));
        h.superseded |= co_reads.iter().any(|(p, g_at)| p.local.index() != h.place.local && later(h_at, *g_at)) || h.lent_itself_after;
    }
}

/// Stage 5 of `resolve`: computes the `EndWhy` clauses (including MIR `Drop`
/// terminator replacement), `qualify_path`, and optional `PathId` qualifier
/// from `ctx`, `reason`, `holders`, `call_return`, `written_call`, `operator`,
/// and `conditional`.
fn resolve_end_why_and_path<'tcx>(
    ctx: &ResolveCtx<'_, 'tcx>,
    reason: &EndReason,
    holders: &[EndHolder],
    call_return: Option<&str>,
    written_call: Option<&str>,
    operator: Option<String>,
    conditional: bool,
) -> (Vec<EndWhy>, bool, Option<PathId>) {
    let mut why = end_why(
        ctx.tcx,
        ctx.body,
        ctx.ev,
        ctx.row,
        reason,
        holders,
        region_holder_here(ctx, reason).and_then(|place| ctx.info.place_wording(place)),
        written_call.or(call_return),
        operator,
        ctx.borrowed,
    );
    // (mf7: an end at a MIR `Drop` of a holder, or of the value a holder is
    // part of: the drop is why, not the holder's last read. Its drop fact
    // says whether it drops an old value at a reassignment, and whether a
    // drop flag decides it.)
    if let TerminatorKind::Drop { place: dropped, .. } = &ctx.body[ctx.at.block].terminator().kind {
        // (Not a reborrow of the data behind a reference: the loan it is
        // made through goes on, D14.)
        let of_local = ctx.borrowed.is_some_and(|p| !p.projection.iter().any(|e| matches!(e, rustc_middle::mir::ProjectionElem::Deref)));
        if ctx.at == ctx.body.terminator_loc(ctx.at.block) && *reason == EndReason::LoanEnds && ctx.info.source != LoanSource::Caller && of_local {
            let drop_fact = ctx.facts.rows.iter().flat_map(|r| &r.facts).find_map(|e| match &e.fact {
                Fact::Drop { at_reassign, how, .. } if e.occurrence.at == ctx.at && e.occurrence.exit.is_none() => Some((*at_reassign, *how == DropHow::DropsIfInit)),
                _ => None,
            });
            let name = ctx.facts.bindings.locals.get(&dropped.local).filter(|_| dropped.projection.is_empty()).cloned();
            if let (Some((reassign, flag)), Some(name)) = (drop_fact, name) {
                for h in holders.iter().filter(|h| h.place.local == dropped.local.index() && (h.live || h.proven)) {
                    why.retain(|w| !matches!(w, EndWhy::Dead(p) | EndWhy::LastUsedAt(p, _) | EndWhy::Named(p, _) if *p == h.place));
                    why.push(EndWhy::Dropped(h.place.clone(), name.clone(), reassign, flag));
                }
            }
        }
    }
    // (hfix1 C1/C2: a holder's last use named as the reason must be the
    // loan's last use by rustc's facts.)
    let why = nll_last_uses(ctx, holders, why);
    // (hfix1 C3: a reborrow whose loan the borrow checker kills while its
    // holder still uses it.)
    let why = nll_killed(ctx, holders, why);
    // (An arm this row shares with a sibling names the path already; the
    // chain part's words are for an end nothing else qualifies.)
    let qualify_path = ctx.facts.legs.samples.iter().any(|other| other.row == ctx.row
        && ctx.facts.legs.samples[ctx.sample].leg.iter().any(|arm|
            other.leg.iter().any(|sibling| arm.branch == sibling.branch && arm.index != sibling.index)));
    // (lfO, #1884: a let-chain's part is on its own path even on a row an
    // arm shares with a sibling: the arm's label would be false there.)
    let (switch_at, switch_to) = arm_entry_switch_edge(ctx.tcx, ctx.body, ctx.facts, ctx.at, ctx.ev.occurrence.successor)
        .map_or((ctx.at, ctx.ev.occurrence.successor), |(at, to)| (at, Some(to)));
    let path = conditional.then(|| switch_path(ctx.tcx, ctx.body, ctx.facts, switch_at, switch_to)).flatten()
        .or_else(|| (!conditional).then(|| chain_path(ctx.tcx, ctx.body, ctx.at)).flatten()
            // (CR23: the arm's label would be false for an end in a part
            // of the condition, as for a let-chain's part.)
            .filter(|p| !qualify_path || in_let_chain(ctx.tcx, ctx.body, ctx.at, p) || in_condition(ctx.tcx, ctx.body, ctx.at, p)));
    // A scrutinee is evaluated after the earlier tests, but a store
    // into its binding (and the immediate unused end) also requires
    // this pattern to match. Match the MIR destination to the
    // binding's declaration, not to other uses in the scrutinee.
    let mut path = path;
    if let Some(p) = path.as_mut().filter(|p| p.kind == PathKind::Chain) {
        let store = ctx.body[ctx.at.block].statements.get(ctx.at.statement_index).and_then(|s| match &s.kind {
            StatementKind::Assign(a) if why.iter().any(|w| matches!(w, EndWhy::Unused(h) if h.matches(ctx.tcx, a.0))) => a.0.as_local(),
            _ => None,
        });
        if let Some(local) = store {
            for (id, node) in ctx.tcx.hir_parent_iter(ctx.body.location_to_hir_id(ctx.at)) {
                if crate::facts::draw_model::branch_key(id) != p.branch { continue; }
                let rustc_hir::Node::Expr(e) = node else { continue };
                let rustc_hir::ExprKind::Binary(_, _, rhs) = e.kind else { continue };
                let rustc_hir::ExprKind::Let(l) = rhs.kind else { continue };
                let mut bound = false;
                l.pat.each_binding(|_, hir, _, _| bound |= ctx.facts.bindings.declarations.get(&hir) == Some(&local));
                if bound {
                    p.words = let_chain_words(ctx.tcx, e).or_else(|| p.words.take().map(|w| format!("{w} and the pattern matches")));
                }
            }
        }
    }
    (why, qualify_path, path)
}

#[expect(clippy::too_many_arguments, reason = "exact end resolution shares the model's compiler context")]
pub(super) fn resolve<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts,
    table: &StateTable, function: FunctionStart, ev: &Ev, sample: usize, row: usize,
    live: &mut Liveness<'_, 'tcx>, runs: &BTreeSet<rustc_middle::mir::BasicBlock>,
    sample_of: &BTreeMap<SegmentPoint, Vec<usize>>,
    continuation: Option<&super::edge_truth::Continuation>,
    flow: &ModelFlow<'_, 'tcx>,
) -> Option<EndOccurrence> {
    let loan = match ev.fact { Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => loan, _ => return None };
    let info = facts.loans.iter().find(|l| l.loan == loan)?;
    let at = ev.occurrence.at;
    let before = SegmentPoint::Before(at);
    let after = effect_point(ev.occurrence);
    let borrowed = borrowed_place(tcx, body, bwf, info);
    let ctx = ResolveCtx {
        tcx, body, bwf, facts, table, function, ev, info, loan, at, before, after,
        sample, row, runs, sample_of, flow, borrowed,
    };

    let lender = release_lender(tcx, body, bwf, facts, info, at);
    let (remaining, remaining_maybe) = match &lender {
        Some(Lender::Column(super::Endpoint::Place(_)) | Lender::Deref(super::Endpoint::Place(_))) => {
            let places: Vec<_> = borrowed.and_then(|place| facts.column(&PlaceId::new(tcx, place))).map(|c| c.place.clone()).into_iter().collect();
            let col = RowPlanColumn { places: &places, synthetic: None };
            table.row_plan_cell(function, col, after).map(|obs| match obs.cell {
                Ok(c) => (c.lent.clone(), c.may_lend),
                Err(c) => (c.lent.clone(), c.may_lend),
            }).unzip()
        }
        _ => (None, None),
    };
    let remaining_maybe = remaining_maybe.unwrap_or(false);

    let EndCandidates { candidates, unused_coholders, through_result } = collect_end_candidates(&ctx, live);

    // A MIR location sampled on the end's own mark: its row, on a leg
    // that isn't a sibling arm of the end's.
    let ending: BTreeSet<_> = facts.rows.iter().flat_map(|r| &r.facts)
        .filter(|e| e.occurrence == ev.occurrence)
        .filter_map(|e| match e.fact { Fact::BorrowEnd { loan, .. } => Some(loan), _ => None }).collect();
    let ending_issues: BTreeSet<_> = facts.loans.iter().filter(|l| ending.contains(&l.loan)
        && l.kind == info.kind && borrowed_place(tcx, body, bwf, l) == borrowed)
        .filter_map(|l| l.issue).collect();

    let mut holders: Vec<_> = candidates.into_iter()
        .map(|place| evaluate_end_holder(&ctx, &ending, &ending_issues, live, place))
        .collect();
    holders.extend(unused_coholders.into_iter()
        .map(|place| EndHolder { unused_store: true, ..evaluate_end_holder(&ctx, &ending, &ending_issues, live, place) }));
    // (Nor where D2's region holder explains the end: one variable's single
    // lifetime keeps the loan, whoever holds its reference.)
    if info.region_holder.is_none() && !holders.iter().any(|h| h.live || h.proven || h.last_use.is_some()) {
        holders.extend(through_result.map(|place| {
            let through_referent = info.issue.is_some_and(|issue| flow.flow.carries_through_referent(
                Place::from(Local::from_usize(place.local)), at, issue, crate::facts::flow::Stop::Contents));
            EndHolder { through_referent, ..evaluate_end_holder(&ctx, &ending, &ending_issues, live, place) }
        }));
    }
    // (Not a binding a desugaring introduces, the `val` of a `?`'s
    // `Continue(val)`, scoped in the `?`'s expansion: no name the student
    // wrote, D13. A `for` loop's pattern is the student's.)
    let written = |local: usize| {
        let local = Local::from_usize(local);
        let desugared = |span: rustc_span::Span| span.from_expansion() || span.desugaring_kind().is_some();
        !desugared(body.local_decls[local].source_info.span)
            && !body.var_debug_info.iter().any(|v| matches!(v.value, rustc_middle::mir::VarDebugInfoContents::Place(p) if p.local == local)
                && (desugared(v.source_info.span)
                    || body.source_scopes[v.source_info.scope].span.desugaring_kind() == Some(rustc_span::DesugaringKind::QuestionMark)))
    };
    let endpoint = holders.iter().find(|h| h.live && written(h.place.local))
        .map_or(EndEndpoint::LenderOnly, |h| EndEndpoint::Holder(h.place.clone()));

    let reason = resolve_end_reason(&ctx);
    let call_return = if at == body.terminator_loc(at.block) {
        match &body[at.block].terminator().kind {
            TerminatorKind::Call { func, fn_span, target: Some(target), .. }
                if ev.occurrence.successor == Some(target.start_location()) => callee_name(tcx, func, *fn_span),
            _ => None,
        }
    } else { None };
    let conditional = ev.occurrence.successor.is_some() && at == body.terminator_loc(at.block)
        && matches!(body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. })
        || arm_entry_switch_edge(tcx, body, facts, at, ev.occurrence.successor).is_some() && chain_path(tcx, body, at).is_none();
    let mut lent_columns: Vec<String> = Vec::new();
    if matches!(ev.fact, Fact::BorrowEnd { .. }) {
        let borrowed_col = borrowed.and_then(|place| column_of_place(tcx, facts, place));
        for column in borrowed_col.into_iter().chain(info.columns.iter().filter_map(|p| facts.column(p).map(|c| c.name.clone()))) {
            if !lent_columns.contains(&column) { lent_columns.push(column); }
        }
    }
    let operator = call_return.as_ref().and_then(|_| crate::facts::draw_model::operator_phrase_at(tcx, body, at));
    // (D22: a closure's call is the closure as the student wrote it, `inc`
    // (D17's naming of its result), not the `FnMut::call_mut` it desugars to.)
    let written_call = call_return.as_ref()
        .filter(|_| crate::facts::draw_model::occurrence_protocol(tcx, body, at) == Some("closure-call"))
        .and_then(|_| crate::facts::draw_model::written_callee_at(tcx, body, at, &facts.bindings.locals)
            // (A called expression that isn't a name, `callbacks[0]()`: the call as written.)
            .or_else(|| match &body[at.block].terminator().kind {
                TerminatorKind::Call { fn_span, .. } if !fn_span.from_expansion() => tcx.sess.source_map().span_to_snippet(*fn_span).ok()
                    .map(|s| crate::utils::one_line(&s)).filter(|s| !s.contains('\n') && s.len() <= 40),
                _ => None,
            }));

    mark_superseded_holders(&ctx, &reason, &mut holders);
    // (txfix29 C044: nor a reason that names it, "after val's last use".)
    let why_holders: Vec<EndHolder> = holders.iter().filter(|h| !crate::facts::places::question_mark_binding(body, Local::from_usize(h.place.local))).cloned().collect();
    let (why, qualify_path, path) = resolve_end_why_and_path(
        &ctx, &reason, &why_holders, call_return.as_deref(), written_call.as_deref(), operator, conditional,
    );
    let why: Vec<EndWhy> = why.into_iter().filter(|w| match w {
        EndWhy::LastUse(h, _) | EndWhy::LastUsedAt(h, _) | EndWhy::Named(h, _) | EndWhy::Unused(h) | EndWhy::Replaced(h)
        | EndWhy::Overwritten(h) | EndWhy::Dead(h) | EndWhy::Held(h) => !crate::facts::places::question_mark_binding(body, Local::from_usize(h.local)),
        _ => true,
    }).collect();
    // (Nor a holder an end's sentences name: "val held this borrow".)
    let holders: Vec<EndHolder> = holders.into_iter().filter(|h| !crate::facts::places::question_mark_binding(body, Local::from_usize(h.place.local))).collect();

    Some(EndOccurrence { loan, occurrence: ev.occurrence, reason, hold_end: matches!(ev.fact, Fact::HoldEnd { .. }), kind: crate::facts::semantics::LoanKind::from(info.kind), endpoint, lender,
        borrowed: borrowed.map(|p| PlaceId::new(tcx, p)),
        remaining, remaining_maybe, continuing: ev.continuing_places.clone(), later_continuing: continuation.map(|c| c.holders.clone()).unwrap_or_default(),
        rejoins: continuation.map(|c| c.at.iter().map(|&point| {
            let join = facts.joins.iter().find(|(_, j)| j.at == point);
            Rejoin {
                row: join.and_then(|(_, j)| j.continuation_row).unwrap_or_else(||
                    tcx.row_of(body.source_info(point).span.source_callsite()).0),
                branch: join.map(|(id, _)| crate::facts::draw_model::branch_key(*id)),
                at: point,
            }
        }).collect()).unwrap_or_default(),
        region_holder: info.region_holder.clone(),
        region_replaced: info.issue.zip(info.region_holder.as_ref().map(|p| p.local)
            .or_else(|| why_holders.iter().find(|h| h.rewritten).map(|h| Local::from_usize(h.place.local))))
            .is_some_and(|(issue, holder)| {
            let dom = body.basic_blocks.dominators();
            body.basic_blocks.iter_enumerated().any(|(bb, block)| {
                let TerminatorKind::Drop { place, target, replace: true, .. } = block.terminator().kind else { return false };
                place.as_local() == Some(holder)
                    && dom.dominates(issue.block, bb) && dom.dominates(bb, at.block)
                    && dom.dominates(target, at.block) && at.block != bb
            })
        }),
        fieldless: ev.fieldless_operand.clone(), call_return: written_call.or(call_return),
        qualify_path,
        continuing_iterator: ev.continuing_iterator.is_some(), lent_columns, columns: Vec::new(), conditional,
        sample, row, leg: Leg::default(), folded: false, order: ev.order, why, path, bypassed: Vec::new(), effect: None, unblocked_exit: None,
        ended_earlier: earlier_end(body, info, at, runs),
        excluded_issue: info.issue.and_then(|issue| excludes_issue(tcx, body, issue, ev.occurrence)).unwrap_or(false),
        pending_argument: info.issue.is_some_and(|issue| pending_argument(body, issue, at)),
        empty_at_entry: if info.source == LoanSource::Untracked {
            let bb = rustc_middle::mir::START_BLOCK;
            body[bb].statements.iter().enumerate().filter_map(|(statement_index, s)| {
                let rustc_middle::mir::StatementKind::Assign(a) = &s.kind else { return None };
                let l = a.0.as_local()?;
                crate::facts::body::assigned_none(tcx, body, Location { block: bb, statement_index }, a.0, &a.1).then_some(l)
            }).collect()
        } else { BTreeSet::new() },
        raw_slots: holders.iter().filter_map(|h| {
            let local = h.place.id().local;
            if !body.local_decls[local].ty.is_ref() { return None; }
            // A write through the raw address can repoint the slot
            // without a new MIR definition of the slot itself. Limit
            // the caveat to the interval ending at this observation.
            let issue = info.issue?;
            if issue.block != at.block || issue.statement_index >= at.statement_index { return None; }
            let mut pointers = BTreeSet::new();
            for (i, stmt) in body[at.block].statements.iter().take(at.statement_index).enumerate() {
                use rustc_middle::mir::{Rvalue, StatementKind};
                let StatementKind::Assign(a) = &stmt.kind else { continue };
                if a.0.is_indirect() && pointers.contains(&a.0.local) && i > issue.statement_index { return Some(local); }
                if let Some(l) = a.0.as_local() {
                    pointers.remove(&l);
                    if matches!(a.1, Rvalue::RawPtr(_, p) if p.as_local() == Some(local)) { pointers.insert(l); }
                }
            }
            None
        }).collect(),
        holders, reserved_only: reserved_only(body, info, ev.occurrence.at),
        issued_on_some_paths: issued_on_some_paths(body, info, ev.occurrence.at, ctx.runs) })
}

/// txfix6 item 1: the locals a traced value comes from: a place's, or a
/// borrow's referent's (`&mut *a` comes from a).
/// (txfix8 item 3: or a call's result's: the arguments its signature ties
/// to the result (`result_ties`, as `Calls::Signatures` follows them), each
/// traced at the call. `r` of `let (l, r) = inner.split_at(1)` comes from
/// inner: borrowck keeps inner's loans for the result.)
fn origin_locals<'tcx>(ctx: &ResolveCtx<'_, 'tcx>, stops: &BTreeSet<Local>, origin: &crate::facts::flow::Origin<'tcx>,
    out: &mut BTreeSet<usize>, seen: &mut BTreeSet<Location>) {
    match origin {
        crate::facts::flow::Origin::Place(p) | crate::facts::flow::Origin::Temporary(p) => { out.insert(p.local.index()); }
        crate::facts::flow::Origin::Borrow { referent, .. } => origin_locals(ctx, stops, referent, out, seen),
        crate::facts::flow::Origin::CallResult { call, .. } => {
            if !seen.insert(*call) { return; }
            let TerminatorKind::Call { func, args, destination, .. } = &ctx.body[call.block].terminator().kind else { return };
            let Some(tie) = crate::facts::call_stores::result_ties(ctx.tcx, ctx.body, func, args, *destination, &[]) else { return };
            for arg in tie.inputs.iter().filter_map(|&i| args.get(i)?.node.place()) {
                for v in &ctx.flow.flow.value(arg, *call, crate::facts::flow::Stop::At(stops)).alternatives {
                    origin_locals(ctx, stops, &v.origin, out, seen);
                }
            }
        }
        crate::facts::flow::Origin::New { at, .. } => {
            if !seen.insert(*at) { return; }
            let Some(StatementKind::Assign(a)) = ctx.body[at.block].statements.get(at.statement_index).map(|s| &s.kind) else { return };
            match &a.1 {
                Rvalue::Aggregate(_, ops) => {
                    for op in ops {
                        let Some(p) = op.place() else { continue };
                        for v in &ctx.flow.flow.value(p, *at, crate::facts::flow::Stop::At(stops)).alternatives {
                            origin_locals(ctx, stops, &v.origin, out, seen);
                        }
                    }
                }
                Rvalue::Cast(_, op, _) | Rvalue::Repeat(op, _) => {
                    if let Some(p) = op.place() {
                        for v in &ctx.flow.flow.value(p, *at, crate::facts::flow::Stop::At(stops)).alternatives {
                            origin_locals(ctx, stops, &v.origin, out, seen);
                        }
                    }
                }
                _ => {}
            }
        }
        _ => {}
    }
}

/// nfix1 (F3): whether the signature makes the caller keep the loan a
/// reference parameter (`param`) holds while it uses the function's result:
/// some region of the return type that the parameter's own region outlives,
/// in borrowck's solved region relations (the signature's lifetimes, its
/// `where` bounds and implied bounds). True where that can't be told (no
/// reference parameter, a region that isn't a variable).
fn caller_loan_tied_to_result<'tcx>(bwf: &BodyWithBorrowckFacts<'tcx>, param: Option<Local>) -> bool {
    use rustc_middle::ty::{GenericArgKind, RegionKind, TyKind};
    let decls = &bwf.body.local_decls;
    let Some(param) = param.filter(|p| p.index() < decls.len()) else { return true };
    let TyKind::Ref(region, ..) = decls[param].ty.kind() else { return true };
    let RegionKind::ReVar(param_region) = region.kind() else { return true };
    let mut output = decls[RETURN_PLACE].ty.walk().filter_map(|g| match g.kind() {
        GenericArgKind::Lifetime(r) => Some(r),
        _ => None,
    }).peekable();
    if output.peek().is_none() { return false; }
    output.any(|r| match r.kind() {
        RegionKind::ReVar(out) => bwf.region_inference_context.eval_outlives(param_region, out),
        // ('static or an unnamed region: as before, kept.)
        _ => true,
    })
}

/// sp4 (C2033): `local` is written by exactly one store (a statement
/// assigning it or a part of it, or a call returning into it), which no
/// path reaches twice (its block is in no cycle), and it isn't a
/// parameter: it never holds an earlier value.
pub(in crate::facts) fn stored_once(body: &Body<'_>, local: rustc_middle::mir::Local) -> bool {
    use rustc_middle::mir::{StatementKind, TerminatorKind};
    if local.index() <= body.arg_count { return false; }
    let mut sites = Vec::new();
    for (bb, data) in body.basic_blocks.iter_enumerated() {
        for st in &data.statements {
            if let StatementKind::Assign(a) = &st.kind { if a.0.local == local { sites.push(bb); } }
        }
        if let TerminatorKind::Call { destination, .. } = &data.terminator().kind { if destination.local == local { sites.push(bb); } }
    }
    let [site] = sites[..] else { return false };
    let mut seen = BTreeSet::new();
    let mut work: Vec<_> = body.basic_blocks[site].terminator().successors().collect();
    while let Some(b) = work.pop() {
        if b == site { return false; }
        if seen.insert(b) { work.extend(body.basic_blocks[b].terminator().successors()); }
    }
    // (Nor one written through a reference: a `&mut` borrow of it.)
    !body.basic_blocks.iter().flat_map(|d| &d.statements).any(|st| matches!(&st.kind,
        StatementKind::Assign(a) if matches!(&a.1, rustc_middle::mir::Rvalue::Ref(_, rustc_middle::mir::BorrowKind::Mut { .. }, p)
            | rustc_middle::mir::Rvalue::RawPtr(_, p) if p.local == local)))
}

/// txfix25 C083: D2's region holder of this end. Its single lifetime is
/// why a loan ends here only where the end is at that holder's last use, a
/// read of it on this row; where the loan ends later, at uses of copies of
/// the reference (`let y = x; … x = y; let k = x;` then `println!("{k}
/// {y}")`) or of a reborrow through it, those keep it, not the holder.
fn region_holder_here<'a>(ctx: &'a ResolveCtx<'_, '_>, reason: &EndReason) -> Option<&'a PlaceId> {
    ctx.info.region_holder.as_ref()
        .filter(|place| *reason != EndReason::LoanEnds || read_on_row(ctx.tcx, ctx.body, place.local, ctx.row))
}

/// txfix25 C083: MIR reads `local` (a use that isn't a store into it,
/// its drop or its storage marker) at a location on source row `row`.
fn read_on_row<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, local: rustc_middle::mir::Local, row: usize) -> bool {
    struct Reads<'b, 'tcx> { tcx: TyCtxt<'tcx>, body: &'b Body<'tcx>, local: rustc_middle::mir::Local, row: usize, found: bool }
    impl<'tcx> Visitor<'tcx> for Reads<'_, 'tcx> {
        fn visit_local(&mut self, local: rustc_middle::mir::Local, context: PlaceContext, at: Location) {
            if local != self.local || self.found || !context.is_use() || context.is_place_assignment()
                || matches!(context, PlaceContext::MutatingUse(MutatingUseContext::Drop)) { return; }
            if self.tcx.row_of(self.body.source_info(at).span.source_callsite()).0 == self.row { self.found = true; }
        }
    }
    let mut reads = Reads { tcx, body, local, row, found: false };
    reads.visit_body(body);
    reads.found
}

/// REL.C3's reasons for one end (`EndWhy`): D2's region holder when
/// borrowck keeps the loan for one, the call the loan was passed to, and
/// each holder the facts prove (live here, or proven to hold the loan) by
/// its last read, or by its store when nothing reads it, and any other
/// holder the facts name by its last read.
#[expect(clippy::too_many_arguments, reason = "the resolved end's parts")]
fn end_why<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, ev: &Ev, row: usize, reason: &EndReason,
    holders: &[EndHolder], region: Option<&str>, call: Option<&str>, operator: Option<String>, borrowed: Option<Place<'tcx>>) -> Vec<EndWhy> {
    let at = ev.occurrence.at;
    // (fubatch1 item 1: a holder given another value through a reference
    // keeps the loan by its lifetime: D2's region, where the facts name
    // no region holder.)
    let rewritten = holders.iter().find(|h| h.rewritten)
        .map(|h| h.place.name.split(['.', '[']).next().unwrap_or(&h.place.name).to_owned());
    let mut why: Vec<EndWhy> = region.map(str::to_owned).or(rewritten).map(EndWhy::Region).into_iter().collect();
    let has_region = !why.is_empty();
    why.extend(call.map(|c| EndWhy::CallReturns(c.to_owned(), operator)));
    // (On a `for` loop's `None` edge, the iterator that holds the loan has
    // run out: that is why its use ends, after its last read.)
    let exhausted = ev.occurrence.successor.is_some_and(|to| crate::facts::iterator_exhaustion(tcx, body, to).is_some());
    // (txfix6 item 1: a holder's last read is the borrow's last use only
    // where no other place the borrow flowed into reads it later on the
    // path, `EndHolder::superseded`: its last use would be false.)
    // (A holder given another value, `rewritten`, keeps the loan by its
    // lifetime, the Region reason above: it doesn't use this borrow.)
    for h in holders.iter().filter(|h| !h.rewritten && (h.live || h.proven || h.last_use.is_some() || h.unused_store)) {
        // (D61: the `for` loop's iterator ends its loan by running out of
        // items. That sentence says why, so no "last used at" follows it.)
        if exhausted && h.place.name == "<iterator>" { why.push(EndWhy::Exhausted(h.place.clone())); continue; }
        match h.last_use {
            None if h.unused_store && *reason == EndReason::LoanEnds => why.push(EndWhy::Unused(h.place.clone())),
            Some(line) if line != row && h.superseded => if *reason == EndReason::LoanEnds { why.push(EndWhy::Held(h.place.clone())); },
            // When NLL kept the loan alive via a region holder's single lifetime
            // (`EndWhy::Region`), the borrow did not end after an earlier holder's
            // last use on an earlier line; still name who originally held it.
            Some(line) if has_region && line != row => if *reason == EndReason::LoanEnds { why.push(EndWhy::Held(h.place.clone())); },
            Some(line) if !h.live && !h.proven => why.push(EndWhy::Named(h.place.clone(), line)),
            Some(line) if line == row => why.push(EndWhy::LastUse(h.place.clone(), line)),
            Some(_) if h.last_use_runtime_only && h.proven && !h.live => why.push(EndWhy::Dead(h.place.clone())),
            Some(_) if h.last_use_runtime_only => {}
            Some(line) => why.push(EndWhy::LastUsedAt(h.place.clone(), line)),
            // (The loan ends on the edge right after the store that gives
            // the holder its reference: nothing reads it there.)
            None if *reason == EndReason::LoanEnds
                && ev.occurrence.successor == Some(at.successor_within_block())
                && body[at.block].statements.get(at.statement_index).is_some_and(|st|
                    matches!(&st.kind, StatementKind::Assign(a) if h.place.matches(tcx, a.0))) =>
                // (The data behind the holder itself, `*r` or `*p.r`: its
                // place followed by a dereference.)
                why.push(if borrowed.is_some_and(|p| p.local.index() == h.place.local && {
                    let projection = PlaceId::new(tcx, p).projection;
                    projection.len() > h.place.projection.len() && projection.starts_with(&h.place.projection)
                        && projection[h.place.projection.len()] == crate::facts::schema::EndProjection::Deref
                }) {
                    EndWhy::Overwritten(h.place.clone())
                } else if h.stores_loan || !h.held_before && h.place.projection.is_empty() {
                    EndWhy::Unused(h.place.clone())
                } else if h.held_before {
                    EndWhy::Replaced(h.place.clone())
                } else {
                    // (An earlier store already replaced the reference that
                    // held it, `h.r = &t` after `h = Holder { r: &s }`: the
                    // loan lasted on in h's one lifetime until h's last use,
                    // this store.)
                    EndWhy::Region(h.place.name.split(['.', '[']).next().unwrap_or(&h.place.name).to_owned())
                }),
            // (No single earlier read reaches this end; the holder that
            // provably held the loan is dead here.)
            None if h.proven && !h.live => {
                why.push(EndWhy::Dead(h.place.clone()));
                if let Some(tuple) = tuple_in_use(body, at, h) { why.push(EndWhy::TupleWhole(h.place.clone(), tuple, true)); }
            }
            None => {}
        }
    }
    why
}

/// hfix1 C1/C2: the borrow checker's own last use of the loan before this
/// end (`NllUses::nearest_uses`: walking back from the end to the issue,
/// the first use by a named variable the loan flows into, on each path).
/// A reason that names another holder's or another line's use ("ended
/// after copy.0's last use at L21" where rustc counts `read(copy.1)` on
/// L22 as copy's use, or after a's last use where b, which holds the same
/// loan, uses it later) is false: it is replaced by the use rustc counts,
/// where every path agrees on one, and otherwise dropped (say less). A
/// field holder whose variable is used later through another part gets
/// the reason why (`TupleWhole`): NLL tracks the variable as a whole.
fn nll_last_uses<'tcx>(ctx: &ResolveCtx<'_, 'tcx>, end_holders: &[EndHolder], why: Vec<EndWhy>) -> Vec<EndWhy> {
    let claims = |w: &EndWhy| matches!(w, EndWhy::LastUse(..) | EndWhy::LastUsedAt(..) | EndWhy::Named(..));
    if !why.iter().any(claims) { return why; }
    let named = &ctx.facts.bindings.locals;
    let line = |at: Location| ctx.tcx.row_of(ctx.body.source_info(at).span.source_callsite()).0;
    let nll = crate::facts::nll_uses::NllUses::new(ctx.bwf);
    let firsts: BTreeSet<(Local, usize)> = match nll.as_ref().filter(|n| n.issue(ctx.loan).is_some()) {
        Some(nll) => {
            let holders: BTreeSet<Local> = nll.holders(ctx.loan).into_iter().filter(|l| named.contains_key(l)).collect();
            if holders.is_empty() { return why; }
            // A later read of a replacement aggregate can be nearer
            // than the last read of the reference copied out of it.
            // A reaching definition on the end edge identifies the
            // live copy even when the two reads share a statement.
            let proven: BTreeSet<_> = end_holders.iter().filter(|h| h.proven && h.live && h.last_at.is_some())
                .map(|h| Local::from_usize(h.place.local)).filter(|l| holders.contains(l)).collect();
            let Some(mut first) = nll.nearest_uses(ctx.body, ctx.loan, ctx.at, &holders) else { return why };
            if !proven.is_empty() && first.iter().any(|(local, at)| {
                if proven.contains(local) { return false; }
                let mut fields = ctx.info.direct_holders.iter().filter(|p| p.local == *local && !p.projection.is_empty()).peekable();
                fields.peek().is_some() && fields.all(|p| ctx.info.issue.zip(mir_place(ctx.tcx, ctx.body, p))
                    .is_some_and(|(issue, slot)| ctx.flow.flow.never_carries(slot, *at, issue, crate::facts::flow::Stop::Contents)))
            }) {
                if let Some(live) = nll.nearest_uses(ctx.body, ctx.loan, ctx.at, &proven) { first = live; }
            }
            first.iter().map(|(l, at)| (*l, line(*at))).collect()
        }
        // (A loan borrowck doesn't track, a shared reborrow `&*r`, has no
        // facts of its own; its holder's region is live while the holder's
        // variable is used, as for any loan: a field holder's claim is
        // checked against the variable's last read, any part of it.)
        None => {
            let mut firsts = BTreeSet::new();
            for w in &why {
                let (EndWhy::LastUse(h, _) | EndWhy::LastUsedAt(h, _) | EndWhy::Named(h, _)) = w else { continue };
                if h.projection.is_empty() || h.projection.contains(&crate::facts::schema::EndProjection::Deref) { return why; }
                let whole = EndPlace { local: h.local, projection: Vec::new(), name: String::new(), phrase: None };
                let Some(read) = last_read(ctx.tcx, ctx.body, &whole, ctx.at, ctx.runs, ctx.info.issue, false) else { return why };
                firsts.insert((Local::from_usize(h.local), line(read)));
            }
            firsts
        }
    };
    let holds = |w: &EndWhy| match w {
        EndWhy::LastUse(h, l) | EndWhy::LastUsedAt(h, l) | EndWhy::Named(h, l) => firsts.contains(&(Local::from_usize(h.local), *l)),
        _ => true,
    };
    if why.iter().all(holds) { return why; }
    let dropped: Vec<EndPlace> = why.iter().filter(|w| !holds(w)).filter_map(|w| match w {
        EndWhy::LastUse(h, _) | EndWhy::LastUsedAt(h, _) | EndWhy::Named(h, _) => Some(h.clone()),
        _ => None,
    }).collect();
    let mut out: Vec<EndWhy> = why.into_iter().filter(holds).collect();
    // (The holders whose claim is dropped did hold the loan, by rustc's
    // facts: "hold held this borrow" stays.)
    if let Some(nll) = nll.as_ref().filter(|n| n.issue(ctx.loan).is_some()) {
        let flows = nll.holders(ctx.loan);
        for h in &dropped {
            if flows.contains(&Local::from_usize(h.local)) && !out.iter().any(|w| matches!(w, EndWhy::Held(p) if p == h)) {
                out.push(EndWhy::Held(h.clone()));
            }
        }
    }
    let [(local, at_line)] = firsts.iter().copied().collect::<Vec<_>>()[..] else { return out };
    let Some(name) = named.get(&local).cloned() else { return out };
    // (Not a use that isn't its last: `r.push('?')` before `r = loop {
    // break rp; .. }` ties rp's loan to r's one lifetime, and r is used
    // after this end.)
    if nll.as_ref().is_some_and(|n| ctx.ev.occurrence.successor.is_some_and(|to| !n.next_uses(ctx.body, to, local).is_empty())) { return out; }
    let stated = out.iter().any(|w| match w {
        EndWhy::LastUse(h, _) | EndWhy::LastUsedAt(h, _) | EndWhy::Named(h, _) => h.local == local.index(),
        // (D2's region holder: "kept it borrowed until b's last use".)
        EndWhy::Region(r) => *r == name,
        _ => false,
    });
    if !stated {
        let place = EndPlace { local: local.index(), projection: Vec::new(), name: name.clone(), phrase: None };
        out.push(if at_line == ctx.row { EndWhy::LastUse(place, at_line) } else { EndWhy::LastUsedAt(place, at_line) });
    }
    for h in dropped.iter().filter(|h| h.local == local.index() && !h.projection.is_empty()
        && !h.projection.contains(&crate::facts::schema::EndProjection::Deref)) {
        if !out.iter().any(|w| matches!(w, EndWhy::TupleWhole(p, _, _) if p == h)) {
            let tuple = matches!(ctx.body.local_decls[local].ty.kind(), rustc_middle::ty::TyKind::Tuple(_));
            out.push(EndWhy::TupleWhole(h.clone(), name.clone(), tuple));
        }
    }
    out
}

/// hfix1 C3: a loan of the data behind a reference `*r` that the borrow
/// checker kills because `r` is given another reference or goes out of
/// scope (`old = &mut *r; r = next;`), while the reborrow's holder, which
/// rustc's facts say the loan flows into, still uses it after the end:
/// "its holder old doesn't use it again" would be false. The reason is the
/// kill (`EndWhy::Killed`).
fn nll_killed<'tcx>(ctx: &ResolveCtx<'_, 'tcx>, holders: &[EndHolder], why: Vec<EndWhy>) -> Vec<EndWhy> {
    let Some(borrowed) = ctx.borrowed else { return why };
    let Some(deref) = borrowed.projection.iter().position(|e| matches!(e, rustc_middle::mir::ProjectionElem::Deref)) else { return why };
    if deref != 0 { return why; }
    let r = borrowed.local;
    let Some(r_name) = ctx.facts.bindings.locals.get(&r) else { return why };
    let Some(to) = ctx.ev.occurrence.successor else { return why };
    // (The statement that kills it: on the end's edge.)
    let binding = || EndPlace { local: r.index(), projection: Vec::new(), name: r_name.clone(), phrase: None };
    let kill = |at: Location| match &ctx.body[at.block].statements.get(at.statement_index)?.kind {
        StatementKind::StorageDead(l) if *l == r => Some((binding(), true)),
        // For a reborrow of **slot the write to *slot kills the loan
        // through that reference, just as assigning r kills one of *r.
        StatementKind::Assign(a) if a.0.local == r && borrowed.projection.starts_with(a.0.projection)
            && matches!(borrowed.projection.get(a.0.projection.len()), Some(rustc_middle::mir::ProjectionElem::Deref)) => {
            let through = if a.0.projection.is_empty() { binding() } else {
                let (name, _) = resolved_place_label(ctx.tcx, ctx.body, ctx.facts, a.0)?;
                EndPlace::new(ctx.tcx, a.0, name)
            };
            Some((through, false))
        }
        _ => None,
    };
    let Some((through, scope)) = kill(ctx.at).or_else(|| kill(to)) else { return why };
    let Some(nll) = crate::facts::nll_uses::NllUses::new(ctx.bwf) else { return why };
    if nll.issue(ctx.loan).is_none() { return why; }
    let flows = nll.holders(ctx.loan);
    let mut out = why;
    for h in holders.iter().filter(|h| h.place.local != r.index() && h.place.projection.is_empty()) {
        let local = Local::from_usize(h.place.local);
        let dead = out.iter().any(|w| matches!(w, EndWhy::Dead(p) if *p == h.place));
        if !(dead || h.live) || !flows.contains(&local) { continue; }
        if nll.next_uses(ctx.body, to, local).is_empty() { continue; }
        out.retain(|w| !matches!(w, EndWhy::Dead(p) if *p == h.place));
        out.push(EndWhy::Killed(through.clone(), h.place.clone(), scope));
    }
    out
}

/// fubatch2 item 2 (`EndWhy::TupleWhole`): the tuple variable `h` is a
/// field of, by its name, where the statement or terminator at `at` uses
/// that variable (another of its parts: `h` itself has no read here).
/// NLL computes liveness per local, so a loan in one field lasts while
/// any part of the tuple is still used.
fn tuple_in_use<'tcx>(body: &Body<'tcx>, at: Location, h: &EndHolder) -> Option<String> {
    let local = Local::from_usize(h.place.local);
    if local.index() >= body.local_decls.len() || !matches!(h.place.projection.first(), Some(crate::facts::schema::EndProjection::Field(_))) { return None; }
    if !matches!(body.local_decls[local].ty.kind(), rustc_middle::ty::TyKind::Tuple(_)) { return None; }
    struct Uses { local: Local, found: bool }
    impl<'tcx> Visitor<'tcx> for Uses {
        fn visit_local(&mut self, l: Local, ctx: PlaceContext, _: Location) {
            if l == self.local && ctx.is_use() { self.found = true; }
        }
    }
    // (A read the code makes: an assignment's value, a write through a
    // reference the tuple holds, a call's arguments, a test. Not the
    // tuple's own store, `let t = (r, 1);`, nor its `let`'s FakeRead: an
    // unread tuple keeps nothing.)
    let mut uses = Uses { local, found: false };
    let data = &body[at.block];
    let through = |p: &Place<'tcx>| p.local == local && p.projection.iter().any(|e| matches!(e, rustc_middle::mir::ProjectionElem::Deref));
    match data.statements.get(at.statement_index).map(|st| &st.kind) {
        Some(StatementKind::Assign(a)) => {
            uses.visit_rvalue(&a.1, at);
            uses.found |= through(&a.0);
        }
        Some(_) => {}
        None => match &data.terminator().kind {
            TerminatorKind::Call { func, args, destination, .. } => {
                uses.visit_operand(func, at);
                for arg in args.iter() { uses.visit_operand(&arg.node, at); }
                uses.found |= through(destination);
            }
            TerminatorKind::Drop { .. } => {}
            _ => uses.visit_terminator(data.terminator(), at),
        },
    }
    let name = h.place.name.split(['.', '[']).next().unwrap_or(&h.place.name);
    (uses.found && !name.is_empty() && !name.starts_with('<')).then(|| name.to_owned())
}
