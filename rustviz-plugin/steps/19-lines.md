# Which line does a sentence name?

In [through](18/store_tracks.rs) the old page says “What p points
to was reassigned on L8”. The underline is on L7. On adding a
read of `old`, rustc reports E0506 at `*p` on L7. It is possible
to read `old` while evaluating the right side, before installing
the result. The arrow and triangle still belong down on L8.

## The mistake

We checked three things. The two histories agreed on a track,
the reader found the assignment at that track and checked the
sentence against its row, and the edit test required the compiler
span to cover the linked target. All three held. Both readings
had chosen the date for **placement**. The edit test recognised
the verb but ignored the digits after L.

## A rule for a citation

Choose the witness for the stated fact. A named access cites
the token of the place accessed, even inside a larger expression.
A boundary cites the point reached. A span covering both lines
of `&mut
    book` includes the token on the second. A span can
also include more than the token, as for `count += (1)`.
Requiring the first line of every compiler span would fail.
Checking only that the date falls somewhere inside it could
still admit the right operand of the update.

* A move, read or conflicting borrow names its operand. A write
  or update names its target. A replacing drop can precede the
  installation, with a construction between them. Follow the
  installation on that very dot to recover the target. Use this
  same witness on a connection and at a statement break.
* A scope ends at its closing brace. A declaration with a
  semicolon takes effect after that semicolon. A destruction
  of a temporary cites its terminator. A handoff **from** a
  block cites the supplier inside the block.
* A reservation can permit a read up to activation. “Once the
  arguments were ready” cites completion of the argument list
  even when the receiver and method are several rows earlier.
* “Ends” and “isn’t used after” describe the [last demand](19-answers.md),
  in evaluation order. It can be a complete operation. For example
  in [send](11/arguments.rs), rustc underlines the first input
  on L7 when describing a later use. The call holds it through
  the second input on L9. Ending the loan on L7 would license an
  invalid edit inside the second argument. Distinguish a use of
  a reference from the end of the operation needing it.

A citation is independent of the drawing row. In particular a
conflict check has no use for the height of an assignment. Take
the token once, use its line for the sentence, and carry that
same token to the links. In the other direction recover the
conflicting token from the checked event and look up the line
from its byte position in the original file. For usable edit
diagnostics also compare the **printed** number with the span
for that operation, on the correct side of the diagnostic.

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

The row of the dot is chosen for a transfer. The last delivery
or the position of a calculation can constrain that drawing.
It need not be the source position of either the target or
the end of the operation. Keep the dot. Give a write a second
witness, the complete right operand, in both histories. The
source walk knows the expression it evaluated. The instruction
walk pairs this particular installation with its destination in
the compiler's list of writes. Compare the extents, even when no
sentence needs one.

Here is the complete list of dated forms in the straight-line
[grammar](../src/steps/words.rs). An access cites the place
named, a boundary the point reached.

| Sentence or part of one | Source of the date |
| --- | --- |
| Moved, including into a call, behind another name, or at exit for either a String or another value | Access at the move operand |
| Gets the reference from | Access at the supplying operand inside the block |
| Can’t use, can’t extend past | Conflicting access at the linked place, or the scope or activation boundary below |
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
[delivery rule](delivery-proof.md). An early transfer dot on its
own grants no edit.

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
