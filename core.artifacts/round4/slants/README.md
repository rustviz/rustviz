# Keep the holder reachable beside a long reference bracket

In `edition2024__rv3_1969_00001` the old final slope of `m` ran from (175,1295) to (160,1445). On the last row it was already at (163,1415), just 3 pixels from the centre of `m`. Both hit paths are 7 pixels wide. The browser found only a thin strip where the line could be selected. The bracket now leaves the side rail at (175,1415). Each end reaches the side rail within the adjacent source row. A shorter slant still applies if another lane needs space sooner.

![Holding line and bracket before and after the change](line.png)

## Checks against 03d08abc8

| Measurement | Main | Additional |
|---|---:|---:|
| Programs | 4,706 | 72 |
| Pages with new geometry | 488 | 4 |
| Brackets changed | 728 of 7,373 | 7 of 70 |
| Sections following the visible bracket | 10,926 | 111 |
| Rejected displaced targets | 7,373 | 70 |
| Rejected shortcuts across the bends | 7,373 | 70 |
| Other changes in SVG marks | 1 arrow | 0 |
| Reachable hovers in Chromium | 326,384 | 5,119 |
| Browser findings | 0 | 0 |
| Arrow rule findings in each version | 306 | 28 |

[The new path check](../../tools/bracket_paths.py) walks each group of pointer sections through all four vertices of the painted bracket, regardless of which parts are silent. It requires contiguous ends and tests missing corners and misplaced starts. The [main results](main/bracket-paths.json) include four slopes longer than 30 pixels on three programs with extra display space between source rows. For each of the [remaining pages](rare/bracket-paths.json) every slope that changed was within 30 pixels. All mark records, reasons, claims and source panels were unchanged.

One return arrow in `learner__slices_return_mut_param` moved from the left to the right of `values` on L7. The arrow still leaves its own dot, turns upwards to the caller and clears the bracket. No function sign moved.

![Return to the caller on the left and right of the values column](caller.png)

[Chromium on main](main/wrapper.json) and [additional pages](rare/wrapper.json) reached all targets, including each of the 734 former pieces from the previous change. The earlier thin mark is in the [selected check](selected-browser.json) too. The grammar rejected extra prose on every hover. The 54 page tests, 238 plugin tests and 19 wording tests passed, with three ignored plugin tests.

The independent [arrow](main/arrows.json) [rules](rare/arrows.json) still return failure because the original objections remain. These include 264 main and 15 additional backtracks. Every per-program result, including all 2,109 deliberate changes detected on the 36 applicable programs, was byte-identical between the two builds. The lengths of disputed crossings matched too. The first length run hit a reader argument mismatch. The repeat used the compatible four-field job format. The paint checks accounted for all 48,142 main and 892 additional arrows.

Run `bracket_paths.py BEFORE AFTER REPORT` with two `pages.py --checks` sets. Use `hover_pieces.mjs` in wrapper mode with `RV_JOINED` pointing to the corresponding uncompressed `partition.json` of the [preceding check](../continuous/README.md). The routing comparison uses the archive reader from the [arrow change](../routing13/README.md) on both sets.
