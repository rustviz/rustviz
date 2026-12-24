# What the page says after repairing the judge

All product changes below use the same 4,706 inputs. Counts are statements / programs. Raw means objections from the supplied check. Matched and frozen apply the two earlier sets of compiler proofs. Repaired applies the six additional proofs documented [here](../judge/README.md). None of the four tests changes with the pages. `type_names_itself` is drawn and fails to compile in the supplied check's combined file. Each row includes the breakdown, SVG and structure results in `results.json` and a record of changed objections in `disputes.json.gz`. A changed caption counts as an exit and an entry.

| Product | Raw | Matched | Frozen | Repaired | Undecided |
|---|---:|---:|---:|---:|---:|
| [Written operations](../judge/README.md) | 6720/2203 | 4676/1589 | 3855/1252 | 2098/812 | 7357/1504 |
| [Test edge only, trial](patterns-trial/results.json) | 6395/2114 | 4393/1472 | 3575/1126 | 1831/687 | 7597/1516 |
| [Outcome of a binding](patterns/results.json) | 6449/2134 | 4407/1474 | 3586/1127 | 1836/687 | 8452/1534 |
| [Move paths only, trial](moves-trial/results.json) | 6435/2131 | 4393/1471 | 3572/1123 | 1822/681 | 8459/1536 |
| [Move operands and paths](possible-moves/results.json) | 6435/2131 | 4393/1471 | 3572/1123 | 1822/681 | 8459/1536 |

## Which way did the pattern go?

In 17, 85 and 94 an end on the test line was missing its condition. For example, in `lets_chain_borrow_and_copy` the loan through `name` ends on the way on which `let Some(age) = form.age` fails. The copy to `age` on that same line requires success. The test runs before either result is known. [Picture](patterns/rv10-chain.png).

Rustc has a separate pre-binding block for each successful candidate, with a real and an imaginary successor. In the source table propagate the possible outcomes through the pattern's instructions in reverse order. Mark the edge on which one outcome becomes certain. Retain that outcome through the binding instructions. The body has its own arm and, for a chain, its own condition.

The first trial labelled only the deciding edges. It also let that condition choose where the destination arm starts. That lost 41 dots and five stretches of line. The correction keeps the written destination and the result of the test separate. The final counts are back to 125,012 dots, 173,555 lines and 48,551 arrows. All 63,740 reachable source markers agree. All three bad marker placements are caught.

[Compare the claims](../tools/claim_changes.py) across all files, including multiplicities. There are 2,952 newly conditional claims, 342 different phrases and 13 further instances of the same claim with another condition, in 877 programs altogether. [Check](../tools/pattern_outcomes.py) by locating the exact text in the input, the choices and candidate blocks in a separate compiler dump and the event or edge on the mark. This reads no arm labels from the table. Stop at a repeat of the decision in a loop and allow any alternative in an or-pattern. [2,767 successes and 540 failures](patterns/pattern-grades.json) agree. That proves the inner outcome. An outer condition can still be needed on the same line.

The extra instances expose 12 duplicate receipts on calls whose result is bound by a pattern and one repeated end in `question_map_err`. They used to agree in both claim and condition. Check these at the producer of each event. Of 17 new objections in [the repaired count](patterns/disputes.json.gz), seven concern newly qualified ends, nine concern destinations on single-line nested branches and one concerns an unchanged drop of a temporary in `generics_stack_limit`. Net changes are −265 ends, +2 destinations and +1 drop. Confirmed falls by 813 and undecided grows by 1,095. The check for the pattern outcome is independent of these category changes. It does not decide the location of a receipt, the identity of a loan or whether the reader needs two conditions.

## Why might a value be missing?

In 54, 61, 81 and 92 an or-pattern can move one field or another. A real edge still has the second field. At the join rustc considers a second, imaginary predecessor too. The reason for a missing field used to travel only over the first kind of edge.

The table now runs a rustc analysis on move-out indices using the same drop-flag effects, assignment-on-return edge and checked joins as the initialization bits. This replaces the separate list of moves in the reference-store analysis. Each reason has an exact instruction, which might have no node on the drawing graph. The reassignment test checks that a write kills the previous reason. The join test checks that the other field is still present on the real way in.

The first trial listed each path as an operand. In `[front, _, rest @ ..]` on an array of length 16, rustc splits `rest` into 14 disjoint paths. The page should name the two moves. The final version keeps the 15 bits, the two operands and the hole. One new test checks all three facts. The strict count did not detect this defect.

- [Match the earlier E0382 evidence](../tools/check_move_changes.py) to [the new claims](possible-moves/move-check.json.gz). All 74 now give the field and line as a possible move.
- [Check all 194 changed move states](../tools/probe_move_changes.py) on [fresh copies](possible-moves/move-probes.json.gz). For 188 states, the 276 named parts gave a moved-value diagnostic with the relevant site, including a move of an enclosing object. For six array states the 12 parts are expressed by descriptions. Rustc rejected borrowing the whole and the compiler dump confirmed each exact element or subslice operand. These checks prove a move can reach each place. They do not by themselves distinguish "may" from "always".
- [95 old objections left and 81 arrived](possible-moves/disputes.json.gz), all about state between statements. All 81 new ones in 25 files have a matched move on a compiler-only path as well as a rejected read. For instance the page now says `u.0 or u.1 may have moved` and the judge objects that `u.1` did not move on the real path. This remains in the count. Undecided grew by seven, confirmed by four.
- The two changed no-drop captions name both ways of moving `a`, in the pattern on L5 and on L9 in the checked but dead alternative. The two lost headers, four dots and two pieces belong to the generated `closure` in `approx_async_135` and `shapes/cr_p06_async`. The moved operand on entry there is field zero of the coroutine. Rustc's `TerminatorKind::edges` for `Drop` omits the coroutine cancellation successor. Its cleanup receives no move reason in this analysis. There was no drop of the environment there in elaborated MIR. The named argument still has its column.
