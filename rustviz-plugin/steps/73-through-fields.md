# 73 · Which field, through which reference?

Compare [send](72/contacts.rs) with [through](73/routes.rs).
Above the print the same email is borrowed mutably. In send
`&user.name` works. In through it fails. But `&r.name` works
there, and so does `&mut r.name`. What did the second program
borrow in addition to the email?

The first address in through covers **all of user**. A use
through r exercises that grant. A use of user would compete
with it. There is one object at the end of the two routes to
the email, and a different question about access at each base.

## The field reader

Keep the straight normal path and ground types of
[72](72-field-loans.md). At each written selection require one
local name and one immediate named field. Accept either the
record itself or exactly one built-in dereference of `&T` or
`&mut T`, explicit as in `(*p).x` or supplied by type checking.
In either spelling the field belongs to T. A write requires
a mutable binding of T or a reference of type `&mut T`. The
binding of the pointer can be immutable.

[Selection](../src/steps/written.rs) checks the binding, type
and complete adjustment sequence of the base, then the member
definition, declaration position, instantiated type and two
written tokens. Its input role is determined at the parent.
These are all its entrances. The surrounding expression still
has to satisfy the rule for its own position.

| Role | Further evidence at this occurrence | Consequence of failure |
|---|---|---|
| Value, including a by-value receiver | Unadjusted field. Through either pointer the type must copy. | Unsupported adjustment or projection |
| Address operand | Unadjusted field with the borrow kind written at `&`. A mutable address needs write access. Check any subsequent [forwarding](17-reborrows.md) separately. | Unsupported adjustment or projection |
| Method receiver with autoref | Exactly the [method input](methods.md), shared or two-phase mutable, with write access in the latter case. | Failed receiver or interface check |
| Left operand of assignment or built-in update | Unadjusted writable place. The [right side and operation](71-stores.md) keep their earlier conditions. | Unsupported projection, operator or right side |
| Direct formatting operand | The generated shared address in this position of this [format](printing-calls.md). | Unsupported expansion, argument or adjustment |

A second selection in one expression, a numbered field, a
temporary base, a dereference other than the one above and
other unnamed bases have separate exclusion witnesses. Require
a record with named fields in this crate. A packed record
still has only the direct final formatting exception of
[60](60-print-fields.md). Keep the earlier exclusions for
patterns, reference members and struct update. The independent
[listing](../src/steps/audit/listing.rs) checks evidence for
the notice at the rejected occurrence. A failure of an earlier
signature or expression rule still has that earlier reason.

At a body entry accept an ordinary inherent method on such
a record with an implicit self parameter. Check the impl's
source and resolved type as well as the function. The new
reasons in [receiving](73/receiving.rs) distinguish a trait
item, no self, typed self, parameters or bounds on the impl
or its type, and an impl that fails the record test. All the
earlier conditions on the signature, written types, parameters,
result and body still apply. Read self as the first parameter.
At a call the resolved interface suffices even when the method
body has no drawing. Thus `can_hold` in the Book still has a
call and still needs a rule for `&&` in the body.

## A · The storage reached by an operand

Write an object as a root and a word of field indices. The
root is a local owner's storage or the value supplied through
an incoming reference. Distinct shared inputs may alias. There
is no write through either, and the safe, reference-free ground
types of the fragment provide no hidden route for such a write.
A literal has its earlier separate case.

Assign each arriving pointer its object by induction in receipt
order. An incoming pointer starts at its own external root. An
address on a local starts at that local. A move, copy or whole
reborrow carries the object forward. A selection appends the
resolved field. Each step has the expected input and output
type. Since delivery follows its supplier, unwinding terminates,
including after a temporary base has left scope. In
[saved](73/routes.rs) the object at the call is still
`team.lead.email`. The path can have many components although
each occurrence contributes at most one.

An object with contents has a version. Its date is the last
installation or possible change on a prefix or extension of
its path, including itself. For local storage also retain
the separate [presence and receipt](71-stores.md) of each
owned child. A hole has no contents to observe. Changes enter
in the following order.

1. A whole installation supplies every child. A direct field
   installation supplies only that child. A direct move still
   removes the corresponding subtree.
2. A load through a pointer copies the selected value. A store
   first evaluates its input. A built-in update then loads the
   old destination. When replacing a value needing destruction,
   pay that old drop before the store. The store changes the
   version and preserves the pointer and every local installation.
   A reference never supplies a move path for the selected field.
3. At a call collect the ordered effective mutable arguments
   after all adjustments. Compare every incoming version before
   changing any. The addressed paths must be pairwise incomparable
   at each root. On normal return mark each as possibly changed.
   An argument weakened to shared supplies no write.

For the induction step, an observation strictly above a change
includes the changed part. One below it can receive entirely new
contents. At incomparable paths the two operations select
disjoint record fields, so neither can supply the other. This
exhausts the possibilities including a later whole destruction.
In [change](73/scores.rs), `*b += 1` comes after `*a = *b`,
but the load of `s.left` still sees the first store. A version
following a call records uncertainty about the value, even
when the callee happens to leave it alone.

## B · Which new statements work?

Use the single edits of [19](19-answers.md), including the
requirements on independent replacements, typing, lifetime
and unchanged lowering of the rest. A short read tests `&p.x`,
an exclusive borrow tests `&mut p.x`. Distinguish giving a new
value to p from writing `*p` or `p.x`. Apply name lookup to the
base and visibility to the member. Keep the initialization and
later-use tests of [61](61-places.md) and [71](71-stores.md)
for owned places. At a reference a member requires a present,
still usable pointer receipt. It has no independent hole. The
type permits a copy through either reference, a write only
through a mutable reference and a move through neither.

On each base use the prefix order on its own places. At a
pointer they are the binding p, the pointee `*p` and its
children. A deep access to the whole meets all children.
A child meets its ancestors and itself. Disjoint children do
not meet. A shallow replacement of p meets a loan of p itself
but need not access its old pointee. In
[both](73/subjects.rs), a formatting operand borrows r itself. It can last across a statement in the next
argument, even after the loan of the pointee has ended.

To see necessity, a conflicting use at any one of the required
links prevents an extension. For a shared issue these conflicts
are a move, replacement, mutable borrow or activation at a
comparable place. A mutable issue also conflicts with a read,
shared address or reservation. Use the first such access,
including the read in an update. Include death of an owned
base. Losing the pointer variable alone neither drops the
pointee nor obstructs a child already passed on. The earliest
obstacle of a chain is the minimum for its last issue and the
chain supplying that issue. A new access cannot revive a
crossed obstacle.

For sufficiency take an available receipt whose chain can
extend to the cut. A read adds only a short shared demand.
An exclusive use requires no outstanding demand on a comparable
place. A reservation allows the former and excludes the latter.
Choosing a field does not re-access its root through the owner's
name. At each intervening reference the supplying loan already
grants the use through that reference. Therefore the only
additional conflicts are the ones tested on the actual base.
A short address is dead before the suffix. Replacing an
initialized pointee leaves a complete value of the same ground
type, with no embedded reference to change a later demand.
For an owned move or refill the earlier suffix test still
applies. This proves both directions under the edit premises.
Before a later-inferred declaration has a type, a dereference
can instead fail inference. Compare the edits in
[both and together](73/remaining.rs).

## C · Which borrow does a field reference keep alive?

A restriction includes the subject at issue and the supplier
of the base. The next address through a mutable pointer issues
a new restriction there. A shared address through a shared
pointer can instead have a region edge and **no** new issue
in rustc's borrow set. Carry the edge and the supplier's
obligations even then. In [viewed](73/inspecting.rs), n
points to `post.views` and keeps the shared loan of the whole
post alive. Concluding from the narrower address that
`post.title` could move would be false.

Trace every holder, including a saved argument, back through
its own suppliers. At a cut require the restrictions on all
still present bases of that trace. The carrier cases above
are exhaustive since a ground value cannot carry a pointer,
each pointer has one supplier, and a call cannot retain
or return one. Thus each named keeper witnesses a later
consumer, and every later consumer contributes all its
outstanding obligations. Cap each restriction separately at
its base's storage end as in [17](17-reborrows.md). At the
brace in [send](73/remaining.rs) both `*q` and `q.name` have
continuing users. In together the continued restriction on
user has two holders.

At a reservation take earlier receipts still required on a
comparable subject. In [add](73/queues.rs) now must finish
before activation, and earlier can still be used after the call.
In whole, old points to a field yet requires the earlier issue
on all of inbox. Test the issue's own subject for overlap.
Apply activation at the call, after evaluation of the arguments.
These rules preserve the two dates of [19](19-answers.md) and
the separate first obstruction to an additional use.

## D1 · Agreement with the instructions

The [instruction reader](../src/steps/lowered.rs) starts at
the actual locals and projections. Require the dereference
when present, exact field index and projected type, mode,
operand and destination. Check the initialization of the
pointer, the load or replacement, old drop and successful
continuation, with no invented child installation. Retain
the earlier exact checks of direct move paths and drops.
Check each address against its region and carrier edges, the
presence or absence of an issue, the phase and activation,
the live loans and [first invalidations](../src/steps/replay/loans/invalidations.rs).
The [format reader](../src/steps/replay/loans/format.rs) follows
the actual argument tuple, including the edge at a shared
projection and the separate private loans of the expansion.

The [source walk](../src/steps/values/carriers.rs) looks back
for the last overlapping change. The [instruction walk](../src/steps/replay/loans/contents.rs)
uses a tree. At a node keep the latest exact change and the
latest change anywhere below or at it. The greatest of the
exact ancestor dates and the subtree date at the destination
is exactly the version in A. A missing branch contributes no
new date. Both derivations compare the entire paths, versions,
effective grants, restrictions, answers and operations.

## D2 · A third derivation

Keep the [boundary](19-answers.md). In particular `targets`,
`contents`, `writable` and all field answers are results.
The [syntax check](../src/steps/audit/listing/fields.rs)
recovers the role of each selection from its parent, the
adjustments and the position in the expansion. It counts a
compound update once, requiring its paired load and store.
The [address check](../src/steps/audit/contract/basis/contents.rs)
unwinds each delivery backwards to its root, checking the type
at each step. For a path below a local start at the independently
reconstructed installation of its first child. For an incoming
object start at entry. Take the maximum with comparable indirect
stores and call grants. Only a direct write can have supplied a
new local installation. For the whole include every change.

From the operations derive each issue and its parent, the
first conflict and the intervals of its keepers. At a break
filter demands for each member independently. Check the state,
visibility, restrictions and later needs of that member. A
field behind a pointer inherits the pointer's state and loss,
and gets its own answers about reading, writing and moving.
The [sentence check](../src/steps/audit/contract/statements.rs)
requires every grant on the correct subject. At a closing dot
or release, preserve the distinction between p, `*p` and p.x
before combining repeated names. This is needed even in the
field-free example in [subjects](73/subjects.rs).

## E and F · Following the drawing back

Apply the [group rule](61-places.md) once per scope. At a
pointer compare each field's short borrow answers with those
for the pointee. For example, an immutable binding of `&mut T`
can permit writing every field. Opening a group merely because
`&mut r` fails there would confuse the binding with its target.
Use the same declaration and lifetime for a pointer's field
columns. Start them at the actual receipt even when an address
crosses a brace. Give the selected field at the mark if it
shares a column. A star identifies a **value** read or written
through the pointer, including an implicit dereference. A
triangle at a store pays exactly the preceding destruction.
A shared address has a thin dashed arrow even when it inherits
all its restrictions. Only an actual restriction owes a
restriction end. A call's own shared use ends at return.

Link each displayed route to the declaration and the selections
that supplied it. When the first selection at an incoming
address was made through another binding, describe the external
referent by type. An incoming name might already have moved.
Compare [later and original](73/handing_on.rs). The display of a
longer path identifies the object. It offers no edit through
a former binding. The [page reader](delivery-proof.md) still
requires the complete ordered account, the appropriate column
or label, the marks, links and the words that read them back.

Charge every immediate member, including those behind references,
to the size and ancestry bounds before traversing chains. Charge
the further selectors at stored addresses, observations, grants
and active receipts to the [page budget](../src/steps/audit/capacity.rs).
Exhaustion gets the ordinary size notice. The [tests](through_fields.rs)
exercise the two-sided edit claims and isolation. The
[paired mutations](../src/steps/audit/tests/parts.rs) change
even two matching accounts. They supply checks of the
implementation. The argument above supplies the general claim.
