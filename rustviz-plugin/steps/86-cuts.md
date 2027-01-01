# Which declaration did the compiler close?

A cut splits a walk into a prefix and a piece. Operands can be
supplied by an event in the prefix, even a borrow which was issued
at the same expression as another borrow on this piece. Only this
piece pays new marks. Before paying them, the proposal and the
independent walk must have the same *occurrences*. A table of marks
cannot recover a history that either walk has already lost.

## Storage

An ordinary declaration instantiates one lifetime of its storage.
The name in the source and the place in MIR stay the same on the next
visit. Their previous storage has ended. This has three consequences.

1. A new installation in fresh storage replaces no occupant of the
   previous storage. On the spelling side, process a scope end
   after its last event and before the first event of the
   continuation, including a new visit at the same date. Archive the
   end of each receipt separately. A move already removed its receipt.
   A later installation into the live storage of a pointer still
   replaces its old address.
2. On the compiler side find the first storage end **from this
   issue** along the walk. Check actual conflicts against
   `loan_invalidated_at`. A reborrow through an address uses that
   pointer's current definition at reservation. Track any replacement
   within its storage with `loan_killed_at`. If its storage ends
   first, a new definition in a later lifetime is irrelevant. The
   demand on the object reached through the pointer is separate. A
   pointer leaving scope need not release the object.
3. Neither the last StorageDead for a local nor the last binding at
   that site can witness a previous end. An occurrence on a prefix is
   still available to explain what happened to a surviving address.
   It must not be charged again.

A single visit has at most one such end. The argument then gives the
same lookup and the same replacements as before.

## Dates

For an immediate field of a construction, its date is the number
of operations completed through that operand. Written offsets are
ordered on one straight traversal. They can decrease at the next
iteration. Search only the current piece and translate the answer by
the length of its prefix. An operand that really came from a receipt
still names the actual supplying event. The page must check every
field in each paid occurrence, and never count an earlier construction
as a second one in the current piece.

## Predictions

The pin should accept a String borrowed for a print or a call on
each visit, a number borrowed through a local pointer, a mutable
address moved and used before the next assignment, and a pair
of literal integers rebuilt on every visit. Moving a borrowed local
before its use should fail. Writing through an old address after
the local that supplied it has gone out of scope should fail.
Removing the fact that kills a real replacement should still fail
the page check. Giving that replacement the date of a new storage
lifetime should not pass either.

## The decision follows the drops in a block test

In `read_at_the_test` the compiler builds a String and drops it
before selecting either arm. The page reader stopped the elaborated
walk at the switch. That charged the drop to a prefix which had
not even begun the test. Use the boundary of the cycle itself.
The single header dominates the body. In reverse postorder the only
ordinary edge to an already visited block must return to that
header. Require all such edges to have the same destination in the
graph after drop elaboration. The cleanup paths are separate.

A prefix records how many times the header is to be crossed. Follow
the actual elaborated instructions, including drop flags. Stop at
the next unpaid header or the real return. Check that every
requested crossing and selected arm was consumed, and compare every
retained drop with the labelled analysis block as before. A
repeated traversal of a block now has a distinct occurrence even
without an intervening switch. A paid test drop is owed once on
the entering way and once on the leaving way. The prelude owes
none.

## What can be checked

In `86/borrow_a_local.rs` the first example borrows at the print.
Its prefix counts of retained String drops are 0 before the loop,
1 or 0 at the first return to the test or exit, and 2 or 1 after
entering again or leaving. In `read_at_the_test` these counts are
0, 1, 1, 2, 2. The drop belongs to the test even on the way out.
The library test changes one of the scope-end sentences at a time,
then removes one occurrence of an otherwise identical drop block.

The independent input tests walk one and two iterations of
`borrow_a_number` and `borrow_again`. Remove only the invalidation
at the number's storage end. One traversal now lacks an invalidation,
two offer a later initialization outside this lifetime. Neither
passes. Remove only the kill at the end of the local pointer instead.
The borrow through that pointer now lacks a witness for its stop on
either walk. Obtaining the same first conflict for an unrelated
direct loan cannot excuse the missing evidence.

The edit test in `iterations/borrows.rs` asks the compiler about
the displayed questions. In `86/keep_a_local.rs` it also checks
two whole examples. Rust reports E0505 for moving the String
before the final read and E0597 for keeping the address across
the end of the local String's storage.

These checks exercise the account through the input to the picture.
The dates for immediate fields matter here too. Multiple constructions
at one head and conflicts at a repeated issue still need the picture
and its reader to use separate occurrences. Those are the next step.

One alteration to a private copy showed why the date matters
even in a negative test. Allow a write in a later lifetime to
take precedence over a pointer's storage end. Remove the static
kill at that end. The checker still failed for the expected
reason on the last visit. It had missed the first visit. The
test now requires the first occurrence of the removed endpoint
as well as the reason.
