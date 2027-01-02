# Can the ordinary join describe a loop?

## Two questions at one line

The ways arriving from the line above a while and from the bottom
of its body all reach the test. To ask what is true **at** that
test, use the ordinary join. Each way carries a complete receipt,
set of restrictions and date. Keep the ways separately even when
two of their answers coincide. A fact holds certainly when its
support covers the domain of the question. Say “may” for a proper
nonempty subset. For example a read on every way reaching a
particular continue need not be certain at the test. The mask of
the continue is no denominator for the test.

To ask what comes **to** the test, a union at a join is insufficient.
A finite tree of ordinary choices already has all its leaves. Here
a new arrival can require another tree. Use a relation from each
completed piece to an entry, carrying the correspondence of its
receipts. The first entry pays the prefix. A later entry pays one
test and the selected continuation up to the next suspension or
exit. A break contributes to the exit. A continue contributes to
the next header, even if its arm has no join. Both close just the
scopes they leave. Order the pieces by this relation, never by the
first byte, date or row number of a new arrival.

Close the relation under every successor of every reachable
entry. Compare the whole input as in [86](86-while.md), keeping
different installations, pending causes, actual references and
required loans distinct. In particular a returned reference can
require an input whose address it never contains. Do not equate
those two sets. A repeated entry represents another visit only
under a renaming preserving those relationships. Under that
hypothesis the same choices give the same operations, receipt
changes and outgoing correspondence. Induction accounts for every
finite prefix. A need on a cycle must have a finite witness from
a real use. Following only the cycle cannot manufacture one.

## A key has a domain

[115](115-occurrences.md) names a role and a complete occurrence on
one visit. [116](116-waiting.md) follows the value supplied at one
instruction through intervening operations to the actual consumer.
Both apply **within one piece**. A held receipt can cross a whole
body. An event index on one history cannot name its supplier on
another. The loop correspondence must transport that receipt.
A repeated evaluation at the same occurrence can give a different
receipt, even on one expanded history. Resolve by local instruction
and the cut it belongs to before coalescing the paid occurrences.
There is at most one evaluation of the same written role per piece
for a single loop with acyclic test and body. An enclosing saved
operand spanning the loop itself would need a role at the cut too.
Do not infer a transfer from the absence of intervening actions.

A move refused because of a later need has two witnesses. One is
the path from the insertion. The other is the read reached without
an intervening installation. The first can cross the brace and
come to the test again. The second can still be **after** the loop.
After replacing s on every iteration, a move at the brace conflicts
with take(s) below the loop only on the exit. With the call deleted
the move should work. A body, test and following statement on the
same line must still give three distinct answers.

## Where agreement is weak

In addition to the shared answers of 2411, loops share the cut
convention, the finite comparison of arrival states, which
substitutions are relevant, the grouping of arrows with their
origins and the reading of “next”. The compiler supplies operations,
edges, issue points, invalidations and regions. It does not supply
an English sentence or a partition of visits for the drawing.
Recheck edges, complete alternatives, closing order, links of
actual suppliers and the destination of a need independently from
the compiler visits. Recover support for ink, links and words for
each operation and each arrow. Test changes to a common assumption
on both sides too. Even a perfect comparison cannot prove the
completeness of the partition if both readers discard the same
distinction. Compiler edits test permissions. They cannot validate
a reason when two different reasons give the same answer.

## Predictions before running the new table

Use a mutable String and a Copy control. Put a use before the
loop, in a test, just before each jump, on the way past each
conditional jump, at ordinary completion and after the loop. Use
the old value by reading, a short shared borrow, a short exclusive
borrow or a move, or replace it. Keep a separate series for an
address still needed on one of those routes. Code following an
unconditional jump has no arrival from that jump. The false test
can skip the body. A plain loop has no such exit.

* Expect short reads and both short borrows to work with an owner
  in place and no competing loan. With a shared loan needed later,
  expect a competing mutable borrow, move and write to fail. With
  a mutable loan needed later, expect direct reads to fail too.
* Expect a repeated move to fail if any route back can use the
  old value before replacement, even at the same call. A move on
  the way out cannot by itself be repeated. A use below that exit
  can still fail. A replacement following an optional continue
  cannot repair the move on that continue.
* A value first supplied only in a while body cannot be assumed
  present after the loop. With a plain loop and a value supplied
  on every break expect the later read to work. Closing a fresh
  local on an interrupted arm must not drop it again on arrival.

Check the exact small programs against the pinned compiler in
edition 2024 before treating these predictions as evidence.

## Paying once for a visit

The saved prefix supplies the identities used by the current visit.
It does not put copies of its events in this visit's columns. In
particular the reference at the test can already have lost its
permission. The loss has a cause before the first event of this
visit. Reconstruct the state at this cut, retain the cause, and
draw the loss mark only where the conflict actually occurs.

* On an edge into another entry carry every open issue. The
  witness reader reconstructs inherited issues from the complete
  prefixes and the obligations of their continuations. A newly
  issued loan has its local creation date. A carried loan is
  present at the cut. A use keeping either alive may lie on a
  different piece. Its absence from this visit's list of ends
  gives no date on this visit.
* At one use two loans with the same spelling can both end.
  Preserve each payment and its own issue identity. Give the
  owner a dot on the paying visits and link an address back
  only on the subset with that sender. The drawing intersects
  those sets with the visits paying another loan from this site
  at the same date. The reader finds peers by checked end and
  issuing range in each local history, then counts separately
  for each end and each arrow. Alternatives alone do not make a
  joint end. See `keep_two_addresses` in
  [borrow_kept_by_a_copy](86/borrow_kept_by_a_copy.rs).
* An insertion inside a line has its own byte. Its owner,
  demands and prior conflicts refer to that cut on each arrival.
  The reader reconstructs the margin independently from statement
  boundaries. An edit at the line start would answer a different
  question and can even land outside the function.

## Leaving the body

There are two orders to preserve. The source tree decides which
arms enclose a jump. Each arm still has a structural end. The
active paths at the next instruction exclude just those that
jumped. A name can leave through either brace or jump. Index
its departure by visit and name, and require at most one date
for that pair. The inverse gives all names leaving at a date,
in the reverse of their declaration order. Use it for scope
ends, drop triangles and the end of storage. On resumption
the false test and all targeting breaks share the column, but
only false tests pay the failed-test entrance. A break does
not owe a receipt for a condition it never tested again.
