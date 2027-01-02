# When does the mutable borrow begin?

In [read](48/ready.rs) follow the result of pair into r. Copy it
on line 8 while y is waiting for push_str. The copy is allowed.
Add another copy after the call. It needs both x and y to have
remained borrowed. Rust now reports a conflict at y on line 7.

## The three dates

**The receiver reserves a mutable borrow.** Rust evaluates the
receiver before evaluating the argument. The earlier shared
reference is still usable during the argument. This is the
[two-phase borrow of step 16](16-exclusive.md). The compiler
marks the receiver as eligible for this treatment. A plain
explicit mutable borrow has no such interval.

**Evaluating the last argument ends the wait.** The mutable
borrow becomes active at the call. For [the first conflict](45-conflicts.md)
the compiler lists both the reservation and the activation.
Replay pairs them and retains the activation. In read, requiring
the result past that point would fail. The second push on x
gives a second compiler error if the read is late enough. The
dashes still explain the first loss, at the call on y.

**Returning from the call ends this mutable borrow.** In the
calls in this class the result carries no borrow of the receiver.
The call can change the receiver. No step here depends on whether
the callee actually writes. The [reader](../src/steps/audit/contract.rs)
requires the completion for this receiver and this call before
the gap, then checks its method token.

## How to read the lines

The [writer](../src/steps/page/describe.rs) underlines the method
and uses the completion event immediately before the call result.
The [sentence](../src/steps/words.rs) names this date. If the
method and the call are on different lines it also names the
method and says why it waited. In [next](48/same_row.rs) the
receiver is on the line above the method. The method and call
are on one line, so the short sentence suffices. In [named](48/ready_values.rs)
the parameter and method have the same spelling.
[Parentheses](47-names.md) identify the method.

Compare [the nine edits](witnesses.rs) with the original program.
The primary span on a new E0502 can start at the receiver,
before the call and even before the method. The [caption check](../src/steps/audit/captions.rs)
checks the date of activation, the reason and the name. The
[altered sentences](../src/steps/audit/tests.rs) test them
separately. These changes add no new kinds of calls or borrows.
