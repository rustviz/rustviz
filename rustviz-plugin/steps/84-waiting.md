# Can I read the string here?

In [add](84/add_a_word.rs), `note.len()` is legal. Replacing
`note` at that point would be an error. The call to `push_str`
already has its receiver when it starts evaluating the `if`.

* **An address waiting across a choice belongs to a particular
  argument.** [Replay](../src/steps/replay/loans.rs) requires a
  compiler local live across the switch, ending as an input to
  the call. [At the call](../src/steps/replay/loans/calls.rs)
  its use, formal lifetime and public supplier must agree. A
  later operand of that same call must receive the result of
  the choice [directly or through calls](119-result-places.md#one-call-inside-another).
  In [read](84/read_both.rs) both addresses can
  name `title`. One was taken before the test and one after it.
* **Every visit accounts for the whole interval.** The
  [source check](../src/steps/audit/contract/basis/coverage.rs)
  works from the written operands. It checks each intervening
  fork against a later argument and keeps the earlier borrow
  until the call finishes. The [instruction check](../src/steps/audit/witnesses/holders.rs)
  recovers the saved local independently. In [open](84/two_pages.rs)
  there are four visits. Follow each argument separately, even
  on the two visits that pass the same page twice.
* **Reserving a mutable borrow still permits reads.** In
  `add` the dot on line 4 reserves the borrow. The read on
  line 5 ends before the dot on line 10 activates it. The
  [edit checks](../../rustviz-lib/tests/delivery.rs) distinguish
  read access from exclusive access on both arms. Moving the
  end to the inner call or allowing a second mutable borrow
  [fails the check](../src/steps/audit/tests/paths.rs).

This extends [83](83-arguments.md) for a whole argument. A
choice used as the receiver, in brackets or within a larger
calculation still needs a separate rule.
