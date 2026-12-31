# When a name gets the new value

In [flip](29/flip.rs) there are three questions about `r`.

1. When does the borrow in this program end? At its creation.
2. Can we still copy `r` before `false`? Yes, and likewise
   before `true`. That edit would extend the borrow.
3. Can we copy it after the assignment? No. On *both* visits
   `c` receives a new value after the join.

This refines the drawing and the inverse of [29](29-stored.md)
and [reading a name](29-reading.md). The class, compiler premises,
histories, ordinary visits and interventions of A–C are unchanged.
In particular the cause in question 3 is the first incompatible
operation of [the conflict lemma](29-conflicts.md). It is
distinct from the end in question 1.

## A–C · Three positions of an assignment

Let `W` be a write to a named place and let `S` supply its
input. There can be three distinct positions.

* The left token identifies **which assignment**. This is
  where rustc can point in a diagnostic about reassignment.
* `S` provides the new value. There can be one such event per
  arm. A literal can supply the result just as a move can.
* The old value, if any, ends and `W` installs a new receipt.
  In particular an empty place and a replacement without drop
  glue still have `W`. The common write to `c` in `flip`
  occurs on L12. Its assignment is the one on L8.

For an older reference take the earliest conflict in visit
order. If this is replacement, use its actual position. With
a replacing drop the drop precedes `W`. Otherwise the write
itself supplies that position. In [change](29/ticket_back.rs)
the middle arm already moves `s`. That earlier event wins on
that visit. In [set](29/which_assignment.rs) it is the *inner*
assignment that wins on the first visit. Sorting the lines
of an explanation takes place only **after** choosing these
occurrences, independently on every visit.

In particular a use in the right hand side can precede the
conflict even when written on a later line than the left token.
Conversely a use before the end of a right hand side can follow
a conflict, as in the first argument of [wait](29/after_s_moves.rs).
Thus neither the textual position nor the position of the
supplier suffices to decide an intervention.

## D1 and E · Dating a dot

Associate each dot of one visit with the events it records,
before identifying the visits by written occurrences. Include
the [installation index](../src/steps/page/model.rs) at every
receipt, the old destruction at a triangle, the occurrences
of the captions, and both endpoints of a combined borrow and
return. This relation need be neither injective nor functional
on dots. The following property suffices.

**Lemma.** Every first conflict of a preceding reference in
scope has a dot. All dots representing that occurrence are
on one track.

* A move or immediate mutable borrow has a source dot. A
  close has the dot of the departing owner. A reservation
  incurs a conflict at activation. Its separate return dot
  or its combined call mark gives that track by 16 and 25.
* Every replacement has a receipt. In an immediate transfer
  the receiving dot can use the supplier's caption, with the
  same row on both ends. A constant or calculation has its own
  installation. A completed construction can share its last
  input dot only for a fresh destination on the same row.
  The write still has its own index. A replacing construction
  retains the old destruction on the receiving dot, including
  the tuple order of 13.
* For a saved choice the supplier at the arm and the receipt
  at `W` are separate. The grey dot closing a separate result
  column and the dot on the named destination are the ends
  of one transfer at `W`. For a result sharing a column there
  is just the dot changing that column to the new occupant.
  A replacing drop is on the receiving dot, as above.

The list covers the presentations of a write. A track can
combine payments, but a receipt cannot join a dot already
there in that column. A later compatible payment preserves
the installation and destruction indices. In a transfer
the dots of the two endpoints share the arrow height.
This proves the lemma also after packing.

For one path [read off the heights](../src/steps/page/layout.rs)
of this relation. For [several paths](../src/steps/page/branch.rs)
first associate the losing reference with the main occurrence
on that dot, on the individual visit. In particular a preceding
drop caption might be present on only some visits to the write.
The main occurrence is present on every one. Join by occurrence
as in 21, marking the reference as affected in an arm if that
arm contains its loss. On an already joined continuation the
set of references to mark is the union. A reference marked
earlier already has dashes. Repeating that state on the common
stroke is harmless, since a lost receipt cannot become usable
again and there is only one supplier of that reference. The
separate family of 28 has no such conflict before the use.

Consequently a loss inside an arm calls for a fork on the
reference even when no one reads the reference there. A loss
only at the common write calls for none. This last case is
exactly [count](29/count_again.rs). These conclusions concern
the strokes **between** questions too. At a break the original
answer is still required. Before the occurrence the reference
can still be used subject to the earlier lookup rules. After
it, any path through the break on which that receipt was lost
prevents its use.

For the words of a replacement identify `W` by its left
token and cite the line of that token. The rule is the same
for [a call and a copy](29/two_rows.rs) even when evaluation
ends on the next row. Retain every selected occurrence in
the links, including when two statements on one line need
only one date in the words.

## D2 and F · Checking where the change occurs

The reader already assigns the [dates of the changes](../src/steps/audit/tracks.rs)
from the obligations of each visit. In particular, the named
write is a change at its own index. The history supplies its
destruction obligation separately. An immediate supplier
and a saved result have different consumer checks. Projecting
to an arrow or a combined dot never replaces the order of
those obligations. The inverse requires the event, the ends
of the transfer and the triangle at the corresponding physical
height. It requires each reference stroke on either side of
that height, including its split and its join, and the full
answer at each editable interval. For a replacement it checks
the owner, the intervening operations up to the receipt
and the left token on that write. This fixes the underlined
occurrence and the cited line independently of the drawing.
The lemma gives all the required marks, and only those marks,
for this additional way of presenting a receipt.

In particular, a second fork made on account of a private
supplier, or dashes starting at a literal, cannot satisfy the
inverse just because the permitted edits agree. And erasing
the first conflict in one arm while leaving a conflict in
another arm cannot be justified by the joined answer alone.

## Explaining a reservation

Consider a direct reservation `P` of a whole owner `x` and
the activation `A` of that receiver. In [add_size](29/until_its_turn.rs)
`P` precedes the read of `r`, while `A` follows the return
of `size`. This order is the reason a live shared loan can
overlap `P`. The reservation still permits reads. The
activation requires exclusive access.

A name belongs in this explanation if its current local receipt
already exists at `P` and a read of that receipt during the
arguments demands a shared issue on `x`. A copy that supplied
a later name without itself being needed in the arguments
belongs on the chain of links only. A borrow first made in
the arguments could not have overlapped the *start* of the
reservation. In [same and separate](29/two_waiting.rs)
there are two demanding names on each visit to `push`, but
in the first case they refer to the same loan.

Here is exactness of the test. A read of such a receipt
requires its issue continuously from before `P` through that
read. Conversely an older loan of `x` still live at `P`
must have some demand later. Its demand cannot survive `A`
by the conflict lemma. An earlier operand saved across this
call could only be consumed by a surrounding call, after
`A`, which rules it out. In this class an older direct
shared issue is therefore carried by a named receipt.
Follow the chain of demanding copies back to the first one
already present at `P`. It is read between `P` and `A`,
including a read through formatting. The same argument applies
to each such name. The active mutable and reference-parameter
cases cannot add a shared issue on that direct owner. No arm
entry intervenes within the arguments in this class.

The writer scans forward from the reservation, retaining
the last such read of each name. Link it to that read, the
last demand of the loan (which can be a later call), and
the chain to the original borrow. The [inverse](../src/steps/audit/contract/reservations.rs)
starts with **all** earlier loans on that place ending after
the reservation. It requires each to be shared and to end
before the checked activation. It scans the operands backwards
and requires that the set of issues reached through the
demanding receipts equal that entire set. Order the names by
binding and apply the supplier argument of 29. Require these
words and these links on both the arrow and its dot. With no
such name, only the general rule for a reservation is needed.

These arguments use the single-edit convention of B and C
and ordinary returning evaluations. The comparisons of
[visits](stored.rs), [pages](page.rs) and
[altered explanations](../src/steps/audit/tests.rs) exercise
the distinction between a location, an occurrence and a line.
They do not prove that a reader will recognize it unaided.
