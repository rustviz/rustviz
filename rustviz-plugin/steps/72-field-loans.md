# 72 · Borrowing one field

In [send](72/contacts.rs), `e` borrows `user.email` mutably.
At the print, `&user` would conflict and `&user.name` works.
Moving `user.name` fails there because the print still needs it.
A line later the move works. The borrow of the email lasts
until `push` returns in both cases.

## Reading the place

Keep the whole types, straight paths, and immediate named fields
of [61](61-places.md). Allow mutable addresses and use the
ordinary method rule with the selected field as receiver. No
extra signature, no special method names. A use comprises the
binding, both source tokens, the field definition and position,
and the instantiated type. The following are the entrances to
the same reader. The base is an unadjusted local path.

| Role of the field | Required evidence |
|---|---|
| Value, including by-value receiver | Unadjusted value, copy or move according to the field |
| Assignment target | Mutable binding, unadjusted place, [71](71-stores.md) |
| Address | Unadjusted place, `&` or `&mut` on its parent, mutable binding for the latter |
| Adjusted receiver | One autoref of the exact selected type, shared or two-phase mutable, the latter requiring a mutable binding |
| Format input | The generated shared address at this argument position |

The last row alone admits a packed field in the final group of
addresses under [60](60-print-fields.md). Keep the exclusions
on another selector, selecting through a pointer, a computed
base, numbered fields, struct update, patterns and reference
members. The adjustment of an **address** as it passes to a call
is a further operation, checked by [17](17-reborrows.md).

## A · Two kinds of identity

Retain the original installation at every full child until it
moves or gets replaced directly. The installation identifies
the local storage that owes a drop. A mutable call can change
what is there without making a new installation. It can neither
leave a hole nor transfer the caller's obligation to a sibling.

Follow the supplier of a pointer back through every move and
reborrow to the initial address or incoming pointer. At a direct
address the selected field belongs to the address. At a store
through `e`, first pay the old drop there if due, then revise
the description of that object. At a call gather the effective
mutable inputs in order. Resolve **all** their objects in the
pre-state, require pairwise disjointness, then revise them together.
An argument weakened to `&T` grants no write. Two incoming shared
references can alias. Neither permits a revision.

For each object record the last change at an overlapping path.
The path order is prefix at a common root. An installation at the
root changes every child. A field installation, a store through
a pointer to a field and an opaque write to a field change that
field and its parent. The last two preserve installation receipts.
These are all updates. Induction gives exactly the latest possible
change, including at a later read, replacement or destruction.
Thus the call in [direct](72/side_by_side.rs) sees two old
descriptions of one generation and can revise both. In `split`
the two loads of an update can see different generations.

## B and C · Which issue could still work?

An issue restricts accesses over **its own base**. A reborrow
through `e` uses the grant on `user.email`, and imposes a further
restriction on `*e`. Recording that second address as another
access by `user` would immediately obstruct its supplier. Require
all links and the storage end of each as in [17](17-reborrows.md).

For an outstanding shared loan the first obstacle is a move,
replacement, immediate mutable borrow or activation on a
comparable path. An outstanding mutable loan also sees a read,
shared address or reservation there. A compound update first
reads and then writes. An operation on an incomparable child
advances neither frontier. Propagate the earliest obstacle of
the whole derivation, including a direct owner's scope end.
Use the first obstacle even when the reference is never used again.

At reservation, enumerate every earlier issue still required
on a comparable path and every carrier of each. In
[waiting](72/field_calls.rs) these are `all` and `new`. The
older loan of `old` survives activation. A saved argument on
a sibling can also survive. For overlapping issues, an older
saved argument would have to survive the activation itself and
is impossible. Check the earlier reader at its **own** receipt.
After a field write the whole and the field can have different
receipts. No overlapping issue may survive at activation.

At a statement break restrict each place by precisely the demands
on comparable paths. An active mutable loan blocks a read. Any
loan blocks an exclusive borrow, a move and a direct replacement
of that place. A reservation permits reads. Apply the earlier
tests for holes, shadowing, mutability and later needs separately.
In particular, a borrower of a sibling never pays for a need on
this child. The elementary edits are still individual statements
with the entire unchanged suffix.

## D to F · Independent witnesses

Read the instruction's actual projection and type, the borrow
kind and assigned pointer, the region and index at issue, the
carrier's subsequent uses, the activation map and the conflicting
accesses from rustc. Follow the temporary at each formal to
determine which objects can change. Compare the last whole change
with the changes at the selected address. The earlier checks of
moves, initialization, old drops and elaboration stand unchanged.

The page check takes the written function and operations. Recover
all selections from the typed occurrences, including each
adjustment, and check the parent role. Scan the operations backwards
for the next obstacle of **each kind**, at the parent and each
child. Derive the duration and holders forwards from consumers,
including saved operands. Reconstruct current contents independently
from the log of installations and the opaque writes. This rejects
even two agreeing histories that charge a sibling's call, miss an
earlier reader or extend a pointer past a conflicting field use.

Keep the existing grouping decision. Intersect occupancy with the
loan intervals on each measured column. An activation explaining
a lost use must be dated at the end of the overlapping reservation,
even if the receiver has its own column. Name the actual places of
the earlier readers and the conflict. On a whole rendered unreadable
by a field loan, name a readable or movable sibling only from its
own answer. A field loan still open after another ends has its
own name. No operation, arrow, triangle or second variable is owed
merely because a description changed.
