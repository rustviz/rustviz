# What counts as a read in a calculation?

**On successful evaluation each primitive operation takes its operands
once and supplies one result, however many checks rustc emits.**

In [contributions](9/contributions.rs) the call on line 7 still gets
its String. The calculation gives y a dot on line 8. Passing y to
`choose` on line 9 gives it an arrow. Reading y again in the comparison
adds nothing. In `only`, compare the silent read on line 22 with the
unused copy on line 23.

## Which operands?

The [source reader](../src/steps/written.rs) requires built-in operators
and equal primitive input types. Arithmetic takes numbers. Unary minus
takes a signed number or float. [Comparisons](9/comparisons.rs) also
take characters and booleans, and give a bool. A negative literal is
one literal. Overloads, shifts, bitwise and short-circuit operators,
casts and a block immediately after an assignment operator stay outside.

Induct on the expression. Each ordinary operand leaves a constant or
a fresh occurrence in evaluation order. In `two` the earlier y retains
its receipt when the later block changes y. A calculation consumes those
operands and leaves a fresh `Computed` occurrence. All its inputs are
Copy. The operation itself changes no slot.

For [compound assignment](9/assignments.rs), evaluate the right side
first. Only now copy the target, use it as the left operand and install
the result in the same slot. The assignment yields unit. Thus `later`
adds to the value installed on line 7. The [replay](../src/steps/replay/mod.rs)
takes ordinary operands from constants or previously filled temporaries,
each consumed once. A direct named operand must be a copy of the actual
destination in this compound case. Its `Update` read shares the target
token with the write.

## Which instructions?

Follow the pinned compiler's `rustc_mir_build/src/builder/expr`,
especially `as_operand.rs`, `stmt.rs` and `as_rvalue.rs`.
[Read](../src/steps/arithmetic.rs) adjacent instructions on the
[ordinary path](3-instructions.md). Each assertion requires a false
flag for success.

| Operation | Required sequence |
| --- | --- |
| Checked integer add, subtract, multiply | Compute a pair from copies, test field 1, deliver field 0. |
| Checked signed negation | Compare with the minimum, test, negate. |
| Integer division or remainder, either setting | Test for a zero divisor. For signed inputs also test the conjunction of divisor −1 and dividend equal to the minimum. Then compute. |
| Remaining admitted operations | Compute directly. |

The flags, constants, widths, operand identities, operation and
diagnostic must agree. A guard local is anonymous and has exactly its
listed occurrences in the whole body, including cleanup. The pair has
three. Each flag has two. Every arithmetic instruction, assertion and
projected payload belongs to exactly one such sequence. Its earlier
steps can neither change a named value nor intervene in another
operation. Replace the sequence by its final delivery using the original
operands. This preserves the induction hypothesis, including ownership
and the order of ordinary drops. It says nothing about the result's
numerical value or whether execution reaches it.

## Which row?

The [outline](../src/steps/replay/outline.rs) orders operations by
expression end, inside first on ties. Sibling intervals are ordered
and each parent ends after its operands or at the same byte. Use the
last operand's date, including the first token of a literal or the
closing brace of a block. In `store`, b drops before division writes
x on line 30. The outer String survives both tests.

The [drawing](../src/steps/page/describe.rs) and [reader](../src/steps/audit/contract.rs)
charge a read used in a calculation to that operation. There is no
extra transfer. A stored result gets the same dot as a literal. A
returned result links the expression. A calculation passed on to
another operation or call needs no mark of its own. Effects within
operands retain their ordinary marks.

The [driver tests](check.rs) require identical histories with overflow
checks on and off, including [signed and unsigned division](9/arithmetic.rs).
The [instruction tests](../src/steps/lowered.rs) damage individual
guards. A [publication test](../src/steps/audit/tests.rs) charges
one silent read twice.
