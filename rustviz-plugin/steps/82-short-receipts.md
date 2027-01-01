# Another address on the right

Take [the rule for replacing a reference](68-receipts.md) and
[the two consumers](80-short.md). Suppose a block to the right
of `&&` assigns a new address to a reference `page`. Reading
`page` after the expression uses the new receipt only on the
visits entering that block. The former receipt still has a use
on the skip. Its demand may end on entry to the block even before
the assignment. A reference already supplied as a call argument
has a different reason to stay live. The call still has to use
the saved value on **both** visits.

## Why the same test for added reads applies

Erase the determined letters from the words of 80. Any two
different words first differ at a real switch. Indeed the
determined answers before the first such switch are functions
of the common prefix. A later determined choice can decide
whether the proposed line is visited, but cannot be the first
difference. Conversely at the first different physical edge
the polarity and operator fix the two different letters.
Thus the prefix, incoming definition and two entrances needed
by the added demand lemma in 68 refer to the same dispatch in
both representations. A last load at this switch and a release
on just one exit retain the two positions of [68](68-entrances.md).

The interval argument also needs the actual order of installations.
A write of a reference, including one in a block, uses the
ordinary evaluation and store rule. The only early deliveries
of 80 are of a ground Boolean that holds no loan. The private
ends of [81](81-temporaries.md) in a switch exit cannot mention
or define a named reference. There is no intervening insertion
point. Thus every stop of backward demand at a definition
and every conflict on a named base still has its original order.
Use the whole set of visits to each break even for a use which
would see the new receipt on just one of them.

For a loan of an unnamed receiver keep all compiler checks.
Its source has a private local identity and no named receipt.
Such a pointer is used immediately as the corresponding call
input and never installed in a named slot. It contributes
neither a declaration edge nor a replacement of a named
reference. It must still occur in the reserve, region, uses
and losses of that visit. In particular an earlier named
argument cannot borrow the witness of a later temporary.

## Examples to try before changing the reader

* In `choose_page` the read after the join needs the old
  receipt on the skip. On the right it uses a new one.
  Updating the first number just before the replacement there
  should compile. Updating it before the expression should fail.
* In `earlier_input` the first argument has already taken
  the original reference. Updating its source on the right,
  even after changing the name, should fail until the call.
  The independent loan for `is_empty` is on that side only.
* In `change_score` the choice changes a mutable pointer and
  leaves an earlier reborrow in use. The read of the pointer
  after the reborrow ends should work on both ways.
* In `two_uses` the added read after the expression should
  fail as in `two` of 68. On one visit the earlier demand
  supplied by the skip and the new demand supplied by the
  right side bridge the use of an intermediate reference.
  Remove that intermediate use and the same addition should
  compile.
* In `both_ends` the test reads through one pointer on every
  visit. It bypasses the only use of a second on the skip.
  The loss at the load is common, the one at entry belongs
  to the skip. The known answer at the following `if` cannot
  pay for either.
