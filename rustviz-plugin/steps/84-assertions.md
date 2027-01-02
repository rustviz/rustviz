# What is borrowed by an assertion?

```rust
fn check(mut title: String, copy: String) {
    assert_eq!(title, copy);
    title.clear();
    println!("{copy}");
}
```

Like addition with overflow checking, an assertion has a
normal continuation and can panic. The lesson follows
ordinary exits. On that continuation the assertion has
not taken either String. Nevertheless both places have
been borrowed. Changing the second operand to
`{ title.clear(); copy }` gives E0502 with the first
argument as the conflicting borrow.

## A · One successful edge

Start with the identity of the standard macro. An alias
retains it and a macro written in this program does not
have it. A generated test has to have a private failure
successor. Check an actual call without a return edge to
the panic routine in the compiler library. For equality
require the diagnostic for the right comparison, the same
two addresses and an absent message. Neither a name in the
program nor the starting byte of an expression can stand
in for that edge. Check the failure block, the edge back
to ordinary execution and the value installed there.

For assert_eq the equality must hold on that edge. For
assert_ne the same equality must be false. In each case
one switch completes an operation. The operands are still
ordinary expressions, with all their own choices. Even
the true and false assignments to the same temporary of
`assert_eq!(a && b, true)` must remain separate. Count the
paths to normal return again on the uncontracted graph.
Leave the two successors in rustc's borrow and move data.
An unreachable continuation cannot pay for missing
ordinary operations.

For a single Boolean, `assert!(condition)`, there is no
tuple. Test the condition. Charge the read at its own
position to the written assertion. A switch on a condition
need not materialise a Boolean. In particular, when failing
an assertion is the *only* continuation of a short-circuit
arm we must neither give that arm an ordinary continuation
nor silently omit a written alternative. This is the same
issue as an arm ending in an early return. A message with
its own arguments would also have evaluations visible
only on failure.

## B and C · One borrow per operand

Use the shared argument tuple, as in
[formatting](84-format-arguments.md). Recover the addresses
in evaluation order, including any computations supplying
them. Tie each to its field in the generated tuple. On the
pinned compiler the borrow instruction itself can have the
span of the *macro definition*. The two source positions
must come from the arguments at that invocation. Resolve
a named place from the actual MIR local and check it
against the written binding. A scalar computed on the
stack needs its own private loan. A promoted constant
instead needs the [closed computation](84-promoted.md).
An owner made in an argument must survive the comparison
and then be dropped once.

Follow the region transfers into each field and out to
the corresponding private pointer. There are two ways to
read the pointers. Scalar equality copies through each.
An overloaded comparison reborrows both and calls the
equality operation for these types. Even after that call,
the failure edge could still need the two addresses to
explain the failure. Hence check liveness to the decision,
and end the two loans at completion on its success edge.
The two inputs can be the same place. Distinct occurrences
still need distinct issues.

## D through F · What survives

The completion has the ordinary release and drop rules.
There is no editable statement in the generated comparison.
The first place has already been borrowed at an editable
position inside the second operand. An existing loan used
through either reference must also last. A statement after
the assertion can change an owner if no other restriction
survives. Check by making those edits with rustc.

Use the assertion name and both written occurrences for
the public links. The public reader has the syntax and the
spans of both expressions. The plugin check has a fresh
walk over the expanded syntax and another over the checked
operands and private transfers. Require two matching inputs
and exactly their own loans, ends and choices. No private
tuple, panic call or failure-only binding is a student's
column. Substituting text, a different occurrence of the
same name or a borrowed copy for a move must be detectable.

## Checking the claim

In [checking_two_titles](84/checking_two_titles.rs) read
`change`, `repeated` and `many_lines` first. The assertion has
two input loans even when written with one name twice.
The check on the expanded source takes each operand from
the resolved tuple. Swapping the two inputs in *both*
accounts of the execution or changing *both* comparisons
to inequality still fails this check.

Two details of this compiler mattered.

* Runtime drop elaboration can renumber the success block.
  Carry the label on the original switch through that pass.
  Use its successful bit to follow the new successor.
  A switch deciding whether to run a drop has a different
  label and tests a drop flag.
* In `assert_eq!(title.trim(), "Rust")`, the second address
  has type `&&str`. Its promoted body has a single literal.
  Its two lifetime positions travel together through the
  generated tuple. An overloaded comparison on a reference
  has a fresh lifetime for the input and a bound from the
  inner position at that instruction. Require both. A
  private address of a literal owes no owner column.
  Conversely taking a reference out of a list reads a
  stored lifetime position. The identity of that operation
  matters even when the two results have the same type.

For sixty compiler controls use three mutable Strings
`a`, `b`, `c` and `let mut books = vec![&a, &b];`.
In each position try no change, move the list, clear the list,
or append a character to one of the three Strings. All six
edits succeeded immediately after comparing a title with
another or comparing `books[0]` with `&a`, without a later
use. In the block supplying a second argument the result
depends on the first.

| First argument | Rejected edits in the second argument |
| --- | --- |
| `a`, `a.trim()`, `&a`, or `t` from `let t = &a;` | Change a |
| `a.clone()`, `a.len()` | None |
| `books[0]` | Move or clear books, change a or b |

A final control puts the edit after comparing `t` and `&c`,
before printing `t`. Rustc again rejects changing a.
The compiler controls concern these exact programs. They
do not establish completeness for other macro expansions.
