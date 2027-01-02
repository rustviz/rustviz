# When an argument changes the pointer

In [during](71/reassigned_ref.rs) rustc accepts
`add(p, { p = &mut b; 2 })`. There are two different facts.

* The call takes an address prepared from the old `p`.
* The assignment ends a restriction on `*p` before that address
  is used. A later use of the name `p` would reach the new value.

A history that admits only one date for the end of both
obligations cannot explain this example. An explicit `&mut *p`
also makes the distinction necessary, even without a two-phase
borrow. The following restriction applies before any history
is made.

## Rule

Keep [71](71-positions.md) with one additional source condition.
In each call, count the receiver as the first input.
This includes [indexing](../src/steps/written/indexing.rs).
The object precedes the key, including both bounds of a range.
Consider any
input giving a reference by borrowing through a binding `p` of
type `&mut T`. Include a written borrow and an automatic one.
Follow a block to its tail, a decision to each result arm
and a slice conversion to its input.
Stop at a value read by copy or move, or at a further call,
which has its own inputs to check.

No later input of this call may contain an assignment to that
binding. The test is on the written expressions, independent
of any path condition. A write to `*p` and an assignment to a
different `p` in an inner scope do not qualify. The rule does
not require a choice in the function.

## A–C · Which assignment?

The [source reader](../src/steps/written.rs) resolves every
place to a binding. For each mutable reference it retains the
most recent direct assignment visited. A declaration introduces
a fresh binding. A compound update can only store a number.
A call through a reference can alter the referent, but the
parameter types in this class cannot transmit the location
of the reference itself.

The reader [asks the question](../src/steps/written/borrowing.rs)
when all arguments have been read. By induction on a result
expression, the possible suppliers relevant here are exactly
the leaves `Borrow` with `through` set, reached by the three
result clauses above. Converting a pointer to a slice changes
what it points into and keeps its dependence on the base. A reborrow through a shared binding has
its own `Share` form and no new such issue. For each supplier
compare the recorded assignment with the interval from the
**end of the whole input** to the end of the call.

To see sufficiency, ordinary source spans of inputs are
ordered and disjoint. The receiver precedes the other inputs.
The forms expanded from standard invocations cannot contain
such assignments. A direct assignment in this interval has
to occur in a later input. For necessity, all operations of
one input are visited before any of the next. Even if several
later inputs or several arms contain assignments, the last
visited assignment must therefore still be in a later input.
An assignment in another arm of the supplying input itself
cannot qualify. This also proves the rule for nested calls.
The log needs at most one entry per binding. Each result
walk stops at a call, and visits no statements or tests.

Thus a successful source decision still satisfies every
previous premise. In addition a loan supplying an argument
in this way cannot lose its base to a direct assignment in
a later input. The remaining history construction and MIR
obligations apply without alteration. This lemma makes no
claim about a lifetime needed after the call returns.

## D–F · Checking a refusal

The [checker](../src/steps/audit/choices/reassign.rs) starts at
an assignment with exactly the reported bytes. It requires
a mutable reference binding and ascends HIR parents. At each
containing call it identifies the immediate input by compiler
identity and inspects **only earlier inputs**. It needs the
same local definition in a written dereference with a borrow
or in a built-in dereference followed by a compiler borrow.
Following only block tails and result arms gives the same
suppliers by the reference rules. A slice conversion can
be an adjustment on the expression itself. At an index
the parent walk reaches the key even from inside the
compiler's expansion of a range, and only the object can
supply a loan. Membership's ordering,
slots and assignment log are unavailable to this check.

The ordinary [notice rule](48-notices.md) still applies.
Absent a preferred explanation the page reads “an argument
reassigns a reference used earlier in the same call”. The
inventory also gives the checked range of the assignment. The
[control](71/reassigned_scope.rs) has three occurrences of
`p = &mut b` in `which`. Moving the evidence from the middle
one to either other one must fail, even if the membership
trace and the page both change. Other functions keep
their independent inventories, histories and pictures.
