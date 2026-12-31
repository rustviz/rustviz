# Shared references in calls

[Formatting](12-formatting.md) extends this rule to standard
macros. Taking the address of a reference can also require the
loan behind it.

Start in [arguments](11/arguments.rs). In `send`, try to borrow x
mutably just before `let k`. The last written r is already behind us.
Rust refuses the edit but accepts a mutable borrow of r there.
After the call the same edit on x works.
In `through`, even the name q has gone by the time we reach k.

## Which calls?

**Each reference argument has its own input lifetime and no result
can carry a borrow.** The [source reader](../src/steps/written.rs)
checks the signature of the local function. Only elided input
lifetimes are allowed. The [instruction reader](../src/steps/lowered.rs)
checks the lowered signature for distinct late-bound regions. There
is no reference result, bound between the inputs or type parameter.
One argument therefore cannot transmit demand to another one.
The claim concerns ordinary returns. A call may fail to return.

**A method here takes one shared address of a whole String.**
In [methods](11/methods.rs), inspect `count` and `duplicate`.
Require the compiler's Clone method instantiated on String or the
inherent `len` of String. Check the receiver's one shared autoref,
the MIR address passed to that function and the ground result,
String or usize respectively. A method on a reference, a dereference
to str and a same-named method on another type are outside.
The existing String constructor still requires a literal.

## What keeps the original value borrowed?

**At a statement insertion, a local loan is live exactly when a
named reference holding it is read later or an argument holding it
is waiting for its call.** Add the following case to the
[one-supplier argument](10-shared.md). Rust evaluates each argument
before starting the next one. A shared operand carries the same
origin through any block tail, copy and implicit shared reborrow.
Its definition needs its supplier. Its use by the call keeps that
operand alive up to the terminator. The result cannot extend that
interval. A later use of the original reference or a sibling can
still require the same loan independently.

[Evaluation](../src/steps/values/carriers.rs) pairs each saved
occurrence with its consumer. [Replay](../src/steps/replay/loans.rs)
finds the actual MIR local at that argument position. The private
forwarding of an address into that local finishes before a gap in
a later argument. [Check each argument](../src/steps/replay/loans/calls.rs),
including a reference parameter or a string literal, even when the
caller has no local loans. The special constructor above takes its
literal directly and has no such forwarding.

**Each ordinary reference argument reaches a separate input.**
The compiler instantiates each elided lifetime afresh. At the call
it compares the saved operand with that input. A shared reference
to a ground type or str gives one outlives edge. The input has no
other occurrence in the signature, so the edge ends at a fresh
leaf. Check the definition and region path into the saved operand,
its last use and the single outgoing edge to that leaf at the
terminator. Keep the call, argument position, location, local and
target region. Check that no two positions share a target.

At every instruction require agreement with the whole compiler
loan set. At every gap also compare the individual carriers. In
[holders](11/holders.rs),
`pair(r, r, …)` needs two operands for one loan. `pair(&x, &x, …)`
needs two loans. Both can end on one return.

## Which mark records the end?

**Each loan ends after its last obligation and before any effect
that requires the owner to be free.** A call with reference inputs
has a completion at the end of the expression, followed by delivery.
In [tail](11/returns.rs) the borrow ends on line 9. The unit value
arrives in delivered on line 10. A mutable borrow of x is already
possible at the break. In `s = s.clone()` the borrowing dot states
the end. It precedes the destruction and receipt on the same line.

Reference records are keyed by the operation supplying the value.
A named holder identifies both declaration and receipt. Each end
has its own index, issue, operation and holder. The compiler records
each disappearance from the set just after a primary effect to the
set before the next primary effect, after early kills. That pair can
cross the normal edge of a call. On this chain a primary effect can
generate a loan but cannot remove a live one. Check those effects
separately. Check that each issue has just one end before using its
date. A later invalidation belongs to the reference receipt.

The [page](../src/steps/page/describe.rs) links a waiting call to
each contributing argument. At a break it names the current holders
and dates the last end among the distinct loans they carry. A copy
can keep a loan past the original holder’s last use. The end names
the last reader and dates that last use by its visible line number. A different
borrow can start later on the same line as an end, as in `renew`.
The date promises no new permission. A copy passed to the last
reader earns a copy arrow and a dashed arrow back from the call.

**A single dot can account for both a direct address and its end.**
An outgoing dashed arrow says the call borrows until it returns.
Use that dot for the end too if the transfer is on the return row
and no mark or insertion comes between them. In `between`, moving y
keeps the end of the borrow of x separate. A later argument with a
statement gap also keeps the end separate. Either way the following
result or destruction must be lower.

The writer looks back from the return to the last mark. The
[reader](../src/steps/audit/contract.rs) instead collects the
required transfers, signs, changes, closes and ends from the
compiler history. These cover every mark that could intervene.
A receipt belongs to its supplying transfer or its own write.
A sign grouped with an input or a result cannot straddle the
direct borrow, since that grouping requires consecutive events.
A closing dot is due at its own cut. An earlier end has its own
date. Both checks exclude intervening insertions.
Count every written block close too, even without a newline or
a declaration. An empty block in `h(&x, {})` could still take a
statement while h holds the address. The source walk records the
close on leaving each block. The compiler walk counts the effects
through its closing brace. Only the blocks with declarations owe
closing dots of their own.

Ends at the same return are simultaneous. Only the final direct
argument can have the last mark. Its dot and arrow then identify
both issue and end. The other ends keep separate tracks in issue
order. No stroke is owed between the two halves of a joint mark.
All other live loans still restrict the stroke below it. Thus
`pair(&x, &x, ())` has two outgoing arrows and one separate end
dot, and only that last dot can restore write access.

**An end says when this borrow ends.** In `share` on the holders
page, the outer call keeps x borrowed after the inner one returns.
The sentence says so even if one mark covers the inner borrow and
return. The writer checks for another issue already made with a
strictly later end. The reader charges all ends at this operation
and checks for any remaining issue of the same owner. Neither
counts a simultaneous end or a later borrow on the same row.
