# What can the caller know about the winner?

Follow the two borrow arrows into [winner](89/the_last_point.rs).
The dot at `*p += 1` writes to one place. Rust keeps both scores
borrowed through that write. In [left](89/same_lifetime.rs) we can
even see that the body always chooses `x`. The caller still has
to meet all three requirements in the signature.

* **Every input with the result lifetime contributes a loan.**
  Apply [88](88-larger.md) at the call site. The [source
  walk](../src/steps/written.rs) requires a fresh mutable borrow
  of a local for each such argument. The [instruction
  walk](../src/steps/replay/loans/calls.rs) checks each actual
  against its formal and the region reaching the call result.
  Hence we can use the list in signature order even when the
  argument is adjusted again. The [arrow reader](../../rustviz-lib/tests/common/page/loans.rs)
  checks the links back to those inputs. In `unused` their
  loans end at the call.
* **One input can have two first conflicts.** In
  [bonus](63/after_change.rs) the update on line 27 is the
  first conflict on one visit. On the other the read on line
  29 is first. At the break below the read the same loan occurs
  in two pairs, each with its own action. Each pair accounts
  for one action and different pairs can share a verb. The
  inputs listed before these pairs must be exactly the
  signature's remaining requirements. In [switch](89/same_lifetime.rs)
  after line 14 these are the loans of `b` and `c`.
  [Removing a link and renumbering the others](../../rustviz-lib/tests/delivery.rs)
  fails even when every remaining link is used.
* **A reborrow through the result depends on the whole list.**
  Follow moves to the receipt as in [70](70-pointers.md). In
  `switch` the borrow through `q` has three immediate predecessors.
  The one through `next` has one. Each [step back](../src/steps/history.rs)
  goes to an earlier issue. Each branch after a split ends
  immediately at a fresh input. Compare the issues in reverse
  order with the [instruction trail](../src/steps/replay/loans.rs),
  leaving the compiler's private adjustments on that trail.
* **The result carries one address.** [Track the contents](../src/steps/audit/contract/basis/contents.rs)
  from the first installation of the call result. A move or
  reborrow preserves that identity. A write changes the
  contents at this address. A list of required loans cannot
  identify which input was written. In [bonus](89/third_player.rs)
  the dots for the read and write link to `c` and to the call
  of `lead`. Neither dot promises a write to `a` or `b`.
* **The address can outlive a name.** In [later](89/overtime.rs)
  the shared reborrow through `p` ends as `p` goes out of scope.
  Both original loans are needed through the read of `*r`. In
  `passing` both survive a move. Extend [68](68-kept.md) and
  [79](79-joined.md) by keeping the [whole set](../src/steps/page/branch/table/storage.rs)
  of surviving roots on each visit. [Check](../src/steps/audit/contract/loans/storage.rs)
  each set against the closing receipt before joining visits.
  Read the brace in `watch` as either both `a` and `b`, or `c`.

[Changing an input or a date](../src/steps/audit/tests/answers/returned.rs)
or [changing the words](../src/steps/audit/tests/paths.rs) must
stop publication. The claims cover ordinary completion for the
accepted signatures. Passing an existing mutable pointer as one
of these arguments would need a separate check for its ancestors.
