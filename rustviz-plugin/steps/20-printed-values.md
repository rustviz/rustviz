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
