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

[The original fixtures](fixture-probes.json) supplied 50 compilations including 15 refusals. The [paired controls](operand-probes.json) supplied 70 including 26 refusals. The checks compile as libraries and require the expected diagnostic on the inserted use. No example is run.

- In a loop that can return before a break expression, the two arms move x and y respectively. Each move is certain at its own operand. Inserting a use immediately afterwards gets E0382 for the chosen operand. Using the other value succeeds. The earlier return still has both values. The [condition check](../../tools/conditions.py) verifies both MIR moves, their distinct arms, the enclosing branch and both exits.

- The two writes to s on line 8 of rv3_1916_same_row_assignment are different assignments. A read before the first gets E0382. Before the second it succeeds. Only the first old value needs a conditional drop. The two claims still need separate underlines on their shared dot.
- The return before the move and the ordinary exit use the same cleanup. Reading the original String before the explicit return succeeds. On the other path, where it was moved, rustc reports E0382. Each visit is certain at its own exit.
- In if_let_ref_default rustc forbids changing s2 on either arm and at the join. After the read of r2 it accepts that change. Each arrow and the shared dot report the continuing restriction through the read.
- At the guarded binding the new x has the type of the selected value. On the other path the outer x is still visible. A use of the whole input after moving its payload gets E0382.

All 200 active plugin tests passed with 3 ignored helpers. The [corruption check](evaluation-controls.json) rejected 1,015 changes to proof inputs, with 15 removals of a predecessor at an internal join and 100 examples for each of ten other changes.

[Six of eight](format-pairs.json) supplied pairs agree under the layout or branch comparison. The two failures remain in this total. In [p3_5](continue-arms.json) there are the same 108 compiler points and 110 edges. The narrow form has four more gaps around two statements in new blocks. Formatting without those blocks in either program passes the comparison. Keeping the blocks in both also passes. All 14 compilations at the two new insertion points agreed with the line states. The other difference, p4_3, involves where the closing brace drops a guard.

## Rebuilding both sides

60i is a fresh run on the same product. It includes 62 extra examples. [Rebuilding the previous and current versions](evaluated-changes.json) gave 1,770 changed pages out of 4,766 comparable ones, with an exact match to each side on replay. That is 1,755 changes on the main set and 15 on the 60 previous controls. The two new controls have no previous page.

The [37 rules](reader-delta.md) went from 364 findings on 195 programs to 1,074 on 431. The [49 rules](reader2-delta.md) went from 551 on 291 to 1,261 on 516. Both went up by 710. Several distinct changes contribute.

- A jump can end a scope on the very line where another path continues. [All 568 new reports](later-uses.json) about a live line following an exit were compared at the actual instruction and edge. On 554 there is no path from the scope exit to the stroke. For 14 the only paths go around a loop. All 88 new reports about life after a move are disconnected. The [walk](../../tools/later_uses.py) uses the borrow checker's MIR successors including imaginary edges. It forbids a back edge on the second pass only after proving that the head dominates the tail. This establishes that none of those strokes is the straight continuation of the event. A learner still needs to see which source piece the event refers to.
- The 52 new reports of contradictory drops include a real regression. On the two paths in c1__todo_result_remove, the same closing brace can drop the temporary or find its payload moved. The operations before that boundary are different. The boundary itself is shared. Two different question marks returning early can instead execute the same cleanup with different values. Those early exits need separate underlines.
- [The return check](return-reports.json) also failed on two reports at the same dot in field_until_new_target. On L23, indexing tracks takes a short loan. The reference stored in best keeps an earlier loan. Rustc ends that earlier one only on the edge where the assignment follows. The evidence has both identities, one in the additional claims of the same sentence. The printed unconditional end is ambiguous. The decision must be made at the test whenever its cleanup still precedes the first instruction of the written arm.

The supplied judge went from 401,849 confirmations to 399,301. Contradictions rose from 9,826 on 2,486 programs to 11,989 on 2,607. Undecided went from 1,773 on 680 to 1,943 on 726. The sixth review went from 5,787 on 1,541 to 7,842 on 1,710. The ninth from 2,986 on 1,172 to 5,054 on 1,341. [Compiler probes](probe-counts.json) paired every objection, 853 about states and 31 about words. [The inventory of printed forms](wordings-on-svg.json) fell from 73 to 66 of 77, with no unparsed program. Forms 7.4, 7.5, 9.2, 9.4, 11.2, 11.4, 12.6, 15.6, 16.2, 20.1 and 22.1 did not occur.

[Of the 52 drop reports](shared-ends.json), 35 disagree at one closing boundary. Fifteen refer to two jumps at distinct pieces of source. One involves two replacements. In the remaining program a guard failure and a successful break were both assigned to the same written break. The latter needs a correction where jump sites are recognized.
