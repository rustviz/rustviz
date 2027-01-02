# What does a jump leave?

`while let None = find()` keeps the result of `find` until the end of
the body. `match find()` keeps it until the end of the match. A `break`
or `continue` inside goes past that end. Rustc emits a second drop of
the same value for the way with the jump, and both drops point to the
very same closing brace. The triangle has to stand at the jump on one
way and at the brace on the other.

## The rule

A jump leaves the constructs between its own word and the loop it
names, innermost first. Each of them ends then. A block ends its
names. A test ends the value it tested. What has been left already,
such as the value of an `if let` in its `else`, is not in the list.

Ask of every end what it *closes*, never where its brace is. Two ends
can share one brace. On a single line even the end of an inner
construct and the brace of an outer block can have the same byte.
Counting positions up to the end of the body needed one exception for
a tested value, and then the same exception again at every place that
counted.

The list is found three times.

* The writer closes its frames as the jump passes through them. The
  loop that catches the jump closes the list.
* The replay reads the drops and storage ends on rustc's path after
  the jump. It asks for the scope of the name or test in each, and
  stops at the first operation that closes nothing around the jump.
* The page check walks the syntax to the jump. It requires the ends of
  exactly the blocks and tests around that word.

A mark for an early end carries the jump in its identity, as the end
of a named variable on such a way already does. Its words link the call
and the jump. The brace isn't linked, because this way never gets there.

At a choice around the jump the tested value's column splits. It ends
on the leg that leaves and goes on past the choice on the others. That
holds for the `match` itself as well, whose value otherwise runs beside
all of its arms.

With a jump in an arm, rustc's graph may have no block where all arms
meet. So the end of an arm is found on the recovered construction edge.
The drop after it needs no common block as evidence.

## The table

[tested.rs](iterations/tested.rs) puts a jump in each place of
each kind of test. The loop is a `while`, a `loop` or a `while let`.
The test inside is a `match`, one with a semicolon, an `if let`, one
with an `else`, or one after another `if`. The jump stands alone, in an
`if`, or in an arm of a second `match` whose result is waiting too.
Each comes with and without a String declared before the jump, over
several rows and on a single one.

The expected rows come from writing the program. Each tested value has

* one end for each jump inside its scope, on the row of that word,
* one on its last brace if a way reaches it without the jump,
* one more on the brace of the first block if it is an `if let` or a
  `while let`, for the way where the pattern doesn't match.
