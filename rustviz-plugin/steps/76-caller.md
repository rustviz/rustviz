# What stays borrowed after the function returns?

[Lend or copy](76/borrow_the_entry.rs) starts with a mutable reference
to a vector. In `lend` the caller receives a reference to one element.
A later use of this reference still needs the vector. In `copy` the
local variable holds an integer. The function can push another element
before returning that integer.

[Send a range](76/send_a_range.rs) names the lifetime. The caller
gets a slice of the original string. Neither bound supplies a reference.
In `size` the result is a count. The function can change the string
as soon as it has that count.

[Whole or trimmed](76/whole_or_trimmed.rs) compares `as_str` with
`trim`. Both results borrow from the string. In `show` the last use
is inside the function, so the print can be followed by a push.

## What to check

* The [written signature](../src/steps/written/interface.rs) has
  one reference parameter. The output names the same lifetime after
  elision. The [instruction signature](../src/steps/lowered/interface.rs)
  checks that binder independently.
* The receiver borrows through that parameter. The
  [written expression](../src/steps/written.rs) is a direct operation
  in the tail or the operand of a final `return`. The
  [argument position](../src/steps/values/carriers.rs) supplies the
  one loan needed for its result.
* The loan is live at return. The [instruction walk](../src/steps/replay/loans.rs)
  follows the return place and checks the loans at each instruction.
  The [region check](../src/steps/replay/loans/relations.rs) requires
  the same loan at the promised lifetime and none at any other
  universal lifetime.
* There is no local end date. The [page check](../src/steps/audit/witnesses/holders.rs)
  follows the result back to the actual operation and the saved
  receiver back to the parameter. It checks the intermediate
  reborrows, including the conversion to a string slice for `trim`.
  The [captions](../src/steps/audit/contract/references/claims.rs)
  must name the borrowed place and link to both the receiver and the
  operation. They make no prediction about the caller's last use.

Here a mutable input can supply a shared result through a single
subscript, `trim` or `as_str`. Other parameters and bounds are
`usize` values. The examples assume valid indices and character
boundaries. Storing that reference before returning it, composing
operations on the return path, and calling a user function with that
signature still need separate rules.
