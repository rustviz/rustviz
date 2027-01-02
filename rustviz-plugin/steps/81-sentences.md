# Which reference can this name hold?

In [keep_it](75/pass_on.rs), follow `q` past the closing brace of
the `if`. On one visit it has the reference returned by `view`.
On the other it refers to `b`. The line reads “q is the immutable
reference that view returned, or one to b.”

The [table](../src/steps/page/branch/table/gaps.rs) collects the
actual alternatives before the [writer](../src/steps/words/across.rs)
puts the calls first. Each remaining name identifies an object.
Reordering the phrases leaves the evidence of each name and call
unchanged. In [print](77/two_views_of_a_line.rs) both alternatives
are calls, so the second names the other call.

In [mixed](79/after_slot.rs), `slot` returned a mutable reference.
The reference to `a` that `y` can hold is a new immutable reborrow.
Calling it the very reference returned by `slot` would change
the claim. The [reader](../src/steps/audit/speech/across.rs)
distinguishes that reborrow from a result. The [alteration
tests](../src/steps/audit/tests/paths.rs) change the call, the
other object or that distinction. The [page tests](page/receipts.rs)
check both the sentence and the linked words.

This describes a usable reference with known alternatives. It
does not determine which input a call returns from a lifetime
requirement. That relation describes how long the inputs stay
borrowed.
