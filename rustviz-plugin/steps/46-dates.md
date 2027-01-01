# Where did the owner change?

In [change](46/split_assignment.rs), the target s is on line 5.
String::new finishes on line 6. Try reading r just before line 7.
Rustc reports E0506 at s on line 5. Try assigning a new slice to r
there and then reading it. Both operations are accepted.

## The two lines of one assignment

**The dot belongs to delivery.** The right side has to succeed
before the assignment replaces a live String. The [instruction
history](../src/steps/replay/mod.rs) records the replacing drop
and the store at the delivery of this value. The [column
check](../src/steps/audit/contract.rs) requires that drop to
belong to the receipt being replaced and to the same dot. In
value the byte needs no drop. The sum dates the store on line 12.
A bare literal would have no separate date for delivery and the
dot would already be at the assignment target.

**The reason for losing a use names the target.** Keep the
[first conflict](45-conflicts.md). In the drop case the installation
of the replacement is the following write. It has the very same
target. The [drawing](../src/steps/page/describe.rs) follows
that write. Independently the [reader](../src/steps/audit/contract.rs)
follows the destruction attached to the dot. In either case the
target is a whole binding with one identifier token. Use that
token for both the underline and the visible line number. A hidden
line earlier in the file has the same effect on both. The
[delivery test](../../rustviz-lib/tests/common/page.rs) compares
the number in the sentence to the actual underline.

The compiler's primary span can be longer. In value it runs
from the n on line 11 to the end of the sum on line 12.
Only the first n is the target. In change the span of the
replacing drop covers just the s on line 5.

In [two assignments](46/split_inputs.rs), the first change is to
y although x was the first input to both. A read of the copy after
both changes fails at both targets. The first one still explains
the dashes.

## Which value is unavailable?

**A new read would extend the old borrow.** Once the first
conflict has occurred, using the stored value would require
an incompatible extension. A direct assignment to the binding
writes its slot without reading the old reference. For a mutable
binding, name the old value explicitly, even in the part about
the call's signature. This makes no promise about a particular
replacement or the visibility of the name.

The [edits](witnesses.rs) test both operations after a move and
after an exclusive use in [two examples](46/old_reference.rs).
The [page tests](page.rs) check the date and the [publication
tests](../src/steps/audit/tests.rs) change both copies of the words.
This step changes no membership rule. The class still limits
each named reference in the original program to one receipt.
An edit can be accepted by Rust outside that class.
