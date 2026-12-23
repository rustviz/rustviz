//! Whole binding propositions. Carry compiler identities from the producer
//! through folding, just as for borrow points. A stroke carries a separate
//! obligation for each contributing run, including unresolved ones.
use super::*;
use rustc_middle::mir::{Local};

impl Binding {
    pub(crate) fn fields(place: &crate::facts::schema::PlaceId) -> Option<Vec<usize>> {
        use crate::facts::schema::EndProjection;
        place
            .projection
            .iter()
            .map(|p| match p {
                EndProjection::Field(i) => Some(*i),
                _ => None,
            })
            .collect()
    }

    pub(crate) fn token(self, body: &SingleBody, local: Local, slot: &str) -> String {
        body.claims.as_ref().map_or_else(String::new, |reg| {
            reg.binding(&body.model, self, local, slot)
        })
    }
}

