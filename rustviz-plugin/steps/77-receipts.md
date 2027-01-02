# When a name receives another reference

The [assignment rule](68-receipts.md) applies also to the
[chosen inputs of a result](../src/steps/values/carriers.rs).
Here are four cases where which reference a name holds matters.

* In [announce](68/old_title.rs) the argument on line 10 is the
  **old** title. The [instruction walk](../src/steps/replay/loans/definitions.rs)
  reads the last definition before the instruction. A store at that
  instruction becomes visible at the following one. An argument saved
  earlier keeps its own source. On the skip, only the original pair of
  inputs supplies the title. On the other visit the second call adds
  a third possible supplier.
* In [scores](68/two_calls.rs) the two loads have different sources.
  The [contents history](../src/steps/replay/loans/contents.rs)
  identifies a result by the call and the binding where it first
  arrived. Copying it preserves that identity. The [independent
  reading](../src/steps/audit/contract/basis/contents.rs) follows
  each receipt to that first installation. Both loads can cite the
  column for `best` while giving different dates.
* In [second and keep_first](68/two_names.rs) the two input lifetimes
  are equal. The returned references come from different arguments.
  [Following the transfers](../src/steps/replay/loans.rs) backwards
  reaches the second parameter in one function and the first in the
  other. The [compiler check](../src/steps/audit/witnesses/dates.rs)
  compares each path with its actual operand and the lifetime edges
  at that instruction. Switching the dates can preserve the entire
  lifetime graph and still fail this check.
* In [remember](68/new_pen.rs) changing `pen` ends the restriction on
  that pointer at line 6. The slice `old` still refers to `a` through
  the print on line 7. Line 9 writes only `b`, yet the lifetime of
  `pen` still requires the earlier mutable borrow of `a` there. The
  [check of the last use](../src/steps/audit/witnesses/holders/lifetimes.rs)
  and the [check of the store](../src/steps/audit/witnesses.rs)
  use separate facts. [Interchanging the pushes](installations.rs)
  gives E0499, with line 9 of the changed program as the new conflict.

One proposed use can have more than one conflict. In
[moved_ref_state](../tests/moved_ref_state.rs), moving `q` into `q2`
carries the borrow of `t`. The later assignment to `q` constrains the
same lifetime. Add `let _ = &q2;` after the print. The compiler now
objects at **both** arguments. The [page reader](../../rustviz-lib/tests/common/page/loans.rs)
checks the statement about `t` against the actual receipt. It checks
each additional diagnostic against the loans required by the use.
[Removing each argument in turn](../../rustviz-lib/tests/corpus.rs)
isolates the two conflicts without changing the assignments.

The [edit calculation](../src/steps/values/choices/edits.rs) takes
all the intervals of added demand from the assignment rule. A result
transmits demand along each supplying input. This does not choose
which address the callee actually returns. The direct loans of
[76](76-caller.md) still leave the function with no local end. This
step adds neither nested reference types nor a general rule for user
functions returning a reborrow of a mutable argument. Displaying
identical ends from different arms together is a separate change.
