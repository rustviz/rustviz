//! Staged dot-clause generation for `Ctx::dot` in `single.rs`.
//!
//! Splits `Ctx::dot` into typed stages: boundary/drop setup, structural marks,
//! pre-effect transfer/construction flags, per-`EffectKind` handlers (Init, Move,
//! Copy, Borrow with 5 sub-stages, BorrowEnd/HoldEnd with 5 sub-stages, Drop),
//! normal scope-end clauses, part-move and exit-condition notes, early-exit/diverging
//! clauses, and fallbacks/finalization.

use super::*;

impl LineMeta {
    // The primary lend/end clause precedes its explanatory clauses.
    pub(super) fn loan_token(&mut self, token: String) {
        if let Some(main) = self.clauses.first_mut() {
            main.tokens.0.push(token);
        } else {
            self.tokens.push(token);
        }
    }
}

impl<'a> Ctx<'a> {

}
