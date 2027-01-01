# Which operation matters here?

## What puts the brackets on this arm?

In [arm_prefix](64/arm_prefix.rs), a word is printed only on the
first arm. It is safe to change `line` after the print. No borrow
for that slice is issued if `show` is false. In
[arm_argument](64/arm_argument.rs) each of the three arms passes
a different slice to the same function.

**The subscript witnesses its own arm.** The [arm check](../src/steps/replay/control.rs)
needs an instruction in the body of the chosen arm. Rust has marked
the assignment that makes the range as generated. It cannot
supply a written position by itself.

* The [instruction reader](../src/steps/lowered.rs) admits such a
  generated assignment only for a range aggregate. The [type
  check](../src/steps/lowered/indexing.rs) identifies the operation
  consuming a range as the shared index operation.
* The [replay](../src/steps/replay/mod.rs) saves that exact local
  until its move as the second operand. A second key or an
  unconsumed key at the end of the block stops the replay.
* The arm starts and ends at block boundaries. Its visit must
  therefore include the call with its written brackets. The
  aggregate still participates in the order check around a drop.
  It supplies no independent witness. Other generated instructions
  need their own rules.

The [tests](indexing.rs) check the three positions and three sets
of visits. They also ask the compiler about a write before and after
the print. The same [limits on subscripts](64-ranges.md) apply.
