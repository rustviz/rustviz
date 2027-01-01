# A straight call beside a decision

Consider [extend](57/receiving.rs). A short exclusive borrow of
`name` would fail above the `if`. It works below. A use of
`before` below the choice would fail even on the side of the
picture where we can see no mutation. There is one place for
the insertion. Both prefixes must allow it.

## Which calls?

Keep [56](56-drops.md). Apply the typed call, method, argument
adjustment and signature rules of [19](19-pointers.md) throughout
a body with choices. In this extension retain the exclusions for
explicit stars, mutable pointer locals and blocks returning
mutable references. A shared pointer can pass through a block
in an argument. Retain the rule for storing a reference from a
block. Keep [30](30-arguments.md) for the position of a choice.
In particular the entire argument list of a call taking a
reference, including its receiver, is straight.

Also allow both spellings of a final explicit return as on a
straight path. This includes [a choice as the returned value](57/terminal.rs).
The whole body may fall through or end with the single return.
None of its smaller blocks can jump out of an arm.

## A–C · Does a call need its own rule for choices?

Factor a visit into operations between dispatches and joins.
Take a call with a reference input. The interval from evaluation
of the first argument through completion belongs to one such
piece. Nested calls inside it also have no dispatch. Neither the
parameter types nor the adjustments nor the temporary scopes
of the written expression depend on the incoming visit. A
block in this interval has exactly the storage deaths and the
intermediate operands of [19](19-pointers.md), in their order
on the visit. The argument of [25](25-calls.md) thus applies
to all the private carriers. A block can finish a named
reference's storage before the call and its saved operand can
still need the loan.

For a shared receiver Rust can dereference and reborrow. The
second address is absent from `BorrowSet` by the shared-pointer
case of 19. Charge a use of the pointer and retain the original
issue through the argument's demand. In `extend` both
`before.clone()` and `before.len()` require the issue on line 12.
Follow the component paths and the reaching operands separately,
including in a test immediately before a split. For an exclusive
receiver apply the reservation and activation checks of
[16](16-exclusive.md). A character is a ground operand. Its
evaluation can need the reserved place. The old restriction to
a string slice in the second argument of a String method did
no work in that proof. The two calls to `push` above have
distinct activations against which an extension can fail.

Consequently there is no new supplier crossing a decision or
new link between the regions of two live carriers across it.
All such links still go through the earlier reference bindings.
Use the equations of [43](43-contract.md) and the proposed
single-statement test of [51](51-answers.md), with the
straight transfer on each intervening piece. The interval need
not be free of edits. A break **in** a block in a later argument
still has to account for every saved argument of the call.

For a final return apply the same destination to the operand
whether or not the completed expression has a semicolon. Use
the actual outer extent for the statement and the last row of
the ungrouped return for delivery. There is no edit after this
terminal statement. The distinction from a detachable semicolon
on a unit block in [36](36-with-19.md) matters. In particular
Rust has not left a unit tail at which the insertion could go.

## D1, D2, E and F · An expression and its first operand

The first byte in [`s.len() < 8`](57/first_operand.rs) identifies
a copy of an address for the call. It is **also** the first
byte of the calculation delivered to the caller. An offset by
itself cannot identify the two arrows. The same difficulty can
arise for a whole argument, the leaf of a saved result or an
installation, even in pictures where one of those transfers
has only a dot.

Use `Calculated(start,end)` on a family for a transfer whose
first link is the entire calculation it delivers. A plain target
link at a write still uses `At`. The key distinguishes a delivery
from every operand link, even at the first byte. The grammar
gives each calculation one outer operation and one consumer.
No nested operation spans the same expression. Hence there
is at most one such delivery for that pair of boundaries on
one visit. Every transfer still has its own event, and the
positions, supports and exact links of the complete account
must match. In particular the page reader resolves this key
from each transfer's input and the recorded calculation.
It refuses two distinct transfers on the same visit with
one key, even when they would have identical arrow heads.

The operands and call signs themselves retain the inventory,
order, reservation marks, possible ends and interaction of
19 and 43. The form of a shared reborrow requires no extra
loan mark. Conversely the absence of that mark gives no
permission to omit the receiver's transfer or an actual end.
