# Combine-2: `cx/neon-moves` + `origin/cx/opus-ends` and Repository Tests

- **Base:** `cx/neon-merged` (`3dcd654dd`; pages in `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10052-g1/merged`).
- **Branch 1 (`cx/neon-moves`, checkout):** `7436226a5` (5 commits; comparison pages in `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10192-g1/work/c1`).
- **Branch 2 (`origin/cx/opus-ends`):** `135ccaeb9` (6 commits, including the 4 follow-up commits fetched after the coordinator's 15:03:56-05:00 message; comparison pages in `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10217-g1/work/q4`).
- **Combination commit:** `cc420b831` (`Merge origin/cx/opus-ends (135ccaeb9) into combination`, atop `c6dfe4080` which resolved the two expected merge conflicts with zero fixes or clean-up: `rustviz-plugin/src/drawing/ways.rs` keeping `neon-moves`'s `moved` slice with `opus-ends`'s `seen.contains(&id)`, and `core.artifacts/tools/event_sentences.py` keeping `opus-ends`'s 3-line `EndCause` reader; `8121b7f04..135ccaeb9` merged cleanly with 0 conflicts).
- **Test-port commits (tests only, after all rendering/measurements):**
  - `feb8bfa2c`: `Apply tests.patch (ported rustviz-lib/tests and rv3_issues)` (clean apply, 0 fuzz).
  - `1de26e8d5`: `Update macro_note_only_for_own_macros for 25 Dec macro-written-function note decision` (the single expectation updated per `wordings-next.md` 25 December decisions).
- **Preserved driver, pages, and logs (combination `cc420b831`, kept on disk):**
  - Driver: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/bin/rv-plugin-driver` (and `cargo-rv-plugin`)
  - Written pages (4,706): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/main`
  - Rare pages (73): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/rare`
  - Combinations pages (4,510 ok / 14 rustc-refused): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/combinations`
  - All check logs & JSON/JSONL: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2/results/`

---

## 1. Comparison Table (`merged` vs. `c1` vs. `q4` vs. Combination `cc420b831`)

All counts below are directly measured on the exact same program sets (4,706 written, 73 rare, 4,510 combinations; 0 unseen programs touched). Format `f/p` = `findings / programs`.

| Measurement | `j10052/merged` (`3dcd654dd`) | `j10192/c1` (`neon-moves`) | `j10217/q4` (`opus-ends`) | **Now (`cc420b831`)** | Delta vs. `merged` |
|---|---:|---:|---:|---:|---:|
| **Tests, Clippy & Render** | | | | | |
| `rustviz-page` / `words` / `plugin` unit tests | 55 / 20 / 274 | — | — | **55 / 20 / 281** (+1 sub, 3 ign) | +7 tests, 0 fail |
| Clippy (`rustviz-plugin`, strict lints) | 0 warn / 0 err | 0 warn / 0 err | 0 warn / 0 err | **0 warn / 0 err** | Clean |
| Render: Written (4,706) | 4,705 ok + 1 notice | 4,705 ok + 1 notice | 4,705 ok + 1 notice | **4,705 ok + 1 notice** (0 fail) | 0 |
| Render: Rare (73) | 73 ok | 73 ok | 73 ok | **73 ok** (0 fail) | 0 |
| Render: Combinations (4,524) | 4,510 ok / 14 rustc | — | 4,510 ok / 14 rustc | **4,510 ok / 14 rustc** (0 fail) | 0 |
| **Structural Properties (`run_all.py`, Written 4,706)** | | | | | |
| P1 `dot_line_agree` | 0/0 | 0/0 | 0/0 | **0/0** | 0 |
| P2a bare end (line below) | 61/30 | 61/30 | 10/7 | **10/7** | **-51/-23** |
| P2a bare end (rustc CFG) | 29/10 | 29/10 | 0/0 | **0/0** | **-29/-10** |
| P2b ambiguous bare end | 99/66 | 99/66 | 8/8 | **8/8** | **-91/-58** |
| P2c, P3, P4a–e, P5, P6, P8, P9 | 0/0 | 0/0 | 0/0 | **0/0** | 0 |
| P10 call arrow names call | 212/171 | 212/171 | 212/171 | **212/171** | 0 |
| **TOTAL (P1–P9)** / **(P1–P10)** | **189/99** / 401/264 | 189/99 / 401/264 | 18/15 / 230/184 | **18/15** / **230/184** | **-171/-84** |
| **Frozen Strict Judge (`text_truth.py` + `review9`)** | | | | | |
| Confirmed | 308,813/4,705 | 308,814/4,705 | 309,222/4,705 | **309,223/4,705** | **+410/0** |
| Undecided (`unread`) | 5,780/1,573 (`919`) | 5,781/1,573 (`919`) | 5,780/1,573 (`919`) | **5,781/1,573** (`919`) | **+1/0** (§2.2) |
| Raw contradicted | 13,796/2,957 | 13,796/2,957 | 13,577/2,946 | **13,577/2,946** | **-219/-11** |
| After `account_strict` + `review9` | 8,637/2,423 | 8,637/2,423 | 8,421/2,414 | **7,460/2,201** | **-1,177/-222** |
| **`strict_judge.py` (Rules 10–15, Written 4,706)** | | | | | |
| Newly confirmed | 6,260/1,985 | 6,320/1,988 | 6,186/1,989 | **5,759/1,836** | (smaller `review9` input) |
| **Remaining** | **2,377/990** | **2,317/984** | **2,235/982** | **1,701/781** | **-676/-209** |
| — `passage endpoints` | 970 | 970 | 1,015 | **541** | **-429** |
| — `release of a loan` | 559 | 559 | 372 | **372** | **-187** |
| — `destination of an operand` | 234 | 174 | 234 | **174** | **-60** |
| — all other 10 groups combined | 614 | 614 | 614 | **614** | 0 |
| `FIXED_MUST_REMAIN` (8 named marks) | 8/8 remaining | 8/8 remaining | 7 fixed, 1 rem. (`kept_borrows_top`) | **7 fixed, 1 rem.** (`kept_borrows_top`) | 7/8 fixed |
| Planted faults / synthetic array faults | 14,756/14,756 / 50/50 | 14,936/14,936 / — | 14,551/14,551 / — | **13,422/13,422** / **50/50** | 100% caught |
| **`move_lines.py` (Written 4,706)** | | | | | |
| **Total issues** | **31/15** | **21/15** | **31/15** | **21/15** | **-10/0** (-16 struct, +6 guard) |
| Planted faults (9 kinds × 25) | 225/225 | 225/225 | 225/225 | **225/225** | 100% caught |
| **Reader Check v5 (`reader_check.py`)** | | | | | |
| Written (4,706): **non-unparsed** (unparsed `&T`) | **156/82** (6,011) | **142/79** (6,011) | **156/82** (6,011) | **142/79** (6,011) | **-14/-3** (`move_line_mismatch` 38→24) |
| Rare (73): **non-unparsed** (unparsed `&T`) | **12/4** (51) | — | — | **11/3** (51) | **-1/-1** |
| Combinations (4,510): **non-unparsed** (unparsed `&T`) | **65/64** (15,446) | — | — | **65/64** (15,446) | 0 |
| **Columns Check v5 (`neighbours_check.py`)** | | | | | |
| Written (4,706) / Rare (73) / Comb (4,510) | 17/9 / 0/0 / 248/138 | 17/9 / — / — | 17/9 / — / — | **17/9 / 0/0 / 248/138** | 0 / 0 / 0 |
| **Internal Audits** | | | | | |
| `event_coverage` (Written / Rare / Comb) | Crash (`KeyError`) / 5,481 gaps | 0 err (main/rare) | 5,540+28 gaps (main) / 0 (rare) | **0 errors / 0 errors / 0 errors** | **All cleared** (all planted caught) |
| `svg_audit` (Written / Rare) | 11/7, 87/32 / 7/2 | identical | identical | **11/7, 87/32 / 7/2** | 0 |
| `drop_census` (Written / Rare): `said` / normal | 12,995/13,766 / 233/271 | identical | identical | **12,995/13,766 / 233/271** | 0 |
| `drop_paths` (Written / Rare) | 0 err (1,033/529) / 0 err (39/10) | identical | identical | **0 err (1,033/529) / 0 err (39/10)** | 0 |

---

## 2. Branch Interaction Audit & Every Rising Count

### 2.1 First Thing to Report: Marks Right in One Branch (`c1` or `q4`) and Wrong in the Combination

**Zero interaction regressions.** Across every check (`run_all.py`, `move_lines.py`, `strict_judge.py`, frozen `truth-all.tsv`, `reader_check.py` v5, `neighbours_check.py` v5, and `event_coverage.py`):
- **0 marks** are wrong in `combined-v2` that were right in both `c1` and `q4`.
- **0 marks** are wrong in `combined-v2` that were right in `q4` (i.e. `neon-moves` did not break a single `opus-ends` fix).
- `combined-v2` strictly dominates both branches simultaneously:
  - It gets `q4`'s `P1–P9` (`18/15`), `q4`'s `release of a loan` (`372`), `c1`'s `destination of an operand` (`174`), `c1`'s `move_lines` (`21/15`), and `c1`'s `reader_check` v5 (`142/79`).
  - Combining `c1`'s `next_limits.py` + `account_strict.py` (`6ddcf3328`) with `q4`'s `ends.rs` + `order` eliminates **all 5,540+28 `event_coverage` unaccounted-gap errors** (`0 errors` across all 4,706 + 73 + 4,510 pages) and drops `strict_judge` remaining from `2,317` (`c1`) / `2,235` (`q4`) down to **`1,701/781`**.

Where `combined-v2` inherits a check finding that existed in **one** branch (not the other), every single case is itemized below:

1. **In `c1` + `combined-v2`, NOT in `q4` (`move_lines`: +6 marks, net -10 vs. `q4` because 16 struct-update issues were fixed):**
   - **Which marks:** 6 `wrong_move_row` lines across 4 multi-line match-guard programs:
     - `inline__drop_glyphs_matching_a_variant_does_not_prove_its_payload_is_left` (`t@L8-9`, says L5 vs. expected L3)
     - `inline__geometry_routes_guard_residual_qualifies_a_move_of_the_mutable_referen` (`a@L6-8`, `a@L10-11`, says L5 vs. L3)
     - `inline__review_guards_a_renamed_binding_keeps_the_stored_value` (`a@L6-8`, `a@L10-11`, says L5 vs. L3)
     - `inline__shadow_identity_a_later_let_in_a_guard_shadows_the_previous_link_first` (`a@L7-8`, says L5 vs. L3)
   - **Sample read (`inline__review_guards_a_renamed_binding_keeps_the_stored_value`):**
     ```rust
     pub fn f(mut a: String, b: bool) {
         match a {
             mut x if {
                 let ok = x.is_empty();
                 ok && b
             } => {
                 x.clear();
             }
             _ => drop(a),
         }
     }
     ```
     The drawn move dot `a@L5:dot:move` (`a moves into x.`) sits on **L5** because `a` is only moved into `x` after the guard finishes on L5 (if the guard fails, `_ => drop(a)` runs). Previously `a@L6-8` contradicted the dot by saying `"a moved on L3"`. Commit `a431da389` aligned the line text to `"a moved on L5"` (which also fixed 14 `story_move_line_mismatch` findings in v5 `reader_check`).
   - **Fault:** **Check (`move_lines.py`)** compares against rustc's MIR `site_line` (the `mut x` pattern span on L3) rather than the post-guard settled row L5. The page is internally consistent and right.

2. **In `q4` + `combined-v2`, NOT in `c1` (`P2a`: +2 marks; `strict_judge`: +19 marks, net -616 vs. `c1`):**
   - **2 `P2a_bare_end_still_borrowed` / 3 `strict_judge` `ends/kept` marks** on `rv3_issues__1747_holder_overwritten_loop` L7 (`b@L7:dot:borrow+return`, `hold>b@L7:arrow:static_die`, `hold@L7:dot:acquire+return`):
     - Code: `for _ in 0..n { hold = H { r: &b }; }` (L6–8).
     - Now says: `"The immutable borrow of b ends here. hold.r borrows b immutably."` (replacing the old `"may end here"`). Overwriting `hold` unconditionally ends the *previous* iteration's borrow of `b`, then begins the *new* borrow of `b`.
     - **Fault:** **Check (`P2a` & frozen judge)** conflates the new borrow of `b` starting on L7 with the previous pass's borrow ending on L7. The page is right.
   - **3 `strict_judge` `ends/paths` marks** on `geometry_1907__rv3_1907_2711_07_arrow_along_leg` L4 (`o@L4:dot:borrow+return`, `x>o@L4:arrow:static_die`, `x@L4:dot:acquire+borrow+return`):
     - Code: `let r = o.as_ref().unwrap(); if let Some(x) = &o && x.len() > 1 && flag { ... } else { println!("{}", r); }`
     - Now says bare `"The immutable borrow of o ends here."` (removing the old duplicate `"x isn't used after this, so ... ends here. ... may end here."`). `x`'s borrow genuinely ends on L4, while `r`'s separate borrow continues into `else` L7; `x` isn't named because on the `None` path there is no `x`.
     - **Fault:** **Ambiguous page (known open item in `q4` `fixes.md`) + Check:** true of `x`'s borrow, but bare wording doesn't distinguish `x`'s borrow from `r`'s.
   - **13 `strict_judge` `oneend` arrows** (`iter_mut_holder_1399` L52, `known_bugs__1732_stored_loan_kinds` L34 ×2, `let_else_holder_1446` L9 & L18, `let_else_holder_return_1458` L11/L21/L44 ×4, `no_crash__cycle_three_types` L9 & L10, `rv3_issues__1732_ref_to_one_of_two_holders` L11 ×2):
     - Sample (`let_else_holder_1446` L9: `let Some(f) = p else { return };`): `p>v@L9:arrow:static_die` now says `"The immutable borrow of v may end here. v is borrowed immutably by f. You can only read v or borrow it immutably here."` — dropping `"p isn't used on this branch"` because `f` keeps `v` borrowed on the `Some` path.
     - **Fault:** **Check (`text_truth.py` / `strict_judge.py`)**: the page is right (`v`'s borrow only *may* end on L9), while frozen `text_truth.py` demands `"p"` be named on every `p>v` arrow.

### 2.2 Every Rising Count vs. `j10052-g1/merged`

Only **one** top-level count rose vs. `j10052-g1/merged`:
- **Frozen `truth-all.tsv` `undecided`: `5,780 -> 5,781` (+1 mark):** `inline/review_guards_a_renamed_binding_keeps_the_stored_value` `a@L6-8:line:full_privilege_uninit` (`"a moved on L5, so you can’t use a."`), where `text_truth`'s `asked` check confirmed the line while its `read` check expected L3. **Fault: Check** (same post-guard settled move row as §2.1 #1).

*(Note: within frozen `truth-all.tsv`, `one end` rose `1,042 -> 1,198` (`+156`) for the same reason documented in `q4` `fixes.md` — holders are now named on release arrows only when every way agrees on one holder — while total raw contradicted fell `13,796 -> 13,577` (`-219`), `review9` fell `8,637 -> 7,460` (`-1,177`), and `strict_judge` remaining fell `2,377 -> 1,701` (`-676`).)*

---

## 3. Repository Tests (`tests.patch` on Combination `cc420b831`)

`tests.patch` (rebased on `e1b2b7e2e`, touching only `rustviz-lib/tests/` and 3 `.expect.toml` files) applied cleanly as commit `feb8bfa2c`. All 18 `rustviz-lib` integration test targets were run with `$OUT/bin` on `PATH` (including `RV3_ISSUES_STRICT=1` for `rv3_issues`).

### 3.1 Expectation Change Authorized by `wordings-next.md` (Decisions of 25 December)

Exactly **1** test expectation conflicted with the maintainer's 25 December decisions at the end of `wordings-next.md`, and was updated in commit `1de26e8d5`:
1. **`rustviz-lib/tests/no_crash.rs` (`macro_note_only_for_own_macros`, line 82):**
   - Snippet: `macro_rules! f { () => { fn f(x: i32) -> i32 { let y = x; y } }; } f!(); fn main() { let a = f(1); println!("{a}"); }`
   - `tests.patch` (made on `e1b2b7e2e` before the macro-function note was restored) asserted `rv.notes().is_empty()`.
   - **`wordings-next.md` (25 December):** *"A function that a macro writes isn't drawn, and a note below the page says so: '`size` is written by a macro, so RustViz doesn't draw it.'"*
   - Updated that single snippet's expected notes to `&["`f` is written by a macro, so RustViz doesn't draw it."]` (keeping `&[]` on all other 6 snippets). With this change, `no_crash` passes **31/31**.

No other test expectation was changed.

### 3.2 Accounting of the 115 Failing Assertions (17 Causes) from `port-tests.md`

| `port-tests.md` Cause | `e1b2b7e2e` | **Gone** | **Left** | **New** | Status & Fault of What Remains |
|---|---:|---:|---:|---:|---|
| **Gap 1:** Projected fields behind `&`/`&mut` omit `CantMoveOut` | 40 | **40** | 0 | **1** | **All 40 fixed!** 1 new (`moves_nested_struct_field` `home.street:name`) = **Test at fault** |
| **Gap 2:** Dangling borrow-holding containers drawn usable | 14 | **5** | 9 | 0 | **Product fixed (`5c0ef10a7`)!** All 9 remaining `NoUse` assertions = **Test at fault** |
| **Gap 3:** `vec![...]` macro loses move destination / unwind row | 11 | 0 | 11 | 0 | Left (7 `fixture_facts`, 2 `regressions`, 2 `rv3_issues`) — **Page at fault** |
| **Gap 4:** Known-empty enum variants (`None`/unit) drop notch | 10 | 0 | 10 | 0 | Left (8 `learner`, 2 `regressions`) — **Page at fault** (open MIR `needs_drop` question) |
| **Gap 5:** Projected fields of refs/structs run past last use | 8* | **7** | 1 | **2** | **Product fixed (`e7808acbc`)!** 1 left (`lifetimes_editor_holds_mut`) + 2 new (`box_walk_to_the_end`, `match_mut_self_field_push_or_fill`) = **Test at fault** |
| **Gap 6:** Multi-line `&mut self` + closure (`retain` & empty tooltips) | 8* | **4** | 4 | 0 | All 4 `retain` `Unusable` **gone!** 4 left (3 empty tooltips + `comparisons@L7:dot`) — **Page at fault** (3) / **Test nuance** (1) |
| **Gap 7:** Unusable branch line in moving `match` arm has `""` | 4 | 0 | 4 | 0 | Left (`cow_match_in_loop` ×2, `match_loop_last_arm_moves` ×2) — **Page at fault** |
| **Gap 8:** Chained reborrow omits `"until it returns"` / `BorrowEnds` | 3 | 0 | 3 | 0 | Left (`learner` ×3) — **Page at fault** |
| **Gap 9:** Slice/array ref pattern destructuring omits borrow arrow | 3 | 0 | 3 | 0 | Left (`learner` ×3) — **Page at fault** |
| **Gap 10:** Self-assignment of ref draws self-copy arrow | 3 | 0 | 3 | 0 | Left (`fixture_facts` ×3) — **Page at fault** |
| **Gap 11:** Or-pattern partial move + field reassign drop wording | 3 | 0 | 3 | 0 | Left (`fixture_facts` ×3) — **Page at fault** |
| **Gap 12:** Copying `Copy` element out of `Vec` index omits arrow | 2 | 0 | 2 | 0 | Left (`regressions` `element_copied_on` ×2) — **Page at fault** |
| **Gap 13:** `// rustviz: skip` on `let` ignored | 2 | 0 | 2 | 0 | Left (`page_basics`, `fixture_facts`) — **Page at fault** |
| **Gap 14:** Macro-written function missing note below page | 1 | **1** | 0 | 0 | **Gone!** Fixed by `cx/neon-names` (`user_macros` passes) |
| **Gap 15:** Call before `?` (`"5".parse()?`) omits call arrow | 1 | 0 | 1 | 0 | Left (`book` `x10_existing_question_mark`) — **Page at fault** |
| **Gap 16:** Conditionally emptied `Box` at `?` lacks hollow triangle | 1 | 0 | 1 | 0 | Left (`pages` `1601_box_contents_leg`) — **Page at fault** |
| **Gap 17:** Tail `match` arm branch line extends past `match` brace | 1 | 0 | 1 | 0 | Left (`learner` `enums_matches_before_move`) — **Page at fault** |
| **New (struct-update row fix `6b03a16fa`):** `book/c5_04_struct_update` | — | — | — | **2** | **New (`regressions/p05` ×2):** pinned old buggy L14 arrow row instead of L15 `..user1` — **Test at fault** |
| **Total (real-gap assertions)** | **115** | **57** | **58** | **5** | **57/115 (49.6%) gone; 48 real page gaps left; 15 test-at-fault (10 left + 5 new)** |
| *Open Question 1:* `user_macros::a_closure_a_user_macro_makes_has_a_note` | 1 | 0 | 1 | 0 | Left (open design question: whether macro-made closure still gets a note) |

*\*Note: In `port-tests.md`, the headings of Gap 5 and the second "Gap 5" (Gap 6) wrote 7 and 4 while their bodies and §2 summary table counted 8 and 8 (`110 + 1 + 4 = 115`).*

**Suites passing 100% now (after `1de26e8d5`):** `async_code` (31/31), `bin_crate` (7/7), `borrow` (37/37), `errors` (3/3), `no_crash` (31/31), `plugin_output` (5/5), `shapes` (30/30), `toolchain_scaffold` (1/1). (`rv3_issues`: 275/276 issue cases pass, 5,024/5,026 assertions hold; only `1779` fails under `RV3_ISSUES_STRICT=1`.)
*(Unported legacy tests outside `tests.patch`: `drawing.rs` and `drawing_routes.rs` still check against pre-rv3-core `known.tsv` and old geometry/route expectations like `fork-without-dot: 5,347` and `mark-without-text: 16,638`; they were not part of `tests.patch` or `port-tests.md`.)*

---

### 3.3 Every Remaining Failing Cause (One Whole Program Each, Page vs. Test at Fault)

#### A. Remaining Test-at-Fault Failures (15 assertions across 4 causes — all caused by real product fixes)

1. **Struct-update arrows moved from buggy L14 to true `..user1` line L15 (2 new assertions in `regressions/p05`, Test at fault)**
   - Failing: `book/c5_04_struct_update` expects `user1.username>user2.username@L14:arrow` and `user1.active>user2.active@L14:arrow`. Commit `6b03a16fa` fixed Cause 3 so both arrows sit on L15 (`..user1`), matching Rust.
   - Whole program (`rustviz-plugin/tests/book/c5_04_struct_update.rs`):
     ```rust
     struct User {
         active: bool,
         username: String,
         email: String,
     }

     fn main() {
         let user1 = User {
             active: true,
             username: String::from("someusername123"),
             email: String::from("someone@example.com"),
         };
         let user2 = User {
             email: String::from("another@example.com"),
             ..user1
         };
         println!("{} {} {}", user2.active, user2.username, user1.email);
     }
     ```

2. **Non-`Copy` field behind `&mut` now accurately reports `CantMoveOut` (1 new assertion in `learner`, Test at fault)**
   - Failing: `moves_nested_struct_field` expects `home.street:name` to say `MoveType("home.street")` (`"String isn't Copy, so assigning or passing home.street moves it."`). Because `home` is `&mut Address`, moving `home.street` is `E0507`; fixing Gap 1 made the header accurately say `"home.street can’t be moved out through home."`.
   - Whole program (`rustviz-plugin/tests/learner/moves_nested_struct_field.rs`):
     ```rust
     struct Address {
         street: String,
         city: String,
     }
     struct Person {
         name: String,
         home: Address,
     }
     fn relocate(p: &mut Person, city: String) -> String {
         let home = &mut p.home;
         home.street.clear();
         std::mem::replace(&mut home.city, city)
     }
     fn main() {
         let home = Address { street: String::from("Elm 1"), city: String::from("Rome") };
         let mut kim = Person { name: String::from("Kim"), home };
         let old = relocate(&mut kim, String::from("Oslo"));
         let Address { city, .. } = kim.home;
         println!("{} left {old} for {city}", kim.name);
     }
     ```

3. **Projected fields of references / borrow-holding structs now end at parent's last use (1 left + 2 new assertions in `learner`, Test at fault)**
   - Failing: `lifetimes_editor_holds_mut` (`editor.edits@L18-21:line` `NoUse`), `box_walk_to_the_end` (`Solid("stop.next", 14, 16)`), `match_mut_self_field_push_or_fill` (`Solid("self.items", 15, 16)`). Commit `e7808acbc` bounded projected fields by their parent reference's/holder's last use (`L18`, `L14`, `L13`) per `design.md` §11 rule 4, so no line exists past those rows.
   - Whole program (`rustviz-plugin/tests/learner/lifetimes_editor_holds_mut.rs`):
     ```rust
     struct Editor<'a> {
         text: &'a mut String,
         edits: usize,
     }

     impl<'a> Editor<'a> {
         fn add(&mut self, word: &str) {
             self.text.push_str(word);
             self.edits += 1;
         }
     }

     fn main() {
         let mut text = String::from("one");
         let mut editor = Editor { text: &mut text, edits: 0 };
         editor.add(" two");
         editor.add(" three");
         let count = editor.edits;
         text.push('.');
         println!("{} edits: {}", count, text);
     }
     ```

4. **Dangling borrow-holding containers now end their line at lender invalidation rather than drawing a `NoUse` dashed line (9 left assertions: 2 `regressions` + 7 `learner`, Test at fault)**
   - Failing: `arm_local_lender_outer_holder_1498` (`vr@L12-13`, `vr@L46-47` `NoUse("vr")`, got `[]`), and 7 `learner` tests (`iter_filter_map_keeps_bad` `bad@L14-16`, `iter_peekable_runs` `runs@L13-15`, `iter_rev_take_collect` `recent@L7-11`, `iter_zip_by_hand` `pairs@L12-15`, `sets_intersection` `both@L7-11`, `strings_collect_words` `words@L8-11`, `strings_rest_after_comma` `fields@L11-13`). Verified on every rendered page: `5c0ef10a7` stops the container's line right at the lender-conflict row (`L15`, `L14`, `L8`, `L13`, `L8`, `L9`, `L12`, or last use before arm-local drop), leaving no usable line past the conflict (`P8 usable past lender conflict = 0/0`). The `NoUse` queries either find no segment (`1498`) or match the valid pre-conflict segment (`L13-15`, `L7-8`, etc.).
   - Whole program (`rustviz-plugin/tests/learner/iter_filter_map_keeps_bad.rs`):
     ```rust
     fn main() {
         let input = String::from("4 x 15 y");
         let mut bad = Vec::new();
         let numbers: Vec<i32> = input
             .split(' ')
             .filter_map(|word| match word.parse() {
                 Ok(number) => Some(number),
                 Err(_) => {
                     bad.push(word);
                     None
                 }
             })
             .collect();
         println!("{numbers:?}, skipped {bad:?}");
         drop(input);
     }
     ```

---

#### B. Remaining Page-at-Fault Failures (48 assertions across 13 causes + 1 Open Question)

1. **Gap 3 — `vec![...]` macro expansion loses move destination, move arrows, and unwind drop row (11 assertions: 7 `fixture_facts`, 2 `regressions`, 2 `rv3_issues`; Page at fault)**
   - `vec![s, t]` routes moved elements into the macro's internal `Box<MaybeUninit<[T; N]>>` temporary and stops instead of drawing move arrows to `v` / `caller` / `lv` / `cv`; `1779`'s unwind drop of `call_s` sits on closing brace L12 instead of panicking call row L8.
   - Whole program (`rustviz-plugin/tests/vec_macro_moves.rs`):
     ```rust
     fn keep(v: Vec<String>) -> usize { v.len() }

     fn wrap(q: String) -> Vec<String> {
         vec![q]
     }

     fn main() {
         let s = String::from("a");
         let t = String::from("b");
         let v = vec![s, t];
         let w = String::from("w");
         let h = vec![w; 2];
         let m = String::from("m");
         let n = keep(vec![m]);
         let r = wrap(String::from("r"));
         println!("{:?} {:?} {} {:?}", v, h, n, r);
     }
     ```

2. **Gap 4 — Known-empty enum variants (`None`, unit variants) draw a drop notch and say an old value is dropped (10 assertions: 8 `learner`, 2 `regressions`; Page at fault / open MIR `needs_drop` question)**
   - In `None => slot = Some(String::from("b"))`, `slot@L5:dot` draws a filled drop notch and says `"The Option that slot owned is dropped here."` because MIR emits `drop_in_place` on `Option<String>` even in the `None` arm.
   - Whole program (`rustviz-plugin/tests/learner/match_refill_when_none.rs`):
     ```rust
     fn main() {
         let mut slot = Some(String::from("a"));
         match slot {
             Some(_) => println!("full"),
             None => slot = Some(String::from("b")),
         }
         println!("{slot:?}");
     }
     ```

3. **Gap 6 (remainder) — Multi-line call / closure stretches have empty tooltips `""` (4 assertions in `learner`: `iter_flat_map_teams` `teams@L4-7`, `option_get_or_insert_with` `self@L10-11`, `vecs_sort_counting_comparisons` `words@L4-7` & `comparisons@L7:dot`; Page at fault on 3 empty tooltips; `comparisons@L7:dot` has `"until it returns"` on L4)**
   - Multi-line call stretches (`words@L4-7:line:revoked_privilege`, `teams@L4-5/5-6/6-7:line:partial_privilege`, `self@L10-11:line:revoked_privilege`) carry empty tooltips `""` instead of stating the active borrow.
   - Whole program (`rustviz-plugin/tests/learner/vecs_sort_counting_comparisons.rs`):
     ```rust
     fn main() {
         let mut words = vec![String::from("fig"), String::from("banana"), String::from("kiwi")];
         let mut comparisons = 0;
         words.sort_by(|a, b| {
             comparisons += 1;
             b.len().cmp(&a.len())
         });
         println!("{words:?}");
         if comparisons > 2 {
             println!("{comparisons} comparisons");
         }
     }
     ```

4. **Gap 7 — Unusable branch line inside a moving `match` arm has an empty tooltip `""` (4 assertions in `learner`: `cow_match_in_loop` ×2, `match_loop_last_arm_moves` ×2; Page at fault)**
   - `text@L12-13:branch_line:full_privilege_uninit` has tooltip `""` instead of `Gone("text")` + `NoUse("text")`.
   - Whole program (`rustviz-plugin/tests/learner/cow_match_in_loop.rs`):
     ```rust
     use std::borrow::Cow;

     fn main() {
         let words = [String::from("hi"), String::from("bye")];
         for word in &words {
             let mut text = Cow::Borrowed(word.as_str());
             if text.len() < 3 {
                 text.to_mut().push('!');
             }
             match text {
                 Cow::Borrowed(s) => println!("same {}", s),
                 Cow::Owned(s) => println!("changed {}", s),
             }
         }
     }
     ```

5. **Gap 8 — Chained method/index reborrow omits `"until it returns"` / `BorrowEnds` (3 assertions in `learner`: `question_own_error`, `question_wraps_parse_error`, `vecs_clone_out_of_index`; Page at fault)**
   - `text@L10:dot` says only `"trim reborrows what text points to immutably."` with no `"until it returns"` or `BorrowEnds`.
   - Whole program (`rustviz-plugin/tests/learner/question_wraps_parse_error.rs`):
     ```rust
     use std::num::ParseIntError;

     #[derive(Debug)]
     enum AgeError {
         Parse(ParseIntError),
         TooOld(u32),
     }

     fn read_age(text: &str) -> Result<u32, AgeError> {
         let age = text.trim().parse::<u32>().map_err(AgeError::Parse)?;
         if age > 150 {
             return Err(AgeError::TooOld(age));
         }
         Ok(age)
     }

     fn main() {
         let mut ages = Vec::new();
         for text in [" 41", "x", "900"] {
             match read_age(text) {
                 Ok(age) => ages.push(age),
                 Err(AgeError::Parse(cause)) => println!("{text}: {cause}"),
                 Err(AgeError::TooOld(age)) => println!("{age} is too old"),
             }
         }
         println!("{ages:?}");
     }
     ```

6. **Gap 9 — Slice/array reference pattern destructuring omits borrow arrow to `last` (3 assertions in `learner`: `slices_pattern_ends_or_else`, `slices_pattern_ends_smallest`, `slices_pattern_swap_ends`; Page at fault)**
   - `let [first, .., last] = &mut names;` omits `Arrow("names", "last", 3)`.
   - Whole program (`rustviz-plugin/tests/learner/slices_pattern_ends_smallest.rs`):
     ```rust
     fn main() {
         let mut names = [String::from("Zoe"), String::from("Abe"), String::from("Mo")];
         let [first, .., last] = &mut names;
         std::mem::swap(first, last);
         println!("{names:?}");
     }
     ```

7. **Gap 10 — Self-assignment of a reference draws a self-copy arrow `"r is copied into r."` (3 assertions in `fixture_facts`: `assign_branch_keeps_ref_1430`, `reassign_same_loan_1497_1517` ×2; Page at fault)**
   - `best = if ... { &b } else { best };` draws a redundant self-copy on `best`.
   - Whole program (`rustviz-plugin/tests/assign_branch_keeps_ref_1430.rs`):
     ```rust
     fn main() {
         let a = String::from("a");
         let b = String::from("bb");
         let e = String::from("eee");
         let mut best = &a;
         best = if b.len() > best.len() { &b } else { best };
         println!("{}", best);
         best = match e.len() { 3 => &e, _ => best };
         println!("{}", best);
         best = if a.len() > 5 { &a } else if b.len() > 5 { &b } else { best };
         println!("{}", best);
         let mut s = String::from("s");
         let mut t = String::from("t");
         let mut m = &mut s;
         m.push('!');
         m = if t.len() > 0 { &mut t } else { m };
         m.push('?');
         println!("{} {}", s, t);
     }
     ```

8. **Gap 11 — Or-pattern partial move followed by field reassignment reports conditional whole-struct drop instead of definite `p.a` drop + conditional `p.b` drop (3 assertions in `fixture_facts`: `or_pattern_let_different_fields_reassign` ×2, `or_pattern_let_reassign_holds`; Page at fault)**
   - After `p.a = String::from("c");`, `p.a` is definitely dropped and `p.b` conditionally dropped, but neither is stated on its field.
   - Whole program (`rustviz-plugin/tests/or_pattern_let_different_fields_reassign.rs`):
     ```rust
     struct P { a: String, b: String }
     fn main() {
         let mut p = P { a: String::from("a"), b: String::from("b") };
         let (P { a: x, .. } | P { b: x, .. }) = p;
         println!("{}", x);
         p.a = String::from("c");
         println!("{}", p.a);
     }
     ```

9. **Gap 12 — Copying a `Copy` element out of `Vec` indexing omits copy arrow (2 assertions in `regressions/p07`: `element_copied_on` `v>show@L26`, `v>pair.0@L28`; Page at fault)**
   - `show(v[1]);` and `let pair = (v[0], x);` omit the copy arrows from `v`.
   - Whole program (`rustviz-plugin/tests/element_copied_on.rs`):
     ```rust
     fn show(n: i32) {
         println!("{n}");
     }

     fn pick(v: &Vec<i32>, i: usize) -> i32 {
         v[i]
     }

     fn cell(grid: &Vec<Vec<u8>>, row: usize, col: usize) -> u8 {
         grid[row][col]
     }

     fn wrap(v: &Vec<i32>) -> Option<i32> {
         Some(v[0])
     }

     fn early(v: Vec<i32>) -> i32 {
         if v.len() > 3 {
             return v[3];
         }
         0
     }

     fn main() {
         let v = vec![1, 2, 3];
         show(v[1]);
         let x = v[2];
         let pair = (v[0], x);
         let a = [4, 5, 6];
         show(a[1]);
         println!("{} {}", pair.0, pick(&v, 0));
     }
     ```

10. **Gap 13 — `// rustviz: skip` on `let` is ignored (2 assertions: `page_basics::skipped_variables_are_not_coloured_in_the_code_panel`, `fixture_facts` `skip_marker_let`; Page at fault)**
    - `q` with `// rustviz: skip` is still coloured in the code panel and emits events/drops.
    - Whole program (`rustviz-plugin/tests/skip_marker_let.rs`):
      ```rust
      fn main() {
          let s = String::from("kept");
          let q = String::from("skipped"); // rustviz: skip
          println!("{} {}", s, q);
      }
      ```

11. **Gap 15 — Call before `?` (`"5".parse()?`) omits call arrow into bound variable (1 assertion in `book`: `x10_existing_question_mark`; Page at fault)**
    - `parse>n@L2:arrow` is absent.
    - Whole program (`rustviz-plugin/tests/book/x10_existing_question_mark.rs`):
      ```rust
      fn parse() -> Result<i32, std::num::ParseIntError> {
          let n: i32 = "5".parse()?;
          Ok(n)
      }

      fn main() {
          let _ = parse();
      }
      ```

12. **Gap 16 — Conditionally emptied `Box` at `?` early return has `DroppedIfThere` text but no hollow drop triangle (1 assertion in `pages`: `rv3_issues/1601_box_contents_leg` `bt@L11:dot`; Page at fault)**
    - `bt@L11:dot:owner_go_out_of_scope` says `bt` is dropped if still present, without a hollow drop triangle.
    - Whole program (`rustviz-plugin/tests/rv3_issues/1601_box_contents_leg.rs`):
      ```rust
      fn run(c: bool, d: bool, e: bool, v: Vec<u8>) -> Option<u8> {
          let mut bt = Box::new(String::from("ab"));
          if c {
              let _s = *bt;
          }
          if d {
              bt = Box::new(String::from("cd"));
          }
          if e {
          } else {
              let _n = v.last()?;
          }
          Some(0)
      }
      ```

13. **Gap 17 — Tail `match` arm branch line extends past `match` closing brace to function closing brace (1 assertion in `learner`: `enums_matches_before_move` `Unusable("order", 13, 14)`; Page at fault)**
    - `order` stays drawn usable on L13–14 after the `match` has already moved `order`.
    - Whole program (`rustviz-plugin/tests/learner/enums_matches_before_move.rs`):
      ```rust
      enum Order {
          Pending(String),
          Sent,
      }

      fn cancel(order: Order) -> Option<String> {
          if matches!(order, Order::Sent) {
              return None;
          }
          match order {
              Order::Pending(item) => Some(item),
              Order::Sent => None,
          }
      }

      fn main() {
          println!("{:?}", cancel(Order::Pending(String::from("tea"))));
          println!("{:?}", cancel(Order::Sent));
      }
      ```

14. **Open Question 1 — `user_macros::a_closure_a_user_macro_makes_has_a_note` (1 test in `user_macros`; Open design question)**
    - The page draws `s@L5:dot` directly (`Borrows`/`Moves`) with `rv.notes() == []`, while the old test expects `"RustViz doesn't draw what the closure or \`async\` block that \`act!\` makes on line 5 does with \`s\`."` (`design.md` §0 removed "not shown" notes for closures, and `wordings-next.md` 25 December specifies a note only for macro-written *functions*).
    - Whole program (first case of `user_macros.rs`):
      ```rust
      macro_rules! act { ($e:expr) => { let f = || $e.len(); drop(f()); }; }
      fn main() {
          let mut s = String::from("a");
          s.push('z');
          act!(s);
      }
      ```
