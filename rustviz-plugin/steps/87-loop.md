# A loop without an exit

[86](86-while.md) split a while at its header. Its two successors
left another single-visit assumption in plain sight. Every cycle
still had an edge to a normal return. In particular an unfinished
loan always had a possible later end outside the cycle, each active
outer binding had a final close somewhere, and a step with an empty
list of choices was the prelude.

Take these three assertions away together. A piece starts either at
function entry or at the head of a loop. It owes its own finite tree
of choices and one destination per leaf. There need be no leaf at
Return. A plain `loop` with no targeting jump has exactly one way in
from outside and a body which comes round again. The body can have
arbitrary ordinary choices. There is no dispatch at the head. Its
ordinary edge precedes the body's first editable break. The later
loss of an outer slot has to be witnessed on an actual continuation.
An infinite path where it remains in storage owes no final close.
A block local still closes on every visit leaving the block.

For a proposed use, demand still starts only at a use. An empty
cycle creates none. A read of a surviving reference can require a
loan at every point of a cycle including the header, without any
last use at which the page should draw an end. Finite prefixes
suffice. Up to each new cut the induction of 86 is unchanged. Every
finite prefix is covered by the reachable entries and transfers.
If a payment, conflict or use is missing, its first omission occurs
on such a prefix. The assertion that a path will eventually reach
some operation plays no part in this argument.

The checker needs to establish independently that this head cannot
leave. Read the typed role of the loop and the adjustment on the
loop or enclosing block. Account for the compiler's private storage
of type `!` including its origin and mutability. The name has no
value. A marker cannot supply a return, read, write, borrow or drop.
Follow the real successor of the FalseUnwind and require each real
body path to return to this head. Track the analysis successor
separately. Count the input leaves plus the leaves through the
body. A fictitious empty skip would add a leaf, permit an invented
final question and mask a missing mark.

The drawing needs a single return from the body brace to the
keyword. There is no right-hand arrow and no decision to pin at
the keyword. The lower end of the left arrow has support from every
body visit, the upper end from precisely the destinations of those
edges. This remains true if both trees have empty choice keys or
the page has no named column. An incoming move before the loop
cannot be called a move in an earlier iteration.

## Predictions before reading the compiler

Use the pinned Linux nightly and Rust 2024. Expect Rust to accept a
plain loop, with or without a trailing semicolon, a loop which takes
and repairs the same String, a local taken on only one arm, a
reference read on each visit, and a reference reassigned after its
read. A sole unrepaired move in the body should get E0382. A write
after reading a reference which is reused in the next iteration
should get E0506. Expect an extra move of an unused String above an
empty loop to work, inside it to fail, and no place below the loop
to ask. Expect no reachable Return or drop of a surviving argument
in the analysis body. The body-local String should still have a
drop even when one arm moves it out.

In a tail position expect NeverToAny on the loop and a private
mutable temporary. With a semicolon expect the adjustment on the
outer block instead, plus an immutable discard with a live marker.
For a function explicitly returning `!` expect no adjustment for
the tail. In an ordinary function returning String the destination
of the adjustment can be a String, but no String can be delivered
on a real exit. Compare all of these with the actual compiler
before using the storage argument.
