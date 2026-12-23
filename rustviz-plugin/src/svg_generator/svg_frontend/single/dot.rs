//! Staged dot-clause generation for `Ctx::dot` in `single.rs`.
//!
//! Splits `Ctx::dot` into typed stages: boundary/drop setup, structural marks,
//! pre-effect transfer/construction flags, per-`EffectKind` handlers (Init, Move,
//! Copy, Borrow with 5 sub-stages, BorrowEnd/HoldEnd with 5 sub-stages, Drop),
//! normal scope-end clauses, part-move and exit-condition notes, early-exit/diverging
//! clauses, and fallbacks/finalization.

use super::*;

impl LineMeta {
}

