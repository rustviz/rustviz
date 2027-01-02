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
