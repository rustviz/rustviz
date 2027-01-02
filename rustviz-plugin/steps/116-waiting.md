# Can a local end while a result waits?

Read the first arm in [assign](116/after_the_supply.rs). The value
is 2. The local `r` leaves storage. Then `k` receives 2. In
`through`, two locals reach the ends of their scopes before `*p`
receives the value. In [same](116/return_then_drop.rs) the return
place receives the address from `a`. Then the local String drops.
The caller gets that address.

**Follow the value from its particular definition to its particular
use.** It must still be the value of that place at the use. A close
of some other place has its own obligations. It can neither pay for
this delivery nor interrupt it.

## Where is the value?

On one visit, [evaluation](../src/steps/values.rs) passes a
destination into the selected arm. The leaf supplies the value.
An enclosing block can then close. On a path through nested
choices the leaf still has the destination of the outer expression.
An assignment inside an arm has a destination of its own.

| Use | At the leaf | Later use |
| --- | --- | --- |
| `let k = if …` | A direct initializer writes the new binding there. | The owner is already `k` at the arm close. |
| `k = if …` or `*p = match …` for an owned value | `Save` puts the value in a private place. | After the join, replace the old occupant if necessary and install this very value. A store through `p` also needs its current pointer receipt. |
| A choice as one argument | Its own temporary holds the selected operand. | The prescribed argument of that call uses it. Other arguments have distinct suppliers even when they name the same binding. |
| Built-in `+=` with a choice on the right | Save the right operand. | After the join read the left place, calculate with this right operand, then store in that left place. |
| A reference to the caller | Put the address into the return place, following any adjustments. | The return terminator uses the address after the locals close. |

This is the order for the indicated forms. In particular a
[reference assignment](71-reassigned.md) can have intermediate
adjustments and its own eventual write. A ground result column
does not model the loans carried by an address. The
[waiting argument](84-waiting.md) must retain the right loans
over the entire interval.

## What rules out a substitution?

* The [instruction reader](../src/steps/replay/outline.rs) starts at
  the consumer. It identifies the temporary by the actual move to
  the target, the right operand of the built-in operation or the
  particular argument position. Its `Stage` includes the consumer
  instruction. [Replay](../src/steps/replay/mod.rs) checks the
  selected supplier, the value in that local and the use at that
  point. A later move cannot spend a value already taken. For a
  direct initializer the destination of the instruction itself
  identifies the slot.
* The [page check](../src/steps/audit/contract/basis/blocks/arms.rs)
  starts from the typed expression. It derives the selected leaf,
  supplier and save. The [consumer](../src/steps/audit/contract/basis/blocks.rs)
  must name exactly that input. The [order](../src/steps/audit/contract/basis/blocks/order.rs)
  follows the expression, including the join. A separate
  [check of departures](../src/steps/audit/contract/basis/chains.rs)
  accounts for every scope action in reverse declaration order at
  its actual close. The checks for a replacement distinguish an
  ordinary drop from a drop through that particular pointer.
* For an assignment the [result column](../src/steps/audit/contract/results.rs)
  must still have the change for **that save** as its last change,
  in the waiting state. The consumer can spend the receipt only
  once. No list of allowed intervening actions is needed. This
  applies even when the result can use the empty target column as
  in [first_store](29/first_store.rs). For an argument or an update
  the exact operand is checked at the consuming operation.
* In the [drawing](../src/steps/page/branch/table/delivery.rs) an
  arrow into a waiting column arrives at the transfer, including
  when it comes from a finished product. The reader dates both
  ends at the supplier. The private save still identifies the
  waiting value. In [replace](114/saved_number.rs) this separates
  the date of the copy through `r` from the store of its result.
  The end of the loan follows the copy.

## Giving an address back

An outer tail can be final in the syntax and still precede
destructions. [Replay](../src/steps/replay/loans.rs) follows the
carrier in MIR local `_0`. The operation at the defining instruction
must give the selected operand to the caller. Demand must extend to
the return terminator. The public loan of a mutable return or a
shared view of a mutable receiver must also have the required origin.

The [witness check](../src/steps/audit/witnesses/holders.rs) rebuilds
the sequence of pointer definitions and the final use from the
compiler's uses. It reconstructs the operand independently, including
a constant for a literal and the original operation through private
adjustments. There must be one anonymous return place for a reference
result, with no next definition. At its definition there must be one
`Return` with that operand. The region and loan checks still apply.
For a view, the [coverage check](../src/steps/audit/contract/basis/coverage.rs)
uses the return identified as the consumer of the call by the
[syntax walk](../src/steps/audit/contract/basis/blocks/calls.rs).

## Which neighbours still matter?

* Parts of one operation have a fixed order. Examples are completion
  beside its call, the implicit left read, calculation and write of
  one built-in update, and a replacing drop paired with its store.
  A tuple can be built directly in the destination after the drop.
  A separately built product precedes the drop.
* A direct load into a new binding and the private element copy
  from a subscript have dedicated instruction shapes. A direct
  receipt requires the matching destination of that copy. A saved
  copy for a later assignment instead has an input edge. The
  [indirect transfer](../src/steps/audit/contract/indirect.rs)
  can charge the copy and receipt separately.
* A tested call at dispatch and the temporary clone borrowed as the
  final argument of a string append have restricted source forms.
  Their adjacent operations check those forms. A change to the
  admitted forms would need the corresponding instruction rule.
* An uninterrupted construction may use a fresh receipt. A
  continuous pointer transfer or two adjacent call signs can also
  share space under the [packing rules](../src/steps/page/branch/table/packing.rs).
  A split payment has its own geometry. These choices concern
  which marks can share a track.
* The last change of a particular slot, last demand on a particular
  pointer and last holder of a particular loan each have their own
  order. None requires the last event of the function.

[Tests](../src/steps/audit/tests/paths.rs) change the operand of
the assignment and of the return in both histories. They interchange
two retirements or two drops at one close. For a literal result they
also move the definition of `_0` by one instruction or end its use
early, changing both the use list and the pointer summary together.
