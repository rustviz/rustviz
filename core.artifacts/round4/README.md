# What the page says after repairing the judge

All product changes below use the same 4,706 inputs. Counts are statements / programs. Raw means objections from the supplied check. Matched and frozen apply the two earlier sets of compiler proofs. Repaired applies the six additional proofs documented [here](../judge/README.md). None of the four tests changes with the pages. `type_names_itself` is drawn and fails to compile in the supplied check's combined file. Each row includes the breakdown, SVG and structure results in `results.json` and a record of changed objections in `disputes.json.gz`. A changed caption counts as an exit and an entry.

| Product | Raw | Matched | Frozen | Repaired | Undecided |
|---|---:|---:|---:|---:|---:|
| [Written operations](../judge/README.md) | 6720/2203 | 4676/1589 | 3855/1252 | 2098/812 | 7357/1504 |
| [Test edge only, trial](patterns-trial/results.json) | 6395/2114 | 4393/1472 | 3575/1126 | 1831/687 | 7597/1516 |
| [Outcome of a binding](patterns/results.json) | 6449/2134 | 4407/1474 | 3586/1127 | 1836/687 | 8452/1534 |

## Which way did the pattern go?

In 17, 85 and 94 an end on the test line was missing its condition. For example, in `lets_chain_borrow_and_copy` the loan through `name` ends on the way on which `let Some(age) = form.age` fails. The copy to `age` on that same line requires success. The test runs before either result is known. [Picture](patterns/rv10-chain.png).

Rustc has a separate pre-binding block for each successful candidate, with a real and an imaginary successor. In the source table propagate the possible outcomes through the pattern's instructions in reverse order. Mark the edge on which one outcome becomes certain. Retain that outcome through the binding instructions. The body has its own arm and, for a chain, its own condition.

The first trial labelled only the deciding edges. It also let that condition choose where the destination arm starts. That lost 41 dots and five stretches of line. The correction keeps the written destination and the result of the test separate. The final counts are back to 125,012 dots, 173,555 lines and 48,551 arrows. All 63,740 reachable source markers agree. All three bad marker placements are caught.

[Compare the claims](../tools/claim_changes.py) across all files, including multiplicities. There are 2,952 newly conditional claims, 342 different phrases and 13 further instances of the same claim with another condition, in 877 programs altogether. [Check](../tools/pattern_outcomes.py) by locating the exact text in the input, the choices and candidate blocks in a separate compiler dump and the event or edge on the mark. This reads no arm labels from the table. Stop at a repeat of the decision in a loop and allow any alternative in an or-pattern. [2,767 successes and 540 failures](patterns/pattern-grades.json) agree. That proves the inner outcome. An outer condition can still be needed on the same line.

The extra instances expose 12 duplicate receipts on calls whose result is bound by a pattern and one repeated end in `question_map_err`. They used to agree in both claim and condition. Check these at the producer of each event. Of 17 new objections in [the repaired count](patterns/disputes.json.gz), seven concern newly qualified ends, nine concern destinations on single-line nested branches and one concerns an unchanged drop of a temporary in `generics_stack_limit`. Net changes are −265 ends, +2 destinations and +1 drop. Confirmed falls by 813 and undecided grows by 1,095. The check for the pattern outcome is independent of these category changes. It does not decide the location of a receipt, the identity of a loan or whether the reader needs two conditions.
