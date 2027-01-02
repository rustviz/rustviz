# Two forks on one line

In [two](41/two_forks.rs), `x` shows the outer choice. Each of the
two inner choices is drawn in the same unlabelled column. The
[rule of 34](34-joins.md) uses that column only where needed.
There is no outer fork in it. In particular there are no outer
slopes to lead the eye to one inner fork or the other.

Take the four ring heights relative to the first. With the
[ordinary gap between forks](82-spacing.md) they are 0, 36, 58
and 94. Put the first join at 72 and the second split at 36,
taking along their slants and the ends of their verticals.
The first fork would go from 0 to 72. The second would go from
36 to 94. The coincident verticals from 52 to 56 would promise
two different answers at one place. Yet each projection onto a
complete visit sees its rings in order. An exchange of the two
whole forks would avoid even the coincidence, while losing their
identification on paper.

## Order between visits

Keep [40](40-key.md), including the rule per function and all
obligations. Add this requirement to D2 and F. At a given choice
read the occupied tracks **above its lower ring** from top to
bottom. If the support of the track lies entirely in one arm,
record the pair of its source row and the index of that arm.
Otherwise record nothing. The pairs must be nondecreasing in
lexicographic order. Apply this also to a choice that has only
a lower ring.

The row comes first for a reason. In [lesson](26/on_skip.rs)
the release on the implicit skip is due on the row of the test,
line 5. The call on the first arm is on line 6. Putting every
effect of the first arm above every effect of the second
would misdate one of them.

A support is nonempty and the arm sets at a choice are disjoint,
so the index, if any, is unique. Use the [measured tracks](../src/steps/audit/marks/branch.rs)
of dots, transfers, signs, rings and the intermediate tracks
reserved by long slopes. Several effects can belong to one track
only with the same support. A destruction subset on a dot gives
no new height. Neither does an end of a vertical cut out for an
insertion answer. Such an interval already has to fit between
its two stops.

## Why it suffices

Two tracks with a visit in common are ordered on that visit
by the [event and boundary check](../src/steps/audit/tracks.rs),
with the previously allowed alignments. Reserved intermediate
tracks belong exclusively to their slope interval. For two
occurrences in separate arms take the first enclosing choice at
which they differ. On each incident visit each occurrence in an
arm precedes this choice's lower ring. Its support lies in that
arm. On the same row the new test orders the tracks strictly,
since different supports cannot share a track. On different rows
the dates of the effects already determine the order. In
particular a nested fork is wholly inside an actual arm body,
from the row of its test through the row of its closing brace.
The first body ends no later than the next body begins. Thus
the last track of one nested fork precedes the first of the next.
An implicit skip contains no nested fork. A
slope and its vertical fit inside their fork. Thus two separate
uses of the unlabelled column cannot run over each other or trade
places. Within a single split the [disjoint strips of 21](21-if.md)
still apply.

Conversely, the [artist](../src/steps/page/layout/flow.rs)
allocates tracks within each row in source order. No earlier unrelated
occurrence can acquire just one arm's support. An enclosing
occurrence visits every arm, an occurrence on an incompatible
way misses them all, and successive choices form a product.
A common destruction with a narrower payment subset still has
the support of its dot. The two possible tips of a single
[return](28-fresh.md) can have narrow support again **below**
the lower ring, which explains the cutoff. Thus the new test
accepts the artist's order. There are at most 126 arm sets to
inspect per track, since the expanded tree has at most 64 leaves
and each split adds at least one.

A–C, D1 and E are unchanged. The [test](../src/steps/audit/tests.rs)
moves the painted parts and their pointer targets in the serialized
panel, keeping each projection, row, support and group size intact.
It tries both exchanges.
