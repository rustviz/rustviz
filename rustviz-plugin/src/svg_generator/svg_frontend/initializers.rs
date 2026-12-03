//! D1: stores into a binding that run inside its own `let` initializer.
//!
//! MIR can write an arm's, a `break`'s or a block tail's value straight
//! into the binding's local (`let s = match n { 0 => String::from("a"), … }`
//! assigns `s` in each arm). The Rust binding is not in scope until the
//! initializer finishes (E0425 inside it), so marks on those rows describe
//! the value being produced, not the binding. Identities come from rustc:
//! the HIR declaration of the MIR local, its `let`'s initializer expression,
//! and the MIR statements that write that local inside the initializer's
//! span. No source text is read.

use std::collections::{BTreeMap, BTreeSet};

use rustc_hir::{ExprKind, MatchSource, Node};
use rustc_middle::mir::{Body, Local, Location, StatementKind, TerminatorKind};
use rustc_middle::ty::TyCtxt;

use rustc_utils::BodyExt;

use crate::facts::BodyFacts;

/// What finishes an initializer, and so when the binding receives its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Finish { Join, Loop, Block, Let }

impl Finish {
    pub(crate) fn when(self) -> &'static str {
        match self {
            Finish::Join => "after the branches join",
            Finish::Loop => "when the loop ends",
            Finish::Block => "when the block ends",
            Finish::Let => "when its initializer finishes",
        }
    }
}

/// Which written construct produces the value a store inside the
/// initializer installs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Producer { Branch, Break, Block, Value }

impl Producer {
    pub(crate) fn subject(self) -> &'static str {
        match self {
            Producer::Branch => "This branch's value",
            Producer::Break => "The `break` value",
            Producer::Block => "The block's value",
            Producer::Value => "This value",
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Initializer {
    /// The source rows of the initializer expression, first and last.
    pub rows: (usize, usize),
    pub finish: Finish,
    /// The MIR statements that write the binding's local inside the
    /// initializer's span, with their source row and producer.
    pub sites: BTreeMap<Location, (usize, Producer)>,
}

impl Initializer {
    /// A row the binding is not yet in scope on (its last row is where
    /// the `let` finishes).
    pub(crate) fn contains_row(&self, row: usize) -> bool {
        self.rows.0 <= row && row < self.rows.1
    }

    /// The store whose value a mark on `row` describes: the latest one
    /// inside the initializer at or above the row.
    pub(crate) fn producer_at(&self, row: usize) -> Option<Producer> {
        if !self.contains_row(row) { return None; }
        self.sites.values().filter(|(r, _)| *r <= row).max_by_key(|(r, _)| *r).map(|(_, p)| *p)
    }
}

fn written_local(body: &Body<'_>, at: Location) -> Option<Local> {
    let data = &body.basic_blocks[at.block];
    match data.statements.get(at.statement_index) {
        Some(stmt) => match &stmt.kind {
            StatementKind::Assign(a) => Some(a.0.local),
            _ => None,
        },
        None => match &data.terminator().kind {
            TerminatorKind::Call { destination, .. } => Some(destination.local),
            _ => None,
        },
    }
}

/// Every user binding whose `let` initializer contains a store into it.
pub(crate) fn collect<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, facts: &BodyFacts) -> BTreeMap<Local, Initializer> {
    let sm = tcx.sess.source_map();
    let line = |span: rustc_span::Span| sm.lookup_char_pos(span.lo()).line;
    let mut declarations: BTreeMap<Local, rustc_hir::HirId> = BTreeMap::new();
    #[expect(clippy::iter_over_hash_type, reason = "the declaration map is inverted into a sorted map keyed by MIR local")]
    for (&id, &local) in &facts.bindings.declarations { declarations.insert(local, id); }
    let mut writes: BTreeMap<Local, Vec<Location>> = BTreeMap::new();
    for (block, data) in body.basic_blocks.iter_enumerated() {
        if data.is_cleanup { continue; }
        for statement_index in 0..=data.statements.len() {
            let at = Location { block, statement_index };
            if let Some(local) = written_local(body, at).filter(|l| declarations.contains_key(l)) {
                writes.entry(local).or_default().push(at);
            }
        }
    }
    let mut out = BTreeMap::new();
    for (local, hir) in declarations {
        let Some(stores) = writes.get(&local) else { continue };
        let Some(init) = tcx.hir_parent_iter(hir).find_map(|(_, node)| match node {
            Node::LetStmt(stmt) => {
                let mut binds = false;
                stmt.pat.each_binding(|_, id, _, _| binds |= id == hir);
                Some(stmt.init.filter(|_| binds))
            }
            Node::Item(_) | Node::Param(_) => Some(None),
            _ => None,
        }).flatten() else { continue };
        let span = init.span.source_callsite();
        let finish = match init.kind {
            ExprKind::If(..) | ExprKind::Match(_, _, MatchSource::Normal) => Finish::Join,
            ExprKind::Loop(..) => Finish::Loop,
            ExprKind::Block(..) => Finish::Block,
            _ => Finish::Let,
        };
        let mut sites = BTreeMap::new();
        for &at in stores {
            let effect = body.source_info(at).span.source_callsite();
            if !span.contains(effect) || span.source_equal(effect) { continue; }
            // (The innermost construct between the store and the
            // initializer: an arm, a `break`, or else the initializer's own.)
            let mut prev = body.location_to_hir_id(at);
            let mut producer = None;
            for (id, node) in std::iter::once((prev, tcx.hir_node(prev))).chain(tcx.hir_parent_iter(prev)) {
                producer = match node {
                    // (A `break` written, not the one a `?` in a `try`
                    // block desugars to.)
                    Node::Expr(e) if matches!(e.kind, ExprKind::Break(..)) && e.span.desugaring_kind().is_none() => Some(Producer::Break),
                    // (A written `match`'s arm, not a desugared one: a `for`
                    // loop's or a `?`'s.)
                    Node::Arm(_) if matches!(tcx.parent_hir_node(id),
                        Node::Expr(rustc_hir::Expr { kind: ExprKind::Match(_, _, MatchSource::Normal), .. })) => Some(Producer::Branch),
                    Node::Expr(e) if matches!(e.kind, ExprKind::If(cond, ..) if cond.hir_id != prev) => Some(Producer::Branch),
                    _ => None,
                };
                if producer.is_some() || id == init.hir_id { break; }
                prev = id;
            }
            let producer = producer.unwrap_or(match finish {
                Finish::Join => Producer::Branch,
                Finish::Loop => Producer::Break,
                Finish::Block => Producer::Block,
                Finish::Let => Producer::Value,
            });
            sites.insert(at, (line(effect), producer));
        }
        if sites.is_empty() { continue; }
        out.insert(local, Initializer { rows: (line(span), sm.lookup_char_pos(span.hi()).line), finish, sites });
    }
    out
}

/// The initializer of one of `locals` that contains `row`.
pub(crate) fn unbound_at<'a>(map: &'a BTreeMap<Local, Initializer>, locals: &BTreeSet<Local>, row: usize) -> Option<&'a Initializer> {
    locals.iter().filter_map(|l| map.get(l)).find(|i| i.contains_row(row) && i.producer_at(row).is_some())
}

