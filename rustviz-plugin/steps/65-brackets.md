# Which choice is in the brackets?

[chosen_index](65/chosen_index.rs) has two ways of selecting an
element. In `separate`, the choice sets `i`. RustViz can draw the
borrow of `v` that follows. In `inline`, Rust evaluates the choice
while computing the index. The page points out the `if` and still
draws the other function.

## Which expressions are arguments?

**The brackets stand for an operation taking a reference.**
The [written reader](../src/steps/written/application.rs) finds
the function path, method receiver or indexed object before
visiting the arguments. Only an index with a resolved method
has a call here. A built-in array subscript gives no such evidence.
Primitive arithmetic has calculation operands. Formatting and
vector macros have their own [expansion check](../src/steps/expansion.rs).

**A range can have two written arguments, one or none.**
The compiler builds a single range record. Its fields give the
expressions that supply the bounds. Require the range expansion
before looking through that record. Compare [the start](65/choosing_start.rs)
with [the end](65/choosing_end.rs). The [subscript reader](../src/steps/written/indexing.rs)
also checks the kind of range and each bound's type before
accepting a drawing.

**A choice at an endpoint can be identified even if the range
cannot be drawn.** The [search for a reason](../src/steps/barriers/holders.rs)
visits the same written arguments. A direct choice can supply
one of them. A choice inside a sum forms just part of an argument.
In [two_limits](65/two_limits.rs), the last function has an inclusive
upper bound. Its choice still supplies the endpoint.

## How the check finds the same expression

**An argument needs the right position and the right bytes.**
The [page reader](../src/steps/audit/application.rs) recovers
operands independently from the compiler's syntax and adjusted
types. The [declaration check](../src/steps/audit/contract/basis/declarations.rs)
uses them on a drawing. The [membership check](../src/steps/audit/choices.rs)
descends from each operation to the claimed choice. The [notice
check](../src/steps/audit/barriers/holders.rs) starts at each choice
and walks up to its consumers. A generated field between a choice
and the brackets preserves the identity of the endpoint.

The two `if` expressions in `inline` in [two_limits](65/two_limits.rs)
have identical text. Moving the notice to the earlier one, changing
the keyword or claiming that just part of the argument is a choice
[prevents publication](../src/steps/audit/tests.rs). The
[page tests](page/notices.rs) also require the named versions to draw.

This step checks an explanation of an omission. Drawing a choice
while another argument already holds a reference needs a rule
for the lifetime of that saved argument on every path.
