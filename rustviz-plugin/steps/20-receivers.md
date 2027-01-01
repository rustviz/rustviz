# Borrowing a list with no name

Compare three uses of the same two arguments.

* In `let v = vec![a, b];` the completed list goes into v.
* In `let n = vec![a, b].len();` it goes into a temporary.
  The loan of the temporary ends at len. The temporary drops
  at the semicolon, after n has received the number.
* In `let last = vec![&a, &b].pop();` the vector can still
  drop there. The option may keep both a and b borrowed
  after the vector and its own mutable loan are gone.

## Give the receiver a destination

Use the same owner as in
[printing a temporary](20-printed-values.md). The supplier
is a whole construction or a call returning an owned value.
The result fills a fresh column. The borrow of that column
is an input of a call. Obtain its type and shared or reserved
access from the adjustment of this very expression. Require
the unadjusted production itself with all its usual checks.
In particular no place expression acquires a copy this way.
This also works on either side of a comparison.

On the instruction side require one plain unnamed local,
one successful production into it, one direct Ref, then
destruction if needed and storage death. Distinguish the
ordinary path from cleanup. Check every use of the local.
The call must take the pointer. An expansion can give the
Ref the same coordinates as the allocator's final call.
Match the actual storage and its completed producer before
assigning that receiver a written extent. Assign no part of
the address operation to the private array construction.
A print address belongs to the packaging proof as before.

A private address has no insertion by name and no earlier
reader of its fresh place. Check its actual issue, edge to
the argument, live set and activation, including the
two phases of a mutable method receiver. Its outer loan
cannot give rise to any named reference. Its *contents*
still have the ordinary lifetime positions. Place a fresh
outer position before them and pass each inner position to
its own parameter, invariant behind a mutable pointer.
Only these inner positions can link existing named issues
to other arguments and to the result. This distinction
accounts for the option above. The instruction proof still
uses the compiler's regions and actual arguments.

## Dispose of the owners

On the written side remember the ordered owners introduced
since entry to each temporary scope. End exactly this suffix
in reverse. For a statement, including an explicit return,
do this after delivery or discard. For a 2024 block tail
do it after evaluation into the destination and before
exiting the block's locals. For a format package do it after
the sink and before delivery of the package's own result.
An inner scope can end while an earlier argument to an outer
call is still waiting. The compiler side must find the same
end dates in actual drops and storage deaths. A discarded
result of pop can have its own earlier destruction.

For a block giving unit to a parent, distinguish the end
of the actual call from the later receipt of unit at the
closing brace. An edit there can finish the call with a
semicolon and intercept the outward delivery. The receiver
has already gone away. A date cannot be moved past an earlier
destruction just to reuse a mark.

## Read it back

The page checker consumes the ordered producer records
against each typed operand. It checks that the lender
immediately follows the producer at this site and has the
right pointer type and access. It reconstructs the ends
owed in each statement, tail and formatting package, their
last character, order, owner and drop requirement. It links
the private outer position separately from the inner ones
in the backwards proof. It demands the same delivery,
call arrow, scope end and, where owed, triangle as for a
printed temporary. The access on the call arrow comes from
the checked adjustment. The owner and the call come from
the supplier and consumer. No new sentence template is
needed. As for named receivers, the English description
of a reservation and the key have one human reading.
