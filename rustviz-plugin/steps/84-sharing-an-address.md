# A type written on the left can shorten the lifetime

In [copied](../tests/borrow_elem_vec_of_refs_894.rs) the page
said RustViz could not check the function. Rustc accepts the
program. It allows moving or clearing a mutable tags before
printing s. Removing the type on s had made the drawing work.
The [position rule](84-reference-elements.md) still applies.
The evidence for the transfer must admit two shapes.

## What a shared reference gives

Compare these two right sides. The annotated one is a coercion
site. On the pinned compiler its adjustment is a built-in
dereference followed by a shared borrow with the same pointee.

```rust
let first = books[0];
let second: &String = books[1];
```

The private address a for each expression has type
`&'list &'book String`. The first delivery is `copy (*a)`.
The second is `&(*(*a))`. In both, obtaining the stored
address consumes the use of a. In the second, reborrowing
through the stored *shared* address supplies the same address
with a possibly shorter lifetime. It issues no loan in
BorrowSet. This is the existing [meaning of a copy
arrow](51-joined.md) for a shared address. The list loan ends
at that read and the transferred requirements come from
`'book`. There is no new loan of the list through the result.

This fact requires a shared reference at *both* levels, no
other projection, the same pointee type and the actual
subscript operation. In particular `&(*a)` borrows the
element itself. It does not project the stored address and
must never be given the copy sentence. A mutable address, a
field, an unsizing or a dereference method cannot use this
account.

## Evidence

Read a projected delivery once from the MIR assignment.
Identify the private source, the destination and any intervening
region. Check the actual source span, one physical use, and the
subscript that supplied it. A copy needs the constraint from
the inner lifetime to the destination. An adjusted transfer
needs the constraint from that inner lifetime to the reborrow
region and the constraint from there to the destination. Both
must be at the **same assignment**. Reachability by some other
path in the body would be insufficient. Check the entire loan
set as usual. Do not forward a loan against the list into the
element.

The source test for the adjustment is already in the common
reader of plain expressions. The page reader asks for the
private use of this particular address exactly at delivery.
It derives the position exposed by the type and the supplier
and end in the same way for both shapes. It needs no new
condition in the words, no extra sign and no additional
editable position. Later assignment through a private local
needs its own delivery evidence.
