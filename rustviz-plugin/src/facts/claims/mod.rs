//! Owned, body-local truth behind a clause. Marks locate observations,
//! predicates partition them and only Stated describes existing wording.
//! Ids are local to this compilation. No dependency on layout or text.

/// Ordered draw-model branch/arm pairs. Wording only, never a guard.
pub use super::draw_model::Leg;
pub use super::draw_model::sites::{EdgeId, SiteId};
pub use super::effects::BodyId;
use super::{
    draw_model::BodyModel, EndProjection, LoanInfo, PlaceId,
};
use rustc_middle::mir::{Local, Location};
use std::collections::BTreeSet;
mod access;
pub(crate) mod exposures;
pub(crate) mod loans;
pub(crate) mod stated;
pub(crate) fn computed() -> bool {
    std::env::var_os("RV3_CLAIMS_COMPUTED").is_some_and(|v| v == "last_use")
}
pub(crate) fn export() -> bool {
    computed() || ["RV3_ORACLE", "RV3_CONTRACT"].iter().any(|key| std::env::var_os(key).is_some_and(|v| v == "1"))
}


/// Existing compiler loan inventory, indexed by borrowck loan number.
pub type LoanTable = Vec<LoanInfo>;
/// Index into BodyModel::arrow_records (producer occurrence).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ArrowId(pub u32);
/// Body-local drawing lane. Never a decision or feasibility condition.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct LaneId(pub u32);
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MarkRef {
    DotInput(SiteId),
    DotEffect(SiteId),
    DotOutput(SiteId),
    Arrival { site: SiteId, incoming: EdgeId },
    Departure { site: SiteId, outgoing: EdgeId },
    Stroke { lane: LaneId, from: SiteId, to: SiteId },
    /// A physical segment whose endpoints survive a layout split or
    /// merge without a unique parent lane. No inferred arm restriction.
    Piece { from:SiteId, to:SiteId },
    Arrow(ArrowId),
    /// MIR occurrence retained by an individual clause, even on a folded mark.
    Operand(Location),
    JoinSummary(SiteId),
}





/// One claim within a body, assigned in deterministic production order.
#[derive(Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
pub struct ClaimId(pub BodyId, pub u32);
/// Body-local transfer inventory index.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TransferId(pub usize);
pub mod fam1 {
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum P {
        End,
        Stops,
        Held,
        Continues,
        Origin,
        LastHolderUse,
        InUse,
        OtherPath,
        ChainOrigin,
        AlreadyOver,
        Received,
        LastUse,
        UsedAgain,
    }
}
pub mod fam2;
