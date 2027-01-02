# Two arguments, two borrows, one result

In [`same`](71/two_returns.rs), `view(&a, &a)` borrows `a`
twice. Who made the first borrow? What keeps it alive? Where
does it end? The three answers have different domains.

Take [87](87-returning.md), including its expression
[positions](75-roles.md) and [call rule](83-arguments.md).
Require [stability of saved addresses](71-reassigned.md)
also at the object of an index. Keep the [visit sets of
witnesses](69-witnesses.md) through the [grouping of
reasons](85-groups.md). The following are the points of
contact between those arguments.

## A–C · Which operand?

Fix a visit and a call occurrence `c`. For an input at position
`j` let `S(j)` be the selected supplier, looking through the
save at the join if present. Let `K(j)` consist of the loans
carried by that operand. Start with its immediate issues and
include their predecessors as in [79](79-joined.md).
For a call result include the inputs required by the signature.
A loan can thus reach the same `j` twice. Count `j` just once.
A loan needed only by a lifetime constraint need not belong to
any `K(j)`.

For an issue `i`, distinguish these sets.

* The positions with `S(j) = i`. An actual borrow supplies
  at most one such position in `c` by the unique consumption
  of the expression. Copies have their own suppliers.
* The positions with `i ∈ K(j)`. In [`many`](69/two_inputs.rs)
  one of these sets is `{1,4}`, the other `{2,3}`.

The [source account](../src/steps/values/carriers.rs) gives a
supplier for each position. The [replay](../src/steps/replay/loans/calls.rs)
checks each saved local at that instruction against the
position and the requirements on its lifetime. Thus reading
forwards from `j` and reading backwards from `i` give inverse
incidence relations. Their common argument is the particular
input occurrence. Equal text or even equal required lifetimes
could not serve as this argument.

## D–E · Whose number?

Give a direct shared borrow its position when another direct
shared borrow of the same place and mode is present. Require
this and the same position on **every visit of the issue**.
Decide it [once](../src/steps/page/branch/table/packing.rs)
before copying the transfer to the receiving sign. A sign in
one arm can have a smaller audience than the issuing arrow.

To distinguish two such loans **ending** at the call, use
instead the second set of positions. For a formatting input
through a saved reference use its name once, in input order.
The borrow made for formatting itself is separate. Require
agreement on the entire list and the need to distinguish on
every visit paying this end. A narrower return arrow cannot
add a number to its dot. If the positions vary, as in
[`exchange`](69/two_inputs.rs), leave them out. Keep the
individual links under the ordinary [payment rule](68-releases.md).

For the converse, the [reader](../src/steps/audit/contract/loans.rs)
starts at the two ends, finds the operands carrying each
loan and looks up their actual positions. It recovers the
first relation separately from the [issuing arguments](../src/steps/audit/contract/references.rs).
The [family check](../src/steps/audit/marks/branch/family/payments.rs)
takes the set of local answers, including absence. It
requires the unique answer exactly when the set is a
singleton. These are the two universal tests above.

One sentence can give several reasons for refusing a use.
The [incidence rule](69-witnesses.md) applies to each cited
action before the shared conclusion. Project onto the visits
for each reason, retaining its own time relative to the
proposed use. Combining the conclusions is justified because
each is the same proposition about the same proposed use.
Combining the premises with one unqualified verb would
require each of the actions on all arrivals. In
[`second`](85/lost_inputs.rs) that test fails.

## F · Following a returned reference

The two loans in `same` end at the inspection of `t`.
Although the call has finished, the final parenthesis
of the initializer is the last token of the inspection.
In `until_replaced` follow the assignment to `p` through
its right side. That date concerns the restriction on
`p`. The result `old` can still be used later.

Apply the [endpoint lemma](69-joined.md) also to the issuing
call's promise about the end. The [checker](../src/steps/audit/contract/references/claims.rs)
follows the result to its last demand or earlier replacement.
It checks the actual terminal token if the identifying name
ends on a different row. For an [indexed copy](79/copied_at_index.rs)
the link to the call already includes the last bracket.
Keep that evidence once. The separate end of the loan must
still have the bracket. A projected cause, an altered list of
positions or a different last token changes this reading even
if the program contains only one occurrence of the call name.
