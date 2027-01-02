# A shared address with no local owner

```rust
fn contains_one(scores: &[i32]) -> bool {
    scores.contains(&1)
}

fn contains_my_score(scores: &[i32], score: i32) -> bool {
    scores.contains(&score)
}
```

Both calls need two addresses. Only the second call borrows
a student's score. If we drew the address of 1 by taking a
loan of scores, a change using either input could get a
false answer. If we discarded the second input on seeing an
address of an unnamed value, we could miss the borrow in the
second example.

On the pinned compiler the first call loads a constant of
type &i32, reborrows through that address twice and hands
the last reference to contains. The second call takes an
address of a local, reborrows and passes that pointer. Its
local loan is still required. In both calls follow the
region edges all the way to the actual formal.

## Which constants?

Use the [proof for numbers in a print](84-promoted.md).
Start with a constant operand that names a promoted body of
this function at the same complete source occurrence. The
body must construct its own closed scalar and return the
shared address. Check the load, its local, its only reader
and the borrowed place. Check the absence of a new local
issue at the private reborrow. A named input, a destructor,
a user call, a branch, a write or a borrow from the stack
cannot be part of that closed calculation.

At the written address require an immutable reference to
an expression of the same scalar type, with only literal
leaves and built-in scalar operations. A program variable
is never such a leaf, even if the compiler could prove its
value. Require every actual calculation and diagnostic to
agree with that occurrence. The arithmetic itself takes
place in the separate constant body. The address arriving
in the function is one immediate input. Keep that position
even in a group or an argument supplied by a choice.

This needs no new public column. Like a literal slice it
can reach a call, be stored or be copied. Unlike a literal
slice it need not be text. For a named result the heading
and the reference line must agree about what the reference
points to. No operation through that reference owes an
ending mark to a local owner. This distinction is checked
from the compiler positions and again from the kind and
written supplier of each result on the page.

Test positive and negative numbers, a character, a Boolean,
a sum, two positions on separate paths and an occurrence
inside a print. Replace a literal by a name and require the
new loan. Substitute a private local for the promotion or
give one operand the address of another and require rejection.

## Reading through the reference

A named reference can be dereferenced later, after copies or
a join. There is no local write supplying the contents of a
constant. Attach a reaching definition to the read exactly
when the compiler pointer leads to an object with a version.
Only a load through a shared constant can omit it. A store
or drop always requires a live definition.

For one read, collect the possible named objects on all its
visits and whether a constant can also reach it. A local
alternative has a link to its binding. A constant has no
such link. The printed pointer is the address actually read
in both cases. Check the set again from the written sources
of the references on each way. This avoids assigning the
contents of a constant to the variable holding its address,
which could itself have been reassigned since the copy.
