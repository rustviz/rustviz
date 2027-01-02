# Which arm gives the caller its answer?

* **The last transfer determines where the arm ends.** Compare
  [pick and reversed](87/pick_text.rs). This compiler can put a
  reborrow of the whole match after the arms meet in `pick`.
  In `reversed` each arm writes the caller's place directly.
  The [source walk](../src/steps/values.rs) records a pending
  value when rustc adjusts the choice. The [instruction walk](../src/steps/replay/outline.rs)
  checks the intervening transfers back from the caller's place
  by the same rule as for a local. Its [join](../src/steps/replay/control.rs)
  stays at the first common block. This replaces the special
  handling of a copied parameter in [62](62-sentences.md).
* **The arrow stays with the value that was selected.** For
  [ending](87/an_ending.rs) look at `s`, the brackets and `trim`.
  Each has its own row. In `local` the caller always gets a
  copy of `part`. In [nested](87/first_two.rs) the last transfer
  can be after the inner join and still inside the outer arm.
  The [table](../src/steps/page/branch/table/position.rs)
  locates each supplier within its enclosing arms and blocks.
* **A literal has a row even without a read.** In
  [label](87/a_short_label.rs) the literal starts on line 6.
  The [instruction reader](../src/steps/replay/construction.rs)
  retains its whole span and finds the token inside it. The
  [page reader](../src/steps/audit/contract.rs) finds the token
  afresh and checks the order against the positions of the
  operations. Changing a join, the supplier or this date in
  [both histories](../src/steps/audit/tests/paths.rs) fails.

This rule covers returned shared references and final `return`
expressions. It does not add early exits or mutable alternatives.
