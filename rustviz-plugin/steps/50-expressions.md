# What does the argument say?

In [length and together](50/print_length.rs) the vector, the
decision and the method all work. The obstruction in `together`
is the expression in the last `println!`. Moving that expression
into the initializer of `n` gives `length`. The formatting borrow
can then refer to a single named place.

## Rule

Keep the class and judgements of [49](49-holders.md). Add
the following witnesses to [48](48-notices.md).

* In a standard formatting invocation with a literal template,
  take the invocation if any explicit argument value falls
  outside the single-name grammar of 42. An optional argument
  label and a trailing comma remain permitted.
* At a standard `vec!` identify the list with elements and
  the repetition form separately. A repetition with count
  zero still has the repetition form. Detect a written
  `drop` from the standard library and an expansion of the
  standard `unreachable!` producing a never expression.
* Select a method call to `is_empty` at the method name,
  an overloaded string comparison at the expression and a
  unary `!` outside the initial chain in the condition of an
  `if` at the negation. Select an assignment of a block at the
  block. A generated expansion giving a block does not suffice.
* Select a decision contained in another test, in a calculation
  or on the right of an assignment that is itself a `let`
  initializer. For this purpose take binary operators, unary
  negation with `-` and compound assignments as calculations.
  Keep the more specific argument rule of 49 at the same
  decision if it applies.

## A through C · Why these are barriers

The slot of a formatting operand must be obtained from a
single source name or a capture of one in the literal. A
grouped expression can have the same value as a name and
still fail this syntactic test. For example, `(n)` is three
tokens. The two Boolean literals lex as identifiers but
resolve to no local place. Step 46 requires the empty arm
of the vector macro. The standard `drop` is excluded as in
15. Expansion of `unreachable!` belongs to neither approved
macro family and offers no ordinary return to the join.

The method rule lists `len`, `clone`, `push` and `push_str`.
It has no case for `is_empty`. A comparison
using a trait method fails the scalar operator rule even if
the result is a Boolean. The leading `!`s of [44](44-not.md)
can be accounted for by reversing the test. This production
cannot consume negations in other positions. An explicit
block on the right of an assignment violates the restriction
of the straight language.

Finally, the argument for a proper part of an argument in
49 applies also to operand position. Descend through the
expression from the enclosing test or calculation. Ordinary
operands keep that restriction. A call reached there loses
the privilege of placing a decision in result position, even
as a whole argument. Blocks in operand position pass the
restriction to every initializer and statement as well as
the tail. In the last case of the rule, `let` invokes the
assignment in result position or a still more restricted
position. Only an assignment in unit position has a production
accepting a decision or call directly as its value. Hence
its right side is again an operand. In all three cases, the
first decision so reached is enough for exclusion.

## D through F · From the occurrence to one explanation

The [source walk](../src/steps/barriers/expressions.rs)
descends with the least enclosing reason, restoring it at
each return, and records the identities of the initial unary
operators. Its [checker](../src/steps/audit/barriers/expressions.rs)
ascends from each decision through its consumers and from each
negation through enclosing negations. For an operand edge
both identify the parent and the child on that edge. Thus a
decision in a test and one in the body controlled by that
test are distinguishable. Taking the minimum before recording
the inner occurrence agrees with recording every applicable
reason there and then taking the minimum.

Both recognize standard definitions using the pinned compiler.
The writer consumes each explicit formatting value left to
right. The checker takes the written token stream identified
by the independent expansion reader and partitions on commas
after the literal. This is exact for the language in question.
Every permitted field is comma-free. Any nested comma already
has a delimiter or an operator of an expression outside the
field grammar. Commas within strings and comments never become
separator tokens. For vectors the writer finds a top-level
semicolon or its absence. The checker distinguishes the
generated helper for lists from the one for repetitions,
even in [zero](50/zero_times.rs).
No spelling of a macro or its alias alone proves the library
identity. This argument assumes the pinned expansions just
as the positive membership tests do.

The [test](../src/steps/audit/tests.rs) substitutes the other
call in `both`. Both call sites would justify the macro name.
Only one justifies the claim about the argument. The checked
range, grouping and printed sentence obey 48. Replacing the
two panels with no panels for the whole file would still fail
the inventory and drawing checks for `length`.
