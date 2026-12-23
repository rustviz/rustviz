//! Compiler reads and writes used by production monitors and their test clients.
use super::*;
use rustc_middle::mir::{
    self,
    visit::{PlaceContext, Visitor},
    StatementKind as St, TerminatorKind as Term,
};
use std::collections::BTreeMap;
#[derive(Default)]
pub(crate) struct Access {
    pub(super) span: Option<rustc_span::Span>,
    pub(super) aggregate: bool,
    pub(super) from_move: Option<Local>,
    pub(super) moved: BTreeSet<Local>,
    pub(super) partial: BTreeSet<Local>,
    pub(super) storage_dead: Option<Local>,
    pub(super) dropped: Option<Local>,
    pub(super) replacement: bool,
    pub(super) temporary: bool,
    pub(super) returns: bool,
    pub(super) stores: BTreeSet<(Local, Vec<usize>)>,
    pub(super) fields: BTreeSet<(Local, Vec<usize>)>,
    pub(super) call: bool,
    pub(super) reads: BTreeSet<Local>,
    pub(super) write: Option<Local>,
    pub(super) outputs: BTreeSet<Local>,
    pub(super) dead: Option<Local>,
    pub(super) address: Option<Local>,
}
pub(crate) type Accesses = BTreeMap<Location, Access>;
impl<'tcx> Visitor<'tcx> for Access {
    fn visit_place(&mut self, p: &mir::Place<'tcx>, cx: PlaceContext, at: Location) {
        if matches!(cx, PlaceContext::MutatingUse(mir::visit::MutatingUseContext::AsmOutput)) {
            self.outputs.extend(p.as_local());
        }
        if matches!(cx, PlaceContext::NonMutatingUse(mir::visit::NonMutatingUseContext::Move)) {
            if let Some(local) = p.as_local() {
                self.moved.insert(local);
            } else if !p.is_indirect() {
                self.partial.insert(p.local);
            }
        }
        if cx.is_use() && !cx.is_drop() {
            let fields: Option<Vec<_>> = p
                .projection
                .iter()
                .map(|e| match e {
                    mir::ProjectionElem::Field(f, _) => Some(f.index()),
                    _ => None,
                })
                .collect();
            if let Some(path) = fields {
                let set = if cx.is_place_assignment() { &mut self.stores } else { &mut self.fields };
                set.insert((p.local, path));
            }
        }
        self.super_place(p, cx, at)
    }
    fn visit_local(&mut self, l: Local, cx: PlaceContext, _: Location) {
        if cx.is_use() && !cx.is_place_assignment() && !cx.is_drop() {
            self.reads.insert(l);
        }
    }
}
pub(crate) fn accesses(body: &mir::Body<'_>) -> Accesses {
    let mut map = Accesses::new();
    for (bb, b) in body.basic_blocks.iter_enumerated() {
        for (i, s) in b.statements.iter().enumerate() {
            let at = Location { block: bb, statement_index: i };
            let e = map.entry(at).or_default();
            e.span = Some(s.source_info.span);
            match &s.kind {
                // A mention requires the reference to be live, even
                // though the wildcard does not read the pointee.
                St::PlaceMention(p) => {
                    e.reads.insert(p.local);
                    e.visit_statement(s, at);
                }
                St::Assign(a) => {
                    e.visit_statement(s, at);
                    e.write = a.0.as_local();
                    e.aggregate = matches!(a.1, mir::Rvalue::Aggregate(..));
                    if let mir::Rvalue::Use(mir::Operand::Move(p)) = &a.1 {
                        e.from_move = p.as_local();
                    }
                    if let mir::Rvalue::Ref(_, _, p) = a.1 {
                        e.address = p.as_local();
                        e.temporary = e
                            .write
                            .is_some_and(|l| l.index() > body.arg_count && !body.local_decls[l].is_user_variable());
                    }
                }
                St::StorageDead(l) => {
                    e.dead = Some(*l);
                    e.storage_dead = Some(*l);
                }
                St::StorageLive(l) => e.dead = Some(*l),
                St::SetDiscriminant { place, .. } => e.dead = place.as_local(),
                St::Intrinsic(_) => e.visit_statement(s, at),
                _ => {}
            }
        }
        let at = body.terminator_loc(bb);
        let e = map.entry(at).or_default();
        e.span = Some(b.terminator().source_info.span);
        e.visit_terminator(b.terminator(), at);
        if let Term::Drop { place, target, .. } = b.terminator().kind {
            e.dropped = place.as_local();
            // Only the successful drop edge goes directly to the new store.
            e.replacement = e.dropped.is_some()
                && body[target]
                    .statements
                    .first()
                    .is_some_and(|st| matches!(&st.kind, St::Assign(pair) if pair.0 == place));
        }
        e.returns = matches!(b.terminator().kind, Term::Return | Term::TailCall { .. });
        e.call = matches!(b.terminator().kind, Term::InlineAsm { .. });
        if let Term::Call { destination, .. } = b.terminator().kind {
            e.call = true;
            e.write = destination.as_local()
        }
    }
    map
}
