# The second independent reader

[The archived reader](../../reader-check/v2/reader_check.py) ran unchanged on written39b with seed 42, all type and holder questions, and 41,000 requested use probes. The [per-rule table](reader2.md) has 7,051 findings, down 65 from written37. Type disagreements stayed at six, Copy at zero and reference targets at six. Borrower findings increased from seven to twelve. Missing reference mutability statements moved from 549 to 537 and await a wording decision. This is the baseline before the changes to panel rows and grouped returns. [Strict results](../outcomes.md) on those pages were 2,618 in review, 1,828 undecided and 403,157 confirmed.

## What changed in a closure

The 40,181 tested predictions disagreed with rustc 169 times, down 58. All 169 are in closures. The samples differ in size by two. We [compiled each of these edits again](../../tools/reader_followup.py), with a control at the same point. [MIR before and after](environments.json.gz) shows the capture field, the closure receiver and the full list of errors with their spans.

- **109 E0596** in 41 programs. Each diagnostic names a binding that was not declared mutable.
- **25 E0507** in nine programs. All 25 environments are passed by mutable reference. In 22 the field holds a mutable borrow. In three the field owns the value. In both cases moving a non-Copy value out through this receiver is forbidden.
- **35 newly accepted operations at the insertion** in 16 programs. Every edit changed the capture. Thirty moves changed a shared capture to owned. Five changes made the capture mutable. Of the edited programs, only two moves and three changes passed as a whole. Rustc refused the other 30 at other positions. In the first case, moving prices changes the environment from `&Vec<i32>` to `Vec<i32>`. Rustc can no longer accept the later use after the closure. The five new borrower findings concern these captures too.

The 89 type strings that expose a closure location and the six type disagreements are separate. The latter all occur when the closure captures a dereference of a variable and the page gives the type of the referent beside the name of the reference.

## After swapping two references

[The 76 paired trials](paired.json.gz) each have a separate successful control. In `borrow_end_nll`, `destructure_cycle_1343` and `ref_swap_keeps_borrow`, remove neither, one or both subsequent pushes. At the three gaps around those pushes, ask for a mutable borrow of each original String. **Both are blocked until the last remaining push.** The 72 replies agree in all three programs, including acceptance after removing both pushes. The compiler's label alone does not identify which place a particular variable now points to. The [tuple assignment test](../../../rustviz-plugin/src/checker/tests/boundaries.rs) checks the two arrows and the continued restrictions independently.

In `inline__two_borrows_top` the uses of `r2` and `r` independently block mutable access to `p`. E0502 survives removing either one, disappearing only when both have gone. E0596 survives all four edits because `p` is immutable.
