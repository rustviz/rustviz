# The address of a result

    compare(&(x + 1), {
        x += 2;
        x
    });

Here compare takes &i32 and i32. The program makes a copy
of x before the update, computes a sum and lends that sum
to the call. Replacing the first argument by &x makes the
update illegal. Replacing x + 1 by 4 + 1 can promote the
sum. These three arguments have the same final type. The
portion of the computation required until the call differs.

There is another case in the same family.

    let entry = Some(&x);
    let larger = entry.unwrap() > &y;

Each operand has type &i32. The comparison takes a
shared address of each of those addresses. The extra loan
of the temporary reference has no earlier or later user
but the borrow of x behind entry still matters. Taking
the shared address of a reference variable instead can
also make a new loan of that variable.

## A place and an operand

The required address names a place. A named place already
has a history. A projected place must be resolved before
using its underlying column. A promotion needs a closed
definition from this very site. Only a fresh result can
pay with a private local in the enclosing function.

For a fresh result, first require the ordinary argument
at its written position, before the last adjustment to
the type of the parameter. For a shared pointer to a
pointer, take the operand up to the final extra address.
For the explicit address of an expression use its target.
Retain the input, even when it is the result of a call
with a borrowed argument. In particular a calculation
using a pointer and an expression producing a pointer
have different demands at this outer call.

## The private address

Read back from the actual operand of this consumer. Check
its storage, the construction of its address including
any reborrow and the type of the place used there. Require
one definition reaching this use of an unnamed result.
The definition must pay for the ordinary evaluation of the
exact operand. The temporary has no other use and is live
through the call. The loan still requires the compiler's
issue, its edge to the argument and its last use. Keep
drop glue and any use as a supplier to a reference result
out of a rule justified by ending at this call.

For a returned reference, check also the path of the
inner loan from that delivery to the inner formal. That
path can keep a named owner borrowed across the next
operand. Reuse the rule for a
[saved pointer](20-comparing-references.md). A bare
number has no such path. In particular it cannot take
the place of a reference to a variable used to compute
the number.

## What appears

Follow A in borrowing-the-sum.html. A number has no
destructor. The address of a freshly computed number
has no competing user and lends none of its inputs.
As in an argument in a print, this private address
has no student column. Keep the ordinary deliveries
of every named input and of results which have a
column or an arrow of their own. A temporary String or
list still has the existing drawing including its end.

## A number copied before a change

I expected the private address alone to suffice for the
first example. It suffices for the loan of the sum. It
leaves another question open. Which copy of x contributed?
[9](9-operators.md) would have refused a silent read with
an intervening change. Ending that test at the production
of the sum and forgetting the copy could make the later
installation appear to have supplied the argument.

Use the earlier read of [80](80-short.md). Inside the
result still require the test of 9. The address introduces
one more consumer with a final use, just as a logical test
supplies a later result. Forward the pending reads through
this address to the actual consumer and on through a
scalar result. Keep the first later change on the reverse
walk. A change before the calculation is complete still
fails the inner test. A change in the remaining interval
requires the ordinary copy dot at the earlier read. Take
the union over visits as before. Budget room for a change
to any mutable scalar input here. A fresh whole owner has
its own mark and still terminates this search.

## One definition on each visit

    yes_or_no(&(a && b));

There can be two writes to the same unnamed bool. One
is in the right expression, one gives false without using
b. One global definition is too strong. A choice with a
shared place already has a definition rule in printing.
Use it for the storage of a lent result too.

Take the ordered occurrences in the private local, from
its live marker to its address, then to all its destruction
and dead markers. Require the live marker and this use on
the same visits. Partition those visits by the intervening
definitions. Each part has to be nonempty. Require all
occurrences, so there is no other user of this place.
An extra read of the destination in a write would enter
the same instruction twice. Its visit set overlaps itself.
The same check covers a single write.

On a visit use the actual write of the logical result
from [80](80-short.md), precisely as for the result of
that computation in a print. This can precede the closing
event of the computation. It has to be one of the writes
of this very local. The extent comes from its declaration,
with all the writes inside the extent. Compare the final
event to the complete expression on the source side. No
choice of an arbitrary line among the writes can identify
the result.

## A comparison of two addresses

    let greater = x > &(2 + 3);

With x of type &i32 the comparison takes &&i32 on
both sides. I had expected the address required by the
comparison to stay in the function even when its operand
was a constant. In six of the 608 combinations that gave
an unchecked notice. The compiler constructs *both*
addresses in the promoted body. It can reborrow through
the inner address before taking its address. On this
compiler the right operand does so and the left does not.
That is an observation about particular programs.

Follow the adjusted type at each operand. For a written
address with a constant target, first require the final
shared address of the pointer in the promotion. Work
backwards through at most one shared reborrow of that
same pointer to the address of a value. Split at that
definition. The prefix must meet the complete
[constant proof](84-address-of-a-constant.md). All
the private locals in the suffix are fresh and their
types agree with each actual addressed place. The rule
for the arithmetic checks still applies inside the
function containing the comparison. Reuse the same rule
for a written second address.

Require the adjusted type and every inner reborrow again
from the written comparison at this very position. The
inner site is the written address, even if the outer one
is implicit. A named place cannot meet the constant proof.
The application still owes its region edges on both sides.
Conversely, a mutable address of a sum of literals requires
storage here even if the same sum with a shared address
would be promoted.

## Two positions in another call

In v.contains(&&1) the operand is &&1, the written
constant address is &1, and the scalar is 1. Use the
same check of the inner extent as for a saved pointer.
The calculation proof belongs to the inner address.
The view proof checks how the outer address was made.
In particular, the application must still have both
addresses. The first version expected the entire operand
where the inner address belonged.

In assert_eq!(give(&(x + 1)), true) the sum lives
until the end of the macro's tuple. The first scan of
macro calls already identified the two inputs and the
verified comparison. Look up the extent of its consumer
by that expansion context. A second attempt to identify
an invocation from the end of storage alone had assumed
a print. Require containment and the existing storage
order and scope checks as for every such input.

## What was tried

* [The order of borrows](84/the_order_of_borrows.rs)
  has all three orders in 8018. In six separate edits
  the three expressions row.swap(0, row.len() - 1),
  row.fill(row[0]) and row.get_mut(row.len() - 1)
  all compile on &mut [i32]. On Vec they all get E0502.
  The outer borrow taken by DerefMut starts immediately.
  A reservation through its result cannot postpone it.
  With a saved index, swap on Vec gives the immediate
  borrow sentence. The slice and push give the reservation
  sentence. A primitive update reads the target after
  bump. The overloaded += reserves its left side first.
* [Borrowing a sum](84/borrowing_a_sum.rs) includes
  both mutable and shared addresses, a result with
  several definitions, a read of a number through a
  reference and a separate use of x at each of two
  positions in the sum. It includes a use in an assertion.
* [Comparing page numbers](84/comparing_page_numbers.rs)
  includes a closed pair, a character, a floating point
  product, a double address and a sum with a name.
* Assembled together these lessons have 77 functions.
  The installed page reader checked 1,000 hovers and
  compiled 453 edits. An additional 55 trials varied
  the two inputs, including reads and updates of the
  earlier source inside the second one.
  Of 608 combinations of address and position, 497 draw.
  36 start with a block, 72 have ordinary choices in the
  addressed operand, and three reach the per-line limit.
  There is no unchecked result on this table. A block or
  ordinary choice may have a receipt or drop between
  production and delivery. It needs an account of that
  delivery. Neither the location of a logical assignment
  nor a pointer to an arbitrary arm establishes it.
* Erase each of the earlier read dots in turn. Give the
  two arms just one of the two writes, or repeat a write.
  Delete the proof of a constant. Exchange the reborrow of
  two compared addresses on the two sides of the check.
  Assign drop glue to the scalar. The last three changes
  preserve the picture. The five tests in
  [the audit](../src/steps/audit/tests/calculated_addresses.rs)
  and [the storage reader](../src/steps/lowered/temporaries.rs)
  require rejection.
