# Which block comes first?

In [announce](44/turned_around.rs) one block prints the title
and one passes it to `keep`. The test is `!ready`. Which block
is on the left? Follow `title`. Could you add a use of `name`
after the join?

## Rule

Keep [43](43-contract.md). A Boolean condition of an ordinary
`if` may start with any number of built-in Boolean `!` operations,
with the usual grouping. Require the operand underneath them
to be an admitted condition. This includes [a call or a
comparison](44/which_test.rs). The rule on the tested Boolean
name in [28](28-fresh.md) uses that same operand. Interpret each
`!` here as part of dispatch. This gives no rule for saving a
negated value, applying a user implementation of `Not`, or
short-circuit evaluation. The latter would require an additional
choice before completing the test.

## A through C · The same questions

Use the assumptions of [21](21-if.md). Write `t` for the
operand under the leading negations and `c` for the entire
condition. Reading `!` of a built-in Boolean already evaluated
can neither inspect a place nor change a receipt. Each operator
only exchanges the roles of true and false. By induction, `t`
is evaluated once. If its Boolean result were `b` the block
reached would be the first exactly when `b` equals the parity
complement, true for an even number of negations. This is an
edge correspondence. The history still ranges over **both**
answers, including the two in `always`.

Keep the operations, uses and links of `t`. Record the whole
`c` as the test position. There is no complete statement in
the surrounding operators, comments and grouping, so there
can be no edit after `t` until the choice of body. A break
within a block in `t` remains before dispatch. This also
proves that extending a keeper to this dispatch and taking
the intersection of the answers as in [43](43-contract.md)
uses exactly the right future occurrences. Charge one split
at the beginning of `c` and one join as before.

## D1 · Two accounts of a reversal

On the [typed tree](../src/steps/written/branches.rs), peel
only immediate unary nodes with Boolean operands. Check their
source and adjustments and exclude overloads. Match each
operator to a distinct bang in the original tokens. In
particular an identity macro cannot pay for an operator by
forwarding the source position of its argument. A joint `!=`
is a separate operator.

On the pinned compiler the [instruction reader](../src/steps/lowered/flow/conditions.rs)
sees an ordinary Boolean switch on a temporary with the
span of `t`. Each enclosing negation reverses which destination
takes zero. There is no additional instruction to negate that
temporary. Recover the prefix from the token stream, after
accounting for standard macro invocations. From an actual
`if` token count opening parentheses and bangs up to the last
leading bang. Its following token must start the operand of
exactly one ordinary switch. After this operand require the
corresponding closing parentheses followed by a block. Any
grouping entirely inside `t` already belongs to the operand.
Every remaining bang and every putative prefix needs a
witness. Thus a bang elsewhere cannot silently change the
decision.

Use the recoverable parity to order the actual successors
for enumeration, forward replay and retained-drop checking.
The [walk](../src/steps/replay/outline.rs) checks that order
against the value required by the typed condition for entry
to the first block. Interchanging the entries would fail even
on `empty` where there is no operation to tell the arms apart.
MIR still has to justify the entire computation of `t` with its
own operands and positions.

## D2 through F · One split

Both arm headings, the occurrence of the split and its order
on the page belong to the full condition. The [third walk](../src/steps/audit/contract/basis/blocks/arms.rs)
requires the operations of the inner operand and locates the
cut at the end of the whole condition. The separate HIR
census verifies that extent directly. No mark, demand or
caption is owed for the exchange of successors itself. Apply
the projection, ink, interaction and inverse arguments of
[43](43-contract.md). In particular the left leg always belongs
to the first block. It never labels a possible value of a
variable.

The [driver tests](conditions.rs) distinguish a constant, an
ordinary input and a computation. They check the grouping of
the test independently of that of the comparison. The
[reversal control](../src/steps/lowered/flow/conditions.rs)
changes the edge order even for a switch without arm contents.
