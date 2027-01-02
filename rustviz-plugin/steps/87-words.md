# Which use belongs in the sentence?

A brace can keep a loan alive for a use that need not happen on
every way out. After a `while` body the same reference can be
read on the way around or after leaving. A `loop` might read
the reference on every visit. Decide which statement is justified
before composing the hover.

There are three independent questions.

1. On which body departures does the owner still have this
   restriction? The existing hold on each issue, with the
   actual receipts substituted at the edge, is the evidence.
   Only complete coverage licenses “stays borrowed here”.
   A proper subset licenses “may stay borrowed here”.
2. Which operands can require it? Keep the actual holder, use
   and position from each departure. This includes a caller's
   lifetime when there is no future source operand. Retain the
   links to each call and operand even when naming only a line.
3. Which of these source uses is certain at the next visit?
   Take the intersection of the dates of reads of the incoming
   reference over all ordinary continuations reached by returning
   to the head. A date here means a holder, line and position
   (test, body or following code). Stop considering a receipt
   at the first new assignment to its slot. A date in the
   intersection is in every next piece. Any other named use is
   possible. A first use after the body
   can follow a decision to leave. An unconditional read in
   the body of a plain loop is certain. These statements concern
   the compiler's ordinary paths. No condition is evaluated or
   repeated in a tooltip.

The drawing can collect the visits of the operand as it
enumerates the operations. The reader should start instead from
the compiler's branch and destination records. For each proposed
date ask whether any next row has a replacement first, or
lacks a use at that date. If so, “is used” is too strong.
The presence of one operand in the future-use set alone does
not settle the question. A union can erase the missing row.
On L7 of `87/same_line.rs` different arms read the same r on
the same line. That line is certain, though neither call is.
On L13 a read at the test and a read inside the body have
different positions. Only the former is certain. On L22 the
spelling r is certain, but it need not be the r that arrived.

A proposed move has two different sorts of witness. The edit
itself can come round again, with no new value in between.
Alternatively a written operand needs the old value. Reserve
“would move it again” for an actual moving operand. Check the
move mode in the independently reconstructed event. A read or
a borrow does not become a move because an earlier edit moved
the value. Keep the separate positions at the test, in a body
and after the loop. A later move in the next body can name
its line. The position after the loop cannot name another iteration.

## Predictions

The pin accepts a reference read on both ways out of a test,
a reference read in a plain loop, and a shared borrow needed
only on one branch. A write to the owner just above the brace
in those examples should fail. Expect E0382 for an unrepaired
move repeated in the empty body or followed on returning by a
written take. A new borrow before the same move can also be a
valid reason for refusal. The edit, old drop and ordinary
arrows are unchanged. The only page changes should be the
words at a brace or on a move restriction and the copies of
those words the browser reads.
