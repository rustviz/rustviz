# Which String ends at the semicolon?

[cover](45/unkept.rs) writes a line to the console and formats
two more strings on each visit. Each `format!` borrows `title`
and returns a fresh String. Its statement ends before the next
operation. Read the triangles on 3, 5 and 8. Which of these
statements is reached on both ways?

## Rule

Use [44](44-not.md). A statement ending in `;` can discard a
whole result as on a single path, with the same checking of
the expression in statement position. For example `format!`
itself can be such an expression, as can a call receiving a
result from a choice. A non-unit choice itself still needs one
of the destinations of 23–30. The special shape of 28 remains
unchanged.

## A through C · One consumer

For a fixed visit, apply the rule for discarding a result to
each complete statement in the entered blocks. We need keep
just one additional piece of information in the typed program,
the type at each such semicolon. Nested statements give a
strict order by increasing end position. The inner result is
discarded before the outer expression can finish. Distinct
successive statements have distinct ends even on a common row.
Removing the unentered bodies preserves this order.

Every receipt from a statement like this has exactly one
consumer. For a whole with drop glue, this consumer destroys
it at the end of the statement. For example the String in
[send](45/the_semicolon.rs) on 5 is the result of `wrap`.
The value on the chosen leg supplied an argument, which
was moved into that call. In [later](45/the_semicolon.rs)
the inner statement ends on 12. The result from 14 belongs
to the enclosing statement, and so ends on 15. For a whole
without drop glue the consumer just ends the private storage.
In both cases taking the operand can still move a named value.
In `last_copy` that happens only on the first arm.

The statement result itself has no editable name. The breaks in
the expression and the obligations for its operations remain
those for evaluating it as an operand. After the semicolon all
those operations, including the end of the result, precede any
new break. No result in this class retains a loan of a local
through the end of the statement. In particular a print needs
the name only through the sink, by [42](42-print.md).

## D1 · Dates and payments

[The compiler reader](../src/steps/replay/outline.rs)
collects the statements independently by entering the blocks
on the selected route. Compare with the ordered subsequence
above, taking the statement extents from the compiler reader's
own list of blocks. A drop requires the value in the compiler
place. Storage death without destruction can pay only for a
result without glue. As in the straight case, require an
actual supplying operand inside this statement. The result of
a block can pass through the closing brace, which contributes
no different producer. The ordering argument fixes the
association even when a statement contains another statement.

## D2, E and F · Statement identity

Extend [the occurrence alphabet](../src/steps/audit/contract/basis/blocks/order.rs)
by the two possible consumers of discarded operands. Require the
specific operation supplying this expression, whether it owes
a destruction, and the end byte and row of its own statement.
Take the ordered union of the typed semicolons from the visits.
It equals the written list since each admitted statement is
reached and the type is unique. Thus neither skipping an arm
nor confusing two results with the same type on the same row
can pay the debt of a missing consumer.

Number just the temporary columns requiring a drop, in that
global order within each function. Each visit uses the numbers
of its own reached statements. On all other visits those
columns have no changes. Each such column starts at its
supplier after any choices in the operands, and closes before
any following choice. Hence it has no split, and a lookup or
permissions question never refers to it. This is the
short-lived column of the straight construction. Its connecting
line is always pale. In particular the list of changes used for
the ink must extend to **all** the columns on the page, even
past the saved and tested results. It has a filled triangle even
within one arm. Every arrival at this particular
dot owes the destruction. Compare the return of a tested value
in [32](32-tested.md), which can cross a dispatch itself.

The two mistakes in the opposite directions are checked by
[swapping consumers on one visit](../src/steps/audit/tests/paths.rs)
and by [reading the numbers and supports](page.rs) at
every such triangle of `cover` and `last_copy`.
