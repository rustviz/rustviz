# The value borrowed for printing

Consider `println!("{} {}", v.len() - 1, v.pop().unwrap());`.
There are three users of v in a tempting but wrong account.
Rustc sees only two. The first call gives back a number.
Printing borrows the result of the subtraction. The call of
pop can borrow v mutably before printing is over.

## A calculation can fill the private place

Keep the distinction between a named address and an address
of a private result in [the printing argument](printing-calls.md).
For a primitive calculation the ordinary evaluation already
accounts for every read, the guards, the final instruction
writing the result and the type. Thus there is a producer at
exactly the same boundary as for a call returning a number.
This also applies to a comparison lowered as a method call.
Use its call record. No name can designate the stored scalar
while another format argument is being evaluated. It carries
no local lifetime and has no destructor.

On the instruction side require exactly the result destination
with its matching expression span, followed by the private Ref.
A guard intermediate is never a result. In checked addition
the private loan starts after extraction of field zero, not at
the formation of the pair. No extra use of the result local or
unmatched instruction of the formatting expansion is allowed.
Check the complete live set and the distinct private issue
required for this particular operand right through the sink.

On the source side the guard on silent reads still applies
through the operation that consumes them. The selected field
records the calculation's identity even if no mark on the
timeline is called for. The page reader checks a computed
producer in that exact position in the tuple, its operation
and source operands in order, the complete extent and its
receipt at the operator's result type. Any call in its inputs
has its own dates, arrows and the usual independent checks of
[19](19-answers.md). There are no new sentences in this part.

A bare star in a print slot is a separate case. It denotes
a place. A numeric result type does not justify treating its
address as the address of a calculated copy. A whole value
with drop glue also needs an owner and a destruction date.

## A temporary can be an owner

Now compare
`println!("{} {}", a.clone(), b.clone());` with
`println!("{a} {b}");`. In the first case each loan of a
name finishes when its own clone call returns. Two unnamed
Strings reach the print. Both have actual drops, the second
before the first. In the second case both **names** stay
borrowed until the print returns. There is no temporary
String to drop. In `println!("{:?}", v.pop())` the argument
can have type Option of i32. This is still a whole value,
but there is no destructor to run.

Represent a borrowed temporary by three distinct operations.

1. Its existing supplier, for example the clone call or the
   construction of a list. Give this value exactly one storage
   destination. Give that destination the next anonymous
   column, never a declaration or an editable name.
2. A shared loan **of that storage**. This is the input of the
   call. It is a new event, even when its date agrees with the
   producer. Give it a dashed arrow and date its end by the
   return of that call. No second transfer of ownership is
   possible. Count the lender on its own row.
3. The end of that storage. Check the type's drop requirement
   against an actual retained destructor on the normal path.
   Give only an actual destruction a triangle.

In a formatting invocation each new owner is filled immediately
before making its address. The packaging rule for a named
operand now applies also to the temporary. Check the private
region of this address and all its inner positions separately.
A loan of a temporary cannot restrict any *named slot* by
identity. No additional question about this private loan is
offered at a line. Its enclosing shared borrow lasts to the
sink and is explained on the arrow. Give each delivery a dot
and give the end its own dot, even on the same line.

This differs from a private number in a further respect. A
list or an Option can require any number of earlier issues.
Keep those requirements from the producing instruction, across
the borrowing instruction and right through to the consumer.
The temporary may already be holding the first title borrowed
when a later argument starts. As for named fields, use the
call as the keeper of those issues. In particular a temporary
result of pop can carry an element lifetime and release the
mutable receiver at pop itself.

The pinned print and format macros put these temporaries in a
block around the sink. Predict their ends in reverse order of
creation between the sink and the delivery of the macro's
result. Check the exact sequence of drop terminators and
storage deaths there. For a String result of format!, the
must_use call comes **after** these ends. A different order
would put the new value into its receiving binding too early.
An unwind drop still belongs only to the exceptional path.

## Read every temporary back

The expression checker reconstructs the supplier, loan and
order of ends from the list of format inputs. Demand one
temporary for each whole result regardless of drop glue, none
for an ordinary variable and none on the page for a number.
The ordered call inputs use the borrow event for a temporary,
the producer itself for a number. A swap between two identical
Strings or two positions with the same result type is still
detectable. The call's closing delimiter dates these ends.
Check its position against the original invocation.

Independently prescribe a new column, delivery, dashed loan
to the format call and closing dot. Compare “moves into the
temporary” with the call or construction result and its type.
Compare “borrows the temporary … until it returns” with that
column, access and call. Check the ordinal and “goes out of
scope” against this storage end and the drop sentence against
the destruction flag and type. Require each relevant word,
event order, link and triangle. The column's line is faded
because an insertion can never name it. The reading of these
words with the key still has one human check.

## A constructor in that position

In `println!("{:?}", vec![a, b])` rustc supplies an address
with the **source coordinates of a line in alloc**. Several
such operands can have exactly the same coordinates. Use the
checked producer of the actual place to obtain the written
invocation and require the argument tokens to cover it. When
the address has a generated site, also require the coordinates
to agree with that producer. A position in the array and a
position in the formatting tuple are different obligations.
The first supplies the list. The second lends it to the sink.

Nested expansion ancestry has one more possible edge. A
written input of vec! can itself have a vec! parent. A
written argument of a format macro can have a format_args
parent with an enclosing standard emitter. Check the exact
pair including the newline case, consuming both edges. This
does not waive the check of each literal, tuple, record,
consumer or bang. In particular a user macro with the same
spelling as a library macro does not provide the edge.
Use only the roots of generated address operands to re-enter
lexical traversal. Keep the private call tree behind each
root out of the ordinary expression walk.

A tuple, struct or variant uses an ordinary aggregate
instruction instead of that conversion. In either case
require the complete result in its own place immediately
before the address. Check normal and exceptional drops of
its inputs independently of any destruction of the output.
When a temporary list carries an address, the list creation
bridges the end of element evaluation and the loan of the
temporary. The same position proof covers a repeated or
a nested input and a last use on another line.

Neither a user field nor a dereference is a constructor.
Taking its address as if it were a newly built temporary
would invent a delivery and could end the loan too early.
A reference returned by a call still needs its own path back
to the lender. This change does not supply that path.

Here “immediately” describes the retained effects. Analysis
MIR has candidate drops of the moved fields of Some or a
tuple between its aggregate and its loan. These are still
ordinary instructions. Require a drop of a moved input to be
absent after elaboration. Check that the immediately preceding
**producer event** is the assignment to this exact place.

The same argument applies to the outer address in
`println!("{}", format!("{:?}", vec![a, b]))`. Inside out,
the formatter borrows the vector, gives it up, drops it and
delivers a String. The outer invocation then borrows the String.
The emitter's `must_use` is the only permitted delivery of
that inner result. Index checked deliveries by instruction.
An expanded site in this position must be in that index, with
the matching place and span. This still leaves each package a
separate scope with its own ends. The final operation supplying
a String belongs to the delivery instruction even when there
are no temporary arguments to drop inside the format.
