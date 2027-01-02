# 139 · The loan behind the first one

This is an installed check. It adds a prediction to
[136](136-probes.md) and changes no membership or judgment
of [138](138-borrowed.md).

In [`twice`](139/other_issue.rs) try `&q` at the end of the
`else` block. The assignment to `p` through `q` on the
other leg makes the lifetime at `p` relevant. On this leg
there are three mutable borrows of `b`. Call them `i`, `j`
and `k` in source order. Rust reports `i` against `j` and
`i` against `k`. There is also a report on `a`.
The first report about `b` does not exhaust the effects of
the second assignment. For comparison, an inserted `&p` here
gives just `j` against `k`.

**Prediction.** Give `i` independent storage, using the
experiment of 68. Require all the labels of the objection on
`a`. Also require `j` against `k`, with its last use still
at `&q`. Finally separate `i` and `j` together. Require
just the report on `a`. Each base must compile without the
insertion. Separating `j` first would introduce an immutable
read of `b` while the demand on `i` remains.

The [installed check](../../rustviz-lib/tests/common/page/loans/edits/alternatives.rs)
forms the sequence before it runs the experiments. At a new
access rustc may stop at the first conflicting loan. Look for
its successors among the *obstacles* in the original E0499s.
An operand there must itself be an exclusive issue on the
same place, on an incoming way and in the lifetime predecessors
of the edit. The ordinary checks have already located the
initial issue, the obstacle and the use. No further issue
can be added in response to a changed diagnostic.

For each prefix predict the entire remaining list. On
the designated reports remove earlier conflicts through the
new issue itself. In the later ones change only the earlier
borrow span to the span which rustc had called the second
borrow. Preserve codes, primary and secondary labels, all
other spans under translation and all multiplicities.
Finally the exclusion of all designated sites has to remove
precisely the original designated reports, keeping all the
rest. In `third` two intermediate lists have to agree before
that last comparison. An unexpected report still fails the
experiment. This prediction is useful on the examples.
There is no completeness assumption on rustc's choice of
diagnostics in the general proof.

## A demand at the edit and a later label

In `across`, read `p` after the second assignment to `q`.
The first loan of `a` conflicts with its replacement. It
already suffices to invalidate `p`. There is a second
diagnostic at the edit itself. The initial reborrow through
`p` supplies `q`, and on the other branch a reborrow through
`q` supplies `p`. These are predecessors in the declaration
graph, although the initial address no longer arrives at
`q` on either way. rustc cites the later use of `q` on that
branch. A control with the second reborrow omitted has only
the first diagnostic.

Require the cited reborrow in the cycle and the complete
three labels of the second report. Predict its disappearance
in **two** separate experiments. Replace the issuing operand
by an independent place as above. Starting again, separate the
demand by shadowing its keeper as in [136](136-probes.md).
Here the cycle can span branches. Start at the outermost
statement enclosing that demand after the cited issues and
conflicts. For example, at the top of the first arm the
label cites the read there. Separating just that read leaves
the reborrow on the other branch. The report can then
cite the insertion itself as both use and obstacle.
Separating before the `if` must remove the tie straight
away. Both experiments must keep the first report with
all its labels. An objection to the new use alone never
counts as evidence of the earlier loss.

## Compatible issues

In `shared` the new demand on `p` needs a later loan than
the one rustc first reports against the assignment to `a`.
Two immutable loans of `a` can coexist. Neither supplies
an obstacle to the other. The E0499 construction above
would miss the second one.

Take a single report on an earlier demanded issue and
a unique printed pair with this obstacle. Independently
locate the explicit shared inputs on this place up to the
obstacle, on incoming ways, including the demanded issues
and the printed issue. The report must start with the
first. Predict the same report on **each** input alone and
on each remaining suffix, with the borrow label on the
first remaining input. After all have been separated, the
report must go away. As before preserve every other label
and report. The obstacle, rule of refusal, date and
membership of the printed issue on the path still need the
usual checks. No prediction from a cycle or an extending
call is discharged by this rule.

In `copies`, asking for `p` after `edit` cites the first
borrow of `a`. On excluding it the compiler cites the one
in `r`'s initializer. Only on excluding both does the report
name the input in the first arm. The initial copy to `q`,
the assignment back to `p` and the assignment from `r` in
the other arm explain why a demand can reach all three.
The same experiments work for `q`. Asking for `r` there
needs only its own input. These tests concern distinct
claims. A loan that rustc has reason to consider need
never have supplied this particular variable.
