# Missing Marks Repair (`cx/missing-marks`)

- **Branch:** `cx/missing-marks` (rebased atop `origin/cx/core-night` `74201126d`, with the 6 test commits + `tests-3.md` commit `40bd21731` below)
- **Commits (nothing pushed):**
  - `a35e023d4`: `Unify route walk to follow call results through unnamed temporaries`
  - `c119529b7`: `Match vertical exit-tick drop triangles in pages.rs`
- **Baseline:** `runs/j7307-g1/125/b` (`4,706` main + `76` extra = `4,782` pages, verified complete via hard assertions `n == 4706` and `n == 76` on every script)
- **After (`c119529b7`):** `runs/j10349-g1/missing-marks/after-commit` (`4,706` main: `4,705 ok + 1 notice`, `0` errors; `76` extra: `76 ok`, `0` errors; `0` `structure.*` flags)

---

## 1. Counts First: Missing Origins Before vs. After (All 4,782 Pages)

Script: `$RUNDIR/missing-marks/census.py --expect 4782` (refuses any short/empty folder).
Counts every variable-receipt dot across all `4,706` main + `76` rare pages that has neither an incoming arrow nor a call `fn` sign at its definition/origin row, classified by MIR origin in `checks.rustc`.

### 1.1 Variable Receipts Without Arrow or Sign, by Cause

| Category / Cause | Before (`125/b`) | After (`c119529b7`) | Delta |
|---|---:|---:|---:|
| Total variable-receipt dots | 27,016 | 27,017 | +1 |
| Has incoming arrow or call `fn` sign | 19,154 | 20,532 | **+1,378** |
| Non-transfers (literals, operators, aggregates, casts, repeats, raw ptrs) | 5,024 | 4,964 | -60 |
| `for`-loop `Iterator::next` | 1,413 | 1,330 | -83 |
| **MISSING (transfer/borrow without arrow or sign)** | **1,425** | **191** | **-1,234 (-86.6%)** |

Breakdown of the **MISSING** bucket (`1,425 -> 191`):

| Cause | Before | After | Delta | Notes |
|---|---:|---:|---:|---|
| `call_enum_destructured` (`if let Some(x) = v.pop()`, `match v.get(0) { Some(x) => ... }`) | 786 | 2 | **-784** | Remaining 2 are `async` `Future::poll` |
| `try_branch_from_call` (`let n: i32 = "5".parse()?;`, `let x = v.first()?;`) | 229 | 2 | **-227** | Remaining 2: 1 `async` `Future::poll`, 1 macro-generated `checked_add` |
| `call_tuple_struct_destructured` (`let (a, b) = pair();`) | 93 | 4 | **-89** | Remaining 4: multi-branch join temps (`learner__y54`, `wt1_destructuring_lets`) where `uses[root].stores.len() > 1` |
| `index_call_deref_copy` (`let first = v[0];`) | 53 | 0 | **-53** | 100% resolved |
| `call_ref_slice_pattern` (`if let [first, .., last] = queue.as_mut_slice()`) | 45 | 1 | **-44** | Remaining 1: `borrow_call_result_no_drop_1155` (`let [x, ..] = &arr()` borrows temporary) |
| `index_call_reborrow` (`match &v[..] { [x1, rest @ ..] => ... }`) | 30 | 0 | **-30** | 100% resolved |
| `deref_call_deref_copy` (`let seen = *guard;`) | 8 | 1 | **-7** | Remaining 1: multi-branch `if/else` join (`learner__lets_else_if_borrows`) |
| `call_temp_borrowed` (`let r = &compute();`) | 20 | 11 | -9 | Intentionally borrows temporary, not call |
| `call_field_ref_pattern` (`let S { ref a, .. } = make();`) | 2 | 2 | 0 | Borrows field of temporary |
| `try_branch_from_var` (`let v = opt?;` from named variable, move + copy) | 80 | 80 | 0 | Operand-origin `?` (out of call-result scope; `43` move + `37` copy) |
| `user_var_*` & `param_pattern` (non-call variable/parameter destructuring/borrows) | 79 | 88 | +9 | Out of call-result scope (`param_pattern` 36, `user_var_borrow` 27, `user_var_move/copy` 23, `no_local` 2) |

### 1.2 Index / Deref Copy Census (Variable, Aggregate, Return, Call)

| Construct | Before (`NO_ARROW`) | After (`NO_ARROW`) | After (`has_arrow`) |
|---|---:|---:|---:|
| `index_copy_to_var` (`let x = v[i]`) | 33 | **0** | 37 |
| `index_copy_to_return` (`return v[i]`) | 16 | **0** | 20 |
| `deref_copy_to_var` (`let x = *guard`) | 2 | **0** | 6 |
| `deref_copy_to_return` | 0 | **0** | 1 |
| `index_copy_to_aggregate` (`let pair = (v[0], x)`) | 0 | **0** | 1 (`[]>pair.0@L28:arrow:copy`) |
| `index_copy_to_call` (`show(v[1])`, `v.push(v[0])`) | 10 | **10** | 7 (left — see §3.1) |

### 1.3 Drop Sentence vs. Drop Triangle Census (All 4,782 Pages)

| Check | Count across 4,782 pages |
|---|---:|
| Definite drop sentence with filled dot triangle (`data-rv-drop="yes"`) | 12,257 |
| Conditional drop sentence with hollow dot triangle (`data-rv-drop="maybe"`) | 1,740 |
| Conditional drop sentence with hollow exit-tick triangle, same `cy` | 26 |
| Conditional drop sentence with hollow exit-tick triangle, vertical (`dx=0, dy=1`, `dy=+14`) | 2 (`rv3_issues__1601_box_contents_leg` `bt@L11`, `known_bugs__1582_maybe_held_assign_move_join` `t@L49`) |
| **Dots with drop sentence lacking a triangle** | **0** |

---

## 2. Architecture: One Unified Walk in `checker/routes.rs`

Per coordinator review, the separate operand walk (`walk` + `consume_all`) and store walk (`through` + `result: Vec<Option<Sink>>` + `destination: Vec<Option<Point>>`) were replaced by **one unified walk** (`follow_input` / `follow_store` / `step_readers` / `finish`) storing `results: Vec<Vec<Route>>`:

- **Line counts in `rustviz-plugin/src/checker/routes.rs`:**
  - Total file: **`861 -> 858` lines** (`-3` lines)
  - Walk section (`enum Track` through end of `step_readers`): **`371 -> 351` lines** (`-20` lines)
- **What was removed:** `walk`, `through`, `Routes::result` field, `Routes::destination` field, and zero side maps (`delivered_slot`, `call_deliveries`, `call_deliveries.retain` were never kept).
- **Uniform mechanism (no special case for `[]`, `?`, or any name):**
  - `Mode::Operand(Input)` walks from an operand input; `Mode::Store(call)` walks from a store (`call == true` for invocations, `false` otherwise).
  - For a call's return temporary (`Mode::Store(true)`), `step_readers` follows projected `Copy`/`Move` reads (`read.starts_with(path)` when the temporary has a single store `uses[root].stores.len() == 1`) and reborrows, and `follow_input` crosses hidden implicit compiler steps (`source.implicit(n, &vars[d2])`, e.g., `Try::branch`).
  - `Route::delivered` resolves the actual delivered slot (so Copy/Move and nouns come from what arrives at the receiver, e.g. `i32` for `v[0]` rather than `&i32`, and `&T` for reborrowed `&mut T`).
  - Multi-receiver calls emit `Key::Delivery(Point, usize)` in `events.rs` / `ledger.rs` / `structure.rs` (one entry per visible receiver, e.g., `first` and `last` in `if let [first, .., last] = queue.as_mut_slice()`).
  - `call_result_piece` in `ledger.rs` (shared by `events.rs` and `ledger.rs`) keeps the implicit-step span (`"5".parse()?"`, `bar()?"`, `c()?"`) when crossing an implicit step, keeps the binding span (`first`, `last`, `n`) when extracted or on another row for a single-supplier store, and preserves `call.expression` (`String::new()`) on direct assignments and shared multi-supplier stores.
  - `ways.rs` is **unchanged from `HEAD`**: certainty belongs to the receiving expression (`words/wordings.md`), one fact and one certainty for both dot and arrow.

---

## 3. Status of the Four Target Causes

1. **Page Fault 6 (`element_copied_on` — `Copy` element out of `Vec`):**
   - `let x = v[2]`, `let pair = (v[0], x)`, and `return v[i]` all now get `[]` copy arrows (`[]>x@L27:arrow:copy`, `[]>pair.0@L28:arrow:copy`, `[]>caller@L6/L10/L14/L19:arrow:copy`) with `Copy` (`i32`), matching `Index::index` borrowing `v` and delivering `i32`.
   - **Left (`show(v[1])`, L26, and 9 other `index_copy_to_call` sites):** `Index::index` (`[]`) returns `&i32` and `Copy *_6` passes `i32` directly into `show` — a `Call([]) -> Call(show)` transfer (`Tip::Call -> Tip::Call`). RustViz's layout (`listed.rs`, `timeline_panel.rs`, `hide.rs`) has no mark for `Call -> Call` arrows (just like `show(v.len())`), and bypassing `[]` to draw `v>show` would special-case `[]` and contradict MIR (`v` is borrowed by `[]`, not copied). Left unchanged as a layout limitation.
2. **Page Fault 7 (`learner/slices_pattern_ends_or_else` — `if let [first, .., last] = queue.as_mut_slice()`):**
   - Both `first` and `last` now receive arrows and signs from `as_mut_slice`: `as_mut_slice>first@L4:arrow:move` and `as_mut_slice>last@L4:arrow:move`, both saying `"first/last is assigned a mutable reference that borrows queue."` (certain, matching `words/wordings.md`).
   - Note: `learner.rs:4303` asserts `Arrow("queue", "last", 4)` (from `queue`, not `as_mut_slice`), whereas `queue` lends to `as_mut_slice` (`design.md` §11) and `as_mut_slice` delivers `first` and `last`. Left `learner.rs` untouched pending test-expectation alignment.
3. **Page Fault 8 (`book/x10_existing_question_mark` — `let n: i32 = "5".parse()?;`):**
   - **Fixed and `book` test suite passes (31/31).** Emits `parse>n@L2:arrow:copy` + `parse>n@L2:fn:copy` saying `"When ? succeeds, n is assigned an i32."` with highlight piece `"\"5\".parse()?"`.
4. **Page Fault 9 (`rv3_issues/1601_box_contents_leg` — `bt@L11` at `?`):**
   - **No missing triangle in the product.** `Mark::drops(dot.spur)` (`rustviz-plugin/page/src/plan.rs:247`) already computes `(dot.falls, dot.tick_falls)` from `self.explained()` (the exact same fact as the drop sentence). Across all 4,782 pages, **0** dots with a drop sentence lack a triangle.
   - `1601_box_contents_leg` `bt@L11` (`(350, 365)`, `data-hash="5"`) already renders `<path data-hash="5" class="tick" d="M 350 365 l 0 10"/>` and `<g data-hash="5" class="tick" data-rv-drop="maybe"><circle cx="350" cy="379" r="6"/><polygon .../></g>`.
   - `rustviz-lib/tests/pages.rs` missed it (and `known_bugs/1582_maybe_held_assign_move_join` `t@L49`) because `pages.rs` matched exit ticks by exact `cy` string equality, missing vertical (`dx=0, dy=1`) exit ticks. Fixed in `c119529b7` (`hypot <= 16.0`) and removed `1582` from `pages_known.tsv`. `pages` now reports **0 `drop` findings** across all 4,455 programs.

---

## 4. Changed Marks vs. `125/b` (`mark_pairs.py`)

### 4.1 Totals

| Suite | Pages compared | Added Arrows | Added `fn` Signs | Removed Arrows | Removed `fn` Signs | Paired Marks | Changed `timeline_panel` |
|---|---:|---:|---:|---:|---:|---:|---:|
| `main` | 4,706 (exact) | +1,330 (761 pages) | +1,330 (761 pages) | -35 (25 pages) | -10 (8 pages) | 2,291 (768 pages) | 785 pages |
| `extra` (`rare`) | 76 (exact) | +10 (6 pages) | +10 (6 pages) | 0 | 0 | 12 (6 pages) | 6 pages |
| **Total** | **4,782** | **+1,340 (767 pages)** | **+1,340 (767 pages)** | **-35** | **-10** | **2,303** | **791 pages** |

Note: `mark_pairs` reported `changed rustc: [2, 2]` against `125/b` solely because 2 source files in `rustviz-plugin/tests` changed on `origin/cx/core-night` between `74201126d` and `125/b`.

### 4.2 Every Removed Arrow (35) and Removed `fn` Sign (10), with Reason

**Zero real arrows or signs were lost.** Every single one of the 35 removed arrows and 10 removed `fn` signs is a 1-to-1 upgrade:

1. **25 generic `return>caller@L*:arrow:return` upgraded to specific call-origin arrows** (no `fn` sign removed; gained the written call's `fn` sign):
   - `bkfix3_review` L37 (`return>caller` -> `[]>caller@L37:arrow:copy`)
   - `e1__cache_contains_key` L18 (`return>caller` -> `[]>caller@L18:arrow:copy`)
   - `element_copied_on` L6, L10, L19 (3 arrows -> `[]>caller@L6/L10/L19:arrow:copy`)
   - `field_value_borrow_find_closure_1100` L34, L43 (2 arrows -> `[]>caller@L34/L43:arrow:copy`)
   - `known_bugs__1732_stored_loan_kinds` L8 (`-> []>caller@L8:arrow:copy`)
   - `known_bugs__1823_shared_ref_of_mut_hedge` L11 (`-> []>caller@L11:arrow:copy`)
   - `known_bugs__1823_shared_ref_of_mut_kinds` L9 (`-> []>caller@L9:arrow:copy`)
   - `known_bugs__1823_shared_ref_of_mut_siblings` L19 (`-> []>caller@L19:arrow:copy`)
   - `lender_via_trait_or_ref_1089` L11 (`-> []>caller@L11:arrow:copy`)
   - `lifetime_inside_arg_1084` L20, L25, L25#2 (3 arrows -> `[]>caller@L20`, `[]>caller@L25`, `[]>caller@L25#2`)
   - `return_element_copy` L20, L26, L28 (3 arrows -> `[]>caller@L20/L26/L28:arrow:copy`)
   - `return_nested_place` L31, L68 (2 arrows -> `[]>caller@L31/L68:arrow:copy`)
   - `rv3_call_result_projections` L17 (`-> pair>caller@L17:arrow:move`)
   - `rv3_closure_call_results` L95 (`-> the_call>caller@L95:arrow:move`, now with `"When ? succeeds,"`)
   - `rv3_issues__1732_receiver_store_two_args` L11 (`-> []>caller@L11:arrow:copy`)
   - `rv3_issues__1732_ref_to_one_of_two_holders` L2 (`-> []>caller@L2:arrow:copy`)
   - `struct_field_holder_1088` L15 (`-> []>caller@L15:arrow:copy`)

2. **10 call arrows + their 10 matching `fn` signs upgraded from `:move` to `:copy`** because the call returns a non-Copy type (`&mut T` or `ManuallyDrop<u32>`) while the **delivered** value after reborrow/projection is `Copy` (`&T` or `u32`):
   - `d__closure_08_get_or_insert` L12: `get_or_insert_with>caller:move` -> `:copy` (`&mut` reborrowed to `&`)
   - `inline__return_paths_a_mutable_index_can_feed_an_immutable_return` L8, L11, L17 (3 pairs): `[]>caller:move` -> `:copy` (`IndexMut` `&mut` reborrowed to `&`)
   - `inline__return_paths_only_the_successful_call_feeding_both_reborrows_gets_the_` L11: `the_call>caller:move` -> `:copy` (`&mut` reborrowed to `&`)
   - `learner__option_get_or_insert_with` L10: `get_or_insert_with>caller:move` -> `:copy`
   - `learner__option_get_or_insert_with_branch` L5: `get_or_insert_with>shown:move` -> `:copy`
   - `p4_iterator_storage` L63: `Box::leak>caller:move` -> `:copy` (`&'static mut` reborrowed to `&`)
   - `shared_ref_holding_mut_loan_1122` L68: `unwrap>xw:move` -> `:copy`
   - `union_manually_drop` L9: `ManuallyDrop::new>slot.n:move` -> `:copy` (`u32` field projected from `ManuallyDrop`)

### 4.3 Audit of 20 Random New Arrows with Their Full Program (Seed `20261226`)

Across **all 1,330** new arrows in `main`, we also checked all 218 distinct call names: **0** compiler-synthesized calls (`Try::branch`, `from_residual`, `into_iter`, `drop_in_place`, etc.) appear — every sign is a call written by the user (`first` 120, `[]` 107, `pop` 100, `next` 88, `parse` 68, `as_slice` 42, `split_once` 37, `get` 36, `last` 35, `take` 32, `as_mut` 27, ...). Only **1** added arrow in the entire 4,782-page corpus carries a `#2` suffix (`lifetime_inside_arg_1084` `[]>caller@L25:arrow:copy#2`, directly replacing `return>caller@L25:arrow:return#2` for `if c { &a[0] } else { &b[0] }`).

All 20 sampled arrows read with their full source program:

| # | Program & Mark | Source line | Arrow tooltip | Written call? | Variable with column? | No duplicate arrow? |
|---:|---|---|---|---|---|---|
| 1 | `edition2024__rv3_1955_nested_let_else` `first>x2@L4:arrow:copy` | `let Some(x2) = v.first() else { return; };` | `x2 is assigned an immutable reference that borrows v.` | Yes (`first`) | Yes (`x2`) | Yes (sole arrow on L4) |
| 2 | `e2_if_let_split_once` `split_once>_value@L5:arrow:copy` | `if let Some((key, _value)) = line.split_once('=') {` | `_value is assigned an immutable reference that borrows lines.` | Yes (`split_once`) | Yes (`_value`) | Yes (1 to `key`, 1 to `_value`) |
| 3 | `learner__question_from_str` `parse>pair@L18:arrow:move` | `let pair: Pair = line.parse()?;` | `When ? succeeds, parse moves a Pair into pair.` | Yes (`parse`) | Yes (`pair`) | Yes (`parse>pair` + `?>caller`) |
| 4 | `inline__tooltip_same_cleanup_has_distinct_variant_tests_on_two_returns` `first>x@L2:arrow:copy` | `if let Some(x) = v.first() && m.len() > 2 {` | `x is assigned an immutable reference that borrows v.` | Yes (`first`) | Yes (`x`) | Yes (sole arrow on L2) |
| 5 | `learner__vecs_newtype_route` `longest>longest@L19:arrow:copy` | `let Some(longest) = route.longest() else {` | `longest is assigned an immutable reference that borrows route.` | Yes (`longest`) | Yes (`longest`) | Yes (sole arrow on L19) |
| 6 | `while_let_in_branch` `pop>x@L5:arrow:copy` | `while let Some(x) = v.pop() {` | `x is assigned an i32.` | Yes (`pop`) | Yes (`x`) | Yes (sole arrow on L5) |
| 7 | `learner__methods_take_field_in_loop` `take>page@L8:arrow:move` | `while let Some(page) = self.page.take() {` | `take moves a String into page.` | Yes (`take`) | Yes (`page`) | Yes (sole arrow on L8) |
| 8 | `d__parser_05_calculator` `parse>error@L23:arrow:move` | `match parse(line) { ... Err(error) => ... }` | `parse moves a ParseFloatError into error.` | Yes (`parse`) | Yes (`error`) | Yes (1 per arm binding: `number`, `number₂`, `error`) |
| 9 | `identity_insert` `insert>r@L5:arrow:copy` | `let r = *x.insert(&b);` | `r is assigned an immutable reference that borrows a, x and b.` | Yes (`insert`) | Yes (`r`) | Yes (sole arrow on L5) |
| 10 | `e1__question_first_char` `next>first@L2:arrow:copy` | `let first = text.chars().next()?;` | `When ? succeeds, first is assigned a char.` | Yes (`next`) | Yes (`first`) | Yes (`next>first` + `?>caller`) |
| 11 | `learner__maps_borrowed_words_by_letter` `next>first@L7:arrow:copy` | `let Some(first) = word.chars().next() else {` | `first is assigned a char.` | Yes (`next`) | Yes (`first`) | Yes (sole arrow on L7) |
| 12 | `rv3_issues__1782_iflet_brace_own_line` `first>x@L4:arrow:copy` | `if let Some(x) = v.first()` | `x is assigned an immutable reference that borrows v.` | Yes (`first`) | Yes (`x`) | Yes (sole arrow on L4) |
| 13 | `c4__iter_parse_all` `sum_line>sum@b7_p1@L16:arrow:copy` | `match sum_line(&line) { Ok(sum) => ..., Err(e) => ... }` | `sum is assigned an i32.` | Yes (`sum_line`) | Yes (`sum`) | Yes (1 to `sum`, 1 to `e`) |
| 14 | `rv3_issues__1694_nested_iflet_other_ref_still_borrows` `get>x@L4:arrow:copy` | `if let Some(x) = v.get(1) {` | `x is assigned an immutable reference that borrows v.` | Yes (`get`) | Yes (`x`) | Yes (sole arrow on L4) |
| 15 | `learner__question_two_parses` `split_once>w@b9_p0@L13:arrow:copy` | `let Some((w, h)) = text.split_once('x') else {` | `w is assigned an immutable reference that borrows what text points to.` | Yes (`split_once`) | Yes (`w`) | Yes (1 to `w`, 1 to `h`) |
| 16 | `learner__moves_print_before_send` `send>unsent@L12:arrow:move` | `match send(message) { Ok(bytes) => ..., Err(unsent) => ... }` | `send moves a String into unsent.` | Yes (`send`) | Yes (`unsent`) | Yes (`message>send`, `send>bytes`, `send>unsent`) |
| 17 | `learner__question_ok_or_field` `ok_or>email@L6:arrow:move` | `let email = user.email.ok_or(String::from("no email"))?;` | `When ? succeeds, ok_or moves a String into email.` | Yes (`ok_or`) | Yes (`email`) | Yes (`user.email>ok_or`, `ok_or>email`, `?>caller`) |
| 18 | `book__c9_04_question_option` `first>x@L2:arrow:copy` | `let x = v.first()?;` | `When ? succeeds, x is assigned an immutable reference.` | Yes (`first`) | Yes (`x`) | Yes (`first>x` + `?>caller`) |
| 19 | `learner__option_park_or_give_back` `park>number@b8_p1@L20:arrow:copy` | `match lot.park(plate.to_string()) { Ok(number) => ..., Err(car) => ... }` | `number is assigned a usize.` | Yes (`park`) | Yes (`number`) | Yes (1 to `number`, 1 to `car`) |
| 20 | `try_reassign_1151` `maybe>p.f@L36:arrow:move` | `p.f = maybe()?;` | `When ? succeeds, maybe moves a String into p.f.` | Yes (`maybe`) | Yes (`p.f`) | Yes (`maybe>p.f` + `?>caller`) |

**Result:** 20/20 are written calls, 20/20 deliver to a visible variable column, 0/20 are wrong, and 0/20 create duplicate arrows for one transfer.

---

## 5. Verification Checks

### 5.1 Certainty Check on `if let`, `while let`, and `match` Arms (`125/b` vs. `c119529b7`, 4,706 main pages)

Using the exact predicate from `/tmp/rv-iflet.py`:

| Pattern | Mark | Certainty | `125/b` | `c119529b7` |
|---|---|---|---:|---:|
| `if let` | dot | certain | 763 | **763** |
| `if let` | dot | may | 1 (`or_pattern_if_let`) | **1** (`or_pattern_if_let`) |
| `if let` | arrow | certain | 504 | **758** (+254 new) |
| `if let` | arrow | may | 0 | **0** |
| `while let` | dot | certain | 143 | **143** |
| `while let` | arrow | certain | 30 | **141** (+111 new) |
| `while let` | arrow | may | 0 | **0** |
| `match` arm | dot | certain | 484 | **484** |
| `match` arm | arrow | certain | 227 | **228** |

Zero `"may"` added on `if let`, `while let`, or single-binding `match` arms.

### 5.2 `reader_check.py` v5 (`j7729-g1/core.artifacts/reader-check/v5/reader_check.py`)

| Suite | `125/b` | `c119529b7` | Delta | Details |
|---|---:|---:|---:|---|
| `main` (4,706 pages) | 6,924 | 6,928 | +4 | **0 rises on every semantic/agreement/story/geometry rule** (`story_*`, `agree_*`, `geom_*`, `source_*`, `hover_duplicate_sentence`, `hover_self_transfer` all 0 delta). The only +4 is `hover_unparsed_wording` on 4 new arrows using approved Wording 7.12 (`"{call} copies {a type} into the new {container}."`: `borrow_through_aggregate_1340` L67, `element_copied_on` L14, `inline__inv_sell_result` L16, `learner__iter_fibonacci_break` L8), which v5's regex does not yet include. |
| `extra` (76 pages) | 97 | 97 | **0** | Exact 0 delta on every rule. |

### 5.3 `one_to_one.py` (`j10584-g1/core.artifacts/truth-table/one_to_one.py`)

Compared across all 4,782 pages (and restricted to the 791 changed pages — deltas are identical):

| Category | `125/b` | `c119529b7` | Delta |
|---|---:|---:|---:|
| `mir:assign` | 358 | 351 | **-7** |
| `mir:component_call` | 41 | 36 | **-5** |
| `sent:assign` | 80 | 77 | **-3** |
| `sent:assign_call` | 37 | 30 | **-7** |
| `sent_arrow:assign` | 25 | 20 | **-5** |
| `sent_arrow:assign_call` | 40 | 25 | **-15** |
| `order:*` | 0 | 0 | **0** |
| `way_may_though_always_holds:*` | 0 | 0 | **0** |
| `way_mutex_certain_pair:*` | unchanged | unchanged | **0** |
| `way_mark_skip_without_may:{borrow,copy,drop,move,no_drop,scope_end}` | 3,527 | 3,514 | **-13** |
| `way_row_fork_skip_without_may:{assign,assign_call}` | 1,460 | 2,322 | +862 |
| `way_mark_skip_without_may:{assign,assign_call}` | 306 | 380 | +74 |

**Interpretation:** Every structural, matching, ordering, mutual-exclusion, and unnecessary-`may` category **dropped or stayed 0** (`-42` matched/MIR findings, `-13` non-assign way findings). The only rise (`+862` `way_row_fork_skip_without_may` + `+74` `way_mark_skip_without_may`) comes from `one_to_one.py` flagging the newly-added `if let` / `while let` / `let else` / `match` arrows (and `Option` `?` arrows) for lacking `"may"` — the exact same pre-existing disagreement between `one_to_one.py`'s row-level fork check and `words/wordings.md`'s Certainty rule ("Certainty belongs to the written expression; the receipt is at the name; when that is reached, it happens") that `125/b` already has on the 906 existing `if let`/`while let` dots and variable-origin arrows.

### 5.4 Tests & Clippy

- `cargo test --offline --locked -p rustviz-words -p rustviz-page -p rustviz-plugin --lib`: **405/405 passed** (`20 + 56 + 329`, including new `call_results_reach_receivers_through_unnamed_temporaries` in `boundaries.rs`).
- `cargo clippy` on `rustviz-words`, `rustviz-page`, `rustviz-plugin`: **0 errors and 0 new warnings** in any modified file (the single clippy error is pre-existing on `74201126d` in untouched `checker/names.rs:197`).
- `rustviz-lib/tests`:
  - `book`: **31/31 passed** (`x10_existing_question_mark` now green).
  - `pages`: **0 `drop` findings** across all 4,455 programs (`1601_box_contents_leg` and `1582_maybe_held_assign_move_join` both clean; only pre-existing `core-night` `shapes/cxrt1_f4_guard_reference` `hdr:writable` remains).
  - `regressions`: both `1626` tests pass; only the 6 pre-existing `core-night` failures (`ctor_not_actor_873`, `1724`, `1804`) plus the 2 `element_copied_on` assertions (`v>pair.0` is now `[]>pair.0`; `v>show` is `Call -> Call`) remain.
  - `borrow`, `shapes`, `page_basics`, `async_code`: all pass.
