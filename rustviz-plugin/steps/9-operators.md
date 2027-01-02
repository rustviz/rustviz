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
a fresh occurrence in evaluation order. A calculation consumes those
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

## When can a read have no mark?

**Between a silent read and delivery of its result, that variable
receives no other value.** In `earlier` on line 35
this fails. With x initially 1 the expression adds 1 and 5. Showing
only the assignment of 5 and then the receipt of y would suggest 5
and 5. The function therefore gets the usual notice. In `two`, only y
changes under the subtraction. Its left operand is x, and its right
operand reads the new y. Both are still there at the close.

Define the boundary on the resolved source, before laying out a page.

* A local used as an operand of an operator supplies a silent read,
  including through block tails. A direct argument copy has an arrow.
* Follow silent inputs through the surrounding arithmetic, comparisons
  and scalar calls. A scalar call passed on as an argument can have no
  result mark. Even a completed sum in the first argument of
  `g(x + 1, x = 5)` still waits through the second argument.
* Stop at the store or return the result reaches, at a String result
  transfer, or at the last operation for a discarded result. A block
  tail inherits its destination. A receipt directly into a let can
  therefore precede the inner close. Every statement inside the block
  has its own destination.
* Check just before that boundary. Only an intervening write to the
  same slot changes its last receipt. Even writing an equal number
  gives a new receipt. A shadow uses a different slot. The boundary
  itself can be a write to the source, as in `x = x + 1`.

In [through_close](9/checks/waiting.rs), `inc({ let y = 3; y + 1 })`
receives a calculation made with the final value in y's column. After
its brace y cannot receive another value. That makes the old receipt
sufficient evidence even though y itself can no longer be used.

The source walk saves the slot and its revision at each silent read.
On returning from a nested statement it checks and removes exactly the
reads introduced for that statement. An argument or enclosing operator
passes its remaining reads up to the parent. Every assignment
increments its own slot's revision. Thus by induction, equality of the
two revisions excludes exactly those intervening writes. The implicit
read in a compound assignment comes after the right side, immediately
before its own update, so it cannot cross another write.

The [compiler walk](../src/steps/replay/questions.rs) works backwards
from actual consumers. Each operand has one consumer or ends at its
own operation. Its boundary is the consumer's boundary unless the
consumer itself completes the transfer. Reverse induction gives the
same stop. At that cut the compiler's recorded receipt must still be
the last installation in that slot. In `g(id(x + 1), x = 5)` the
[compiler alone](../src/steps/replay/tests.rs) must follow the result
past `id` to `g`, where the new x disqualifies the silent read. This
argument concerns which value contributes. It gives no license to
reorder a call or an assertion.

In `sum` on line 42 there are sixteen silent reads. All sixteen still
need evidence. None needs arrow space. The [row limit](1-membership.md)
charges the parameter once.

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
projected field belongs to exactly one such sequence. Its earlier
steps can neither change a named value nor intervene in another
operation. Replace the sequence by its final delivery using the original
operands. This preserves the induction hypothesis, including ownership
and the order of ordinary drops. It says nothing about the result's
numerical value or whether execution reaches it.

The delivery can follow the first access to a named operand.
For `x op= y` the compiler walk records the implicit read of x
at the first instruction using the left operand. In a checked
addition, subtraction or multiplication this is the computation
of the pair. In a signed division or remainder it is the comparison
of the dividend with its minimum. On the pin, the borrow check
of an arithmetic assertion consumes the flag. It does not consume
the operands in its message. In all other admitted updates the
operation itself first uses x. A use of y has already been staged.
All the intervening reads of x observe the same receipt by the
sequence check above. The read, computation and store retain that
order even where the three belong to one instruction. No insertion
is offered between them.

## Which row?

The [outline](../src/steps/replay/outline.rs) orders operations by
expression end, inside first on ties. Sibling intervals are ordered
and each parent ends after its operands or at the same byte. A calculation finishes at the
last token of its final operand, including grouping around that
operand. In a compound assignment the read of the previous value
waits for the [whole right side](19-rows.md) too. In `store`, b drops before division writes
x on line 30. The outer String survives both tests.

The [drawing](../src/steps/page/describe.rs) and [reader](../src/steps/audit/contract.rs)
charge a read used in a calculation to that operation. There is no
extra transfer. A stored result gets the same dot as a literal. A
returned result links the expression. A calculation passed on to
another operation or call needs no mark of its own. Effects within
operands retain their ordinary marks.

The [driver tests](check.rs) require identical histories with overflow
checks on and off, including [signed and unsigned division](9/arithmetic.rs).
The [instruction tests](../src/steps/lowered.rs) alter individual
guards. A [publication test](../src/steps/audit/tests.rs) charges
one silent read twice.
