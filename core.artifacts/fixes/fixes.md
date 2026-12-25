# Ends of borrows: what was fixed (j10217, base cx/neon-merged 3dcd654dd)

Causes 1 and 5 are fixed in one commit, `2046df63f`. They are one question, so they could not be split. Cause 4 needed no change to the product: 11 of its 14 marks are true, 3 are not settled. Nothing was pushed.

## Causes 1 and 5: "ends here" while another way keeps the borrow, and "ends" beside "may end"

**Why it can't come back.** `drawing/ends.rs` gives the only answer, for a loan, a row and a lane: does a normal way leave the row with the loan in force? The answer is the type `EndCause` (`Every`, `Last`, `Sometimes`). Both dots, the arrow and what goes on afterwards read it. The older answers are removed: `divides`, `Region`'s `selected` in `source.rs`, `result_gap`, `rejoin`, `at_fork`, `departures`, `after_join`, `shared_releases`, `Meaning::End`, and the rule in `say.rs` that turned a named end into a bare one.

**Property.** `core.artifacts/tools/event_coverage.py` replays the question from rustc's edges and loans, and checks named holders against rustc's later uses. It was written by the same hand as `ends.rs`; the frozen judge, P2 and strict_judge were not changed and are the outside view.

| | base | now |
|---|---:|---:|
| ends that tell the wrong survival | 1,038 marks in 248 programs | 0 |
| planted faults refused (main pages) | | 50,284 of 50,284 |
| P2 | 189 in 99 | 18 in 15 |
| P1, P3-P6, P8, P9 | 0 | 0 |
| P10 | 212 | 212 |
| frozen judge, contradicted | 13,796 | 13,587 |
| of these `kept` / `paths` / `until` | 405 / 2,581 / 272 | 163 / 2,457 / 271 |
| of these `one end` | 1,042 | **1,200** |
| strict_judge, remaining | 2,377 | 2,244 |
| of these releases / endpoints | 559 / 970 | 381 / **1,015** |
| move_lines | 31 | 31 |
| event_coverage, "plain error unaccounted gap" | 5,481 | **5,535** |
| event_coverage, "continuation error unaccounted gap" | 24 | **28** |

svg_audit, drop_census and drop_paths are unchanged. 4,706 main, 73 rare and 4,510 combination programs draw; none of their 2,518 possible ends lacks the fork that proves it; unit tests and clippy pass. P7 (rustc probes) was not run.

**The counts that rise (bold).**
- `one end` and `endpoints`: the judge wants a holder named on every arrow. The name now stands only if it is the same on every way. Read in the source: `known_bugs/1588` L61 and `rv3_1907_1127_29` L13 (a later arm uses the reference, so "may"), `chain_block_moves_ref_1262` L12 (r on one way, wr on the other), `tooltip_check_question_join` L2 (no x where o is None).
- The two gap counts: the tool's own gap table has lacked these gaps since before this change. More ends are certain now, so more of them ask it. The table is not repaired.

**Before and after.**

`oneline_if_repoint_1188` L12, `if c { r = &b; }`, dot of a:
- before: The immutable borrow of a ends here.
- after: The immutable borrow of a may end here. a may be borrowed immutably by r. Until L13, you can only read a or borrow it immutably.

`arm_ref_handoff_1333` L8, `match o { Some(x) => { let r = x; r.push('!'); } None => {} }`, dot of s:
- before: r isn't used after this, so the mutable borrow of s ends here. o isn't used on this branch, so the mutable borrow of s ends here.
- after: The mutable borrow of s ends here.

## Cause 4: a holder named that has ended (14 marks in 11 programs)

- **9 marks, true.** "a stays borrowed until h2 is dropped on L52." With a move of the lender put just before that drop, rustc refuses all 9 and names the drop ("borrow might be used here, when `h2` is dropped").
- **2 arrows, true.** `learner/y30` and `inline/kept_borrows_top`: the arrow tells what holds on the lender's row (L6, L30), where the reference already has its new value. rustc refuses a move of the lender there. The judge reads the arrow on the row of the fork (L5, L29).
- **3 marks, not settled.** The `RefCell` temporaries in the two `inline/brief_conditions_*` programs. One was probed (`refcell_can_lend_its_vec…` c@L3): rustc refuses the move, but says "borrow later used here" and so doesn't single out the temporary's drop. The two at L4 were not probed: the temporary lives within one line, so no move can be put before its drop.

## Left open

- **P2's 18:** 10 are arrows that return an old loan on the line that makes a new one of the same lender; 6 marks tell two different loans of one place; 2 have two loans in `slots[*slots[0]]` ("ends here" twice). I hold the 16 for true, and the 2 for true but clumsy.
- **At a loop's closing brace** (9 marks, e.g. `learner/iter_peek_break` L9, `y45` L9, `queues_front_mut` L17) the page says "ends here" for the borrow of the loop's last test; the judges find no borrow on that row. Before, it said "may end here" there and they objected too.
- **Order on 4 dots:** `one_line_arm_ref_end_1277` (3) and `loop_break_borrow_scope_end` say "The immutable borrow of a ends here. ra is copied into x." True for the row, but the end belongs last. The order was the same before. `x` in `loop_break_borrow_scope_end` L12 and `r` in `rv3_release_occurrences` L22 have it too.
- **`rv3_1907_2711_07` L4** says "The immutable borrow of o ends here." for x's borrow while r's borrow of o goes on in the `else`. The holder's name is gone there, because on the way with None there is no x.
- **`kept_borrows_top` words@L30** is the one of strict_judge's 8 named marks (those that must stay on its list until fixed) which is still on it. The other 7 are off.
- **`progen` 1954 L4 (arrow) and 1747 L7:** the frozen judge contradicts both. Read: it takes the lender's row, or the borrow of the pass before, for the one told.
- **Size:** the task expected less code. The product has 384 lines more and 263 less (tests in `words` included). `ends.rs` is 162 of the added lines, the files in `words` (with their tests) most of the rest.

Final pages and all check outputs: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10217-g1/work/m`; changed marks, old and new text: `m/diff.tsv` (896 marks in 282 programs).
