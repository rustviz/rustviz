# Two dots on the same column

When `pair.a` supplies the next `pair.a` in a struct update, the old
drawing painter looked up both ends by the arrow and column. The second
position displaced the first. That can lose the row, the lane or both.
The graph had already named two precise dots. Both passes now keep the
coordinates of the tail and head separately. No route selection changed
in this step.

The page rules asked if an end was close to **a** dot or sign.
The painting check required visible ink. The operand check in
[departures](../departures/README.md) required the right source and words.
None required each end to touch the dot for **that** operation. Moving
the tail to the receiving dot would still pass those tests.

## What moved

I measured 48,204 main arrows. Of 32 within one column, 29 went to the
same dot, three to another dot. All three of the latter started at the
wrong dot. There were two more on four short examples, out of 37 on
one column. There were none on one column on the 76 extra pages.

* Compare the `base` and `b` browser pictures and their `views` records.
  `actual-0` goes from 74 to 75. `actual-1` and `actual-2` bring the fields
  on 17 and 19 to the store on 20. `pair.a` changes lanes too. The new
  regression in `rustviz-lib/tests/drawing.rs` fails on the old driver
  and passes with both corrections. `seen-0` and `seen-1` span the arms
  of a conditional. `seen-2` still loops at a single dot.
* The two main panels and two example panels changed. All 582,151 main
  marks, 9,602 extra marks and 1,255 example marks kept their reasons,
  words and source highlights. All 408 active library tests passed, three
  ignored. The reader still reported 142 main, 12 extra and 56 example
  findings. All 56 in the examples question a self transfer.
* The archive reader ran the 44 drawing rules, including texts, on the
  two snapshots. The suite is still red. Raw reports went from 49,515
  to 49,514 main, with one fewer `arrow-backtracks`. Counts stayed at
  1,156 extra and 173 example. All 7,200 standard damage trials were
  caught both times. See `arrows.json` and the compressed details.

## How to check

[arrow_positions.py](../../tools/arrow_positions.py) joins each end's
column, body, compiler point and jump to dots in `pages.py --checks` output.
It reads the start of the shaft and the second vertex of the head directly
from the SVG. On main, 239 ends have more than one candidate. The check
requires a unique physical match in the set. It does not prove which of
those candidates the graph intended. There are 59,602 main dot ends.
4,496 main arrows have no variable at either end. Their heads are still
measured. The trials shift positions, attach to a different dot on the same
column when possible, and collapse a side of the triangle.

The first measurement assumed 5.25 pixels at all departures and counted
4,582 differences on main. See `uniform-main.json`. Of these, 4,578 go to
function signs. `arrow_layout.rs` places those shafts exactly 5 pixels from
the dot. The test requires that specific distance for calls. The other
three bad starts are fixed. The last difference is a short head on a
return to `t.0`. Checking width and height found a second short head in
`nested_guard_bindings`. Both are present in both snapshots. The strict
comparison still fails on those two heads and one distance. Reproduce
with `--baseline` for a non-stopping count. Build the archive reader with
`tools/router/build` and run `tools/router/check.py BINARY PAGES DEST drawing`
under a Steve reservation for the raw rule totals.
