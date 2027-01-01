# Lists with the bracket and choice rules

Try the [twenty small programs](20/third_week.rs). In the first,
an owner is built from three literals. The brackets borrow this
owner and the print uses the address the brackets supply. Before
the join one account stops at the brackets and the other at the
list. Neither reason applies to the combined account.

## One program, one set of visits

Use [the ordinary visits](66-reads.md) even for a function with
only one way through it. Keep the additional records of [20](20-lists.md)
on each visit. There must be a place for every input of a list,
just as for a product in [58](58-products.md). An operand saved
while evaluating the next one is a contribution to that product.
A borrowed address returned by a subscript and used just for a
copy is a different holder. Keep their constructors distinct,
including in the trace read by tests.

Require the private instructions of each expansion to have
exactly the visits of its completion. A definition in one arm
cannot pay for a neighbour's call, including another call
into the same library. Ordinary written inputs still supply
their own events. A list complete in an arm has the usual
delivery and drop order before the continuation. Do not infer
a second construction there. On the page take the support of
each mark over the visits on which its source occurrence runs.
Keep the check from declared positions to actual operands,
also on a single visit. Two matching histories can repeat
the same mistake.

## A pointer and what is inside a value

A reference received from a call has the obligations of the
selected arguments. A pointer put into an element still has
those obligations. Carry every contributing issue at the one
pointer position. Dereferencing the pointer may need a separate
proof of what place it names. A result that keeps several loans
alive does not identify one of them as its target.

For a whole containing references use [the inner positions](20-borrowed-lists.md)
as well. The borrow of the list and the borrows of its elements
do not cancel one another. A mutable method can tie an earlier
result to a later addition even without another read of the
list. Compare the position account with the actual compiler
constraints, use points, activations, kills and invalidations.
Across a fork an issue belongs to a visit. No integer event
number from a different visit is evidence. In particular an
edge discovered in one arm can constrain a later use on another
visit. A single history cannot warrant that use in isolation.

A temporary lent only for an argument has an end even if it
does not own drop glue. Its private reborrows can reach the call
only through the checked adjustments. If the result can carry
that loan further, an end at call completion cannot be used.
Results requiring the owner after the statement need the actual
storage scope as well. Preserve the distinct lowering already
checked for the call using a temporary String.

## Reading back

Use the complete compiler inventory, including the choices and
method declarations. Reconstruct the suppliers, order, positions,
dates and permissions before checking the words, links and ink.
Require the literal intervals even for a print without an argument
tuple. Require all the element positions even for a list without
an incoming arrow. A mark on the shared continuation must answer
for all its visits. As on both parents a human reads the key, the
chosen English and the descriptions of the standard library.

## What still stops a print

With `println!("{}", 7 + 1)`, rustc can put the sum in a promoted
body and leave only its checked pair and overflow assertion in
the caller. There is no assignment there of the result consumed
by the formatter. The private-result rule would have to match
both bodies and account for each operation once. Ignoring all
the intervening checks or claiming a borrow of a local result
would both lose the evidence for the actual address. This is
different from [a folded argument](20-constants.md).
