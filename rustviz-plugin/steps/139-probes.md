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
