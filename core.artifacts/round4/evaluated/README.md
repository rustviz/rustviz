# Which ways reach an event?

The unit of comparison is a written expression. A call on the right of a guard has its own source. Reaching that call settles the earlier choice. The state beyond the two branches still accounts for both.

## First comparison with 59a

60h drew 4,706 programs. [The comparison](preflight.json) found 1,755 changed pages. It rejected any change in the compiler evidence, edges, written statements, cleanup, release, join inputs, count of occurrences per mark or reasons for strokes. The new graph accounts for the same pins. It changes which ways through the graph they have in common.

| Change of event at a mark | Occurrences |
|---|---:|
| Became certain | 10,890 |
| Became possible | 493 |
| Different introduction such as the success of a question mark | 797 |
| Different destruction or scope consequence | 307 |

These counts overlap. A dot and an arrow carrying the same event each count. Of the new possible events, 484 are loan returns or ends. [The independent walk](preflight-coverage.json) checked 127,128 groups across 39,724 columns or callers. [The witness check](preflight-uncertainty.json) found 11,398 causes for uncertain claims and consequences. These are comparisons of the proof and the page. They do not settle whether every underlying fact is right.

## What changed

- The page prepares its visits to instructions before it lays out a row. An instruction shared by the tails of two jumps has two visits. An end on an edge lies between two visits.
- A group starts at one visit. A join from different starts, a new operand or an edge back to a loop ends the group. The same statement can therefore give rise to several events on one dot. Only the physical placement of the arrow uses the actual row.
- Each group records all entering and leaving edges. An argument may be selected by a library macro even though there is no written arm. A message evaluated only on failure keeps that choice. A diverging path cannot weaken an event on every normal continuation.
- A release on the test of two values can be followed by a restriction common to both values. Before carrying that restriction forward the checker proves that both alternatives reach the same gap with no intervening statement. Where control enters its own statement, the lender sees the release in that arm. A holder ending at the fork sees the choice.
- The [backward walk](../../tools/evaluations.py) reconstructs visits from compiler edges, written positions and jump tails. [Event coverage](../../tools/event_coverage.py) also runs its former check on physical rows and counts every disagreement between the two domains.

## Checks on individual programs

[The original fixtures](fixture-probes.json) supplied 39 compilations including 11 refusals. The [paired controls](operand-probes.json) supplied 70 including 26 refusals. The checks compile as libraries and require the expected diagnostic on the inserted use. No example is run.

- The two writes to s on line 8 of rv3_1916_same_row_assignment are different assignments. A read before the first gets E0382. Before the second it succeeds. Only the first old value needs a conditional drop. The two claims still need separate underlines on their shared dot.
- The return before the move and the ordinary exit use the same cleanup. Reading the original String before the explicit return succeeds. On the other path, where it was moved, rustc reports E0382. Each visit is certain at its own exit.
- In if_let_ref_default rustc forbids changing s2 on either arm and at the join. After the read of r2 it accepts that change. Each arrow and the shared dot report the continuing restriction through the read.
- At the guarded binding the new x has the type of the selected value. On the other path the outer x is still visible. A use of the whole input after moving its payload gets E0382.

All 200 active plugin tests passed with 3 ignored helpers. The [corruption check](evaluation-controls.json) rejected 1,015 changes to proof inputs, with 15 removals of a predecessor at an internal join and 100 examples for each of ten other changes.

[Six of eight](format-pairs.json) supplied pairs agree under the layout or branch comparison. The two failures remain in this total. In [p3_5](continue-arms.json) there are the same 108 compiler points and 110 edges. The narrow form has four more gaps around two statements in new blocks. Formatting without those blocks in either program passes the comparison. Keeping the blocks in both also passes. All 14 compilations at the two new insertion points agreed with the line states. The other difference, p4_3, involves where the closing brace drops a guard.
