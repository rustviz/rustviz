# Which inputs does a result keep borrowed?

In [print_title](75/common_input.rs), `choose` always returns its
first argument. Its signature still ties the result to **both**
arguments. On line 9 the first comes from `a` or `b`, the second
always from `b`. Try using `title` after the change to `b` on
line 11. Rust refuses, whichever way the test went.

## What can arrive?

**Each visit supplies a particular value.** The [history](../src/steps/history.rs)
records which installation each read uses. The [compiler check](../src/steps/audit/witnesses/holders.rs)
follows the definitions of the pointer locals. Passing a copy
of `p` to `view` in [another_input](75/pass_on.rs) uses that
copy until `view` returns. Then `show` uses the result. In
`keep_it` a later use of `q` can keep the borrow alive after the
last use of `p`.

**Two calls with the same name have different sites.** In
[print_one](75/which_result.rs) the line for `title` links both
calls to `view`. Adding a use of `title` after line 15 conflicts
with both changes. Each conflict links its declaration, the
borrow on its own arm and the later operation.

**A choice can return a parameter, a literal or a call result.**
The [source check](../src/steps/audit/listing/fields.rs) finds the
chosen expression, down to the name or brackets. The
[instruction check](../src/steps/replay/loans.rs) follows copies
and reborrows backwards from the return place. In
[saved_title](75/saved_title.rs) compare the last read of `title`
in `saved` with the two different reads of `long` in `by_number`.
The lifetime bound allows either read. In `preview` the subscript
has its own result region. In `label` the literal needs no loan of
a local.

## What does a use require?

**Each selected input contributes even when it carries no local loan.**
The [signature check](../src/steps/audit/witnesses.rs) starts
from the output lifetime of the application and follows its
declared bounds. Keep each required argument by position.
The [source](../src/steps/values/choices/edits.rs) and
[instruction](../src/steps/replay/loans/edits.rs) readings check the
effects of a later use across the [whole choice](67-carriers.md).
The installation on just one visit cannot answer this question.

**The arrow names a definite owner only when every arrival needs it.**
The [page](../src/steps/page/branch.rs) groups the input sets by
call site. A [second reading](../src/steps/audit/marks/branch/family/payments.rs)
counts the visits requiring each owner. In `print_title` the
second way needs two borrows of `b`. The sentence names `b` once,
and both borrow sites link to the same change. The
[public reader](../../rustviz-lib/tests/common/page/loans.rs)
finds the issues from the arguments linked on the result.
Rustc can report just one borrow at that change. For the other,
the [edit check](../../rustviz-lib/tests/common/page/loans/edits.rs)
supplies a fresh place of the same type at the competing site.
It requires this control to compile and the inserted use to
produce an error naming the remaining borrow and the change.

## How many issues can reach a result?

[Step 122](122-cost.md) replaces the following all-pairs bound
with a count of possible transfers and separate limits on the
statement positions and the instruction scan.

**Every issue has a distinct entry in the compiler's borrow set.**
For a function with a call that can combine reference inputs, charge
the product in [the earlier rule](30-results.md) using the number
of entries in that set. Include private loans and every reference
local. A shared reborrow of an existing reference may add a carrier
without adding a loan. The [size check](../src/steps/lowered.rs)
also multiplies by the longer of the instruction and row counts
and by the number of visits. The
[second count](../src/steps/audit/listing/cost.rs) visits each
issuing assignment. The limit stays at 1,200,000. The
[ancestry charge](67-carriers.md) still covers alternative
definitions and intermediate links.

## Limits

These drawings use a single installation of each reference on a
visit. A choice within the arguments of a call taking a reference,
a conversion of a whole arm from `&String` to `&str`, and a
shared result through a mutable input still have limits. The
programs are checked without running them. The slice in
`preview` assumes ASCII titles.
