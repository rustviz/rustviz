# Which elements are clones?

For `let shelf = vec![row; 3];` the page said that row moved
and that shelf had three elements. The compiler selects an
implementation which also calls clone twice if row is a
Vec<String>. The old test for String was sufficient and too
narrow. The missing fact is about the implementation selected
for this element type. The fact that a caller made a copy
cannot decide it. A student can even write Clone for a Copy type.

## Two questions for this program

Keep the usual argument positions, one value and one usize.
Ask rustc which method will implement this invocation of
`alloc::vec::from_elem`. The function has a diagnostic identity
and its generic body contains a single call through SpecFromElem.
Substitute the element for its Self and retain the actual allocator.
Erase lifetimes before asking for an instance. Never try to
monomorphize an open type. Use both the type of the written
vector and the actual type argument on the library operand.

In the selected implementation inspect the Self pattern and
bounds. The three concrete implementations on this pin have
no cloning loop. Of the two generic implementations the one
with an additional IsZero bound can either fill the vector
or use the ordinary loop. The one without that test always
uses the loop. The distinction is on the method, never on
the spelling of the student's element type.

The page reader has its own question. Starting at the compiler's
type of this written argument, read the body of the selected
method. Does it call the inherent Vec method extend_with?
Does it call the IsZero test? Require the implementation which
the two records imply. These checks share the pinned compiler's
instance lookup. The page check does not ask the writer whether
there should be a sentence about clones. Derive the obligation
again from the checked method, the actual count position and
the seed's delivery. A missing sentence, a changed number and
a mistaken name can all be rejected, even when both occurrences
of a hover are changed.

## What the library promises on a normal return

The evidence read once is in the pinned library under
`alloc/src/vec`. See spec_from_elem.rs and extend_with in mod.rs.
The loop makes one call to Clone for each integer in 1..n.
A positive length keeps one input and the other n − 1 elements
are results of those calls. This says nothing about their order,
equality, or any calls inside a user implementation. At zero
the supplied value goes out of scope. One needs no clone.
A reference can itself be cloned without cloning what it points
to. A name is safe only if no intervening evaluation could have
changed its meaning. Otherwise refer to the supplied value.

The concrete cases are i8, u8 and unit. The conditional cases
are determined by the library, including integer types, several
Option types and tuples of up to eight eligible types. In
is_zero.rs even Option<Option<bool>> has a test. The assignment
of all these types to implementations is checked by rustc.
A checked scalar constant can also decide the zero test by
its bits. This includes a float's sign bit. For other conditional
inputs, including a variable length and a value constructed by
a call, leave out the clone count. For both an actual fill
and an undecided fill, leave out the implementation detail
about filling too. The element, its transfer and any known
length still belong on the page. The zero and one cases
remain independent of which method was chosen. If a
variable length can consume a value with drop glue at zero,
require that explanation as well.

The number, identity and type of the inputs, the implementation
class and the resulting explanation are checked per drawing.
What the inspected loop, zero test, byte writes and drop mean for
Rust, and the meaning of the words, still need the one reading.
A counter inside a student's Clone can test that reading.
