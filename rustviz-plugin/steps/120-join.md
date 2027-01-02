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

## What can be shared

Use ordinary supports **within** a piece. Use the successor
relation **between** pieces, including at an empty match arm.
The ordered list extending the visits' orders may interleave
a step after a break with the last body step of another visit.
For a plain loop classify a position by whether its own visit
already paid the jump. A structural join belongs to the part
where it split. For a while the failed test can owe a contact
on a proper subset of the resumed column.

The loop needs the equivalence in [86](86-while.md) even with
two written alternatives. Without it, returning to an unchanged
state adds another visit forever. Equal incoming states can use
the same next piece. Keep the return edge of each arm, even
when two continues have the same successor instruction. The
reader gets a direct successor from the instruction immediately
after the common prelude on extended compiler walks. It checks
dates at the boundary against this header as well as dates
inside the current piece. The present limit of 64 represented
ways remains. The loop closure does not coalesce ordinary
sequences of independent forks.

There are two further distinctions in the checks.

* Rustc can erase a call after an unconditional jump. The written
  family still includes the declaration. Obtain its function
  type from the typed expression when no terminator supplies it.
  The page check reads declarations independently, including
  their lifetime bounds. Neither the declaration nor its printed
  source contributes an instruction, an edit or a mark on the
  unreachable suffix.
* The span of StorageDead can still point at the closing brace.
  The jump lies on a different row. Check the lexical extent
  against the former and the abandoning edge against the latter.
  A later transfer from a containing block has its own anchor.

The page builder and the publication check both rely on the
compiler and its source spans, syntax admitted for one loop,
the chosen equivalence of entries, the vocabulary of claims,
and the interpretation of the key. A wrong convention, an
overly narrow admitted language, or an omitted distinction in
that equivalence can agree on both sides. Missing roles in the
compiler walk, changed jump targets, wrong cuts and wrong
supports have independent checks. The compiler edits can expose
a permission mistake even if the two sides agree about the mark.
They cannot decide the English reason. Test that with changed
uses, dates and links and by reading the pages.
