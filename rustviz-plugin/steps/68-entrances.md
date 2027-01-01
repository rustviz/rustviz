# When the read is the switch

In [praise](68/entrances.rs) the load through `grade` is
the last use of that reference. It occurs on both visits.
The use of `who` in the first arm keeps the borrow of
`name` through the test. On the second visit the need for
`who` ceases on entry to the other arm. In the drawing the
end at the test is common. The end at the entrance belongs
only to the second arm. Reversing the two declarations in
`other_order` must preserve this distinction.

This is a correction to D1 of [67](67-carriers.md). The
class and the answers do not change.

## Projecting a set of losses

On the compiler graph the test can read through the pointer
in the operand of `SwitchInt` itself. On the edge to the
second arm **both issues leave the set together**. There is
no order between these removals in the set equation. The
history does have two ordered positions. Its test operation
precedes its entrance. An enumeration of the set by generation
can put either end first. Enumerating the entrance ends
in groups of adjacent entries is insufficient. For instance,
in `two_players` the load separates two entrance ends in
generation order.

Preserve the incoming and outgoing set comparisons and the
exact instruction transitions for every issue. In
[the derivation of ends](../src/steps/replay/loans.rs),
first recover the reason for **each** loss. A use must have
its matched operation at that instruction. A departure must
have the witness at a switch of a continuation through another
arm, and loss of that demand on this edge. In particular a last
load with no departing demand has to cite the operand of this
very switch. A wrong reason still fails this check.

Index a use by the instruction of its operation and an
entrance by the selecting switch. The latter also covers
a loss on the real edge of an [empty candidate](../src/steps/replay/control.rs).
That intervening block has no statement and only a `FalseEdge`
terminator. No visible operation, installation or use separates
the two edges. Thus an actual transition has one such index,
and indices occur in nondecreasing order along the word.
Check this order. Within each equal index only, order the
losses by visible position, using the issue number for ties.

To see that this recovers exactly the sequence required by A,
consider the block of losses with any one index. The two
readings agree on its members by generation, continuous demand,
and the transition comparisons of D1. Each member has the
position just derived. No two share the same issue number,
since a removal is final on a word. The key therefore defines
a unique sequence on the block. Earlier blocks cannot contain
later operations, by the instruction correspondence. The
public order between departures and the preceding test is now
independent of the enumeration of the raw set. No comparison
of the two ordered histories or of the page is relaxed.

[Tests](entrances.rs) check the two declaration orders,
multiple loans ending in each position, a reborrow and an
`if let`. In the first two programs the tests demand the same
raw edge for the two losses and the two distinct public
positions. They also require all five finished drawings.
