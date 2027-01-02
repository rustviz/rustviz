# What must be remembered at a header?

The generator of [121](121-positions.md) found three programs with
few enough arms but too many combinations of *earlier assignments*.
An address or an unhealed loss at a header needs a supplier.
A superseded assignment to the same place can no longer supply it.
Its initialization bit still belongs to rustc's comparisons.

Separate the two questions. For the next visit keep the occupying
receipt or unhealed move at each name, with the full address,
obstruction, outstanding generation and lifetime obligations of
[86](86-while.md). Keep the distinction between an initial and
a returning arrival. Each incoming edge owes its own evidence of
the first loss and the last demand, as before. Changing an earlier
initializer must no longer duplicate a whole body once these
questions have identical answers.

## Checking every initialization bit

On the compiler side consider each named root separately. An
initialization generates a bit at its instruction or successful
call edge. Moves leave these bits alone. StorageDead clears every
bit for that root. Transfer over a path is therefore the union
of the generations made since the last kill and, if there has
been no kill on the path, the incoming set.

Take the union at the header of the sets at all incoming edges,
including the prelude. A bit survives an arbitrary number of
turns exactly when some source of that bit reaches the header
and each later turn keeps that root alive. Once at the header
it may enter any of the represented body paths, irrespective of
the controlling expression. A bit carried through a returning
path brings no new bit back to that header. One union suffices
for a single loop.

At each checked instruction or edge keep both the existing
generation bits of its witnesses and the roots on which some
path from the header has no intervening StorageDead. Add the
header bits on just those roots. Require exact equality of every
initialization bit with EverInitializedPlaces, and of every
missing root with MaybeUninitializedPlaces. Only then project
to the yes or no question for a second assignment.

This does not identify different reference generations, change
the capacity of a drawing, or collapse sequential independent
choices. A static tree can by itself exceed the limit. So can
a genuinely large set of live addresses.
