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
