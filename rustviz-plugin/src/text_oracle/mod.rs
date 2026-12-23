//! The same independent checker as the corpus oracle, on this rustc
//! invocation's MIR. The separate test driver repeats the check on the
//! emitted panels using a fresh compilation.
pub(crate) mod v2;
mod paths;
mod surface;
mod witness;
include!("claims.rs");

