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
