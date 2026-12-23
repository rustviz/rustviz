//! Point operands carried with their own producer clause. Allocate their
//! IDs separately so adding a point proof doesn't renumber solver claims.
use super::*;
use rustc_middle::mir::{Local, Location};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy)]
pub(crate) enum Point {
    Caller,
    Parameter,
    Issue(usize),
}
impl Point {
    pub(crate) fn token(self, body: &SingleBody, local: Local, slot: &str, at: Location) -> String {
        let point = (
            self,
            body.function.body.index.as_u32(),
            local.as_u32(),
            slot,
            format!("{at:?}"),
        );
        format!("@point:{}", serde_json::to_string(&point).unwrap())
    }
}

