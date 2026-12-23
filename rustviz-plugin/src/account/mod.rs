//! The texts of a page: one ordered account per path, every text a slice of it.
//! `RV3_ACCOUNT_OUT=FILE` writes each mark's text, its claims as data, and what
//! no sentence could be made for, with the reason.
//!
//! A text is made in this order:
//! `page`: joins the drawing's marks to rustc's events and asks for each text.
//! `make`: the makers, one for each sentence of the closed list (docs in `claim`).
//! `ways`: on which of the ways through a mark it holds: the words in front,
//! made here only. Also: a question about the graph, with the paths it holds on.
//! `claim`: a sentence as a value, and the one place that words it.
//!
//! What they ask:
//! `say`: the parts of a sentence about a borrow or a state of a line.
//! `lent`: the borrow itself, as rustc has it: the only value a sentence with
//! "borrow" can be made from.
//! `loans`: which calls get a borrow, and who has it when they are over.
//! `keepers`: who keeps a loan alive, and until when, from the borrow checker.
//! `points`: what a reference points to, from the MIR.
//! `paths`: which test an event depends on, and how that test is named.
//! `place`: an exact place, and the one function that names it.
//! `index`: what the questions look up, once per function.
//!
//! What comes after:
//! `meets`: dots at which only the line changes. `rest`: a line's text has to
//! say what the line shows. `scope`: what is left out. `shared`: marks on one
//! spot. `names`: a variable's name. `notes`: what a page says of itself.
use crate::facts::{SourceArm, BodyFacts, Ev, PlaceId, State};
use rustc_index::bit_set::DenseBitSet;
use rustc_middle::mir::{BasicBlock, Body, Location};
use rustc_middle::ty::TyCtxt;
use std::collections::BTreeMap;

mod make;
mod claim;
mod page;
mod index;
mod keepers;
mod loans;
mod lent;
mod meets;
mod names;
pub(crate) mod notes;
mod paths;
mod place;
mod points;
mod rest;
mod say;
mod scope;
mod shared;
mod ways;
pub(crate) use page::write;
pub(crate) use page::{texts, Texts};

pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_ACCOUNT").is_some_and(|v| v == "1")
}

/// Whether to say on stderr why a line has its text.
fn why() -> bool {
    static ASKED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| std::env::var_os("RV3_ACCOUNT_WHY").is_some())
}

/// One thing that happens, with its place in the graph.
pub(crate) struct Event<'a> {
    pub ev: &'a Ev,
    pub row: usize,
    pub order: (usize, usize, u8),
}

/// Answers that don't change, worked out once per body.
#[derive(Default)]
struct Memo {
    next: std::cell::OnceCell<Vec<Vec<BasicBlock>>>,
    backs: std::cell::OnceCell<Vec<(BasicBlock, BasicBlock)>>,
    /// The blocks that can come behind each; and before a loop's next pass.
    reach: std::cell::OnceCell<[Vec<DenseBitSet<BasicBlock>>; 2]>,
    steps: std::cell::RefCell<BTreeMap<(Location, Option<Location>), Vec<paths::Step>>>,
    keepers: std::cell::RefCell<BTreeMap<(usize, ways::Spot, bool), std::collections::BTreeSet<rustc_middle::mir::Local>>>,
    content: std::cell::RefCell<BTreeMap<(PlaceId, ways::Spot, usize), Option<ways::Told<ways::Content>>>>,
    lent: std::cell::RefCell<BTreeMap<(Vec<ways::Span>, ways::Spot, usize), Option<ways::Told<bool>>>>,
    pieces: std::cell::OnceCell<index::Pieces>,
    /// The edges that say how a test came out.
    outcomes: std::cell::OnceCell<Vec<(BasicBlock, BasicBlock, SourceArm)>>,
    /// Per place, what fills and empties it.
    does: std::cell::RefCell<BTreeMap<PlaceId, std::rc::Rc<ways::Contents>>>,
    /// Per variable, those whose references can come into it, and the others.
    slices: std::cell::OnceCell<points::Flows>,
    /// Per variable, how each of its columns is called.
    told: std::cell::RefCell<BTreeMap<rustc_middle::mir::Local, BTreeMap<String, String>>>,
    /// Per loan, who keeps it first, and whether a loop does.
    keeper: std::cell::RefCell<BTreeMap<usize, Option<PlaceId>>>,
    looped: std::cell::RefCell<BTreeMap<usize, bool>>,
    /// Whether a variable is read again from here on.
    again: std::cell::RefCell<BTreeMap<(rustc_middle::mir::Local, ways::Spot), bool>>,
    /// Per loan and straight piece, who keeps it last there; and per loan and
    /// end (with its row), who keeps it then.
    along: std::cell::RefCell<BTreeMap<(usize, usize), std::rc::Rc<Option<std::collections::BTreeSet<rustc_middle::mir::Local>>>>>,
    last: std::cell::RefCell<BTreeMap<(usize, Location, usize), Option<std::collections::BTreeSet<rustc_middle::mir::Local>>>>,
    /// Every place that needs a `mut`.
    needs: std::cell::OnceCell<Vec<names::Need>>,
    /// Each variable with the rows its name can be meant on, and that name.
    scopes: std::cell::OnceCell<Vec<(rustc_middle::mir::Local, usize, usize, String)>>,
}

/// One function's account.
pub(crate) struct Account<'a, 'tcx> {
    pub tcx: TyCtxt<'tcx>,
    pub body: &'a Body<'tcx>,
    pub facts: &'a BodyFacts,
    /// Source row -> the line number the page prints.
    pub printed: BTreeMap<usize, usize>,
    points: BTreeMap<usize, Vec<Location>>,
    index: index::Index<'a>,
    /// The binding in the source that each user variable comes from.
    pub declared: BTreeMap<rustc_middle::mir::Local, rustc_hir::HirId>,
    pub events: Vec<Event<'a>>,
    /// Statements left out because their path has no short name.
    pub unnamed: std::cell::Cell<usize>,
    /// Questions with too many different paths: the mark stays silent.
    pub gave_up: std::cell::Cell<usize>,
    /// What is left of each value, as the drawing asks it.
    left: crate::facts::left::Left<'a, 'tcx>,
    moves: &'a rustc_mir_dataflow::move_paths::MoveData<'tcx>,
    alive: Option<keepers::Alive<'a>>,
    /// Every borrow rustc checks. (Only `lent` reads it: no other way to a sentence with "borrow".)
    borrows: &'a rustc_borrowck::consumers::BorrowSet<'tcx>,
    touched: std::cell::RefCell<BTreeMap<rustc_middle::mir::Local, (Vec<Location>, Vec<ways::Spot>)>>,
    /// Where the lines go on that start at the mark a text is made for: the ways through it.
    through: std::cell::RefCell<Vec<ways::Spot>>,
    memo: Memo,
    kept: std::cell::RefCell<BTreeMap<(usize, ways::Spot), std::collections::BTreeSet<rustc_middle::mir::Local>>>,
}

impl<'a, 'tcx> Account<'a, 'tcx> {
    pub fn new(tcx: TyCtxt<'tcx>, raw: &'a rustc_borrowck::consumers::BodyWithBorrowckFacts<'tcx>, facts: &'a BodyFacts, moves: &'a rustc_mir_dataflow::move_paths::MoveData<'tcx>, printed: BTreeMap<usize, usize>) -> Self {
        let body = &raw.body;
        #[expect(clippy::disallowed_methods, reason = "sorted by its place in the source")]
        let mut bindings: Vec<_> = facts.bindings.declarations.iter().map(|(id, l)| (id.local_id.as_u32(), *id, *l)).collect();
        bindings.sort_by_key(|b| b.0);
        // (Of two bindings with one variable the first counts.)
        let declared = bindings.into_iter().rev().map(|(_, id, l)| (l, id)).collect();
        let mut a = Self { tcx, body, facts, printed, declared, moves, points: Default::default(), index: Default::default(), events: vec![], unnamed: Default::default(), gave_up: Default::default(), left: crate::facts::left::Left::new(tcx, body, moves, &|b| crate::facts::graph::executable(body, b)), alive: keepers::Alive::new(raw), borrows: &raw.borrow_set, touched: Default::default(), kept: Default::default(), through: Default::default(), memo: Default::default() };
        for row in &facts.rows {
            for ev in &row.facts {
                // What unwinding does isn't told; what never runs has its own sentence.
                if ev.drop_route == crate::facts::DropRoute::Unwind || facts.dead_blocks.contains(&ev.occurrence.at.block) { continue; }
                let mut order = ev.order;
                // A two-phase borrow counts from the call on, after the arguments.
                if let crate::facts::Fact::Borrow { loan, .. } = ev.fact {
                    if let Some(at) = facts.activation_sites.get(&loan) {
                        let place = |b| body.basic_blocks.reverse_postorder().iter().position(|x| *x == b).unwrap_or(0);
                        if at.block == ev.occurrence.at.block { order.1 = order.1.max(at.statement_index); }
                        else { order.0 += place(at.block).saturating_sub(place(ev.occurrence.at.block)); order.1 = at.statement_index; }
                    }
                }
                a.events.push(Event { ev, row: row.line, order });
            }
        }
        a.events.sort_by_key(|e| (e.row, e.order));
        a.points = a.row_points();
        a.index = a.index();
        a
    }

    /// The state at a point of the graph, if the fact layer sampled it.
    pub fn state_at(&self, at: crate::facts::SegmentPoint) -> Option<&'a State> {
        self.facts.row_plan_points.get(&at).or_else(|| self.facts.segment_points.get(&at))
    }

    pub fn line(&self, row: usize) -> Option<usize> { self.printed.get(&row).copied() }

    /// The type of a place, through fields, variants, elements and references.
    pub fn ty(&self, p: &PlaceId) -> Option<rustc_middle::ty::Ty<'tcx>> {
        use crate::facts::EndProjection as P;
        use rustc_middle::ty::TyKind;
        let mut ty = self.tcx.erase_and_anonymize_regions(self.body.local_decls.get(p.local)?.ty);
        let mut variant = None;
        for step in &p.projection {
            ty = match (step, ty.kind()) {
                (P::Downcast(v), _) => { variant = Some(*v); continue; }
                (P::Deref, _) => ty.builtin_deref(true)?,
                (P::Field(f), TyKind::Tuple(fields)) => *fields.get(*f)?,
                (P::Field(f), TyKind::Closure(_, args)) => *args.as_closure().upvar_tys().get(*f)?,
                (P::Field(f), TyKind::Adt(d, args)) => {
                    let v = rustc_abi::VariantIdx::from_usize(variant.unwrap_or(0));
                    crate::facts::type_parts::field_ty(self.tcx, self.body, d.variants().get(v)?.fields.iter().nth(*f)?, args)
                }
                (P::Index(_) | P::ConstantIndex { .. }, _) => ty.builtin_index()?,
                (P::Subslice { .. }, _) => ty,
                (P::OpaqueCast(t) | P::UnwrapUnsafeBinder(t), _) => crate::portable::opened(self.tcx, t)?,
                _ => return None,
            };
            variant = None;
        }
        Some(self.tcx.erase_and_anonymize_regions(ty))
    }
}
