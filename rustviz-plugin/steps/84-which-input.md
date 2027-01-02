# Which input has to stay borrowed?

    fn title<'a>(a: &'a mut String, b: &'a String) -> &'a str {
        a.trim()
    }
    fn append<'a>(a: &'a mut String, b: &String) -> &'a mut String {
        a.push_str(b);
        a
    }

At the definition follow the actual address reaching the return
place. In title it uses a shared loan through a. In append it uses
a mutable loan through a. Neither definition hands on a borrow of b.

At the call the answer comes from the declared interface. Both
inputs to title have the result lifetime. A use of its result
requires both arguments, even though the body only reads a. The
second parameter of append has a different lifetime. Its loan ends
at the call in `let q = append(&mut s, &t);`. Now a change to t
before using q is allowed. Replace the second lifetime by the first
in the declaration and the change is rejected.

## One rule for each question

* Which arguments are required? Take the lifetime at the result,
  follow the declared outlives edges back to its prerequisites,
  and take the argument occurrences there. Exclude those already
  required to last forever. Check that list against the compiler's
  region edges at this call. Mutability plays no part in this test.
* Which permission goes with each argument? Read the instantiated
  formal at that position. Verify the argument's own construction,
  including any adjustment. A shared result can keep two exclusive
  loans alive. A mutable result can keep a shared loan alive. The
  latter is a requirement, never a licence to write to that input.
  A mutable result still needs a possible mutable supplier.
* Who receives the address? Follow the call destination and its
  adjustments as in [passing it on](84-to-the-caller.md). The
  public explanations name the loans required for the result. A
  later write is through that result. Even a single required
  argument is insufficient evidence that its contents were changed.

In the body a shared parameter already has a loan from outside
the drawing. Copying its address out requires no new local loan.
In a choice one visit can hand on a new loan through a mutable
parameter and another just copy a shared address. Check against
the actual transfers on each visit. Keep the check on every loan
required by the declared interface at callers, independently of
which arms of the callee happen to use which parameters.

For separate checks compare a and b before the last use of the
result, then reverse the order of the inputs and let the result
pass through another call. Deleting a tie must fail even when
the remaining transfer is the only possible source of the mutable
address. Changing an unrelated input to a required one must fail
even when no statement would have used it in the meantime.

## A previously saved address

    let r = &*b;
    let q = given(a, r);
    let after = &mut *q;

Passing r second cannot put the creation of its loan after
the borrow of a. The argument order and the issue order can
differ. Use issue identities to check the union. In a chain
every parent must be present before its child, independently
of the order of siblings. The defining instruction of each
input and its own transfer into the result still matter.
Several distinct arguments can use the same issue.

Follow the reasons for the shared restriction on b down
through the mutable result and its reborrows. Looking for
only a copy at the installation of after would lose this
case. At a reborrow change to the earlier receipt it uses.
At a copy or move keep the same origin. Stop at the loan
itself or at its supplying call. Read this back by following
the writes in reverse. Require that the shared issue occurs
on the independently derived path from the receipt.

## Reading the page back

The public test can check a named, uniquely declared call
against the signature in the program. Read the return
lifetime, close it over the written bounds, and compare
the required positions with the complete argument ranges
underlined on the result. A literal can have a required
position with no corresponding local issue.

Independently walk the input arrows on each visit. Stop at a
borrow, including a shared borrow alongside a mutable one.
When an input is a copy, go back to the receipt in that
column at the date of the copy. A shared parameter has no
such local receipt. When the address comes from a nested
call, follow the inputs of that call. Collect each site
once and each owner name once, even for two uses of the
same address. Compare the name groups with the sentence
and keep the individual sites for the questions at later
lines. A missing or extra link, a repeated loan treated as
two owners, or a required shared loan counted as the only
mutable one would give different answers.

## A shorter lifetime

    fn shorter<'a: 'b, 'b>(p: &'a mut String) -> &'b str {
        p.trim()
    }

Here p supplies the result, even though its formal lifetime
does not have the same name as the result's. The compiler
must be able to prove the input lasts at least as long as the
promised result. At a definition check the implication from
the input's universal region to that promise in the declared
assumptions. At each intervening call check the implication
from the particular argument's formal region to the called
function's result in that instance. The next transfer starts
at this result, which can itself have a different lifetime.
The compiler's region edges still have to justify each
transfer. The bounds can be transitive or mutual.

An input already required forever is different. Discarding
the call result does not free such a borrow. The loan would
need a demand coming from the declaration alone, even if
the call returns no reference. A use of a returned address
is no explanation for it. Keep this case outside the local
loan rule until it can indicate that obligation.

## Controls

Try [different declared ties](84/giving_an_input.rs),
[a shared argument with a mutable result](84/keeping_both_inputs.rs)
and [outlives clauses](84/the_shorter_loan.rs). The installed
page test reads the links in the published arrows and compiles
edits at statement breaks. Its [test for a string literal](../../rustviz-lib/tests/delivery/short_circuit.rs)
removes an argument link while retaining every word and local
restriction. The [history changes](../src/steps/audit/tests/answers/required_inputs.rs)
alter both accounts at once. They should still fail the
independent check.
