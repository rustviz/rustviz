# Ends of borrows: what was fixed (j10217, base cx/neon-merged 3dcd654dd)

Causes 1 and 5 are fixed in one commit, `2046df63f`; three small commits follow it, see "Four leftovers". They are one question, so they could not be split. Cause 4 needed no change to the product: 11 of its 14 marks are true, 3 are not settled. Nothing was pushed.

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

## Four leftovers of the first commit

The counts above are those of `2046df63f`. Three commits follow it.

| | `2046df63f` | `5240724b1` arm | `1d4a4fe0f` loop | `3f28648f9` order |
|---|---:|---:|---:|---:|
| marks changed | | 7 in 6 programs | 36 in 12 | 125 in 84 |
| ends that tell the wrong survival | 0 | 0 | 0 | 0 |
| ends before a step with their loan | | | 159 in 84 | 0 |
| frozen judge, contradicted | 13,587 | 13,586 | 13,577 | 13,577 |
| of these `one end` / `kept` | 1,200 / 163 | 1,198 / **164** | 1,198 / 164 | 1,198 / 164 |
| of these `place` / `until` | 476 / 271 | 476 / 271 | 470 / 268 | 470 / 268 |
| strict_judge, remaining | 2,244 | 2,244 | 2,235 | 2,235 |
| event_coverage, "plain error unaccounted gap" | 5,535 | **5,544** | 5,540 | 5,540 |

P1-P6, P8-P10, move_lines, svg_audit, drop_census and drop_paths are the same in all four. 4,706 + 73 + 4,510 programs draw, unit tests and clippy pass. The timing test of `arrow_layout` (1.5 s) failed whenever the judges ran beside it, and passes alone.

**1. Too weak in an arm of its own.** `lane_on` did find the lane of 1662 L11. `ends.rs` dropped it again, because a step outside the arm lay on the row: there the join behind the match, which has no mark of its own and so shares the last row. Only steps that lead to the release count now. A way that goes on behind the arm with the loan still counts as leaving. In each of the six programs rustc accepts `&mut` of the lender in this arm, and in the five with a sibling arm that keeps the loan it refuses it there.
- before: The mutable borrow of s may end here.
- after: r isn't used on this branch, so the mutable borrow of s ends here.
- `kept` +1 is the arrow r>s of the same program. It was contradicted before as `one end`; the judge reads it on r's row L8, the sentence speaks of the arm.

**2. The closing brace of a loop.** It told the loan that the loop's own test makes and loses when it gives `None`. This loan is in force on no way into the row of the brace, so the mark was false. A loan which the test makes and loses now ends on the row of the test, as at `if let`. There were 13 such ends in 12 programs, not 9: four stood in a sentence with other ends.
- `y45` L9 before: The mutable borrow of v ends here. After: no mark.
- `y45` L3 before: last_mut borrows v mutably. After: last_mut borrows v mutably. The mutable borrow of v may end here.

**3. Order.** Yes, one order follows: written order, but an end waits for every later fact at whose step its loan is in force. It is one pass over the facts of a mark. The waiting list in `say.rs` is gone. A two-phase borrow counts where it takes effect.
- `one_line_arm_ref_end_1277` L13 before: The immutable borrow of a ends here. ra is copied into x. After: ra is copied into x. The immutable borrow of a ends here.
- Many more than the dots named: 125 marks in 84 programs. I read them all; only the order differs. Most are "r2 isn't used after this, so ... ends here. r2 is assigned an immutable reference." the wrong way round, and writes through a reference or `v[0] = s`, where the write is the last use.
- Proof: `event_coverage.py` (`early`) replays it from rustc's loans and the printed sentences. 0 on the main, rare and combination pages. An end planted before such a step is refused 3,050 of 3,050 times on the main pages, 1,803 of 1,803 on the combinations.

**4. "ends here" and "may end here" for one place on one mark.** Not changed. In all 8 the two sentences tell different loans, made at different places in the source:

| program, mark | "ends here" | "may end here" |
|---|---|---|
| `progen_1906_2711_01` v@L26 | `v.first()` and `v.last()` in this test, held by x2 and y | `v.as_slice()` L23, held by r (a copy of x), used on L34 |
| `progen_1906_2711_42` o2@L22 | `&o2` in this test, held by x2 | `o2.as_ref()` L21, held by x, used in the else branch L24 |
| `rv3_1907_1127_30` v@L7 | `v.first()` in this test, held by x | `v.last()` in this test, held by y, used on L9 |
| `rv3_1907_1127_42` v@L7 | the same, x | the same, y, used on L8 |
| `rv3_1907_2711_14` s2@L17 | `s2.as_str()` L13, held by vr (named) | `&s2` L14, held by h, used on L18 |
| `rv3_1907_2711_35` s@L12 | `&s, &s` L8, held by r (named) | `s.as_str()` L7, held by vr, used on L14 |
| `known_bugs/1686_match_unused_ref` b@L7 | `b.as_str()` in the match L6, no variable holds it | `b.as_str()` L5, held by x, used on L9 |
| `rv3_issues/1686_d_...` b@L5 | `b.as_str()` in the match L4, no variable holds it | `b.as_str()` L3, held by x, used on L7 |

What tells them apart is the holder. The page names it only at a certain end, and only if it is the same on every way. In all 8 the loan that may end has one variable which is still used on some way (last column), so there is a single name that could be told. A wording for it is the maintainer's decision.

## Left open

- **P2's 18:** 10 are arrows that return an old loan on the line that makes a new one of the same lender; 6 marks tell two different loans of one place; 2 have two loans in `slots[*slots[0]]` ("ends here" twice). I hold the 16 for true, and the 2 for true but clumsy.
- **`rv3_1907_2711_07` L4** says "The immutable borrow of o ends here." for x's borrow while r's borrow of o goes on in the `else`. The holder's name is gone there, because on the way with None there is no x.
- **`kept_borrows_top` words@L30** is the one of strict_judge's 8 named marks (those that must stay on its list until fixed) which is still on it. The other 7 are off.
- **`progen` 1954 L4 (arrow) and 1747 L7:** the frozen judge contradicts both. Read: it takes the lender's row, or the borrow of the pass before, for the one told.
- **Size:** the task expected less code, and it is more. `ends.rs` alone is 172 lines. The order moved from `say.rs` to `page/src/plan.rs` and is not smaller there.

Final pages and all check outputs: `/home/cyrus/.local/share/stevedore/machine-20261222/runs/j10217-g1/work/q4`; the rounds before it are `m` (`2046df63f`), `q1` and `q2`, each with `diff.tsv` (changed marks, old and new text).
