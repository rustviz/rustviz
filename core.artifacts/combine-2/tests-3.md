# Repository Tests on `origin/cx/core-night` (`2bf073b19`)

- **Base:** `origin/cx/core-night` (`2bf073b19`, fast-forward descendant of `a83bc085b`, 34 commits after `combine-2`).
- **Driver built from `2bf073b19`:** `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/core-night/bin/{rv-plugin-driver,cargo-rv-plugin}`.
- **Full test logs:** `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/core-night/{repo-tests,repo-tests-after}/`.
- **Progress since `combine-2` (`cc420b831`) on `core-night` (`2bf073b19`):**
  - `fixture_facts`: 14 → 11 before test updates (all 3 Gap 10 self-copy failures fixed by `5b6bb3c63`) → **4 real page bugs** after decided test updates.
  - `learner`: 34 → 32 before test updates (2 of 3 Gap 9 slice-pattern failures fixed by `0f78977ad`) → **13 real page bugs** after decided test updates.
  - `regressions`: 10 before → **4 real page bugs** after decided test updates.
  - `pages`: 141 new before (138 clean joined-`&T` + index headers per Note 176, 2 raw-`*` `ThroughDeref` headers, 1 `drop` bug) → **2 real page bugs** after Note 176 limit update (`1601_box_contents_leg` + `txfix24`; `txfix26` and all 24 raw-`*` headers reported below).
  - `book` (**1**), `page_basics` (**1**), `rv3_issues` (`RV3_ISSUES_STRICT=1`: **1 case / 2 assertions**), `user_macros` (**1 Open Question**) unchanged.
  - **9 targets pass 100%:** `async_code` (32/32), `bin_crate` (7/7), `borrow` (38/38), `errors` (3/3), `no_crash` (32/32), `plugin_output` (5/5), `render_budget` (3/3), `shapes` (31/31), `toolchain_scaffold` (1/1).
- **Test-only commits made on top of `2bf073b19` (none pushed; zero product edits):** `319612bc3`, `9ebc59ac5`, `123c53a5a`, `ac43cd848`, `aa641eccb`, `351ffb3c8` (all itemized in §2).

---

## 1. Pages at Fault (To the Coordinator — Not Mended Here)

Every remaining failing assertion across the ported `rustviz-lib/tests` suite (27 assertions across 11 causes, plus 1 Open Question in `user_macros`) is a genuine page/core fault, ordered by priority and frequency.

### Page Fault 1 — Overloaded `Deref` headers print raw `*x` / `**pair` / `***pair` (violates `design.md` §4 & Note 176; 1 failing assertion in `pages` + 23 more across 17 main pages)
- **Programs & marks:**
  - `inline/corpus_txfix24_intermediate_deref_receiver` `hdr:pair` (**fails `pages` at 58 words**)
  - `inline/corpus_txfix26_contained_target_projected_receiver` `hdr:pair` (49 words)
  - Plus 22 more occurrences across 15 other main pages (`core.artifacts/round5/deref/main/overloads.json`: 24 rules in 17 pages).
- **What the page says:**
  - `txfix24` `hdr:pair`: `"&Ref<'_, Rc<(String, String)>> is Copy, so assigning or passing pair copies it. pair isn’t mut, so you can’t reassign it or borrow it mutably. pair is an immutable reference, so you can’t reassign what pair points to, borrow it mutably or move it out. **pair can’t be moved out through pair. ***pair can’t be moved out through pair."`
  - `txfix26` `hdr:pair`: `"... **pair can’t be moved out through pair."`
- **What `rustc` / the specification says:** `rustc` rejects moving out of `**pair` / `***pair` (`E0507`), so the rule itself is real, **but** both `design.md` §4 (*"the end of a chain of references (`**z`, `***z`) 'what z transitively points to' ... never `*v` or `o.Some.0`"*) and Coordinator Note 176 (`176-letters-and-numbers.md`, 03:45 UTC: *"No `*r` in a sentence, as before; ... not the one with stars"*) forbid raw `*` syntax in sentences.
- **Cause in code:** `rustviz-plugin/words/src/claim.rs:385-394` (introduced in `f3f4888c9`):
  ```rust
  Declaration::ThroughDeref { depth } => {
      let target = if what.var.is_some() {
          format!("{}{}", "*".repeat(*depth), what.text) // <-- emits *x / **pair / ***pair!
      } else if *depth == 1 {
          what.pointed_to().text
      } else {
          what.transitively_pointed_to().text
      };
      fill!(W::BehindReference, "r" = what, "place" = target)
  }
  ```
  When `what.var.is_some()`, it prints `"*".repeat(*depth)` instead of `what.pointed_to()` / `what.transitively_pointed_to()` (and duplicates the move restriction for `depth = 2` and `depth = 3` on `pair`, pushing `txfix24` to 58 words).

### Page Fault 2 — Known-empty enum variants (`None`, unit variants) draw a filled drop notch and claim an old value is dropped (10 failing assertions: 8 `learner`, 2 `regressions`)
- **Programs & marks:**
  - `learner`: `box_cursor_append` (`cursor@L10:dot`), `enums_replace_through_self` (`self@L10:dot`, `self@L11:dot`), `match_mut_self_field_push_or_fill` (`self.items@L13:dot` `NoNotch`), `match_none_arm_fills_then_returns` (`title@L5:dot`), `match_ref_mut_guard` (`slot@L10:dot` `NoNotch`), `match_refill_when_none` (`slot@L5:dot` `Drops` & `NoNotch`).
  - `regressions/p07`: `ctor_not_actor_873` (`n@L33:dot` `Drops` & `NoNotch`, for `let n: Option<String> = None;`).
- **What the page says:**
  - `match_refill_when_none` (`None => slot = Some(String::from("b"))`) `slot@L5:dot`: `"The Option that slot owned is dropped here. slot is assigned an Option."` (with `drop=true` filled triangle).
  - `ctor_not_actor_873` (`let n: Option<String> = None;`) `n@L33:dot`: `"n goes out of scope. The Option it owns is dropped here."` (with `drop=true` filled triangle).
- **What `rustc` says:** `Option<String>` has `needs_drop() == true`, so MIR drop elaboration emits `drop_in_place::<Option<String>>` even inside a `None =>` arm or on a statically `None` binding; at runtime the discriminant check finds `None` and drops nothing. (Whether the checker should inspect the known discriminant in a `None`/unit-variant arm or keep following MIR `needs_drop` remains an open design choice.)
- **Cause in code:** `rustviz-plugin/src/checker/destruction.rs` reads MIR `TerminatorKind::Drop` / `needs_drop` without tracking known-empty enum discriminants.

### Page Fault 3 — Or-pattern partial move followed by field reassignment reports conditional drop on the definitely-reassigned field and omits the untouched field (3 failing assertions in `fixture_facts`)
- **Programs & marks:**
  - `or_pattern_let_different_fields_reassign`: `p.a@L8:dot` (expected `Drops("p.a")`) and `p.b` (expected `MayDrop("p.b")`).
  - `or_pattern_let_reassign_holds`: `p.b` (expected `MayDrop("p.b")`).
- **What the page says:** On `or_pattern_let_different_fields_reassign` (`let (P { a: x, .. } | P { b: x, .. }) = p; p.a = String::from("c");`), `p.a@L8:dot:owner_go_out_of_scope` has `drop=maybe` and says `"p goes out of scope. If it still owns a String, that is dropped here."`, while `p.b` has no drop claim.
- **What `rustc` says:** After `p.a = String::from("c");` on L6, `p.a` is **definitely initialized** on every path into L8 (drop elaboration drops `p.a` unconditionally; `p.a` cannot be empty), whereas `p.b` is conditionally initialized (moved on the second or-pattern arm, kept on the first).
- **Cause in code:** `rustviz-plugin/src/checker/destruction.rs` / `drawing/ways.rs` carries the conditional whole-struct drop flag onto `p.a` instead of seeing that L6 unconditionally initialized `p.a`, and drops `p.b`'s conditional cleanup.

### Page Fault 4 — Chained method/index reborrow behind `&T` omits `"until it returns"` and `BorrowEnds` (3 failing assertions in `learner`)
- **Programs & marks:**
  - `question_wraps_parse_error` (`text@b4_p0@L10:dot:borrow` on `text.trim().parse::<u32>()`)
  - `question_own_error` (`value@L16:dot:borrow` on `value.trim().parse::<u16>()?`)
  - `vecs_clone_out_of_index` (`names@b3_p0@L6:dot:borrow` on `names[wanted].clone()`)
- **What the page says:** `"trim reborrows what text points to immutably."` / `"trim reborrows what value points to immutably."` / `"[] reborrows what names points to immutably."` — no `"until it returns"` and no `"The immutable borrow of ... ends here."` anywhere on the line.
- **What `rustc` says:** The reborrow of `*text` / `*value` / `*names` starts at `trim` / `[]`, survives into the chained `.parse()` / `.clone()` call, and ends when that outer statement finishes on the same line. Because the referent lies behind `&T`, `rustc_borrowck` does not track the shared reborrow in its borrow set, so no MIR `LoanEnd` event is emitted.
- **Cause in code:** `rustviz-plugin/src/checker/limits.rs` / `drawing/events.rs`: untracked shared reborrows behind `&T` only emit `"until it returns"` when consumed within a single call, and emit no `Event::End` when chained across two calls on the same row.

### Page Fault 5 — `// rustviz: skip` on `let` is ignored (2 failing assertions: `page_basics`, `fixture_facts`)
- **Programs & marks:**
  - `page_basics::skipped_variables_are_not_coloured_in_the_code_panel`: skipped `q` has 2 coloured spans in `code_panel` (expected 0).
  - `fixture_facts` `skip_marker_let`: emits `Drops("q")` and a full column for `q` on `let q = String::from("skipped"); // rustviz: skip`.
- **What `rustc` / the specification says:** `// rustviz: skip` is a RustViz source directive meant to suppress `q`'s timeline column, events, and code-panel colouring while keeping non-skipped references resolved.
- **Cause in code:** The new checker (`rustviz-plugin/src/checker/source.rs` / `drawing/hide.rs`) does not read or apply `// rustviz: skip` markers.

### Page Fault 6 — Copying a `Copy` element out of `Vec` indexing omits copy arrow (2 failing assertions in `regressions/p07`)
- **Program & marks:** `element_copied_on` (`show(v[1]);` on L26 and `let pair = (v[0], x);` on L28): missing `v>show@L26:arrow` and `v>pair.0@L28:arrow` (expected `Copies("v", "show")` / `Copies("v", "pair.0")`).
- **What the page says:** `v@b8_p3@L26:dot` and `L28:dot` say only `"[] borrows v immutably. The immutable borrow of v ends here."` with no copy arrow from `v` or `[]` into `show` or `pair.0` (by contrast, array indexing `show(a[1])` on L30 draws `a>show@L30:arrow:copy`).
- **What `rustc` says:** `Index::index(&v, 1)` returns `&i32`, and MIR copies `*tmp` (`i32: Copy`) into `show` / `pair.0`.
- **Cause in code:** `rustviz-plugin/src/checker/routes.rs` does not trace the `Copy` deref of the hidden `Index::index` return temporary back to `v` / `[]` as a visible transfer arrow.

### Page Fault 7 — `if let [first, .., last] = queue.as_mut_slice()` omits borrow arrows into `first` and `last` (1 failing assertion in `learner`)
- **Program & mark:** `learner/slices_pattern_ends_or_else` L4 (`Arrow("queue", "last", 4)`).
- **What the page says:** `queue@L4:dot:borrow` says `"as_mut_slice borrows queue mutably."`, and `first@L4:dot:acquire` / `last@L4:dot:acquire` say `"first/last is assigned a mutable reference."`, with **no** arrow from `as_mut_slice` or `queue` to `first` or `last` (whereas `last>queue@L7:arrow:mutable_die` returns the borrow on L7). Note: `0f78977ad` fixed direct `&mut names` slice patterns (`slices_pattern_ends_smallest`, `slices_pattern_swap_ends`), leaving only the method-call `as_mut_slice()` variant.
- **What `rustc` says:** `queue.as_mut_slice()` returns `&mut [String]` borrowing `queue`, and the slice pattern reborrows elements `0` and `len-1` into `first` and `last`.
- **Cause in code:** `rustviz-plugin/src/checker/routes.rs` routes direct slice-pattern reborrows of `&mut names` (`0f78977ad`) but does not follow through the `as_mut_slice()` call result temporary to the pattern-bound `first`/`last`.

### Page Fault 8 — Call before `?` (`"5".parse()?`) omits call arrow and `f` sign into bound variable (1 failing assertion in `book`)
- **Program & mark:** `book/x10_existing_question_mark` L2 (`let n: i32 = "5".parse()?;`): missing `parse>n@L2:arrow`.
- **What the page says:** `n@L2:dot:acquire` says `"When ? succeeds, n is assigned an i32."` with `?>caller@L2:fn:move`, and no `parse` `f` sign or arrow into `n`.
- **What `rustc` says:** `str::parse::<i32>("5")` produces `Result<i32, ParseIntError>`, and `?` unwraps the `Ok(i32)` into `n`.
- **Cause in code:** `rustviz-plugin/src/checker/routes.rs` / `drawing/hide.rs` hides the `parse` call result inside the `?` desugaring instead of connecting `parse` to `n`.

### Page Fault 9 — Conditionally emptied `Box` at `?` early return has `DroppedIfThere` text with no hollow drop triangle (1 failing assertion in `pages`)
- **Program & mark:** `rv3_issues/1601_box_contents_leg` `bt@L11:dot:owner_go_out_of_scope` (`let _n = v.last()?;` after conditional `let _s = *bt;` and `bt = Box::new(...)`).
- **What the page says:** `"When ? returns early, bt goes out of scope; if it still owns a String, that is dropped here."` with **no** `data-rv-drop` attribute (no hollow triangle), whereas `bt@L14:dot` has `drop=maybe`.
- **What `rustc` says:** On the early-return path of `?` at L11, `bt` may or may not still own its `String` payload (same conditional drop as L14).
- **Cause in code:** `rustviz-plugin/page/src/plan.rs` (`Mark::drops`) / `svg` drop-notch rendering fails to emit `data-rv-drop="maybe"` on the `?`-introduced scope-end dot (`bt@L11:dot`).

### Page Fault 10 — Tail `match` arm branch line extends past the `match` closing brace to the function closing brace as usable (1 failing assertion in `learner`)
- **Program & mark:** `learner/enums_matches_before_move` L13–14 (`Unusable("order", 13, 14)`).
- **What the page says:** `order@L12-14:branch_line:partial_privilege` (usable) runs from `Order::Sent => None` (L12) past the `match` closing brace (L13) to the function closing brace (L14).
- **What `rustc` says:** Arm 1 (`Order::Pending(item) => Some(item)`) partially moves `order` on L11. After the `match` arms join at L13, reading `order` is rejected by `rustc` (`E0382: borrow of partially moved value: order`).
- **Cause in code:** `rustviz-plugin/src/drawing/plan.rs` / `graph_lines`: the tail-expression `match` joins at the function's closing brace L14 rather than at the `match`'s closing brace L13, leaving arm 2's usable branch line running across L13–14.

### Page Fault 11 — Panic-unwind drop of `call_s` in `vec![..., panic!(), call_s]` placed on closing brace L12 instead of panicking call L8 (1 failing case / 2 assertions in `rv3_issues`)
- **Program & mark:** `rv3_issues/1779_vec_macro_loop_and_closure_elements::closure_call_element`:
  1. `unwind drop (definite) of call_s on row 8: got []` (**real core/inventory bug**: `Inventory` records `off_graph` cleanup blocks with their MIR scope-end span L12 and no `off_graph` CFG edges back to the panicking closure call on L8).
  2. `move loop_s -> lv on row 3: got move loop_s -> vec!()` (same `design.md` §11 `vec!` call-sign routing as §2 Commit 6; left untouched in `.expect.toml` so `1779` stays failing until the unwind-drop row is fixed).
- **What `rustc` says:** The closure call `(|| -> String { panic!("stop") })()` on L8 unwinds before `call_s` is moved into `vec!`, so `call_s` is dropped on the unwind edge out of L8.
- **Cause in code:** `rustviz-plugin/src/checker/inspect.rs` (`off_graph` cleanup entries carry scope-end span L12 without unwind predecessor rows).

### Open Question (Not Changed — Awaiting Maintainer/Coordinator Decision)
- **`user_macros::a_closure_a_user_macro_makes_has_a_note` (1 test):**
  - The page draws `s@L5:dot` directly (`Borrows`/`Moves`) with `rv.notes() == []`, while the old test expects `"RustViz doesn't draw what the closure or \`async\` block that \`act!\` makes on line 5 does with \`s\`."`. `design.md` §0 removed "not shown" notes for closures and `wordings-next.md` (25 Dec) defines a note only for macro-written *functions*, but `port-tests.md` §4 kept this test failing as Open Question 1 and Notes 153/168/176 did not settle it. Left untouched.

---

## 2. Expectation Updates Committed (Tests Only, Each With Its Decided Reason)

All 6 commits sit cleanly on top of `origin/cx/core-night` (`2bf073b19`), touch **only** files under `rustviz-lib/tests/`, and are **not** pushed:

| Commit | File(s) | Assertions Updated | Decided Reason Cited |
|---|---|---:|---|
| `319612bc3` | `rustviz-lib/tests/pages.rs` | 138 clean `>45 words` headers | **Note 176** (`176-letters-and-numbers.md`, 2026-12-26 03:45 UTC): *"the limit of 45 words in pages.rs is ours and may give way where the joined sentence and an index rule need more, but no rule is left out for length."* Raised ceiling to 55 only when the joined `&T` sentence or an index rule is present (keeps 45 elsewhere and still catches 58-word `txfix24` with `**pair`/`***pair`). |
| `9ebc59ac5` | `rustviz-lib/tests/learner.rs` | 1 (`moves_nested_struct_field` `home.street:name`) | **`design.md` §3 (E0507) & `wordings.md` §16:** `home` is `&mut Address`, so moving `home.street` is `E0507`; `MoveType` → `CantMoveOut`. |
| `123c53a5a` | `rustviz-lib/tests/learner.rs`, `rustviz-lib/tests/regressions/p03.rs` | 12 across 10 programs (`box_walk_to_the_end`, `match_mut_self_field_push_or_fill`, `lifetimes_editor_holds_mut`, 7 dangling containers, `1498` ×2) | **`design.md` §11 rule 4 & §0:** reference columns, projected fields of references, and dangling borrow-holding containers end their line at last use / lender invalidation without drawing a `NoUse` dashed tail. Preserved `Unusable` checks past the lender-conflict row and `Solid` checks on the live spans. |
| `ac43cd848` | `rustviz-lib/tests/learner.rs` | 8 across 5 programs (`cow_match_in_loop` ×2, `match_loop_last_arm_moves` ×2, `iter_flat_map_teams`, `option_get_or_insert_with`, `vecs_sort_counting_comparisons` ×2) | **Note 168** (`168-decided-for-the-night.md`, 2026-12-26 01:07 UTC): *"A line inside an unfinished expression stays without words."* Kept `Unusable`/dot-borrow checks on the drawn lines/dots; moved `comparisons@L7:dot` → `L4:dot` for call-local `"until it returns"` (`design.md` §4). |
| `aa641eccb` | `rustviz-lib/tests/regressions/p05.rs` | 2 (`book/c5_04_struct_update` arrows L14 → L15) | **`design.md` §13 (written place):** `..user1` is written on L15 (L14 is `email: String::from(...)`). |
| `351ffb3c8` | `rustviz-lib/tests/fixture_facts.rs`, `rustviz-lib/tests/regressions/p02.rs` | 9 across 5 programs (`mut_ref_moved_into_result_1128`, `struct_literal_moves_1143` ×2, `struct_literal_moves_1173`, `vec_macro_moves` ×3, `1779` ×2) | **`design.md` §11 table & `wordings-next.md` (25 Dec):** a call that takes or gives something uses its `f` sign as the arrow endpoint (`x -> vec!` and `vec! -> dest`). Left `rv3_issues` `1779` untouched for Page Fault 11. |

---

## 3. Audit & Proposal for `drawing.rs` and `drawing_routes.rs` vs. `picture.md`

Nothing has been deleted yet. Below is the complete 61-rule mapping of `rustviz-lib/tests/page/` (`44` rules in `drawing.rs`, `17` in `drawing_routes.rs`) measured on `core-night` (`2bf073b19`), against the 26 Chromium browser checks in `j11080-g1/core.artifacts/picture/` and the new-core checks (`structure.rs`, `pages.rs`, `run_all.py`, `event_coverage.py`, `drop_census.py`, `drop_paths.py`, `move_lines.py`, `strict_judge.py`).

### 3.1 `drawing.rs` (44 rules across `form.rs`, `shape.rs`, `arrows.rs`, `texts.rs`)

| Rule (`file`) | `core-night` (`NEW`/`GONE`) | Checked in Chromium (`picture/`)? | Checked elsewhere in new core? | Proposal |
|---|---:|---|---|---|
| `same-head`, `colour-missing`, `colour-fixed` (`form`) | 0 / 0 | **Yes** (`colours.mjs`, `themes.mjs`) | `pages.rs` (`palette_problems`) | **Go** (superseded by `colours.mjs`/`themes.mjs` + `pages.rs`) |
| `id-wrong`, `texts-withheld`, `inner-name` (`form`) | 0 / 0 | **Yes** (`words.mjs`) | `pages.rs` (`page`, `text`, `name`) | **Go** (already enforced in `pages.rs`) |
| `size-negative`, `off-the-page` (`form`, `shape`) | 0 / 0 | **Yes** (`bounds.mjs`) | `pages.rs` (`off_canvas_ys`) | **Go** (superseded by `bounds.mjs` + `pages.rs`) |
| `mark-unlisted`, `mark-omitted`, `wrong-height`, `row-misnumbered`, `arrow-elsewhere` (`form`) | 0 / 0 | **Yes** (`words.mjs`, `beside.mjs`, `space.mjs`, `chronology.mjs`) | `svg_audit.py`, `P6` (`run_all.py`), `structure.rs` | **Go** (superseded; uses legacy `list.rs`) |
| `state-misdrawn` (`form`) | **4,058** / 0 | **Yes** (`words.mjs`, `sides.mjs`) | `pages.rs` (`line`), `P6` | **Go** (stale legacy tooltip parser in `list.rs`) |
| `fork-without-dot`, `line-loose` (`shape`) | **5,347** / 0; **4,367** / 0 | **Contradicts design** (`strands.mjs`, `sides.mjs`, `detached.mjs`) | `design.md` §4 ("No dot at fork/join") & §11 rule 4 | **Go** (obsolete pre-rewrite assumptions) |
| `mark-without-text` (`texts`) | **16,530** / 0 | **Contradicts Note 168** (`tooltip.mjs`, `beside.mjs`) | Note 168 ("line inside unfinished expr stays without words"); `pages.rs` | **Go** (obsolete pre-rewrite assumption) |
| `pointer-misses` (`shape`) | **15,251** / 0 | **Yes** (`along.mjs`, `exits.mjs`, `heads.mjs`, `calls.mjs`, `tooltip.mjs`) | `picture.md` notes all ~16k warnings are silent interior strokes | **Go** (superseded by real Chromium hit-testing) |
| `bracket-loose` (`shape`) | **673** / 0 | **Yes** (`strands.mjs`, 1px Chromium ink sampling + witness graph) | `strand_paths.py` | **Go** (superseded by `strands.mjs`) |
| `dots-on-one-spot` (`shape`) | 0 / 1 | **Yes** (`points.mjs`, `calls.mjs`) | — | **Go** (superseded by `points.mjs` + `calls.mjs`) |
| `tick-loose`, `tick-in-the-way` (`shape`, `arrows`) | 0 / 0; 0 / 1 | **Yes** (`exits.mjs`, stroke + tip triangle + hit-test) | — | **Go** (superseded by `exits.mjs`) |
| `sign-covered`, `names-overlap` (`arrows`) | 0 / 5; 0 / 0 | **Yes** (`signs.mjs`, `calls.mjs`, real font ascent/descent + `elementsFromPoint`) | — | **Go** (superseded by `signs.mjs` + `calls.mjs`) |
| `move-unsaid`, `borrow-unsaid` (`arrows`) | 0 / 2 LESS; 3 / 1 | No (semantic) | **Yes** (`structure.rs` Rule 1, `event_coverage.py`, `move_lines.py`) | **Go** (superseded by `structure.rs` + `event_coverage.py`) |
| `lines-on-one-another` (`shape`) | 0 / 3 | Partial (`crossings.mjs`, `sides.mjs`) | — | **Stay** (cheap headless SVG check, 0 findings now) |
| `unknown-shape` (`shape`) | 0 / 0 | No (SVG parser guard) | — | **Stay** (guards SVG geometry reader) |
| `arrow-along-line` (`arrows`) | 20 / 27 | Partial (`along.mjs` checks hit-test along lines, not shaft collinearity) | `router/check.py` | **Stay** (headless arrow-routing invariant) |
| `arrow-over-head`, `arrow-heads-overlap` (`arrows`) | 7 / 0; 0 / 0 | Partial (`heads.mjs` checks head centre hit-test, not clearance) | `arrow_layout` unit tests | **Stay** (headless arrow-routing invariant) |
| **`arrow-end-loose`, `arrow-through-dot`, `arrow-over-sign`, `arrow-steep-at-dot`, `arrow-in-later-row`, `arrows-on-one-shaft`, `arrows-too-close`, `arrow-too-close-to-mark`, `arrow-bend-on-shaft`, `arrow-backtracks`, `arrow-short-end-piece`, `arrow-tour`, `arrows-read-as-one`** (`arrows`, **13 rules**) | 0, 2, 0, 2, 0, 0, 4, 2, 6, 260, 0, 0, 0 | **No — nobody in `picture/` checks these in Chromium** | Only `router/check.py` (offline) & synthetic `arrow_layout` unit tests | **Stay** (keep as a lean headless arrow-routing suite with a fresh `known.tsv` and its `damage.rs` planted-fault tests) |

### 3.2 `drawing_routes.rs` (17 rules across `values.rs`, `events.rs`, `ways.rs`)

| Module & Rules | `core-night` (`NEW`/`GONE`) | Checked in Chromium (`picture/`) or New Core? | Proposal |
|---|---:|---|---|
| `values.rs` (6 rules: `gone-looks-alive`, `value-looks-gone`, `partly-wrong`, `value-not-drawn`, `goes-unsaid`, `loop-line-short`) | 1,270 / 26 / 189 / 896 / 144 / 0 (2,525 NEW) | **Yes:** `P8` (`run_all.py` vs `rustc` probes), `move_lines.py` (vs `MoveData`), `strict_judge.py`, `detached.mjs` | **Go** (100% superseded; reads pre-rewrite `rustc_events.rs` & legacy `list.rs`) |
| `events.rs` (9 rules: `event-without-dot`, `dot-without-event`, `dot-on-another-row`, `triangle-false`, `triangle-missing`, `triangle-too-sure`, `maybe-unsaid`, `arms-on-one-line`, `arrival-unsaid`) | 3,263 / 1,342 / 8,401 / 71 / 188 / 0 / 0 / 53 / 2 (13,320 NEW) | **Yes:** `structure.rs` (Rules 1–7), `event_coverage.py`, `drop_census.py`, `drop_paths.py`, `pages.rs` (`drop`), `exits.mjs`, `points.mjs`, `sides.mjs` | **Go** (100% superseded; 8,401 `dot-on-another-row` alarms are stale pre-§13 row assumptions) |
| `ways.rs` (2 rules: `way-broken`, `way-impossible`) | 2,064 / 4,561 (6,625 NEW) | **Yes:** `strands.mjs`, `sides.mjs`, `crossings.mjs`, `structure.rs`, `svg_audit.py` | **Go** (100% superseded) |
| Standalone test `a_full_box_has_a_triangle_and_an_emptied_one_none` | Passes | Not duplicated in `page_basics.rs` | **Move** into `page_basics.rs` or `pages.rs` before retiring `drawing_routes.rs` |

### 3.3 Concrete Summary Proposal (No Deletions Performed Yet)
1. **Retire `drawing_routes.rs`** together with `page/{values,events,ways,rustc,list}.rs` (moving `a_full_box_has_a_triangle_and_an_emptied_one_none` into `page_basics.rs`). All 17 rules rely on the pre-rewrite `rustc_events.rs` + legacy tooltip parser (22,670 false alarms) and are completely superseded by `structure.rs`, `pages.rs`, `event_coverage.py`, `drop_census.py`, `drop_paths.py`, `move_lines.py`, `P8`, `strict_judge.py`, and `picture/*.mjs`.
2. **Slim `drawing.rs` down to pure headless SVG arrow-routing geometry** (`arrows.rs` minus `tick-in-the-way`, `sign-covered`, `names-overlap`, `move-unsaid`, `borrow-unsaid` — i.e., **16 arrow-geometry rules** — plus `unknown-shape` and `lines-on-one-another` from `shape.rs`), retiring `form.rs`, `texts.rs`, and the rest of `shape.rs` (all covered by `pages.rs` + `picture/*.mjs` in real Chromium, or obsolete under `design.md` §4 & Note 168). Regenerate `known.tsv` with `DRAWING_TIDY=1` once slimmed so `drawing.rs` returns to a clean, fast CI gate catching the **13 arrow-routing geometry properties that nobody in `picture/` checks in Chromium** (`arrow-through-dot`, `arrow-steep-at-dot`, `arrows-too-close`, `arrow-too-close-to-mark`, `arrow-bend-on-shaft`, `arrow-backtracks`, `arrow-short-end-piece`, `arrow-tour`, `arrows-read-as-one`, `arrow-in-later-row`, `arrows-on-one-shaft`, `arrow-over-sign`, `arrow-end-loose`), keeping their `damage.rs` planted-fault self-tests.
