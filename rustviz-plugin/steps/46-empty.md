# The vector on the first line

In [basket](46/one_item.rs) `list` starts empty. The first
arm puts an item into it. The other arm prints the item.
Which of the two names could the last line use? Follow the
caller’s arrow for `item` and find the first receipt for `list`.
The two have different beginnings even though both end on
the same brace.

## Rule

Use [45](45-temporary.md). Let a direct initializer of a fresh
binding also be one of the constructions of [14](14-construction.md)
and [15](15-vectors.md) with **no inputs**. In particular this
admits the standard `vec![]` in a declaration before or after a
fork or in a chosen block. As before, the point of construction
must be a direct invocation or an ordinary constructor. A vector
made by repeating a value zero times has inputs. A user macro
returning an empty vector needs its own account of the expansion.

[missing](46/nothing.rs) uses `None`. The absence of inputs
does not imply absence of a destructor. Charge the drop glue of
the whole type. Nor does it imply anything about which test
answer is possible to the checker on an ordinary path. Each
alternative still needs its own history.

## A through C · Single completion

Use the empty prefix of the induction in 14 at each reached
initializer. Nothing in it can hold a local borrow or need a
carrier. It has one result, a closed whole with the copy and
drop classifications checked against the compiler. Its consumer
is the installation into a fresh binding, so the two operations
are adjacent. There is no destruction between them, no close,
no selection, and no line where an inserted statement could
refer to the new name. Grouping and trivia change none of
these facts. The next question in that scope sees the new
receipt. In `which` [the first two declarations](46/which_bag.rs)
each belong to one arm. The one below the choice belongs to
every visit even when its receipt number differs between them.

## D1 · The same visits

The [instruction reader](../src/steps/lowered.rs) visits the
ordinary blocks in a common topological order. The vector
reader of 15 already identifies every expansion, checks the
callee, resolution and user type annotation and requires
successive Live, defining call and Dead for generated storage.
Record the positions of these markers. Use the same argument
as for [formatting](42-print.md). A public invocation must have
a nonempty set of visits and each piece of its private storage
must have exactly that set. Thus all required instructions occur
in their checked order on each relevant visit, and none can
appear on an unrelated leg. This requirement says nothing about
the scope of the public destination.

Charge each location only once. There are two uses of this
account in the proof of placement. A generated call on an
arm is dated by its verified invocation when witnessing entry
to that arm. In `requested` the generated call before the `if`
cannot consume the chosen argument. Its identity comes from
the expansion. Only a written call with the correct operand,
here `accept`, can witness that consumption. Use the same table
for both decisions. In particular a library span, or a guess
from a macro name, supplies neither witness.

For an ordinary constructor check the HIR fields against the
instruction as in 14, on the selected route. On both kinds of
construction replay delivers the result at the producer's site.
By 43 the selected visit needs the operation at this very
expression and then the installation at its declaration. No
operation from another leg, even one assembling an identical
type from no inputs, can pay for it.

## D2, E and F · A single dot

Under the rule above, both tests for mounting the construction
directly on its recipient in 14 succeed. There is no input
obligation and no numbered diamond. The ordinary caption of
a first construction at the variable gives its origin. Keep
the head of the constructor in the identity of the dot and
the destination token in its links. The column begins on
that visit and ends with the ordinary close of the declaring
block. In particular it needs no split at a surrounding choice.
A subsequent move can supply the result of that very choice,
as in [saved](46/which_bag.rs). That move still incurs all
the obligations of 23. This proves the statement even when the
actual vector is dropped on just some arrivals at its closing
brace.
