# 134 · Three arms in one row each

In [the message](134/enum_data.rs) each arm prints a
different thing. The width of a printing operation gives
the two outer legs a long way to go. The three arms still
need only a rise of 16 pixels to divide and 16 to rejoin.

## Rule

Keep the language, histories, answers and words of
[133](133-tested.md). Replace the rule for extra tracks in
[22](22-match.md) and [82](82-spacing.md). Work in each
column that divides or joins. For a binary choice take
zero extra tracks as before. For three or more arms let
`r` be half the full span including nested forks, and `d`
the least separation between the centres of consecutive
arms at this fork.

| Space occupied | Extra tracks |
|---|---|
| `r ≤ d` | 0 |
| `d < r ≤ 3d` | 1 |
| `3d < r ≤ 7d/2` | 2 |

Use the maximum across the columns. The rise `h` is
16 pixels plus 36 for each extra track. A column with
no incoming stroke still contributes to the lower slope.
For every fan with at least three arms, broaden just
the last quarter of each ray measured out from its ring.
Keep the painted ray itself as a target throughout.

## E · Width and separation

Count half lanes in [layout](../src/steps/page/layout/flow.rs).
If the arms have widths `w₁,…,wₙ` in lanes, the radius
counts `Σwᵢ − 1` and the gap at a pair counts `wᵢ + wᵢ₊₁`.
Induct on the strips. A leaf takes its centre. Successive
forks use their widest allocation, attaining both extremes
at that widest fork. Parallel strips concatenate and take
the centre of each strip as its axis. Thus the count has
the asserted meaning even at an asymmetric nested choice.
The simultaneous width is at most eight. Each pitch is
even and at least 66 pixels, so `r ≤ 7d/2` and `d ≥ 66`.
Increasing a pitch to fit a call preserves the ratio.

Use the target calculation of 22. Write `u,v` for the
horizontal displacements of a pair of knees. For a
nonpositive dot product the integer lower bound for the
distance from a knee to the other ray is at least `h`.
Otherwise use `|u−v| ≥ d` and `|v| ≤ r`. Even after rounding
the divisor up by one pixel and dividing down, the lower
bound is at least

    floor(h / (sqrt((r/d)² + (h/66)²) + 1/66)).

In order down the table these bounds are 15, 16 and 23.
Throughout the strip the distance on the ideal ray is
at least three quarters of this bound, strictly more
than 11. The [SVG writer](../src/steps/page/svg/mod.rs)
uses an exact integer rise and rounds its horizontal
coordinate to the nearest pixel. This leaves room for
the half pixel, the 6½ pixel radius and four pixels of
neighbouring ink, as in 22. A half-length strip on the
short middle ray would fail. The old binary argument
and its longer target still apply.

## F · Reading a fan

The [page reader](../src/steps/audit/marks/branch.rs)
measures actual abscissas, including all nested extrema
and every direct child's knee. It requires centring, source
order and separation, then computes the number of tracks
from these measurements. Obligations for those tracks,
their exclusion of intervening marks and the two end gaps
are unchanged. In [count](34/eight_values.rs) there are
now two extra tracks above the lower ring. As before, no
track is owed at the absent upper ring.

Independently the [target check](../src/steps/audit/marks/branch/lane.rs)
still requires the clearance inequality against every
other measured leg on both sides of the fork. Matching
the height and direction alone cannot pass this check.
The proof of order and the interpretation of an overlap
of the actual painted strokes in 22 and 41 therefore
continue to apply. A to D do not depend on the slope.
