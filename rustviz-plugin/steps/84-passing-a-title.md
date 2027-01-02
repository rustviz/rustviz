# A title taken from a list

Consider two ordinary calls, each with a first argument from
`let mut books = vec![&red, &blue];`.

```rust
show(books[0], { books.clear(); 3 });
println!("{} {}", books[0], { books.clear(); 3 });
```

Here show takes a shared reference to a String and a number.
Rustc accepts the first call. In the second it rejects the clear
with E0502. In **both** calls it rejects a change to red or blue
in the second argument. Even on the first line a copy ending
all three loans would give the wrong answer.

## One lookup, two positions

In [84-reference-elements](84-reference-elements.md) the
brackets give a private address of type `&'list &'book String`.
The first position explains the restriction on books. The
second position leads to the obligations of the contents.
Treat each written occurrence independently and keep its type
through the entire transfer.

* To take the stored reference, read through this private
  address. The compiler can copy its contents or follow the
  reference and take a shared reborrow. In both cases check
  the actual assignment through the address. The type under
  the first pointer must be Copy. Check the region edge from
  the inner lifetime to the result, including the intermediate
  region in a reborrow. An implicit reborrow can shorten
  the lifetime. It cannot use the lifetime of the list in
  place of the book lifetime.
* To borrow the element itself, keep the outer lifetime.
  The format argument in the second example takes just such
  an address. Copying an element and immediately lending a
  private temporary would incorrectly permit the clear.

The ordinary rules for establishing the source of adjustments
and locating the end of an arm belong to the shared readers.
A selection cannot create an extra date at the end of the arm.
All obligations of the outer position at this selection run
through its actual last read. Only a borrow of the element
itself can send that position on to a call.

## A reference as an operand

A selection already has two possible arrangements in
[84-elements](84-elements.md). A direct initializer consumes
the private address in its installation. In a larger expression,
the read is a one-input operation. Use that same operation
to read a reference. Its result is a reference operand and
has one consumer, exactly as if it came from a name. In
particular it can wait across a later input or supply a
saved value. The read keeps the site of the brackets. Its
consumer has its own date.

Give this operand the inner positions of the private address,
dropping exactly one position and recording that the first
remaining lifetime was opened by an element read. Use the
same edge for an immediate installation. Propagate the
positions yet again at the consumer. The connected lifetime
intervals still use actual issues on each visit. A delivery to
a name established on two ways needs the constraints of both,
even with the same name on both arms. A later replacement may
change the actual supplier and interval. It cannot change the
written source at an earlier read.

The signature of a receiving call can relate the input to
the result or to a different input. The ordinary requirements
of that call apply to the delivered reference. Giving it the
private address's obligations would spuriously keep books
borrowed after the first example. Forgetting this operand
when the list has no local debts would lose the supplier of
a title from a parameter or a string literal.

## One visible transfer

Keep the brackets as the visible supplier, with the receiver
and its release at their ordinary dates. A private read has
no column. For a reference, use the receiving name, construction,
caller or call as the other end of the transfer. The caption
can describe the same consequence of a shared copy and a
shared reborrow, that the recipient receives an immutable
reference from the list. Keep the explicit copy wording of
[8007](84-reference-elements.md) at a direct initializer.
No sentence should suggest that the call borrows the list
until it returns when only the inner reference is passed on.

On the page check side recover the subscript occurrence,
the intermediate assignment if any, its type, date, consumer
and enclosing call or installation from the source and
evidence. Check the caption, both links and visit domain at
the transfer. Recover demands by walking back through the
actual lifetime positions. In particular a single local
receiving copies on two ways cannot have its second supplier
checked using the first lookup. The installed reader has
the printed list and target names, brackets, legs and
permissions. Exercise those permissions with rustc at the
separate editing positions rather than just before the first
lookup and after the last call.

### Positions and releases

The return instruction puts a value into the caller's place.
Scope drops can follow, even when a choice supplies that value.
For a returned title, verify the region path from the contents
of the actual index address to the returned pointer, and check
that only exit drops intervene after that return.

When an installation and the transfer have a common stop,
the stop precedes the release at the read. This is the same
rule as a payment in a selected arm. A statement in a branch
keeps its own margin. Sharing a stop does not imply that the
assignment is the tail of its arm.

A method whose receiver is a reference can consume this same
operand. A shared method on String uses an implicit reborrow
through both pointers. Check that the implicit adjustment at
the receiver is to the same shared type and that the pointer
available to the method comes from a real element read. If
rustc converts a String reference to a string slice, give the
existing conversion reader the element as a possible input.
It must locate the conversion itself before we can describe a
slice. A borrowed element used by the formatter is another case
and needs evidence of a borrow through the outer address.

### The last lookup

Take out the move of books after the call. A disagreement can
now show up even for a single shared argument, without any
conversion. The source walk used to end each debt of the list
contents at the completion of Index. Rustc keeps the owners
borrowed until the later call. The unconstrained private
interval between those two observations was the mistake.

For an index used as a value, the earliest point of the
delivered operand is the production of its address, just as
a call result is available at its completion. The checked
adjacency of these instructions is essential. The source
walk therefore starts the interval at that completion. Check
the other direction starting with the consumer, finding the
immediately preceding Index in the events and the assignment
through its result in the compiler evidence. This includes
the first operand of an argument list and the delayed value
of a selected arm. An intervening use of the list must not be
needed to connect these intervals.

## Checks on the pinned compiler

In [last_lookup](84/last_lookup.rs), the check tries the
following edits in the second argument of the call in
`clear_then_show`. The list can be cleared and then moved.
Moving either String there would invalidate a reference used
by show. On this nightly each move of a book gets E0505
pointing to its respective address on the list construction
line. In `last_call` inspect the two endpoints even though
there is no edit between the arguments. No further use of
books is needed to keep those Strings borrowed.

In [passing_a_title](84/passing_a_title.rs), test replacing
a reference on one arm and on both, a choice between
independent lists, an element going into another construction,
and the list drop after a selected return. In
[reading_a_slice](84/reading_a_slice.rs), compare direct and
selected arguments, an explicit as_str and an implicit
conversion. The words for slices are different because a
pointer to a String and a slice of its text have different
types. The installed reader recovers the enclosing initializer
or assignment independently. With the old test for declaration
links alone it mistook the later assignment for a false name.

These examples and edits check the pinned lowering, including
the precise dates of reborrows, and the words of A through F.
They do not imply that a different compiler will lower these
programs identically. The transfer argument depends on proof
of the typed local and region relations on the actual walk.
