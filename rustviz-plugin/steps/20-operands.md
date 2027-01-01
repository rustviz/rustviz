# Which value reached each argument?

In `a.append(b)` the two vectors can have the same type. Even
when both borrows end together, interchanging their roles changes
which receiver reserved a borrow. A separate problem is saying
that len supplied a String to a variable of type usize. Agreement
on the call, including its argument count, does not suffice.

## The extra obligations of the page reader

Keep [the boundary of 19](19-answers.md). Inside that boundary
use the written expression tree and the event sequence as two
accounts of the same ordering. Mark the producers in the latter.
An implicit read for an update is part of the store and has
no free position. A completion has no second result.

Read the syntax in evaluation order. Pass over no marked event
and take the next marked event exactly once for each expression
that produces one. A variable names both a declaration and a
particular occurrence. Require its operation, place and mode.
Similarly check the operand of a dereference, the written address,
the extent and operation of a calculation, the constructor and
the path and definition of a call. See the
[separate construction checks](20-lists.md) for a literal position.

Each subtree now supplies one of three things.

* An immediate, including an implicit unit or a string literal.
* The identity of its final calculation.
* The identity of a particular supplying operation.

The tail supplies the block's value. An assignment evaluates its
operands but supplies unit. At a call require exactly this word
of inputs, in receiver and argument order. Check the written
order of the siblings too. A nested call or a block with several
statements cannot lend the outer call some earlier producer.
Immediate arguments without a mark are indistinguishable in the
lesson. At a construction each produced position must have that
same identity. At a calculation check the list in operand order.
At the end require no remaining marked event.

This is induction on the expression tree. The induction result
contains the precise producer, even for two copies of one name,
two calls of one function or two equally typed addresses. A
permutation of contributing arguments must either change the next
event the reader sees or change the consumer's list. Both cases
are checked before consulting any captions.

Separately compare every delivered result with its receiving
type. For a write through a pointer the receiving type is the
pointee's. For a return use the result of the enclosing function.
This check still applies if the call expression and both histories
contain the **same** wrong result. The existing adjustments of a
borrow are checked by the address rules. No new conversion is
implied here. This does not prove the input premises against
every possible error shared with the typed syntax.
