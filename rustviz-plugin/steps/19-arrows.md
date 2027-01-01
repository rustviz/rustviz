# Which call gets the result?

Read [groceries](19/between_calls.rs) without a hover. In
`take(String::from("x"))` the String goes from one call to the
other. On the next call the arrow carrying the eggs and the
dashed reservation both point to `push`. Its arrow back has
another ƒ. On line 22 the shaft from `position` is thin and
solid. The pair of coordinates can be copied. On line 37 the
same function has a sign alone. Nobody keeps the pair.

## A to C · One edge of the existing history

Work in a single body. Let `p` be the index of a successful call
with a whole result and let operand `j` of call `q` be `From(p)`.
Draw an arrow from `p` to `q` on the row of **p**. Follow the
[result convention](13-wholes.md) for String and the other whole
values, even when Copy. Use the transfer mode of the result.
The form of the receiver and the loans held at either call
cannot turn this edge into a borrow. Scalar results passed
directly on still have no mark.

The argument induction in [delivery](delivery-proof.md) gives
`p < q` and at most one such pair `(q,j)`. In particular, a later
argument can replace an input to p but cannot replace the value
already supplied. The [writer](../src/steps/page/describe.rs)
follows the destination of p. The [reader](../src/steps/audit/contract.rs)
starts at q and charges the supplier of j once. Both link the two
call sites in transfer order. Spelling, numerical equality and
common source rows are immaterial. On lines 26–28 both results
of `keep` wait for the operation on line 27. The two names are
on different lines. At two equal spellings on the *same* line
the occurrences are still distinct.

An unused result with no drop gets its own sign. An abandoned
String goes to a temporary with a closing triangle. A value
supplied to a [construction](14-construction.md) has the diamond
as its destination. These dispositions are disjoint from the
premise above. No admission, event, loan end or permission changes.

## D · Meeting at a sign

Place the transfers in order. A meeting needs consecutive **event**
indices on the same drawing row. A statement break, block close or
loan end at their cut forbids it. Keep construction payments and
release marks separate, including a transfer that also closes a
loan. These tests use the full history even for an
[excerpt](15-excerpts.md). An arrow between calls keeps its whole
component, including both call occurrences. Removing an unrelated
component cannot create adjacency or free an occupied side.

The [placement](../src/steps/page/layout/calls.rs) starts with
one transfer. A column input into a call, or a result sent from
one call to another, leaves its receiving sign available. Extend
the run at that sign only.

1. If the next arrow carries this call's result to another,
   the new sign takes over as the available end.
2. If it brings a second call's result into the same call, the
   two arguments occupy both sides of the receiving sign. Stop.
3. If the run consists solely of arrows between calls, it may
   meet the final call's result arrow to a column or the caller.
   End the run here. Place the preceding signs to its right.

**Which argument is which?** In [different_widths](19/call_order.rs)
the String moves and the pair is copied. On line 10 the thick
shaft must be on the left and on line 11 it must be on the
right. In each case the first supplier is to the left of the
receiving sign and the second to the right. Extend this order
back through the calls supplying the first argument, as on
line 12. In other words, traverse this entire free run from the
left. Only the last arrow points against the traversal.

A variable already identifies an operand by its column. As in
every column input, the call is to the left of that column.
On line 16 the first input leaves s and the second arrives from
the opposite side. On line 17 the second leaves t. The earlier
pair has its own sign for pin. On line 21 follow the path from
s through keep. In these cases the column fixes the side. All
runs other than the free two-input case above still extend left.

Otherwise start afresh. Thus inside a run at most one transfer
touches a column or the caller and it is at an end. No run has
to fit between two fixed positions. All other meetings identify
just the common function sign. They never collapse two transfers,
their dates or their captions. In [forward](5/forward.rs) the
assignment on line 7 and even the unmarked `num` on line 21
prevent the earlier input from joining its result. At the two
[scope exits](8/operands.rs) on lines 35 and 39 the inner and
outer `pass` respectively need two signs.

**Room.** Extend an existing arm outwards by 44 units for each
additional sign. Each step leaves 24 between two hit targets of
radius 10. Take the largest required extension separately on each
side of a column. A run without a column goes into fresh space at
the right, allowing for the turn to the caller if any. The
horizontal interiors are disjoint by monotonicity of the sign
positions even when the last arrow points against the others. Their union
including the common endpoints is a single interval. Apply the
ordinary occupied-interval test to this interval as a unit. Only
the ordinary transfer can bring dots. A fresh track therefore
suffices by the [placement argument](delivery-proof.md). Each
step consumes a moment. There are at most two sign occurrences
per arrow before sharing. The same page and body limits apply.

## E and F · Necessity as well as permission

Every owed transfer has its own checked endpoints, event, row,
mode, caption, links, hit shaft, visible shaft and head. Reading
the two ends of a horizontal 24-unit shaft and extending each by
10 recovers the two centres. At a centre require one sign for
the indicated call. Two claims at one centre require the same
call and consecutive event indices. Three cannot fit since two
would use the same side and overlap. A spare sign must pay an
independently owed unused result. All such results must be paid.

The [reader](../src/steps/audit/tracks/calls.rs) has no runs or
arm reservations. Require direct call suppliers in argument order
to be increasing in both event number and source position. The
arguments are disjoint source expressions evaluated from left to
right. A nested call inside an argument is dealt with under its
own consumer. Comparing names, widths or colours cannot establish
this order.

Inspect the measured arrows in event order. A column input offers
its target. A preceding arrow between calls offers its target
unless it already brought a second input. Apply the cut and
incidence tests to this predecessor. If it offers the matching
call, require the meeting. Otherwise start afresh. Determine
exhaustion by the identities of the receivers, independently of
which side the arrows come from.

At a continuation require equal direction. At a second input
on a path without a column, compare the two supplier centres
with the common receiver centre, requiring first supplier,
receiver and second supplier strictly from left to right. With a column input require the ordinary leftward
path and the second input from the other side. At a path end
with no second input require an ordinary leftward transfer and
any owed meeting with the result to a column or caller. With
neither attachment the least coordinate must clear the columns.
Separate free groups for the same call on one row also occur
from left to right, since each uses fresh space at the edge.
Reject any meeting left over. This proves both the availability
invariant for the next arrow and the order above.

The dates on the arrows still occur in the global ordering test.
For example, moving an entire detached pair with both signs,
captions and hit areas intact can put a result above one of its
arguments. [Deliberate changes](../src/steps/audit/tests/calls.rs)
test this error and also the converse, separating two correctly
dated arrows that owe a common endpoint.

## At a later path split

The rule is per path. Identify both occurrences and the numbered
operand **on that path**. End a run at every split and join, even
at a common row or spelling. If only one endpoint lies on an arm,
show the complete pair on the supplying path, with the receiving
call's identity and the same path condition. Start the receiving
call's further marks with a fresh sign beyond the cut. A common
prefix may carry a single pair only if every continuation owes
that same delivery. Otherwise keep the alternatives distinct,
including their guards. On projecting any one path, require
exactly one arrow per delivered result and no arrow for an
unselected supplier. No path split is admitted here.
