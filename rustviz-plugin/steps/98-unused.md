# The unused result

In [read](98/first_input.rs) both arguments keep a borrow of
`a` until `first` returns. Only the first argument supplies the
lifetime of the result.

| Visit | The loan of `p` | The loan of `q` |
| --- | --- | --- |
| `x = p` | Passed in both positions. The result is unused. | Ends on entry to the first block. |
| `x = q` | Passed in position 2. The call has returned. | Passed in position 1. The result is unused. |

## A–C · Which requirements reach the result?

Use [71](71-joined.md) and [89](89-winner.md) on each visit.
Keep the immediate loans of each operand in a separate set.
The union over positions required by the signature gives the
immediate loans of the result. Following the predecessors of
all inputs gives the larger set needed to make the call. A
restriction from a lifetime alone can be due then too.

The [source](../src/steps/values/carriers.rs) follows the
signature. The [instruction reading](../src/steps/replay/loans/calls.rs)
uses the regions of the actual operands at this call. Compare
positions even when substituting one for another would preserve
the union, as on the first visit above.

## D · Decide the reason before combining visits

The [table](../src/steps/page/branch/table.rs) now finds
destinations first. It needs only the operations, written
positions and bindings to do so. An end due to an argument at
return can cite an unused result exactly when the result has
no recipient and needs this loan. The [grouping](../src/steps/page/branch/table/payments.rs)
keeps this reason in its key. The [caption](../src/steps/page/describe.rs)
reads the same decision. Placement at a supplier can then
take account of intervening ends.

A common date, issue and owner leave the two explanations for
`p` distinct. Neither can be read as a claim about the other
visit. When a loan serves both positions its return has both
links. The [installed reader](../../rustviz-lib/tests/common/page.rs)
pairs every attached sign with an endpoint on its own visits.
An issue cannot pay twice on the same visit.

## E–F · A direct loan and a reborrow

The end in [whole](98/unused_view.rs) is for the fresh mutable
borrow of `a`. In `part` the shared reborrow of what `p` points
to supplies the slice. Its parent ends with the call. The
[page check](../src/steps/audit/contract/references/claims.rs)
reads the enclosing use, selected positions, supplied loans
and result type also for an end on a separate row. A mutable
result here requires a direct mutable borrow. An indirect
shared issue requires a mutable pointer to the borrowed place.

The [tests](../src/steps/audit/tests/paths.rs) exchange reasons,
positions, types and suppliers, including a loan with its
parent. The rule does not equate all loans needed by a call
with those needed for its result, or predict which address a
call with several required inputs will return.
