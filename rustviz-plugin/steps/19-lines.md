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
