//! Release semantics, resolved once at the fact's actual CFG occurrence.
//! Display rows and intervals never prove that a holder is alive.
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
    Returned,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct EndHolder {
    pub place: EndPlace,
    /// The value generation(s), and the actual reads that prove provenance.
    pub proofs: Vec<HolderEndProof>,
    pub live: bool,
    pub last_use: Option<usize>,
    #[serde(skip)]
    pub last_at: Option<Location>,
    pub proven: bool,
    /// A store gives the holder a new value later on this mark (`best =
    /// match … { _ => best }`), maybe the same reference again.
    pub reassigned_here: bool,
    pub before: CellRef,
    pub after: CellRef,
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub(crate) enum EndEndpoint {
    Holder(EndPlace),
    LenderOnly,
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
    pub borrowed: Option<TransientPlace>,
    /// None means no exact successor cell; it does not mean unrestricted.
    pub remaining: Option<Vec<crate::facts::schema::Lent>>,
    pub continuing: Vec<EndPlace>,
    /// A restriction reached after this edge, separated by a permitted gap.
    pub later_continuing: Vec<EndPlace>,
    pub region_holder: Option<String>,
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
    pub leg: String,
    pub folded: bool,
    pub qualify_path: bool,
    pub order: (usize, usize, u8),
}

/// Reverse CFG search, stopping at the first actual use or value definition
/// on each path. Report a line only if all paths agree on the same MIR read.
/// A sibling arm cannot supply a read merely because it shares a source row.
fn last_read<'tcx>(tcx: TyCtxt<'tcx>, body: &Body<'tcx>, slot: &EndPlace, at: Location, runs: &BTreeSet<rustc_middle::mir::BasicBlock>) -> Option<Location> {
    struct Read<'a, 'tcx> { tcx: TyCtxt<'tcx>, slot: &'a EndPlace, read: bool, defined: bool }
    impl<'tcx> Visitor<'tcx> for Read<'_, 'tcx> {
        fn visit_place(&mut self, p: &Place<'tcx>, context: PlaceContext, _: Location) {
            if p.local.index() != self.slot.local { return; }
            // Root liveness is sufficient for whole holders; for projected
            // holders only an equal/ancestor field read is evidence.
            let path = TransientPlace::new(self.tcx, *p);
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
                self.read = true;
            }
        }
    }
    let mut work = vec![at];
    let mut seen = BTreeSet::new();
    let mut reads = BTreeSet::new();
    while let Some(at) = work.pop() {
        if !seen.insert(at) { continue; }
        let data = &body[at.block];
        let mut visit = Read { tcx, slot, read: false, defined: false };
        if let Some(statement) = data.statements.get(at.statement_index) {
            if !matches!(&statement.kind, StatementKind::FakeRead(_) | StatementKind::PlaceMention(_)) {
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
            let path = TransientPlace::new(self.tcx, *p);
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

#[expect(clippy::too_many_arguments, reason = "exact end resolution shares the model's compiler context")]
pub(super) fn resolve<'tcx>(
    tcx: TyCtxt<'tcx>, body: &Body<'tcx>, bwf: &BodyWithBorrowckFacts<'tcx>, facts: &BodyFacts,
    table: &StateTable, function: FunctionStart, ev: &Ev, sample: usize, row: usize,
    live: &mut Liveness<'_, 'tcx>, runs: &BTreeSet<rustc_middle::mir::BasicBlock>,
    sample_of: &BTreeMap<SegmentPoint, Vec<usize>>,
    later_continuing: &[EndPlace],
    flow: &ModelFlow<'_, 'tcx>,
) -> Option<EndOccurrence> {
    let loan = match ev.fact { Fact::BorrowEnd { loan, .. } | Fact::HoldEnd { loan, .. } => loan, _ => return None };
    let info = facts.loans.iter().find(|l| l.loan == loan)?;
    let at = ev.occurrence.at;
    let before = SegmentPoint::Before(at);
    let after = effect_point(ev.occurrence);
    let lender = release_lender(tcx, body, bwf, facts, info, at);
    let remaining = match &lender {
        Some(Lender::Column(name) | Lender::Deref(name)) => {
            let col = RowPlanColumn { name, local: info.lender_local, locals: None, synthetic: None };
            table.row_plan_cell(function, col, after).map(|obs| match obs.cell {
                Ok(c) => c.lent.clone(),
                Err(c) => c.lent.clone(),
            })
        }
        _ => None,
    };
    let mut candidates = ev.end_places.clone();
    if let Some(slot) = &ev.caller_slot {
        if !candidates.contains(slot) { candidates.push(slot.clone()); }
    }
    if let Some(receiver) = stored_receiver(body, facts, loan, ev.occurrence) {
        if !candidates.contains(receiver) { candidates.push(receiver.clone()); }
    }
    // The fact's own holder, as a whole binding that holds the loan in its
    // own storage, not through a dereference: a MIR store installed the
    // loan's reference in it (`LoanInfo::holder_stores`: `k` for `let k =
    // [a, b, c]`, which holds b's reborrow in an element no end place
    // names), or a value that isn't a reference carries it from a call's
    // result (`v1_iter = v1.iter()`). A reference holding it only through
    // what it points to (`*z = &c`) is not its holder.
    if let Fact::BorrowEnd { holder, .. } | Fact::HoldEnd { holder, .. } = &ev.fact {
        if let Some(column) = column_of(facts, holder) {
            let locals: Vec<Local> = facts.bindings.locals.iter().filter(|(_, name)| **name == column).map(|(l, _)| *l).collect();
            if let [local] = locals[..] {
                let stored = info.holder_stores.iter().any(|store| store.place.local == local.index()
                    && !store.place.projection.contains(&crate::facts::EndProjection::Deref));
                let ty = body.local_decls[local].ty;
                let carried = !ty.is_ref() && !ty.is_raw_ptr() && info.holders.contains(&column);
                if (stored || carried) && !candidates.iter().any(|c| c.local == local.index()) {
                    candidates.push(EndPlace { local: local.index(), projection: Vec::new(), name: column });
                }
            }
        }
    }
    // A MIR location sampled on the end's own mark: its row, on a leg
    // that isn't a sibling arm of the end's.
    let samples = &facts.legs.samples;
    let ending: BTreeSet<_> = facts.rows.iter().flat_map(|r| &r.facts)
        .filter(|e| e.occurrence == ev.occurrence)
        .filter_map(|e| match e.fact { Fact::BorrowEnd { loan, .. } => Some(loan), _ => None }).collect();
    let borrowed = borrowed_place(tcx, body, bwf, info);
    let ending_issues: BTreeSet<_> = facts.loans.iter().filter(|l| ending.contains(&l.loan)
        && l.kind == info.kind && borrowed_place(tcx, body, bwf, l) == borrowed)
        .filter_map(|l| l.issue).collect();
    let on_mark = |at: Location| [SegmentPoint::After(at), SegmentPoint::Before(at)].iter()
        .filter_map(|point| sample_of.get(point)).flatten().any(|&s| samples[s].row == row
            && !samples[s].leg.iter().any(|arm| samples[sample].leg.iter()
                .any(|other| arm.branch == other.branch && arm.index != other.index)));
    let holders: Vec<_> = candidates.into_iter().map(|place| {
        let local = Local::from_usize(place.local);
        let col = RowPlanColumn { name: &place.name, local: Some(local), locals: None, synthetic: None };
        let installed = stored_receiver(body, facts, loan, ev.occurrence) == Some(&place)
            || body[at.block].statements.get(at.statement_index).is_some_and(|st|
                matches!(&st.kind, StatementKind::Assign(a) if place.matches(tcx, a.0)))
                && table.row_plan_cell(function, col, SegmentPoint::After(at)).is_some_and(|obs|
                    Drawn::of(obs.cell).holds.contains(&loan));
        let before = if installed { SegmentPoint::After(at) } else { before };
        let input = table.row_plan_cell(function, col, before);
        let has_value = input.is_some_and(|o| matches!(Drawn::of(o.cell).init, "own" | "partly"));
        let last = last_read(tcx, body, &place, at, runs);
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
                && place.projection.starts_with(&TransientPlace::new(tcx, p).projection))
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
            .is_some_and(|store| on_mark(store));
        let overwritten = !installed && reassigned_here;
        let used_on_edge = last == Some(at) || read_after || dropped_here || read_on_mark || overwritten;
        let available = release_holder(facts, &place).is_some() && (installed || has_value
            && used_on_edge);
        let proofs: Vec<_> = ev.holder_proofs.iter().filter(|p| p.slot == place).cloned().collect();
        // Alternative borrow occurrences can establish the same holder /
        // lender relationship (both arms assign `q = &p`). Prove that
        // relationship with the shared flow service over every reaching
        // value, never with one earlier read on just one incoming path.
        let same_lender = available && mir_place(tcx, body, &TransientPlace { local, projection: place.projection.clone() })
            .zip(borrowed).is_some_and(|(slot, borrowed)| {
                let values = flow.flow.value(slot, at, crate::facts::flow::Stop::Contents);
                values.complete().is_some_and(|values| !values.is_empty() && values.iter().all(|v| {
                    matches!(&v.origin, crate::facts::flow::Origin::Borrow { at: issued, mutable, referent }
                        if matches!(info.kind, "mut" | "shared") && *mutable == (info.kind == "mut")
                            && (ending_issues.contains(issued) || v.through.iter().any(|at| ending_issues.contains(at)))
                            && matches!(&**referent, crate::facts::flow::Origin::Place(p) if *p == borrowed))
                }))
            });
        let proven = ev.wording_end_places.contains(&place) || proofs.iter().any(|p| !p.retains && p.input == at)
            || same_lender;
        let last_at = last.filter(|_| !read_after);
        let last_use = last_at.map(|at| tcx.sess.source_map().lookup_char_pos(body.source_info(at).span.source_callsite().lo()).line);
        EndHolder { place, proofs, live: available, last_use, last_at, proven, reassigned_here,
            before: CellRef::Point(before), after: CellRef::Point(after) }
    }).collect();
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
    let returned = facts.returned_reference_loans.get(&at).is_some_and(|ls| ls.contains(&loan))
        || at == body.terminator_loc(at.block) && matches!(body[at.block].terminator().kind, TerminatorKind::Return)
            && facts.returned_operand_loans.contains(&loan);
    // A caller's loan lives in a region the signature gives the body: it
    // outlives every point of the body, so where the parameter (or what
    // carries the loan) stops using it, the caller's value stays
    // borrowed. That is the holder stopping, not the loan ending.
    let caller_loan = info.source == "caller";
    let reason = if returned { EndReason::Returned } else if matches!(ev.fact, Fact::BorrowEnd { .. }) && !caller_loan && later_continuing.is_empty() { EndReason::LoanEnds } else {
        let forwarded = body[at.block].statements.get(at.statement_index).and_then(|st| {
            let StatementKind::Assign(a) = &st.kind else { return None };
            let source = match &a.1 {
                Rvalue::Use(Operand::Move(p) | Operand::Copy(p)) | Rvalue::Ref(_, _, p) => *p,
                _ => return None,
            };
            let source_path = TransientPlace::new(tcx, source);
            let from_holder = ev.end_places.iter().any(|p| p.local == source.local.index()
                && source_path.projection.starts_with(&p.projection));
            if a.0.local == RETURN_PLACE && from_holder { return Some(EndReason::Returned); }
            if !ev.end_places.iter().any(|p| p.matches(tcx, source)) { return None; }
            let (name, _) = resolved_place_label(tcx, body, facts, a.0)?;
            Some(EndReason::ForwardedTo(vec![EndPlace::new(tcx, a.0, name)]))
        });
        forwarded.unwrap_or(EndReason::HolderStopsUsing)
    };
    let call_return = if at == body.terminator_loc(at.block) {
        match &body[at.block].terminator().kind {
            TerminatorKind::Call { func, fn_span, target: Some(target), .. }
                if ev.occurrence.successor == Some(target.start_location()) => callee_name(tcx, func, *fn_span),
            _ => None,
        }
    } else { None };
    let conditional = ev.occurrence.successor.is_some() && at == body.terminator_loc(at.block)
        && matches!(body[at.block].terminator().kind, TerminatorKind::SwitchInt { .. });
    let mut lent_columns: Vec<String> = Vec::new();
    if matches!(ev.fact, Fact::BorrowEnd { .. }) {
        let borrowed = borrowed_place(tcx, body, bwf, info).and_then(|place| column_of_place(tcx, facts, place));
        for column in borrowed.into_iter().chain(info.columns.iter().cloned()) {
            if !lent_columns.contains(&column) { lent_columns.push(column); }
        }
    }
    Some(EndOccurrence { loan, occurrence: ev.occurrence, reason, hold_end: matches!(ev.fact, Fact::HoldEnd { .. }), kind: crate::facts::semantics::LoanKind::from_fact(info.kind), holders, endpoint, lender,
        borrowed: borrowed_place(tcx, body, bwf, info).map(|p| TransientPlace::new(tcx, p)),
        remaining, continuing: ev.continuing_places.clone(), later_continuing: later_continuing.to_vec(), region_holder: info.region_holder.clone(),
        fieldless: ev.fieldless_operand.clone(), call_return,
        qualify_path: facts.legs.samples.iter().any(|other| other.row == row
            && facts.legs.samples[sample].leg.iter().any(|arm|
                other.leg.iter().any(|sibling| arm.branch == sibling.branch && arm.index != sibling.index))),
        continuing_iterator: ev.continuing_iterator.is_some(), lent_columns, columns: Vec::new(), conditional,
        sample, row, leg: String::new(), folded: false, order: ev.order })
}
