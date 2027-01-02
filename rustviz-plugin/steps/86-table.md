# Which occurrence is on the page?

## The rule

There are two maps out of a history. A lookup can ask about
any earlier receipt, up to and including those from earlier
iterations. A new position can only arise from the events,
questions, turns and closes of the current piece. Both maps
must use the same row numbering. In particular, iterating over
every event which can answer a lookup is an incorrect way of
enumerating positions.

Use the position table of 68. An arrival has an entry, a
history and its first paid event. A row is its ordinal in this
list. Keep the two directions, from a local occurrence on this
row to its position and from the position to exactly the rows
crossing it. In ordinary code all first indices are zero.
After the loop test the way back ends at another arrival.
Neither a common event ordinal nor equality of support on the
two ends is required. Substitution at an edge still uses the
suppliers and the outstanding demands in 86-while.

Positions are ordered by actual evaluation, including literal
fields, closes and choice boundaries. Joining the orders of all
arrivals can interleave unrelated arms. Restricting to a row
must give its original order. A contribution can occupy fewer
rows than its position. Projecting the contributions onto a
row selects exactly the ones it owes. No index into a prefix
can create a fresh contribution. A new use can still be the
end of an old issue.

## Three consequences

1. While an object is being assembled, its field operations
   are real positions. Their common destination can have no
   installed value yet. Only the final write installs it. A
   contribution to the new value cannot put a claim about
   the new value on the earlier stroke.
2. The owner, issue and first conflict have distinct roles.
   On successive visits they may have the same spelling. A
   link names a piece of text, so coincident links may collapse.
   Recovering those three roles from the list of distinct links
   is impossible. Preserve the witnesses through the join and
   derive the links from them. The same applies to a reservation
   activated by a call which is already in the prefix.
3. A state belongs to a position on a set of rows. A decision
   can separate two pieces of a column with no intervening dot.
   Evaluate the state after *all* applicable operations on those
   rows. Carry it on each edge. In particular a move at the
   test has already happened on both outgoing edges, even
   if some other name is the reason the decision needs a row.


## Reading the page

The reader starts from the compiler walk. Its event indices
belong only to that walk. It reconstructs the interval it
owes from the new walk at a real entry and the next stop.
It must match the syntax and controls and read back both
the obligations and their supports. In particular the final
text is neither an occurrence identifier nor evidence that
an assignment occurs. Read a new fact's date from the current
walk. Follow references to suppliers using the full walk.

The test for a lost activation is an earlier reservation with
a later read after it. The activation belongs to the earlier
call. The current row must still be able to explain it but
must not give that activation another dot. A change at the
same line in another iteration must not cover for it.

## Predictions before changing code

The pin accepts the four moves of mutable pointers in which
the next demand is met by an assignment. In the case where
the old holder has not been overwritten, a new use of it after
a conflicting mutable borrow must fail. Rust also accepts a
print or call before a push when the shared address has no
further uses. A new read through that earlier address after
the push must fail. Rust accepts the remaining product and
test programs, with a separate assembly on each visit. On
either way out of the decision in `take_a_ticket` the argument
of the test has moved. A use on the way into the next test
requires a new value in the body.


## Where the address goes

In `exchange_addresses`, just before `q = previous`, the borrow
behind the assignment `r = q` is still needed. The compiler
permits replacing q, but does not permit a new write through q
there. It can require the object through r or its successors
even after q gets a new address.

There are two dates. The first is the end of the restriction
on the old **pointer**. It has a payment at the replacement.
The second is the last need for the **object** reached through
it. This date can lie beyond the edge. A dot at the first date
is compatible with no final date yet for the second. The same
reasoning applies if local storage ends first. Publication must
check the later requirement for that precise issue, including
a replacement or a storage end carrying it. A suspension of an
unrelated loan would prove nothing.

The page previously stopped at the premise for q on L12. Rust
accepts the exchange. All proposed edit permissions agreed,
including the refusal of a write through q before the replacement.
The compiler history gives a local replacement and a later need
for the same issue. Testing only membership of the restrictions
which cross the edge discarded that need.

## One order for operations and controls

A mark on a row must have a position on that row. Use the
table's inverse to order the marks and the controls together.
A release at entry belongs to the entrance of that arm. A release
at a use follows the operation paying for it. With the date fixed,
retain the order within the operation, including the layers of
dependent releases. A literal supplied in an arm has its own date,
even if the actual binding waits for the join. A named destruction
belongs to the next write or to its close. Those occurrences have
a common position and each retains its own role.

No other order derived from byte offsets is needed after building
the table. In particular, a paid event cannot be silently placed at
the corresponding source byte on an earlier row. The inverse must
succeed on this row. Restricting the table order to a row preserves
its consecutive pairs by construction. Different arms can be
interleaved in the table but the translated trail puts them on
parallel tracks, as before. The reader still compares the original
compiler operands, positions and the dates it measures on the page.

## Reading the same text twice

On L12 in [Moving a mutable reference](86/move_an_address.rs)
one occurrence can issue the loan and another occurrence of
exactly that expression can conflict with it. Both roles must
be recoverable. The page has one list of distinct source ranges
and a list of indices **with multiplicity** for each claim. At
this mark the latter ends in two references to range 3. Deleting
either reference is a different page. The pointer aid has only
one place to underline. It compares the sets when deciding if
numbers help associate ranges with different claims.

The controls in [positions](../src/steps/loops/tests/positions.rs)
start with an accepted page. They change the serialized roles,
certainty, state at a stroke and the requirement beyond a
replacement separately. The compiler reader must still find the
owner, issuing receipt and competing access on the appropriate
row. For a two-phase borrow the reader follows the argument
relation to its receiver and checks the completion directly
before the call. Only if the call is in the current piece can
it require payment of its end there. The painter reaches the
receiver through the call's operands. Neither infers the source
of a conflict by dissecting the final sentence.

## Boundary of this change

[The table](../src/steps/page/branch/table.rs) uses the positions,
incidences and structure of 68-table at 835f05ec6. Each publication
uses that part for ordinary and returning histories alike. It gives
the controls, the packing decision for each assembly and the order
of all paid operations. [The projection test](../src/steps/page/branch/table/visits/tests.rs)
follows each arrival separately. Plan and Member from 68-receipts
still handle transfers and their consequences. The full switch of
those transfers in the joined painter is separate work. In
particular, this branch does not require an at_retirement field
in History. The edge substitution and the independent reconstruction
of earlier suppliers and later uses remain those of
[86-while](86-while.md), [86-uses](86-uses.md) and
[86-cuts](86-cuts.md).
