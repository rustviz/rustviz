# 131 · What does `Some(s)` give to `s`?

In [give, read and append](131/inspect_option.rs) the
subject names an `Option<String>`, a shared reference to
one and a mutable reference to one, respectively. All
three decisions inspect a discriminant. Only `give` takes
a String. In `append` it is possible to change the String
through the new name.

## Rule

Extend [130](130-meeting.md) at one-test `match` and
`if let`. The subject may be a local of type `&T` or
`&mut T`, without expression adjustments, where `T` is
an admitted scalar or enum. Keep the existing selectors,
the single leading built-in dereference of [110](110-bindings.md)
and the binding rules of [111](111-arms.md) and
[113](113-variants.md). The dereference may be written in
the pattern. Count an identifier with a subpattern under
the existing rule for `@`. The subpattern must still meet
the same rule on selectors. As elsewhere, only well-typed
combinations can occur.

No new reference depth, binding type, temporary or place
expression is introduced here. In particular, spelling
`let p = &opt; match p` uses this extension. Writing
`match &opt` would require an account of an additional
unnamed pointer. Retain the Rust 2024 compiler, normal
flow, cost and delivery hypotheses of the previous steps.

## A · Two places at one decision

Let `p` be the mentioned place. The inspected place is
`*p`. On each visit the first action reads through the
current receipt of `p`. For a scalar it copies a value for
the test. For an enum it reads a discriminant, even when
the enum itself could be copied. Its type in the history is
the type inspected. The consumer is uniquely this decision.
It cannot supply an operand, installation or result. Neither
inspection touches the initialization of `p` or of any part
of its referent.

Start the selected pattern at `p`. For example the final
plain binding in `match p { &Some(k) => ..., rest => ... }`
can receive the reference itself. Starting every pattern at
`*p` would give `rest` the wrong type. From the mentioned
place follow the explicit reference pattern or rustc's
adjustment at the first non-reference pattern and use the
effective mode at each identifier. By the induction of 110,
each input then has its selected type, projection and access.
In particular a shared projection through a shared reference
carries its old sources. A reborrow through a mutable pointer
can have its own issue as well as its parents. A copy by value
requires a Copy component. There is no rule for moving a
non-Copy component out through the pointer.

On the [instruction side](../src/steps/lowered/flow/cases.rs)
require that the place of the scalar copy or discriminant
equal the mentioned place or add precisely one dereference
of the mentioned local. For an added dereference classify
the actual pointed-to type. For an enum check the temporary
of the discriminant, its two occurrences, the consuming
switch, the correspondence between actual discriminants
and variant indices, and the default. Thus the table is the
one for the inspected type, including on an enum with an
explicit representation. The separate [replay](../src/steps/replay/control.rs)
of each selected arm still has to realize the operations at
the actual locals, downcasts and fields in that arm.

## B and C · Where the test ends

For this extension the pinned lowering has three shapes.
Write M for `PlaceMention(p)`, D for the discriminant
assignment, S for the switch.

| Group | Last pointer use on the path in the test | End of the test's demand in the absence of a later use |
|---|---|---|
| M S, scalar | S | S |
| M D S, ordinary default | D | D |
| M D S, impossible default | D | S |

For the third row, 113 requires **all** discriminants,
a private default block with a single predecessor and
exactly `FakeRead(ForMatchedPlace, p)` then `Unreachable`
at the subject. This contributes a use to borrowck on
the outgoing edge. Consequently the test alone can keep
the pointer live through S. No ordinary arm passes through
that use. The second row has no such reason. This proves
the table by one backwards step of the use equation from
each successor of S. M is in the same block with no
intervening definition in all three rows.

[Compute liveness](../src/steps/replay/loans/relations.rs)
with **all** uses and edges. To ask which uses can still
lie ahead on continuations, count the test once, at its
actual read, and exclude just its certified impossible
suffix. This substitution preserves the set of written
demands seen from every earlier fork. There is a read of
the same pointer on every way reaching the suffix, after
its last definition. From the dispatch itself the suffix
contributes no continuation. The remaining uses lie in a
body, its entrance bindings or the common continuation.
The witness at the cut is therefore exactly the last use
of the test, a departure justified by those other demands,
or an existing later witness. In [complete and open](131/scrutinize.rs)
it is the test. In `use_in_one` a use in a different arm
can make it the entrance.

There is no editable gap inside this group. The state
after entry is the one produced by the selected pattern
frame. Before the test an added use must respect its
incoming demand including any later demands on any arm.
After the join apply the previous all-visits rule. In
particular changing an address through a later installation
cannot change an earlier decision's receipt. This gives
the insertion and keeper conclusions by composition with
the previous rules for pointer uses, reborrows and release.

## D · How far down does the address go?

In [inside](131/reached.rs) `p` owns the parcel. Its
inventory may stop at `p.left`. The pointer `part` is the
first place at which the pattern selects the inside of
that Option. Looking for a declaration of `p.left (Some)`
in the inventory of `p` would fail.

For each receipt keep the base object, including the identity
of the supplying call if any, and concatenate the paths of
the successive selections. A step has exactly the type
required as input by the next one. This follows forwards
from the delivery relation and backwards by removing the
suffix of the indicated type at each receipt. Copy and
forwarding preserve the accumulated path. A new external
origin starts another one. The latest change seen at this
address is the greatest of the installations of prefixes,
changes to descendants and overlapping opaque writes.
The [tree of instructions](../src/steps/replay/loans/contents.rs)
answers this by ancestor maxima and a subtree maximum.
The [reader](../src/steps/audit/contract/basis/contents.rs)
starts at the longest tracked prefix of the original
owner, or its whole installation, and checks comparable
changes. This is sufficient because ordinary named stores
cannot spell an untracked enum projection. Every change
beyond that frontier must pass through a tracked address.
A sibling's change is incomparable and cannot replace the
chosen component. A change of the whole is always comparable.

The [reader of dates](../src/steps/audit/witnesses/holders.rs)
decides whether the written selectors exhaust the tag table
without a default arm. It checks two adjacent pointer uses
in the block immediately before the switch, the absence of
one at the tag switch itself and the precise event boundary
from the table. It recovers the last actual use from the
compiler uses between definitions. Separately it checks the
claimed end against both ends of the compiler edge. Omitting
a use inside the test is detectable even when a later use
of the pointer survives.

## E and F · The part on every way

The decision owes one mark on the pointer and the appropriate
read sentence. Each binding owes its own transfer at entrance
and the usual later accounting. `number` has two reads on
one written subject. One belongs to the test and one to the
receiving identifier. The [listing reader](../src/steps/audit/listing/fields.rs)
requires the test at the named subject and consumes the
other read at its own pattern occurrence. This also rules
out using a binding to explain a missing test. For a tag
the reader of claims requires an inspection and rejects a
transfer of the enum. Ordinary installation, close and
release obligations are unchanged.

A single external address can be described by its type.
That description cannot be expanded into the name of its
root in a disjunction. In `fields`, selecting `p.name` after
choosing between two input pointers gives one of two
**fields**. Neither whole input is a possible address for
`t`. In `pick` the same argument applies to an implicit
projection. Keep the path and its source links until all
arrivals have been collected. Spell each component relative
to its actual input. The order of the indices distinguishes
a variant from its children, and the printed space before
a variant distinguishes the description from a dotted
expression. A second reading composes the path from the
receipts in reverse and checks each alternative. The
installed tests follow the links again from the source.

Each admitted decision still has one group and one ordinary
way per selected arm. No new paths are expanded for the
default verification. Each step along an address consumes
a strictly earlier receipt or stops at its base. Its links
are bounded by the admitted operations and each component
by the existing field and source limits.
