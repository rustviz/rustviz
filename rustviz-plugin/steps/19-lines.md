# Which line does a sentence name?

In [through](18/store_tracks.rs) the page once said “What p points
to was reassigned on L8”. That dated the write by the call.
The next version said L7, where rustc underlines `*p` for E0506.
But a use of `old` inside the right operand still works. The
[write and its triangle](19-rows.md) belong on L9.

## What a number means

**A number dates the act being described.** The link shows
the student which part of the program to look at. A diagnostic
can cover just the place or the whole expression. A number
can fall inside that span and still be wrong. The [assignment
tests](page/lines.rs) check the underline against the compiler
and the date against the end of the operation.

* A move happens at the name. A read through a star needs its
  operand. A write or update needs its whole right side.
  A replacing drop uses that same date. Follow the installation
  on that dot to recover the target for both. This applies at
  a statement break and between edits.
* A scope ends at its closing brace. A declaration with a
  semicolon takes effect after that semicolon. A destruction
  of a temporary cites its terminator. A handoff **from** a
  block cites the supplying dot inside the block.
* A reservation can permit a read up to activation. “Once the
  arguments were ready” cites completion of the argument list
  even when the receiver and method are several rows earlier.
* “Ends” and “isn’t used after” describe the [last demand](19-answers.md).
  In [send](11/arguments.rs) rustc underlines the input on L7.
  The call holds it through its last input on L9. Ending the
  loan on L7 would license an invalid edit inside the call.

**What if one dot stands for several acts?** In
[print_price](17/last_loan.rs) the page groups the borrows at
the end of `println!` on L28. Rustc already refuses `&old` in
the last input on L27. The explicit use of `price` on L26
has begun the borrow. In [captured](19/call_ends.rs) the name
in the format string is borrowed after the explicit inputs.
The same edit then works. Keep both underlines. Date the call
by its end and say so. For this wording the reader requires the
actual formatting call and its completion. The [two compiler
tests](page/inside.rs) distinguish the cases.

## Which declaration explains a pointer?

In [external](17/surviving.rs) `q` points to the caller’s object.
The older link stops at the borrower `r` on L43. The last
issue in a chain can itself use an address handed down from
the parameter `p` on L40. Use the same object as for a write
through this reference, following the supplying receipts to
a value or a parameter. The indices decrease. The independent
reader has already recovered that object in its table for
stores. A description of the type alone cannot distinguish
two inputs of the same type.

## The last operation using a reference

For `*r = join(x, 3)` the previous page could say that the mutable borrow
ends on the line of `x`. Rustc rejects `{ let _ = &mut s; 3 }`
in place of the second argument. A release that early would
grant the edit. The link to the pointer and the rejection of
an attempted use of an older borrower can both be correct.

The [row of the dot](19-rows.md) makes a claim too. Give each write
the complete right operand in both histories. The source walk
knows the expression it evaluated. The instruction walk pairs
this particular installation with its destination in the compiler's
list of writes. Compare the extents even when no sentence needs
one. Put its effects on the row of its last token.

Here is the complete list of dated forms in the straight-line
[grammar](../src/steps/words.rs). The act can have an
earlier or later mark than the line on which one reads about it.

| Sentence or part of one | Source of the date |
| --- | --- |
| Moved, including into a call, behind another name, or at exit for either a String or another value | Access at the move operand |
| Gets the reference from | Access at the supplying operand inside the block |
| Can’t use, can’t extend past | Date of the conflicting operation or closing mark |
| Borrowed by the call that ended | End of the formatting call |
| Out of scope, dropped | Closing brace or terminator |
| Comes into scope after | The declaration semicolon |
| Once the arguments are ready or were ready | The closing delimiter of that argument list |
| Borrow ends, on a line or a connection, and isn’t used after | Completion of the last demand |

The last row is the only one needing a choice among operations.
Take [U before limiting a return to the lifetime of its
column](19-answers.md#c--two-dates-for-one-issue). For a [demand](../src/steps/page/describe.rs)
the witness for the underline and the end for the sentence travel
together. A name completes at its token, a copy through a pointer
at the end of the operand of the star, a call at the argument
close, and storage at the closing brace. The rows of a copy and
a completed argument list already denote these boundaries. They
have independent checks against the delimited expressions.

A write or update completes at the end of the right operand, as
does inspection of a newly received reference. This includes
parentheses around that operand, excludes parentheses around
the whole assignment and excludes a following semicolon. Neither
a preceding drop nor the implicit read in an update can be the
final demand. The store itself still needs that pointer. The
[page reader](../src/steps/audit/contract/basis/blocks.rs) pairs
each written target with its own operand again and checks the
row from the final byte. Shortening the operand in both histories
fails this check. The intervening ink remains subject to the
[delivery rule](delivery-proof.md). A mark for an earlier input
does not give a date to the write.

Read the printed number separately in the installed page. Match
the operand, punctuation or operation in the original text. Use
compiler spans for the acts they identify. A span for the use
of a receiver can precede its operation's end. Test the boundary
itself with two [controls](91/borrow_ends_after_the_write.rs) in the same statement, one trying the
owner inside the final operand and one after the completed write.
Change just the printed number, retaining all good links, and
require rejection for each family.

There is another limit on diagnostic labels. In [handoff](17/handoff.rs) rustc
can blame a method on the recipient of a moved pointer, even for
an edit before the call. It still rejects the edit. In this case
also enclose the operand of the transfer in braces, check the
unedited control, and require E0382 at the edit with the move
label on that operand.
