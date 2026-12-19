//! A call whose receiver is itself the unnamed result of a call.
//! The lifetime of the receiver, a borrow of it and a move into
//! the argument tuple are three different things.
use super::*;

#[derive(Debug, PartialEq, Eq, Serialize)]
pub(in super::super) struct CalledResult {
    pub maker: String,
    value: PlaceId,
    shared: PlaceId,
    loan: usize,
    region: u32,
    #[serde(serialize_with = "locations")]
    route: Vec<Location>,
    pub input: Option<(PlaceId, PlaceId, usize)>,
}

impl<'tcx> Compiler<'_, 'tcx> {
    pub(super) fn called_result(&self, p: &Proven) -> Option<CalledResult> {
        // Start on the binding's actual move, or the edge that supplies
        // the *outer* call's result. Do not infer either from the nesting
        // of two expressions in the source.
        let (at, input, mut packing) = match (&p.fact, &p.domain.witness) {
            (
                Fact::Consumed {
                    source,
                    recipient: None,
                    replaced: false,
                    macro_name: None,
                    ..
                },
                MarkWitness::Point(Cut::At(read)),
            ) if p.route() == [*read] => {
                let (stage, Rvalue::Use(Operand::Move(from))) = self.assignment(*read)? else {
                    return None;
                };
                if source.id != PlaceId::new(self.tcx, *from) {
                    return None;
                }
                let pack = self.consumer(*read, *stage)?;
                let (tuple, Rvalue::Aggregate(k, elements)) = self.assignment(pack)? else {
                    return None;
                };
                if !matches!(**k, AggregateKind::Tuple) {
                    return None;
                }
                let i = elements
                    .iter()
                    .position(|op| matches!(op, Operand::Move(q) if q == stage))?;
                let at = self.consumer(pack, *tuple)?;
                let input = (
                    PlaceId::new(self.tcx, *stage),
                    PlaceId::new(self.tcx, *tuple),
                    i,
                );
                (at, Some(input), vec![*read, pack])
            }
            (
                Fact::Result {
                    via: ResultPath::Whole,
                    dest,
                    ..
                },
                MarkWitness::Edge(call, to),
            ) if p.route() == [*call] && dest.components.is_empty() => {
                let TerminatorKind::Call {
                    destination,
                    target: Some(next),
                    ..
                } = self.term(*call)?
                else {
                    return None;
                };
                if next.start_location() != *to
                    || PlaceId::new(self.tcx, *destination) != dest.id
                    || destination.as_local().is_none()
                    || dest.name.split_whitespace().count() > 1
                        && destination.as_local() != Some(RETURN_PLACE)
                {
                    return None;
                }
                (*call, None, vec![])
            }
            _ => return None,
        };
        let TerminatorKind::Call {
            func,
            args,
            target: Some(target),
            ..
        } = self.term(at)?
        else {
            return None;
        };
        if self.invocation_kind(at, func) != Some(InvocationKind::Fn) {
            return None;
        }
        let [receiver, argument] = args.as_ref() else {
            return None;
        };
        let (Operand::Move(saved), Operand::Move(pack)) = (&receiver.node, &argument.node) else {
            return None;
        };
        if input
            .as_ref()
            .is_some_and(|(_, q, _)| *q != PlaceId::new(self.tcx, *pack))
        {
            return None;
        }
        let [issue] = self.definitions.get(&saved.as_local()?)?.as_slice() else {
            return None;
        };
        let (out, Rvalue::Ref(r, BorrowKind::Shared, value)) = self.assignment(*issue)? else {
            return None;
        };
        let ty::ReVar(region) = r.kind() else {
            return None;
        };
        let l = value.as_local()?;
        let [producer] = self.definitions.get(&l)?.as_slice() else {
            return None;
        };
        let (temp, maker, start) = self.temporary_result(*producer, l)?;
        let call = self.mir.source_info(at).span;
        let inner = self.mir.source_info(*producer).span;
        if out != saved
            || self.consumer(*issue, *out) != Some(at)
            || self.prior(*value, *issue) != Some(*producer)
            || self.run(start, *issue).is_none()
            || self.run(*issue, at).is_none()
            || packing.iter().any(|&q| {
                !call.contains(self.mir.source_info(q).span)
                    || self.run(*issue, q).is_none()
                    || self.run(q, at).is_none()
            })
            || call.from_expansion()
            || call.is_dummy()
            || !call.contains(inner)
            || !maker.chars().all(|c| c.is_alphanumeric() || c == '_')
            || maker.is_empty()
        {
            return None;
        }
        // A receiver loan can escape a function in the return value.
        // Require its own NLL region to end on this call's success edge.
        let loan = *self.issues.get(issue)?;
        let (&point, data) = self.bwf.borrow_set.location_map().get_index(loan)?;
        let successor = target.start_location();
        if point != *issue
            || data.borrowed_place() != *value
            || data.assigned_place() != *out
            || data.region() != region
            || !self.raw.issued.contains(&(loan as u32, loc(*issue)))
            || !self.real_edge(at, successor)
            || !self.live_since(*issue, Some(loan), region.as_u32(), at)
            || self
                .raw
                .regions
                .get(&region.as_u32())?
                .contains(&loc(successor))
        {
            return None;
        }
        // A scope exit is independent of whether Drop elaboration
        // leaves a destructor. Check the non-replacement terminator.
        let mut exits = self.uses.drops.get(&l)?.iter().copied().filter(|q|
            matches!(self.term(*q),Some(TerminatorKind::Drop {place,replace:false,..}) if place == value)
            && self.run(successor,*q).is_some());
        let end = exits.next()?;
        if exits.next().is_some() {
            return None;
        }
        // Keep this a *single* occurrence. No later statement or
        // unrelated use of this receiver may be folded into this mark.
        let line = |at| {
            let span = self.mir.source_info(at).span;
            (!span.is_dummy() && !span.from_expansion())
                .then(|| self.tcx.sess.source_map().lookup_char_pos(span.lo()).line)
        };
        let row = line(at)?;
        if [*producer, *issue, end]
            .into_iter()
            .chain(packing.iter().copied())
            .any(|q| line(q) != Some(row))
        {
            return None;
        }
        for &visit in self.uses.touches.get(&l)? {
            if visit != *issue
                && visit != *producer
                && visit != end
                && self.run(*producer, visit).is_some()
                && self.run(visit, end).is_some()
            {
                return None;
            }
        }
        let mut route = vec![*producer, *issue];
        route.append(&mut packing);
        route.extend([at, successor, end]);
        Some(CalledResult {
            maker,
            value: temp.id,
            shared: PlaceId::new(self.tcx, *saved),
            loan,
            region: region.as_u32(),
            route,
            input,
        })
    }
}
