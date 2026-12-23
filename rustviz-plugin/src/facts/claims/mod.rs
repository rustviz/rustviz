//! Owned, body-local truth behind a clause. Marks locate observations,
//! predicates partition them and only Stated describes existing wording.
//! Ids are local to this compilation. No dependency on layout or text.

use super::{
    draw_model::BodyModel, EndProjection, PlaceId,
};
use rustc_middle::mir::{Local, Location};
use std::collections::BTreeSet;
mod access;
pub(crate) mod exposures;
pub(crate) mod stated;







pub mod fam1 {
}
pub mod fam2;
