# Trying the supplied arrow router

**Keep the layout change separate for now.** On the 4,706 written examples and the 90 extra checks it preserves the markings. On the four generators 21 valid programs ran out of time and other dense drawings lost arrows. The [status for every group](generated-status.json) records the failures separately from the 14 programs that also failed to compile when rustc was asked directly.

I applied routing-12 to 2fdbdf5d and tested it before the new text. The exact experimental patch is in `RUNDIR/67/67g.patch`. It includes a change to try placing a blocked arrow first before searching combinations of all possible bends. It also spaces the directions of arrows that start together, where four or more leave one dot on the same row. The new tests check both orientations, a fork, a raised function sign, room for more rows and a second pass after the coordinates have settled.

The first supplied layout exceeded 60 CPU seconds on the example with seven loans in one variable. A separate copy with timing showed 104 seconds on one placement pass, with one of those arrows missing. A first revision drew all seven but omitted three of eight movements from the same array in `rare/nested_guard_bindings`. The next revision reserves space in both directions. In 67g all 43 tests of the page library and 210 active tests of the plugin passed. Three plugin tests were ignored.

## What stayed the same

[The comparison](../../tools/route_compare.py) checks the claims, the complete raw checks, every label on both SVGs, and the multiplicity of the elements. Geometry can differ. It reads archived output, independently of the checks for collisions.

| Inputs | Pages | Mark entries | Changes other than geometry |
|---|---:|---:|---:|
| [Written](all-labels.json) | 4,706 | 528,488 | 0 |
| [Rare](rare-labels.json) | 66 | 6,009 | 0 |
| [Pairs](pairs-labels.json) | 24 | 1,310 | 0 |

On the written set, 238 drawings grew taller and 23 became shorter. Total height grew by 0.28443%. The 48,142 arrows have 522 curved hops over dots, up from 259. There are 270 code panels with changed spacing. [Page by page](all-labels.json.gz) includes every comparison.

## What the rules found

I used the repository's own [page reader and arrow rules](../../tools/router/rules.rs) on the files, preserving the earlier 17 samples for the distance to a vertical or branching line as well as checking at finer intervals. The [old](before.json) and [new](all-arrows.json) counts include both. The [runner](../../tools/router/check.py) exits with an error if any objection remains, including the accepted reversals. It caught all 1,918 deliberate changes to 36 new pages. I ran the planted changes on the new drawings. Planting a sign only half a pixel away on one of the old pages changed nothing because it was already there.

| Finding | Before | After |
|---|---:|---:|
| Arrow through a dot | 6 | 0 |
| Arrow over a sign | 17 | 0 |
| Arrow along a line | 79 | 22 |
| Steep angle at dot | 666 | 0 |
| Shared shaft | 10 | 0 |
| Shafts too close | 181 | 0 |
| Heads overlap | 128 | 0 |
| Arrow too close to a mark | 105 | 0 |
| Bend on another shaft | 379 | 0 |
| Arrow over another head | 2,101 | 0 |
| Arrow reverses direction | 139 | 263 |
| Short last or first leg | 6,927 | 0 |
| Exit tick in the way | 4 | 0 |
| Covered sign | 1,962 | 0 |

The remaining 22 line findings cover 18 programs. On a long shaft the old sample spacing can exceed the 14 px threshold. I [clipped the actual segments](../../tools/router/lengths.py) to a 3.5 px band including the round ends. All the reported pairs cross at 25.6° or more. [One](lengths.json) stays within that band for more than 14 px, the crossing of `password` in `learner/match_guard_then_break_moves` at 27.37° for 15.22 px. None meets the supplied test's additional parallelism condition. I retained all 22 in the raw count. There are also [ten reversals on the rare set](rare-arrows.json). [The paired programs](pairs-arrows.json) have no arrow findings.

## Looking at the result

The left or upper example is 64h and the other is 67g. The three outer paths on the right of the first example use the space beyond the source to leave a readable gap on the way back to their respective targets.

![Seven releases from the same reference](loans.png)

[Branching paths](legs.png), [aggregate operands](agg.png), [large tuple](tuple.png) and [field movement](parts.png) show other cases at their drawn coordinates. The field picture predates the changes to the top and bottom dots.

## Comparing the four generated sets

I rebuilt 2fdbdf5d and drew all 4,524 sources again alongside 67g. The 14 compiler errors in both sets had identical diagnostics. The earlier layout drew all 4,510 valid inputs. Of the 4,489 drawn by both, **302 lost content** with the proposed change. In all, 428 arrows and 69 function signs disappeared. There were no additions. The 21 timeouts are separate from those counts.

[The comparison](../../tools/router/compare_inputs.py) checks the sources and diagnostics first, then counts each occurrence of each mark. It exits unsuccessfully on these differences and lists the [affected programs and missing marks](generated.json). For example, in `c0019_pair_owned_if_let_same_variant` the mutable borrow ending at `arr_s` on line 8 loses its arrow from `sl`. The 130 [follow-up pages](followups.json) have 721 arrows and eight reversals.

The [eight movements from one place](alternatives.png) make the cost of the new arrangement visible. Paths avoid each other at the dot, but the long returns around it make the directions hard to follow.
