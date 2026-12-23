//! Loan queries on the frozen body. A location in live is an entry
//! point. Along an edge P -> Q the live-after test therefore samples Q.
//! Region membership alone does not establish that an issue ran.
use super::*;
use std::collections::BTreeMap;

#[derive(Debug, Default, Clone)]
pub(crate) struct Trace {
    pub place: Option<PlaceId>,
    pub parents: BTreeSet<usize>,
    pub live: BTreeSet<Location>,
    pub uses: BTreeMap<Location, BTreeSet<Local>>,
}

