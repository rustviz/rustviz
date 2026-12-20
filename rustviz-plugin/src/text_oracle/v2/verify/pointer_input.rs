//! A raw argument to ptr::eq is formed *before* the call. Never
//! infer which loan a named reference contains from an NLL exit.
//! A separate &place at the call site has its own Ref and exit.
use super::*;
use crate::row_space::RowOf;

mod callable;
mod raw_write;
mod returned;
mod stored;
pub(in super::super) use returned::Returned;
mod initial;
mod members;
pub(in super::super) use callable::{Callable, Function};
pub(in super::super) use members::{Member, MemberSource};
pub(in super::super) use raw_write::Write;
pub(in super::super) use stored::{Formation, Receipt};
mod conversion;
mod operand;
pub(in super::super) use conversion::{Anchor, Conversion, Origin};
use operand::Input;

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub(in super::super) enum PointerInput {
    Comparison {
        #[serde(flatten)]
        site: Site,
        holder: Option<Named>,
    },
    Conversion {
        conversion: Box<Conversion>,
    },
    Receipt {
        receipt: Box<Receipt>,
    },
    Function {
        function: Box<Function>,
    },
    Write {
        write: Box<Write>,
    },
    Returned {
        returned: Box<Returned>,
    },
    Members {
        members: Vec<Member>,
    },
}

fn attach(p: &mut Proven, new: PointerInput) -> bool {
    let previous = p.execution.pointer_input.replace(new);
    let (a, b) = templates::render(p);
    let fits = a.split_whitespace().count() <= 25 && b.split_whitespace().count() <= 25;
    if !fits {
        p.execution.pointer_input = previous;
    }
    fits
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn pointer_destinations(&self, proofs: &mut [Proven], md: &MoveData<'tcx>) {
        for p in &mut *proofs {
            if p.execution.pointer_input.is_some() || !conversion::eligible(p) {
                continue;
            }
            if let Some(r) = self.pointer_receipt(p, md) {
                attach(
                    p,
                    PointerInput::Receipt {
                        receipt: Box::new(r),
                    },
                );
            } else if let Some(members) = self.pointer_members(p, md) {
                attach(p, PointerInput::Members { members });
            } else if let Some(w) = self.raw_write(p, md) {
                attach(p, PointerInput::Write { write: Box::new(w) });
            } else if let Some(r) = self.copied_pointer(p, md) {
                attach(
                    p,
                    PointerInput::Returned {
                        returned: Box::new(r),
                    },
                );
            }
        }
        self.function_inputs(proofs, md);
    }
}

impl PointerInput {
    // Only this case proves the endpoint of the fresh &place
    // supplied directly to a comparison. Other evidence on that
    // dot must not join an unrelated loan into the interval.
    pub(in super::super) fn fresh(&self) -> Option<&Site> {
        match self {
            Self::Comparison { site, holder: None } => Some(site),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub(in super::super) struct Site {
    #[serde(serialize_with = "location")]
    pub address: Location,
    #[serde(serialize_with = "location")]
    pub after: Location,
    #[serde(serialize_with = "location")]
    pub call: Location,
    pub source: PlaceId,
    pub passed: PlaceId,
    #[serde(serialize_with = "locations", skip_serializing_if = "Vec::is_empty")]
    pub alternatives: Vec<Location>,
    pub argument: usize,
    pub callee: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub spelling: Option<String>,
}

impl<'tcx> Compiler<'_, 'tcx> {
    fn pointer_input(
        &self,
        p: &Proven,
        inputs: &BTreeMap<Location, Input<'tcx>>,
    ) -> Option<PointerInput> {
        let (at, end) = match (p.fact(), &p.domain.witness) {
            (
                Fact::End {
                    loan,
                    returning: None,
                    possible: None,
                    purpose: None,
                    link: None,
                    operand: None,
                    secondary: None,
                    guard_end: None,
                },
                MarkWitness::Edge(at, to),
            ) if loan.kind == LoanKind::Shared
                && loan.via.is_none()
                && loan.reborrow_through.is_none() =>
            {
                (*at, Some((loan, *to)))
            }
            (
                Fact::DirectLimit {
                    limit: ReferenceLimitKind::Current,
                    ..
                }
                | Fact::LastUse { .. },
                MarkWitness::Point(Cut::At(at)),
            ) => (*at, None),
            _ => return None,
        };
        let input = inputs.get(&at)?;
        let source = input.reference;
        if !input.comparison
            || !input.site.alternatives.is_empty()
            || input.site.address.block != input.site.call.block && self.named(source).is_some()
            || source.as_local().is_none()
            || !matches!(
                source.ty(self.mir, self.tcx).ty.kind(),
                ty::Ref(_, _, Mutability::Not)
            )
        {
            return None;
        }
        let arg = input.expression.span;
        let holder = self.named(source);
        let after = input.site.after;
        if let Some((loan, to)) = end {
            let (&start, bd) = self.bwf.borrow_set.location_map().get_index(loan.index?)?;
            if to != after
                || !self.ends(start, loan, at, to)
                || !self.real_edge(at, to)
                || loan.issue != format!("{start:?}")
                || bd.kind() != BorrowKind::Shared
                || PlaceId::new(self.tcx, bd.borrowed_place()) != loan.source.id
            {
                return None;
            }
            if holder.is_none() {
                let (dest, Rvalue::Ref(_, BorrowKind::Shared, place)) = self.assignment(start)?
                else {
                    return None;
                };
                if *dest != source
                    || *place != bd.borrowed_place()
                    || loan.receiver.is_some()
                    || start.successor_within_block() != at
                    || self.prior(source, at)? != start
                    || !self.mir.source_info(start).span.source_equal(arg)
                {
                    return None;
                }
            }
        } else {
            let (Fact::DirectLimit { holder: read, .. } | Fact::LastUse { holder: read, .. }) =
                p.fact()
            else {
                return None;
            };
            if read != holder.as_ref()? {
                return None;
            }
        }
        Some(PointerInput::Comparison {
            site: input.site.clone(),
            holder,
        })
    }

    pub(super) fn pointer_inputs(
        &self,
        proofs: &mut [Proven],
        inputs: &BTreeMap<Location, Input<'tcx>>,
        rows: &marks::Rows,
    ) {
        if inputs.is_empty() {
            return;
        }
        let mut short = Vec::new();
        for p in proofs.iter_mut() {
            if p.both.is_some()
                || p.contrast.is_some()
                || p.departure.is_some()
                || p.capture.is_some()
                || p.execution.poll.is_some()
            {
                continue;
            }
            let Some(input) = self.pointer_input(p, inputs) else {
                continue;
            };
            if !attach(p, input) {
                continue;
            }
            if let (Fact::End { loan, .. }, Some(PointerInput::Comparison { site, holder: None })) =
                (p.fact(), &p.execution.pointer_input)
            {
                short.push((loan.source.id.clone(), site.call, loan.index));
            }
        }
        if short.is_empty() {
            return;
        }
        // An earlier loan of this same binding can stay alive *past*
        // address formation. Its true exit is the normal call edge.
        for p in proofs {
            let Fact::End {
                loan,
                returning: Some(CallEnd::Named(name)),
                guard_end: None,
                possible: None,
                operand: None,
                link: None,
                secondary: None,
                purpose: None,
            } = p.fact()
            else {
                continue;
            };
            let MarkWitness::Edge(call, after) = p.domain.witness else {
                continue;
            };
            if loan.kind != LoanKind::Shared
                || loan.receiver.is_some()
                || loan.via.is_some()
                || loan.reborrow_through.is_some()
                || p.contrast.is_some()
                || p.both.is_some()
                || p.departure.is_some()
                || p.capture.is_some()
                || p.execution.poll.is_some()
                || !short.iter().any(|(place, at, index)| {
                    *place == loan.source.id && *at == call && *index != loan.index
                })
            {
                continue;
            }
            let Some(TerminatorKind::Call {
                func,
                target: Some(target),
                ..
            }) = self.term(call)
            else {
                continue;
            };
            let Some((&issue, data)) = loan
                .index
                .and_then(|k| self.bwf.borrow_set.location_map().get_index(k))
            else {
                continue;
            };
            let span = self.mir.source_info(issue).span;
            if span.is_dummy() || span.from_expansion() {
                continue;
            }
            let Some(&(line, _)) = rows.get(&self.tcx.row_of(span).0) else {
                continue;
            };
            if self.tcx.row_of(span).0 >= self.tcx.row_of(self.mir.source_info(call).span).0
                || loan.issue != format!("{issue:?}")
                || data.kind() != BorrowKind::Shared
                || PlaceId::new(self.tcx, data.borrowed_place()) != loan.source.id
                || !self.ends(issue, loan, call, after)
                || target.start_location() != after
                || !self.real_edge(call, after)
                || self.callee(call, func).as_ref() != Some(name)
                || inputs
                    .values()
                    .any(|arg| arg.site.call == call && arg.site.spelling.is_some())
            {
                continue;
            }
            p.execution.earlier_issue = Some(line);
            let (a, b) = templates::render(p);
            if a.split_whitespace().count() > 25 || b.split_whitespace().count() > 25 {
                p.execution.earlier_issue = None
            }
        }
    }
}
