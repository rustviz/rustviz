# Can I write through p here?

[Ticket::show](43/waiting_method.rs) takes an immutable reference.
In wait, the caller supplies p and then evaluates the last argument.
The compiler accepts `*p = 1;` before the call and after it.
Try the same edit on line 11. Rust reports E0506.

## The binding and the borrowed place

**The heading describes the binding.** The first statement about p
gives its type. The second says that p cannot be reassigned.
A fixed binding with type `&mut u8` permits no conclusion about
writing through it at every point. The old heading gave permission
at a place where the line correctly withheld it. Both readers had
accepted that addition because the heading test used only the type
and the mutability of the binding.

**The line describes this use.** On line 10 show reborrows through p
and keeps the argument until it runs. The [instruction rule](16-exclusive.md)
uses the projection of the Ref and the actual call operand. While
this shared loan is needed the caller can still read the byte.
The next write must wait. Follow the line from the call to its
closing parenthesis, then read the line below it.

The [driver tests](receivers.rs) compile an insertion on all four
rows. The [page test](page.rs) reads the heading and the three
successive strokes. The [caption reader](../src/steps/audit/captions.rs)
checks the words even when the tooltip and its component sentences
agree on a different claim.

## Why is this method missing?

**Only a method's own receiver can give it a receiver notice.**
In [Book](43/book_methods.rs), name takes a shared reference and
edit takes a mutable one. They have the same enclosing impl.
The old exclusion used the same reason for an unsupported
receiver and a trait implementation.

The [signature check](../src/steps/written/interface.rs) uses the
resolved first input. On an inherent method, a shared reference to
the implementing type passes this test. A mutable reference to it
gets its own reason. Other unsupported receivers, including self
by value, get a reminder about the shared receiver. Check both
spellings in [Card](43/typed_methods.rs). Only a trait impl can
supply the reason about a trait implementation. A failure while
looking up a callee can exclude the calling expression. It cannot
give a free function a receiver.

The [library](../../rustviz-lib/src/lib.rs) and its [reader](../../rustviz-lib/tests/common/page.rs)
distinguish these notices. The [page rule](5-delivery.md) still
requires one entry per function and one notice per reason.
The accepted receiver types and effects are unchanged.
