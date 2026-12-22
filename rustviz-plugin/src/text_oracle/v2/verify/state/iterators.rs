//! A user value can stay initialized after the last use of the loan
//! it depends on. To say that *using* it would conflict, replay the
//! borrow-checker input with just that use added. A dead origin or a
//! familiar iterator type alone is not a conflict.
use super::*;
use crate::row_space::RowOf;
use polonius_engine::{Algorithm, Output};
use rustc_borrowck::consumers::BorrowIndex;

mod carriers;
mod conflicts;
mod continuations;
mod crossings;
mod exits;
mod expressions;
mod inputs;
mod invalidation;
mod latches;
mod outcomes;
mod parts;
mod reassigned;
mod refused;
mod selections;
pub(in crate::text_oracle::v2) use carriers::TrackedHolder;
pub(in crate::text_oracle::v2) use selections::NextPair;

#[derive(Clone)]
pub(in crate::text_oracle::v2) enum Action {
    Call(String),
    ThroughReference(String),
    OtherClosure,
    Borrow { mutable: bool },
    Read(Option<String>),
    Move,
    Assign(Option<String>),
    ScopeEnd,
}

pub(in crate::text_oracle::v2) struct Conflict {
    at: Location,
    pub source: Named,
    pub alternative: Option<Named>,
    pub conditional: bool,
    pub short_name: Option<String>,
    pub reassigned: bool,
    pub mutable: bool,
    pub closure: bool,
    pub action: Action,
    pub row: usize,
    /// A `match` or `if` with another path beside the action: its last
    /// row and its keyword. Only from there on is every use refused.
    pub past: Option<(usize, &'static str)>,
    /// A path to the refused use avoids the loan altogether.
    pub maybe: bool,
}

impl<'tcx> State<'_, 'tcx> {
    pub(in super::super) fn iterator_holders(
        &mut self,
        c: &Compiler<'_, 'tcx>,
        proofs: &mut [Proven],
        nodes: &[roxmltree::Node<'_, '_>],
    ) {
        c.completed_loops(proofs);
        c.for_operands(proofs);
        c.expression_inputs(proofs);
        c.item_parts(proofs);
        c.explicit_outcomes(proofs);
        c.identify_next_pairs(proofs);
        c.shared_iterator_exits(proofs);
        self.track_holders(c, proofs, nodes);
        let (Some(input), Some(table)) = (&c.bwf.input_facts, &c.bwf.location_table) else {
            return;
        };
        if input.loan_invalidated_at.is_empty() {
            return;
        }
        // Skip values without a use-origin before walking invalidations.
        // A later use of such a value cannot add a live loan to the replay.
        let Some(origins) = self.use_origins.as_ref() else {
            return;
        };
        let mut candidates = Vec::new();
        for (index, p) in proofs.iter().enumerate() {
            let place = match p.fact() {
                Fact::Access {
                    access: Access::Initialized | Access::StoredValue | Access::FieldOfReference { .. },
                    place, iterator: false, gap: None, ..
                } => place,
                Fact::Caption{label:captions::Label::Holding{place,ty,arm:None,..}}
                    if place.id.projection.is_empty() && ty=="Vec"
                        && c.mir.local_decls[place.id.local].ty.ty_adt_def().is_some_and(|d|
                            c.tcx.is_diagnostic_item(rustc_span::sym::Vec,d.did())) => place,
                _ => continue,
            };
            let local = place.id.local;
            // The borrow checker adds use-liveness for the root local
            // even when a named field is read. The stroke must already
            // be proven for that exact projection of this binding.
            if place.id.projection.iter().all(|op| matches!(op,
                crate::facts::EndProjection::Field(_) | crate::facts::EndProjection::Deref))
                && !origins[local.index()].is_empty()
                && (!c.shadowed.contains(&local)
                    || nodes.get(p.node).is_some_and(|&n| c.distinct_holder(place,n).is_some()))
                && c.mir.local_decls[local].is_user_variable()
            {
                candidates.push((index, local));
            }
        }
        // A reference's own line says only that it holds one.
        let references = proofs.iter().enumerate().filter_map(|(index, p)| match p.fact() {
            Fact::Access { access: Access::ReferenceSlot, place, .. }
                if place.id.projection.is_empty() && !c.shadowed.contains(&place.id.local)
                    && !origins[place.id.local.index()].is_empty()
                    && c.mir.local_decls[place.id.local].is_user_variable() => Some((index, place.id.local)),
            _ => None,
        }).collect::<Vec<_>>();
        if candidates.is_empty() && references.is_empty() {
            return;
        }

        // The subset graph is only a negative filter. Keep the points
        // and kills in the full, location-sensitive replay below.
        let mut subsets = BTreeMap::<_, Vec<_>>::new();
        for &(from, to, _) in &input.subset_base {
            subsets.entry(from).or_default().push(to);
        }
        let borrow_set = c.bwf.borrow_set.location_map();
        let mut cuts = None;
        let mut replays = BTreeMap::new();
        let mut ends = Vec::new();
        let mut choices = BTreeMap::<(usize, Location), Vec<invalidation::PrintLoan>>::new();
        for &(invalidated, token) in &input.loan_invalidated_at {
            let at = table.to_location(invalidated);
            if table.start_index(at) != invalidated
                || !c.reachable.contains(&at)
                || c.mir[at.block].is_cleanup
            {
                continue;
            }
            let Some((&issue, loan)) = borrow_set.get_index(token.index()) else {
                continue;
            };
            let borrowed = loan.borrowed_place();
            if issue == at
                || (c.shadowed.contains(&borrowed.local) && borrowed.projection.is_empty())
                || !c.names.contains_key(&borrowed.local)
                || !borrowed.projection.iter().all(|p| matches!(p,
                    ProjectionElem::Deref | ProjectionElem::Field(..)))
                || !matches!(loan.kind(), BorrowKind::Shared | BorrowKind::Mut { .. })
                || self.in_scope(token.index(), at, false)
            {
                continue;
            }
            let Some(source) = c.named(borrowed) else {
                continue;
            };
            let known = c.conflicting_action(at, borrowed)
                    .and_then(|(event, after, action)| {
                        let span = c.mir.source_info(event).span;
                        (!span.from_expansion()).then_some((event, after, action, span))
                    })
                    .or_else(|| c.print_conflict(at, borrowed))
                    .or_else(|| c.printed_element_conflict(at, borrowed))
                    .or_else(|| c.projected_conflict(at, borrowed))
                    .or_else(|| c.shared_argument_conflict(at, borrowed))
                    .or_else(|| c.assertion_conflict(at, borrowed))
                    .or_else(|| {
                        // A closure can borrow through an &mut, while
                        // printing takes a shared borrow of the &mut
                        // itself. Require the actual upvar slot.
                        let base=Place::from(borrowed.local);
                        if borrowed.projection.as_slice()!=[ProjectionElem::Deref]
                            || c.category(base.ty(c.mir,c.tcx).ty)!=Category::MutRef
                            || c.captured_borrow(token.index(), &source)?.1!=LoanKind::Mutable
                        {return None}
                        let (event,after,Action::Call(name),span)=c.print_conflict(at,base)? else{return None};
                        Some((event,after,Action::ThroughReference(name),span))
                    });
            let known = known.filter(|&(_, after, _, span)| {
                !span.is_dummy() && !span.from_expansion() && c.run(at, after).is_some()
            });
            // The shapes below want to know the written action. The replay
            // for whole lines only needs what the statement does.
            let named = known.is_some();
            let Some((event, after, action, span)) = known.or_else(|| {
                let (action, span) = c.plain_action(at, borrowed.local)?;
                Some((at, at, action, span))
            }) else {
                continue;
            };
            let line=if matches!(action,Action::OtherClosure){
                // Capture starts at the opening pipes. The body can
                // extend over many rows, or never be called at all.
                c.tcx.row_of(span)
            }else{c.tcx.end_row_of(span)};
            let Some(&(row, _)) = c.rows.get(&line.0) else {
                continue;
            };
            let Some(&(region, _, _)) = input.loan_issued_at.iter().find(|&&(r, k, p)| {
                k == token && p == table.mid_index(issue) && r.as_u32() == loan.region().as_u32()
            }) else {
                continue;
            };
            let mut possible = BTreeSet::new();
            let mut todo = vec![region];
            while let Some(origin) = todo.pop() {
                if possible.insert(origin.as_u32()) {
                    todo.extend(subsets.get(&origin).into_iter().flatten().copied());
                }
            }
            if !c.shadowed.contains(&borrowed.local)
                && !matches!(action, Action::ThroughReference(_) | Action::OtherClosure)
            {
                ends.push(refused::Ended {
                    token, at, action: action.clone(), row,
                    source: source.clone(), origins: possible.clone(),
                });
            }
            if !named {
                continue;
            }
            for &(index, local) in &candidates {
                if !self.use_origins.as_ref().is_some_and(|origins| {
                    origins[local.index()].iter().any(|o| possible.contains(o))
                }) {
                    continue;
                }
                let p = &mut proofs[index];
                let Some(defs) = c.definitions.get(&local) else {
                    continue;
                };
                let Some(node) = nodes.get(p.node) else {
                    continue;
                };
                let line = |key| node.attribute(key)?.parse::<usize>().ok();
                let (Some(lo), Some(hi)) = (line("data-rv-line"), line("data-rv-line-end")) else {
                    continue;
                };
                if lo >= hi || row >= hi {
                    continue;
                }
                let dom = c.mir.basic_blocks.dominators();
                // Two same-spelled bindings need either the resolved
                // column and declaration, or a closure capture linked
                // to the exact projected move at the conflict.
                let crossing = row >= lo && node.attribute("data-rv-kind")==Some("line");
                let held=matches!(p.fact(),Fact::Caption{..});
                if held && !(crossing && row>lo && defs.len()>1 && issue.dominates(at,dom)
                    && matches!(&action,Action::Call(name) if matches!(name.as_str(),"print!"|"println!"|"eprint!"|"eprintln!")))
                {continue}
                let short_name = if c.shadowed.contains(&local) {
                    let Fact::Access{ place, .. }=p.fact() else { continue };
                    let Some(name)=c.distinct_holder(place,*node) else { continue };
                    if !crossing || !matches!(&action,Action::Call(_)) || defs.len()!=1 {continue}
                    Some(name)
                } else {None};
                if c.shadowed.contains(&borrowed.local) && !(crossing
                    && matches!(action,Action::Move)
                    && matches!(c.mir.local_decls[local].ty.kind(),ty::Closure(..))
                    && matches!(borrowed.projection.as_slice(),[ProjectionElem::Field(..)])
                    && matches!(c.capture_slot(issue,&source.id,LoanKind::Mutable),
                        Some((_,slot)) if defs.as_slice()==[slot]))
                {continue}
                // An immutable enum constructed on disjoint arms can have
                // multiple definitions without any reassignment. Require
                // the exact, exhaustive merge under this stroke.
                let joined_arms = defs.len() > 1
                    && c.joined_holder(local, issue, defs, at, &p.domain.witness);
                let alternate = !issue.dominates(at, dom)
                    || matches!(defs.as_slice(), &[one] if c.run(issue, one).is_none());
                // A call may print both possible lenders after a
                // conditional assignment. The location where the call
                // borrows each lender is distinct. Replay each use
                // independently and join only at this exact call.
                if alternate && !issue.dominates(at,dom) && row>=lo
                    && c.mir.local_decls[local].mutability.is_mut()
                    && matches!(loan.kind(),BorrowKind::Mut{..})
                    && source.id.projection.is_empty()
                    && node.attribute("data-rv-kind")==Some("line")
                    && matches!(&action,Action::Call(name) if name=="println!" || name=="print!" || name=="eprintln!" || name=="eprint!")
                    && c.carries(issue,at,&[])
                    && Self::sampling_points(c,&p.domain.witness).is_some_and(|(run,_)|
                        [at,event,after].iter().all(|q|run.contains(q)))
                {
                    if let Some(def)=c.assignment_reaching_call(issue,defs,at) {
                        if let Some(origin)=*replays.entry((local,token,at,after))
                            .or_insert_with(||c.conflicting_use(local,token,at,after)) {
                            choices.entry((index,event)).or_default().push(invalidation::PrintLoan {
                                at, after, issue, def, source:source.clone(), token:token.index(),
                                origin, action:action.clone(), row
                            });
                        }
                    }
                    continue
                }
                let mut reassigned = defs.len() > 1 && !alternate && !joined_arms;
                // A mutable container may have acquired its references
                // conditionally, by reassignment or on earlier iterations.
                // A single construction cannot explain the use. Verify it
                // at the conflicting move AND on the call's return edge.
                let carried = if matches!(action, Action::Move)
                    && c.mir.local_decls[local].mutability.is_mut()
                    && row >= lo && node.attribute("data-rv-kind")==Some("line")
                    && matches!(p.fact(),Fact::Access {place,..} if place.id.projection.is_empty())
                {
                    c.holder_after_drop(local, token, issue, at, after, borrowed, &p.domain.witness)
                } else {None};
                let via_reference = match action {
                    Action::ThroughReference(_) => Some(LoanKind::Mutable),
                    Action::OtherClosure => Some(LoanKind::Unique),
                    _ => None,
                };
                if let Some(mode)=via_reference {
                    if !matches!(c.mir.local_decls[local].ty.kind(),ty::Closure(..))
                        || !matches!(c.capture_slot(issue,&source.id,mode),
                            Some((_,slot)) if defs.as_slice()==[slot])
                        || c.category(c.mir.local_decls[borrowed.local].ty)!=Category::MutRef
                    {continue}
                }
                let mut conditional=false;
                let mut via=None;
                if let Some((_,_,again))=carried {
                    reassigned = again;
                } else if !joined_arms {
                    // For a reassigned binding only name the old value on
                    // the crossing itself, and require its exact reaching
                    // definition on the same straight-line visit.
                    let def = match defs.as_slice() {
                        _ if alternate && crossing && short_name.is_some() => {
                            let Some(def) = c.assignment_reaching_call(issue,defs,at) else {continue};
                            if issue.dominates(at,dom) || !def.dominates(at,dom) {continue}
                            conditional=true;
                            via=Some(def);
                            def
                        }
                        _ if alternate && crossing && matches!(action,Action::Call(_)) &&
                            matches!(loan.kind(),BorrowKind::Shared) && defs.len()==2 &&
                            c.mir.local_decls[local].mutability.is_mut() => {
                            let Some(def) = c.maybe_stored(local,issue,defs,at) else {continue};
                            conditional=true;
                            via=Some(def);
                            def
                        }
                        &[one] if alternate && crossing && one.dominates(issue,dom)
                            && matches!(loan.kind(),BorrowKind::Mut{..}) => {
                            let Some(push)=c.pushed_loan(local,issue,defs,at) else{continue};
                            via=Some(push);
                            one
                        }
                        _ if alternate => {
                            let Some(def) = c.alternate_holder(local, issue, defs, at) else {
                                continue;
                            };
                            def
                        }
                        &[one] => one,
                        many => {
                            if let Some((_, def)) = many.iter().filter_map(|&d| Some((c.run(d, at)?, d))).min() {
                                def
                            } else if crossing && matches!(action,Action::Call(_))
                                && matches!(loan.kind(),BorrowKind::Shared) {
                                let Some(def)=c.reaches_arm(issue,many,at) else{continue};
                                via=Some(def);
                                def
                            } else {continue}
                        }
                    };
                    if (reassigned && (row < lo || c.run(issue, def).is_none()))
                        || (!alternate && !def.dominates(at, dom))
                    {
                        continue;
                    }
                }
                // Keep the first conflict, even if rustc lists a later one first.
                if p.execution
                    .holder_conflict
                    .as_ref()
                    .is_some_and(|old| !at.dominates(old.at, dom))
                {
                    continue;
                }
                let sample = if held {
                    // A Holding caption proves the interval independently
                    // of the Access walker. Its witness is a definition,
                    // not a span. Bind the invalidation to a single visit
                    // from the preceding visible cut to the call return.
                    let cuts=cuts.get_or_insert_with(||Self::visible_cuts(c,c.rows));
                    let Some(before)=cuts.get(&(row-1)) else {continue};
                    if before.is_empty() || !before.iter().all(|&q|c.run(q,at).is_some()) {continue}
                    Self::sampling_points(c,&MarkWitness::DrawnSpan {
                        from:Cut::Before(at), to:vec![Cut::Before(after)],
                        avoid:vec![], arms:vec![]
                    })
                } else {
                    Self::sampling_points(c,&p.domain.witness)
                };
                let Some((run, span)) = sample else {
                    continue;
                };
                let mut replay = |q| {
                    *replays
                        .entry((local, token, at, q))
                        .or_insert_with(|| c.conflicting_use(local, token, at, q))
                };
                let mut joined = None;
                if row >= lo {
                    if !(run.contains(&event) && run.contains(&after)) {
                        continue;
                    }
                } else {
                    // Text order alone does not show that the same
                    // value reaches the later piece. At a join replay
                    // the use at every non-dominated visible cut too.
                    // An arm-local glyph can use a fallback union of
                    // cuts from other arms. A single dominated cut at
                    // the merge cannot authorize an earlier sibling.
                    if node.attribute("data-rv-kind") == Some("branch_line")
                        && !run.iter().all(|&q| after.dominates(q, dom))
                    {
                        continue;
                    }
                    let cuts = cuts.get_or_insert_with(|| Self::visible_cuts(c, c.rows));
                    let mut visible = cuts
                        .range(lo..hi)
                        .flat_map(|(_, points)| points)
                        .filter(|q| run.contains(q))
                        .peekable();
                    if visible.peek().is_none()
                        || !visible.all(|&q| {
                            if after.dominates(q, dom) {
                                return true;
                            }
                            if span.cyclic
                                || (defs.len() != 1 && !joined_arms)
                                || !c.carries(after, q, defs)
                            {
                                return false;
                            }
                            let Some(origin) = replay(q) else {
                                return false;
                            };
                            joined = Some((q, origin));
                            true
                        })
                    {
                        continue;
                    }
                }
                if let Some(now) = replay(after) {
                    let (sample, origin) = joined.unwrap_or((after, now));
                    if let Some(saved)=via {
                        p.evidence.push_str(&format!("; bw{} held by {local:?} via {saved:?}, conditional={conditional}",token.index()));
                    }
                    if let Some((target, through, _))=carried {
                        p.evidence.push_str(&format!(
                            "; use of {local:?} after drop at {target:?} also keeps bw{} live via origin {through}",
                            token.index()
                        ));
                    }
                    p.evidence.push_str(&format!(
                        "; use of {local:?} at {sample:?} keeps bw{} from {issue:?} in origin {origin} at {at:?}, conflicting with {event:?}",
                        token.index()
                    ));
                } else if carried.is_none() && reassigned && row>=lo && joined.is_none() {
                    let Some((origin,def,last))=c.reassigned_conflict(local,token,at,after) else{continue};
                    p.evidence.push_str(&format!(
                        "; bw{} issued at {issue:?} outlives origin {origin} of {local:?}, reassigned at {def:?} and still used at {last:?}. NLL extends this loan to the conflicting {at:?} for a use at {after:?}",
                        token.index()
                    ));
                } else {continue}
                let source=if via_reference.is_some(){
                    let Some(reference)=c.named(Place::from(borrowed.local)) else{continue};
                    reference
                }else{source.clone()};
                p.execution.holder_conflict = Some(Box::new(Conflict {
                    source,
                    alternative: None,
                    conditional,
                    short_name,
                    reassigned,
                    mutable: matches!(loan.kind(), BorrowKind::Mut { .. }),
                    closure: matches!(c.mir.local_decls[local].ty.kind(), ty::Closure(..)),
                    at,
                    action: action.clone(),
                    row,
                    past: None,
                    maybe: false,
                }));
            }
        }
        for ((index,event),loans) in choices {
            c.printed_lenders(&mut proofs[index],event,&loans);
        }
        candidates.extend(references);
        self.refused_lines(c, proofs, nodes, &candidates, ends);
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Match the actual invalidation, not a nearby call on the same row.
    // An implicit Deref/DerefMut may precede the written receiver borrow.
    fn conflicting_action(
        &self,
        at: Location,
        borrowed: Place<'tcx>,
    ) -> Option<(Location, Location, Action)> {
        if let Some((dst, rv)) = self.assignment(at) {
            if let Some(field) = self.conflicting_part(borrowed, *dst) {
                return Some((at, at.successor_within_block(), Action::Assign(field)));
            }
            if matches!(rv,Rvalue::Use(Operand::Move(from)) if *from==borrowed) {
                return Some((at, at.successor_within_block(), Action::Move));
            }
            if let Some(a) = self.operand_conflict(rv, borrowed) {
                if let Rvalue::BinaryOp(_, operands) = rv {
                    if let Operand::Copy(place) = operands.0 {
                        if let Some(field) = self.conflicting_part(borrowed, place) {
                            if let Some(write) = self.compound_write(at, place) {
                                return Some((
                                    write,
                                    write.successor_within_block(),
                                    Action::Assign(field),
                                ));
                            }
                        }
                    }
                }
                return Some((at, at.successor_within_block(), a));
            }
        }
        if let Some(TerminatorKind::Call { func, args, target: Some(next), .. }) = self.term(at) {
            if args.len() == 1 && matches!(args[0].node, Operand::Move(p) if p == borrowed)
                && self.tcx.is_diagnostic_item(rustc_span::sym::mem_drop, func.const_fn_def()?.0)
            {
                return Some((at, next.start_location(), Action::Move));
            }
        }
        let other = self.bwf.borrow_set.location_map().get(&at)?;
        if other.borrowed_place() != borrowed
            || !matches!(other.kind(), BorrowKind::Shared | BorrowKind::Mut { .. })
        {
            return None;
        }
        // A written binding can itself be the invalidation. Don't
        // infer a call or a direct borrow from an implicit autoref.
        if let Some(local) = other.assigned_place().as_local() {
            if self.mir.local_decls[local].is_user_variable()
                && self.names.contains_key(&local)
                && !self.shadowed.contains(&local)
                && self.definitions.get(&local)?.as_slice() == [at]
            {
                let (dst, Rvalue::Ref(_, kind, from)) = self.assignment(at)? else {
                    return None;
                };
                if *dst != other.assigned_place() || *from != borrowed || *kind != other.kind() {
                    return None;
                }
                return Some((
                    at,
                    at.successor_within_block(),
                    Action::Borrow { mutable: matches!(kind, BorrowKind::Mut { .. }) },
                ));
            }
        }
        let mut pass = other.assigned_place();
        // An explicit & or &mut may go straight into a tuple, a call
        // or a wildcard binding. An implicit method receiver has no
        // matching address-of expression at the very same span.
        if let (
            Some(rustc_hir::ExprKind::AddrOf(rustc_hir::BorrowKind::Ref, mutability, _)),
            Some((target, Rvalue::Ref(_, kind, from))),
        ) = (self.written_pointer(at).map(|e| &e.kind), self.assignment(at)) {
            if *target == pass && *from == borrowed && *kind == other.kind()
                && matches!((kind, mutability),
                    (BorrowKind::Shared, Mutability::Not) |
                    (BorrowKind::Mut { kind: MutBorrowKind::Default }, Mutability::Mut))
            {
                return Some((at, at.successor_within_block(),
                    Action::Borrow { mutable: mutability.is_mut() }));
            }
        }
        // Creating a closure borrows its captures even if it is never
        // called. The reference temporary itself has no user binding.
        // Match its unique aggregate operand and the compiler's upvar
        // mode, then replay a use of the old holder past construction.
        let capture = match other.kind() {
            BorrowKind::Shared => Some(LoanKind::Shared),
            BorrowKind::Mut { kind: MutBorrowKind::Default } => Some(LoanKind::Mutable),
            BorrowKind::Mut { kind: MutBorrowKind::ClosureCapture } => Some(LoanKind::Unique),
            _ => None,
        };
        if let Some(mode) = capture {
            if let Some((_, aggregate)) =
                self.capture_slot(at, &PlaceId::new(self.tcx, borrowed), mode)
            {
                return Some((
                    aggregate,
                    aggregate.successor_within_block(),
                    if mode==LoanKind::Unique {Action::OtherClosure}
                    else {Action::Borrow { mutable: mode == LoanKind::Mutable }},
                ));
            }
        }
        // A written mutable borrow can itself be the receiver of a
        // method. MIR reserves a second borrow through the temporary
        // before the call. The first loan already conflicts here.
        if matches!(other.kind(), BorrowKind::Mut { kind: MutBorrowKind::Default })
            && self.written_receiver(at, borrowed, pass).is_some()
        {
            return Some((at, at.successor_within_block(), Action::Borrow { mutable: true }));
        }
        let mut call = self.consumer(at, pass)?;
        if let Some(TerminatorKind::Call {
            args,
            call_source: CallSource::OverloadedOperator,
            target: Some(next),
            ..
        }) = self.term(call) {
            if matches!(other.kind(), BorrowKind::Mut { .. })
                && args.len() == 2
                && args[0].node.place() == Some(pass)
                && self.written_update(call).is_some()
            {
                return Some((call, next.start_location(), Action::Assign(None)));
            }
        }
        let TerminatorKind::Call {
            func,
            destination,
            args,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if self
            .tcx
            .trait_of_assoc(func.const_fn_def()?.0)
            .is_some_and(|id| {
                let lang = self.tcx.lang_items();
                [lang.deref_trait(), lang.deref_mut_trait()].contains(&Some(id))
            })
        {
            if args.len() != 1 || args[0].node.place() != Some(pass) {
                return None;
            }
            let (borrow, _, true) = self.projected_use(*destination, call)? else {
                return None;
            };
            pass = self.assignment(borrow)?.0;
            call = self.consumer(borrow, pass)?;
        }
        let TerminatorKind::Call {
            func,
            args,
            target: Some(target),
            call_source: CallSource::Normal,
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if !self
            .tcx
            .opt_associated_item(func.const_fn_def()?.0)?
            .is_method()
            || args.first()?.node.place() != Some(pass)
        {
            return None;
        }
        Some((
            call,
            target.start_location(),
            Action::Call(self.callee(call, func)?),
        ))
    }

    fn written_receiver(
        &self,
        at: Location,
        borrowed: Place<'tcx>,
        pass: Place<'tcx>,
    ) -> Option<()> {
        let tmp = pass.as_local()?;
        let (dst, Rvalue::Ref(_, BorrowKind::Mut { kind: MutBorrowKind::Default }, from)) =
            self.assignment(at)? else { return None };
        if *dst != pass || *from != borrowed {
            return None;
        }
        let next = at.successor_within_block();
        let (receiver, Rvalue::Ref(_, BorrowKind::Mut {
            kind: MutBorrowKind::TwoPhaseBorrow,
        }, target)) = self.assignment(next)? else { return None };
        if target.local != tmp || target.projection[..] != [ProjectionElem::Deref]
            || !self.mir.source_info(at).span.source_equal(self.mir.source_info(next).span)
        {
            return None;
        }
        let call = self.consumer(next, *receiver)?;
        let TerminatorKind::Call { args, call_source: CallSource::Normal, .. } =
            self.term(call)? else { return None };
        if args.first()?.node.place() != Some(*receiver) {
            return None;
        }
        matches!(self.written_pointer(at)?.kind, rustc_hir::ExprKind::AddrOf(
            rustc_hir::BorrowKind::Ref, Mutability::Mut, _)).then_some(())
    }

    fn holder_after_drop(
        &self, local: Local, token: BorrowIndex, issue: Location, at: Location,
        after: Location, lender: Place<'tcx>, w: &MarkWitness,
    ) -> Option<(Location, u32, bool)> {
        let (tmp, Rvalue::Use(Operand::Move(src))) = self.assignment(at)? else {return None};
        let TerminatorKind::Call{func,args,target:Some(to),..}=self.term(after)? else{return None};
        if *src != lender || at.successor_within_block()!=after
            || !self.real_edge(at, after) || !self.tcx.is_diagnostic_item(rustc_span::sym::mem_drop,func.const_fn_def()?.0)
            || tmp.as_local().is_none_or(|l|self.mir.local_decls[l].is_user_variable())
            || args.len()!=1 || !matches!(args[0].node,Operand::Move(p) if p==*tmp)
            || !self.carries(issue,at,&[]) {
            return None;
        }
        let target = to.start_location();
        let (run,_) = State::sampling_points(self,w)?;
        if !self.real_edge(after,target) || self.mir[target.block].is_cleanup
            || ![at,after,target].iter().all(|p|run.contains(p)) {
            return None;
        }
        let defs = self.definitions.get(&local)?;
        if !defs.iter().any(|d| d.dominates(at,self.mir.basic_blocks.dominators())) {return None;}
        let origin = self.conflicting_use(local,token,at,target)?;
        Some((target,origin,defs.len()>1))
    }

    fn conflicting_use(
        &self,
        local: Local,
        token: BorrowIndex,
        conflict: Location,
        after: Location,
    ) -> Option<u32> {
        let input = self.bwf.input_facts.as_ref()?;
        let table = self.bwf.location_table.as_ref()?;
        let point = table.start_index(conflict);
        let check = table.start_index(after);
        let old = crate::portable::full_polonius(self.mir.source.def_id(), input);
        if old.errors.get(&point).is_some_and(|s| s.contains(&token)) {
            return None;
        }
        let mut changed = input.clone();
        changed.var_used_at.push((local, check));
        let result = Output::compute(&changed, Algorithm::Naive, true);
        if !result.errors.get(&point)?.contains(&token) {
            return None;
        }
        // Replacing the lender kills the loan at Mid. Its holder must
        // carry this very loan at Start, before the conflicting effect.
        let origins = result.origin_contains_loan_at.get(&point)?;
        input
            .use_of_var_derefs_origin
            .iter()
            .find_map(|&(l, origin)| {
                (l == local && origins.get(&origin)?.contains(&token)).then_some(origin.as_u32())
            })
    }
}
