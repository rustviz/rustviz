# Combine-2 Progress (`cx/neon-moves` + `origin/cx/opus-ends`)

- **Base:** `cx/neon-merged` (`3dcd654dd`)
- **Left (`HEAD` at start):** `origin/cx/neon-moves` (`7436226a5`, 5 commits)
- **Right:** `origin/cx/opus-ends` (`135ccaeb9`, 6 commits: 2 initial + 4 added after coordinator message)
- **Combination commit:** `cc420b831` (`Merge origin/cx/opus-ends (135ccaeb9) into combination`, atop `c6dfe4080`)
  - Initial merge (`c6dfe4080`) resolved the two expected conflicts with zero fixes or clean-up:
    - `rustviz-plugin/src/drawing/ways.rs`: kept `neon-moves`'s `moved` slice alongside `opus-ends`'s simplified `seen.contains(&id)`.
    - `core.artifacts/tools/event_sentences.py`: kept `opus-ends`'s 3-line `EndCause` reader (`cause = y['from']['value'] if name == 'Back' else y`).
  - Follow-up merge (`cc420b831`) of `8121b7f04..135ccaeb9` merged cleanly with zero conflicts.
- **Test-port commits (tests only, after all rendering/measurements):**
  - `feb8bfa2c`: `Apply tests.patch (ported rustviz-lib/tests and rv3_issues)`
  - `1de26e8d5`: `Update macro_note_only_for_own_macros for 25 Dec macro-written-function note decision`

## Coordinator Messages
- **2026-12-25 15:03:56-05:00 (20:03:56 UTC):** Received coordinator message to pull the 4 new commits on `origin/cx/opus-ends` (head `135ccaeb9`), abort the in-progress draw of `c6dfe4080`, re-merge, rebuild, draw, and compare against `opus-ends`'s last round (`/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10217-g1/work/q4`) instead of `work/m`. Cancelled the earlier draw immediately, fetched `135ccaeb9`, merged cleanly at `cc420b831`, and ran the entire build, render, and measurement suite into `$RUNDIR/combined-v2`.

## Preserved Paths (Combination `cc420b831`)
- Driver: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/bin/{rv-plugin-driver,cargo-rv-plugin}`
- Main pages (4,706): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/main`
- Rare pages (73): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/rare`
- Combinations pages (4,510 ok / 14 rustc-refused): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/combinations`
- All logs and JSON/JSONL outputs: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/results/`

## Status
- [x] Step 1: Merge `origin/cx/opus-ends` (`135ccaeb9` -> `cc420b831`)
- [x] Step 2: Unit tests (55/20/281 passed), clippy (0 warn/err), build driver, render 4,706 + 73 + 4,510 pages (0 failures)
- [x] Step 3: Measurements vs. `j10052-g1/merged`, `j10192-g1/work/c1`, and `j10217-g1/work/q4` — 0 interaction regressions, `P1–P9` 18/15, `strict_judge` remaining 1,701/781, `move_lines` 21/15, `reader_check` v5 non-unparsed 142/79, `event_coverage` 0 errors across all 3 suites
- [x] Step 4: Apply `tests.patch` (`feb8bfa2c`), update 1 25-Dec-decided expectation (`1de26e8d5`), audit all 115 assertions (57 gone, 58 left, 5 new; 15 test-at-fault, 48 real page gaps + 1 open question)
- [x] Step 5: Write `core.artifacts/combine-2/combine.md` and finalize `PROGRESS.md`

## Follow-up on `origin/cx/core-night` (`2bf073b19`, 2026-12-26 05:06 UTC)
- Fast-forwarded cleanly from `a83bc085b` to `origin/cx/core-night` (`2bf073b19`), built driver into `$RUNDIR/core-night/bin/`, and ran all 19 `rustviz-lib/tests` targets (with `RV3_ISSUES_STRICT=1` for `rv3_issues`).
- Audited every failing assertion against `design.md`, `wordings.md`, `wordings-next.md`, and coordinator inbox notes 153, 168, and 176.
- Made 6 small test-only commits on top of `2bf073b19` (nothing pushed; zero product edits):
  - `319612bc3` (`pages.rs`: 55-word ceiling for joined `&T` + index headers per Note 176)
  - `9ebc59ac5` (`learner.rs`: `moves_nested_struct_field` `CantMoveOut` per `design.md` §3 & `wordings.md` §16)
  - `123c53a5a` (`learner.rs`, `regressions/p03.rs`: reference-field & borrow-holder lines end at last use / lender invalidation per `design.md` §11 rule 4)
  - `ac43cd848` (`learner.rs`: lines inside unfinished expressions stay without words per Note 168; call-local ends on call row per `design.md` §4)
  - `aa641eccb` (`regressions/p05.rs`: `book/c5_04_struct_update` arrows on `..user1` L15 per `design.md` §13)
  - `351ffb3c8` (`fixture_facts.rs`, `regressions/p02.rs`: `vec![...]` moves through `vec!` call sign per `design.md` §11 table)
- Re-verified `pages` (2 real page bugs), `learner` (13 real page bugs), `fixture_facts` (4 real page bugs), `regressions` (4 real page bugs), alongside `book` (1), `page_basics` (1), `rv3_issues` (1 case / 2 assertions), and `user_macros` (1 open question).
- Audited all 61 rules of `drawing.rs` and `drawing_routes.rs` against `j11080-g1/core.artifacts/picture/` (26 Chromium checks) and wrote proposal (nothing deleted).
- Report written to `core.artifacts/combine-2/tests-3.md`.

## Missing Marks Repair on `cx/missing-marks` (2026-12-26)
- Branched `cx/missing-marks` from `origin/cx/core-night` (`74201126d`), cherry-picked the 6 test commits + `tests-3.md` (`40bd21731`), and implemented the unified route walk and vertical tick check in two commits (nothing pushed):
  - `a35e023d4`: `Unify route walk to follow call results through unnamed temporaries` (`routes.rs` `861 -> 858` total lines, `371 -> 351` walk lines; ONE unified walk replacing `walk` + `through`/`result`/`destination`; zero side maps; zero special cases for `[]`, `?`, or any name; `ways.rs` unchanged so certainty stays at the receiving expression per `words/wordings.md`).
  - `c119529b7`: `Match vertical exit-tick drop triangles in pages.rs` (`pages.rs` proximity matching + removed resolved `known_bugs/1582_maybe_held_assign_move_join` from `pages_known.tsv`; 0 dots across 4,782 pages lack a drop triangle).
- Verified on all 4,782 pages (`4,706` main + `76` extra, strict page-count assertions on both `125/b` and `after-commit`):
  - Missing variable receipts dropped `1,425 -> 191` (`-1,234`, -86.6%): `call_enum_destructured` `786 -> 2`, `try_branch_from_call` `229 -> 2`, `call_tuple_struct_destructured` `93 -> 4`, `index_call_deref_copy` `53 -> 0`, `call_ref_slice_pattern` `45 -> 1`, `index_call_reborrow` `30 -> 0`, `deref_call_deref_copy` `8 -> 1`.
  - `mark_pairs` vs `125/b`: `+1,330` arrows & `+1,330` `fn` signs on 761 main pages (`+10/+10` on 6 extra pages); all 35 removed arrows and 10 removed `fn` signs verified as 1-to-1 upgrades (`return>caller` -> call arrow or `:move` -> `:copy`). 20/20 random new arrows audited with full programs: all written calls, all real columns, 0 duplicate arrows.
  - Certainty check (`if let` / `while let` / `match` arm): exact match to `125/b` (`763/143/484` certain dots, `1` `may` on `or_pattern_if_let`, `0` `may` on new arrows).
  - `reader_check` v5: 0 rises on every semantic/agreement/story/geometry rule (`+4` `hover_unparsed_wording` on approved Wording 7.12). `one_to_one.py`: `-42` matching/MIR findings, `0` order/mutex/unnecessary-`may` rises (only expected `way_row_fork_skip_without_may` on newly-added `if let`/`while let`/`let else`/`match` arrows matching `words/wordings.md` Certainty).
  - Plugin unit tests: 405/405 passed; `book` 31/31 passed; `pages` 0 `drop` findings; both `1626` regression tests green.
- Report written to `core.artifacts/combine-2/missing-marks.md`.
