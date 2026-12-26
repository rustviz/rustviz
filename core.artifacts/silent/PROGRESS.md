# Silent Marks & Missing Arrows — Progress & Fix Plan

**Baseline:** `cx/combined-2` (`a83bc085b`), pages in `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2` (4,706 main + 73 rare + 4,510 combinations = 9,289 rendered pages).
**Final Commit:** `fdf50c87a` (4 product commits atop `a83bc085b`).
**Final Report:** [fixes.md](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/fixes.md)

---

## 1. Part A — Drawn Marks Without Words: **COMPLETE (0 Reachable Faults; Nothing to Mend in Product)**

- **Property A (`core.artifacts/silent/prop_a_silent_marks.py`):** **250/250 planted faults caught** across 10 fault kinds.
- **Verification across all 9,289 pages:** **0/0** non-`Inside` silent drawn marks; **0/0** reachable `Stretch::Inside` faults (`75,812` total: `73,573` refused by `rustc`, `2,238` accepted only in another MIR body, `1` unreachable dead-code point in `if_let_temp_exit_fork_1360` `both_exit` `n@b12_p8@L110-111`).
- **The 7 repository test assertions on silent lines (`combine.md` B.3 & B.4):** All 7 confirmed test-at-fault (`rustc` refuses statement insertion in the same body on every one); listed untouched in [fixes.md](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/fixes.md).

---

## 2. Part B — Moves, Copies, Borrows & Value-Producing Calls Without Arrows: **COMPLETE (4 Product Commits Landed; B4/B5 Documented for Maintainer)**

- **Property B (`core.artifacts/silent/prop_b_missing_arrows.py`):** **147/147 planted faults caught** across 6 fault kinds.
- **Property C (`core.artifacts/silent/prop_c_one_loan_one_sentence.py`):** **124/124 planted faults caught** (`74/74` `split_holders`, `50/50` `split_single_borrow`); **`0/0` duplicate loan sentences** across all 9,289 pages (`74` multi-holder `BorrowMade` marks in `main`).
- **Total reduction in Property B (`main`):** `898/456 → 660/358` (`-238/-98` findings/programs); `rare`: `16/10 → 13/9` (`-3/-1`); `combinations`: `103/98 → 103/98`.
- **Total gain in frozen `truth-all` confirmed claims:** `309,223 → 309,637` (**`+414` confirmed, `0` new contradictions, `0` new undecided, `0` new unread**).
- **`strict_judge.py` remaining:** `1,701/781 → 1,699/780` (`-2/-1`).
- **v5 `reader_check.py` (main non-unparsed):** `142/79 → 137/77` (`-5/-2`).
- **All other checks (`event_coverage`, `drop_paths`, `move_lines.py`, v5 `neighbours_check.py`, `svg_audit`, `drop_census`, `run_all.py` P1–P8 & P10):** Zero rising counts across all 9,289 pages. *(Frozen `j9687-g1` P9 reports `73/9` `unparsed_sentence_text` solely because its frozen regex table predates the new Kind-12 `"{s} is borrowed immutably|mutably by {r}."` wording; `0` claim-vs-text mismatches.)*

### Log of Committed Rounds

1. **2026-12-25 22:10 UTC — Commit 1 (`b7d410fe6`) — Cause B1 (`Rvalue::Repeat`):**
   - Preserved round: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b1-repeat`.
   - Unified all non-zero `Rvalue::Repeat` as `Form::Aggregate` + `Track::Inside` (no `len == 1` special case).
   - `repeat_array`: `4/4 → 0/0`; `strict_judge`: `1,701/781 → 1,699/780`; frozen `truth-all`: `+4` confirmed; v5 reader: `142/79 → 137/77`; all 11/11 changed marks across 4 programs read and verified.
2. **2026-12-25 22:39 UTC — Commit 2 (`41c78ea6d`) — Cause B2 (Projected stores into hidden temporaries):**
   - Preserved round: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b2-projected-store-v2`.
   - Two-sided component paths in `routes::readers()` + `step_readers()`, requiring `temps.hidden(&vars[dst])` to preserve visible closure captures projected out of hidden `_1`.
   - `vec_macro_projected_store`: `213/105 → 0/0` (`main`), `3/2 → 0/0` (`rare`); `indirect_write_target`: `27/19 → 23/16`; frozen `truth-all`: `+304` confirmed (`0` new contradictions); 35/514 randomly sampled changed marks across 106 programs (0 removed; 0 diffs in `combinations`) read and verified.
3. **2026-12-25 23:24 UTC — Commit 3 (`8ff3f2ce8`) — Cause B3 (Co-occurring multi-reader borrows in unified route walk):**
   - Preserved round: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b3-same-path`.
   - Replaced `consume()` + `channel()` with unified `walk()` + `step_readers()` returning `Vec<Route>`, memoized on `(Input, Track)`, restricted multi-destination fan-out strictly to `Operation::Borrow` with pairwise CFG post-dominance (`co_occurring()`), enforced by `debug_assert!` and `structure.rs` `2.multi-non-borrow`.
   - `multi_binding_temp_ref`: `24/18 → 10/10` (remaining 10 are disjoint/guarded match arms); `single_binding_temp_ref`: `21/11 → 18/9` (`dbg!(&x)` fixed); frozen `truth-all`: `+47` confirmed (`0` new contradictions); all 79/79 changed marks across all 11 changed `main` programs read and verified; 25-deep diamond benchmarks pass in 1.77s (`dbg!`) and 2.99s (`match`) with `RV3_STRICT=1`.
4. **2026-12-26 00:13 UTC — Commit 4 (`fdf50c87a`) — B3 follow-up (One loan told once per mark with all its holders):**
   - Preserved round: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b3-one-loan-v2`.
   - Coordinator caught that `8ff3f2ce8` emitted one `Passage::Lend` per route, making `names@L3` say `"first borrows names mutably. last borrows names mutably."` (two sentences for one loan).
   - Fixed structurally from loan identity: `By::Holders(NonEmpty<Keeper>)`, Kind-12 `"{s} is borrowed immutably|mutably by {r}."` (matching the line wording), single `Passage::Lend { from, to, also, duration }` per `Operation::Borrow`, and shared `Receipt::Borrow { by, .. }` so the lender dot, every outgoing arrow, and every holder dot state the single loan once with all its holders (`"names is borrowed mutably by first and last."`, `"u is borrowed immutably by c and d."`, `"b is borrowed immutably by dbg! and r."`).
   - Enforced structurally via `Caption::duplicate_loan_starts()` + `structure.rs` `2.duplicate-loan-start` (`RV3_STRICT=1`) and standalone Property C (`prop_c_one_loan_one_sentence.py`: `15/9 → 0/0` in `main`, `0/0` in `rare` and `combinations`, `124/124` planted faults caught).
   - Frozen `truth-all`: `309,578 → 309,637` (`+59`, `+414` vs baseline; `0` new contradictions); `event_coverage`: `0` errors across all suites; all 73/73 changed marks across all 9 changed `main` programs (0 in `rare` and `combinations`) read and verified.
5. **B4 (`call_before_try`, 265/175 main), B5 (`index_copy_element`, 57/39 main), B6 (`#[custom_mir]`, 4/1 main):**
   - Documented with whole programs and counts for the maintainer in [fixes.md](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/fixes.md); not built, per coordinator guidance.
