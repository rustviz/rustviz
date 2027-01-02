# A ticket already made

    #[derive(Debug, PartialEq)]
    struct Ticket(i32);

    fn check(t: Ticket) {
        assert_eq!(t, Ticket(7));
    }

Who must give up a ticket? The left operand borrows t.
In this edition on the pinned compiler the right operand
borrows a constant, already in static storage. It creates
no value to retire at this call. In the same comparison
with Ticket(n) the copy from n is owed. Someone then holds
the newly made ticket until the comparison is done.
Substitute Ok(7) in a Result<i32, String> and the
distinction matters even for the destruction of a value.
A general rule charging a temporary for everything with
that type would tell the student about a drop which the
compiler does not require.

These came up in the archive when Result became a whole
type. The page was unverified on a comparison with Err(()).
Rustc accepts it. The same question already arises for
Some(1), (1, 2), and a Ticket in either a print or a
comparison. The producer of the address decides this,
independently of the consumer.

## Two requirements

* In typed syntax, only constructor expressions, tuples,
  primitive closed calculations, literals and unit can
  supply the value. Resolve a constructor by definition.
  No reads from student storage, adjustments, function
  bodies, short circuits, blocks, explicit loans inside
  a field or implicit method invocations can disappear
  here. A text literal can have a reference position but
  owes no local issue. Apply the ordinary whole type test.
  The criteria apply to the whole operand. Some(7) as
  part of a pair with a local is made on the ordinary
  path when the pair is made there.
* Require a real compiler promotion. Extend [the promoted
  calculation check](84-promoted.md) with products. A
  product has a shape, result type, and ordered arguments
  consuming literals or entire earlier values. Validate
  the actual tuple type or the actual variant and each
  field type. Definitions are private and single use.
  The only root left is borrowed by the promoted result.
  As before check source, address, exact definition and
  use, region edges including inner positions and any
  overflow instructions in the outer function. This last
  point matters for Some(1 + 2). A closed expression can
  still leave a runtime arithmetic check.

A root supplied this way is one constant. In the print
or comparison use the ordinary computation of a constant,
without a runtime owner, field transfers, borrow of a
student binding or destruction. A written shared address
is the ordinary address of a constant. Only consume the
source operations that the promoted body has witnessed.
If a required operation with a name were hidden in one of
these operands this account would fail.

## Read it backwards

For an address or a constant input require the actual HIR
occurrence and the verified instruction graph. Match an
operation to its type and child positions. Check named
fields by their declaration numbers so that a differently
ordered record cannot change suppliers. For a variant
compare the actual constructor. Check the leaves, even
where no mark is due. A history that calls a temporary a
constant, a constant body with another operand, or a
charge for the destruction of the borrowed static should
fail independently. Keep the existing checks for a real
stack temporary, including one of the very same type.

## What we tried

The [ticket examples](84/checking_a_ticket.rs) pair
the same type at two sites. The successful comparisons
with Ticket(7) and Err(()) have no temporary owner. The
ones with Ticket(n) and Ok(String::from("paid")) have one.
Only the last needs a drop. Both a positional and an
out-of-order named pair have their field inputs swapped
in a negative control. Others try replacing the variant
by a tuple and removing the promoted body altogether.

A separate reader can see the public words for an
assignment to a named reference. It reads the marked
address from the source. It gives rustc that expression
in the same context, passing through a function that
requires and returns an immutable reference of static
lifetime. This keeps type inference for an empty option.
The test matters for unit constructors. In the control
programs the compiler accepts &Seat but rejects &seat
for a named local of type Seat (E0597), and rejects
&Ticket(n) with n a parameter (E0716).
