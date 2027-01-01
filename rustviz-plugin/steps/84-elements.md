# A copy can have a consumer before a name

Consider these three lines, each with a Vec of numbers.

```rust
let first = points[0];
let total = points[0] + points[1];
let other = points[0] + { points.push(3); points[1] };
```

All three compile with a mutable points. Put the push in the
first index instead, as in `points[{ points.push(3); 0 }]`.
Rust reports E0502. A page that ended the first loan at the
addition would forbid a valid push. One that started it at the
copy would allow a forbidden push. The same question occurs
with a Vec of Boolean values in `flags[0] && flags[1]`.

## What the brackets promise

Keep the [library premise](55-index.md) and the
[order of the read](20-reading.md). Check the concrete Index
method, receiver, usize input and output type. A standard
immutable selection has two instructions of interest after
its arguments. The call produces a private shared address.
The next operation reads one element through that very
address. The compiler's assignment must perform a Copy. It
must take the entire element, at the source of these brackets.
This rule gives no ownership of the vector to the consumer.
It also makes no claim about success of a bounds check.

Each selection in a **value** position needs exactly one
consumer of the address. Use the existing write if the selection
is the initializer itself. In a larger expression the copy is
an operation with one input (the address) and one result (the
number, character or Boolean). Use the ordinary calculation
record for it. That result has the same consumers as an addition.
It may reach a Boolean switch, a saved argument, a result or
another calculation. The copy and an enclosing installation
can occupy one instruction. Give the copy its own ordinal in
that case. An address requested by `&points[0]` has a different
consumer. Sending it through the copy rule would lose its loan.

The position table decides where an installation is direct.
The same index reader must run in every admitted value position.
The compiler reader obtains the outer destination independently
from the enclosing syntax and the actual assignment. Do not
deduce direct installation from the MIR target being a named
local. Optimizing away an intermediate temporary is harmless.
It must not change which expression supplies the installation.

## How long to borrow

Borrow the receiver before the key. Retain the argument
obligations through the call, and the result obligations through
the copy, whether the copy feeds a name or a calculation.
The last holder for an issue ending there is the address at
this selection. It cannot be the addition, its operands'
eventual destination, or the return from the call. Combine
these intervals with the requirements of other holders of
the same issue, as for a returned reference. This is why a
read of an element through another reference need not end the
loan that originally made that reference.

Use the closing bracket for the copy. The two operations have
no editable cut between them. A cut in the key is inside the
loan. A cut in a later operand follows the copy. There is no
other cut. A way which skips the index owes none of its actions.
A way which reaches it owes the full read, at the same positions
as it would outside a short circuit.

## Reading it back

In the public proof find the index in the compiler syntax.
Match its receiver, key, invocation, result, and the operand of
the copying operation. Require exactly the immediately preceding
address at the same brackets. Check the type equality independently.
On the instruction walk find the assignment through the unnamed
pointer. Its origin must be this call and its last use this
assignment. Check the destination or the intermediate operation,
the complete source expression and the date. A copy with no
local loans still needs both checks. Recover its loan interval
and end from these facts. Substituting the other bracket pair,
moving the end to the call, charging both copies to the same
pointer, or consuming a result twice must each fail.

The sign names the actual expression, e.g. “points[0] copies
an element out of points.” The receiver and brackets have
separate source links. The copy adds no column and no second
function sign. Use the existing return to date the end.
Keep a subscript compact on a single line. Never echo a
condition or a statement block as the name of a call.
