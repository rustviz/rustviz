# The same argument in two calls

In [pair](71/lost_input.rs) both calls have the same text.
The first result goes into a declaration. The second goes
into a field. Under [58](58-products.md) the second call is
an operand and the first can accept an entire decision. A
refusal citing the second argument must pass. Substituting
the first occurrence as evidence must fail. The old reader
could withhold even the drawing for `separate` on this page.

## A–C · Where can the argument objection occur?

Keep [69](69-witnesses.md). The two source checks in
[49](49-holders.md) ask different questions. One requires a
witness for the specific first failure recorded by membership.
Independently the other selects a sufficient explanation, if
one is available, for the notice. Recheck the first even if
the student will see only the second.

Use three predicates on expression positions.

* `A` asks for the restriction inside a call argument.
* `P` asks whether an expression is an operand, including `A`.
* `N` asks whether it lacks the role of a unit statement. A
  declaration initializer satisfies `N`, even one of type `()`.
  So does an operand.

The predicates are nested in that order. Assume evaluation
of the structural membership check reaches a decision.
Start with `A` at the decision. Work [outward](../src/steps/audit/choices/arguments.rs)
on resolved HIR parents. The following rules give inverse
images. Stop whenever the result is constant.

| Consumer of the current expression | `A` | `P` | `N` |
| --- | --- | --- | --- |
| Test, including its leading negations and `if let` | no | yes | yes |
| Selected arm of an admitted decision | no | no | non-unit result |
| Calculation, update, construction field | `A` | yes | yes |
| Whole non-unit call or decision assigned to a name | `A` | `N` | yes |
| Other assignment input, including a write through a pointer | `A` | yes | yes |
| Block tail | `A` | `P` | `N` |
| Declaration initializer | `A` | `P` | yes |
| Expression statement | `A` | `P` | `P` |
| Explicit return | no | no | yes |

For example an assignment to a name privileges the whole
supplier only in statement position. Thus `P` on its input
asks `N` about the assignment. This is the only way to start
asking `N`. An implicit final tail reached with this question
has unit type, so it has statement position at the outer
block. All three questions still open at that boundary
therefore answer no.

A tuple constructor written with parentheses is a field
consumer, identified by the resolved constructor definition.
At an actual call, first check that the current expression
is an argument. If this is the original decision, an adjusted
reference input, including the receiver, gives the distinct
reference objection. Otherwise a unit decision suffices for
`A`, and a non-unit decision needs `P` of the call. In the
remaining case the argument containing the decision has a
different root. That root cannot itself be a decision as a
test or arm would have ended the search. Such an argument
always satisfies all three predicates.

To prove the table, expand each clause of
[the position rule](../src/steps/written/branches.rs) once.
Tests reset to an ordinary operand and an arm inherits one
of the two result roles. A field inherits the argument
restriction and otherwise starts a fresh operand. The
assignment exception gives the calculation above. In a
block the tail has the block's role. In this class an
operand block passes its operand restriction to every
statement. The other two block roles give ordinary statements
and initializers. The call rule is exactly the distinction
between a chosen whole argument and a computation containing
a decision. Induction over the enclosing consumers proves
the claim for the reached occurrence. The parent search
reads neither the position supplied by membership nor any
instruction. The scanner still requires the exact expression
span and keyword.

## D–F · A neighbor on the same page

No new drawing is due for a rejected body. The different
explanation selected for display still needs the independent
source and index witnesses of [48](48-notices.md). For each
neighbor, inventory, membership and every drawing obligation
are unchanged. The additional successful pages arise because
a **true** raw objection can now be verified at its own site
before checking the other functions. The
[test](../src/steps/audit/tests.rs) moves just this objection
within `pair`, retaining the same page and both calls.
