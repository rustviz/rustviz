# Which part of the program a mark explains

The small number under a piece of code is the same number the learner sees beside its bullet. The [guard](focused/66l-1.png) reads from the pattern to the guard to the arm. This is a choice about the order of the explanation. The guarded move still occurs only on success in the compiler's record. The [two calls](focused/66l-2.png) that can initialize one field have their own numbers. [A closure](focused/frames66l-1.png) can write through two fields of one captured place. Each captured referent is named at its write.

The [two exits for k](focused/jumps66m-0.png) and the [same exits for j](focused/jumps66m-1.png) illustrated a mistake in the first version. A single dot can belong to both `break k` and `break j`. The subject of “goes out of scope” agrees. What happens next differs. Joining equal subject sentences made the hover say both that the String moved and that it is dropped. Now a statement of scope exit stays with its own outcome throughout grouping. An equal pair can carry more than one reason. At each jump this preserves both the storage access and the evidence for cleanup.

## How the pieces reach the page

* The checker records original source spans, including the token for a written call and its whole expression. A compiler operation such as subscripting can have syntax in place of a named callee. A fixed capture that can mutate a referent is traced down the captured field in the child MIR. The enclosing loan and the frame use the same table of writes.
* The drawing carries byte offsets from the mark's actual inputs. A transfer supplies the sign and expression. A scope end reached by a jump supplies that jump. A state or header refers to the declaration. A lane can carry one claim through intervening dots. Joining its line keeps every reason. Overlapping dots of the same variable also retain the inputs of both.
* The words crate keeps input indices in a statement. The SVG renderer uses those indices to give the statement its ranges, counting tab expansion, hidden rows and UTF-16 positions. The [viewer](../../../../rustviz-lib/src/helpers.js) measures the glyphs in the actual SVG. The text for a call sign is its written name. It no longer repeats the sentence on the dot.

## Focused checks

Both 66l and 66m have the same production code. The latter corrects my new test to require both witnesses for each scope exit. All 218 active plugin tests passed, with three ignored, as well as 34 page tests and 16 wording tests. Two earlier assertions on replacements now follow the written left hand side and right hand side. The test also checks that rustc's normal successor of the replacing drop is the store at that assignment. In the first example this is block 26 to 27. In `rv3_1916_same_row_assignment` the two pairs are 11 to 12 and 16 to 17.

The [Chromium check](../../tools/hover_pieces.mjs) compared the text and numbers of the actual tooltip with its items and measured every painted underline. It also tried to reach each mark with the pointer. The eight pages passed in [inline SVG](focused/66l-inline.json), [object elements](focused/66l-objects.json) and [wrapper elements](focused/66l-wrapper.json). Across all [842 focused programs](focused/66l-all-wrapper.json), the 77,086 triggers used 80,838 pieces, 89,550 items, 9,871 lists and 3,007 sets of numbers. Two pointer problems remain. A [nested function](focused/jumps66m-2.png) starts its column over the parent's line. In `nested_guard_bindings` another arrow covers the first move from `a` into `x`. These two layout issues belong to the separate routing change. This tree keeps the original column layout and router. The [previous browser run](focused/66k-all-wrapper.json) also shows the disagreement on `break k`.

## All programs

The compiler build 66n passed the same 218 plugin, 34 page and 16 wording tests. It drew all 4,706 main examples and 67 extra tests. The [browser run](browser.json) reached all 326,710 main targets including 805 closure borders. It checked 43,679 lists and 13,407 sets of numbers. Seventeen targets took a finer search after the first sample points. All hovers were read back, even on initially obscured targets. The [extra run](rare/browser.json) reached 4,060 of 4,061. The remaining arrow is the one above.

[Comparing source with the drawings](../../tools/source_pieces.py) matched 344,055 pieces on the main set and 4,360 on the extra set. The [first pass](before-source-map/pieces.json) failed to align 31 displayed rows on 16 files. It counted a hidden directive as visible text and got out of step when reading a blank line. It also treated XML control pictures as different glyphs. The current comparison recognises the exact prefix before a directive and checks the control pictures. It records 22 such rows and 66 skipped rows. No text selection is empty.

The [main records](pieces.json) and [extra records](rare/pieces.json) include differences in fact numbers. In two closure examples the internal index for a field changed. Comparing by the label, local and field projection as well found every old entry. The [open questions](pieces.jsonl.gz) include 370 pairs of equal claims at a common endpoint, 260 reports of disjoint pieces out of order, and 2,406 occurrences of events described as possible. Some of these are separate lanes, repeated pieces on the same bullet or ends at a fork. Each needs checking in context.

## Every interval of a joined line

The initial [SVG audit](before-source-map/svg.json) reported 32,354 state identity problems and eight lost lines. The first [boundary check](before-source-map/written.json) reported 1,360,665 wrong positions and 628 wrong sides of a point. It applied every reason to every row of the new line. The drawing had kept the points without recording which rows each one explained. In 66n each point carries its interval.

An [independent comparison](../../tools/joined_lines.py) starts from the individual segments of 65m. It requires the same column by MIR place, block and statement or directed edge, rows, arms, and state, with multiplicity. The paths for pointer events must join exactly. It also compares every input with the inventory before layout. Finally, removing only the new interval property must recover the entire 66m record including both SVGs. This last check is why the 66m browser results apply to 66n.

| Set | Original segments | Strokes now | Strokes with several reasons | Missing segments | Other changes from 66m |
|---|---:|---:|---:|---:|---:|
| [Main](joined-lines.json) | 185,916 | 97,090 | 32,354 | 0 | 0 |
| [Extra](rare/joined-lines.json) | 1,923 | 1,295 | 288 | 0 | 0 |

[Eight repeated inputs](joined-lines.jsonl.gz) on five programs explained the lost lines. For instance the two adjacent intervals from 9 to 10 and from 10 to 11 on `v` in `1686_pattern_else_lender` both carry the state before block 15, statement 2. The old check counted distinct inputs once per mark. The new check counts every line input and demands a contiguous partition into positive intervals, with one state on all of them. It still checks each position at every gap the reason covers. The [gap check](written.json) returned to the same 158,936 positions on 4,678 main programs. The [SVG check](svg.json) has no outstanding errors.

[Five negative controls](../../tools/interval_controls.py) test the checks on each suitable page. Both must reject a missing section, duplicate section, shifted boundary, changed state and the wrong side of an instruction. They rejected all 21,475 altered [main records](interval-controls.json) and 280 [extra records](rare/interval-controls.json) and accepted the originals. All these tests operate on the exported records. No example program is run.

## What the two readers flagged

Both readers ask whether the sentence on a function sign agrees with the one on its arrow or dot. The new sign gives the callee alone. Both reported 4,496 differences with arrows and 288 with dots. The [37 checks](reader.md) rose from 3,187 findings on 1,112 pages to 7,297 on 2,838. The [49 checks](reader2.md) rose from 3,485 on 1,225 pages to 7,590 on 2,901. With the latter checks, reports of a story continuing after a scope end fell from 642 to 127, repeated sentences rose from 4 to 45, and reports of a wrong reference target rose from 3 to 8. A repeated scope announcement can have different outcomes on two pieces. These counts include all the reports.

My [first comparison of event certainty](before-source-map/event-coverage.json) also expected “may” on the function sign. The [check now](../../tools/event_coverage.py) requires each signed event to have a painted companion carrying its exact witness, including the compiler body, operand, jump, piece and certainty. It requires the action to be qualified there for a possible event. It also checks the name and presence of the token. [All 40,616 certain and 12 possible occurrences](event-coverage.json) had a companion. The [separate spelling check](hover-language.json) found one fault in 326,710 hovers. The sign in `&(*temp().0)[..]` has “the call” for `(*temp().0)`. It should have `*`.

The [same-input comparison](piece-delta.json) checks all 4,706 sources and recounts the raw verdicts from the individual questions. The first column uses the recovered run of the field revision (65m). The earlier 65l run used for the reader comparison had 673 more programs missing from the strict check. The strict check still cannot read `no_crash/type_names_itself`.

| Strict questions | Before | With the new hovers |
|---|---:|---:|
| Confirmed | 404,244 | 312,581 |
| Contradicted | 12,854 | 12,588 |
| Undecided | 2,557 | 2,167 |
| Programs with a contradiction | 2,786 | 2,786 |

Joining strokes changes the number of times the reader asks about a state. Confirmations of states alone went from 154,446 to 69,050. The fall in contradictions does not establish that those disagreements have been resolved. The 842 unread questions are 266 guards, 480 movements of parts and 96 raw pointers.

## Which uses keep the loan

The [eight new reports](before-source-map/new-targets.txt) interrupted the comparison of reference targets. Each time rustc cited a later use of a different holder from the one on the line. I repeated the exact conflicting use. Rustc rejected all eight, five with E0502 and three with E0505. [The second check](../../tools/reader_targets.py) then tries to move each String owner into a fresh binding of the same name. It asks before and after the write and at the remaining uses. The [table](target-copies.tsv) lists which moves rustc rejects, with both uses, either alone and neither. The [responses](target-copies.json.gz) include the statements and spans. All 248 moves agreed with the table of expected refusals. Each of the 124 modified programs was also checked without the move. All 148 [earlier checks](paired.json.gz) still pass.

* In `borrow_end_nll` at L32, with `h` and `o` both in use, moving either `a` or `b` fails. After removing the print of `h`, moving `a` succeeds. Removing the print of `o` instead leaves both moves rejected. Rustc citing `o` on L33 is compatible with `h` still borrowing `a` at L32.
* In `p4_owner_segments_review` on L32, `h.r = &second` itself keeps the old loan of `first` until the write, even with both later prints removed. On L33 either later use alone keeps both loans. Neither does so if both uses are removed.
* In `ref_swap_keeps_borrow`, the assignment to `q` uses `t` on L17. On L18 either reference in the print still prevents moving either owner.

These checks show which loans forbid a move. A copied reference can still point to one particular value when its use keeps several loans live. The one remaining prediction disagreement in the 49 checks concerns `rooms` in `learner__threads_scope_loop_and_count`. The [before and after MIR](environments.json.gz) shows that inserting a mutable borrow changes the closure environment from a shared to a mutable capture.

## Where two equal strokes meet

I compared [the actual endpoints](connections.jsonl.gz) for each body and column. Of 80,370 lines with a hover, 370 pairs of the same kind meet and say the same thing. [The counts](connections.json) distinguish 258 pairs with one equal continuation at a junction, two with several, 48 with a single incoming and outgoing hover, 55 in different ink and seven with different underlying evidence. The other 16,720 lines have no hover and do not count as alternatives here. A further 1,943 pairs join a base line to a branch. A meeting point alone does not tell whether the two belong to the same way through the program.

The [first attempt](before-source-map/arm-flips.txt) to check changes of certainty assumed one explanation per stroke. Two of the 14 lines found by the reader have several. The [recheck](certainty-changes.json) follows the intervals through to the join. All 14 have two distinct routes in the checker. In eight cases one edge in the analysis is absent from the drawing. One line in `rv3_issues__1804_runtime_moved_or_unassigned` is grey while it waits. These differences matter when deciding how much of a stroke the pointer should select.

## Which disputes remain

The [first pass](before-source-map/operation-selector.txt) at checking a destination indexed the list of bullets by an index in the expanded list of evidence. These indices differ when two explanations give the same sentence. The [comparison](../../tools/operation_evidence.py) now verifies membership in the expanded evidence before following the transfer. All [2,718 disputed destinations](operations.json) on 491 programs agreed with the written operation. The [ninth review](review9.json) leaves 5,896 disputed questions on 1,643 programs, down from 5,960 on 1,645. The checks detected all 27,178 deliberately changed answers. The [paired checks](probe-counts.json) retained all 853 state questions and 31 wording questions.

The separate [comparison across columns](neighbours.txt) reports 614 findings on 311 pages. It left 116,997 tooltip fragments unread, including the new function signs. Of the [individual findings](neighbours.jsonl.gz), 493 compare certainty at a borrow end and 47 compare a part with a statement about its parent. This pass uses the previous grammar, so it cannot settle how often the new one agrees.
