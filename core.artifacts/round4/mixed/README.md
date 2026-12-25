# A single missing field can rule out the whole

In [the nested pattern](../../../rustviz-plugin/tests/or_pattern_nested_let.rs), `t.0` moves in either alternative. The two other fields can each stay behind. The old line said “t.0, t.1.0 or t.1.1 may have moved on L3”. The new line says “t.0 moved on L3, so you can’t use t as a whole.”

| Before | After |
| --- | --- |
| ![The tuple puts the certain field among possible moves](before.png) | ![The tuple names the field moved on both ways](after.png) |

The checker keeps the complete set of reaching moves. To explain a partially unavailable value it asks whether any path to this point can skip the move of each part. One part gone on every path suffices. A move of a containing tuple also takes its field. Moving an enum can change the compiler flags for all variants, including variants that were never present. It does not establish a move of a particular variant's payload.

A first trial treated any move of the parent as sufficient proof. In four programs that let a move of an entire enum in one arm stand for a move of another variant's payload in a different arm. It also changed the pen in `box_rebox_branch_1220`. I discarded that trial. [These controls](../../../rustviz-plugin/tests/rare/mixed_move_lines.rs) include the incompatible variants and their combination with a field that certainly moves.

Where two parts have different sets of source lines the old list of names beside a list of lines could suggest that either field moved on any line. The split below keeps the proof of each part together. Both bullets use the existing sentence for a partial move.

![The first field moved on line 3 and the nested field moved on line 5 or 7](causes.png)

The state still points to the declaration. The [box example](box.png) shows the same part lost through two different moves. For comparison, the [array](array-old.png) and [struct](fields-old.png) formerly listed two unrelated lines together.

| Array with `tail @ ..` | Struct with a `Some` field |
| --- | --- |
| ![The first element and the remaining slice have different rows](array.png) | ![A string and an optional payload move in different statements](fields.png) |

## Independent evidence

The [main comparison](main.losses.json.gz) and [additional comparison](rare.losses.json.gz) pair individual intervals, even where identical neighboring claims became one continuous hover. Starting at the interval’s exact incoming edges, they trace each newly printed part back through every checked predecessor to the compiler move. They require each of its rows to agree and reject a path that reaches a new assignment or the start of the function without a move. A move of `tail @ ..` needs both of the compiler's individual element records.

| Observation | Main | Additional |
| --- | ---: | ---: |
| Drawn | 4,706 | 72 |
| Pages with visible changes | 48 | 1 |
| Intervals becoming definite | 86 | 0 |
| Intervals separating previously grouped causes | 145 | 4 |
| Parts checked | 389 | 8 |
| Move records checked, counting each use in the proof | 452 | 8 |
| Previously separate hovers joined | 6 into 3 | 0 |
| Unchanged painted segments on changed pages | 5,369 | 353 |
| Earlier pointer positions reached | 140 / 140 | 2 / 2 |
| All Chromium hovers on changed pages reached | 7,461 / 7,461 | 616 / 616 |

The original `pages.py` count of strokes with other than one claim rose from 16,720 to 16,807 and from 406 to 408. The silent expression counts stayed at 16,720 and 406. The increase is 87 and 2 hovers with several separately checked field claims. The earlier pointer check required one sentence on every former target and flagged all 87 in its main run. It still requires exactly one by default. For a group with several proven causes, it now requires each bullet's exact text and order at each earlier pointer position. The internal drawing check compares the number of sentences, the fields, the certainty and the rows with the compiler state.

The cross-column reader reported 645 findings on 322 main programs before and 598 on 299 afterwards. All 47 removed findings were disagreements about partial moves. Its 13 findings on 6 additional programs stayed unchanged. It could not parse 116,996 main and 1,833 additional fragments either time. Those fragments are outside that comparison.

In [144 generated programs](controls.json.gz) the checker and rustc agreed on the 96 certain, 18 possible and 6 restored tuple cases and on 24 variant controls. The controls include reversed arms, subsumed moves, captures and different row layouts. Rustc accepted 1,344 of 2,640 compilations and reported E0382 on the inserted use in 1,296. [Another 26 copies](copies.json) test individual fields of a captured value, a struct and three positions of an array. They gave 14 acceptances and 12 E0382 rejections. Every copy was compiled to metadata only.

The [extended set](extended.json) includes the new test program. Chromium reached all [5,256 hovers](83e-extra.browser.json) on its 73 pages and all [8,532](83e-probes.browser.json) in the 144 controls. The worktree passed 241 plugin tests, 55 page tests and 19 wording tests. Three existing tests were ignored. The drawing tests still caught all [7,196 drawing changes](drawing.txt) and [1,118 route changes](drawing_routes.txt).

## Repeating the checks

Use two `pages.py --checks` directories for the same inputs and compiler. For each set, run [mixed_losses.py](../../tools/mixed_losses.py) with the old directory, new directory and a gzip report path. Next run [mixed_targets.py](../../tools/mixed_targets.py) with the same three arguments followed by a sample directory and a target JSON path. Give [hover_pieces.mjs](../../tools/hover_pieces.mjs) that path in `RV_JOINED` and the sample directory as its pages.

Run [mixed_probes.py](../../tools/mixed_probes.py) with an empty source directory. Draw that suite with checks and run the script again with a results directory followed by the resulting pages archive directory. Run [mixed_examples.py](../../tools/mixed_examples.py) from the worktree with a results directory. The compiler and viewer checks have different purposes. The compiler checks use inserted references. Chromium confirms what can be read at the actual stroke.
