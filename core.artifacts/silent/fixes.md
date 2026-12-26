# Silent Marks (Part A) & Missing Arrows (Part B) — Final Report

**Baseline:** `cx/combined-2` (`a83bc085b`), rendered pages at `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10349-g1/combined-v2` (4,706 `main` + 73 `rare` + 4,510 `combinations` = **9,289 pages**).
**Final Product Commit:** `fdf50c87a` (4 focused product commits atop `a83bc085b`).
**Preserved Round Renders:**
- Commit 1 (B1): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b1-repeat`
- Commit 2 (B2): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b2-projected-store-v2`
- Commit 3 (B3): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b3-same-path`
- Commit 4 (B3 one-loan follow-up): `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10470-g1/rounds/b3-one-loan-v2`

---

## Executive Summary

- **Part A (Drawn marks without words):** **0 reachable faults across all 9,289 pages** (`0/0` non-`Inside` silent drawn marks; `0/0` reachable `Stretch::Inside` faults; `1/1` unreachable dead-code point). All `75,812` silent drawn marks are `Stretch::Inside { above, below }` (intentional per `design.md` §13 rule 1, commit `5fada4883`), and all 7 repository test assertions on silent lines are test-at-fault (listed untouched below). Nothing to mend in product for Part A.
- **Part B (Moves, copies, borrows, and value-producing calls without arrows):** Fixed all 3 genuine route-pipeline causes (**B1 `Rvalue::Repeat`**, **B2 projected stores into hidden temporaries**, **B3 co-occurring multi-reader borrows**) in one unified hidden-place walk (`checker/routes.rs`), plus **Commit 4** ensuring every multi-holder loan is told **once per mark with all its holders** (`"names is borrowed mutably by first and last."`):
  - Property B (`main`): **`898/456 → 660/358`** (`-238` findings / `-98` programs); `rare`: **`16/10 → 13/9`**; `combinations`: `103/98 → 103/98`.
  - Property C (one loan told at most once per mark): **`15/9 → 0/0`** in `main` (`74` multi-holder `BorrowMade` marks), **`0/0`** in `rare` and `combinations`; **`124/124` planted faults caught**.
  - Frozen `truth-all` confirmed claims: **`309,223 → 309,637`** (**`+414` confirmed, `0` new contradictions, `0` new undecided, `0` new unread**).
  - `strict_judge.py` remaining: **`1,701/781 → 1,699/780`** (`-2/-1`).
  - v5 `reader_check.py` (main non-unparsed): **`142/79 → 137/77`** (`-5/-2`).
  - Every other verification check (`event_coverage`, `drop_paths`, `move_lines.py`, v5 `neighbours_check.py`, `svg_audit`, `drop_census`, `run_all.py` P1–P8 & P10, unit tests `55/20/284`, `clippy`): **0 rising counts**. *(Frozen `j9687-g1` P9 reports `73/9` `unparsed_sentence_text` solely because its frozen regex table predates the new Kind-12 `"{s} is borrowed immutably|mutably by {r}."` wording; `0` claim-vs-text mismatches.)*
  - **B4 (`call_before_try`, 265/175 main)** and **B5 (`index_copy_element`, 57/39 main)** were intentionally **not built** because no sentence in `wordings-next.md` states them truthfully without claiming something `rustc` does not know; both are documented below with whole programs and exact counts for the maintainer. **B6 (`arrow_without_dot:Copy`, 4/1 main)** is a `#[custom_mir]` synthetic-body artifact, not a product bug.

---

## 1. Part A — Drawn Marks Without Words

### 1.1 Property A (`core.artifacts/silent/prop_a_silent_marks.py`)

**Property statement:** On every rendered page, every drawn timeline mark (`line`, `branch_line`, `bracket`, `dot`, `arrow`, `call`, `fn`, `closure_frame`, `stop_bar`) must either:
1. carry both non-empty `claims` and non-empty `data-tooltip-text` on every SVG element with its `data-rv-id`, OR
2. be a `Stretch::Inside { above, below }` on `line`, `branch_line`, or `bracket` (`design.md` §13 rule 1, commit `5fada4883`) where inserting `let () = __here();` before every row $r \in (\text{above}, \text{below}]$ is either refused by `rustc` or lands only in a different MIR body (e.g. a nested closure body, verified via `-Zdump-mir=built` matching `= __here() -> [`).

**Planted-fault verification:** **250/250 caught** (25 each × 10 fault kinds: `clear_line`, `clear_branch_line`, `clear_bracket`, `clear_dot`, `clear_arrow`, `clear_call`, `clear_fn`, `strip_svg_tooltip_keep_claim`, `clear_claim_keep_svg_tooltip`, and `plant_inside_on_real_gap`).

### 1.2 Full Verification Across All 9,289 Pages

| Suite | Pages | Non-`Inside` silent drawn marks | `Stretch::Inside` total | Refused by `rustc` | Accepted only in another body | Accepted in same body (reachable) | Accepted in same body (unreachable) | Silent headers (separate) |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| Main | 4,706 | **0 / 0** | 17,095 / 2,292 | 16,796 / 2,250 | 298 / 124 | **0 / 0** | **1 / 1** | 1,442 / 600 (1,300 temp, 83 capture, 59 static) |
| Rare | 73 | **0 / 0** | 437 / 41 | 391 / 36 | 46 / 11 | **0 / 0** | **0 / 0** | 37 / 23 (28 temp, 8 capture, 1 static) |
| Combinations | 4,510 | **0 / 0** | 58,280 / 2,171 | 56,386 / 2,123 | 1,894 / 308 | **0 / 0** | **0 / 0** | 735 / 666 (469 temp, 265 capture, 1 static) |
| **Total** | **9,289** | **0 / 0** | **75,812 / 4,504** | **73,573** | **2,238** | **0 / 0** | **1 / 1** | 2,214 / 1,289 |

- **The 1 unreachable dead-code case (`if_let_temp_exit_fork_1360`, `both_exit`, `n@b12_p8@L110-111`):**
  Both arms of the inner `if n == 0 { return 0; } else { return s.len(); }` return (`!`), so L110–111 before `} else {` is unreachable dead code (`warning: unreachable statement`); no execution path reaches L111 inside the `then` block, and `n@L111-112` already carries `"n holds a usize."`. Silent for a reason.

### 1.3 The 7 Repository Test Assertions on Silent Lines (`combine.md` B.3 & B.4 — Untouched)

All 7 assertions expect non-empty tooltips on stretches where `rustc` confirms no statement can stand in that body. All 7 are **test at fault** (not modified):

1. `learner::iter_flat_map_teams` — `("teams@L4-7:line", Lent("teams", Shared))`: multi-line method chain `teams\n .iter()\n .flat_map(...)\n .collect();` (`rustc` refuses insertion on L5, L6, L7).
2. `learner::option_get_or_insert_with` — `("self@L10-11:line", Lent("self.value", Mutable))`: non-unit tail expression `self.value.get_or_insert_with(...)` before `}` (`rustc` refuses insertion on L11: mismatched types `()` vs `&String`).
3. `learner::vecs_sort_counting_comparisons` — `("words@L4-7:line", Lent("words", Mutable))`: multi-line call `words.sort_by(|a, b| { ... });` in `main` (`rustc` accepts on L5/L6 only inside `main::{closure#0}`, never in `main`, and refuses L7).
4–5. `learner::cow_match_in_loop` — `("text@L12-13:line", NoUse("text"))` and `("text@L12-13:line", Gone("text"))` (2 assertions): unbraced match arm `Cow::Owned(s) => println!(...),` before `}` (`rustc` refuses insertion on L13).
6–7. `learner::match_loop_last_arm_moves` — `("text@L6-7:line", NoUse("text"))` and `("text@L6-7:line", Gone("text"))` (2 assertions): unbraced match arm `Some(s) => println!(...),` before `}` (`rustc` refuses insertion on L7).

*(The 8th assertion in `combine.md` B.3, `vecs_sort_counting_comparisons` `("comparisons@L7:dot", Ends("comparisons", Mutable))`, is not a silent mark: `comparisons@L4:dot` already says `"sort_by borrows comparisons mutably until it returns."`.)*

---

## 2. Part B — Moves, Copies, Borrows & Value-Producing Calls Without Arrows

### 2.1 Properties B & C

- **Property B (`core.artifacts/silent/prop_b_missing_arrows.py`):** Every `Move`, `Copy` (excluding MIR pure reads into `Operator`/`SwitchInt`/`Discriminant`/`Assert`/`ArithmeticCheck`), and `Borrow`/`Reservation` (excluding `RefForGuard`/`Check`/`Unwind`) of a named place in `checks.rustc`, plus every non-desugared value-producing `Call` feeding `Try::branch` (`?`) and every `Index::index` copy (`*(&T)`) of a named container element, must have a dot on its source column and an arrow (or call sign for borrow-only calls) in `timeline_panel`.
  - **Planted faults:** **147/147 caught** (`25/25` `drop_move_arrow`, `25/25` `drop_copy_arrow`, `25/25` `drop_borrow_arrow`, `25/25` `drop_borrow_call_sign`, `25/25` `drop_dot_keep_arrow`, `22/22` `drop_call_before_try_arrow`).
- **Property C (`core.artifacts/silent/prop_c_one_loan_one_sentence.py` + `structure.rs` `2.duplicate-loan-start`):** On no mark of any page is one `(loan_id, subject)` told by more than one `BorrowMade` sentence (under the same `when` condition) — and likewise no loan id is duplicated across `BorrowEnds`, `Borrowed`, `Reserved`, or `UntilDrop` on one mark.
  - **Planted faults:** **124/124 caught** (`74/74` `split_holders` splitting every multi-holder `BorrowMade` back into one sentence per holder with the same loan id, and `50/50` `split_single_borrow`).

### 2.2 Complete Classification of All Property B Causes (Baseline → Final)

| Cause | Base (main / rare / comb) | Final (main / rare / comb) | Disposition | Source / Rule & Concrete Example |
|---|---:|---:|---|---|
| **`repeat_array` (B1)** | 4/4 · 0/0 · 0/0 | **0/0 · 0/0 · 0/0** | **FIXED (Commit 1 `b7d410fe6`)** | `crfix2_repeat_array_slot` L6: `let mut arr = [&s; 3];`; `Board { cells: [[dead; 3]; 2] }` |
| **`vec_macro_projected_store` (B2)** | 213/105 · 3/2 · 0/0 | **0/0 · 0/0 · 0/0** | **FIXED (Commit 2 `41c78ea6d`)** | `vec_macro_moves`: `let v = vec![s, t];`, `keep(vec![m])` |
| **`multi_binding_temp_ref` (B3)** | 24/18 · 0/0 · 0/0 | **10/10 · 0/0 · 0/0** | **FIXED for co-occurring (Commits 3–4 `8ff3f2ce8`, `fdf50c87a`)** | Fixed: `let [first, .., last] = &mut names;`, `let (a, b) = &mut t;`, `let Member::Value(label, tracked) = &record.member;` (told once with all holders: `"names is borrowed mutably by first and last."`). Remaining 10/10 are **disjoint/guarded match arms** (`e2__replace_state` `Post::show`, `learner__box_tree_insert` `Tree::insert`) that must not fan out unconditionally at the match head. |
| **`single_binding_temp_ref` (B3)** | 21/11 · 0/0 · 25/21 | **18/9 · 0/0 · 25/21** | **FIXED for `dbg!(&x)` (Commits 3–4 `8ff3f2ce8`, `fdf50c87a`)** | Fixed: `dbg!(&rect1)`, `let r = dbg!(&b);` (`-3/-2`, `"b is borrowed immutably by dbg! and r."`). Remaining 18/9 main + 25/21 comb are **disjoint/guarded match arms** (`arm_local_ref_caller_end_1502`, `c0298_triple_box_pair_match_arm_same_variant`) where competing arms read the same scrutinee ref on mutually exclusive paths. |
| `indirect_write_target` | 27/19 · 0/0 · 0/0 | **23/16 · 0/0 · 0/0** | **Hidden by design** (`-4/-3` via B2) | `design.md` §11 rule 7 + `hide.rs:82` (`Sink::Target`): indexed elements have no subcolumns (`self.data[row][col] = value;`, `v[0] = &u;`). Dot states `"value is copied into self.data[row][col]."`. |
| `call_before_try` **(B4)** | 265/175 · 5/4 · 26/26 | 265/175 · 5/4 · 26/26 | **Not built (Maintainer note §2.3)** | `book__x10_existing_question_mark` L2: `let n: i32 = "5".parse()?;` |
| `index_copy_element` **(B5)** | 57/39 · 1/1 · 0/0 | 57/39 · 1/1 · 0/0 | **Not built (Maintainer note §2.4)** | `book__c8_07_vec_index_copy` L3: `let first = v[0];` |
| `arrow_without_dot:Copy` **(B6)** | 4/1 · 0/0 · 0/0 | 4/1 · 0/0 · 0/0 | **Not a bug (`#[custom_mir]`)** | `rv3_closure_return_join`: synthetic `#[custom_mir]` params have `user: false` (no HIR binding patterns/columns). |
| `macro_internal_read_borrow` | 46/30 · 0/0 · 0/0 | 46/30 · 0/0 · 0/0 | **Hidden on purpose** | `hide.rs:34` (`expansions.reads -> Temporary`), `design.md` §8 (`assert_eq!(5, x);` -> `"x is read."`). |
| `ref_to_raw_or_deref_write` | 109/47 · 1/1 · 0/0 | 109/47 · 1/1 · 0/0 | **Hidden on purpose** | `design.md` §3 #19 & `hide.rs:70`: `*(&mut x) = &s;`, `std::ptr::eq(first, &a)`. |
| `temp_aggregate_no_column` | 50/20 · 3/2 · 0/0 | 50/20 · 3/2 · 0/0 | **Hidden on purpose** | `design.md` §4 & `hide.rs:70,82`: `match (a, b)`, `let _ = (x, y);` (dot says `"a is copied into the new tuple."`). |
| `destructured_temp_value` | 34/15 · 0/0 · 17/17 | 34/15 · 0/0 · 17/17 | **Must not fan out `Move`/`Copy`** | Whole-value move/copy into hidden tuple/option read by multiple bindings/arms (`let (a, b) = if c { let t = (f, g); t } else ...`, `dbg!(x);`, guarded match). Moving one value to two destinations would be false. |
| `pattern_deeper_component` | 15/4 · 0/0 · 0/0 | 15/4 · 0/0 · 0/0 | **Hidden / must not claim whole** | 14/15 are discarded wildcards `let (x, _) = (s, p);`; 1/15 is `if let Some(Some(n)) = Some(e)` (extracts inner `String` from `e: Option<String>`, not whole `e`). |
| `zero_use_temp_ref` + `single_ref_reborrowed_or_indirect` + `other:Move:Use` | 22/13 · 0/0 · 2/2 | 22/13 · 0/0 · 2/2 | **Hidden on purpose** | `design.md` §4 & §8 + `hide.rs:70,82`: matched against `_` or discarded (`match &x { _ => {} }`, `let ((a, _), _) = ((s, p), q);`). |
| `other:Copy:Use` (`borrowed_temp_aggregate`) | 7/6 · 3/1 · 33/33 | 7/6 · 3/1 · 33/33 | **Hidden on purpose** | `design.md` §4 & §8 + `hide.rs:70,82`: copied into unnamed temp subsequently borrowed (`drop(tag(s, &[n, 2]))`, `take_val!(picked)`). |

### 2.3 Maintainer Note: B4 (`call_before_try` — 265/175 main, 5/4 rare, 26/26 comb)

**Whole program (`book/x10_existing_question_mark.rs`):**
```rust
fn parse() -> Result<i32, std::num::ParseIntError> {
    let n: i32 = "5".parse()?;
    Ok(n)
}
```
- **Comparison with named `let l = x?;` (`inline/geometry_routes_terminal_path_staged_operand.rs`):** Today `let l = x?;` draws `x>?` (`"x moves into ?."`), `?>caller` (`"When ? returns early, ? moves an Option to the caller."`), and `l@L2:dot` (`"When ? succeeds, l is assigned a String. When ? returns early, l goes out of scope."`). Even with named `x`, there is **no `?>l` arrow**.
- On `let n: i32 = "5".parse()?;`, the page already draws `?>caller` (`"When ? returns early, ? moves a Result to the caller."`) and `n@L2:dot` (`"When ? succeeds, n is assigned an i32."`).
- `parse()` returns `Result<i32, ParseIntError>` into a call-to-call temporary consumed by `Try::branch` (`?`, hidden by `hide.rs:64`), and `Try::branch` returns `ControlFlow<Break, Continue>` from which `Continue.0` is copied into `n`. No sentence in `wordings-next.md` truthfully states an arrow into `n` (`"parse moves an i32 into n"` is false about `parse`'s return type; `"? moves an i32 into n"` is false about `Try::branch` and `Copy`). **Not built.**

### 2.4 Maintainer Note: B5 (`index_copy_element` — 57/39 main, 1/1 rare)

**Whole program (`book/c8_07_vec_index_copy.rs`):**
```rust
fn main() {
    let mut v = vec![1, 2, 3, 4, 5];
    let first = v[0];
    v.push(6);
    println!("The first element is: {first}");
}
```
- **What the page says today on L3:** `v@L3:call` (`[]`), `v@L3:dot:borrow+return` (`"[] borrows v immutably. The immutable borrow of v ends here."`), `first@L3:dot:acquire` (`"first is assigned an i32."`).
- For the borrow checker, `v[0]` is `Index::index(&v, 0) -> &i32` into hidden temporary `_6`, followed by `first = Copy (*_6)`. A custom `impl Index` may return a reference to something unrelated to `v`, so routing `v>first` would state something `rustc` does not know. No sentence in `wordings-next.md` states the copy from `*_6` with an arrow without exposing the hidden temporary or misstating `Index::index`'s return. **Not built.**

---

## 3. Full Before / After Verification Comparison Across All 9,289 Pages

| Check (cases/programs unless noted) | Baseline `a83bc085b` (`combined-v2`) | Commit 1 `b7d410fe6` (`b1-repeat`) | Commit 2 `41c78ea6d` (`b2-projected-store-v2`) | Commit 3 `8ff3f2ce8` (`b3-same-path`) | Commit 4 `fdf50c87a` (`b3-one-loan-v2`) | Net Delta (Base → Final) |
|---|---:|---:|---:|---:|---:|---:|
| **Property A** non-`Inside` silent (main/rare/comb) | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | **0/0 · 0/0 · 0/0** | 0/0 |
| **Property A** reachable `Inside` faults (main/rare/comb) | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | **0/0 · 0/0 · 0/0** | 0/0 |
| **Property B** `main` total | 898 / 456 | 894 / 452 | 677 / 367 | 660 / 358 | **660 / 358** | **-238 / -98** |
| — `repeat_array` | 4 / 4 | 0 / 0 | 0 / 0 | 0 / 0 | **0 / 0** | **-4 / -4** |
| — `vec_macro_projected_store` | 213 / 105 | 213 / 105 | 0 / 0 | 0 / 0 | **0 / 0** | **-213 / -105** |
| — `indirect_write_target` | 27 / 19 | 27 / 19 | 23 / 16 | 23 / 16 | **23 / 16** | **-4 / -3** |
| — `multi_binding_temp_ref` | 24 / 18 | 24 / 18 | 24 / 18 | 10 / 10 | **10 / 10** | **-14 / -8** |
| — `single_binding_temp_ref` | 21 / 11 | 21 / 11 | 21 / 11 | 18 / 9 | **18 / 9** | **-3 / -2** |
| **Property B** `rare` total | 16 / 10 | 16 / 10 | 13 / 9 | 13 / 9 | **13 / 9** | **-3 / -1** |
| **Property B** `combinations` total | 103 / 98 | 103 / 98 | 103 / 98 | 103 / 98 | **103 / 98** | 0 / 0 |
| **Property C** duplicate loan starts (`main` / `rare` / `comb`) | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | 0/0 · 0/0 · 0/0 | 15/9 · 0/0 · 0/0 | **0/0 · 0/0 · 0/0** | **0/0** (`124/124` planted) |
| **Frozen `truth-all`** confirmed (`main`) | 309,223 / 4,705 | 309,227 / 4,705 | 309,531 / 4,705 | 309,578 / 4,705 | **309,637 / 4,705** | **+414** |
| **Frozen `truth-all`** contradicted / undecided / unread | 13,577 / 5,781 / 919 | 13,577 / 5,781 / 919 | 13,577 / 5,781 / 919 | 13,577 / 5,781 / 919 | **13,577 / 5,781 / 919** | **0 / 0 / 0** |
| **`strict_judge.py`** remaining (`main`) | 1,701 / 781 | 1,699 / 780 | 1,699 / 780 | 1,699 / 780 | **1,699 / 780** | **-2 / -1** |
| **`run_all.py`** P1–P8 / P10 (`main`) | 18/15 · 212/171 | 18/15 · 212/171 | 18/15 · 212/171 | 18/15 · 212/171 | **18/15 · 212/171** | 0/0 · 0/0 |
| **`run_all.py`** P9 (`main`, frozen `j9687-g1` parser) | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | 73/9* (unparsed new Kind-12 form; 0 mismatches) | see note* |
| **`move_lines.py`** (`main`) | 21 / 15 | 21 / 15 | 21 / 15 | 21 / 15 | **21 / 15** | 0 / 0 |
| **v5 `reader_check.py`** non-unparsed (`main`) | 142 / 79 | 137 / 77 | 137 / 77 | 137 / 77 | **137 / 77** | **-5 / -2** |
| **v5 `reader_check.py`** non-unparsed (`rare` / `comb`) | 11/3 · 65/64 | 11/3 · 65/64 | 11/3 · 65/64 | 11/3 · 65/64 | **11/3 · 65/64** | 0/0 · 0/0 |
| **v5 `neighbours_check.py`** (`main` / `rare` / `comb`) | 17/9 · 0/0 · 248/138 | 17/9 · 0/0 · 248/138 | 17/9 · 0/0 · 248/138 | 17/9 · 0/0 · 248/138 | **17/9 · 0/0 · 248/138** | 0/0 |
| **`event_coverage`** error groups (`main` / `rare` / `comb`) | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 | 0 / 0 / 0 | **0 / 0 / 0** | 0 |
| **`drop_paths`** error groups (`main` / `rare`) | 0 / 0 | 0 / 0 | 0 / 0 | 0 / 0 | **0 / 0** | 0 |
| **`svg_audit`** (`main`: state-id, states / `rare`: states) | 11/7, 87/32 · 7/2 | 11/7, 87/32 · 7/2 | 11/7, 87/32 · 7/2 | 11/7, 87/32 · 7/2 | **11/7, 87/32 · 7/2** | 0/0 |
| **Unit tests** (`page` / `words` / `plugin`) | 55 / 20 / 281 | 55 / 20 / 282 | 55 / 20 / 283 | 55 / 20 / 284 | **55 / 20 / 284** | +3 tests |
| **`clippy`** (`--no-deps --lib --bins -p rustviz-plugin`) | 0 new warnings | 0 new warnings | 0 new warnings | 0 new warnings | **0 new warnings** | 0 |

*\*Frozen `j9687-g1` `p9_text_matches_claims.py` uses `v5/wordings_table.py`, which was frozen at the 93 wordings before Kind-12 `"{s} is borrowed immutably|mutably by {r}."` was added; all 73/73 P9 findings are `kind: unparsed_sentence_text` on that exact form, with `0` claim-vs-text mismatches.*

---

## 4. "Why Did It Slip Through?" — Structural Root-Cause Analysis (Maintainer 3 Questions)

Per the maintainer's standing requirement (2026-12-25 22:57 UTC), every defect fixed here—including pre-commit catches and the coordinator's catch on B3—is analyzed through the three required questions.

### 4.1 Cause B1: `Rvalue::Repeat` Left as `Form::Other` (`b7d410fe6`)

1. **What let it be built?**
   In [events.rs](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/rustviz-plugin/src/checker/events.rs#L337-L399), `match &a.1` grouped `Rvalue::Repeat(_, _)` into the empty `{}` arm (`Form::Other`) alongside `BinaryOp`/`UnaryOp`, instead of asking: *"does this `Rvalue` store its operand into the destination place?"* Simultaneously, `routes.rs` represented a tracked component solely as `Vec<Part>`, which had no way to express *"an unspecified element inside `prefix`"* (`Track::Inside`).
2. **Which property should have caught it, and why didn't it?**
   `drawing/structure.rs` checks only transfers that *already* routed to a visible sink (`Sink != Read`); when `events.rs` classifies a store as `Form::Other`, `routes.rs` returns `Sink::Read`, so `structure.rs` never expects an arrow. `strict_judge.py` only checks claims that *are* emitted, and `event_coverage` checks drops/borrows rather than operand arrow completeness. `prop_b_missing_arrows.py` now checks MIR `Move`/`Copy`/`Borrow` directly against rendered arrows and catches all 4 `repeat_array` cases (`147/147` planted faults).
3. **Where else is the same hole? (Counted)**
   Audited every `Rvalue::` variant in [events.rs](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/rustviz-plugin/src/checker/events.rs#L337-L399). The match is **exhaustive** (zero wildcard `_ =>` arms): `8/8` value-transferring variants (`Ref`, `Use`, `Cast`, `CopyForDeref`, `WrapUnsafeBinder`, `Aggregate`, `RawPtr`, non-zero `Repeat`) are handled; the only remaining `{}` (`Form::Other`) variants are `3` non-transferring forms (`BinaryOp`, `UnaryOp`, `ThreadLocalRef`) plus zero-length `Repeat(_, 0)`. **0 remaining holes** in `Rvalue` classification.

### 4.2 Cause B2: Projected Stores into Hidden Temporaries (`41c78ea6d`) + Pre-Commit Catch (Closure Captures)

1. **What let it be built?**
   - **Original B2 bug:** `routes::readers()` required `steps[n].dest() == Some(s)` (matching only whole-local stores into root `s`) and `routes::channel()` rejected `v.parent.is_some()`. Neither asked *"is the stored destination slot itself a hidden temporary whose enclosing root local is later read?"*
   - **Pre-commit catch (draft 1 of B2):** Relaxing `readers()` to check `temps.hidden(&vars[root])` instead of `temps.hidden(&vars[dst])` failed to ask *"is this projected slot itself hidden, or is it a visible place living inside a hidden root?"* — misclassifying visible closure captures projected out of hidden closure environment `_1` (`learner/threads_scope_two_readers` and 5 `combinations` programs) and dropping 6 arrows.
2. **Which property should have caught it, and why didn't it?**
   - **Original B2 bug:** `structure.rs` shares `routes.rs`'s hidden-temporary traversal, so any operand terminating at a hidden `Sink::Value`/`Sink::Target` is treated as intentionally hidden by `hide.rs`. `prop_b_missing_arrows.py` caught all `213/105` `main` + `3/2` `rare` cases independently of `routes.rs`.
   - **Pre-commit catch:** Caught immediately before commit by `diff_marks.py` (showing 6 removed marks) and locked into unit test `projected_hidden_temp_store_routes_to_call`.
3. **Where else is the same hole? (Counted)**
   Audited every `temporaries.hidden` and `parent.is_some` check in `rustviz-plugin/src/` (**21 call sites total**):
   - `checker/routes.rs` (7 sites): `readers()` checks BOTH `temps.hidden(&vars[s])` and `temps.hidden(&vars[dst])`; all other 6 sites check the specific slot `v`, never only `v.root()`.
   - `checker/expansions.rs` (2), `checker/events.rs` (1), `checker/limits.rs` (1), `drawing/events.rs` (5), `drawing/hide.rs` (1): all check the specific slot `v`.
   - `parent.is_some()` (3 sites): `tokens.rs:109` (explicitly allows `v.captured == Some(s)`), `dataflow.rs:405` (static subplaces), `limits.rs:320` (`scope_name` — only root bindings own a scope). **0 remaining `hidden(root)`-only holes.**

### 4.3 Cause B3: Co-Occurring Multi-Reader Borrows (`8ff3f2ce8`) + Pre-Commit Catch (Disjoint / Guarded Match Arms)

1. **What let it be built?**
   - **Original B3 bug:** `routes::consume()` + `routes::channel()` returned `Option<Input>` and bailed (`take.replace(...).is_some()`) whenever a hidden temporary had `>1` reader, without asking *"is this a borrow whose readers all co-occur on the same execution path?"*
   - **Pre-commit catch (drafts 1 & 2):** Draft 1 fanned out to all readers regardless of CFG, claiming competing match arms unconditionally at the match head (`arm_local_ref_caller_end_1502`, `learner/box_tree_insert`, 17 `combinations` guarded matches). Draft 2 used simple CFG reachability (`can_reach`), which still collapsed **guarded-fallthrough match arms** (`Tree::insert` in `learner/box_tree_insert`, where guard failure falls through linearly to arm 2). The right question is pairwise **post-dominance** (`must_reach`).
2. **Which property should have caught it, and why didn't it?**
   - **Original B3 bug:** `structure.rs` assumed 1 route per operand (`BTreeMap<Input, Route>`). `prop_b_missing_arrows.py` caught all 17 co-occurring cases.
   - **Pre-commit catch:** `strict_judge.py` caught `+2` `state` contradictions on `arm_local_ref_caller_end_1502`; diff audit + unit test caught `learner/box_tree_insert`. `drawing/structure.rs` now enforces `2.multi-non-borrow` and `routes.rs` asserts `routes.len() <= 1 || fan_out`.
   - **Bonus catch (`mut_ref_to_shared_temp_1131`):** Populating `Supplier::Reference` directly from `Routes::paths` (instead of `result[n]` which lost the `Deref` wrap across `&mut &z`) automatically fixed `h.r@L13:dot:acquire` falsely claiming `"h.r borrows z immutably."` on `&mut &String`.
3. **Where else is the same hole? (Counted)**
   - **Single-destination `through()` calls (`routes.rs:531,539`, 2 sites):** Used for call/literal results (`destination[n]`, `result[n]`). Intentionally single-reader because one call moves one tuple, not two bindings.
   - **CFG-confluence over joins:** `routes::co_occurring()` now asks the path-universal (`must_reach`) question. Remaining existential-over-join sites (such as `limits.rs::in_scope` and conditional multi-arm borrow transfers — the `10/10` remaining `multi_binding_temp_ref` and `18/9` remaining `single_binding_temp_ref`) are the same general class already noted by the maintainer (2026-12-25 22:57 UTC) and intentionally not fabricated as unconditional arrows.

### 4.4 Coordinator's Catch on B3: One Loan Told as Two Sentences on One Mark (`fdf50c87a`)

1. **What let the false impression be built?**
   In commit `8ff3f2ce8`, [drawing/events.rs](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/rustviz-plugin/src/drawing/events.rs) looped `for r in routes` inside `Operation::Borrow` and emitted **one `Passage::Lend { to: Located(at, by) }` per route** into `Entry.facts`, while `rustviz_words::By` only had singular `Holder(Keeper)` and `Receipt::Borrow` carried only the single recipient `what: Name`. Nothing in the type asked *"what is the complete set of holders of this one loan?"* Consequently, `let [first, .., last] = &mut names;` produced two `BorrowMade` facts for `loan: 0` on `names@L3` (`"first borrows names mutably. last borrows names mutably."`), making one loan look like two simultaneous mutable borrows.
2. **Which check should have caught it, and why didn't it?**
   - Each sentence alone (`"first borrows names mutably."`, `"last borrows names mutably."`) is true in isolation, so `strict_judge.py` confirmed both (`+47` confirmed, `0` contradictions).
   - `event_coverage.py` verified each `Passage::Lend` against its own route independently.
   - `reader_check.py`'s `hover_duplicate_sentence` checks only identical sentence strings, not two different-holder sentences sharing the same `loan` id.
   - **Nobody compared the number of `BorrowMade` sentences on one mark against the number of distinct `(loan_id, subject)` pairs.**
   - **Fix & enforcement:** (a) One `Passage::Lend { from, to: Located(first, By::Holders(...)), also, duration }` per `Operation::Borrow` and `Receipt::Borrow { by, .. }` computed from the same `loan_transfer()` helper; (b) `Caption::duplicate_loan_starts()` + `structure.rs` `2.duplicate-loan-start` enforced under `RV3_STRICT=1`; (c) standalone Property C ([prop_c_one_loan_one_sentence.py](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/prop_c_one_loan_one_sentence.py), **`124/124` planted faults caught**, reducing `main` `15/9 → 0/0`).
3. **Where else is the same hole? (Audited & counted across all 9,289 pages)**
   Checked every other loan-bearing claim kind in `rustviz-plugin` AND scanned all 9,289 rendered pages with Property C:
   - **Borrow ends (`BorrowEnds`):** **`0/0`** across all 9,289 pages. [drawing/ends.rs](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/rustviz-plugin/src/drawing/ends.rs) keys by `(loan, (row, first, lane))` and collapses multiple releases of one loan with differing holders on one row to `EndCause::Every` (`"The immutable|mutable borrow of s ends here."`), while `say.rs::Group::record` + `ends_too` coalesce matching ends.
   - **Line restrictions (`Borrowed` / `Reserved`):** **`0/0`** across all 9,289 pages. [drawing/explain.rs](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/rustviz-plugin/src/drawing/explain.rs#L264) already builds ONE `State::Lent(Lending { loan, by: NonEmpty<Keeper>, ... })` per loan group (`"names is borrowed mutably by first and last."`).
   - **Kept by a drop (`UntilDrop`, `"until"`):** **`0/0`** across all 9,289 pages. [drawing/ways.rs](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/rustviz-plugin/src/drawing/ways.rs#L303) (`duration()`) asks `t.carrier_drop(reason.at, id)` for a single dropping carrier per loan, and because each `Operation::Borrow` now emits one `Passage::Lend`, `duration()` is invoked only once per loan.
   - **Multi-subject single loan (`Loan::with_others`):** Verified **`1` intentional program** in `rare` (`exclusive_capture_fields.rs`, 2 marks): one closure-capture loan (`loan: 4`) has one holder (`edit`) and two distinct reborrowed subjects (`what h.left points to`, `what h.right points to`), which `say.rs::subjects()` intentionally prints as one sentence per subject.

---

## 5. Changed-Mark Audits & Performance Verification

Every commit was audited via [diff_marks.py](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/diff_marks.py) comparing rendered `data-tooltip-text` attributes across all 9,289 pages:

1. **Commit 1 (`b7d410fe6`, B1 — `rounds/b1-repeat` vs `combined-v2`):**
   - `main`: **4 programs changed, 11 total mark diffs** (4 added arrows, 7 changed dots, 0 removed). **All 11/11 marks read and verified**. `rare` / `combinations`: 0 diffs.
2. **Commit 2 (`41c78ea6d`, B2 — `rounds/b2-projected-store-v2` vs `rounds/b1-repeat`):**
   - `main`: **106 programs changed, 514 total mark diffs** (221 added arrows, 44 added call signs, 249 changed dots, **0 removed**). **35 randomly drawn marks** (`seed=202`) read and verified. `rare`: 2 programs (`vec!`); `combinations`: **0 diffs**.
3. **Commit 3 (`8ff3f2ce8`, B3 — `rounds/b3-same-path` vs `rounds/b2-projected-store-v2`):**
   - `main`: **11 programs changed, 79 total mark diffs** (29 added arrows, 3 added call signs, 47 changed dots, **0 removed**). **All 79/79 marks read and verified**. `rare` / `combinations`: **0 diffs**.
   - **Exponential-cost stress test:** Verified with `RV3_STRICT=1`:
     - 25 nested `dbg!(dbg!(...(&s)...))` (25 chained 2-reader hidden temporaries): **1.765s**, 0 errors.
     - 25 nested `match &z { (a, b) => match &(a, b) { ... } }` (25-deep single-expression diamond): **2.990s** (vs **3.076s** on B2), 0 errors.
4. **Commit 4 (`fdf50c87a`, B3 one-loan follow-up — `rounds/b3-one-loan-v2` vs `rounds/b3-same-path`):**
   - `main`: **9 programs changed, 73 total mark diffs** (44 changed dots, 29 changed arrows, **0 added, 0 removed**). **All 73/73 marks read and verified** — every lender dot, outgoing arrow, and holder dot now tells the single loan once with all its holders:
     - `learner__slices_pattern_ends_smallest`, `learner__slices_pattern_swap_ends`: `"names is borrowed mutably by first and last."`
     - `learner__slices_double_ends`: `"scores is borrowed immutably by a and middle."`
     - `whole_struct_borrow_fields_1130_1193`, `match_whole_borrow_parts_1215`: `"t is borrowed mutably by a and b."`, `"s is borrowed mutably by x and y."`, `"u is borrowed immutably by c and d."`
     - `edition2024__assignment_review_p4`: `"record.member is borrowed immutably by label and tracked."`
     - `inline__geometry_routes_arm_release_tuple`: `"s is borrowed mutably by x and y."`
     - `one_line_move_closure_bindings_1536`: `"p is borrowed immutably by x and y."`
     - `macro_dbg`: `"b is borrowed immutably by dbg! and r."`
   - `rare` / `combinations`: **0 diffs**.

---

## 6. Commits & Artifacts

| Commit | Description | Preserved Round |
|---|---|---|
| `b7d410fe6` | Route non-empty `Rvalue::Repeat` operands as aggregates (B1) | `rounds/b1-repeat` |
| `41c78ea6d` | Follow projected stores into hidden temporaries with two-sided paths (B2) | `rounds/b2-projected-store-v2` |
| `8ff3f2ce8` | Fan out co-occurring multi-reader borrows in unified route walk (B3) | `rounds/b3-same-path` |
| `fdf50c87a` | Tell each multi-holder loan once per mark with all its holders (B3 follow-up) | `rounds/b3-one-loan-v2` |

**Checker & harness files in `core.artifacts/silent/`:**
- [prop_a_silent_marks.py](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/prop_a_silent_marks.py) (Property A + 250/250 planted-fault harness)
- [prop_b_missing_arrows.py](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/prop_b_missing_arrows.py) (Property B + 147/147 planted-fault harness)
- [prop_c_one_loan_one_sentence.py](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/prop_c_one_loan_one_sentence.py) (Property C + 124/124 planted-fault harness)
- [diff_marks.py](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/diff_marks.py) (Tooltip diff + random mark sampler)
- [run_checks.sh](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/run_checks.sh) (End-to-end build, 9,289-page render, and full verification runner)
- [PROGRESS.md](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/PROGRESS.md) & [fixes.md](file:///home/cyrus/.local/share/stevedore/worktrees-20261222/j10470-g1/core.artifacts/silent/fixes.md)
