# When a reference changes

A later assignment does not read the current reference. Its line ends at the last use of the value. A new line starts at the next assignment. The two dots of an unused reference can still sit on one row. A reborrow can keep its lender live past the last direct read.

In `advanced_deref2` the first `y` is never read. Rustc permits `x += 10` on L4. Its second value keeps `c` borrowed, and the same kind of write to `c` fails with E0503 on L6, L7 and L8. The old test expected the first line to extend through L4. Its replacement checks the gap, both assignment dots, the exact second stretch and rustc's live-local bit at every intervening statement.

## What keeps a field alive

A cleanup of a sibling can keep the local in `MaybeLiveLocals`. The checker asks separately whether Polonius sees a read of the local or a lifetime required by its destructor. The field can end when neither exists. For `Pair { r, other }` in `rare/reference_rebindings.rs`, dropping `other` does not use `r`. For `Kept` with its own `Drop`, rustc refuses a conflicting write before the closing brace. A first attempt compared the field and destructor lifetime numbers directly. It failed this test because substitution can give them distinct numbers. The check now requires that no lifetime of the owner is needed for cleanup. A copy of `h.r` can keep the lender restricted after the field line ends.

The [compiler records](reference-probes.json) include the original controls, all modified sources and diagnostics. All 50 compilations agreed with the expectations, including 23 refusals. Run `core.artifacts/tools/reference_probes.py DEST` from the worktree with the same nightly. The programs are never run.

## Two positions at a fork

In `field_until_new_target` the indexing borrow ends at the test on L23. The older loan held by `best` ends only in the arm assigning a new value. Its holder dot on L23 says “may”. Its arrow goes to the first statement on L24. Rustc accepts a mutable borrow there and refuses it before the test and after the join.

An empty first arm and a following condition can share a row. In `else_if_condition_row_1380` the stroke heading toward `look(r)` used to claim that the reference was present inside the empty arm. The only insertion point on that row belongs to the arm where it already ended. A stretch now needs an incoming way on which the reference is still present. The structural check covers the point named by the words as well as the edges carrying the stroke.

## First comparison

The independent check in note 115 compares statements in different columns. The original 400 pages with findings were all drawn again in a set of 708 focused programs. These numbers use those same 400 pages.

| Finding | Before | After |
| --- | ---: | ---: |
| Lender does not acknowledge a reference | 234 | 41 |
| Reference outlasts the stated end | 52 | 0 |
| Whole and borrowing part disagree | 31 | 0 |
| Arrow and dot differ in certainty | 510 | 491 |
| Holder and lender differ in certainty | 6 | 6 |
| Part after a partial drop | 37 | 36 |
| Mixed definite and possible moves | 41 | 41 |
| Lender names a holder whose line has ended | 10 | 10 |
| Other move and end pairs | 3 | 3 |
| Total | 924 | 628 |

These are reports, including pairs that describe different positions. Of the 491 arrow and dot pairs, 392 include “on this branch” on the arrow. Among the earlier 510 pairs, 464 did. The other group increased from 46 to 99. Some bindings are read again after reassignment, so saying they are never used on this branch would be wrong. Inspect the two positions and the actual value before judging a pair. The remaining lender reports include statics, fields behind references and captures.

All 708 pages passed the nine audits and the separate check of gap entrances. There were 210 passing plugin unit tests, three ignored helpers, 33 passing page tests and 14 passing wording tests.
