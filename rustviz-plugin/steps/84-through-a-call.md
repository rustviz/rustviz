# May I still read through p?

    let p = &mut title;
    let q = first(p);
    println!("{q}");

Take `first` with the single argument `&String` or `&mut String`
and the same result `&str`. At the gap just before printing,
which of these edits does the compiler allow?

| Argument | Read through p | Write through p | Move p | Read title |
| --- | --- | --- | --- | --- |
| &String | Yes | No | No | No |
| &mut String | No | No | No | No |

A shared result can require a mutable loan. The strength
of the loan comes from the **argument**. The strength of
the reference placed in q comes from the **result**. A
shared reborrow through an existing mutable reference
leaves the earlier mutable loan of title in place in both
examples. When p is a parameter the table has no column for
title. It still needs the restriction on what p points to.

## One step back at a time

1. Use the declaration's relation between result lifetime
   and input lifetimes. Obtain the positions as in
   [30](30-results.md). Use the adjusted type of the
   actual argument at each position. A parameter written
   `&String` can receive a fresh shared reborrow through p.
   The fact that p was declared mutable cannot tell us
   whether the loan sent into this call is shared.
2. In the ordinary [reborrow rule](19-pointers.md) the loan
   of *p has the receipt that supplied p. Its parents are
   the requirements of that receipt. The top loan has no
   parent for an external parameter, one for a borrow of
   title, and possibly several if p itself came from a
   call. They are all earlier than the new issue. This is
   also the rule at an argument. Receiving the address
   in a hidden argument slot does not change its base.
3. At the call, take the union of the heads required by
   its selected actuals **before** following their parents.
   Keep the actual input position as well. Ascend only
   when computing the obligations of a holder. Thus q can
   depend on the loan through p and on the loan of title.
   Its single address does not identify which of several
   possible titles would be changed by a write. Keep the
   opaque result identity of [89](89-winner.md).
4. For an edit, keep each issue until the last use of
   each address or lifetime holding it. A move of p
   cannot coexist with the later use of a reborrow through
   p. An assignment to p replaces the name's receipt.
   Even when that is legal, it cannot free title while
   the result is still used. In particular if p goes out of
   scope, end the restriction on p there and keep the loan
   of title. Check the receipts separately before combining
   visits under [68](68-receipts.md).

With `same(p)` and `same(&mut *p)` the same variable is
involved. The second spelling additionally has an explicit
address and a private reborrow of that address. Keep all the
instructions, including the private ones, and require the
compiler's corresponding region edges. There is still just
one new public loan through p.

## Reservation and activation

    let q = same(p, p.len());
    q.push('!');

Here same takes an additional number and gives back a
mutable reference. The compiler reserves the first input
while the second is being read. The permission to read
lasts until activation. If that loan survives the call,
it is exclusive from activation until its end. An explicit
mutable address is exclusive from the start, including
when its own temporary is reborrowed in two phases.

There are three kinds of question about an issue. The
opening tests the access as issued. A gap tests the phase
at the insertion point. An extension of a result asks for
the first conflict **after activation** of the reservation
that supplied it. The first such conflict can be just a read.
Entering the reservation itself must not count as using the
mutable result. Register the activation against outstanding
readers and only then track the new exclusive demand. In the
reverse check, take the next exclusive conflict at activation
before making activation a barrier for older loans. A write
of a new pointer breaks the relation to the old receipt in
either direction. Hidden adjustments through private storage
retain their existing argument check.

## Reading the drawings

Use the existing transfers as in sketch A of
`through-a-call.html`. The first goes from p to the call
and describes the loan of what p points to. The second
describes the reference returned by the call and its
recipient. The original owner, if local, has an earlier
loan with its own end. A column for a parameter says
nothing about the identity of an object outside this
function. The two arrows can have different permissions.

For each visit recover the required argument positions from
the instantiated signature and its region constraints. Check
that a loan through a name has that receipt at that point.
Compare the union of the traversed chains with the compiler
loans reaching the result. Check coexistence at each gap
and each obstruction to later use, including an obstruction
on a parent. A page that lets the user read through p after
a mutable input merely because q is shared must fail the
check. Try to remove the dependency on title, charge the
same loan to two distinct parameters, move activation to
the reservation or move a release to the end of the call.

The end and the activation may be different contacts. The
existing call-start mark dates an activation for which a
return arrow cannot pay. Use that same mark whenever a
reservation becomes an exclusive loan with a later end.
Cut the owner's line there as for an invalidating action
on a different column. The restriction lasts to the next
contact on this column, which itself pays the appropriate
state then. Above the cut the reservation permits reads.
Below it an exclusive loan is in force. A prior replacement
of p can leave an activation to check on its new receipt
without any continuing restriction from the old one.
Read both parts of the line against the position of the
actual sign, the actual end, and the independent history
of that receipt.

See [borrowing a title](84/borrowing_a_title.rs). Compare
`a_view` with `the_first_line`, and then `older` with
`from_one_side`. The [changes to both
histories](../src/steps/audit/tests/answers/reservations.rs)
try to reverse the permissions, lose an ancestor, count it
as another input and shorten the loan.

The [installed reader](../../rustviz-lib/tests/common/page/loans.rs)
pairs result inputs with earlier arrows by the written
operand and follows those arrows back to the receipt that
was there when the call took it. A pointer heading means
the input may have its own suppliers. The reader measures
the date of a new restriction on that pointer against the
[call-start sign](../../rustviz-lib/tests/common/page/positions.rs)
linked to the same input and the same function. The
compiler checks proposed reads, moves and writes at the
statement breaks independently of this reading.
