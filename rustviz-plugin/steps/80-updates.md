# When does an update read the old value?

In [dues](80/dues.rs) each arm supplies a number. In
[start_again](80/new_total.rs) one arm first resets `total`.
On that visit the addition starts from zero. In
[write](80/change_pencil.rs) the arm can change which number
`p` points to. The read and the write both use that new address.

## The order on one visit

1. The [source evaluator](../src/steps/values.rs) completes the
   selected tail in a temporary inside the arm. This is an input
   to the update. It has no binding or separate ownership column.
2. The target is a name or a single dereference of a name. Look
   up its current contents after the join. The read, operation
   and write are consecutive. No other write can change the
   receipt between that read and the write.
3. The [instruction reader](../src/steps/replay/outline.rs)
   starts at the assignment to this local and projection. For
   checked addition, the producing instruction makes a pair and
   the assignment uses its first field. Follow the
   [checked operation](../src/steps/arithmetic.rs) to its inputs.
   The first must read exactly the destination. The second names
   the anonymous local filled by this arm. The [replay](../src/steps/replay/mod.rs)
   checks that local at the consuming operation. A preceding guard
   can already read the target. It cannot change its contents.

## What to check

The [independent syntax walk](../src/steps/audit/contract/basis/blocks/arms.rs)
follows the chosen tails through blocks and nested choices. This
identifies even a literal with no producing event. The [check of the
update](../src/steps/audit/contract/basis/blocks.rs) matches the operator,
the ordered pair of inputs and the result reaching the write. The
[receipt check](../src/steps/audit/contract/basis/chains.rs) starts
from the latest write or entry on this visit.
[Five alterations](../src/steps/audit/tests/paths.rs) change both
accounts together. Keeping the old address, skipping the reset,
exchanging the inputs, changing the operator or supplying the
earlier zero must each fail.

In `discount` the match closes on line 18. Its surrounding
parentheses close on line 19. Look for the assignment on line 19
and the link to `total` on line 14. The [drawing tests](page/stores.rs)
also check the two possible objects of each indirect update.

This covers built-in numeric updates with an entire choice as the
right operand on ordinary completion. It gives no evaluation rule
for overloaded operators, another enclosing calculation or an
unwind path. [An ordinary assignment](78-stores.md) needs no
implicit target read.
