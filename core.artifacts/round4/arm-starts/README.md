# The entrance belongs to its compiler path

A branch used to lose the borrow when the line joined two different edges of the same straight path. One drawing of the if showed the borrow, the other said the adjacent code was on another path. The same happened on wrapping an assignment in braces.

The checker gives consecutive edges an identity until a split, merge or back edge. Each written position can name an instruction, a specific edge, or the arrivals at an instruction from one operation. The drawing takes the stroke carrying that entrance. If contraction took out its edge it can take another on the same run, while the value still belongs there. A sole position can still label a continuing line. The same point gets one active stroke at any height. The remaining strokes wait.

[The first attempt](trial/structure.json) had three wrong stretches in two programs. A write through v ended p, and a move of s ended vr. On the other arm the holder continued. Following the straight run past the conflict made the waiting reference look usable. The [compiler controls](entrance-controls.json) include an accepted use before each conflict and a refused use after it. The tests cover both losses and the two ways of preserving a borrow, with and without the extra block.

## The pairs

Five of the [eight comparisons](format-pairs.json) pass directly, up from four. Switching the if arms in p4_2 now preserves the shared borrow. Adding the extra block in [p5_1](extra-pairs.json) preserves the mutable borrow. Both p6 pages have the unused parameter's line and bracket. The added statement divides the visible line into two equal states, so the raw mark counts still differ. On p9 only the returning path gives up the value early.

The two remaining formatting differences are the short-circuit return and the extra temporary in a match guard. The third comparison that differs is p4_3. Moving the brace moves the destructor, as the compiler shows. The counts above keep the discrepancy.

## Independent checks

All 192 active plugin tests passed and three were ignored. The structural check on 4,543 programs found no error. The [37-rule reader](reader.md) went from 368 reports in 196 programs to 364 in 195. Wording probes still have 31 disagreements in nine programs. State probe disagreements increased from 850 to **853** in 258 programs. I first reported 855 by adding five new questions to the number of old occurrences. [Counting the copies](probe-counts.json) shows that two questions each went from two strokes to one. They are `new` on L60 in `1677_drop_holder_rhs` and `a` on L14 in `loop_break_reassign_drop`. [The added check](../../tools/probe_multiplicity.py) keeps the original question comparison and reconciles both totals with the raw occurrences. Distinct questions increased from 848 to 853. All [five additions](entrance-probes.json) move the same value again on another iteration of a loop. Rustc accepts a read, and also accepts that move followed by an exit.

The [49-rule reader](reader2-delta.md) held at 551 findings in 291 programs. It checked 40,184 of 41,000 sampled predictions and skipped 816, with seven disagreements. The other review, using the same criteria as on 56p, **went up from 5,771 to 5,787 findings and from 1,537 to 1,541 affected programs**. There are 22 additions and six removals. This comparison from 56p includes the intervening changes to the ends on a fork in 56r.

[All 22 additions](branch-review.json) have been checked. Six release arrows name the arm where the loan stops. The same loan continues on an adjacent edge. At ten line marks the active loan matches the place with all its projections and the holder. This includes both copies of a guard on different enum variants. The [14 compiler tests](branch-review-controls.json) include the other six cases. For instance, dropping `p.b` fails before L50 but works after that line, when dropping `p.a` still fails. The reference to the field has a different lifetime from the reference to the whole.

The rendered examples show [both arm orders](p4.png), the assignment [with and without braces](p5.png), [the unused parameter](p6.png), and [a reference stopped by a write](invalidation.png). In the last example `p` has a waiting stroke beside the write to `v`. The other arm can still use `p`.

## Current size

[All five supplied measurements](counts.txt) ran without edits. Their original paths miss the words and page crates and include some checker tests. The additional run at the end used [a scratch copy of the sources](../../tools/current_counts.py) with those two crates visible under the plugin source and no separate tests directories. These are counts by pattern, including the inspection code.

| Measure | [Start](../../baseline-counts.txt) | 57b across three crates |
|---|---:|---:|
| Lines by the supplied measure | 76,846 | 23,280 |
| Functions matching who holds a loan | 45 | 4 |
| Drop and remaining value | 46 | 9 |
| Target of a reference | 31 | 9 |
| Sites matching a graph walk | 237 | 48 |
| Text functions flagged by `own-reasoning.py` | 250 of 528 | 3 of 108 |

The task’s original 277 of 501 is the separate measure of other texts in `what-stays.py`. The three matches in words are a check that panics on a missing template input, deduplication of the list of hidden source rows, and opening a new group when a condition occurs for the first time. They do not provide facts for a missing caption. The current line count is higher than at the first cutover. It includes 10,584 lines in the checker, 7,712 in the page, 2,582 in the drawing and 1,508 in words.

## Every changed page

[The comparison with 56r](entrance-changes.json) checked 4,762 existing inputs. The new fixture is separate. All 646 changed pages were drawn again at three stages. The first change, reserving a stroke for each position, affected 74 of them. Following the straight path affected 605, with 33 in both groups. No page changed for an unexplained reason. No code panel, height, compiler dump, control edge, operation, choice, cleanup or release changed.

[By body, column and written row](entrance-delta.json), 1,554 positions in 592 programs gained a state where none was available. These include 237 borrow statements and one reservation. No position lost its last active stroke or any distinct alternative. Another 45 positions changed the number of copies of a state. This count preserves all case details in [the full comparison](entrance-delta.json.gz).

[The independent graph walk](entrances.json) found four cases of one stroke covering two entrances. These are the two owners on two lines of the same guard in `rv3_1957_shared_payload_swap`. Rustc lowered that guard twice. At each position [the two copies](entrance-copies.json) share the source span and the owner's actual loans. The extra loans concern the two different enum variants. In each single alternative the attempted move gives E0505. In the original or-pattern it gives E0505 and E0382. The [40 controls](entrance-controls.json) require the full set of errors. Rustc accepts 20 and refuses 20.

The [later compiler proofs](review9.json) leave 2,986 findings in 1,172 programs, up from 2,973 in 1,169 on 56p. The counts above keep the earlier review as well.
