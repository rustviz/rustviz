//! Decide which relation to describe before generating prose. Follow only
//! simple MIR forwarding assignments, keeping field reads and reborrows
//! distinct. A join is not a unique forwarding assignment.
use super::*;

impl Operands {


    pub(crate) fn defs(&self, l: Local) -> impl Iterator<Item = Location> + '_ {
        self.iter()
            .filter_map(move |(&at, e)| (e.dest.as_ref() == Some(&PlaceId::local(l))).then_some(at))
    }
    pub(super) fn unique(&self, l: Local) -> Option<Location> {
        let mut it = self.defs(l);
        let at = it.next()?;
        it.next().is_none().then_some(at)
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

    pub(crate) fn variant(&self, at: Location) -> Option<&str> {
        self.get(&at)?.variant.as_deref()
    }
}
