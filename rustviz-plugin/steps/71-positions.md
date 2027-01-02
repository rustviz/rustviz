# The two arguments of `keep`

In [pair](71/lost_input.rs) both calls have the same text.
The first result goes into a declaration. The second goes
into a field. An objection citing the second argument must
pass. Substituting the first occurrence as evidence must
fail. The distinction here concerns the *position* of the
call. It is independent of what `keep` does.

## A–C · Whose operand?

Apply the [position rule](../src/steps/written/branches.rs)
after [83](83-arguments.md), with the [store rule](78-stores.md).
The table for the original step 71 predated the treatment of
a complete supplier to `*slot`. Here `through` and `separate`
both draw.

[Membership](75-roles.md) records the role of each expression.
For the independent check, [recover](../src/steps/audit/choices.rs)
the role from the HIR parent and the identity of the child.
Check the keyword and the precise source range before using
the role. Apply [49](49-holders.md) to the first recorded
objection even when a second, more specific one supplies
the displayed sentence.

Here is the positional argument for `pair`, `record` and
`constructor`. The immediate consumer of each choice is the
function `keep`. A non-unit choice supplying a complete input
to such a call can be a result when the call itself is a
complete result or a statement. A tuple component or
construction field requires an operand. These fields include
the child of `Total`. Its resolved definition is a constructor.
These facts follow by inspecting the parent of each call,
including the actual index into the tuple or field list.
Thus every example has a witness at the argument of the
second kind of call. The earlier argument in `pair` has no
such witness.

More generally a block tail inherits the consumer of the
block. A field or an arithmetic input supplies an operand.
In an assignment to a name or through a name, a complete
result in statement position has the exception of
[78](78-stores.md). There the question about the right
side becomes a question about the assignment. Enclosing
tails preserve the question. A statement discharges the
demand for statement position but can itself be inside an
operand block. A declaration initializer needs a value.
The [parent walk](../src/steps/audit/choices.rs) carries
this one distinction with it. At a restricted subscript or
receiver position check the operation and adjusted type
directly. This uses the same independently verified roles
as for a call which *is* drawn.

## D–F · The neighbor

The first objection and the visible explanation can have
different witnesses. For example, a field containing a
choice can explain why `pair` has no drawing. That gives no
authority to exchange the two arguments in the raw account.
The [test](../src/steps/audit/tests.rs) makes that exchange
with the same text on the page and requires failure. A
correct local refusal leaves the other functions, their
inventories and the drawings of `keep`, `through` and
`separate` intact.
