# What can the caller learn from a mutable result?

In [update_count](54/update_count.rs), try reading count just before
line 10. Rust refuses. Move the read down one line and it works.
Now try writing through c again below the print. Rust would need the
mutable borrow to last across the print's immutable borrow.

## A · The caller can tell how long the input stays borrowed

**Using c keeps count borrowed mutably.** The
[written signature](../src/steps/written/interface.rs) and the
[compiler signature](../src/steps/lowered/interface.rs) each give
the result the same lifetime as the single reference input.
Require a fresh mutable borrow of one named local. The
[call instructions](../src/steps/replay/loans/calls.rs) must pass
that loan to this formal input and connect the result to the
destination at this call. Check every private reborrow too.

**The signature leaves the target of the write open.** In
[first_number](54/first_number.rs) the input is a Pair and the result
points to an integer. The caller's picture works even though the field
access in the function stays outside. The [history](../src/steps/history.rs)
treats the argument's contents as unknown after the call. The
[store](../src/steps/page/describe/indirect.rs) changes what left
points to. The first name that receives the reference identifies
that place for subsequent accesses.

## B · A second name can keep the same loan alive

**A move gives the new name the same reference.** In
[replace_label](54/replace_label.rs), next takes over from r. The
old String at the target is dropped before the new one moves in.
The [page check](../src/steps/audit/contract/indirect.rs) follows
the receipt across the move and checks both accesses.

**A reborrow adds a second loan.** In through and shared in
[update_count](54/update_count.rs), the new borrow restricts the
use of the first pointer. The [loan check](../src/steps/audit/contract/loans.rs)
also follows that pointer back to slot to explain the restriction
on the original integer. Neither reference identifies that integer
as its target merely by keeping it borrowed.

## C · Two different ends

**Returning a reborrow of a parameter leaves that loan live.** In
slot and label, the [written rule](../src/steps/written.rs) accepts
one mutable parameter and a tail consisting of its name or a mutable
reborrow through it. Follow the adjustments to the return place.
The [replay](../src/steps/replay/loans.rs) checks both region edges
at each instruction. The [page check](../src/steps/audit/witnesses/holders.rs)
follows the assignments back to the same parameter. The arrow goes
to the caller. There is no local release.

**Discarding the result leaves no later use to prolong the borrow.**
In [unused_id](54/unused_id.rs) the semicolon on line 9 consumes the
result. The [check](../src/steps/audit/contract.rs) requires that
event as well as the sign on id. In saved, a binding receives the
reference and the borrow ends on that line. In each case s can
move on the next line. See [the compiler edits](mutable_results.rs).

This step covers direct calls to local functions, with a named
recipient or a discarded result. Further reference inputs, passing
a named pointer to such a call, results chosen by a branch and
returning a local reference binding need their own checks.
