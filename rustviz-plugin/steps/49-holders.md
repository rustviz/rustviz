# What can follow a choice of reference?

[Once and twice](49/one_call.rs) have identical arms. The
difference is the second use in `twice`. Even when both arms
borrow the very same variable the second call takes the
example out of [28](28-fresh.md). Counting the owners, or
even counting the assignments to `r`, misses this distinction.

## Rule

Keep the class of [48](48-notices.md) and extend its set of
sufficient obstructions. The judgement concerns the written
program with its resolved names and types. A sufficient
obstruction can be found in unreachable code.

**Initial values.** An assignment to a named reference with
a parameter or initialized local as its declaration is a
reassignment. Take its left operand. This witness applies
even in a body without a choice. A declaration with no
initializer provides no such witness. In particular the two
mutually exclusive assignments to `r` in `once_more` supply
no evidence of reassignment.

**The candidate pair.** At the outer level look for a
reference `let` taking a decision result, or an empty
declaration followed immediately by assignment of such a
result or by a decision with direct assignments to that very
local. Use a direct expression or the tail of each block for
the result. For assignments take the first direct assignment
to this local in each arm, including the tail. Only attempt
the following test when all arms supply such expressions.
A last expression, even an `if` without a semicolon, counts
as one operation. In the assignment form an `if` without an
`else` supplies its own reason.

With two or more arms, select an existing reference variable
supplied directly, or a borrow of a local other than an input,
at that expression. Failing such a witness, select the decision
if the remaining operations do not consist of just one call
with this binding as its sole argument. Here too a tail counts.
Allow the method form with only a receiver for this necessary
test. We make no inference that a candidate passing the test
belongs to the class.

**Other obstructions in bodies with choices.** Select a
`let` binding of mutable reference type, explicit `*` of a
named reference, a block giving a mutable reference, a block
supplying a reference to a `let`, or a `let` shadowing a
parameter. For arguments distinguish a whole decision at
a call taking a reference (including the adjusted receiver),
a whole decision supplying `()`, and a decision within
a larger argument whose root is no decision. For this
last test traverse all enclosing calls. Grouping parentheses
do not change the root.

## A through C · Necessary conditions

A second receipt for a reference requires the exception in
28. The exception starts with a fresh immutable holder, empty
until the choice supplies it. Each of the two deliveries
is a new direct shared borrow of an input. The common
suffix has exactly the one call. Match each of these facts
against the construction above. When there is no `else` the
assignment to the delayed reference has no counterpart. Any
other recognized candidate either supplies a reference as a
choice result or starts with a delayed declaration. Both are
excluded by the general choice rules. Thus each of the new
witnesses for candidates is sufficient. An earlier error such
as the wrong type of the holder need never be diagnosed.

For [36](36-with-19.md) the surviving mutable references at
a decision belong to parameters, with the extra uses confined
to direct calls. A load through a star, a write through a
star and an explicit reborrow through a star each violate
that restriction. A block delivering a reference to a `let`
is outside the result rule and cannot be one of the blocks
of the exception. Overlap with a parameter violates uniqueness
of a name in the active stack. The binding in the parameter
list stays on that stack until the end of the body.

In [30](30-arguments.md) a whole argument may inherit result
position from a call. A reference input or unit argument
prevents this. Once an argument has any other outer form, the
argument restriction descends through further calls, local
initializers and block tails. The first decision reached there
already prevents admission. Conversely a decision at the root
of the argument can transport the destination all the way
into nested decisions of its arms. See [direct](49/call_positions.rs).
A call used in an operand can itself lose result position.
[Two assignments](49/used_by.rs) demonstrate that intervening
level in the check of the raw membership failure.

## D through F · Recovering the reason

The [source walk](../src/steps/barriers/holders.rs) starts
at each outer declaration, consumes the next operation if
needed and inspects the residual sequence. The
[index walk](../src/steps/audit/barriers/holders.rs) starts
at each decision, locates its immediate consumer and asks
for the ordinal of that operation in the body. A block or
another operation between the decision and the receiving
statement breaks this direct link. Index the optional tail
at the number of statements. For an operation at zero-based
index `i`, the residual length is then the number of
statements plus the presence bit of the tail minus `i + 1`.
In either enumeration a single remaining operation must be
the last one. Compare the resolved local at that operation,
so a homonym cannot serve as the operand.

The source walk carries the earlier initialized declarations
and a bit for being inside a proper part of an argument.
The other walk consults the parent of the resolved binding
and follows the enclosing expressions back up through calls.
Consequently both check exactly the named declaration and the
same relation to each argument. The older raw refusals retain
their own checks. Their bare `SecondReference` and argument
categories can no longer select a sentence.

Combine by the minimum rule of 48. Both the source witness
and the inventory obligation survive grouping. The panel
obligations for the surrounding functions are unchanged. The
[mutations](../src/steps/audit/tests.rs) exchange the same
decision text between the first two examples, trade an extra
use for an extra assignment and relocate an operand refusal
to a valid whole argument within the same function.
