//! Decide which relation to describe before generating prose. Follow only
//! simple MIR forwarding assignments, keeping field reads and reborrows
//! distinct. A join is not a unique forwarding assignment.
use super::*;

impl Operands {
    pub(crate) fn is_closure(&self, at: Location) -> bool {
        self[&at].closure && !self[&at].cleanup
    }
    pub(crate) fn only_initialized(&self, l: Local) -> bool {
        self.defs(l).any(|a| self.is_closure(a)) && !self.keys().any(|&a| self.moved(a, &PlaceId::local(l)))
    }
    pub(crate) fn alternative_copy(&self, l: Local, source: &PlaceId) -> bool {
        self.defs(l).any(|at|matches!(self[&at].inputs.as_slice(),[(_,p,Kind::Copy,_)] if p.local==source.local && p!=source && !p.projection.is_empty()))
    }
    pub(crate) fn simple_source(&self, at: Location) -> bool {
        let e = &self[&at];
        !e.call && e.inputs.len() == 1 && e.aggregate.is_none()
    }
    pub(crate) fn restored(&self, l: Local) -> Option<Location> {
        self.defs(l).find(|a| {
            matches!(self[a].inputs.as_slice(),[(_,p,Kind::Move,_)] if
            p.local!=l && self.forwarded(p.clone())==PlaceId::local(l))
        })
    }
    pub(crate) fn constant(&self, at: Location) -> Option<bool> {
        self.get(&at)?.constant
    }
    pub(crate) fn borrow(&self, at: Location, src: &PlaceId, mutable: bool) -> bool {
        self.get(&at).is_some_and(|e|matches!(e.inputs.as_slice(), [(_,p,k,_)] if p==src && *k==if mutable {Kind::Mutable}else{Kind::Shared}))
    }
    /// The nested binding read by this arm, with no intervening
    /// move, projection, or call that could select a different value.
    pub(crate) fn shared_copy(&self, at: Location, dest: Local) -> Option<&PlaceId> {
        let e = self.get(&at)?;
        let [(_, source, Kind::Copy, Some(false))] = e.inputs.as_slice() else { return None };
        (!e.call && e.aggregate.is_none() && source.projection.is_empty()
            && e.dest.as_ref() == Some(&PlaceId::local(dest))).then_some(source)
    }

    pub(crate) fn aggregate_move(&self, at: Location, src: &PlaceId) -> bool {
        self.get(&at).is_some_and(|e| {
            matches!(e.inputs.as_slice(),[(_,p,Kind::Move,_)] if p==src)
                && self
                    .values()
                    .any(|a| a.aggregate.is_some() && a.inputs.iter().any(|(_, v, ..)| Some(v) == e.dest.as_ref()))
        })
    }
    pub(crate) fn moved(&self, at: Location, src: &PlaceId) -> bool {
        self.get(&at)
            .is_some_and(|e| e.inputs.iter().any(|(_, v, k, _)| v == src && *k == Kind::Move))
    }
    pub(crate) fn replaced(&self, m: &BodyModel, read: Location, call: Location, l: Local) -> bool {
        self.moved(read, &PlaceId::local(l))
            && self.defs(l).any(|at| {
                at != read && at != call && m.exec_order.dominates(read, at) && m.exec_order.dominates(at, call)
            })
    }
    pub(crate) fn repointed(&self, m: &BodyModel, writer: Local, lender: Local, at: Location) -> bool {
        let Some(issue) = self.unique(writer) else { return false };
        let [(_, p, Kind::Mutable, _)] = self[&issue].inputs.as_slice() else {
            return false;
        };
        p.local != lender && p.projection.first() == Some(&EndProjection::Deref) && self.defs(p.local).any(|a| {
            m.exec_order.dominates(issue, a)
                && m.exec_order.dominates(a, at)
                && matches!(self[&a].inputs.as_slice(),[(_,tmp,Kind::Move,_)] if self.unique(tmp.local).is_some_and(|b|
                    matches!(self[&b].inputs.as_slice(),[(_,v,Kind::Mutable,_)] if v.local==lender)))
        })
    }

    pub(crate) fn defs(&self, l: Local) -> impl Iterator<Item = Location> + '_ {
        self.iter()
            .filter_map(move |(&at, e)| (e.dest.as_ref() == Some(&PlaceId::local(l))).then_some(at))
    }
    pub(super) fn unique(&self, l: Local) -> Option<Location> {
        let mut it = self.defs(l);
        let at = it.next()?;
        it.next().is_none().then_some(at)
    }
    fn forwarded(&self, mut p: PlaceId) -> PlaceId {
        let mut seen = BTreeSet::new();
        while p.projection.is_empty() && seen.insert(p.local) {
            let Some(at) = self.unique(p.local) else { break };
            let e = &self[&at];
            let [(_, src, Kind::Move | Kind::Copy, _)] = e.inputs.as_slice() else {
                break;
            };
            if e.call || e.aggregate.is_some() {
                break;
            }
            p = src.clone();
        }
        p
    }
    pub(crate) fn reborrow_of_call(&self, at: Location, call: Location) -> Option<bool> {
        let mut e = self.get(&at)?;
        if let [(_, tmp, Kind::Move, _)] = e.inputs.as_slice() {
            if !tmp.projection.is_empty() || e.call || e.aggregate.is_some() {
                return None;
            }
            e = self.get(&self.unique(tmp.local)?)?;
        }
        let [(_, src, k, _)] = e.inputs.as_slice() else {
            return None;
        };
        if matches!(k, Kind::Mutable | Kind::Shared)
            && src.projection == [EndProjection::Deref]
            && self.get(&call)?.dest.as_ref() == Some(&PlaceId::local(src.local))
        {
            Some(*k == Kind::Mutable)
        } else {
            None
        }
    }
    pub(crate) fn payload_reborrow(&self, at: Location, src: &PlaceId) -> bool {
        self.get(&at).is_some_and(|e| {
            e.variant.is_some()
                && e.inputs.iter().any(|(_, tmp, ..)| {
                    tmp.projection.is_empty() && self.defs(tmp.local).any(|a| {
                matches!(self[&a].inputs.as_slice(),[(_,p,Kind::Mutable,_)] if p.projection==[EndProjection::Deref]
                    && self.forwarded(PlaceId::local(p.local))==*src)
            })
                })
        })
    }
    pub(crate) fn projected_copy(&self, at: Location, l: Local) -> Option<&PlaceId> {
        let e = self.get(&at)?;
        let [(_, p, Kind::Copy, _)] = e.inputs.as_slice() else {
            return None;
        };
        (p.local == l && p.projection.last() == Some(&EndProjection::Deref)).then_some(p)
    }
    // A field can be assigned the very call result whose loan ends
    // at that store. Follow the actual reborrows on both sides of the
    // call, so a second call with the same sources remains distinct.
    pub(crate) fn installed_call(&self, store: Location) -> Option<Location> {
        let write = self.get(&store)?;
        let [(_, tmp, Kind::Move | Kind::Copy, _)] = write.inputs.as_slice() else {return None};
        if !tmp.projection.is_empty() || write.call || write.aggregate.is_some() {return None}
        let at = self.unique(tmp.local)?;
        let [(_, result, Kind::Mutable | Kind::Shared, _)] = self[&at].inputs.as_slice() else {return None};
        let call = self.unique(result.local)?;
        (result.projection == [EndProjection::Deref] && self[&call].call).then_some(call)
    }

    pub(crate) fn installs_call_loan(&self, store: Location, issue: Location) -> bool {
        let Some(call) = self.installed_call(store) else {return false};
        self[&call].inputs.iter().any(|(_, arg, ..)| {
            self.unique(arg.local).is_some_and(|a| matches!(self[&a].inputs.as_slice(),
                [(_, src, Kind::Mutable | Kind::Shared, _)] if src.projection == [EndProjection::Deref]
                    && self.unique(src.local) == Some(issue)))
        })
    }

    pub(crate) fn writes_deref_result(&self, call: Location) -> bool {
        self.get(&call).and_then(|e| e.dest.as_ref()).is_some_and(|p| {
            p.projection.is_empty() && self.values().any(|e| e.dest.as_ref().is_some_and(|dst|
                dst.local == p.local && dst.projection == [EndProjection::Deref]))
        })
    }

    pub(crate) fn indirect_store(&self, at: Location) -> bool {
        self.get(&at)
            .and_then(|e| e.dest.as_ref())
            .is_some_and(|p| p.projection.first() == Some(&EndProjection::Deref))
    }
    pub(crate) fn variant(&self, at: Location) -> Option<&str> {
        self.get(&at)?.variant.as_deref()
    }
    pub(crate) fn wrapped_closure(&self, call: Location) -> bool {
        self.get(&call).is_some_and(|e| e.call && !e.receives_closure)
    }
    /// Match an argument by its actual reborrow, not by the type of
    /// the loan used to build it. In particular, a mutable receiver
    /// says nothing about the access granted by another argument.
    pub(crate) fn reborrow_argument(&self, call: Location, issue: Location, mutable: bool) -> Option<usize> {
        let loan = self.get(&issue)?;
        let [(_, _, Kind::Mutable, _)] = loan.inputs.as_slice() else { return None };
        let tmp = loan.dest.as_ref()?;
        if !tmp.projection.is_empty() || self.unique(tmp.local) != Some(issue) { return None; }
        let mut matches = self.get(&call)?.inputs.iter().filter_map(|(i, arg, _, access)| {
            if *access != Some(mutable) || !arg.projection.is_empty() { return None; }
            if mutable && arg == tmp { return Some(*i); }
            let at = self.unique(arg.local)?;
            let [(_, via, kind, _)] = self[&at].inputs.as_slice() else { return None };
            if *kind != if mutable { Kind::Mutable } else { Kind::Shared } { return None; }
            (via.local == tmp.local && via.projection == [EndProjection::Deref]).then_some(*i)
        });
        let i = matches.next()?;
        matches.next().is_none().then_some(i)
    }
    pub(crate) fn single_input(&self, call: Location) -> Option<Option<bool>> {
        let e = self.get(&call)?;
        let [(_, _, _, kind)] = e.inputs.as_slice() else {
            return None;
        };
        (e.arity == 1).then_some(*kind)
    }
    pub(crate) fn alternative_field(&self, stores: &[Location]) -> bool {
        let mut source = None;
        let mut fields = BTreeSet::new();
        for at in stores {
            let Some(e) = self.get(at) else { return false };
            let [(_, p, Kind::Move, _)] = e.inputs.as_slice() else {
                return false;
            };
            if p.projection.is_empty() || source.replace(p.local).is_some_and(|old| old != p.local) {
                return false;
            }
            fields.insert(&p.projection);
        }
        fields.len() > 1
    }
    pub(crate) fn swapped(&self, store: Location, src: &PlaceId) -> bool {
        let Some(e) = self.get(&store) else { return false };
        let [(_, p, Kind::Move, _)] = e.inputs.as_slice() else {
            return false;
        };
        let [EndProjection::Field(i)] = p.projection.as_slice() else {
            return false;
        };
        let mut positions = BTreeSet::new();
        for at in self.defs(p.local) {
            let def = &self[&at];
            if def.aggregate.is_none() {
                return false;
            }
            let Some((j, ..)) = def
                .inputs
                .iter()
                .find(|(_, s, k, _)| *k == Kind::Move && self.forwarded(s.clone()) == *src)
            else {
                return false;
            };
            positions.insert(*j);
        }
        positions.len() > 1 && positions.contains(i)
    }
    /// A single direct aggregate store. Component numbering includes
    /// literal arguments, which have no corresponding place.
    pub(crate) fn component(
        &self,
        at: Location,
        base: &PlaceId,
        parts: &[crate::facts::value_flow::ReturnPart],
    ) -> Option<PlaceId> {
        use crate::facts::value_flow::ReturnPart::*;
        let mut place = base.clone();
        if !place.projection.is_empty() || parts.is_empty() {
            return Some(place);
        }
        let [part] = parts else { return None };
        let event = self.get(&at)?;
        let field = match part {
            Field(i, ..) | Array(i) | Tuple(i) => *i,
            Variant(name, i, _) => {
                if event.variant.as_ref() != Some(name) {
                    return None;
                }
                place.projection.extend_from_slice(event.aggregate.as_ref()?);
                *i
            }
        };
        place.projection.push(EndProjection::Field(field));
        Some(place)
    }
}
