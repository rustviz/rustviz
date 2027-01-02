# What happens to a returned address at a join?

Follow `x` in [mixed](79/after_slot.rs). Its address comes through
`p`. At the brace on line 18, `p` disappears. Why does `a` stay
borrowed for **both** `x` and `y`, even when `y` points to `b`?

## Which loans are still needed?

Take the [arrival table](68-table.md), [earlier and later
receipts](69-joined.md), [returned addresses](70-pointers.md) and
[stores](78-stores.md) together. On each visit, follow the actual
receipt back through moves. A mutable result here has exactly one
direct mutable input. Crossing that call extends the chain to its
input. Every step goes to an earlier operation, so the argument
for [one underlying object](68-kept.md) still applies.

* The [source walk](../src/steps/values/choices.rs) follows the
  last receipt to its first issue. It includes that issue at the
  close exactly while a demand still covers the close. Each
  reborrow paid at the close has its own list of users.
* The [instruction walk](../src/steps/replay/loans/storage.rs)
  reads the first public issue of the last definition. It takes the
  live loans and the users from the compiler. On the second arm of
  `change`, rustc reborrows the result privately. [Compare the
  trail](../src/steps/replay/loans/relations.rs) up to the definition
  under consideration. The result local precedes that reborrow.
  The installed pointer includes it. Both retain the same public
  input. An extra issue anywhere in the trail fails the comparison.
* The [independent check](../src/steps/audit/contract/basis/permissions.rs)
  uses the first issue among the obligations of the last receipt
  and checks each interval against the close. A shared result can
  need several inputs at once. For `x`, both inputs to `keep`
  reach its use. For `y`, the assignment through `p` constrains
  its lifetime even on the other visit. Only the actual address
  of `y` varies. In `change` the underlying object itself varies.

Look next at [keeping both inputs](79/keeping_both.rs). Replacing
`r` leaves `s` alone. The first argument was evaluated before that
replacement. To name `keep` as the reason, check the supplying
call of this particular user on every arrival that contributes
the claim. A return through another binding still names the
supplying call. The [table](../src/steps/page/branch/table/gaps.rs)
and [reader](../src/steps/audit/marks/branch/family/gaps.rs)
derive these sets independently. An issue at the call and its
ancestor can have different last users.

## Where is the transfer?

A forwarded shared result has an [arrow between calls](19-arrows.md).
Its first two links identify the producing and consuming calls.
The remaining links are the required inputs in signature order.
The source fixes one destination. The checker starts at the
consumer, follows the argument to the producing event and checks
both function signs. Even `id(id(&a))` in [ends](37/unused_ends.rs)
has two distinct call sites. The sign at the receiving end can
carry the unused result of the outer call.

A result, an installation and an inspection can have different
dates. In [copied at the bracket](79/copied_at_index.rs) the
element reaches `number` on line 10. The borrow ends then. The
parenthesis on line 11 adds no use. In [grouped inputs](51/grouped_inputs.rs)
the reference initializer is inspected at its full extent.
An existing binding waits until the end of the right operand
for a replacement. The [installed reader](../../rustviz-lib/tests/common/page/dates.rs)
uses the source expression for those dates. It follows the two
[dots of a separated transfer](../../rustviz-lib/tests/common/page/loans/paired.rs)
by their links, checking a call result against its incoming arrow.

The [alteration tests](../src/steps/audit/tests/paths.rs) change the
two readings together or edit the final words. Losing the root at
the brace, moving the private reborrow, attaching the wrong call
and making a possible reason certain each prevent publication.

These claims concern the accepted signatures and ordinary completion.
They give no unique source for a shared result with several required
inputs. A mutable result from several possible inputs within one
call would need a different argument for the first issue. The
[per-function notices](19-hide.md) and the existing size limits apply.
