# How much space does the join need?

In [longest](30/longest.rs) line 4 has two calls, the split, two
returns and the join. Measure down from the first call. The six
heights are 0, 28, 50, 86, 108 and 144 pixels. Each call needs 13
above and below for its target. The two returns are on different
columns. Only the gaps at the two ends of the diamond need 36.

**Each slope gets its full run.** When the [artist](../src/steps/page/layout/flow.rs)
places a split, mark the gap below it and one more for each extra
track of slope. Do the same upwards from a join. A row boundary
already allows at least 54. Whole extra tracks stay on the ring's
row. The last 16 pixels of each slope fit in a gap of at least 36,
even when two slopes face each other. In [count](34/eight_values.rs) the
five extra tracks belong to the join alone. There is no upper ring.

**Other gaps on that row have the ordinary minimum.** Take the
union over the bodies sharing the row. Keep the [paired
return](28-fresh.md) rule. Elsewhere the [layout](../src/steps/page/layout.rs)
fits dots, stars, signs, bends and their targets as on a straight
row. The [reader](../src/steps/audit/marks/branch.rs) measures the
outer lanes, recovers the slope heights from the rings and checks
the intermediate tracks. At each pair of neighbouring heights the
[grid check](../src/steps/audit/code.rs) requires clearance and
rejects a gap that could be two pixels smaller. The [tests](../src/steps/audit/tests.rs)
remove either slope or require one between the returns.

**The code remains centred.** For line 4 the join is 72 below its
centre. The next line is 90 below the join, so even the join is
18 nearer its own number. The [nearest-line rule](delivery-proof.md)
and the [order of the arms](41-heights.md) still apply. This
change keeps the same tracks and uses their existing order. A
different ordering might use less room.
