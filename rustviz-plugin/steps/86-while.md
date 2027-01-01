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
stack of open scopes at a fixed syntactic cut. At a direct test, live slots and static issues are bounded
by the function. Intermediate links which no longer have a role
are omitted as described below. The limits are applied during
expansion, even to records whose chains have yet to stabilise. Compare the entire record up to renaming. A coarser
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

## Two recurrences and one boundary

Count the written leaves by addition at a suspension. For a sequence
with p ways to reach the loop, b through the body and q through the
continuation, there are p + b + q leaves. Before a decision,
contributions multiply only along the continuation that reaches it.
The instruction check counts paths forward, paying arrivals at a
FalseUnwind and beginning one new tree there. The returning visits
of this tree may in turn need several different input records.

Name the uses reachable from the header before each reference's next
definition, and take the least solution. Treat these uses as demand
on the outgoing side of the body and on entry from outside. Attach
demand only to the last definition in storage on that way. An
installation in progress may still consume its old input. At a split
take the union across the other continuations of that very prefix.
An entrance loses the carriers needed only by other arms. In
particular on a failed test either an incoming loan leaves, or its
use after the loop still lies ahead.

Pair a generation with the first loss of its connected restriction.
On a leaf ending at a header record outstanding issues and the
carriers with reachable uses instead of inventing a final operation.
The continuation can then discharge a prefix issue. A published
witness cannot pay for that event in both pieces. Multiple
generations of the same written loan can be alive together. The
compiler has one bit per issuer. Keep generation identities in
the operands and compare sets of *sites* when checking that bit.
For example if p is copied from r just before r is refilled, using p
after the refill can keep the old restriction connected. Moving the
use before the refill can open a hole. The site of the refill alone
cannot answer that question.

## Which records are equal here

In this increment the cut is before a single `while` directly in the
function block. It can be the tail. There is no pending operand there.
The test, both continuations and the statements before it can contain
the calls, blocks, moves, assignments, declarations, borrows, choices
and transfers of the base. Its exclusions still apply. For example a
choice used as an operand of a test has the usual TestChoice notice.
A second header, an outer arm still in progress and an explicit jump
need further records and routing.

Both walks start with the function entry, follow each real edge, and
queue a tree for a new input. A row retains a *witness* prefix for
its incoming receipts. Only the suffix beginning at `first` pays for
events. At the next header compare the following.

* Compare the entry from outside separately from a return. Per
  surviving slot compare empty, occupied with a defining token, or
  moved with a moving token. Keep the installation sites in this
  storage lifetime, including the producing arms. Two stores to
  the same name can set different EverInitializedPlaces bits.
* For a reference keep the literal, parameter or ordered chain
  of issuing and defining tokens. Number the handles on first
  encounter in slot order. Equal handles in two roles must stay
  equal. Keep whether the owner still has the same receipt, and
  which event first prevented a further use. Compare changes
  through a pointer or a mutable call since the last direct write.
* In a chain, an overwritten intermediate pointer with no outstanding
  restriction cannot be accessed again by its former receipt. Keep
  the actual head and ultimate base even then. Group the unpaid
  issues by issuer, with their surviving handles. Include a member
  for those with no handle and distinguish one from several.

The last distinction matters in `keep_the_first_copy`. Rust can
keep the restriction on y while p points to x and r has been
restored from p. A second pass can leave two such restrictions.
Here all occurrences of one named issue still outstanding on this
edge see the same subsequent interval of its static region, and the
same next kill of its base. Within this fragment an intervening
replacement that kills one occurrence has already removed it from
the group. A later fresh occurrence enters separately. Members with
no remaining handle supply no address and cannot acquire one by
copying a surviving handle. Thus at their next loss they contribute
an owner end and the distinction between singular and plural. The
page never promises an exact count. A return arrow needs an actual
holder. At L47 of `keep_two_addresses` the two supports differ.

For each retained role the next operand either uses that input,
copies its address, replaces it by a fresh occurrence, or ends the
role. The same choice edge therefore makes the same substitution
on equal inputs. An answer about a hypothetical edit additionally
requires the searches below. We do not assume that two prefixes
which leave the same addresses ran through the same conflicts.
Keep every incoming edge, and its questions and payments, even
when its destination is shared.

The comparison aims for sufficiency under these assumptions. It
can keep distinct inputs which have identical public answers. `loops/suppliers` supplies the comparison
key to two independently produced histories. The page check also
compares destinations using a different representation in
`audit/contract/basis/visits/links`. It inverts the chains to lists
of (slot, depth) occurrences of each handle and scans backwards for
changes. A permutation of local witness numbers has no effect.
A wrong folding can leave the local events unchanged and fail here.

## B and C · Independent questions

For a proposed move start a loss at the insertion and follow it up
to a repair, death, read, or encounter with the very same edit.
The source walk goes forwards. The compiler walk works back to
the possible suppliers of a consuming operation on the real graph.
A loop with only a new move in its body still has a second demand.
The page reader searches the checked operations again up to a new
definition. The path in a reason has to reach that demand, and its
passage round the loop has to agree. A past move counts as earlier
only if it precedes the paid suffix and occurred inside the loop.
An old move in the prelude would also precede the suffix.

For a first assignment to an immutable binding the old value may be
empty at the proposed store. Also ask whether another store, including
a return to the proposed one, can occur before the storage ends.
For a read of a reference, start one demand at every occurrence of
the insertion. Pass it from a successor back across a piece only
while the same definition can reach it. The source walk joins its
extra intervals to the actual ones. The compiler walk uses
`cfg_edge`, `var_defined_at` and both points of each instruction,
including analysis edges. It maps a conflict in `loan_invalidated_at`
to **each** corresponding occurrence, considers each issue after
its own start and before its kill, and asks whether all the holes up
to that conflict are filled. The page reader separately searches
from the earlier piece towards the insertion and joins intervals
back from a possible conflict.

In `read_a_different_page` p can never receive the address of x.
The page initially allowed an extra use of p above L7 and after the
loop. Rust rejected both with E0506 at L12. Copying r to p relates
their lifetimes. A new demand on p can bridge a gap even where the
last installation in r took the address of y. The controls replace
p, stopping the demand. They distinguish following an address from
propagating the compiler's lifetime restriction.

## D to F · From a payment to a visible mark

Read the control graph again before publication. Check the saved
edges, instruction sequences and operand witnesses against that
reading, including outgoing debts and the uses reached before a
new definition. This check would be circular if the agreement of
the two saved copies were its premise. A simultaneous deletion
from both has a test in `loops/tests`.

The public marks still come from the ordinary page. For a cut,
collect every row arriving there, restricting both extremities of
a loop arrow independently. On a branch follow only the leaves
in that part of the graph. A pin leaves the other pieces alone.
The answer to an edit still considers every arrival. An edge owes
no fictitious read or drop. At the body brace an unpaid issue can
name a use in the test, in the next body or after leaving the loop.
The issue and use sites, holder, possible call, and the distinction
between some and all arrivals come from the checked histories on
the reading side. The wording makes no prediction about which way
the test will go.

Enumerate ends in the paid suffix. For simultaneous releases order
children before parents along the actual row. Ordering the union of
issuer tokens could put a token before itself. Joint ends with
equal rank at one operation share their mark and plural claim.
Recover the sender separately from the owner, including when a
prefix loan ends in this suffix. Read back both supports, the date,
visible stroke, hit target, text and source links. A spurious mark
and a missing mark both leave a discrepancy.

## Evidence and limits

On nightly-2026-05-01 for Linux with edition 2024 the predictions
above held. In `shift_three_books` the first use sees all four
suppliers. It takes another arrival to distinguish outstanding
generations of the same loan. A loop with seven independently
retained addresses can already exceed the 64-leaf bound. Expansion
stops before admitting a 65th leaf. The public notice requires
overflow on both walks and a fresh compiler check. There is no
drawing for a truncated prefix.

`steps/iterations/borrows.rs` takes each proposal at each editable
break once, rewrites the source and checks the compiler diagnostics.
These trials cover 4,816 changes in 52 loops. Rust refused 2,378.
The eight rejected examples include both E0505 and E0382 for
`last_use_on_the_return`. The older examples keep their published
bytes except the three files with newly admitted whiles. These are
15/notices, 21/limits and 69/other_loops.

A change that watched only the first occurrence of an issuer first
escaped the end-to-end test. On the examples that earlier conflict
was enough to explain a refusal. The test
`a_repeated_write_conflicts_with_each_new_borrow` also asks for the
two ordered conflicts for L35 and L36 in `borrow_across_iterations`.
It checks the evidence directly.

The graph argument assumes the base readers' interpretation of
operands, drops, region constraints, source ranges and compiler
points. The edit argument assumes the stated insertion produces
the corresponding operation at that break. The tests compare real
edits on this pin. They do not prove the assumption for all Rust
programs. Nor is there a proof that packing the marks always succeeds
for every composition. The checked panel can be refused when its
reader cannot establish an answer. Browser hit testing, font metrics
and English remain observations.
