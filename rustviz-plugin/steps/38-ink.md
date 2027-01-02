# Which row supports the line under a join?

Compare `joined` and `assigned` in [after_the_ring](38/after_the_ring.rs).
On line 8 both arms have supplied `price`. It comes into scope at
the semicolon. On line 18 there was an earlier declaration.
This time the dot after the join installs a value in a known
place. In each case the copy into `next` forces a further track.
Above the very next row a read of `price` works. How far up the
page can this observation justify full ink?

Use the [domain of 36](36-with-19.md) and the
[order of 37](37-order.md). Keep A–C, including the statement
breaks, the loan ends and the first conflicting access on each
visit. We specify D1 and D2 on ordinary columns, on legs and at
their junctions together. This includes the [straight rule](delivery-proof.md)
of 15 and its application to [stores](18-dereference.md).

## Stops

Follow a named column in source order on a visit. Stop at its
dots, its rings and the exact track of each change on it that
has a mark elsewhere. Examples of the last case are the end
of a joint borrow at the last input of a call and the loss of
a referent at an assignment. The triangle on `p` in
[through](36/which_write.rs) stops `old` even though there is
no dot of `old` there. Stop at that height on both sides of
the change. A split lets several lines leave a stop. A join
lets several arrive.

There can also be a change of name with no assigned track.
Where an earlier declaration is hidden or restored, take the
first and last tracks of the row as stops, including a loss
and restoration on one row. The [source rule](../src/steps/written/branches.rs)
excludes overlapping uses of one spelling on branches.
One case applies everywhere. If the column has already begun
above the final row of its declaration, take both edges of
that row. Before the first edge a named stroke has the scope
explanation. With a first receipt on the final row itself
and none earlier, the name starts at its own mark and the
ordinary settlement test applies.

This test for an earlier start is existential over the column.
The name is selected by the end of one written declaration.
There is no separate semicolon per delivery. In `together`
only the left arm has an earlier receipt. The right one
starts on line 25. The two arrivals already share one column
under the ring. Whichever way is followed, going back from
line 26 to the ring would pass the end of that declaration.
The last edge must still be there. Taking stops independently
on the two visits and forgetting them at the join would lose
this fact.

## Ink

Between successive stops on rows `a` and `b` consider exactly
rows `a + 1` through `b`. Assign the first its piece from the
upper stop to its own last track, then proceed in order,
clipping at the lower stop. Use [the test of 35](35-with-16.md)
for each candidate. On every visit carried here the changes
pictured must have taken effect at entry to the row, and the
row must be free of tokens belonging solely to an alternative
disjoint from those visits. Use full ink exactly with that
witness. If `a = b` there is none. An insertion answer has its
own checked interval and priority. Removing its interval cuts
the ink but introduces no stop. Scope explanations take priority
over ordinary connections. The slants, bare control lines and
grey result lines have their previous meanings.

On line 8 the lower ring and the last track of that row are
successive stops. The double line between them must be pale.
On line 18 the semicolon makes no change of name. Here the
next stop after the installation is on line 19, so this part
of the double line has full ink. Below both statements one
gets the same positive answer. Compare also the pale dashes
in `arm` and `plain`. Between `next` and the assignment no
row starts. In both functions inserting a read there gives
E0381. The same read after the assignment works.

## Construction and inverse

The [writer](../src/steps/page/layout.rs) records an early start
from the row of any incident dot. The [reader](../src/steps/audit/marks/branch/lane.rs)
works from the earliest start of a measured vertical, before
cutting at answers. These tests agree. On each visit with the
binding, its first dot opens it and its last closes it. No
incoming vertical or slant precedes that first dot. Even if
several surrounding joins are pending at birth, the first
edge from the dot to the next stop has positive length by
the separation of tracks and the reserved space for slopes.
Take the minimum over the arrivals. On an unsplit column
the first measured dot gives the same test directly.

Let `L(r)` be the ordinate of the last track of row `r`.
For a piece starting at `y` between the two stops, the next
candidate is the first row `r > a` with `L(r) > y`, up to `b`.
The [layout](../src/steps/page/layout/flow.rs) probes the union
of delayed ranges and disjoint arm rows at `max(y, L(a))`.
Each range of rows `i + 1` through `j` becomes the half-open
interval from `L(i)` to `L(j)`. Its membership is exactly the
test on that candidate. With the two edges of a pending
declaration inserted, any part between them has lower stop
at most `L(a)`, even if a ring falls strictly between the
edges. After the last edge use that edge as the new lower
bound on the probe.

The [inverse](../src/steps/audit/marks/connections.rs) puts
the two edges among the measured stops and walks the row
starts directly. A slant removes part of the vertical.
Its reserved tracks lie in the stack of the ring. At an
upper knee, looking back 16 units recovers that stack, even
with extra tracks for a wide `match`. At an ordinary start
the preceding stack is at least 36 units away. The lower
knee itself lies after the preceding stack and no lower
than the last track of its own row on the page. Thus the
reader recovers both row numbers without guessing how
many tracks an arm required. The clipped pieces agree,
including those ending in the middle of a stack.

Both constructions group equal consecutive results up to
the next mandatory cut. The reader consumes exactly one
stroke per piece with the required coordinates, support,
shape, emphasis and hover, and rejects any excess. This
proves the two directions for the extra cuts.

## E and F · What a cut tells the reader

Take the retained components of [35](35-with-16.md) before
computing the first and last tracks. Omitting an unrelated
transfer can reduce the stack to one track. The two stops
then coincide. An omission cannot remove the first receipt
on one arm and keep its continuation. Both belong to the
same declaration, and a column with a join is required.
A change on another column similarly has an incidence
with the column it affects. Thus no surviving explanation
needs a stop on a deleted mark. Both computations use
the stacks of the resulting excerpt.

A change of emphasis within one shape can now be read
without postulating a second action. Read the dot or ring,
the words of any unfinished declaration and the ending
semicolon. For a loss follow the reference to the change
on the other column. Below a ring use the joined state.
A pale continuation offers no permission. At an insertion
interval the full shape and its answer are still required.
Two adjacent pale pieces with the same shape and the same
arm have one reading throughout. Even if their boundary
is invisible on paper it carries no event and changes
no answer. In the panel the row stack and the declaration
determine that cut, and each leg hover still identifies
its own arm. Under the [reading conditions of 35](35-with-16.md)
this recovers exactly the same claims about events and
breaks. The [controls](page/stops.rs) and
[changed panels](../src/steps/audit/tests.rs) test both
directions of the distinction under the ring.
