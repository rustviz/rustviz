# Reading an element · design for the join

Step 7 already supplies the direct let cases in 55-index.md.
This note records the preliminary analysis, including why a copy
will need a consumer apart from the direct installation there.
There is no second implementation on the lists branch.

In [first_number](20/third_week.rs) the point of interest is
`let first = &v[0];`. The first arrow is a loan of v. The place
first names is **one element** of v. A line saying that first
points to v would contradict the compiler. One is a reference to
an i32, the other would be a reference to a Vec of them.

There are two distinct readings of the brackets.

* In `v[i] + 1` the value used for addition is a copy of the
  selected number. The address the library returns is private.
* In `&v[i]` the address reaches a consumer. It can even be
  saved in a second vector. The lifetime of the address is
  tied to the borrowed receiver.

Consider the ordinary Index implementation for a Vec of a
whole type with no local lifetime positions. Its index is a
usize. Resolve both the trait item and its Self type. Aliases
are harmless. A different implementation, IndexMut, or an
array access needs its own account. An Index implementation
for a local type could return an address quite unrelated to
the receiver. The contract of a fresh shared reference to
an element is specific to the library. No subscript here
entails an answer about bounds or a particular value.

## Which operation to charge

Charge the named receiver and the opening bracket. There
is a borrow (or a shared pointer supplying a read) before
the evaluation of i. Retain every operation of that evaluation.
In particular the borrow can be observed at a line in a block
computing i. The completion is at the **closing** bracket.
The two inputs have the usual call obligations. In the
instruction reading check the concrete signature and actual
call. Only the private result of that call can supply the
following dereference. Require one use. A copy must be the
whole copy permitted by that type. For an address require
a shared Ref, and check any subsequent forwarding Ref too.

Take this instruction and the call together as the read.
For a copy the loan is still in force through that copy,
which is on the normal edge *after* the call. Check the
live set at both instructions. There is no written operation
or break in between. If the loan ends at that private copy
give its end to completion of the read. This convention
does not move a named write, an index operand or a release
at an editable cut. The instruction span of the constant
callee includes the arguments. Use only the opening token
for the link. No link may absorb a nested expression.

## What can live on

For a borrowed result require a path from the receiver's
actual region through the particular instantiated formal
to the region of the returned address, at this call. Carry
the same loan ancestry through every subsequent Ref and
copy. Compare with **all** reaching issues and with the
compiler's active loans as in [20](20-borrowed-lists.md).
The written reading transfers the receiver's outer position
to the address. A direct pointer has the same issue as
the receiver (or the same incoming source). It also has
a distinct record of the selection. Its copies preserve
both facts. Through such a pointer, a read is of the
selected type. Its owner can be known without being the
thing copied. Do not identify that copy as a copy of v.

A reference **copied out** of a Vec of references requires
a different argument. The outer borrow of the Vec does not
supply that reference. Its lifetime comes from inside the
Vec and several issues can reach it. Likewise `&v[i]`
there could have two pointer layers. A single chain of
reborrows would be a false explanation. The two readings
above deliberately require the result type and the actual
dereference to agree before a picture can be made.

## Reading back

The page check can locate the index independently in HIR,
including the bracket token, definition, type and completion
row. Apply the [ordered operand check](20-operands.md).
Derive which input supplies the reference by walking back
through the selection and any copies. Check the element
description against that delivery, the actual owner and
the use through the pointer. A selected copy must have a
copyable result. In particular the page must never move a
String out by indexing. Compare the words for the read,
the delivery, lines of both names and the separate end
with these answers. The interpretation of the English
and the standard library contract each have one reading.
