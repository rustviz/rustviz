# Another address on the right

Take [the rule for replacing a reference](68-receipts.md) and
[the two consumers](80-short.md). Suppose a block to the right
of `&&` assigns a new address to a reference `page`. Reading
`page` after the expression uses the new receipt only on the
visits entering that block. The former receipt still has a use
on the skip. Its demand may end on entry to the block even before
the assignment. A reference already supplied as a call argument
has a different reason to stay live. The call still has to use
the saved value on **both** visits.

## Why the same test for added reads applies

Erase the determined letters from the words of 80. Any two
different words first differ at a real switch. Indeed the
determined answers before the first such switch are functions
of the common prefix. A later determined choice can decide
whether the proposed line is visited, but cannot be the first
difference. Conversely at the first different physical edge
the polarity and operator fix the two different letters.
Thus the prefix, incoming definition and two entrances needed
by the added demand lemma in 68 refer to the same dispatch in
both representations. A last load at this switch and a release
on just one exit retain the two positions of [68](68-entrances.md).

The interval argument also needs the actual order of installations.
A write of a reference, including one in a block, uses the
ordinary evaluation and store rule. The only early deliveries
of 80 are of a ground Boolean that holds no loan. The private
ends of [81](81-temporaries.md) in a switch exit cannot mention
or define a named reference. There is no intervening insertion
point. Thus every stop of backward demand at a definition
and every conflict on a named base still has its original order.
Use the whole set of visits to each break even for a use which
would see the new receipt on just one of them.

For a loan of an unnamed receiver keep all compiler checks.
Its source has a private local identity and no named receipt.
Such a pointer is used immediately as the corresponding call
input and never installed in a named slot. It contributes
neither a declaration edge nor a replacement of a named
reference. It must still occur in the reserve, region, uses
and losses of that visit. In particular an earlier named
argument cannot borrow the witness of a later temporary.

## Examples to try before changing the reader

* In `choose_page` the read after the join needs the old
  receipt on the skip. On the right it uses a new one.
  Updating the first number just before the replacement there
  should compile. Updating it before the expression should fail.
* In `earlier_input` the first argument has already taken
  the original reference. Updating its source on the right,
  even after changing the name, should fail until the call.
  The independent loan for `is_empty` is on that side only.
* In `change_score` the choice changes a mutable pointer and
  leaves an earlier reborrow in use. The read of the pointer
  after the reborrow ends should work on both ways.
* In `two_uses` the added read after the expression should
  fail as in `two` of 68. On one visit the earlier demand
  supplied by the skip and the new demand supplied by the
  right side bridge the use of an intermediate reference.
  Remove that intermediate use and the same addition should
  compile.
* In `both_ends` the test reads through one pointer on every
  visit. It bypasses the only use of a second on the skip.
  The loss at the load is common, the one at entry belongs
  to the skip. The known answer at the following `if` cannot
  pay for either.

## Checking these examples

With the five [examples](82/page_numbers.rs) joined on 9703a69f8
the page had 2, 2, 2, 3 and 3 visits. I also tried the edits
above making both number inputs mutable. The pin confirmed the
predictions. In `earlier_input` a second surprise is that changing
**second** after reassigning page fails too. Its loan reaches
the lifetime of the formal input even though that input contains
the address of first. The page should still show first as the
object actually passed.

## A reference in front of the switch

Three more premises of the former rule for a call need revision.
The spellings on a full page can be kept.

**A saved address need not have a local loan.** In
`print_text("New", a && b)` the page omitted the function
as unchecked. The compiler accepts it. In the instructions the
literal is assigned to one slot and reborrowed through a second,
the actual input, before the switch. A shared input parameter
likewise supplies an adjustment `&*p` without issuing a loan.
I had expected a direct Copy. In both cases the private address
can wait even without a holder of a loan. Require a definition
of the private slot, the one formal input verified by the full
call check, and an interval ending at that call. Every address
waiting across a switch must have such a consumer. The private
slots have unique definitions. So membership in this set and
liveness at the switch suffice to identify the consumer. This
test is separate from collecting demands of old loans.
Never invent an issue or a local name for the literal.

**An older reader can go away on a skip.** In
`let score = &*points; record(points, ready && good(score));`
the compiler permits the shared borrow to last until good
on the right, and through the dispatch on the skip. Previously
the page stopped building at the missing last use on that skip.
The reservation coexists with the same earlier reader on both
visits. Give each loan the end *position* of 68. Take earlier
shared loans of that base whose actual ends follow reservation
and require each to end before activation. To recover who
requires them, intersect their independently reconstructed
demand intervals with the reservation at its start, including
continuations reached through a later switch. A holder has to
be needed at that point. It can have no further use on this
visit. Conversely every such need counts. Its upper end on
the base cannot exceed the actual restriction end. This
also applies to several simultaneous readers and to a lifetime
demand through a different pointer.

Link each contributing receipt to the last actual use during
evaluation of later inputs, when present. Link its loan to the
end on the visit, including a selecting entrance or a replacement.
Union those links at the reservation as for other call marks.
Every possible later use witnessing departure occurs on some
other continuation with the same prefix. The entrance end
links to the missing uses as before. The statement about the
reservation only asserts that the shared restriction ends before
the mutable use. There is no statement break at activation.

**A changed base need not cancel activation.** With
`record(p, ready && { p = &mut second; true })`, rustc accepts
the assignment. The page withheld a drawing because the
reservation was absent from the active loan set just before
the call. The call still consumes its saved operand. Its base
restriction can have been killed by the primary effect of
assignment to p. Require the restriction in Borrows exactly
until that end and the saved operand right through activation.
An absent reservation needs the precise earlier definition
change, its kill and full continued demand, as in 68. This
exception does not apply to a direct owner. Verify the entry
in both activation indices in either case.

The place checked at activation by `check_activations` on the
pin is still the original **syntactic** place. Require the
absence of every other loan of that place at activation, even
on a visit where the old restriction was removed. When testing
a proposed statement, the activation can therefore still be
an obstacle for a later loan through the new value of p.
The actual input is the private operand with the old chain.
The effect on the contents goes to the object selected by
that chain. The earlier release on p says only that its old
borrow no longer restricts that name. The ground loans and
any other requirements keep their own ends.

## Which visits cross the change?

In `replace_earlier` a loan to r precedes the reservation.
On the skip an extra read of r at the end would reach the
activation. On the right the replacement removes that very
restriction. The page checker first reported just a readable
stroke on the right below the call. Rustc rejects the read
with E0502, and accepts the same edit if the block is made
unconditional. The earlier drawing had already split the
common stroke at the return. The reader had cut only the
visits bearing the returning mark.

A release has two sets in [34](34-joins.md). Only the owing
visits bear the mark. All the visits crossing its position
share the physical stroke. This applies equally on another
column which loses permission here. Split that stroke on
the entire latter set and remove access on precisely the
visits showing the conflict. The other visits pass unaltered.
Meet these accesses, including for incident slopes at a later
decision. This is the same rule used for the released column.
The witnesses of a conflict and the checks of its position
are unchanged.

## Which mark dates the start of a call?

A previous description of the loss of an address said that
the reservation always had a returning arrow. Try the following
variant of earlier_score in [record_score](82/record_score.rs).

    let mut page = &mut first;
    let mut saved = &other;
    record(page, ready && {
        page = &mut second;
        saved = &*page;
        read(saved)
    });
    // read(saved);

The new loan on the right can end after read. Adding the last
read gives E0502 on the call to record. I checked this both
with and without the skip. The old page could find no return
on page for the right visit. The assignment had removed that
restriction. An earlier dot for the assignment cannot date a
conflict at the later call. In fact the loan about to be
invalidated had not even started at that assignment.

Use the existing function sign, “The call to record starts
here.” A call needs this date if on some visit a receipt loses
access at activation and the corresponding through restriction
has already ended. The obligation belongs to that one written
call on all visits, as with a calculated read of 80. The
history already has a unique completion operation immediately
before the result of this call. It is later than every argument,
close and join in the argument list. No editable line occurs
between activation and return. Put the sign at that operation
before its releases and distinguish it from every argument and
result on the same line. Link the function and the reserved
inputs. A changed base has consumed an earlier end instead of
its usual end at completion. That pays for the new track in
the call's bound, which already counts all inputs there.

When a reservation through a mutable binding causes a loss,
say that rustc **checked** the place for a mutable borrow at
the call. Saying that the new target was actually borrowed
would be false. Retain the earlier reference read and its
address as the supplier. Intersect the strokes separately
from the certainty of the call as in 34. The extra question
about a last read is the same on the two visits. It is the
first conflict on only one of them.

For the inverse, recover the reserved argument on the slot
of the conflicting loan, including all primary changes to its
base and the call which consumes its operand. Locate the first
loss on each receipt. If its ordinary date is missing, charge
the whole call occurrence, then require just that sign and its
links at the measured completion. The call and all its
activations are checked even where a sign is unnecessary.

## Results on the pin

[First arguments](82/first_argument.rs) draw with no notice,
including the literal and the argument whose original address
must wait through an assignment. In
[record_score](82/record_score.rs) the ordinary release on
the skip dates the conflict in `earlier_score`. No extra sign
is needed there.

[Later readers](82/later_reader.rs) show the new sign on
lines 16, 26 and 37. The read in the block before line 25 is
permitted. An added read at 27 or 38 is rejected with E0502.
Assigning a new value at 27 is permitted. In the last function
the earlier address has a use even after the call. Another read
at 49 also compiles. Those answers, including the loss on just
one incoming receipt at 27, are checked against the pin. The
page reader refused copies with the sign removed, its row
changed to the row of the assignment, the wrong source,
“ends” in place of “starts” and a claim that the address checked
was actually borrowed. These are examples of the argument and
checks of the pinned lowering. They do not establish that every
edition will have that lowering.
