# What survives the test

[85](85-while-visits.md) stopped the two existing walks at a loop
header. Keep the cut. Remove the assumption that a slot coming back
has only a single possible definition, and the assumption that the
last demand on this visit has to be on the page below this operation.

## A · What can come round together

Split control before each test. Between two cuts retain the ordinary
complete tree of alternatives, including its real choice edges.
The entry tree of a function pays its parameters. A suspension pays
no close, no extra use and no receipt. On each continuation pay
exactly the suffix since the most recent suspension. Lexical death
inside the body still precedes suspension. Definitions in storage
that has died do not supply the next iteration. A test is an
ordinary evaluated operand. Its false edge includes the surrounding
continuation and its true edge includes the body.

Keep the **whole** arriving record. A live slot carries a receipt or
unrepaired loss, and the earlier installations still relevant in its
storage lifetime. Keep the actual owner of each pointer and the
equality of handles. Keep first invalidations even when a reference
has become unusable. A demand on the lifetime of an object can
outlast the pointer that passed its address along. Track it apart
from the incoming address. Include all the pending operands, roles
and destinations of suspended expressions. A receipt is a date on
one walk. A written site identifies the kind of operation. Even on
a single walk the site alone cannot distinguish two generations.

End a search only when the existing representative can replace the
new input under all these tests. Installations and reads are
deterministic once an edge is given. Copying a pointer transfers its
actual object. A fresh installation at a repeated site still
introduces a new input identity. Substitution along the edge sends
each retained role to its actual supplier. Marking a producer and
following the mark through the substitution distinguishes a transfer
from a fresh occupant. Remove dead roles. A cycle has no unbounded
stack of open scopes at a fixed syntactic cut. The same bound on live
slots, private operands and static issues holds after any number of
iterations. Sets of site marks and equality of the bounded handles
are finite. Compare the entire record up to renaming. A coarser
partition needs proof of identical future observations along each
labelled edge, including for the edit questions.

For example, start p, q, r at &a, &b, &c. The body

```rust
read(p);
p = q;
q = r;
r = &d;
```

presents a, b, c, then d to the call. Choosing a fixed number of
iterations would lose a supplier by adding one more pointer.

## B and C · Demand around a cycle

Compute demand on the full graph. A local is live before an
instruction if it is used there or needed on some successor and the
instruction does not define it. Reads of the old input occur before
the store. Take the least solution, starting at real uses. An empty
cycle cannot create a use. Keep the separate closure of outlives
constraints from [68](68-receipts.md). Once an issue reaches a
restriction on a base and another on the object, replacing the
pointer can end the former while the latter still matters.

For one issuing occurrence on one continuation, require the first
removal of its restriction. Repeating its written issuer is a new
generation even if the region bit is already set. A cycle traversed
with the restriction present need owe no removal on that cycle.
In a tree without back edges this is the old rule. Every prefix
extends to a complete word. Each generating instruction occurs at
most once per word. A hole ends its connected interval. A later
disconnected interval cannot revive the bit. Truncation at a store
or storage death, the entrance and the last use therefore pay the
same release and associated arrows as in 68.

For an insertion, apply the same edit on every encounter with that
written break. Demand flows backwards to each definition. An
unsatisfied input on one checked continuation forbids the edit at
that spelling. Use the compiler's early and primary points, its
region constraints, definitions and loan kills, and all conflicts
in `loan_invalidated_at` for the independent comparison. Include
analysis edges when checking rustc and restrict the drawing to the
ordinary edges. The same source token can be the earlier move and
the later broken use.

## Predictions before widening

Expect the first argument of read in read_in_the_next_iteration
to receive a on its first arrival and b on every later arrival.
A path back to the call keeps b borrowed at the closing brace.
There is no further demand on leaving the test. For the otherwise
similar read_after_the_loop the call comes after the loop. The
holder is required through the skip, and the next body can overwrite
it without reading it. These are distinct reasons. A shared
reference used on every iteration with no reassignment keeps its
object borrowed across the whole body, including on a path back to
its only written use. A local pointer whose final use precedes the
store to its owner should permit that store. The three-pointer
shift above should show four different possible inputs.

## Positions

Take the table and both walks from 75-roles, efd0bd4fd. On this
branch the older ordinary readers still pass their step 68 operands
directly. Dispatch the new readers through the table, and check
parents everywhere. No new HIR parent fields are needed for while.
The expression in its block is a Tail. That expression is the
generated If. Its real operands have the existing Condition and Then
roles. The generated Else must jump to this very Loop. Replacing a
Condition role by Then must prevent publication even if both select
the same value reader and the picture is untouched.
