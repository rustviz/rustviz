# 84. Reading through an explicit borrow of an element

```rust
fn long_title(books: Vec<String>, ready: bool) -> bool {
    ready && (&books[0]).len() > 2
}
```

The compiler accepts this method receiver. The page used to say
it could not check the body. In the pinned borrow-checking MIR
there are three private addresses from the subscript onwards.

1. Selection takes a shared borrow of books. The index operation
   returns a shared address of the element. Check the definition,
   key, element type and output tied to that input as in 65.
2. The explicit ampersand borrows the place through this address.
3. The method auto-borrows through the result of 2. It moves
   that fresh shared reference into its first parameter.

The last two operations have the same source span and different
instructions. The admission check used to start the pair only
from a named place or temporary. An indexed place can start the
same pair after the selection has been established.

Distinguish a selected address from a first borrow of a place
and from an adjustment. A selected address can supply the place
for a **shared** reborrow. That reborrow is then a first borrow
of the place. Only a fresh borrow or its adjustment can be used
as a method input. The receiver type, mutability, actual path,
loan edges and use of each scratch are still checked separately.
There is no rule depending on len, is_empty or the type String.
No incoming scratch permits a mutable method on a shared place.

There is no new name, insertion or transfer of the element.
Both reborrows are through private shared references to the
same element. The loan of books includes the call and can end
only at the last requirement, including a requirement from its
result if present. The public evidence is the source of the
selection, its resulting address, its consumer and the end of
the actual loan. The bypass owes none of these.
