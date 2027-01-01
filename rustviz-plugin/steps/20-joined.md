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

## A list on both sides of a call

In `fn count(books: &Vec<&String>) -> usize` the two anonymous
lifetimes are different. The inner one must outlive the outer one
for this input to be well formed. In the callee expect that extra
assumption between universals along with the declared bounds.
There is one such requirement for each contained lifetime. The
lifetime of a pointer in a by-value vector has no surrounding loan
to satisfy.

At the call there is a fresh occurrence of each of these two formal
lifetimes. Read the transfers from the actual operand's two regions,
and require the same outlives edge between the two fresh regions.
A mutable reference to the list makes the element positions invariant,
so it also needs the reverse transfer at each such position. Check
the complete incidence of each private region before collapsing
regions that imply one another. A type argument on a library method
can instead supply the actual element region itself. Require that
particular region where the signature uses it. Neither rule permits
an arbitrary extra edge at the receiving lifetime.

Nothing about a held address grants permission to change the
referent. In particular a comparison can take the address of a
saved mutable pointer. Its exclusive loan still has to last through
the comparison and its target stays protected against writes by
the comparison itself.

Count each anonymous input declaration even when nested. The
independence test on mutable inputs counts occurrences, since a
repeated name would connect two positions through a mutation.
For a local declaration with a reference *inside the result* a
single selected set for the outer reference is insufficient.
For example, in `fn peek(&self) -> Option<&String>`, using the
option can keep the receiver borrowed without a returned outer
reference at all. A pair could have two independent requirements.
Such declarations still need a set per result position, beyond
the returned-reference rule of this join. This does not exclude
returning a list of owned elements, nor the library methods whose
element positions have their own proof.

Date a private storage end once, when associating a loan with the
MIR instruction that kills it. Use that date to constrain every
nearby gap as well as to check the forwarded borrow. In a checked
format invocation the compiler can give the storage end a span
in the standard library. Only its verified occurrence in that
invocation lets us use the enclosing closing delimiter.

## Which arm owns a private instruction?

Recover the invocation of every private assignment or call from
the same membership proved at the sink. For a comparison in the
test, rustc can put a storage end in *both* successors. Require a
single definition and use. Then require exactly one end on every
walk through that use and no end elsewhere. No privileged first
successor can stand for both. Check this before using a private
pointer to justify a word.

An address of a temporary can be delivered to a position that
ends at the call. When the result requires that position, a
temporary address would need the same continuation as a named
address, including its end and its links to the temporary's
destruction. Propagate its origin through the private reborrows
and Deref step. Neither calling a function nor returning from it
makes this a pointer with a named owner. Keep that continuation
outside until it can be linked. A different argument, unused in
the returned address, has no such requirement.

Use the ordered union of temporary producers across the visits,
with the closing byte of each produced expression identifying
its occurrence. Nested list completions have different closing
bytes. Assign the columns before taking the subsequence for an
arm. An unused column on another visit has no changes. The
reader checks each occurrence and its type and constructs its
own union from the checked consumptions.

Sending a returned reference into a list keeps its requirements
even if there was no intermediate binding. Connect the indicated
argument positions to the result's outer lifetime. When that
result is an element, connect it like any other input. On the
way back ask which written operands the result required, then
follow each to its own loan. A name can have an outer position
and several inner ones. None of these connections authorises
an extra use of the named list or pointer.

## What the test can end

In `let books = vec![&red, &blue]; if show { println!("{books:?}"); }`
the condition can decide the final need for *both* issues.
At a test on one visit ask which of the arriving values are used
on any continuation before the next definition. Use both the
outer position and the inner positions of each such receipt.
A use after replacement belongs to the replacement. An issue
not yet issued on this visit cannot acquire an earlier end.

On a visit with no further use, the entrance to the selected
arm ends the demand. Keep that boundary strictly after the test
and before the first operation of the arm, even in an empty arm.
At a common insertion before dispatch retain the demands from
the still possible continuations. Evaluate the permissions of
one edit over every arrival.

The replay follows use liveness backwards in rustc's graph up
to a definition. It checks the loan transition at the actual
edge and looks up the uses on the visits through their MIR
locations. The page reader takes the matching prefixes in the
checked words and selects subsequent uses of the arriving
receipts. It reconstructs the lifetime requirements in reverse
and asks which intervals contain the issue, including a possible
end at dispatch. Independently require that the recorded
transition and the instruction at that entrance match.

The contribution arrow for a returned address owes two answers
at once. Show the kind of reference, the call, its selected
operands and the owners still borrowed, as well as the position
and construction it supplies. Link the inward borrow to the
constructor and to the last demand of the connected positions.
A constructor is a recipient, even for a use ending at that
very construction. No extra unused-result mark belongs there.

A build and an implicit borrow of the new temporary can start
at exactly the same byte. The same closing delimiter can end
several temporaries. On a branching page identify the respective
borrow and end by the producing operation, separately from
both the producer and one another. Check each arrival's holders
at its compiler point. The set of permitted edits at a common
break is the intersection over the arrivals, including an arrival
on which no such holder is needed.

## What crosses the fork

A whole can still be initialized after an action that bars its
next use. For instance, after moving a String, a further use
of a list of addresses can require an immutable borrow across
that move. At a common break keep the conflict, with evidence
and dates from each visit that has it. The check requires both
the obstacle and its support. A full, usable arrival must not
supply a witness. A carried loan is enough to explain this
conflict even though the binding itself is no reference.

There is a boundary to the fork in 65. Suppose only one arm of
an `if` adds `&blue` to `books`. At a common use of `books`
there can now be one return for red on both visits and another
for blue on only one. A single unconditional arrow for each
would invent a loan. The two alternatives for returning a
single address would lose one of the returns on the longer
visit. Even printing an earlier `pop` result can require both
loans, by the common element lifetime.

For now keep the inner positions at the join free of new
suppliers from the arms. An arm can inspect an incoming list
and can have local lists of its own. It cannot return a whole
with inner lifetimes from the choice or write or grant write
access to such an incoming place. Use the existing version
counts, taking the snapshot before entering the arm. This
conservatively includes a call that might leave the place
unchanged. To lift this boundary we need the support of each
individual return on the continuation and a sentence about
each distinct set of keepers. This does not restrict a function
without a choice.

## Which phrases have two readings

In [show_list](20/lists.rs) the sentence about an unused name
at the branch entrance needs the list, its last possible uses
and the particular loan ending there. Check it for each of the
two Strings. On the other arm require both returns at the print.
An operator only has a completion on the visits that take its
arm, as in [printing_a_title](20/printing_a_title.rs). Use the
arm bodies of the verified choices to restrict the search for
**all** expressions, before checking their events. A completion
on the wrong arm is left unpaid.

In returned_reference check both the contribution and the
release. The name of the call, result kind, required owners,
element number, receiving list and end all have corresponding
records in the separate reading. The source of a result is in
the resolved signature and the actual receiver and argument
loans. The issue and the release have different links. Changes
to the linked use, owner, kind, number or support must fail
even if the visible and accessible words have both changed.
The English conventions, library contracts and the key have
one interpretation. Reading the examples or inserting statements
gives evidence about that interpretation. It does not remove
those assumptions.

See also [the library checks and handover](20-handover.md),
[the Book](20-book.md) and
[files shared with other work](20-shared.md).

## Who can supply a call

The lived-through pointer at a call can be a mutable reference
moved out of its binding. In `let book = Box::new(r);` with
r a mutable reference, check the actual Move, the binding's
type and receipt, the origin, and the final use of the unnamed
operand. The binding loses that receipt even when book will
never be used. This differs from a fresh reborrow in a call
requiring a mutable address.

The inherent str methods taking &str can receive a shared
pointer already stored in a binding. A compiler reborrow with
no new issue can give the same address to the method. Require
the original slot, read and incoming region here as at len.
The account of the receiver must also apply to a call used as
a Boolean test.

In choosing_titles the two short-lived addresses for the
conversion of &String to &str are born in the written addition
inside the list. In a choice arm their storage ends at the
macro delimiter. If the delimiter belongs to this precise
invocation and the local is an unnamed address declared
inside it, accept **only** its StorageDead as private there.
The compiler account still examines the borrows, conversion
and call, their dates and their uses. Both source and visit
must belong to the list. No rule for a destructor follows
from the span of a storage end.
