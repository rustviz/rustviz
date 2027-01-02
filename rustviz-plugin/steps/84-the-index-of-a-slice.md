# Which row did we read?

[The example](84-borrowed-rows.md) is a place followed by a
copy. The expression `row[i]` can instead be a place followed
by a borrow, even with no ampersand on the page. For instance

```rust
fn differences(row: &[i32], i: usize) {
    println!("{}", row[i] + 1);
    println!("{}", row[i]);
}
```

In the first line rustc makes a private copy of the element.
The addition uses that copy. The formatter borrows the sum.
In the second it borrows the element. During a later argument
of the first print, someone with a mutable slice could change
the original. During a later argument of the second print, the
loan of the element forbids this. An attempt to identify a
subscript just by its brackets and the element type could give
a wrong answer here even with an i32 element.

## Where the number comes from

The expression has one index, which is a whole ordinary input.
Follow it recursively and finish evaluating it before observing
the binding of the pointer. For a copy use the rule for a read
[through a pointer](18-dereference.md), carrying the optional
index on the read. Its source is the binding of the slice.
Its result type is the element type. The receipt at that
binding must still be available. The observation of contents
is of the reached root. It makes no claim about which number
was there, and changes no version. In particular there is no
loan of the row to give back. Transmit a Copy value to the
ordinary consumer, whether that is a test, a calculation, an
argument, a list position, a binding or the caller.

Allow the same ground copies as for an indirect read. Reading
a stored reference also requires opening its inner position.
Borrowing an element requires identifying an actual issued
loan. Writing through the subscript would change the contents,
including a possible destruction of an old element. None of
those follows from the copy rule alone.

## Evidence from the compiler

Match each use of a projected place to a bounds test. Read
the place, the index local, the length and the comparison,
including the operands used for the panic message. The
compiler uses the saved usize for the comparison, message and
projection. They must all agree. A mutable reference uses a
private raw address to obtain the length. Check its source
and its only use. This is a compiler operation with no
lifetime or student permission of its own.

Use definitions and uses to identify these operations. Check
that the successful edge reaches the access on the very same
visits. Require the same pointer to supply metadata and the
access, with no intervening opportunity to change it. The
bounds operation can cross an edge in the compiler graph
without adding a second ordinary way on the page. Retain the
unwind checks. A wrong test, unattached check, reused index,
changed receipt or unconsumed projection must fail the check.

## Reading it back

The drawing links the pointer occurrence. Its star marks an
indirect access and its words say that *one element* is
copied. Using the words for an unprojected star would claim
that the entire slice was copied. An ordinary copy of a named
index gets its own dot even if the name is immutable. Check
that count from the index input of each projected read. In
particular neither a length operation nor a panic argument
earns a second copy. A computed index owes its normal inputs.
The row for the read is the closing bracket, even if the name
is on an earlier line. A release there has the ordinary link
to the end of the use.

To check this independently, keep every typed subscript in
the entered source. For an operation without an overloaded
Index call, require the actual pointer token, bracket extent,
usize operand and result of that operation, and its date.
Check the written source of the key and its type, including
the value supplied to another key in `row[row[i]]`. A choice
of pointers still requires all the [ordinary alternatives](84-passing-a-title.md)
on a common use. A use selected by && still belongs only
to the visits that reach it.

## Checks of the argument

[The number in a row](84/the_number_in_a_row.rs) includes
a mutable slice, a changed binding inside the key, a separate
receipt on each side, a calculated and a repeated index, and
a read which exists only on the right of a short circuit.

The first run on 300 combinations of receivers, positions and
uses missed 40 drawings. On a skipped operand the checker
could not find the use on the other way. Rustc had *two*
uses of the holder, obtaining the length and copying the
element. Attribute both locations to the same occurrence on
the other way. An end on a later line also needs the right
closing token. For a slice the pointer expression ends at the
right bracket. Parentheses around it do not move that end.

The index can have a later storage end under macro expansion.
For a generated storage end require a checked private index
and its enclosing invocation. Claim that end in the bounds
reader. Keep all the compiler instructions on each actual walk.
A computed key, like other operands, can be followed through
the normal definition and delivery rules. An `if` or `match`
supplying the key still meets the index position in the
[existing table](84-forms-and-places.md). The private
destination for a selected value in a place is not a call
parameter. It will need the same check of the reaching key
as for an ordinary argument, with both the length test and
the projection following the join.

In 78 single-statement trials, `a.clear()` in the index gives
E0502 if a supplies the slice. After assigning a view of b to
row inside the index, the same edit succeeds and `b.clear()`
gives E0502. Moving a after reading a number, including
during the next argument, succeeds. Holding an address into
the slice for the first argument instead gives E0505 there.
The earlier read is still one operation no matter which
later statements use its result. These observations test the
position of the observation and the duration of the loan.
They do not establish a bound on the index.

The production check reconstructs the key from typed syntax
and checks its supplying event separately. The installed
reader recovers the address of each name followed by brackets
from the parsed source. On a starred dot it requires the same
brackets in the links. The transfer and the loan end then
both use the date of that closing bracket. In new_row the
public reader originally expected L43. Rustc installs next
on L44 and uses the new pointer at L46. The old inference
from the name's line would have missed the later copy.
