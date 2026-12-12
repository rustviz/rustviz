//! orc2: rustc's NLL facts as ground truth for what the timeline's
//! tooltips say about *who holds a borrow* (`RV3_ORACLE=1`, test
//! `corpus_holder_claims_hold` in `corpus.rs`).
//!
//! The drawing oracle (`oracle.rs`) checks drawn states by compiling
//! probes. This one checks the explanations: whole-program reviews found
//! false "last used by X" / "X held this borrow" / "keeps A borrowed while
//! X is in use" sentences in 14–26% of programs. Each program is compiled
//! once more as an edition-2024 lib with the pinned nightly and
//! `-Zdump-mir=nll -Zidentify-regions -Znll-facts` (the same body the
//! plugin reads: its loan ids below borrowck's count are rustc's
//! `BorrowIndex`es, and its locations are the body's). From that run:
//!
//! - a loan's **region** (`| bwK: issued at … in '?r` and `'?r`'s inferred
//!   value): the points where rustc keeps the loan live;
//! - its **holders**: the locals whose types carry a region the loan's
//!   region reaches through the outlives constraints (`'?a: '?b` lets a
//!   loan in `'?a` flow into `'?b`; never through a universal region);
//! - **uses** of each local (`var_used_at`, plus `var_dropped_at` for a
//!   local whose drop reads a region, `drop_of_var_derefs_origin`) on the
//!   control-flow graph (`cfg_edge`, unwind paths left out);
//! - each point's source line (the statement spans of the dump; a point
//!   inside a macro's expansion gets the range between the lines of the
//!   points around it), the debug names of locals, and which names the
//!   student wrote (the name is on its declaration's line).
//!
//! The claims, parsed from every tooltip (`data-tooltip-text`; the
//! element's `data-rv-stmt` tags give the loans and the end edges
//! `BorrowEnd@p~q/loanK` of the element, so a claim holds if it holds for
//! one of them). A claim is checked in the innermost body around its row
//! that has the holder, preferring one where the holder is a local of its
//! own over a closure that captures it:
//!
//! | sentence | check | true when (for some tagged loan rustc tracks) |
//! |---|---|---|
//! | "This borrow was last used at Ln by X on this path", "The borrow ended after X's last use at Ln", "X's … borrow ended after its last use at Ln" | `holder-last-use` | X holds the loan, and walking back from the end point `p` to the loan's issue, the nearest use by X or another named holder is X's, on line Ln (a `FakeRead` of a `let`'s new binding is not another holder's use) |
//! | "X held this borrow." | `holder-held` | X holds the loan |
//! | "The borrow ended here; its holder X doesn't use it again on this path", "X doesn't use this borrow again on this path" | `holder-done` | X holds the loan, and X doesn't use it again inside its region after the end edge `p~q` (forward from `q`) |
//! | "The borrow checker keeps A borrowed while X is in use", "A stays borrowed while X is in use" | `holder-in-use` | a loan of A flows into X (for `*A` / "the data behind A" / "what A points to": a loan that A holds or of `*A`, or A's own region flows into X) |
//! | the same, on a column other than X's | `holder-in-use-here` | X is used at or after the element's row (a segment: after its first row) |
//!
//! "Uses", not liveness: a local that a later branch reads is live on a
//! path that never reads it. Uses are of whole locals, as rustc counts
//! them (a use of `copy.1` keeps `copy.0`'s loan live).
//!
//! **Skipped** (counted, never reported): a sentence whose element tags
//! no loan, or only loans rustc doesn't track (a parameter's caller loan,
//! a shared reborrow through `&`); a claim false for every tracked loan
//! when the element also ends untracked ones; a holder or lender that
//! isn't a local of the body (`the value inside o`, `(temporary)`); a
//! lender with no loan in the body; a loan that flows into a closure
//! (its region requirements aren't in the dump). "On this path" is judged
//! on the end edge's path backwards; "at or after the row" is judged on
//! lines and loops, not per path, so both lean towards passing a claim.
//!
//! Each compile is cached by the source and toolchain, as a compact
//! extract, under `$RV_ORACLE_CACHE` (default `<target>/tmp/rv-oracle-cache`).
//!
//! `KNOWN_HOLDER_FAILURES` lists what the branch gets wrong today, each
//! with its cause. A new violation fails, and so does a listed one that no
//! longer happens or is no longer tested (chk1's rules).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::hash::{Hash, Hasher};
use std::path::Path;
use std::process::Command;

pub const HOLDER_CHECKS: &[(&str, &str)] = &[
    ("holder-last-use",
     "a tooltip says the borrow was last used at Ln by X, but rustc's facts disagree: X never holds the loan, \
      or walking back from the end of the loan's region the last use of it is not X's on Ln"),
    ("holder-held",
     "a tooltip says X held this borrow, but no outlives constraint carries the loan into X's type"),
    ("holder-done",
     "a tooltip says X doesn't use this borrow again, but X uses it later inside the loan's region"),
    ("holder-in-use",
     "a tooltip says A stays borrowed while X is in use, but no loan of A flows into X"),
    ("holder-in-use-here",
     "on another column, a tooltip says A stays borrowed while X is in use, but X is never used at or \
      after that row"),
    ("holder-error",
     "the program couldn't be compiled for its NLL facts (an error in the oracle or its setup); never \
      listed as known"),
];

/// Violations the branch has today: (snippet, check, row, column, claim,
/// cause). The claim is the sentence as parsed (see `Claim::text`); the
/// cause names the class in the orc2 report.
pub const KNOWN_HOLDER_FAILURES: &[(&str, &str, u32, &str, &str, &str)] = &[
    // orc2 (12-11): the first full run on intR45 (f2170c44), 138 violations in 51 programs, by cause.
    // C1 (holder-last-use): the sentence names a field's last use (copy.0, p.inner.r, t.0), but rustc counts uses of
    // the whole local: a use of another field (copy.1) keeps the loan live (probe: a conflicting use between the two
    // rows is E0502/E0499 "later used" at the second). The end is drawn where rustc ends it; the reason is wrong.
    ("aggregate_hold_end_1941", "holder-last-use", 22, "a", "The borrow ended after copy.0's last use at L21 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 22, "copy", "The borrow ended after copy.0's last use at L21 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 22, "copy", "copy.0's shared borrow ended after its last use at L21 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 38, "a", "The borrow ended after copy.first's last use at L37 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 38, "copy", "The borrow ended after copy.first's last use at L37 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 38, "copy", "copy.first's shared borrow ended after its last use at L37 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 51, "a", "The borrow ended after copy.0's last use at L50 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 51, "b", "The borrow ended after copy.0's last use at L50 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 51, "copy", "copy.0's shared borrow ended after its last use at L50 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 51, "copy.0", "copy.0's shared borrow ended after its last use at L50 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 86, "a", "The borrow ended after copy.0's last use at L85 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 86, "b", "The borrow ended after copy.0's last use at L85 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 86, "copy", "copy.0's shared borrow ended after its last use at L85 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 86, "copy.0", "copy.0's shared borrow ended after its last use at L85 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 104, "a", "The borrow ended after copy.0's last use at L103 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 104, "b", "The borrow ended after copy.0's last use at L103 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 104, "copy", "copy.0's shared borrow ended after its last use at L103 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 104, "copy.0", "copy.0's shared borrow ended after its last use at L103 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 113, "copy", "The borrow ended after copy.0's last use at L112 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 113, "copy", "copy.0's shared borrow ended after its last use at L112 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 113, "data", "The borrow ended after copy.0's last use at L112 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 130, "a", "The borrow ended after copy.0's last use at L129 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 130, "copy", "The borrow ended after copy.0's last use at L129 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 130, "copy", "copy.0's shared borrow ended after its last use at L129 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 176, "a", "The borrow ended after copy.0's last use at L175 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 176, "copy", "The borrow ended after copy.0's last use at L175 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 176, "copy", "copy.0's shared borrow ended after its last use at L175 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 176, "copy.0", "copy.0's shared borrow ended after its last use at L175 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 199, "data", "The borrow ended after moved.0's last use at L198 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 199, "moved", "The borrow ended after moved.0's last use at L198 on this path", "C1 whole-local"),
    ("aggregate_hold_end_1941", "holder-last-use", 199, "moved", "moved.0's mutable borrow ended after its last use at L198 on this path", "C1 whole-local"),
    ("assign_branch_reborrow_holder_1482", "holder-last-use", 104, "a", "The borrow ended after t.0's last use at L103 on this path", "C1 whole-local"),
    ("assign_branch_reborrow_holder_1482", "holder-last-use", 104, "b", "The borrow ended after t.0's last use at L103 on this path", "C1 whole-local"),
    ("assign_branch_reborrow_holder_1482", "holder-last-use", 104, "t", "t.0's mutable borrow ended after its last use at L103 on this path", "C1 whole-local"),
    ("assign_branch_reborrow_holder_1482", "holder-last-use", 104, "t.0", "t.0's mutable borrow ended after its last use at L103 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_call", "holder-last-use", 42, "p", "p.inner.r's mutable borrow ended after its last use at L41 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_call", "holder-last-use", 42, "p.inner.r", "p.inner.r's mutable borrow ended after its last use at L41 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_call", "holder-last-use", 42, "u", "The borrow ended after p.inner.r's last use at L41 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_call", "holder-last-use", 42, "v", "The borrow ended after p.inner.r's last use at L41 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_var", "holder-last-use", 36, "p", "The borrow ended after p.inner.r's last use at L35 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_var", "holder-last-use", 36, "p", "p.inner.r's mutable borrow ended after its last use at L35 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_var", "holder-last-use", 36, "p.inner.r", "p.inner.r's mutable borrow ended after its last use at L35 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_var", "holder-last-use", 36, "u", "The borrow ended after p.inner.r's last use at L35 on this path", "C1 whole-local"),
    ("borrow_struct_field_overwrite_var", "holder-last-use", 36, "v", "The borrow ended after p.inner.r's last use at L35 on this path", "C1 whole-local"),
    ("field_two_lenders_arms_1354", "holder-last-use", 28, "s1", "The borrow ended after t.0's last use at L27 on this path", "C1 whole-local"),
    ("field_two_lenders_arms_1354", "holder-last-use", 28, "s2", "The borrow ended after t.0's last use at L27 on this path", "C1 whole-local"),
    ("field_two_lenders_arms_1354", "holder-last-use", 28, "t", "The borrow ended after t.0's last use at L27 on this path", "C1 whole-local"),
    ("field_two_lenders_arms_1354", "holder-last-use", 28, "t", "t.0's mutable borrow ended after its last use at L27 on this path", "C1 whole-local"),
    ("pattern_struct_ref_field", "holder-last-use", 28, "s", "The borrow ended after w.l's last use at L27 on this path", "C1 whole-local"),
    ("pattern_struct_ref_field", "holder-last-use", 28, "w", "The borrow ended after w.l's last use at L27 on this path", "C1 whole-local"),
    ("pattern_struct_ref_field", "holder-last-use", 28, "w", "w.l's shared borrow ended after its last use at L27 on this path", "C1 whole-local"),
    ("rv3_call_holders", "holder-last-use", 45, "a", "The borrow ended after slots.first's last use at L44 on this path", "C1 whole-local"),
    ("rv3_call_holders", "holder-last-use", 45, "slots", "slots.first's shared borrow ended after its last use at L44 on this path", "C1 whole-local"),
    ("rv3_call_holders", "holder-last-use", 45, "slots.first", "slots.first's shared borrow ended after its last use at L44 on this path", "C1 whole-local"),
    ("struct_update_ref_field_1126", "holder-last-use", 14, "a", "The borrow ended after s2.r's last use at L13 on this path", "C1 whole-local"),
    ("struct_update_ref_field_1126", "holder-last-use", 14, "s2", "The borrow ended after s2.r's last use at L13 on this path", "C1 whole-local"),
    ("struct_update_ref_field_1126", "holder-last-use", 14, "s2", "s2.r's mutable borrow ended after its last use at L13 on this path", "C1 whole-local"),
    // C2 (holder-last-use): another named holder uses the loan after X's last use (b at L9 in aliasing2: b's single
    // lifetime covers the reference it held before); the borrow ended after that holder's use, not X's.
    ("aliasing2", "holder-last-use", 9, "x", "The borrow ended after a's last use at L8 on this path", "C2 later holder"),
    ("borrow_end_nll", "holder-last-use", 21, "p", "The borrow ended after hold's last use at L20 on this path", "C2 later holder"),
    ("borrow_end_nll", "holder-last-use", 33, "a", "The borrow ended after h's last use at L32 on this path", "C2 later holder"),
    ("borrow_end_nll", "holder-last-use", 60, "x", "The borrow ended after m's last use at L59 on this path", "C2 later holder"),
    ("borrow_struct_moved_holder", "holder-last-use", 84, "p", "The borrow ended after hold's last use at L83 on this path", "C2 later holder"),
    ("known_bugs/1625_repoint_live_reborrow", "holder-last-use", 10, "y", "The borrow ended after r's last use at L9 on this path", "C2 later holder"),
    ("known_bugs/1625_repoint_live_reborrow", "holder-last-use", 23, "new", "The borrow ended after cursor's last use at L22 on this path", "C2 later holder"),
    ("repoint_review", "holder-last-use", 55, "c", "The borrow ended after r's last use at L54 on this path", "C2 later holder"),
    ("rv3_1957_shared_payload_swap", "holder-last-use", 25, "a", "The borrow ended after left's last use at L20 on this path", "C2 later holder"),
    ("rv3_1957_shared_payload_swap", "holder-last-use", 25, "left", "left's shared borrow ended after its last use at L20 on this path", "C2 later holder"),
    ("rv3_release_occurrences", "holder-last-use", 33, "a", "The borrow ended after old's last use at L32 on this path", "C2 later holder"),
    // C3 (holder-done): "This loan no longer restricts access to r. The borrow ended here; its holder X doesn't use it
    // again": r is reassigned or goes out of scope, which kills rustc's loan of *r, but X (a reborrow of it) uses it
    // later inside the loan's region; the borrow goes on.
    ("assign_block_reborrow_1486", "holder-done", 44, "r3", "its holder y doesn't use it again on this path", "C3 killed reborrow"),
    ("assign_branch_reborrow_holder_1482", "holder-done", 43, "r2", "its holder y doesn't use it again on this path", "C3 killed reborrow"),
    ("assign_branch_reborrow_holder_1482", "holder-done", 82, "r", "its holder y doesn't use it again on this path", "C3 killed reborrow"),
    ("known_bugs/1625_repoint_live_reborrow", "holder-done", 8, "r", "its holder a doesn't use it again on this path", "C3 killed reborrow"),
    ("known_bugs/1625_repoint_live_reborrow", "holder-done", 21, "cursor", "its holder first doesn't use it again on this path", "C3 killed reborrow"),
    ("p4_reference_segments", "holder-done", 20, "r", "its holder old doesn't use it again on this path", "C3 killed reborrow"),
    ("p4_reference_segments", "holder-done", 68, "slot", "its holder kept doesn't use it again on this path", "C3 killed reborrow"),
    ("p4_reference_segments", "holder-done", 118, "slot", "its holder old doesn't use it again on this path", "C3 killed reborrow"),
    ("p4_replay_review", "holder-done", 6, "r", "its holder old doesn't use it again on this path", "C3 killed reborrow"),
    ("reborrow_outlives_repoint_1182", "holder-done", 13, "r", "its holder first doesn't use it again on this path", "C3 killed reborrow"),
    ("reborrow_outlives_repoint_1182", "holder-done", 60, "w", "its holder kept doesn't use it again on this path", "C3 killed reborrow"),
    ("ref_column_styles_1860", "holder-done", 35, "w", "its holder kept doesn't use it again on this path", "C3 killed reborrow"),
    // C4 (holder-in-use-here): on the lender's column, "A stays borrowed while X is in use" on a row after X's last use
    // (X was moved or copied into another holder, or is never used); another holder keeps A borrowed there.
    ("aggregate_hold_end_1941", "holder-in-use-here", 113, "data", "The borrow checker keeps data borrowed while pair is in use", "C4 holder moved on"),
    ("aggregate_hold_end_1941", "holder-in-use-here", 186, "a", "a stays borrowed while r is in use", "C4 holder moved on"),
    ("aggregate_hold_end_1941", "holder-in-use-here", 199, "data", "The borrow checker keeps data borrowed while y is in use", "C4 holder moved on"),
    ("aggregate_operand_loans_1657", "holder-in-use-here", 12, "x", "x stays borrowed while p is in use", "C4 holder moved on"),
    ("aggregate_operand_loans_1657", "holder-in-use-here", 26, "x", "x stays borrowed while p is in use", "C4 holder moved on"),
    ("aggregate_operand_loans_1657", "holder-in-use-here", 26, "y", "y stays borrowed while q is in use", "C4 holder moved on"),
    ("arm_binding_value_1327", "holder-in-use-here", 34, "s4", "s4 stays borrowed while o4 is in use", "C4 holder moved on"),
    ("arm_binding_value_1327", "holder-in-use-here", 41, "s5", "s5 stays borrowed while o5 is in use", "C4 holder moved on"),
    ("assign_branch_struct_fields_1483", "holder-in-use-here", 30, "b", "The borrow checker keeps b borrowed while r is in use", "C4 holder moved on"),
    ("assign_branch_struct_fields_1483", "holder-in-use-here", 92, "a", "a stays borrowed while p is in use", "C4 holder moved on"),
    ("assign_branch_struct_fields_1483", "holder-in-use-here", 96, "b", "b stays borrowed while q is in use", "C4 holder moved on"),
    ("assign_branch_struct_fields_1483", "holder-in-use-here", 97, "b", "The borrow checker keeps b borrowed while q is in use", "C4 holder moved on"),
    ("assign_branch_vec_holder_1477", "holder-in-use-here", 33, "a", "a stays borrowed while q is in use", "C4 holder moved on"),
    ("basic_match2", "holder-in-use-here", 16, "x", "x stays borrowed while z.0 is in use", "C4 holder moved on"),
    ("cn1_census_producers", "holder-in-use-here", 32, "a", "a stays borrowed while pair is in use", "C4 holder moved on"),
    ("cn1_census_producers", "holder-in-use-here", 32, "b", "b stays borrowed while pair is in use", "C4 holder moved on"),
    ("ctor_cond_ref_value_1472", "holder-in-use-here", 45, "s2", "s2 stays borrowed while rm is in use", "C4 holder moved on"),
    ("edition2024/opaque_fork_end_1884", "holder-in-use-here", 14, "v", "v stays borrowed while r is in use", "C4 holder moved on"),
    ("edition2024/progen_1906_2711_remaining_03", "holder-in-use-here", 4, "v", "v stays borrowed while e is in use", "C4 holder moved on"),
    ("holder_return_clear_of_leg_1476", "holder-in-use-here", 11, "a", "a stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_return_clear_of_leg_1476", "holder-in-use-here", 11, "b", "b stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_return_clear_of_leg_1476", "holder-in-use-here", 20, "a", "a stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_return_clear_of_leg_1476", "holder-in-use-here", 20, "b", "b stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_return_clear_of_leg_1476", "holder-in-use-here", 22, "a", "a stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_return_clear_of_leg_1476", "holder-in-use-here", 22, "b", "b stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_scrutinee_1447", "holder-in-use-here", 11, "v", "v stays borrowed while it is in use", "C4 holder moved on"),
    ("holder_scrutinee_1447", "holder-in-use-here", 22, "v", "v stays borrowed while it is in use", "C4 holder moved on"),
    ("holder_tuple_literal_1459", "holder-in-use-here", 11, "a", "a stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_tuple_literal_1459", "holder-in-use-here", 11, "b", "b stays borrowed while pair is in use", "C4 holder moved on"),
    ("holder_tuple_literal_1459", "holder-in-use-here", 34, "e", "e stays borrowed while r is in use", "C4 holder moved on"),
    ("holder_tuple_literal_1459", "holder-in-use-here", 34, "g", "g stays borrowed while r is in use", "C4 holder moved on"),
    ("iter_mut_holder_1399", "holder-in-use-here", 47, "refs", "refs stays borrowed while it3 is in use", "C4 holder moved on"),
    ("joined_call_histories_1884", "holder-in-use-here", 12, "a", "a stays borrowed while ra is in use", "C4 holder moved on"),
    ("joined_call_histories_1884", "holder-in-use-here", 13, "b", "b stays borrowed while rb is in use", "C4 holder moved on"),
    ("known_bugs/1715_nested_downgrade", "holder-in-use-here", 37, "d", "d stays borrowed while held is in use", "C4 holder moved on"),
    ("known_bugs/1732_stored_loan_kinds", "holder-in-use-here", 34, "e", "e stays borrowed while x is in use", "C4 holder moved on"),
    ("known_bugs/1823_shared_ref_of_mut_hedge", "holder-in-use-here", 30, "a18", "a18 stays borrowed while r18 is in use", "C4 holder moved on"),
    ("known_bugs/1823_shared_ref_of_mut_hedge", "holder-in-use-here", 61, "a23", "a23 stays borrowed while r23 is in use", "C4 holder moved on"),
    ("let_else_holder_1446", "holder-in-use-here", 9, "v", "v stays borrowed while p is in use", "C4 holder moved on"),
    ("let_else_holder_return_1458", "holder-in-use-here", 33, "u", "u stays borrowed while o is in use", "C4 holder moved on"),
    ("oneline_if_repoint_1188", "holder-in-use-here", 45, "o", "o stays borrowed while x is in use", "C4 holder moved on"),
    ("param_writes_1046", "holder-in-use-here", 15, "s", "s stays borrowed while r is in use", "C4 holder moved on"),
    ("pattern_let_else_struct_ref", "holder-in-use-here", 13, "t", "t stays borrowed while p is in use", "C4 holder moved on"),
    ("pattern_mutref_field_iflet", "holder-in-use-here", 5, "s", "s stays borrowed while p is in use", "C4 holder moved on"),
    ("pattern_ref_field_iflet", "holder-in-use-here", 5, "s", "s stays borrowed while p.part is in use", "C4 holder moved on"),
    ("reassign_same_loan_1497_1517", "holder-in-use-here", 34, "b", "what b points to stays immutably borrowed while a is in use", "C4 holder moved on"),
    ("repoint_copy_kind_1521", "holder-in-use-here", 20, "r2", "what r2 points to stays immutably borrowed while r is in use", "C4 holder moved on"),
    ("repoint_review", "holder-in-use-here", 73, "c", "c stays borrowed while p is in use", "C4 holder moved on"),
    ("rv3_1957_shared_payload_swap", "holder-in-use-here", 105, "a", "a stays borrowed while outer is in use", "C4 holder moved on"),
    ("rv3_1957_shared_payload_swap", "holder-in-use-here", 107, "a", "a stays borrowed while outer is in use", "C4 holder moved on"),
    ("rv3_1957_shared_payload_swap", "holder-in-use-here", 117, "a", "a stays borrowed while slot is in use", "C4 holder moved on"),
    ("rv3_1957_shared_payload_swap", "holder-in-use-here", 119, "a", "a stays borrowed while slot is in use", "C4 holder moved on"),
    ("rv3_let_else_nested_ends", "holder-in-use-here", 12, "v", "v stays borrowed while p is in use", "C4 holder moved on"),
    ("shared_iter_loop_1081", "holder-in-use-here", 37, "p", "p stays borrowed while r is in use", "C4 holder moved on"),
    ("straight_display_windows_1966", "holder-in-use-here", 146, "trace", "The borrow checker keeps trace borrowed while _guard is in use", "C4 holder moved on"),
    ("vfix6_stored_reference_alternatives", "holder-in-use-here", 61, "o", "o stays borrowed while pair is in use", "C4 holder moved on"),
    ("vfix6_stored_reference_alternatives", "holder-in-use-here", 61, "p", "p stays borrowed while pair is in use", "C4 holder moved on"),
    // C5 (holder-in-use): "keeps *h.raw borrowed": a reborrow through a raw pointer; rustc tracks no loan of *h.raw.
    ("rv3_part_loan_arms", "holder-in-use", 24, "raw", "The borrow checker keeps *h.raw borrowed while raw is in use", "C5 raw pointer"),
];

// ─── rustc's NLL facts ──────────────────────────────────────────────

type Loc = (u32, u32);

#[derive(Debug, Clone)]
struct Borrow {
    at: Loc,
    region: u32,
    /// The local the borrowed place starts from, and whether the place
    /// goes through a deref of it.
    base: Option<u32>,
    deref: bool,
}

#[derive(Debug, Default)]
pub struct Body {
    name: String,
    /// Each statement's source lines; a macro's point: the range of lines
    /// around it. `None`: unknown.
    lines: HashMap<Loc, (u32, u32)>,
    /// Every statement and terminator.
    locs: HashSet<Loc>,
    own_line: HashSet<Loc>,
    extent: Option<(u32, u32)>,
    regions: HashMap<u32, HashSet<Loc>>,
    cons: HashMap<u32, Vec<u32>>,
    universal: HashSet<u32>,
    borrows: BTreeMap<u32, Borrow>,
    debug: HashMap<String, BTreeSet<u32>>,
    user: HashSet<u32>,
    /// Names bound to a local of the body itself (not a closure's capture).
    direct: HashSet<String>,
    closures: HashSet<u32>,
    origins: HashMap<u32, HashSet<u32>>,
    uses: HashMap<Loc, HashSet<u32>>,
    /// `FakeRead`s: a `let`'s check of its own binding, not a read of it.
    fake_reads: HashSet<Loc>,
    succ: HashMap<Loc, Vec<Loc>>,
    pred: HashMap<Loc, Vec<Loc>>,
}

const FILE: &str = "rv_orc2.rs";

/// The NLL facts of every body of `src`, cached.
pub fn nll_bodies(src: &str) -> Result<Vec<Body>, String> {
    let tc = super::oracle::toolchain();
    let mut h = std::collections::hash_map::DefaultHasher::new();
    ("rv-orc2-3", tc.as_str(), super::oracle::rustc_version(), src).hash(&mut h);
    let key = format!("orc2-{:016x}{:08x}", h.finish(), src.len());
    let dir = super::oracle::cache_dir();
    let cached = dir.join(format!("{key}.txt"));
    if let Ok(text) = std::fs::read_to_string(&cached) {
        return Ok(parse_extract(&text));
    }
    let tmp = tempfile::tempdir().map_err(|e| e.to_string())?;
    std::fs::write(tmp.path().join(FILE), src).map_err(|e| e.to_string())?;
    let out = Command::new("rustc")
        .args(["--edition", "2024", "--crate-type", "lib", "--emit=metadata", "-A", "warnings",
               "--crate-name", "rv_orc2", "-C", "debug-assertions=on", "-C", "overflow-checks=on",
               "-Zdump-mir=nll", "-Zdump-mir-dir=mir", "-Zdump-mir-graphviz=no", "-Zidentify-regions",
               "-Znll-facts", "-Znll-facts-dir=facts", FILE])
        .current_dir(tmp.path())
        .env("RUSTUP_TOOLCHAIN", &tc)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .map_err(|e| format!("run rustc: {e}"))?;
    if !out.status.success() {
        return Err(format!("rustc failed: {}", String::from_utf8_lossy(&out.stderr).chars().take(400).collect::<String>()));
    }
    let text = extract(tmp.path(), src)?;
    let _ = std::fs::create_dir_all(&dir);
    let part = dir.join(format!("{key}.{}.{:?}.tmp", std::process::id(), std::thread::current().id()));
    if std::fs::write(&part, &text).is_ok() {
        let _ = std::fs::rename(&part, &cached);
    }
    Ok(parse_extract(&text))
}

/// `Start(bb3[4])` / `Mid(bb3[4])` -> (mid, (3, 4)).
fn point(s: &str) -> Option<(bool, Loc)> {
    let s = s.trim().trim_matches('"');
    let (mid, rest) = if let Some(r) = s.strip_prefix("Mid(") { (true, r) } else { (false, s.strip_prefix("Start(")?) };
    let (bb, rest) = rest.strip_prefix("bb")?.split_once('[')?;
    let i = rest.split(']').next()?;
    Some((mid, (bb.parse().ok()?, i.parse().ok()?)))
}

fn num_after(s: &str, prefix: &str) -> Option<u32> {
    let r = s.trim().trim_matches('"').strip_prefix(prefix)?;
    let n: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
    n.parse().ok()
}

/// The first `_N` in `s`.
fn first_local(s: &str) -> Option<u32> {
    let b = s.as_bytes();
    (0..b.len()).find_map(|i| {
        if b[i] == b'_' && (i == 0 || !(b[i - 1].is_ascii_alphanumeric() || b[i - 1] == b'_')) {
            let n: String = s[i + 1..].chars().take_while(|c| c.is_ascii_digit()).collect();
            if !n.is_empty() && !s[i + 1 + n.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') {
                return n.parse().ok();
            }
        }
        None
    })
}

/// `… at FILE:L1:C1: L2:C2` in a dump comment -> (L1, L2).
fn span_lines(line: &str) -> Option<(u32, u32)> {
    let key = format!(" at {FILE}:");
    let at = line.rfind(&key)?;
    let rest = &line[at + key.len()..];
    let mut parts = rest.split(':');
    let l1: u32 = parts.next()?.trim().parse().ok()?;
    parts.next()?; // C1
    let l2: u32 = parts.next()?.trim().parse().ok()?;
    Some((l1, l2))
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// `name` as a whole word in `line`.
fn has_word(line: &str, name: &str) -> bool {
    line.match_indices(name).any(|(i, _)| {
        !line[..i].ends_with(is_word) && !line[i + name.len()..].starts_with(is_word)
    })
}

/// The dump and facts of each body, reduced to what the checks read, as
/// line-based text (the cache format).
fn extract(dir: &Path, src: &str) -> Result<String, String> {
    let src_lines: Vec<&str> = src.lines().collect();
    let mut out = String::new();
    let mut names: Vec<String> = std::fs::read_dir(dir.join("mir")).map_err(|e| format!("no MIR dump: {e}"))?
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter(|n| n.ends_with(".nll.0.mir"))
        .collect();
    names.sort();
    if names.is_empty() {
        return Err("rustc wrote no NLL dump".into());
    }
    for f in names {
        let key = f.strip_prefix("rv_orc2.").and_then(|r| r.strip_suffix(".-------.nll.0.mir")).ok_or(format!("dump name {f}"))?;
        let text = std::fs::read_to_string(dir.join("mir").join(&f)).map_err(|e| e.to_string())?;
        out.push_str(&format!("@ {key}\n"));
        let mut sec = "";
        let mut blk: Option<u32> = None;
        let mut idx = 0u32;
        let mut cleanup = HashSet::new();
        let mut borrows: Vec<(u32, Loc, u32)> = Vec::new();
        let mut dead: Vec<(Loc, u32)> = Vec::new();
        for line in text.lines() {
            if let Some(s) = line.strip_prefix("| ") {
                if s.starts_with("Inferred Region Values") { sec = "val"; continue; }
                if s.starts_with("Inference Constraints") { sec = "cons"; continue; }
                if s.starts_with("Borrows") { sec = "bw"; continue; }
                if s.starts_with("Free Region Mapping") { sec = "free"; continue; }
                match sec {
                    "val" => {
                        let Some((r, rest)) = s.strip_prefix("'?").and_then(|r| r.split_once(' ')) else { continue };
                        let Some(set) = rest.split_once('{').and_then(|(_, v)| v.rsplit_once('}')).map(|(v, _)| v) else { continue };
                        let mut pts = Vec::new();
                        for el in set.split(", ") {
                            let Some(el) = el.strip_prefix("bb") else { continue };
                            let Some((bb, r)) = el.split_once('[') else { continue };
                            let r = r.trim_end_matches(']');
                            let (a, z) = r.split_once("..=").unwrap_or((r, r));
                            pts.push(format!("{bb}:{a}-{z}"));
                        }
                        out.push_str(&format!("R {r} {}\n", pts.join(" ")));
                    }
                    "cons" => {
                        if let Some((a, rest)) = s.strip_prefix("'?").and_then(|r| r.split_once(": '?")) {
                            if let Some((b, _)) = rest.split_once(' ') {
                                out.push_str(&format!("K {a} {b}\n"));
                            }
                        }
                    }
                    "bw" => {
                        // bwK: issued at bbN[i] in '?r
                        let Some(k) = num_after(s, "bw") else { continue };
                        let Some((_, at)) = s.split_once("issued at ") else { continue };
                        let Some((pt, r)) = at.split_once(" in '?") else { continue };
                        let Some((_, loc)) = point(&format!("Mid({pt})")) else { continue };
                        let Ok(r) = r.trim().parse() else { continue };
                        borrows.push((k, loc, r));
                    }
                    _ => {}
                }
                continue;
            }
            sec = "";
            let t = line.trim();
            if let Some(d) = t.strip_prefix("debug ") {
                if let Some((name, place)) = d.split_once(" => ") {
                    let place = place.split(';').next().unwrap_or("");
                    if let Some(l) = first_local(place) {
                        // A binding the student wrote: its name is on its
                        // declaration's line (a macro's `args` isn't).
                        let user = span_lines(line).and_then(|(l1, _)| src_lines.get(l1 as usize - 1))
                            .is_some_and(|sl| has_word(sl, name.split("__").next().unwrap_or(name)));
                        // A local of its own (`_5`), not a closure's capture (`(*((*_1).0: …))`).
                        let direct = place.trim() == format!("_{l}");
                        out.push_str(&format!("N {name} {l} {} {}\n", user as u8, direct as u8));
                    }
                }
                continue;
            }
            if let Some(d) = t.strip_prefix("let ") {
                let d = d.strip_prefix("mut ").unwrap_or(d);
                if let Some((l, ty)) = d.split_once(": ") {
                    if ty.split("//").next().unwrap_or("").contains("{closure@") {
                        if let Some(n) = num_after(l, "_") {
                            out.push_str(&format!("F {n}\n"));
                        }
                    }
                }
                continue;
            }
            if let Some(b) = line.strip_prefix("    bb") {
                if let Some((n, rest)) = digits(b) {
                    if rest.ends_with('{') {
                        blk = Some(n);
                        idx = 0;
                        if rest.contains("(cleanup)") {
                            cleanup.insert(n);
                        }
                        continue;
                    }
                }
            }
            let Some(bb) = blk else { continue };
            if t == "}" {
                blk = None;
                continue;
            }
            if t.is_empty() || t.starts_with("//") {
                continue;
            }
            match span_lines(line) {
                Some((l1, l2)) => out.push_str(&format!("L {bb} {idx} {l1} {l2}\n")),
                None => out.push_str(&format!("L {bb} {idx} - -\n")),
            }
            let stmt = t.split("//").next().unwrap_or("").trim();
            if stmt.starts_with("FakeRead(") {
                out.push_str(&format!("Z {bb} {idx}\n"));
            }
            for (k, at, _) in &borrows {
                if *at == (bb, idx) {
                    // _N = &'?r [mut |fake shallow |raw const ]PLACE;
                    let place = stmt.split_once("= &'?").and_then(|(_, r)| r.split_once(' ')).map(|(_, p)| p).unwrap_or("");
                    let place = ["mut ", "raw const ", "raw mut ", "fake shallow ", "fake deep "].iter()
                        .find_map(|p| place.strip_prefix(p)).unwrap_or(place).trim_end_matches(';');
                    let base = first_local(place);
                    let deref = base.is_some_and(|b| place.contains(&format!("(*_{b})")) || place.contains(&format!("(*_{b}.")));
                    out.push_str(&format!("P {k} {} {}\n", base.map_or("-".into(), |b| b.to_string()), deref as u8));
                }
            }
            // `switchInt(const true) -> [0: bbA, otherwise: bbB]`: the
            // edge the constant never takes (a `cfg!` in `debug_assert!`).
            if let Some(r) = stmt.strip_prefix("switchInt(const ") {
                let val = if r.starts_with("true") { "1" } else if r.starts_with("false") { "0" } else { "" };
                if let (false, Some((_, arms))) = (val.is_empty(), r.split_once("-> [")) {
                    let arms: Vec<(&str, u32)> = arms.trim_end_matches(']').split(", ")
                        .filter_map(|a| a.split_once(": ").and_then(|(v, t)| Some((v, num_after(t, "bb")?)))).collect();
                    let taken = arms.iter().find(|(v, _)| *v == val).or_else(|| arms.iter().find(|(v, _)| *v == "otherwise")).map(|(_, t)| *t);
                    for (_, t) in &arms {
                        if Some(*t) != taken {
                            dead.push(((bb, idx), *t));
                        }
                    }
                }
            }
            idx += 1;
        }
        for (k, at, r) in &borrows {
            out.push_str(&format!("B {k} {} {} {r}\n", at.0, at.1));
        }
        let facts = dir.join("facts").join(key);
        let rows = |name: &str| -> Vec<Vec<String>> {
            std::fs::read_to_string(facts.join(format!("{name}.facts"))).unwrap_or_default().lines()
                .filter(|l| !l.trim().is_empty())
                .map(|l| l.split('\t').map(|c| c.trim().trim_matches('"').to_owned()).collect())
                .collect()
        };
        for r in rows("universal_region") {
            if let Some(n) = r.first().and_then(|o| num_after(o, "'?")) {
                out.push_str(&format!("U {n}\n"));
            }
        }
        for r in rows("use_of_var_derefs_origin") {
            if let (Some(v), Some(o)) = (r.first().and_then(|v| num_after(v, "_")), r.get(1).and_then(|o| num_after(o, "'?"))) {
                out.push_str(&format!("O {v} {o}\n"));
            }
        }
        let drop_read: HashSet<u32> = rows("drop_of_var_derefs_origin").iter().filter_map(|r| r.first().and_then(|v| num_after(v, "_"))).collect();
        let mut uses = Vec::new();
        for r in rows("var_used_at") {
            uses.push(r);
        }
        for r in rows("var_dropped_at") {
            if r.first().and_then(|v| num_after(v, "_")).is_some_and(|v| drop_read.contains(&v)) {
                uses.push(r);
            }
        }
        for r in uses {
            if let (Some(v), Some((_, (bb, i)))) = (r.first().and_then(|v| num_after(v, "_")), r.get(1).and_then(|p| point(p))) {
                out.push_str(&format!("S {bb} {i} {v}\n"));
            }
        }
        for r in rows("cfg_edge") {
            let (Some((true, a)), Some((false, b))) = (r.first().and_then(|p| point(p)), r.get(1).and_then(|p| point(p))) else { continue };
            if cleanup.contains(&a.0) || cleanup.contains(&b.0) || (b.1 == 0 && dead.contains(&(a, b.0))) {
                continue;
            }
            out.push_str(&format!("E {} {} {} {}\n", a.0, a.1, b.0, b.1));
        }
    }
    Ok(out)
}

fn parse_extract(text: &str) -> Vec<Body> {
    let mut bodies = Vec::new();
    let mut b: Option<Body> = None;
    let mut bases: HashMap<u32, (Option<u32>, bool)> = HashMap::new();
    let finish = |b: Option<Body>, bases: &mut HashMap<u32, (Option<u32>, bool)>, bodies: &mut Vec<Body>| {
        if let Some(mut b) = b {
            for (k, bw) in b.borrows.iter_mut() {
                if let Some((base, deref)) = bases.get(k) {
                    bw.base = *base;
                    bw.deref = *deref;
                }
            }
            bases.clear();
            b.fill_lines();
            bodies.push(b);
        }
    };
    for line in text.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        let n = |i: usize| f.get(i).and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
        match f[0] {
            "@" => {
                finish(b.take(), &mut bases, &mut bodies);
                b = Some(Body { name: f.get(1).unwrap_or(&"").to_string(), ..Default::default() });
            }
            _ => {
                let Some(b) = b.as_mut() else { continue };
                match f[0] {
                    "L" => {
                        b.locs.insert((n(1), n(2)));
                        if f[3] != "-" {
                            b.lines.insert((n(1), n(2)), (n(3), n(4)));
                            b.own_line.insert((n(1), n(2)));
                            let e = b.extent.get_or_insert((n(3), n(4)));
                            *e = (e.0.min(n(3)), e.1.max(n(4)));
                        } else {
                            b.lines.entry((n(1), n(2))).or_insert((0, 0));
                        }
                    }
                    "R" => {
                        let set = b.regions.entry(n(1)).or_default();
                        for el in &f[2..] {
                            let Some((bb, r)) = el.split_once(':') else { continue };
                            let Some((a, z)) = r.split_once('-') else { continue };
                            let (Ok(bb), Ok(a), Ok(z)) = (bb.parse::<u32>(), a.parse::<u32>(), z.parse::<u32>()) else { continue };
                            set.extend((a..=z).map(|i| (bb, i)));
                        }
                    }
                    "K" => b.cons.entry(n(1)).or_default().push(n(2)),
                    "B" => {
                        b.borrows.insert(n(1), Borrow { at: (n(2), n(3)), region: n(4), base: None, deref: false });
                    }
                    "P" => {
                        bases.insert(n(1), (f[2].parse().ok(), f[3] == "1"));
                    }
                    "N" => {
                        b.debug.entry(f[1].to_owned()).or_default().insert(n(2));
                        if f[3] == "1" {
                            b.user.insert(n(2));
                        }
                        if f[4] == "1" {
                            b.direct.insert(f[1].to_owned());
                        }
                    }
                    "F" => {
                        b.closures.insert(n(1));
                    }
                    "Z" => {
                        b.fake_reads.insert((n(1), n(2)));
                    }
                    "U" => {
                        b.universal.insert(n(1));
                    }
                    "O" => {
                        b.origins.entry(n(1)).or_default().insert(n(2));
                    }
                    "S" => {
                        b.uses.entry((n(1), n(2))).or_default().insert(n(3));
                    }
                    "E" => {
                        b.succ.entry((n(1), n(2))).or_default().push((n(3), n(4)));
                        b.pred.entry((n(3), n(4))).or_default().push((n(1), n(2)));
                    }
                    _ => {}
                }
            }
        }
    }
    finish(b.take(), &mut bases, &mut bodies);
    bodies
}

impl Body {
    /// A point with no span in the program (inside a macro's expansion):
    /// somewhere between the lines of the points before and after it.
    fn fill_lines(&mut self) {
        let mut lo: HashMap<Loc, u32> = self.own_line.iter().map(|v| (*v, self.lines[v].0)).collect();
        let mut hi: HashMap<Loc, u32> = self.own_line.iter().map(|v| (*v, self.lines[v].1)).collect();
        let mut pts: Vec<Loc> = self.lines.keys().copied().filter(|v| !self.own_line.contains(v)).collect();
        pts.sort();
        let mut changed = true;
        while changed {
            changed = false;
            for v in &pts {
                let ps = self.pred.get(v).into_iter().flatten().filter_map(|u| lo.get(u)).min().copied();
                let ss = self.succ.get(v).into_iter().flatten().filter_map(|w| hi.get(w)).max().copied();
                if let Some(p) = ps {
                    if lo.get(v) != Some(&p) {
                        lo.insert(*v, p);
                        changed = true;
                    }
                }
                if let Some(s) = ss {
                    if hi.get(v) != Some(&s) {
                        hi.insert(*v, s);
                        changed = true;
                    }
                }
            }
        }
        for v in pts {
            match (lo.get(&v), hi.get(&v)) {
                (Some(&a), Some(&z)) => {
                    self.lines.insert(v, (a.min(z), a.max(z)));
                }
                _ => {
                    self.lines.remove(&v);
                }
            }
        }
    }

    fn locals_named(&self, x: &str) -> BTreeSet<u32> {
        self.debug.get(root(x)).cloned().unwrap_or_default()
    }

    /// The regions a loan in `r0` flows into (not out of a universal region).
    fn reach(&self, r0: u32) -> HashSet<u32> {
        let mut seen = HashSet::from([r0]);
        let mut st = vec![r0];
        while let Some(r) = st.pop() {
            if r != r0 && self.universal.contains(&r) {
                continue;
            }
            for n in self.cons.get(&r).into_iter().flatten() {
                if seen.insert(*n) {
                    st.push(*n);
                }
            }
        }
        seen
    }

    fn holders(&self, k: u32) -> HashSet<u32> {
        let rs = self.reach(self.borrows[&k].region);
        self.origins.iter().filter(|(_, os)| !os.is_disjoint(&rs)).map(|(v, _)| *v).collect()
    }

    /// Local -> the names the student gave it.
    fn named(&self) -> HashMap<u32, BTreeSet<&str>> {
        let mut out: HashMap<u32, BTreeSet<&str>> = HashMap::new();
        for (n, ls) in &self.debug {
            for l in ls {
                if self.user.contains(l) {
                    out.entry(*l).or_default().insert(n.as_str());
                }
            }
        }
        out
    }

    fn used(&self, v: Loc, xs: &BTreeSet<u32>) -> bool {
        self.uses.get(&v).is_some_and(|u| u.iter().any(|x| xs.contains(x)))
    }

    fn on_line(&self, v: Loc, ln: u32) -> bool {
        self.lines.get(&v).is_some_and(|(a, z)| *a <= ln && ln <= *z)
    }

    fn lines_of(&self, pts: &BTreeSet<Loc>) -> String {
        let ls: BTreeSet<u32> = pts.iter().filter_map(|v| self.lines.get(v).map(|l| l.0)).collect();
        if ls.is_empty() { "?".into() } else { ls.iter().map(u32::to_string).collect::<Vec<_>>().join(",") }
    }

    fn names_of(&self, vs: &BTreeSet<u32>) -> String {
        let nm = self.named();
        let ns: BTreeSet<String> = vs.iter().flat_map(|v| nm.get(v).map_or_else(|| vec![format!("_{v}")], |n| n.iter().map(|s| s.to_string()).collect())).collect();
        ns.into_iter().collect::<Vec<_>>().join(",")
    }

    /// Backward from `p` (inclusive) to the loan's issue: the nearest uses
    /// by X (found) or, before X's, by another named holder (poisoned; a
    /// `FakeRead` of a `let`'s new binding doesn't count: `let b = a;` is
    /// a's use).
    fn walk_last(&self, k: u32, p: Loc, xs: &BTreeSet<u32>, others: &BTreeSet<u32>) -> (BTreeSet<Loc>, BTreeSet<Loc>) {
        let issue = self.borrows[&k].at;
        let (mut found, mut poisoned) = (BTreeSet::new(), BTreeSet::new());
        let mut seen = HashSet::from([p]);
        let mut st = vec![p];
        while let Some(v) = st.pop() {
            if self.used(v, xs) {
                found.insert(v);
                continue;
            }
            if self.used(v, others) && !self.fake_reads.contains(&v) {
                poisoned.insert(v);
                continue;
            }
            if v == issue {
                continue;
            }
            for u in self.pred.get(&v).into_iter().flatten() {
                if seen.insert(*u) {
                    st.push(*u);
                }
            }
        }
        (found, poisoned)
    }

    /// Uses of X reachable from `starts` (staying inside `within`).
    fn forward_uses(&self, starts: &[Loc], xs: &BTreeSet<u32>, within: Option<&HashSet<Loc>>) -> BTreeSet<Loc> {
        let mut seen: HashSet<Loc> = starts.iter().copied().collect();
        let mut q: VecDeque<Loc> = starts.iter().copied().collect();
        let mut hits = BTreeSet::new();
        while let Some(v) = q.pop_front() {
            if within.is_some_and(|w| !w.contains(&v)) {
                continue;
            }
            if self.used(v, xs) {
                hits.insert(v);
            }
            for w in self.succ.get(&v).into_iter().flatten() {
                if seen.insert(*w) {
                    q.push_back(*w);
                }
            }
        }
        hits
    }

    /// Is X used at a point on or after the element's rows (a dot's row
    /// `lo == hi`; a segment after row `lo`)? A use on a later line
    /// counts on any path; so does one reached (in a loop) from a
    /// one-line point on the row.
    fn used_at_or_after(&self, lo: u32, hi: u32, xs: &BTreeSet<u32>) -> bool {
        let first = if hi <= lo { lo } else { lo + 1 };
        if self.lines.iter().any(|(v, l)| l.1 >= first && self.used(*v, xs)) {
            return true;
        }
        let on_row = |v: &Loc| self.own_line.contains(v) && self.lines[v].0 == lo;
        let mut single: Vec<Loc> = self.own_line.iter().copied().filter(|v| self.lines[v] == (lo, lo)).collect();
        if hi > lo {
            single = single.iter().flat_map(|v| self.succ.get(v).into_iter().flatten().copied()).filter(|w| !on_row(w)).collect();
        }
        !self.forward_uses(&single, xs, None).is_empty()
    }
}

fn root(x: &str) -> &str {
    x.split('.').next().unwrap_or(x)
}

// ─── Claims ─────────────────────────────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
enum Kind {
    LastUse,
    OwnLastUse,
    Held,
    Done,
    InUse,
}

#[derive(Debug, Clone)]
struct LoanTag {
    k: u32,
    p: Loc,
    q: Loc,
}

#[derive(Debug, Clone)]
pub struct Claim {
    kind: Kind,
    /// The sentence as parsed (from its first word to "in use" / "this path" / ".").
    pub text: String,
    pub row: u32,
    row_end: u32,
    pub column: String,
    holder: String,
    lenders: Vec<String>,
    line: u32,
    loans: Vec<LoanTag>,
    other_loans: usize,
}

/// `&amp;` etc. once.
fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let ents = [("&amp;", "&"), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&apos;", "'"), ("&#39;", "'"), ("&nbsp;", " ")];
        if let Some((e, r)) = ents.iter().find(|(e, _)| rest.starts_with(e)) {
            out.push_str(r);
            rest = &rest[e.len()..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth = false;
    for c in s.chars() {
        match c {
            '<' => depth = true,
            '>' if depth => depth = false,
            _ if !depth => out.push(c),
            _ => {}
        }
    }
    out
}

/// A tooltip attribute (roxmltree has decoded it once) as plain text.
fn plain(s: &str) -> String {
    strip_tags(&unescape(s))
}

fn url_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(Ok(v)) = s.get(i + 1..i + 3).map(|h| u8::from_str_radix(h, 16)) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn name_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '.'
}

/// A place name (`x`, `p.inner.r`, `copy.0`) at the start of `s`.
fn name_fwd(s: &str) -> Option<&str> {
    let mut end = 0;
    let b = s.as_bytes();
    if !b.first().is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_') {
        return None;
    }
    while end < b.len() && (b[end].is_ascii_alphanumeric() || b[end] == b'_') {
        end += 1;
    }
    while end + 1 < b.len() && b[end] == b'.' && (b[end + 1].is_ascii_alphanumeric() || b[end + 1] == b'_') {
        end += 1;
        while end < b.len() && (b[end].is_ascii_alphanumeric() || b[end] == b'_') {
            end += 1;
        }
    }
    Some(&s[..end])
}

/// A place name ending `s`, and what is before it.
fn name_back(s: &str) -> Option<(&str, &str)> {
    let start = s.char_indices().rev().take_while(|(_, c)| name_char(*c)).last().map(|(i, _)| i)?;
    let mut n = &s[start..];
    // Not a sentence's full stop: "x. y held" is no name "x. y".
    while let Some(r) = n.strip_prefix('.') {
        n = r;
    }
    let before = &s[..s.len() - n.len()];
    (name_fwd(n) == Some(n)).then_some((before, n))
}

fn is_name(s: &str) -> bool {
    name_fwd(s) == Some(s)
}

/// Before a name: the tooltip's start, or a sentence boundary.
fn bounded(before: &str, marks: &str) -> bool {
    let b = before.strip_suffix(' ').unwrap_or(before);
    b.is_empty() || b.ends_with(|c: char| marks.contains(c))
}

/// A place name ending `s` that starts the tooltip or a sentence: the whole
/// run of name characters, or (`in use.x`, sentences joined without a
/// space) the part after one of its dots.
fn name_back_bounded<'a>(s: &'a str, marks: &str) -> Option<(&'a str, &'a str)> {
    let (pre, n) = name_back(s)?;
    if bounded(pre, marks) {
        return Some((pre, n));
    }
    if !marks.contains('.') {
        return None;
    }
    n.match_indices('.').map(|(i, _)| i).find_map(|i| {
        let tail = &n[i + 1..];
        is_name(tail).then(|| (&s[..s.len() - tail.len()], tail))
    })
}

fn digits(s: &str) -> Option<(u32, &str)> {
    let n: String = s.chars().take_while(|c| c.is_ascii_digit()).collect();
    Some((n.parse().ok()?, &s[n.len()..]))
}

/// The claims of one tooltip's text: (kind, text, holder, lenders, line).
fn parse_claims(tip: &str) -> Vec<(Kind, String, String, Vec<String>, u32)> {
    let mut out = Vec::new();
    // "This borrow was last used at L<n> by X on this path"
    for (i, m) in tip.match_indices("This borrow was last used at L") {
        let r = &tip[i + m.len()..];
        let Some((ln, r)) = digits(r) else { continue };
        let Some(r) = r.strip_prefix(" by ") else { continue };
        let Some(x) = name_fwd(r) else { continue };
        let Some(r) = r[x.len()..].strip_prefix(" on this path") else { continue };
        let text = &tip[i..tip.len() - r.len()];
        out.push((Kind::LastUse, text.to_owned(), x.to_owned(), vec![], ln));
    }
    // "The borrow ended after X's last use at L<n> on this path"
    for (i, m) in tip.match_indices("The borrow ended after ") {
        let r = &tip[i + m.len()..];
        let Some(x) = name_fwd(r) else { continue };
        let Some(r) = r[x.len()..].strip_prefix("'s last use at L") else { continue };
        let Some((ln, r)) = digits(r) else { continue };
        let Some(r) = r.strip_prefix(" on this path") else { continue };
        out.push((Kind::LastUse, tip[i..tip.len() - r.len()].to_owned(), x.to_owned(), vec![], ln));
    }
    // "X's [word ]borrow ended after its last use at L<n> on this path"
    for (i, m) in tip.match_indices(" borrow ended after its last use at L") {
        let before = &tip[..i];
        let before = match before.rsplit_once(' ') {
            Some((b, w)) if w.chars().all(|c| c.is_ascii_lowercase()) && !w.is_empty() && b.ends_with("'s") => b,
            _ => before,
        };
        let Some(before) = before.strip_suffix("'s") else { continue };
        let Some((pre, x)) = name_back(before) else { continue };
        let r = &tip[i + m.len()..];
        let Some((ln, r)) = digits(r) else { continue };
        let Some(r) = r.strip_prefix(" on this path") else { continue };
        out.push((Kind::OwnLastUse, tip[pre.len()..tip.len() - r.len()].to_owned(), x.to_owned(), vec![], ln));
    }
    // "X held this borrow."
    for (i, m) in tip.match_indices(" held this borrow.") {
        let Some((pre, x)) = name_back_bounded(&tip[..i], ".:•") else { continue };
        out.push((Kind::Held, tip[pre.len()..i + m.len()].to_owned(), x.to_owned(), vec![], 0));
    }
    // "its holder[,] X[,] doesn't use it again on this path"
    for (i, m) in tip.match_indices("its holder") {
        let r = &tip[i + m.len()..];
        let r = r.strip_prefix(',').unwrap_or(r);
        let Some(r) = r.strip_prefix(' ') else { continue };
        let Some(x) = name_fwd(r) else { continue };
        let r = &r[x.len()..];
        let r = r.strip_prefix(',').unwrap_or(r);
        let Some(r) = r.strip_prefix(" doesn't use it again on this path") else { continue };
        out.push((Kind::Done, tip[i..tip.len() - r.len()].to_owned(), x.to_owned(), vec![], 0));
    }
    // "X doesn't use this borrow again on this path"
    for (i, m) in tip.match_indices(" doesn't use this borrow again on this path") {
        let Some((pre, x)) = name_back_bounded(&tip[..i], ".:•") else { continue };
        out.push((Kind::Done, tip[pre.len()..i + m.len()].to_owned(), x.to_owned(), vec![], 0));
    }
    // "The borrow checker [also ]keeps A[, B and C] borrowed while X is in use"
    for (i, m) in tip.match_indices("The borrow checker ") {
        let r = &tip[i + m.len()..];
        let r = r.strip_prefix("also ").unwrap_or(r);
        let Some(r) = r.strip_prefix("keeps ") else { continue };
        let Some((places, r)) = r.split_once(" borrowed while ") else { continue };
        let Some(x) = name_fwd(r) else { continue };
        let Some(r) = r[x.len()..].strip_prefix(" is in use") else { continue };
        let lenders = places.split(", ").flat_map(|p| p.split(" and ")).map(str::trim).filter(|p| !p.is_empty()).map(str::to_owned).collect();
        out.push((Kind::InUse, tip[i..tip.len() - r.len()].to_owned(), x.to_owned(), lenders, 0));
    }
    // "[the data behind |what ]A[ points to] stays [mutably |immutably ]borrowed while X is in use"
    for (i, m) in tip.match_indices(" borrowed while ") {
        let before = &tip[..i];
        let before = before.strip_suffix(" mutably").or_else(|| before.strip_suffix(" immutably")).unwrap_or(before);
        let Some(before) = before.strip_suffix(" stays") else { continue };
        let (core, suffix) = match before.strip_suffix(" points to") { Some(b) => (b, " points to"), None => (before, "") };
        let Some((pre, a)) = name_back(core) else { continue };
        let (pre, a, prefix) = if let Some(p) = pre.strip_suffix("the data behind ") { (p, a, "the data behind ") }
            else if let Some(p) = pre.strip_suffix("what ") { (p, a, "what ") }
            else { match name_back_bounded(core, ".;:,•") { Some((p, a)) => (p, a, ""), None => continue } };
        if !suffix.is_empty() && prefix != "what " {
            continue;
        }
        if !bounded(pre, ".;:,•") {
            continue;
        }
        let r = &tip[i + m.len()..];
        let Some(x) = name_fwd(r) else { continue };
        let Some(r) = r[x.len()..].strip_prefix(" is in use") else { continue };
        out.push((Kind::InUse, tip[pre.len()..tip.len() - r.len()].to_owned(), x.to_owned(), vec![format!("{prefix}{a}{suffix}")], 0));
    }
    out
}

/// `{def}#BorrowEnd@bbA[i]~bbB[j][^…]/loanK[:origin]`
fn loan_tag(t: &str) -> Option<(LoanTag, bool)> {
    let (_, r) = t.split_once('#')?;
    let r = r.strip_prefix("BorrowEnd@").or_else(|| r.strip_prefix("HoldEnd@"))?;
    let (p, r) = r.split_once('~')?;
    let (q, slot) = r.split_once('/')?;
    let q = q.split('^').next()?;
    let slot = slot.strip_prefix("loan")?;
    let (k, origin) = match slot.split_once(':') { Some((k, o)) => (k, Some(o)), None => (slot, None) };
    let (_, p) = point(&format!("Mid({p})"))?;
    let (_, q) = point(&format!("Mid({q})"))?;
    Some((LoanTag { k: k.parse().ok()?, p, q }, origin.is_none()))
}

/// Every claim in a timeline's tooltips, once per (kind, text, row, column).
pub fn claims(timeline: &str) -> Vec<Claim> {
    let Ok(doc) = roxmltree::Document::parse(timeline) else { return vec![] };
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    for node in doc.descendants().filter(|n| n.is_element()) {
        let Some(tip) = node.attribute("data-tooltip-text") else { continue };
        let tip = plain(tip);
        let found = parse_claims(&tip);
        if found.is_empty() {
            continue;
        }
        let stmts: Vec<(String, String)> = node.attribute("data-rv-stmt").unwrap_or("").split(' ').filter(|e| !e.is_empty())
            .map(|e| {
                let toks = e.split(';').next().unwrap_or("").to_owned();
                let sent = e.rsplit(';').next().unwrap_or("");
                (toks, plain(&unescape(&url_decode(sent))))
            })
            .collect();
        let row: u32 = node.attribute("data-rv-line").and_then(|l| l.parse().ok()).unwrap_or(0);
        let row_end: u32 = node.attribute("data-rv-line-end").and_then(|l| l.parse().ok()).unwrap_or(row);
        let column = node.attribute("data-rv-label").or_else(|| node.attribute("data-rv-var")).unwrap_or("")
            .split('@').next().unwrap_or("").to_owned();
        for (kind, text, holder, lenders, line) in found {
            if !seen.insert((kind, text.clone(), row, column.clone())) {
                continue;
            }
            let bare = text.trim_end_matches('.');
            let toks: BTreeSet<&str> = stmts.iter().filter(|(_, s)| s.contains(bare)).flat_map(|(t, _)| t.split(',')).collect();
            let mut loans = Vec::new();
            let mut other_loans = 0;
            for t in toks {
                match loan_tag(t) {
                    Some((l, true)) => loans.push(l),
                    _ if t.contains("/loan") => other_loans += 1,
                    _ => {}
                }
            }
            out.push(Claim { kind, text, row, row_end, column: column.clone(), holder, lenders, line, loans, other_loans });
        }
    }
    out
}

// ─── Checks ─────────────────────────────────────────────────────────

pub enum Verdict {
    Holds,
    Violated(&'static str, String),
    Skipped(&'static str),
}

fn pick_body<'a>(bodies: &'a [Body], c: &mut Claim) -> Option<&'a Body> {
    let contains = |b: &Body| b.extent.is_some_and(|(a, z)| a <= c.row && c.row <= z);
    // "it doesn't use this borrow again" on a column: the column, unless
    // the program has a variable `it`.
    if c.holder == "it" && !bodies.iter().any(|b| contains(b) && b.debug.contains_key("it")) {
        c.holder = c.column.clone();
    }
    // The innermost body around the row that has the holder; a body where
    // it is a local of its own before a closure that captures it (a
    // closure's lines are its parent's too).
    bodies.iter()
        .filter(|b| contains(b) && !b.locals_named(&c.holder).is_empty())
        .filter(|b| c.loans.iter().all(|l| b.locs.contains(&l.p) && b.locs.contains(&l.q)))
        .min_by_key(|b| (!b.direct.contains(root(&c.holder)), b.extent.map_or(u32::MAX, |(a, z)| z - a)))
}

pub fn check_claim(bodies: &[Body], c: &mut Claim) -> Verdict {
    let Some(b) = pick_body(bodies, c) else { return Verdict::Skipped("no MIR body has the holder as a local") };
    let xs = b.locals_named(&c.holder);
    let nm = b.named();
    let check = match c.kind {
        Kind::LastUse | Kind::OwnLastUse => "holder-last-use",
        Kind::Held => "holder-held",
        Kind::Done => "holder-done",
        Kind::InUse => "holder-in-use",
    };
    if c.kind != Kind::InUse {
        if c.loans.is_empty() {
            return Verdict::Skipped("the element tags no loan");
        }
        let tracked: Vec<&LoanTag> = c.loans.iter().filter(|l| b.borrows.contains_key(&l.k)).collect();
        if tracked.is_empty() {
            return Verdict::Skipped("only loans rustc doesn't track");
        }
        let mut res = Vec::new();
        for l in tracked {
            let k = l.k;
            let hs = b.holders(k);
            let region = &b.regions.get(&b.borrows[&k].region).cloned().unwrap_or_default();
            if !xs.iter().any(|x| hs.contains(x)) {
                res.push(format!("bw{k}: no outlives path carries it into {}", c.holder));
                continue;
            }
            let others: BTreeSet<u32> = hs.iter().copied()
                .filter(|v| !xs.contains(v) && nm.get(v).is_some_and(|n| !n.contains(root(&c.holder))))
                .collect();
            if c.kind == Kind::Held {
                return Verdict::Holds;
            }
            if c.kind == Kind::Done {
                let later = b.forward_uses(&[l.q], &xs, Some(region));
                if !later.is_empty() {
                    res.push(format!("bw{k}: {} uses it again at L{} (still in its region)", c.holder, b.lines_of(&later)));
                    continue;
                }
                return Verdict::Holds;
            }
            let (found, poisoned) = b.walk_last(k, l.p, &xs, &others);
            if found.iter().any(|v| b.on_line(*v, c.line)) {
                return Verdict::Holds;
            }
            let mut why = format!("bw{k} (ends bb{}[{}]): ", l.p.0, l.p.1);
            why += &if found.is_empty() { format!("no use by {} on the way back", c.holder) }
                else { format!("{} last uses it on L{}", c.holder, b.lines_of(&found)) };
            if !poisoned.is_empty() {
                let vs: BTreeSet<u32> = poisoned.iter().flat_map(|v| b.uses[v].iter().copied().filter(|u| others.contains(u))).collect();
                why += &format!("; {} used it later (L{})", b.names_of(&vs), b.lines_of(&poisoned));
            }
            res.push(why);
        }
        if c.other_loans > 0 {
            return Verdict::Skipped("false for every tracked loan, but the element also ends loans rustc doesn't track");
        }
        return Verdict::Violated(check, res.join(" | "));
    }
    // "A stays borrowed while X is in use"
    let mut falses: Vec<(&'static str, String)> = Vec::new();
    let mut holds = false;
    let mut skip = "lender not a variable";
    for a in &c.lenders {
        let (a, deref) = if let Some(r) = a.strip_prefix("the data behind ").or_else(|| a.strip_prefix('*')) { (r, true) }
            else if let Some(r) = a.strip_prefix("what ").and_then(|r| r.strip_suffix(" points to")) { (r, true) }
            else { (a.as_str(), false) };
        if !is_name(a) {
            continue;
        }
        let als = b.locals_named(a);
        if als.is_empty() {
            skip = "lender not a local of the body";
            continue;
        }
        let ks: Vec<u32> = b.borrows.iter()
            .filter(|(k, bw)| {
                let of_a = bw.base.is_some_and(|base| als.contains(&base));
                if deref { (of_a && bw.deref) || b.holders(**k).iter().any(|h| als.contains(h)) } else { of_a }
            })
            .map(|(k, _)| *k).collect();
        if ks.is_empty() && !deref {
            skip = "no loan of the lender in the body";
            continue;
        }
        let mut flows = ks.iter().any(|k| b.holders(*k).iter().any(|h| xs.contains(h)));
        if deref && !flows {
            // What A points to stays borrowed while X holds a reference
            // that came from A.
            let rs: HashSet<u32> = als.iter().flat_map(|l| b.origins.get(l).into_iter().flatten()).flat_map(|o| b.reach(*o)).collect();
            flows = xs.iter().any(|x| b.origins.get(x).is_some_and(|os| !os.is_disjoint(&rs)));
        }
        if !flows && ks.iter().any(|k| !b.holders(*k).is_disjoint(&b.closures)) {
            skip = "a loan of the lender flows into a closure";
            continue;
        }
        if !flows {
            falses.push(("holder-in-use", format!("no loan of {a} (bw{}) flows into {}", ks.iter().map(u32::to_string).collect::<Vec<_>>().join(","), c.holder)));
            continue;
        }
        // On X's own column, "keeps A borrowed while X is in use" is a rule
        // about X, not a claim that X is in use on this row.
        if root(&c.column) != root(&c.holder) && !b.used_at_or_after(c.row, c.row_end.max(c.row), &xs) {
            let rows = if c.row_end > c.row { format!("L{}-{}", c.row, c.row_end) } else { format!("L{}", c.row) };
            falses.push(("holder-in-use-here", format!("{} is not used at or after {rows}", c.holder)));
            continue;
        }
        holds = true;
    }
    if let Some(&(check, _)) = falses.iter().find(|(c, _)| *c == "holder-in-use").or(falses.first()) {
        return Verdict::Violated(check, falses.iter().map(|(_, w)| w.as_str()).collect::<Vec<_>>().join(" | "));
    }
    if holds { Verdict::Holds } else { Verdict::Skipped(skip) }
}

// ─── Running and reporting ──────────────────────────────────────────

#[derive(Debug, Clone)]
pub struct Violation {
    pub check: &'static str,
    pub row: u32,
    pub column: String,
    pub claim: String,
    pub why: String,
}

/// One program's result: violations, and every (check, row, column,
/// claim) that was tested (held or violated).
pub type Checked = (Vec<Violation>, BTreeSet<(&'static str, u32, String, String)>);

#[derive(Debug, Default, Clone)]
pub struct Stats {
    pub programs: usize,
    pub claims: usize,
    pub tested: usize,
    pub violations: usize,
    /// Per check: (held, violated).
    pub per_check: BTreeMap<&'static str, (usize, usize)>,
    pub skips: BTreeMap<&'static str, usize>,
}

impl Stats {
    pub fn add(&mut self, o: &Stats) {
        self.programs += o.programs;
        self.claims += o.claims;
        self.tested += o.tested;
        self.violations += o.violations;
        for (k, (h, v)) in &o.per_check {
            let e = self.per_check.entry(k).or_default();
            e.0 += h;
            e.1 += v;
        }
        for (k, n) in &o.skips {
            *self.skips.entry(k).or_default() += n;
        }
    }
}

fn check_name(k: Kind) -> &'static str {
    match k {
        Kind::LastUse | Kind::OwnLastUse => "holder-last-use",
        Kind::Held => "holder-held",
        Kind::Done => "holder-done",
        Kind::InUse => "holder-in-use",
    }
}

/// Check every holder claim of one program against rustc's NLL facts.
pub fn check(src: &str, timeline: &str) -> (Checked, Stats) {
    let mut st = Stats { programs: 1, ..Default::default() };
    let mut cs = claims(timeline);
    st.claims = cs.len();
    let mut vs = Vec::new();
    let mut tested = BTreeSet::new();
    if cs.is_empty() {
        return ((vs, tested), st);
    }
    let bodies = match nll_bodies(src) {
        Ok(b) => b,
        Err(e) => {
            st.violations = 1;
            vs.push(Violation { check: "holder-error", row: 0, column: String::new(), claim: String::new(), why: e });
            return ((vs, tested), st);
        }
    };
    for c in cs.iter_mut() {
        match check_claim(&bodies, c) {
            Verdict::Holds => {
                st.tested += 1;
                st.per_check.entry(check_name(c.kind)).or_default().0 += 1;
                tested.insert((check_name(c.kind), c.row, c.column.clone(), c.text.clone()));
                if c.kind == Kind::InUse {
                    tested.insert(("holder-in-use-here", c.row, c.column.clone(), c.text.clone()));
                }
            }
            Verdict::Violated(check, why) => {
                st.tested += 1;
                st.violations += 1;
                st.per_check.entry(check).or_default().1 += 1;
                tested.insert((check, c.row, c.column.clone(), c.text.clone()));
                vs.push(Violation { check, row: c.row, column: c.column.clone(), claim: c.text.clone(), why });
            }
            Verdict::Skipped(why) => {
                *st.skips.entry(why).or_default() += 1;
            }
        }
    }
    ((vs, tested), st)
}

type Key<'a> = (&'a str, &'a str, u32, &'a str, &'a str);

fn known_keys() -> impl Iterator<Item = (Key<'static>, &'static str)> {
    KNOWN_HOLDER_FAILURES.iter().map(|(s, c, r, col, claim, cause)| ((*s, *c, *r, *col, *claim), *cause))
}

/// NEW violations (not listed) and GONE entries (tested and held).
pub fn report(results: &BTreeMap<String, Checked>) -> String {
    let listed: HashSet<Key> = known_keys().map(|(k, _)| k).collect();
    let mut out = String::new();
    for (snippet, (vs, _)) in results {
        for v in vs {
            if v.check == "holder-error" || !listed.contains(&(snippet.as_str(), v.check, v.row, v.column.as_str(), v.claim.as_str())) {
                let why = HOLDER_CHECKS.iter().find(|(n, _)| *n == v.check).map_or("", |(_, w)| *w);
                out.push_str(&format!("\nNEW  {snippet}: {} at L{} on {} ({why})\n       {:?}\n       rustc: {}\n",
                    v.check, v.row, v.column, v.claim, v.why));
            }
        }
    }
    for ((s, c, r, col, claim), cause) in known_keys() {
        let Some((vs, tested)) = results.get(s) else { continue };
        let found = vs.iter().any(|v| v.check == c && v.row == r && v.column == col && v.claim == claim);
        if !found && tested.iter().any(|(_, tr, tc, tt)| *tr == r && tc == col && tt == claim) {
            out.push_str(&format!("\nGONE {s}: {c} at L{r} on {col} ({cause}) no longer happens: {claim:?}. Fixed? Delete its entry from KNOWN_HOLDER_FAILURES.\n"));
        }
    }
    out
}

/// Listed entries whose claim wasn't tested this run (the tooltip no
/// longer says it, or it is skipped), for the programs that ran.
pub fn untested_listed(results: &BTreeMap<String, Checked>) -> Vec<String> {
    known_keys()
        .filter(|((s, c, r, col, claim), _)| results.get(*s).is_some_and(|(vs, tested)| {
            !tested.iter().any(|(_, tr, tc, tt)| tr == r && tc == col && tt == claim)
                && !vs.iter().any(|v| v.check == *c && v.row == *r && v.column == *col && v.claim == *claim)
        }))
        .map(|((s, c, r, col, claim), _)| format!("{s}: {c} at L{r} on {col}: {claim:?}"))
        .collect()
}

/// Every entry names a check (not `holder-error`) and a cause, and none is listed twice.
pub fn known_list_problems() -> Vec<String> {
    let names: HashSet<&str> = HOLDER_CHECKS.iter().map(|(n, _)| *n).filter(|n| *n != "holder-error").collect();
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (k, cause) in known_keys() {
        if !names.contains(k.1) {
            out.push(format!("{k:?}: unknown check"));
        }
        if cause.is_empty() {
            out.push(format!("{k:?}: no cause"));
        }
        if !seen.insert(k) {
            out.push(format!("{k:?}: listed twice"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claim_forms_parse() {
        let tip = "• a's resource is no longer mutably borrowed.• The borrow ended after copy.0's last use at L21 on this path.\
                   • This borrow was last used at L15 by b on this path; the caller's value stays borrowed.\
                   • t.0's mutable borrow ended after its last use at L103 on this path.\
                   • first_sentence held this borrow.• The borrow ended here; its holder v doesn't use it again on this path.\
                   • r2 doesn't use this borrow again on this path.\
                   • The borrow checker also keeps a, b and c borrowed while either is in use.\
                   x stays borrowed while it2 is in use; what r points to stays immutably borrowed while q is in use";
        let got: Vec<(Kind, String, Vec<String>, u32)> = parse_claims(tip).into_iter().map(|(k, _, x, a, l)| (k, x, a, l)).collect();
        let want = [
            (Kind::LastUse, "b", vec![], 15),
            (Kind::LastUse, "copy.0", vec![], 21),
            (Kind::OwnLastUse, "t.0", vec![], 103),
            (Kind::Held, "first_sentence", vec![], 0),
            (Kind::Done, "v", vec![], 0),
            (Kind::Done, "r2", vec![], 0),
            (Kind::InUse, "either", vec!["a", "b", "c"], 0),
            (Kind::InUse, "it2", vec!["x"], 0),
            (Kind::InUse, "q", vec!["what r points to"], 0),
        ];
        for (k, x, a, l) in want {
            assert!(got.iter().any(|(gk, gx, ga, gl)| *gk == k && gx == x && *ga == a && *gl == l), "{k:?} {x} {a:?} {l}: {got:#?}");
        }
        assert_eq!(got.len(), 9, "{got:#?}");
    }

    /// chk1's rules: a listed claim that was tested and held is GONE; one
    /// that wasn't tested (the tooltip no longer says it) is untested; one
    /// still violated is neither.
    #[test]
    fn known_entries_must_reproduce() {
        let (s, c, r, col, claim, _) = KNOWN_HOLDER_FAILURES[0];
        let tested = BTreeSet::from([("holder-last-use", r, col.to_owned(), claim.to_owned())]);
        let held: BTreeMap<String, Checked> = BTreeMap::from([(s.to_owned(), (vec![], tested.clone()))]);
        assert!(report(&held).contains("GONE"), "{}", report(&held));
        let silent: BTreeMap<String, Checked> = BTreeMap::from([(s.to_owned(), (vec![], BTreeSet::new()))]);
        let entry = format!("{s}: {c} at L{r} on {col}: {claim:?}");
        assert!(untested_listed(&silent).contains(&entry));
        let v = Violation { check: c, row: r, column: col.to_owned(), claim: claim.to_owned(), why: String::new() };
        let still: BTreeMap<String, Checked> = BTreeMap::from([(s.to_owned(), (vec![v], tested))]);
        assert!(!report(&still).contains(s) && !untested_listed(&still).contains(&entry));
        assert!(known_list_problems().is_empty(), "{:?}", known_list_problems());
    }

    #[test]
    fn tags_and_points_parse() {
        let (t, tracked) = loan_tag("4#BorrowEnd@bb5[6]~bb9[0]/loan5").unwrap();
        assert!(tracked && t.k == 5 && t.p == (5, 6) && t.q == (9, 0));
        assert!(!loan_tag("5#HoldEnd@bb0[14]~bb4[0]/loan4:caller").unwrap().1);
        assert_eq!(first_local("((*_12).0: &'?6 usize)"), Some(12));
        assert_eq!(span_lines("    _2 = move _1; // scope 0 at rv_orc2.rs:5:19: 7:23"), Some((5, 7)));
        assert_eq!(name_back("x. y"), Some(("x. ", "y")));
        assert_eq!(url_decode("a%20b%2C"), "a b,");
    }
}
