# Which use stops a reference from being used again?

In [prepare](16/reservations.rs), `old` borrows `s`. A use of
`old` while evaluating the argument to `push_str` is fine.
A use just after that call would give an error about the mutable
borrow. Asking which loans are **live** just after the call cannot
answer this question. There need be none. Asking for all the loans
rustc would invalidate at the reservation gives an answer too soon.

This is a check on [16](16-exclusive.md) and on any visit
satisfying the same hypotheses below. It changes no source rule,
answer or picture. In particular the predicted first conflict
and its occurrence must be the same as before.

## A and C · The relation to read

Fix the pinned compiler in edition 2024 with the default NLL
checker. Consider a named reference with a local supplier.
Here that supplier is a shared borrow of a whole ground place,
unprojected, with a particular receipt. Reference inputs and
static literals have no such local supplier. Exclusive borrows
from a local are call inputs only. A copy can transmit the same
supplier, and a second borrow of the very same place has another
index. The [supplier check](../src/steps/replay/loans.rs) pairs
each public issue with a member of `BorrowSet` by reserve location,
place, destination, kind and region. Use that index throughout,
including at the copies. At a join this argument is about each
actual incoming address. It does not identify the set of incoming
addresses from the union of live bits.

Here are the compiler premises, under `rustc_borrowck/src`.
Read `polonius/legacy/loan_invalidations.rs`, especially the
visits to statements and terminators and
`check_access_for_conflict`, with the ordinary
`check_access_for_conflict` in `lib.rs`. The legacy table is
**input** data exported by rustc. We do not run the Polonius
analysis. Both comparators use `each_borrow_involving_path`.
The normal one selects borrows in scope. The table's visitor
supplies `|_| true`. It records a pair of the start point of the
instruction and the conflicting borrow index independently of
liveness, including before the issue and after the present end.
A kill set, a last-use list or a comparison at just the next
source row would give a different relation.

**Restriction lemma.** For this shared index on an ordinary visit,
take only the invalidations on the visit strictly after issue,
omit pure reservations, and stop at the first remaining point.
Up to the end of the place, this gives the first operation
incompatible with extending its loan on that visit.

To see this, fix a place and suppose the extension required its
bit at entry to the access. The place, relevant paths and depths
are unchanged. Rustc's conflict test now considers that bit.
For a shared index, ordinary reads and shared borrows are compatible.
Moves, mutations, immediate mutable borrows and activations are
incompatible. Activation of the shared index itself is impossible.
The only discrepancy in the access tables in this column is the
row for a reservation. In the default checker
`(Reservation(_), BorrowKind::Fake(_) | BorrowKind::Shared)`
continues. In the input table the reservation is grouped with
writes. These statements concern **access conflicts**. They do
not replace the initialization, outlives or liveness arguments.

A reservation in this class assigns the address of that whole
place to a distinct private temporary. The destination of this
instruction cannot itself write the owner. No other operand of
the address assignment can change it. The [activation check](../src/steps/replay/loans/activation.rs)
has already checked both indices of the relation, the exact
consuming argument, and that activation follows on this visit.
For a reservation encountered by the search require this later
activation in the invalidations of **the original shared index**.
Discard the reservation point alone. Do not jump to the activation.
For example a reference first issued *during* argument evaluation
can have the activation but no earlier reservation in the portion
being searched.

For completeness over the access language, a place mention or
an inspection of initialization is no write. Every consuming
rvalue, switch operand, call and result place is visited. An
assertion for an operator uses private scalar operands. A drop
of the owner and the end of storage also invalidate the index.
The rule is about ordinary continuations, so it does not extend
through unwind. None of the provisions for asm, suspension or
raw pointers is needed. At `Return` the table adds every borrow
of local data, which includes this direct place. Treat a terminal
invalidation as an end, never as an earlier mutation. There is
therefore a first remaining point even for an untouched parameter
without a destructor.

## B · From that point to a break

[Read the table](../src/steps/replay/loans/invalidations.rs)
by index and start point. Project onto the ordered, nonrepeating
instruction locations of the visit. Discard other visits, earlier
points and the reservation rows justified above. Order by position
on this walk, irrespective of table order, printed rows or block
numbers. Then, **only at the chosen point**, recover the action
from the checked instruction history. A move must take the
borrowed receipt. A replacement requiring drop starts at the
replacing drop of that receipt. For other types use the store.
Immediate loans and activations have evidence in `BorrowSet` at
that location. A single instruction can both move out and write
back. Its operand precedes its destination and wins, even if
the table repeats the pair. A point with no explanation refuses
the history. There is no search for a later event of a recognized
kind.

A final drop, end of storage or return closes the comparison for
that place. A reference with a strictly longer scope loses its
use at the earlier owner's close. Check storage order. There is
no break inside the reverse-order destruction at a common close.
For a conflicting operation keep it only for names still in scope
then. In `prepare` the inner `copy` has already closed at activation.
All continuing names of this issue have the same first obstacle.
A reference supplied after a conflict by a **fresh** borrow of
the same place starts a new search.

By the single-use extension argument of [10](10-shared.md),
extending the shared reference to the proposed use requires the
borrowed receipt to survive the prefix to that point. A first
conflict cannot be repaired by a later refill. Conversely, in
this class in the absence of such a conflict or an earlier
owner close, the extension adds only compatible accesses on
that prefix. This proves the conflict component of the answer.
Retain the other tests of 10 and 16, including competing demands
at a call. With several ordinary visits one must additionally
justify which visits a proposed edit can affect, and meet all
their restrictions. The restriction lemma by itself gives no
permission to extend the rule to arbitrary joins of references.

## D1, D2, E and F · No new mark

The result is the same first event or closer, still attached to
an issue and restricted to each holder's scope. The ordinary
comparison checks its identity and every use of it in the
answers. Consequently the public questions, painting obligations
and inverse stay unchanged. A compiler point left over when
enumerating conflicts still has to be accounted for. This
establishes an obligation for **one issue**. A holder can depend
on a chain of them. Both histories could agree on every single
conflict yet ignore a parent when answering for the holder.
The [page reader](19-answers.md) therefore reconstructs the
entire path and its earliest obstruction from the operations,
including for a line that grants access. The argument relating
rustc's input relation to the default checker on this language
remains a premise. Testing cannot establish it.

The tests next to the [reader](../src/steps/replay/loans/invalidations.rs)
remove one activation fact, add a conflict at an inspection,
reverse the table and remove a single immediate conflict while
leaving its mutable borrow in the instructions. The last case
distinguishes deriving the answer from the facts from computing
it again from the same list of event kinds.
