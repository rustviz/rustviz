# How many borrows end at this call?

In [swapped titles](77/swapped_titles.rs), each arm borrows both
strings. There is one end for each string at the print. The links at
`a` go to the second argument on line 9 and the first on line 11.
In [one or two](77/one_or_two.rs), the first arm borrows `a` twice.
One end at the print covers both arms. A second end covers only the
first. Its link goes to the other `a` on line 9. The first argument of
`pick` cannot stand for both.

The [rule for separate ends](68-releases.md) applies with the
following additions to its hypotheses and proof.

## Order and links

Every path through the choices retains the order of its dependent
ends and the multiplicity at each owner. Each public reborrow has at
most one parent. A formatting borrow also depends on every input
required by the value being printed. All of these precede the
formatting borrow in evaluation order. Include an edge from it to
the first simultaneous ancestor on **each** contributing chain.
An issue sent to the caller has no local end. It cannot be that
ancestor.

The [drawing](../src/steps/page/branch/order.rs) follows parent
links. The [second calculation](../src/steps/audit/contract/loans/order.rs)
looks backwards along each checked path. The first simultaneous
member is the same in both orders. Taking sets removes only duplicate
edges. The order proof in 68 allows multiple parents. Each edge
strictly increases the pair of numbers used for ordering. Within
one position, counting on each path before merging prevents the
two arguments on line 9 from paying for one another. The extra
searches cost at most the sum of the lengths of the supplying
chains for the participating operands.

A common dot has a list of links for each selected visit. The
[reader](../src/steps/audit/marks/branch/family/payments.rs) checks
each list in visit order. In [two views of a line](77/two_views_of_a_line.rs)
the receivers on lines 5 and 7 are two ways to borrow what `line`
points to. The common end precedes the push. Exchanging the two
links would preserve the set of highlights and change both answers.

## An address and its lifetime

In [incoming numbers](77/incoming_number.rs) remove the copy to
`q` and the call `see(q)` together. On the change arm the loan of
`n` can now end at entry to that arm. With the copy present the
requirement reaches the replacement. It continues to the final
`see` on both visits. Only the skip passes an address supplied by
the local borrow of `n`. In `pass_number` the end at `extra` has an
arrow on both visits.

An argument can keep a loan through a required input of a nested
result even when its present address came from the caller. The
[instruction walk](../src/steps/replay/loans.rs) finds the last
operand at the call reached by the compiler loan. If the operand's
actual paths do not contain the loan, the walk takes the earliest
contributing name whose compiler local is reached by this loan.
The [source walk](../src/steps/values/choices.rs) uses the first such
name in the declaration graph. The [independent check](../src/steps/audit/witnesses/holders/lifetimes.rs)
walks the required positions of each nested result. The equality of
the named lifetime relations and the operand checks in
[77](77-receipts.md) give the same names in evaluation order.
Only actual paths supply a returning arrow. On the other visits
the owner still needs the dot and the reason. The end links back
to the operand of the final call, here the written `pass`.

The [compiler tests](../../rustviz-lib/tests/common/page/loans/edits/alternatives.rs)
isolate each competing input at an obstruction. They follow the
result's inputs on their own visits. For the assignment on line
14 in `one_or_two`, the competing sites include **both** arguments
of the first call even though the first conflict on that visit
cites just one. In [print_title](75/common_input.rs), the borrow
of `b` on line 9 reaches the result on both visits. The borrow on
line 8 reaches it only on the second visit, and is first there.
The disjoint sets in 68 are the visits on which each issue is
**first**. Two inputs of the same result can occur together.
For these direct loans of one place the earlier issuing arrow
precedes the later one on the path, just as their issuing
events do in the [history](../src/steps/values/carriers.rs).
Each printed cause must come first on some visit. Each separate
test retains the original list of primary diagnostics and
requires the retained issuing site. For a mutable result the path of
supplies also passes through its argument. The two walks must
agree on the issuing token and the track of its arrow.

The [page tests](page/releases.rs) check the precise columns and
the [alterations](../src/steps/audit/tests/paths.rs) exchange links
and visits. This claim concerns the admitted calls and publicly
tracked places. It gives the inputs required by the signature.
It does not infer which string the callee will select at run time.
