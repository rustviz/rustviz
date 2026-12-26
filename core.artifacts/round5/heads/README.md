# Keeping arrowheads the same size

Two of the 49,347 heads in [the previous measurement](../arrow-dots/README.md)
were too small. On a straight shaft, clipping the start also changed the
last segment. The router calculated the head direction using the shortened
vector and the original length. This scaled both sides down. `b/head-0.png`
shows the return to `t.0` on line 3, 11.45 pixels wide and 12.17 deep.
`b/guard-0.png` shows the move to `drop`, 9.84 by 10.45.

Checking for ink and a nearby dot missed this. Even the trials that took
away a whole arrow would not detect a smaller triangle. Now the route
measures direction before clipping. The new test fails on the old order
(`pre-scale.log`). `tools/arrow_positions.py` checks both legs, width 12,
depth 12.75 and endpoint distances on the SVG. It rejected two damaged
heads per arrow. All heads and 61,023 dot ends passed in both c and d.
See the previous measurement for the limit on identifying the correct dot.

Restoring size alone (c) left two shafts crossing a function sign on
line 8. A side sign needed room even when all the arrows between columns
fit. Also a second layout pass lost the first request if it succeeded,
since it referred to the old x coordinate. The router now requests room
on the side facing the sign. The layout remembers the gap by column.
Compare the three `guard-0.png` pictures and `space-*.log`. The regression
checks all twelve arrows, sign clearance and ends.

| Pages | Heads | Changed panels | Raw findings b | c | d |
|---|---:|---:|---:|---:|---:|
| Main, 4,706 | 48,204 | 13 | 49,514 | 49,514 | 49,514 |
| Extra, 76 | 959 | 3 | 1,156 | 1,158 | 1,152 |
| Examples, 4 | 184 | 1 | 173 | 173 | 169 |

All 44 rules and 7,200 damage trials were rerun. See `changes.json`
including changes just to coordinates. Comparing by page, rule and mark,
the main list is the same. The extra list lost five and gained one.
A bend in `adjacent_captures` now interferes on `a>x` instead of `b>y`.
Two bends there remain a problem. Four reports of shafts through heads
went away on `paths`. Wider gaps also cost space, up to 90 pixels shift
in `or_pattern_join_review`. The guard page is 30 pixels wider and one
row shorter. The code moved with its arrows.

All 582,151 main, 9,602 extra and 1,255 example marks kept their data.
The reader still reports 142, 12 and 56 findings. The test log has 409
active passes and three ignored, plus a separate repeat of one test.
