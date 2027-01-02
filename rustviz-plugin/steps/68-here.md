# Which choice does “in this arm” refer to?

In [another_arm](68/competing.rs) the inner `if` has no
use of `p` after L15. The other arm of the `match` has one
on L19. “In this branch” would point to the inner choice.
In `another_value` the name appears later, but only in
the same branch and after a new assignment. Neither the
innermost split alone nor the last line using the name
decides this question.

Keep the domain, observations and charges of
[the table](68-picture.md), the [next-value
rule](68-receipts.md) and the [dates](19-lines.md) of
[90](90-joined.md). This refines the scope of one
explanation in E and F of [67](67-carriers.md).
It applies to a last use and to an end at the entrance
of an arm. The latter can occur in an empty arm.

## E · A later use on a different visit

A use of a name is a named read, mention, borrow or
access through the pointer, including a write through it.
A write to the binding installs a new value. It does not
use the old pointer. Dates of occurrences of names are
the source lines of their tokens. For an end use the
date of completion of the last demand. Its row and the
row of the return agree, even when the link names an
earlier operand. For an entrance use its
line, including the test line for an unwritten skip.

Fix one last-use clause, its list of declarations `S` and
that date `d`. A competing use at an enclosing split is
a use of a member of `S` on a line greater than `d` on
a complete visit taking another entrance of that split.
Take the innermost such split and use its word, “arm”
for `match` and “branch” for `if`. If there is none,
omit the phrase. In particular a split whose join has
been passed is ineligible. The choice is lexical. It
does not decide that a later mention of a name uses the
same value. [Which receipt](68-receipts.md) is still
checked independently.

For the [writer](../src/steps/page/branch/table/view.rs),
let `V` be the union of the [visit sets](../src/steps/page/branch/table/labels.rs)
on all such later lines for the names in `S`. At split
`b` with selected entrance `a` the test is

    V ∩ (C(b) ∖ C(a)) ≠ ∅.

The entrance sets partition the arrivals at `b`.
Consequently a witness of this intersection is exactly a
visit with a competing use. This includes uses in the
continuation. In [choose](68/longer.rs) `read(best)`
follows the join. On the skip it reads the very value of
`best` replaced on L4 on the other visit. Counting only
tokens between the braces would miss this case.

Ascend from the written position of the payment to the
split of each enclosing arm. Each step strictly decreases
the date in the operation order. All contributors to this
payment at this site have those enclosing arms, the same
dates and the [same tuple of names](68-kept.md). The
phrase delimits the entire negative statement, including
any promise of an assignment. The actual reasons,
debts, recipients and links are unchanged. The relative
order of the marks therefore still gives the drawing in
[68-picture](68-picture.md).

## F · Check from the individual histories

For each [visit](../src/steps/audit/mod.rs) retain the
greatest line using each declaration. A greater line
exists exactly when that maximum is greater. Locate
the [payment](../src/steps/audit/contract/loans.rs) by
event number and byte at a cut. A turn contains it
from its entrance (inclusive) to its join (exclusive).
For an event the byte component sorts after all the
sites on its cut. For an entrance use the end of the
test. Hence nested empty turns are also separated and
the containing turns agree with the writer's ancestor
chain. Search them inside out. Look for a visit with
both a different selection at this very split and a
later use of one of these names. The selection and use
must belong to the same visit. By the partition argument
this recovers exactly the required phrase. Check both
projections of the sentence. A correct date alone cannot
vouch for the scope of its claim.

The [check on the final sentence](../src/steps/audit/contract/references/claims/ends.rs)
also has to look outwards. For an event it reads the ranges of
event numbers. For an entrance take its own turn and all the
selected bodies containing the source extent of its choice.
The extent is nested in those bodies by construction. A sibling
is disjoint, and an earlier choice with the same event count
cannot contain this extent. This works even for the empty
`_` arm on L39 of [at_entry](105/at_entry.rs). Its sibling
uses q on L37, **earlier**. The competing use on L42 belongs
to the other branch of the enclosing `if`. The sentence
therefore begins “In this branch”. On L22 the roles are
reversed. L48 needs neither phrase.
