# Which book supplies the title?

In [the free function](57/second_title.rs), follow the arrow
labelled `second.name`. The caller can move `first` before printing
the title. In [the method](57/other_title.rs) the arrow reads
`other.name`. The caller must wait until after printing to move
either book. Both bodies select the second book.

## Inside the getter

**The arrow names a field of the indicated parameter.** The
[source reader](../src/steps/written/borrowing.rs) resolves the
base to the visible binding. Parameters take the first slots in
declaration order. Require a shared parameter, one built-in
dereference and one field of a local struct without type arguments.
Check the field number, name and declared type. In
[Pair::number](57/pair_number.rs), the inner `pair` has gone out
of scope. The base is `pair₁`, the parameter. The `1` after the
dot is the second field.

**The compiler takes this address and delivers it to the caller
on normal return.** The [instruction reader](../src/steps/lowered/borrowing.rs)
requires a shared borrow of a dereference and a field, in that
order. Check the field against the struct and its declared type.
For slot `i` starting at zero, [replay](../src/steps/replay/mod.rs)
requires the named local `_(i+1)`, an argument. Local `_0` is
reserved for the result. Check the field number and the current
receipt of this local. An [assignment to the parameter](119-entrance.md)
can change its supplier. The [loan proof](../src/steps/replay/loans.rs) starts
at this parameter's local region. Require the constraint at the
address instruction and the route to the result through any
reborrows and the [String conversion](50-field-slices.md). The
shared dereference issues no loan of the parameter slot, as in
[step 41](41-fields.md). A separate end arrow to this slot
would have no loan to end.

**The result and the two linked tokens must agree with the
selected place.** The [page reader](../src/steps/audit/contract/basis/declarations.rs)
finds the parameter position anew by matching the resolved use
to the parameter pattern. Compare the [source occurrence](../src/steps/audit/contract/basis/blocks/calls.rs)
with the read. [Read the instruction span](../src/steps/audit/witnesses.rs)
past grouping and comments. Require the same argument, base
token, field token and index. In [kind](57/last_flag.rs) follow
the two underlines across the line break. The date is the line
of `r#final`. [Follow the pointers](../src/steps/audit/witnesses/holders.rs)
to check the read and any conversion at the return place.
A slice of a String and a reference to that String have different
sentences.

**The visible name belongs to the outgoing arrow.** Use the
parameter's column label, a dot and the field spelling. No
separate field column is needed for a read through a shared
pointer. For a name of width `w` cells, [reserve](../src/steps/page/layout.rs)
`34 + 14w` pixels from the column to the bend. Set the text
centre six pixels to the right of the midpoint. This leaves
23 pixels at the bend and 11 at the column. The baseline is
seven pixels above the shaft. The [panel check](../src/steps/audit/tracks.rs)
requires the letters and clearances and excludes another column
between the bend and the base. The [row check](../src/steps/audit/marks.rs)
allows 20 pixels above the shaft and six below.

## At the call

**The signature determines which inputs the caller still needs.**
The free function ties only `second` to the result. The method
ties both parameters to it. Apply the [result rule](56-answers.md)
at the call without reading either body. Try borrowing each book
mutably just before the next statement and after printing. The
[compiler edits](fields.rs) check these answers. The
[separate checks](../src/steps/audit/tests/fields.rs) switch
the two books in both histories, change the conversion's source
and alter the label while keeping its hover. The
[edge test](../src/steps/replay/loans.rs) supplies the region of
the wrong book at the right instruction.

This rule covers a direct final address, including a final
`return`. It leaves a field behind a mutable pointer, a saved
field address, a nested field and a choice of fields for later.
It makes no claim about moving a field out of an owned struct.
