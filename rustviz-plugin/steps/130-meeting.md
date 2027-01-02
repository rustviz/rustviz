# 130 · The part, the place and the name

In [same_name](130/beside.rs) look at `p₁.left`. In one arm
there are two other meanings of `p` in succession. In the other
it still means the pair. In `still_needed` one of the fields
already has a reader in both arms. In [either](130/borrowed_titles.rs)
the same two fields are required together, even though a
subsequent read can concern either one alone.

Take the rules of [113](113-variants.md) and of
[116](116-waiting.md) together. Use each product and pattern
form at its previous positions with the rules on operations,
names, calls, delivery and ends of storage through 116. Keep
the limits and compiler assumptions of the two accounts.
Here are the additional obligations for A to F.

## A · The operand that waits

A leaf in the arm can use a name supplied by the pattern.
A leaf writing a private result has finished using that
name as a value when its save is complete. Any obligation
on the referent follows the carrier separately. The end
of the pattern frame can therefore be after this save and
before its use. This is the [tail rule](111-arms.md) with
a possible extra frame between producer and consumer.

In [assign](130/waiting_arms.rs), the first arm saves 5
and `s` drops. In `update` the local retired at that point
is a mutable reference. In `replace`, after the arm has
closed, the store has to replace just the old left field.
Recover the save from the input of the receiving operation,
and the place from its target including the selection.
For a store through a reference, recover also the receipt
of that reference there. By noninterference of the private
place with frame slots, the save still holds that very
value. The [instruction and order checks](116-waiting.md)
check this condition. Each close independently spends the
obligations for its own slots in their established order.
An assignment through a field cannot stand for an assignment
of the owner, even when the two would be dated alike.

## B and C · Which issue is required?

Use the [product rule](100-fields.md) for every access,
including the inputs to a call. The complete issued place
and the place of the later access can differ. For instance
in `both` the assignment is to `p`, while each required loan
is of a field. The [result](../src/steps/page/describe.rs)
cites the required places in order of issue, saying an equal
name only once. The issuing events, including repetitions,
remain distinct in the history.

Take a use of the result at a cut. Its substituted demand
on the operands has one term per required issue, including
any ancestors of a reborrow. For each such term apply the
existing first conflict rule with prefix overlap on the
paths. A write to the whole meets both paths. An access
to only one of two sibling fields meets only that one.
Where the first conflict ties, choose the earlier issue.
Qualify the conflicting operation by its own visits. In
`either` one may read the left field and one may read the
right field. Every arrival after that choice precludes
using the reference.

A closing pointer may have several outstanding grants on a
single incoming parameter. List the different places, keeping
their issuing operations and actual holders. When several
roots are required, recover the call supplying the last
receipt of that pointer and compare the roots with those
reached by all of its required inputs. Keep the [check on each
continuing use](../src/steps/audit/contract/loans/storage.rs).
The list of required places by itself would say too little
to establish the target of a reference. In particular
the key of an object reached through a result includes
its supplying call and its projection.

## D · Two readings of an occurrence

Extend the [range and role rule](115-occurrences.md).
A field assignment has its own role. An implicit use in a
pattern has the range of the **receiving identifier**.
Its first link is still the subject. It can have several
uses with that same first link, including two equal kinds
on one visit. The identifier is unique in the installation
list, its type and mode are fixed, and its input and
destination have separate roles. This gives the required
inverse. A selector of a normal field retains its written
chain. The [reader of items](../src/steps/audit/captions.rs)
recovers the key after the independent checks of binding
resolution, subject, projection and receipt. An event
without such a receiver keeps its previous key.

For a reference argument check its input type before any
conversion and before a private save replaces the supplier.
Recover the required inputs at a later loss by going back
from the actual receipt through its operand chain and
looking up the place of the issue encountered. Check the
exact list on each visit, then the common and alternative
sets at a join. Cite selectors on the other required inputs
as well as on both accesses in a conflicting pair.

## E and F · What the line permits

Recover the column from the projected place. Recover its
spelling from the base binding. These operations commute
with restriction to a set of visits. In particular
a new binding hides a field exactly on the visits hiding
its owner. Use the [visibility rule](104-visibility.md)
with that substitution, including for pale parts of a
neighbouring arm and for a column without a fork.

On each [vertical piece](../src/steps/audit/marks/stretches.rs)
recover the actual occupant first. A missing part rules
out reading the whole. For the part itself take the last
applicable revision. A field through an address takes
its write permission from the kind of address. Intersect
with **every** overlapping restriction in force on this
piece. A chosen explanation of one loan is insufficient
for this calculation. The shared loan of a surviving part
can still be current after its sibling moves. Its end does
not in itself make the whole readable. Check against the
ink derived independently by following all transitions
on that visit, before meeting the visits and applying
the spelling rule.

The installed reader also pairs each operand with its
issuing occurrence and full field chain. In [two_orders](130/borrowed_titles.rs)
the first loan that competes for a diagnostic is the
second argument on one visit. Intersect by the place
of the access before trying the competing issues one
at a time. A test that retained only the base would ask
the compiler to justify a conflict on the other field.
See the [ink changes](../src/steps/audit/tests/strokes.rs),
[visits](page/visibility.rs) and [receipts](bindings.rs).
