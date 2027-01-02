# The value inside the brackets

In [variable](99/last_index.rs), `i` occurs twice after Rust
borrows `v`. One occurrence supplies `j`. The other supplies
the index. In [empty](99/last_bound.rs) the two occurrences
of `i` supply the two different ends of the range.

## A–C · One value per operand

The [subscript](../src/steps/written/indexing.rs) has its
receiver first. It then takes one index or the written limits
of a range, in order. Every index or limit has type `usize`.
The whole range is the compiler's aggregate. Each limit has
its own source expression.

Apply the [transfer rule](96-arguments.md) within each such
operand. For a block, execute the statements and then take
the value of its tail. Induction on the number of enclosing
blocks gives a single supplying expression. Its value can
be a literal even when statements precede it. The [instruction
check](../src/steps/replay/control.rs) follows the actual saved
operands. Exchanging the two reads in `variable` would give
the call a different saved local.

## D · Check the end of the block

The [independent reading](../src/steps/audit/listing/fields.rs)
follows the compiler's syntax tree to the tail of each block.
Every step must have a source extent strictly inside the
previous one. This same walk recovers the supplier in a
selected arm. For an index or limit, check the types of both
the operand and its final expression. A constant requires a
literal there. Any producing event must be inside this final
expression, after the receiver and before the call. The
[operand check](../src/steps/audit/contract/basis/blocks/calls.rs)
also requires the exact producer.

[Changing both histories](../src/steps/audit/tests/paths.rs)
to cite the earlier read, a constant instead, or the opposite
range limit fails both the instruction check and the separate
source checks.

## E–F · What lasts across the lines?

The borrow of the receiver can last through the entire key.
The [installed reader](../../rustviz-lib/tests/common/page/dates.rs)
checks both brackets and each intervening row against the
source. On a parent's line it follows the [receiver's current
loan](../../rustviz-lib/tests/common/page/loans.rs).

The [stability rule](71-reassigned.md) concerns the whole input.
In [replaced](99/same_receiver.rs) assigning to `p` inside the
key still requires a notice. In `shadow` a different binding
receives the assignment. No new position for a choice or
kind of index is admitted here.
