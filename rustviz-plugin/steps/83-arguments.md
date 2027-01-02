# Which address reached the call?

In [choose](29/in_an_argument.rs), `show` borrows either `a`
or `b` until it returns. Read one arm at a time. In
[read](83/read_a_page.rs) the selected address can itself
come from a call. Follow the two different occurrences of
`page`. The result goes to `text`.

## From an arm to the actual argument

* **The choice supplies one whole argument.** The
  [source walk](../src/steps/values.rs) follows the selected
  block tails to one expression. It records that expression,
  the extent of the choice and the supplier in a `Save`.
  Its index fills the corresponding position of `Call.args`.
  Each list position is visited once in source order.
* **The move into the call has that supplier.** Start at the
  [actual argument](../src/steps/replay/outline.rs) of that
  occurrence of the call. Its span must cover exactly the
  choice. Follow the moved local on the normal path. It is
  private. The [replay](../src/steps/replay/mod.rs) fills it
  once, follows intervening reborrows and checks the selected
  expression at the fill. Only the move at this very instruction
  and argument number can take the saved value. A literal retains
  its own token even when another arm has the same text.
* **A final reborrow can follow the join.** In
  [play](83/give_a_point.rs), the mutable borrows begin on
  lines 9 and 11. The last reborrow of the selected address has
  the span of the entire `if` ending on line 12. In this case
  the supplier must still be inside the selected arm. The save
  occupies the first position after the join. The [syntax
  check](../src/steps/audit/contract/basis/blocks/arms.rs)
  independently requires the adjustment, position and final row.
  The outgoing arrow stays on the name. The two possible returns
  of the borrow are on line 12.
* **The selection adds no loan.** One lookup through that save
  gives the origin used in the [source account](../src/steps/values/carriers.rs).
  The [loan check](../src/steps/replay/loans/calls.rs) needs the
  actual local, its live interval, the region of each formal
  and the corresponding constraint on this call. The
  [independent reader](../src/steps/audit/witnesses/holders.rs)
  checks the formal against its complete chain and the set of
  outstanding inputs. A later use of a returned address extends
  just those requirements of the call's signature.

## On the page

The [receiving sign](../src/steps/page/describe.rs) repeats
the transfer on the visits that have that supplier. A discarded
reference result has a sign of its own after the join. In
[again](83/read_aloud.rs) there is no loan or variable arrow.
The two signs each link one `"go"` and the same `say`. The
[page check](../src/steps/audit/contract/results.rs) charges the
transfer or the literal exactly once. The [installed reader](../../rustviz-lib/tests/common/page.rs)
matches the endpoints, links and sets of visits.
[Changing](../src/steps/audit/tests/paths.rs) a token to its
block, bypassing the save with its actual address or redating
the final reborrow must fail even when the two accounts agree.

This extends [30](30-arguments.md) to a complete argument up to
and including the first reference input. An earlier address
waiting across another choice, a choice of receiver and a choice
inside a larger expression are separate cases.
