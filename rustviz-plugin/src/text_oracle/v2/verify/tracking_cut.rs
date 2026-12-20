//! A temporary can have a drop dot but no creation arrow. A call can
//! also have a result arrow with no column for its input. Identify the
//! *input* and its normal loan end independently of the later receipt.
//! Never infer a loan end from moving a reference or dropping its owner.
use super::*;
use crate::row_space::RowOf;
use rustc_borrowck::consumers::{calculate_borrows_out_of_scope_at_location, BorrowIndex};

mod argument;
mod early;
mod outcome;
mod receiver;
mod special;

#[derive(Debug, Serialize)]
pub(in super::super) enum Subject {
    Temporary,
    Result(String),
    Question,
    Tuples,
}

#[derive(Debug, Serialize)]
pub(in super::super) enum View {
    Call {
        callee: String,
        subject: Subject,
        position: Option<usize>,
    },
    Nested(String),
    Through(String),
    Discard,
    Wild,
    Assertion(&'static str),
    OptionCopy,
    Early {
        method: String,
        #[serde(serialize_with = "locations")]
        later: Vec<Location>,
    },
    Guard(String),
}

#[derive(Debug, Serialize)]
struct End {
    #[serde(serialize_with = "location")]
    issue: Location,
    index: usize,
    region: u32,
    source: PlaceId,
    holder: PlaceId,
    kind: LoanKind,
    #[serde(serialize_with = "location")]
    from: Location,
    #[serde(serialize_with = "location")]
    to: Location,
}

#[derive(Debug, Serialize)]
pub(in super::super) struct Bound {
    pub view: View,
    loans: Vec<End>,
    #[serde(serialize_with = "locations")]
    route: Vec<Location>,
    // A mutable argument is a second, activated reborrow. Keep its
    // certificate separate from the borrow of the owner itself.
    activation: Option<End>,
}

impl Bound {
    fn new(view: View, loan: End, route: Vec<Location>) -> Self {
        Self {
            view,
            loans: vec![loan],
            route,
            activation: None,
        }
    }

    pub(in super::super) fn mutable(&self) -> bool {
        self.loans[0].kind == LoanKind::Mutable
    }
}

impl<'tcx> Compiler<'_, 'tcx> {
    // Do not use the set of possible loans alone. Require the indexed
    // assignment and a continuous region along *every* incoming path.
    fn tracking_end(&self, issue: Location, from: Location, to: Location) -> Option<End> {
        let (holder, Rvalue::Ref(region, kind, source)) = self.assignment(issue)? else {
            return None;
        };
        let ty::ReVar(id) = region.kind() else {
            return None;
        };
        let region = id.as_u32();
        let loans = self.bwf.borrow_set.location_map();
        let index = loans.get_index_of(&issue)?;
        let data = loans.get(&issue)?;
        let points = self.raw.regions.get(&region)?;
        if data.region().as_u32() != region
            || data.kind() != *kind
            || data.borrowed_place() != *source
            || data.assigned_place() != *holder
            || !self.raw.issued.contains(&(index as u32, loc(issue)))
            || !points.contains(&loc(issue))
            || !points.contains(&loc(from))
            || points.contains(&loc(to))
            || !self.real_edge(from, to)
            || !self.live_since(issue, Some(index), region, from)
        {
            return None;
        }
        let kind = match (kind, data.activation_location()) {
            (BorrowKind::Shared, TwoPhaseActivation::NotTwoPhase) => LoanKind::Shared,
            (
                BorrowKind::Mut {
                    kind: MutBorrowKind::Default,
                },
                TwoPhaseActivation::NotTwoPhase,
            ) => LoanKind::Mutable,
            (
                BorrowKind::Mut {
                    kind: MutBorrowKind::TwoPhaseBorrow,
                },
                TwoPhaseActivation::ActivatedAt(at),
            ) if at == from => LoanKind::Mutable,
            _ => return None,
        };
        Some(End {
            issue,
            index,
            region,
            source: PlaceId::new(self.tcx, *source),
            holder: PlaceId::new(self.tcx, *holder),
            kind,
            from,
            to,
        })
    }

    fn tracking_temp(&self, local: Local) -> Option<(Location, Location)> {
        let decl = &self.mir.local_decls[local];
        if local.index() <= self.mir.arg_count
            || decl.is_user_variable()
            || self.raw.mir.names.contains_key(&local.as_u32())
            || decl.ty.is_ref()
        {
            return None;
        }
        let &[maker] = self.definitions.get(&local)?.as_slice() else {
            return None;
        };
        let mut uses = self
            .bwf
            .borrow_set
            .location_map()
            .iter()
            .filter(|(_, b)| b.borrowed_place().local == local);
        let (&issue, b) = uses.next()?;
        if uses.next().is_some()
            || b.borrowed_place().as_local() != Some(local)
            || !matches!(
                b.kind(),
                BorrowKind::Shared
                    | BorrowKind::Mut {
                        kind: MutBorrowKind::Default
                    }
            )
        {
            return None;
        }
        self.straight(maker, issue)?;
        let saved = b.assigned_place().as_local()?;
        (self.definitions.get(&saved)?.as_slice() == [issue]).then_some((maker, issue))
    }

    fn tracking_before_drop(&self, p: &Proven) -> Option<Bound> {
        let Fact::Drop {
            place,
            decision: DropDecision::Direct,
            temporary: true,
            flag: false,
            exit: None,
            ..
        } = p.fact()
        else {
            return None;
        };
        let MarkWitness::Point(Cut::At(drop)) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Drop { place: q, .. } = self.term(drop)? else {
            return None;
        };
        let local = q.as_local()?;
        if place.id != PlaceId::local(local)
            || place.ty != Category::Value
            || p.execution.empty_drop
            || p.execution.overwrite.is_some()
        {
            return None;
        }
        let (maker, issue) = self.tracking_temp(local)?;
        let bound = self
            .temporary_argument(maker, issue, None)
            .or_else(|| self.temporary_method(maker, issue))?;
        let end = &bound.loans[0];
        self.straight(end.to, drop)?;
        // The same introductory path cue must apply to the call and
        // the subsequent drop. Never move the borrow into a later arm.
        if p.arm
            .is_some_and(|(_, entry)| !self.setup_dominates(entry, issue))
        {
            return None;
        }
        Some(bound)
    }

    fn tracking_on_result(&self, p: &Proven, receipts: &BTreeSet<Location>) -> Option<Bound> {
        let Fact::Result { via, callee, dest } = p.fact() else {
            return None;
        };
        let MarkWitness::Edge(call, after) = p.domain.witness else {
            return None;
        };
        let TerminatorKind::Call {
            func,
            args,
            target: Some(bb),
            ..
        } = self.term(call)?
        else {
            return None;
        };
        if bb.start_location() != after || !self.real_edge(call, after) {
            return None;
        }
        match via {
            ResultPath::Temporary => self
                .discarded_reference(call, after, dest)
                .or_else(|| self.until_assertion(call, after, dest))
                .or_else(|| self.copy_through_option(call, after, dest)),
            ResultPath::Staged { .. } => self.question_borrow(call, after, callee),
            ResultPath::Whole if args.len() == 2 => self.comparison_borrows(call, after, callee),
            ResultPath::Whole
                if args.len() == 1 && self.callee(call, func).as_ref() == Some(callee) =>
            {
                let arg = args[0].node.place()?;
                let (_, Rvalue::Ref(_, BorrowKind::Shared, input)) =
                    self.assignment(self.prior(arg, call)?)?
                else {
                    return None;
                };
                if input.projection[..] != [ProjectionElem::Deref] {
                    return None;
                }
                let &[issue] = self.definitions.get(&input.local)?.as_slice() else {
                    return None;
                };
                let (_, Rvalue::Ref(_, BorrowKind::Shared, owner)) = self.assignment(issue)? else {
                    return None;
                };
                let local = owner.as_local()?;
                let (maker, origin) = self.tracking_temp(local)?;
                if issue != origin || receipts.contains(&maker) {
                    return None;
                }
                let (source, name, start) = self.temporary_result(maker, local)?;
                if source.ty != Category::Value || self.straight(start, issue).is_none() {
                    return None;
                }
                let TerminatorKind::Call { func: make, .. } = self.term(maker)? else {
                    return None;
                };
                let actual = self.written_path(maker, make.const_fn_def()?.0)?;
                if name != actual {
                    return None;
                }
                self.temporary_argument(maker, issue, Some((call, name)))
            }
            _ => None,
        }
    }
}

impl state::State<'_, '_> {
    pub(super) fn tracking_cuts(
        &mut self,
        c: &Compiler<'_, '_>,
        proofs: &mut Vec<Proven>,
        extra: &mut marks::Extra<'_>,
    ) {
        let exits = std::cell::OnceCell::new();
        repeated_arguments(proofs);
        let mut covered: BTreeSet<_> = proofs
            .iter()
            .filter_map(|p| p.execution.interval.as_ref()?.loan.index)
            .collect();
        let receipts = proofs
            .iter()
            .filter_map(|p| match (&p.fact, &p.domain.witness) {
                (
                    Fact::Result {
                        via: ResultPath::Temporary,
                        ..
                    },
                    MarkWitness::Edge(at, _),
                ) => Some(*at),
                _ => None,
            })
            .collect();
        let mut early = c.early_inputs(proofs, extra);
        for p in proofs.iter_mut().chain(early.iter_mut()) {
            if p.execution.phrase.is_some()
                || p.execution.interval.is_some()
                || p.execution.poll.is_some()
                || p.execution.reference_output.is_some()
                || p.execution.reassignment.is_some()
                || p.execution.reborrow.is_some()
                || p.capture.is_some()
                || p.departure.is_some()
                || p.expansion.is_some()
            {
                continue;
            }
            let Some(bound) = p
                .execution
                .tracking_cut
                .take()
                .or_else(|| c.tracking_before_drop(p))
                .or_else(|| c.tracking_on_result(p, &receipts))
                .or_else(|| c.guard_borrow(p))
            else {
                continue;
            };
            if bound.loans.iter().any(|b| covered.contains(&b.index)) {
                continue;
            }
            // Verify the endpoint separately in the compiler's dataflow
            // cursor and its independently computed NLL exit relation.
            let retired = exits.get_or_init(|| {
                calculate_borrows_out_of_scope_at_location(
                    c.mir,
                    &c.bwf.region_inference_context,
                    &c.bwf.borrow_set,
                )
            });
            let valid = bound.loans.iter().chain(bound.activation.iter()).all(|e| {
                self.in_scope(e.index, e.from, false)
                    && !self.in_scope(e.index, e.to, false)
                    && retired
                        .get(&e.to)
                        .is_some_and(|v| v.contains(&BorrowIndex::from_usize(e.index)))
            });
            if !valid {
                continue;
            }
            p.execution.tracking_cut = Some(bound);
            let (long, short) = templates::render(p);
            if [long, short]
                .iter()
                .any(|s| s.split_whitespace().count() > 25)
            {
                p.execution.tracking_cut = None;
            } else if let Some(h) = &p.execution.tracking_cut {
                covered.extend(h.loans.iter().map(|b| b.index));
            }
        }
        c.label_commits(proofs);
        proofs.extend(
            early
                .into_iter()
                .filter(|p| p.execution.tracking_cut.is_some()),
        );
    }
}

// Two calls with the same producer, on the same row, can have the
// same complete caption. The original argument proofs have already
// checked the MIR operands and their HIR positions. Show the ordinal
// only for the pair, and only if both captions still fit in both styles.
fn repeated_arguments(proofs: &mut [Proven]) {
    use temporary_loans::Limit;
    let mut calls = BTreeMap::<Location, Vec<_>>::new();
    for (i, p) in proofs.iter().enumerate() {
        let (
            Fact::Result {
                via: ResultPath::Temporary,
                callee: maker,
                ..
            },
            Some(h),
        ) = (p.fact(), &p.execution.interval)
        else {
            continue;
        };
        let Limit::Argument {
            call,
            argument,
            callee,
            assertion: None,
            ..
        } = &h.limit
        else {
            continue;
        };
        if p.execution.phrase.is_none() && p.execution.poll.is_none() && p.arm.is_none() {
            calls.entry(*call).or_default().push((
                i,
                *argument,
                maker.clone(),
                callee.clone(),
                h.loan.kind,
            ));
        }
    }
    for items in calls.values() {
        let [a, b] = items.as_slice() else { continue };
        if a.1 == b.1 || a.2 != b.2 || a.3 != b.3 || a.4 != b.4 {
            continue;
        }
        for x in items {
            proofs[x.0].execution.show_temporary_position = true;
        }
        let fits = items.iter().all(|x| {
            let (explain, brief) = templates::render(&proofs[x.0]);
            [explain, brief]
                .iter()
                .all(|s| s.split_whitespace().count() <= 25)
        });
        if !fits {
            for x in items {
                proofs[x.0].execution.show_temporary_position = false;
            }
        }
    }
}
