# 136 · What should change when the demand goes away?

This is a check on the [installed pages](../../rustviz-lib/tests/common/page/loans/edits.rs).
Keep the publication procedure, language and A to F of 135.
Use the [five controls](136/successive_demands.rs). Each experiment
compiles one edit, with the program in the Rust 2024 edition.

An attempted use can create a demand at a break without
making the reference available there. Use three relations.

1. An address actually arrives along a chain of installations
   before the break. This is the chain needed to explain a
   loss, including a loss of a reference received by a pattern.
2. The lifetime at a declaration has to accommodate several
   assignments, including ones *after* the proposed use. The
   declaration graph of [68](68-receipts.md) can have an
   incoming path even for a name which is still empty. The
   path ends at that declaration. It does not supply a value.
3. The demand added by an edit can connect an existing demand
   to a loan. This can cause a conflict beyond the insertion
   or in a sibling, by the interval argument of
   [69](69-witnesses.md). Conversely the compiler can use an
   existing demand as the last label of a conflict which the
   insertion already witnesses directly.

## Two experiments

In `before_fill` try reading `q` after the conditional
replacement. The compiler can object both to the absence
of a value and to the second mutable borrow of `a`. Require
the first error at the edit. Locate the other issue in
relation 2 and repeat the [independent place
experiment](../../rustviz-lib/tests/common/page/loans/edits/alternatives.rs)
of 68. Only the reports attributed to this issue may disappear.
In particular the initialization error, with every one of its
labels, must remain. A type stated on the empty declaration
to resolve an inference error must stay there in both trials.

For relation 3 separate demands as in the [two
scopes](../../rustviz-lib/tests/common/page/loans/edits/demand.rs).
In `scopes` use `s` immediately after the assignment to `a`.
Giving `p` independent storage before the first `read(p)`
can make the second use take its place on the diagnostic.
Require every new last-use label to name a unique reference
with the same issue among its predecessors. Repeat. Each
round must add a new pair of statement and declaration.
The number of such pairs bounds the experiment.

Before changing the program decide what each diagnostic must
do. A conflict before the edit on a common visit must remain
and end with a label on the insertion. Even the loss in
`earlier` outside the actual chain can be such a conflict.
Read the containing arms from the page and the written site.
A conflict *beyond* the edit or separated from it by an arm
can depend on an existing demand. Require that conflict to
disappear after separation. The new declarations cannot
precede the asserted issue or its first obstacle. Each base
must compile. At every iteration keep all other reports in
order with exactly their codes, labels and primary and
secondary spans, allowing only translation over the added
declarations. A demand label for a surviving designated
report is the sole site that can change.

Compare the breaks on either side of `read(&a)` in `crossing`.
Before that call, separating the use of `p` removes all five
objections. After it, only the objection at `read(&a)` must
survive. In `after_reset` the test and binding keep their
own objections. The additional one at `read(&a)` disappears.
An extra report cannot pay for any missing first pair, date
or stated action. Disambiguation of simultaneous inputs
still needs the further controls of [68](68-releases.md).

These are strict experimental predictions on the controls.
This procedure can decline to accept evidence, for example
when a shadow cannot be inserted in independent scope.
The general edit theorem uses the lifetime argument and makes
no completeness assumption on diagnostic wording.
