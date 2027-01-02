# 100 · Different fields on different ways

In [choose](100/parts_by_arm.rs) both arms move a String out of
the same pair. At the closing brace **a drop is certain**. No
single field can be named as the one that will be dropped.
Conversely in `replace` the move from the left field is certain.
When the pair goes out of scope the drop of the left field is
only possible.

Take the product operations of [74](74-paths.md), including
[positions](74-numbers.md), at the corresponding operands of
[the choice language](71-joined.md) with [replacement after a
move](71-refill.md). This step closes the two rules under one
another. It makes no extension to patterns. In particular the
type of a scalar test may come from a field. The rule for a tag
still requires the old place or call. An ordinary selection
still starts at a local, with at most one built-in dereference
at the base. All its proper prefixes are projections. Only its
last step spends the operand role. The old type, scope,
adjustment, call, size and position premises apply.

Here are the additional arguments for A to F of the
correctness statement. Assume the same compiler revision,
edition 2024, normal completion and lowering laws as in the
two component proofs. We use two different orders. The order
on visits comes from the source choices. The order on places
of one binding comes from the declarations. Neither depends
on which branch an input would select.

## A · One receipt can be current on just some visits

Fix a visit. Write a place as a binding and a word of component
indices. Associate each installed node with its last covering
installation. Associate each absent node with its missing
ancestor or the move responsible for its absence. Record
completeness separately. The empty word is the whole binding.
Use this tree on owned values. For a reference the corresponding
tree names places at its target. It owes no drop of those places.

On a common prefix of visits all covering writes, moves and
ends in the prefix agree in order and operands, by the source
order and uniqueness of supplies in [the table](68-table.md).
Applying the [subtree induction](74-paths.md) gives identical
trees there. At a choice copy the state for each continuation.
At the join retain the indexed states. A later common read of
a subtree requires a complete installation on each arrival.
There may be different receipts. A store requires its installed
proper ancestors on each arrival. It can encounter zero, one or
several old leaves to drop. Finishing its right side first is
essential even when the left and right columns are the same.
For example a move from a sibling on the right changes the
balance to be reported after the write.

The induction at the join needs no distributivity of the
transfer over an intersection of trees. Only their domains,
the places, have to coincide. Consequently a missing child
can leave its parent installed and a sibling usable. Moving
the parent makes every child unavailable. Restoring a child
cannot restore a missing ancestor. The ordered list of drops
at any replacement or end is the concatenation of the surviving
obligations under that place, in declaration order, on that
visit. A drop of the entire occupant is one possible covering
instruction. It pays exactly the obligations of that occupant.
The list of potential checks against a later use continues to
come from checking MIR, before restriction to retained drops.

An indirect action is dated by its own pointer receipt. Follow
the chain backwards on that visit. A local installation, caller
input, or first receipt of a returned address supplies the
base. Each intervening field borrow contributes its own suffix
in the forward order. A copy can change the name without
changing this word. Call occurrences distinguish even two
results received by the same name. Order the stores at
comparable prefixes by their effects. The newest covering
write and the possible later changes below it determine the
contents, as in [73](73-through-fields.md). In particular no
write to the referent changes the binding of the pointer itself.

## B · A single edit can meet different restrictions

Use a break, a declaration and a place word as the question.
A row alone would identify neither the break nor the owner.
Before each operation, compute the first later demand on each
subtree backwards on its visit. A read or address at a
comparable place is a demand. A covering store kills dependence
on the old subtree. A store strictly below it needs the ancestor
installed. A disjoint action leaves the answer unchanged.
These are all four prefix comparisons. They also give the
induction step for an edit preceding a choice, since the
proposed move has to work in every continuation. The other
local conditions on a move or assignment are those of
[71](71-stores.md).

For an issue at `x.p`, restrict `x.q` by this issue just when
one path is a prefix of the other. The whole sees every issue.
A mutable restriction excludes reads, a reservation still
permits them, and both exclude a fresh exclusive use. A
shallow change of the pointer can still be possible while an
old loan of its referent is needed. A write to a field through
the pointer needs the pointer itself. Thus an edit using even
an otherwise free sibling can prolong a loan through the
pointer. Include that use in the continuation test of
[the witness rule](69-witnesses.md), even on a visit where
the complete target cannot be read. A first conflict with
the extension forbids the use of the pointer for *every*
member. A replacement of the pointer need not use it.

The bit for each permitted operation at the question is now
the conjunction over its arrivals. This computes one edit,
including the lifetime constraints it would add. The local
state, issue, last demand and first conflict remain available
for the explanation. In particular the positive offers on a
product are already answers for all arrivals when collected
from an arm. A readable child of an unreadable parent can
be offered even if no single arm witnessed all the reasons
the parent failed.

## C · Keeping one field borrowed

Carry an issue through an argument by the supplier relation
of [71](71-joined.md). Keep the complete place and access
kind on the issue. In the reference chain an inner field loan
can require a grant on its parent. At a break charge the
parent grant to the actual holder or lifetime constraint as
well. Project onto overlapping places only after this closure.
This order preserves both the live grant on the parent and
the independence of a sibling in the intermediate pointer's
own column. A direct read of that sibling does not select the
other child.

For a claim after a return fix a subject and the set of visits
crossing this position. Compute the subset still restricted
there, including visits on which this particular return has
no payment to make. A claim is certain exactly at equality.
In `lend`, after the use of `book`, either field can still be
borrowed. The two subsets are disjoint. Therefore give each
its own “may”. Putting both under a single conjunction would
require a common witness. Likewise for a restriction at a break
group by exact place, kind and holder, and union end dates
only within that group. This is why one closer can settle
several earlier issues without giving all their dates to
each remaining grant.

## D1 · From instructions to visits

Project each ordinary successor walk by the rules of the
choice language. Use each reader's own place account. In
particular the instruction reader takes field indices,
instantiated types, borrow kind and dereferences from MIR.
A prefix consumed as an operand instead of a projection would
leave either a missing step in the selected place or an extra
use. The carrier of a saved right operand identifies the
particular input to a later installation. The checking point
of the left side and its destruction and delivery points may
differ. The right input can have been selected in a different
arm on another visit. Checking each saved local before spending
it gives the same selected supplier by induction over the
instructions.

The same component comparison determines the footprint of
each checking access. Enumerating demands and checking the
ordered retained drops on this visit therefore has the
premises of 74. That proof is local to this word of instructions.
The coverage and order proof of 68 accounts for exactly these
words, including the shared suffix after a join. Comparing
the break answers requires a second pass over the family for
the continuations of B. Equality of an answer on just the
first arrival could not prove agreement.

The compiler properties Copy, Sized and need for drop here
are modulo regions. Erase regions throughout the type at
the [property query](../src/steps/query.rs) in the reader's
own environment. A MIR inference variable can occur inside
a type argument, even on a path to an exclusion. It cannot
participate in an incremental query key. This erasure gives
no permission to discard a region on a supplier, signature,
or loan. The closed type test precedes expansion of a field
tree. [Examples](100/format_boundary.rs) include a pointer
inside a product, which is still outside.

## D2 · A balance and a reason for absence

At one contact let `G` be its arrivals. For a payment give each
terminal member `p` the set

    D(p) = { v in G | the payment on v includes p }.

Use the same construction with membership in the remaining
value for a balance. Zero sets participate. For each nonempty
set in leaf order print the shortest nonempty prefix for which
all leaves below the prefix have that set, and advance past
that subtree. Such a prefix always exists since the leaf
itself qualifies. Two chosen prefixes cannot overlap, by the
advance. Expanding in order recovers the original lists after
restriction to each visit. The union of the sets for a payment
is precisely the support of the triangle. Equality of this
union with `G` need not be equality of any individual set.
“Either” for two charges requires disjointness as well as
coverage. Combine successive names under one verb only at
identical support.

The [writer](../src/steps/page/branch/table/paint/products.rs)
propagates agreement up the tree. The [reader](../src/steps/audit/marks/branch/products.rs)
enumerates terminal members and tests candidate prefixes
against every descendant. In particular the reader charges a
replacement at the target, even when its source had a separate
stop. An arm with no restoration sentence of its own can still
owe a balance on a common installation. Take its state there,
including the case of no surviving fields.

For each reason for absence use [the distinction of 71](71-refill.md)
between a cited move occurring and its continuing to explain
this vacancy. Charge a loss at the first missing ancestor.
A move of the parent is not evidence of a separate move of
each child. Removing a cause by a covering store and later
losing a different place can supply a new reason. Count the
new cause in its own set. The continuing witnesses for a
cited move are a subset of the visits through that move.
Thus a certain move whose continuing witnesses are fewer
can coexist with a possible replacement, as in `replace`.
No assertion of present usability follows from that possibility.

For the public reading, enumerate local reasons once per
arrival. Remove the contributions to each proposed [field
clause](../src/steps/audit/contract/conclusion/fields.rs).
Require its exact support, dates, access and each offer.
Require exhaustion and forbid a second payment by the same
witness. In particular a term referring to a sibling, a
missing holder or an unqualified possibility cannot be
justified by agreement of the final line strengths.

## E and F · Where is a field?

Decide [which families open](../src/steps/groups.rs) for the
entire scope. Test every member, including ones without a
written occurrence, on every visit for a different read or
exclusive answer from the root (through the reference when
appropriate). Also test for a proper nonempty balance between
operations. If either holds give each selected member a column,
in declaration order. The others remain in the explanations.
Otherwise print the selection at the affected endpoint.
A position number is read with its base and all preceding
selectors. The heading links of an open column identify the
path even on a visit lacking that selection.

Opening the family changes no receipts. The declaration
installs all its columns, even when a child's first contact
follows the join. Carry them on the same alternatives. Use
the ordered levels of 68, and at each level apply all changes
to the place and the covering or covered places before taking
the next stroke. Loss of a pointer covers all its columns
until another installation. On each measured edge the reader
follows the rings and computes the intervening state from
the ordered contacts on each visit, including the effect of
a stop in a different member. This supplies the same partition
by fact as the construction since both cut at every change
of that fact. Strength at an actual break comes from B.

At an assignment from a choice to a field give the waiting
value its own column. Its heading, transfer and receipt link
the target, keyword and selection. This fixes the landing
even if other members share the receiving column. Read the
origin of a field label at its circle or arrowhead, taking
account of the star on an indirect access. Reserve space on
that leg before admitting the adjacent leg. Apply the existing
size and clearance bounds per function. Finally expanding
each selected endpoint, then restricting the contacts to
each visit, recovers the ordered local questions, supplies
and payments above. The inverse is to the public facts of
68. The explanatory words do not promise to identify a
run-time branch.
