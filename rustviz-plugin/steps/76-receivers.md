# How long does the slice need the string?

Compare [two ways to call len](76/bytes_in_a_slice.rs). The brackets
pick a slice of the string. Both `line[..2].len()` and
`str::len(&line[..2])` give `len` a shared reference to that slice.
The number of bytes can be printed after changing the string.

In [short](76/trim_a_slice.rs), `trim` returns a reference. Printing
`word` still needs the slice. A push before the print fails. In
`through_parent`, `next` already has a mutable borrow of `text`.
Changing `text` before the print conflicts with **that** borrow on L17.

* In [maybe](76/a_slice_in_one_arm.rs) the borrow happens only on
  entering the block. In `two_ends` each arm gives its own slice to
  `trim`. Both choices need the string through the print.
* In [first](76/start_with_a_slice.rs) the caller gets the reference
  returned by `trim`. In `middle` the caller gets a number.
  In both functions `line` is already a shared reference.

## Why the drawing follows

The [method reader](../src/steps/written/borrowing.rs) checks the
resolved method. For a [subscript](../src/steps/written/indexing.rs)
in receiver position it requires the compiler's single shared borrow
of a `str` place. The existing subscript checks still apply to the
indexed name and the range.

The [instruction reader](../src/steps/lowered/borrowing.rs) requires
a single `&str` input. The signature of `trim` gives the result
that input's lifetime. The result of `len` is a `usize`.
[Replay](../src/steps/replay/loans/relations.rs) follows the reference
from indexing through the compiler's reborrow to the method. The
[outline](../src/steps/replay/outline.rs) counts a borrow on the
base only once.

The [listing check](../src/steps/audit/listing/fields.rs) starts from
the compiler's parent expression. It checks the adjustment, method,
operand and source range independently. In `first` a reference to the
whole input and a reference to the prefix have the same type and can
share a lifetime. [Changing both histories](../src/steps/audit/tests/fields.rs)
to pass the whole input fails this check. The [page tests](page/answers.rs)
check the source links and ask rustc about a push on each side of
the print.

This rule covers `len` and `trim` on the supported string ranges.
A choice inside the receiver still gets a notice. A method on an
element of a vector needs its own rule. The examples assume valid
ranges and character boundaries.
