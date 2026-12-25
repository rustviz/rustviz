# A choice between two loans of the same owner

At the `if let` in `arm_binding_value_1327` L17, the loan through `o2` can end, and the loan through `d2` can end. Whichever is chosen, `r2` borrows `s2` until L18. Losing the newer loan on one arm had erased the evidence for the earlier loan on that arm. Keep the earlier witness when it is still live. At the join, still require evidence on every incoming way.

The shared dot and its two arrows still say that a particular loan *may* end. Their continuation now says that `r2` *does* borrow `s2`. The test still checks all three full sentences. It also checks the two loan numbers, their holder and certainty at the next statement.

Of 2,399 drawings in this comparison, the claims changed on two. `changes.json` gives the old and new claims by mark. The second page chooses between two elements of `words`. In both sources rustc refuses a write inside each arm separately, and after the join before the last use. It accepts the same write before borrowing and after the last use. A refusal at the join alone would be insufficient evidence.

Run `steve build --cpu 16-24 --mem 3 -- python3 -IB core.artifacts/tools/alternative_loans.py choices.json` from the worktree. The first 12 checks use both repository files with a mutable owner binding. The other 448 change arm order, owner, syntax, line breaks and write position. All 460 compiler decisions agreed, including 166 refusals at the intended insertion. Only metadata was requested. The plugin library suite passed 232 tests with three ignored.
