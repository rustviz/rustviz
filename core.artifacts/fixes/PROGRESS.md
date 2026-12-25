# Ends of borrows: progress

## 2026-12-25, plan (before any change to the product)
P2 on the base (3dcd654dd, `merged/main`): 189 findings in 99 programs (61 line below still borrowed, 29 survives a sibling way, 97 "ends" beside "may end", 2 duplicates).

**The question.** For a loan and a drawn row: does any way leave the row with the loan still in force? `Drawn::visits` (page/graph_lines) already has, for each column and each row with a mark, every step on the row, the edges between them and the edges that leave the row, after the layout has settled the rows. Rows never go back up, so a way that has left doesn't come back. rustc's own `flow.along[e]` says for each leaving edge whether the loan is in force. Nothing else is needed.

**Which type carries the answer.** `EndCause` (words): `Every` way ends it, with the last holder if it is the same one on all of them, or `Some` ways do, with the fork that proves it. A bare end so knows which of the two it is; "ends" with "another way keeps it" can't be written.

**Who gives it, who asks.** One function in `drawing/ways.rs`, for (loan, row, lane), over all the releases of that loan on the row. It is asked once per column after the layout; the lender's dot, the holder's dot and the arrow all read that one answer in `Occurrences::place`, where the row is known.
- A loan made again on the same row of a loop is another borrow: ways are followed from the entry of the row, or from the issue, and not through a new issue.
- A mark with an introduction ("When ? returns early") speaks of its lane only, so only ways of that lane count.
- The holder is named only if every release of the loan on the row has the same one and it isn't used after any of them. "On this branch" only if the fork lies above the row.

**What goes away.**
- `ways.rs`: `Meaning::End`, `Encounter::{Gap,Rejoin}`, `Paths::cross`, `joined`; `possible` no longer has entries for ends.
- `plan.rs`: `departures` as a carrier of certainty, `after_join` (then `following` serves both), `shared_releases`.
- `ledger.rs`: `at_fork`. `source.rs`: `selected`, `Region::Enter`, `divides`, `rejoin`/`leaving`/`result_gap` if nothing else asks. `limits.rs`: `EndReason::branch`.
- `say.rs`: the line that turns a named cause into a bare one when it is only possible.

**Checks.** P2 to 0 with its planted faults; the bare ends of strict_judge; every changed mark compared with the base; no other count up.

### Coordinator's four points (read while building)
1. "Way" is a normal way: no unwind, no imaginary edge. To be confirmed on `checker/graph.rs`, whose edges the answer walks.
2. arm_ref_handoff_1333 L8 says "ends here" once; oneline_if_repoint_1188 L12 "may end here", with who may still hold it.
3. What goes on after the row (`following`) follows from the same answer (P1).
4. What can't go is named here with its caller.

## 2026-12-25, end
- Causes 1 and 5: commit 2046df63f. Cause 4: no change to the product, see fixes.md.
- Went as planned, with two differences: the answer has a file of its own (`drawing/ends.rs`), and the fork is optional evidence, so a page can't crash for want of one.
- Point 4, what could not go: nothing on the list is still called.

## 2026-12-25, the coordinator's four leftovers
- 1 arm 5240724b1, 2 loop 1d4a4fe0f, 3 order 3f28648f9; 4 is a table in fixes.md, no change.
- 3 was first a sort with a rotation behind it. It is one pass now, as asked, with a planted fault.
