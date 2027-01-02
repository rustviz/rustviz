# Twenty small programs

Each file in [83](83/) is a complete program. I wrote the set
before compiling any of it. There are four examples with numbers,
four with text, four with owned Strings, four with a data type and
four with a task involving more than one step. I count a program
as drawn if **every** function in it has a drawing. For the other
programs record what stops the page and distinguish an explicit
domain boundary from a failed check of an admitted function.
The same file can contain more than one obstruction. Keep the
program unchanged, even when a small edit would make it draw.

## Expectations on 6ecdd9f44

I expect nightly-2026-05-01 in edition 2024 to accept all twenty.
The table says what I expect from RustViz before the temporary
receiver work. Predictions are for the whole file.

| Program | Prediction and reason |
| --- | --- |
| [ticket_price](83/ticket_price.rs) | Draw. Two Boolean conditions give the three prices. |
| [six_or_five](83/six_or_five.rs) | Draw. Integer remainders have an ordinary check. |
| [two_scores](83/two_scores.rs) | Draw. The saved test and the last calculation are values. |
| [water](83/water.rs) | Draw. Comparisons of primitive floats and a nested test. |
| [book_loan](83/book_loan.rs) | Draw. A move on the last way only. |
| [username](83/username.rs) | Outside. Equality on text calls a trait method. |
| [answer](83/answer.rs) | Outside. The returned slice and comparisons on text are beyond this class. |
| [letter](83/letter.rs) | Draw. Primitive character comparisons. |
| [checkout](83/checkout.rs) | Draw. Last use of the borrow differs by way. |
| [save_draft](83/save_draft.rs) | Draw. All paths refill draft before printing. |
| [menu](83/menu.rs) | Outside. Borrowing a String as a str for push_str needs a coercion. |
| [spare_label](83/spare_label.rs) | Outside until 81. The temporary receiver has no name. |
| [page_number](83/page_number.rs) | Outside. The pattern introduces page. |
| [reading_list](83/reading_list.rs) | Outside. Nonempty vector literal, then indexing. |
| [garden](83/garden.rs) | Outside. Accesses to individual fields. |
| [train](83/train.rs) | Draw. Three match arms times the ways through the ifs, within 64. |
| [shopping](83/shopping.rs) | Outside. Loop, including moving the collection into it. |
| [word_game](83/word_game.rs) | Outside. Early return, slices and text comparison. |
| [first_place](83/first_place.rs) | Draw. Use the same initialized slot after different suppliers. |
| [stamp](83/stamp.rs) | Draw. Shared looks and later mutable method on a mutable parameter. |

These are particular classroom examples. Their frequencies
cannot predict frequencies in other courses or submissions.
## First pass

All twenty ran. Eleven drew in full, as predicted. None had
an admitted function that failed to check. The most frequent
specific notice was comparison of text (two programs). A third
program with a comparison of text, word_game, got the notice for
an early return. The other specific notices were about a binding
in a pattern, a vector literal with elements, a field supplied
directly to println! and a loop. The general notice in menu and
spare_label has two different causes, the reference conversion
and the unnamed result respectively.

The notice selects a verified obstacle in source order among
those for which this version has words. It can differ from the
first failure of the source or instruction reader. For example
answer already needs trim and garden already reads fields in the
test. Changing just the operation named by the notice need not
admit the rest of such a function.

## With the loan of an unnamed result

Before rerunning these files I expect one change. In spare_label,
the compiler borrows a temporary String returned by label. The
measurement, the end of the loan and the destruction are all on
the first way of the first split. No other stopped program needs
only this extension. My prediction is twelve complete drawings.

All twenty ran again. Twelve drew completely. Only spare_label
changed status, as predicted. Menu still needs the conversion
at `&side` on line 14. The commonest specific notice is still
comparison of text.

## Both sets after joining the lists

Before trying the joined plugin, I expected the two text
comparisons to work, all twelve earlier drawings to remain,
and the same eighteen complete list examples. I was less
sure of the conversion in menu. I compiled and ran the twenty
files above and each function of
[third_week](20/third_week.rs) as its own main program. All
forty compiled and ran on the pin. For a complete drawing I
count every function in the file, including the helpers.

The result was **15 of 20 decisions and 18 of 20 list programs**.
username, answer and menu now draw. The program need not
supply a separate name for the reference conversion in
`menu.push_str(&side)`. The saved earlier input and the
address that goes to the method have separate evidence.

| Program | First obstacle in the joined version |
| --- | --- |
| [page_number](83/page_number.rs) | L2 binds page inside a let chain. The next test needs that new name. |
| [garden](83/garden.rs) | L15 reads mint.dry and mint.days as values of individual fields. L16 also prints mint.name. |
| [reading_list](83/reading_list.rs) | L10 copies a reference out of books[index]. The vector literal itself now works. |
| [shopping](83/shopping.rs) | L6 starts a for loop consuming the basket. |
| [word_game](83/word_game.rs) | L3 can return from guess early. |
| total_score | L5 of the standalone program adds three indexed values. |
| last_seat | L6 of the standalone program adds one to an indexed value. |

There is no repeated first obstacle within the decision set.
The commonest across the forty is using an indexed item as
a value in a new expression or taking a reference value out
of the list, three programs. The list reader can already
explain a number read into a name. The two additions need
the lifetime of an indexed operand within a calculation,
and the title needs the lifetime of the copied reference.
These are precise causes found by checking the source. The
page sometimes gives the more general Outside notice.

## After giving each copy its own date

The next run accepted and executed all forty again. The list
programs reached **20 of 20**, including total_score and last_seat.
The decisions stayed at **15 of 20**. The first five rows in the
preceding table still apply. There is one program per obstacle.

## After copying a reference from a list

[reading_list](83/reading_list.rs) now draws in full. The
subscript supplies a title. Reusing the list does not require
the private address used to look up that title. In this case
the earlier references come from string literals.

All forty compiled and ran again. **16 of 20 decisions** and
**20 of 20 lists** draw in full. Each remaining obstacle occurs
once.

| Program | First obstacle |
| --- | --- |
| [page_number](83/page_number.rs) | L2 introduces a pattern binding in a let chain. |
| [garden](83/garden.rs) | L15 reads two individual fields of mint. |
| [shopping](83/shopping.rs) | L6 consumes the basket in a for loop. |
| [word_game](83/word_game.rs) | L3 returns early. |
