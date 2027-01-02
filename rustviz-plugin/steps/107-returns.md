# What ends at the dot?

In [call_if_immut](107/back_to_owner.rs) `say` receives a
view of `a` on the first visit and of `b` on the second.
Find the two arrows pointing to ƒ beside the arms. Below
the join the arrow back to `a` belongs to the first visit,
the one back to `b` to the second. In `vec_copy` the arrow
from ƒ to `x` is solid. The one back to `v` is dashed.
Rust has finished copying the element.

## A–C · The last holder

Keep the [end and its witnesses](68-releases.md). On each
visit ask who still has the loan when it ends. A waiting
input may carry the address itself. An indexed copy uses
the address of the element up to the copy. In either case
there is one call occurrence in that last use. For the
brackets its sign has the spelling of the indexed expression.
The end says nothing about which address a result may have.

A lifetime can still be needed when the address is absent.
In [one](68/two_intervals.rs) `t` was copied from `p` before
`p` received `&b`. The call `read(t)` gets a reference to
`a`. Its return is also when the restriction on `b` ends.
There must be no arrow from `read` to `b`. The same distinction
applies on each visit to a shared end. A replacement or a
close by itself supplies no address either.

## D–F · One reverse arrow per separate transfer

Apply the [uninterrupted input rule](97-joined.md) first.
In `at_once` both ends fit on the outward arrow. Elsewhere a
separate end with a call as holder has a return from that
occurrence to the owner. Whether the address came from an
explicit borrow, a copy or the brackets makes no difference.
The [table](../src/steps/page/branch/table/payments.rs)
takes the union of the sending visits. The
[writer](../src/steps/page/describe.rs) gives the owner dot
and the arrow the same reason, date and source links on
every sending visit. Keep the ordinary sign clearance and
at least three visible dashes. The order of obligations,
rights after each end and visits of the owner stay fixed.

The [page check](../src/steps/audit/contract/loans.rs)
derives the required sender from the last use. The
[reference check](../src/steps/audit/contract/references/claims/ends.rs)
requires a reverse transfer exactly at a separate call or
element end. [Remove just the arrow or just the sign](../src/steps/audit/tests/strokes.rs)
with the owner dot intact and the page is refused.
The [installed check](../../rustviz-lib/tests/common/page/releases.rs)
reads the public links. A direct argument uses just the
call and the issue on each visit. A loan still needed
through a different operand links that operand too. Check
the first case, discarded results and indexed copies for
the dashed shaft, sign, owner, exact height and visits.
The full distinction for other operands needs the history.
