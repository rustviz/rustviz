# Which object gets the value?

In [which target](78/which_target.rs), the right side of `*p = …`
can change `p`. On the first arm Rust writes 2 into `b`. On the other
it writes 1 into `a`. In the second function `p` gets its first
value inside the choice. The same two writes are possible.

* The value waits in a separate column while the two paths meet.
  The [source walk](../src/steps/values.rs) evaluates the right
  operand before it asks which reference the name now holds.
  The [instruction walk](../src/steps/replay/outline.rs) finds
  the final move from a temporary into the typed destination.
  It checks the span, local and projection on the ordinary path.
  A repeated write during unwinding is outside that path.
* [A number](78/fill_number.rs) can come from a read through the
  same reference. In `keep` only one arm copies out of the object.
  Both arms write back. The [page tests](page/stores.rs) check the
  two arrows against the two occurrences of `out`.
* [A string](78/replace_title.rs) moves out of the selected binding.
  The old string in the object is dropped before the incoming
  value moves in. The [reader](../src/steps/audit/contract/results.rs)
  follows the waiting value to the store. The [assignment check](../src/steps/audit/contract.rs)
  requires a drop of that very object through the same reference.
  The pointer itself stays installed.
* The [independent walk](../src/steps/audit/contract/basis/blocks/arms.rs)
  checks the chosen arm's supplier. Its [consumer](../src/steps/audit/contract/basis/blocks.rs)
  checks the saved value against the assignment. Two [alterations](../src/steps/audit/tests/paths.rs)
  reuse the earlier pointer or pass the arm's input straight to the store.
  Both the instruction reader and the check of the histories refuse them.

This covers an assignment statement with one dereference of a named
mutable reference. A whole choice or a [call taking that choice](75/through_a_star.rs)
can supply its value. [Compound updates](80-updates.md), additional projections and a
choice of references follow their own rules. The paths here describe
ordinary completion.
