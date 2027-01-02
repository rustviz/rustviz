# Which book did we pass?

```rust
let mut books = vec![&a, &b];
two(if ready { books[0] } else { &c }, {
    books.clear();
    books.len()
});
```

Before the repair RustViz said it could not check this function.
Rustc accepts it. On the other arm one may even add
`a.push('!'); b.push('!');` before producing `&c` when the
Strings are mutable. At the clear either addition gets E0502,
as does changing c. Replace `&c` by a literal in a call expecting
a string slice. At the same point one can now change c.

## One position, two questions

[The argument rule](83-arguments.md) accounts for one actual
operand. Read the private place at the call and pair it with
the entry of the input list there. That entry identifies the
position even when the selected expression needs a save. The
interval of the saved value carries the requirements of its
type. The supplier of a pointer is obtained by looking through
the save, once. It identifies the actual borrow, read or call
on this visit. With a literal there is no local supplier.

Two certificates used to enter different keys for a single MIR
local. The ordinary loan used the supplier and the requirements
of the stored value used the save. The two coincide without a
save, and one of the sets is often empty. With both sets present
we could not verify the page. Keep just the position as the key
for the saved place. Derive the supplier from the actual input
only where we need the origin of a pointer. Preserve the check
against reusing a local at a different position. Keep each
loan's last actual operand and the interval requirements of the
whole stored value. Neither can discharge the other's debts.

## A literal also goes into the common place

The earlier literal in a list had an occurrence without a loan.
This is the same distinction with a further consequence. The
type of the common destination can carry requirements from the
other arm. Its lifetime positions exist even on a visit on
which a literal supplies the address. The forward account
starts an interval for **every** saved result, joining its
positions with those of the same choice on the other visits.
Only a produced input has incoming edges from an earlier event.
The page check starts from the opposite end, tracing the input's
positions back through the common place to all required sources.
It must find the selected literal in its own arm. There is no
license to add a borrow of the literal.

Presence of a lifetime constraint alone does not mean that it is
live. A change to a book is refused when the chain of uses
connects that position to the borrow of the book. The gap at
the start of the arm producing `&c` breaks the chain. Reading
books in that arm, or reading it again after the call, can put
it back. Check the permission at those places with the later
use in place. In particular test a later read of a returned
title. The second input can have a different formal lifetime.

## Checks

Try both arm orders, a third arm, another list, numbers, a string
slice, a literal and a call that returns an address. Read the
same choices inside a print, in both argument positions, in a
method and on the right of both forms of addition. Compare a
saved value under a binding, in an assignment and in a list.
Move a book inside the other arm, in a later argument and after
the call. Separately change which position purports to need a
borrow and which expression is offered as supplier. Neither
counterfeit can stand even if the date of the end is unchanged.

Two examples need an additional check. When title is a name of
type `&String`, the compiler records the conversion on that
read in `measure(if ready { books[0] } else { title })`.
The old page check compared the unadjusted kind of the name to
the saved slice. It accepted the same checked conversion on a
copy through brackets. First read the supplier's own type and
source, then apply the conversion already proven at that event.
This does not select the event that owns the conversion.

An editable block in a later argument also asks the prefix
check for the waiting operand. It used to ask for the saved
position even for a direct loan. On such a loan require the
actual supplier of the argument. For the requirements of its
type require the position itself. Compare their source sites
across continuations only after that check.
