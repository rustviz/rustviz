# What does `!` apply to?

Both conditions in [reverse and first](53/whole_test.rs)
start with `!`. In `reverse` it negates the answer to the
comparison. In `first` it changes just the left operand. Use
the rule of [44](44-not.md) in the wording too. Starting
with `!` is insufficient.

## Rule

Keep the membership, limits, drawings and hypotheses of 52,
including Rust 2024. The two short-circuit operators `&&`
and `||` can give a reason for exclusion even in a body with
no written `if` or `match`. In such a body take the least
witness among just these two kinds and the direct reassignment
of [49](49-holders.md). With a choice the ordering and set
of candidates are unchanged.

## A–F

The binary operators in the straight language need both
operands. In `alone` the MIR has an alternative with no use
of `b`. This matters even if the only action on `b` would
be a copy. Neither binary short-circuit operator has a
production, even for a literal operand. Use the operation
in typed syntax, so two applications of a borrow operator
supply no evidence for this rule. There is no change to
the construction or comparison of histories in A–D.

Both enumerations in [48](48-notices.md) already identify
the occurrences. Taking the minimum after filtering the set
of witnesses agrees with retaining the minimum of the filtered
set during the traversal. Do **not** enable the other reasons
for a function with a choice by seeing a short circuit. In
particular a mutable local reference can be quite ordinary in
a straight function.

For E and F, the positive evidence for `!` outside the chain
is an occurrence whose consumers do not lead by negations
alone to the condition. This includes the left operand in
`first`. The claim about a final call in 49 concerns a
function call. A printing macro supplied a single variable
does not furnish such a call in the written program.

In `chain` the membership walk stops at a name in a pattern.
The rule for a direct `if let` does not apply to the whole
chain. The independent witnesses agree on `&&`. The
[driver test](page/notices.rs) checks both results. The
[client tests](../../rustviz-lib/tests/corpus.rs) require the
ranges of the selected obstructions, including the two
occurrences of `r` in separate functions of `same_holder`.
The statements about earlier patterns, operator application
and the final call are still consequences of the same
typed facts.
