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

All 540 are accepted by rustc. 524 are drawn with exactly these rows.
The other 16 put more than sixteen actions on one line and say so.

On one line, 17 programs had failed on the order of the arms, and
with a `continue` even without any tested value. The check had
counted the room for the loop's own arrow as an action in the arm
next to it. [Two of them](125/on_one_line.rs) are kept.

## Which row does an end have?

A borrow can end because one way no longer uses it. The end is then
at the entrance to that way. Random programs found three places that
answered this differently.

* After a failed `while let` the tested value is dropped between the
  decision and the exit. The check of the heights dated the end of a
  borrow at the decision, above that drop. The page has it past the
  exit. A reference from before the loop, used in the body of any
  `while let`, was enough to lose the page.
* The sentence on the line said "ends on L7", the row of the test. The
  mark was on L9, where the way out arrives.
* With `else` or an arm's `{` on a row of its own, the sentence at the
  fork had the row of the word, and the mark had the row of the block.

In the last two the page and its check agreed, since both took the row
of the word they link. Now **an end has the row of its mark**, in
every sentence. A link names a way, never a date. Each side has one
function for the row. The page recognises a failed loop test by the
loop's keyword, and the check by a visit that goes nowhere without a
jump.

A third reader knows neither side. [dates.rs](iterations/dates.rs) and
[read_dates.py](125/read_dates.py) look at the finished picture and
ask for a mark in this column, on this row and on this way, for every
date in every sentence. Of 23 dates on ten small pages, 12 had none.

## Random programs

[make_ways.py](125/make_ways.py) puts jumps in tests, in tests within
tests, and behind an `if`, among the statements of 121. A long program
has 40 to 60 rows with ordinary statements between the difficult
ones. Rustc alone selects. [try_loop_edits.py](121/try_loop_edits.py)
then asks rustc for a read, both borrows, a move and an assignment of
every variable at every place where the page gives an answer.

| Seeds | Programs | Drawn | Edits | Wrong | Dates | Without a mark |
|---|---|---|---|---|---|---|
| 12601, 12602 | 180 of 11 to 47 rows | 169 | 103,874 | 0 | 3,010 | 0 |
| 903, 906 | 90 of 40 to 60 rows | 68 | 167,359 | 0 | 1,815 | 0 |

The others are too long or have too many cases, and their pages say
so. If nearly every row of a long program uses the reference, none is
drawn (0 of 27). The limits are products of rows, names and ways.
