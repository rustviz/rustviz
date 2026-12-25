# The short branch has the same hover as the line it joins

In `break_loop_keeps_loan` the blue branch from `names` enters the next line between two rows. Moving the pointer to the ring now shows “names owns a Vec.” The same point on the earlier drawing gave no answer. The ring is a test annotation. Both pictures are crops from Chromium.

| Before | After |
| --- | --- |
| ![No tooltip on the joining stroke](branch-0-old.png) | ![The pointer finds names](branch-0-new.png) |
| ![No tooltip at the grid branch](branch-1-old.png) | ![The pointer finds grid](branch-1-new.png) |
| ![No tooltip at the t branch](branch-2-old.png) | ![The pointer finds t](branch-2-new.png) |

The seven-pixel transparent path used to go only down the main stroke. It now follows each leg from the point of contact to the other arm and back. The whole group still owns one hover. The browser test asks for a point on the middle half of each leg, reachable across at least three pixels in each direction. Testing the whole group alone used to miss the problem.

| Sample | Interactive lines | Visible segments | Missing segments before | Reachable middles before | Reachable after | Pages changed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Main](main-before.json) | 80,005 | 179,276 | 69 | 24 | 69 | 49 / 4,706 |
| [Additional](rare-before.json) | 1,239 | 2,189 | 8 | 1 | 8 | 2 / 72 |
| [Selected, with overlap](selected-before.json) | 19,275 | 41,872 | 19 | 3 | 19 | 11 / 616 |

The [main drawing](main-after.json), [additional drawings](rare-after.json) and [selected drawings](selected-after.json) have no missing length and no length outside the visible lines. The comparison required byte-identical timelines after removing only transparent seven-pixel target polylines. The code panel, compiler records, marks and claims were compared in full too. On the main pages the old target missed 36 middles completely, and nine were too narrow. [Before](main-hit-before.json) and [after](main-hit-after.json) include each browser result. [Coordinates](images.json) give three individual comparisons.

All 326,384 [main](main-browser.json) and 5,119 [additional](rare-browser.json) hovers passed in Chromium. This includes separate checks of 732 earlier pieces of lines that have since been joined. The new unit test checks three incoming legs, two heights and a change of pen. All 55 page, 238 active plugin and 19 words unit tests passed, with three existing ignores. Both debug and release builds completed.

The [drawing and route rules](rules.tsv) differ only on those 69 and eight pointer reports. The [trials](totals.json) include deliberately trimming the branch eight times and cutting across a corner 76 times. All 7,196 drawing and 1,118 route changes were caught. A second run of the drawing suite including coincident endpoints gave identical evidence. Both full readers still exit with findings.

The [main](main-silent.json) and [additional](rare-silent.json) audits matched **every** remaining pointer report, 16,720 and 406 respectively, to an element marked as noninteractive. Each has the exact interval and MIR point of a silent stroke inside an expression, with no statement gap or insertion point across that stretch. All have no claim and no pointer path. The raw counts still include them. The text check also reports 1,360 headers and five brackets on the main set and 29 headers on the additional set.

## Repeat the checks

Use `pages.py --checks` for both versions on the same source paths. Run [inlet_targets.py](../../tools/inlet_targets.py) with the earlier archive and a report filename. The command writes its report before failing on uncovered ink. With the later archive as the third argument it also compares the two versions. For [hover_pieces.mjs](../../tools/hover_pieces.mjs) set `RV_JOINED` to the earlier report and use the filename filter or select the files named in its `targets`. For the [silent stroke check](../../tools/silent_positions.py) pass the later archive, its full drawing reader `arrows.json.gz` and an output filename. The [reader instructions](../page-checks/README.md) explain how to repeat that run.
