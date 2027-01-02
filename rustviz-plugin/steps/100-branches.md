# Which part supplied the value?

[Two literals](100/which_word.rs) go to `push_str`. The if
block supplies one and the else branch supplies the other.
In [choose](100/nested_number.rs) the outer expression is a
match. Two of the numbers come from a nested `if`. Only the
last number is supplied directly by a match arm.

## A–D · Start at the occurrence

The [transfer](96-arguments.md) retains the supplying
occurrence even when the final move is after the choice.
For a scalar call in a suspended assignment its token is
inside the final expression. The chosen bodies containing
that occurrence form a nonempty chain. Bodies of different
alternatives do not overlap. Descending to a selected result
can add a nested body, and a test in another operand cannot
contain this supplier.

The [writer](../src/steps/page/describe.rs) reads the last
such body in dispatch order. The [independent obligation](../src/steps/audit/contract/results.rs)
takes the smallest enclosing choice with a selected body
containing the occurrence. Both procedures therefore identify
the same part. The row of the eventual delivery can be outside
every such body.

## E–F · Name the supplying body

One [sentence](../src/steps/words.rs) serves both a result
column and a receiving call. Its subject is the if block,
the else branch or a match arm. As on a branch label, the
first block of an `if let` is an if block. The [text check](../src/steps/audit/speech.rs)
requires the subject, value type and destination. The
[installed check](../../rustviz-lib/tests/common/page/dates.rs)
starts at the linked token in the parsed program.

In [equal](30/one_row_arguments.rs) all four occurrences have
the same type, value, callee and row. Each sign still needs
its own visits and the right subject. [Changing that subject
or exchanging the links](../src/steps/audit/tests/paths.rs)
is refused. A named operand keeps its ordinary transfer
sentence. This rule does not introduce a new sign for it.
