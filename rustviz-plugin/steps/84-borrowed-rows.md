# A slice on the desk

```rust
fn available(row: &[i32]) -> bool {
    !row.is_empty() && row[0] > 0
}
```

For the declaration rustc already gives us the usual input
address. The thing reached by that address has a variable
size. It cannot be copied or moved as a single [i32] value.
A shared reference to it has a known size and can be copied.
Calling len or is_empty reborrows it. The brackets in this
example need a further explanation.

## Keep the middle type

Use the same family as [whole values](20-borrowed-lists.md).
The constructor for [T] has one type child. A slice can be
empty even if T is uninhabited. Check the child and record
its type, including local definitions and lifetime positions
in declaration order. The brackets contribute no lifetime.
Positions of the element are covariant unless an enclosing
type has already made them invariant. The outer mutable
reference has the same effect as elsewhere.

Only the type **behind** a reference can be such a slice at
the top level of a name. Keep a separate ground type for a
slice. It has no rule saying how to transfer [T] by value.
A heading for a reference carries that outer reference as
usual. The source reader uses the finite graph of type
constructors. The instruction reader checks for inhabited
constructors and prints the type by descent through the
original MIR type. The page check reads the brackets in the
heading, recomputes the positions and checks the lifetime
obligations, loans, dates and ordinary permission lines.

This changes no use of a Vec hidden behind a conversion.
There already is a rule for giving a Vec as a slice to a
method. A pointer to an actual slice in the signature
must also reach the formal, but without inventing a Vec,
a Deref call or a local owner.

## Copying a number

For the second input of &&, this nightly first assigns the
index to a private usize. It reads PtrMetadata from row and
checks the index against that length. On normal continuation
it copies the i32 through the slice pointer. With a variable
index there are two public reads. The bounds check and the
element use the *same* index. Only one occurrence of i may
pay for this use.

This differs from a read out of a Vec. There is no temporary
address returned by Index and no corresponding release here.
The proposed sign is [the ordinary indirect read](18-dereference.md).
Give it the extent of the indexed expression and its own
result type. The index, whether literal or computed, has its
own supplier. The check must confirm the exact place copied
through, its input address and index, bounds test, success
edge and the type consumed. An explicit borrow of an element
has a loan and accordingly requires separate evidence.

## Experiments to distinguish the cases

Try the declaration alone and in a call with a named slice,
a Vec, a range and an array. Try two independent parameters
and a choice of the two. Compare row.len(), row.contains(&n)
and row[i]. In a block that computes i, change the binding
row before the final read. Check whether rustc reads the old
or the new address. In a call with a later argument, try
moving the Vec that supplied a slice, before and after its
last use. Include a slice of string references so that a type
with no inner lifetime cannot accidentally be our only case.

On this compiler, with the two rows [4] and [8], the value
of `row[{ row = next; 0 }]` is 8 after entering with the
first row. Rustc even warns that the initial value of row is
unused. The actual read is after the key. A slice address
placed in a separate binding can survive a change to row,
but this expression has no such binding.

## Borrowing part of a row

For `&list[start..end]` the result is a reference to a slice.
The input is a vector or a slice of the same element type.
Rustc calls Index even for a slice receiver with a range key.
Use the same evidence as for `&text[start..end]`. Check both
the actual range constructor and its field names. A bound is
an ordinary usize input evaluated after taking the address
of the receiver. An implicit address such as the one before
`.len()` must agree with the adjustment on the place.

This keeps the outer loan of the receiver as well as any
ties inside the element type. In the lifetime relation the
receiver and result each have an outer position, followed
by the same positions for T. In the instantiated Index
signature the key is a single range with no lifetimes. At
the call in the page the key has zero, one or two bounds.
Require the key's row to be empty before replacing it with
as many empty rows as the checked bounds. Dropping the
outer loan would allow changing the list with a slice still
in use. Dropping the inner positions would overlook loans
of the books in a slice of references.

The first trial drew 16 of the 19 expected functions. In
titles, Index actually returns _10 and the binding _9 is a
reborrow of _10. The loans of both books reach the outside
lifetime at _9, too. The [previous proof](84-reference-elements.md)
stopped at _10. Follow the same obligation through transfers.
Start at a view or index return, require that the receiver
and return both carry the loan inside their type, and follow
only ordinary address transfers that retain it inside their
type. At each such local the interior requirement already
covers its entire use period. A projected copy of a stored
address has no such edge, and needs the separate proof of
which element was opened. Every required loan on a period
is still checked against the source graph and the page.

## Saying only what can be copied

An early heading said that reading *seats makes a copy.
Rustc rejects `let all = *seats;` with E0277. The compiler
accepts `let row = seats;` and lets us use both names.
The element type i32 is Copy. The slice itself has no fixed
size. Apply the same omission as for str to every slice
heading, including a mutable reference. The public check can
derive the omission from the brackets in the type alone.

## Comparing two references

[Comparing scores](84/comparing_scores.rs) uses the comparison
rule already on 71. In `x > y` for x and y of type &i32 the
left input on this nightly is &x. The right input is a shared
reborrow through y saved privately, with an address taken of
that copy. The left arrow says the operator borrows x. The
right says y is copied. Both arguments require what those
references point to until the comparison. In after_both, red
is used once more on one continuation. Check x and y separately
at the statements inside both arms. These controls also
exercise the same comparison inside a printed argument.

For the slice type alone there is no reason to admit a
previously unknown element type. Require every type in its
description to have an inhabited constructor, as in
[the rule for whole types](20-borrowed-lists.md). This
excludes some inhabited slices, such as an empty slice of a
type with no constructors. This still permits an empty list
or slice of any of the types that already have headings.

The independent reader of the delivered page classifies the
key from the parsed source. It expects a transfer of the
element reference only for a single position. It checks the
receiver and call result in the range case. In two_lists
the reference inside the slice matters independently of
the outer reference. Adding `let again = list;` after
`let first = a;` gives E0505 at a. The page says a moved,
so list cannot be used. To recover that answer the reader
follows transfers into books and both returns into list.
