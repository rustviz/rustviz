# Which borrow comes from these brackets?

Follow [first](76/pick_an_item.rs) from the two arrows on L11 to
the print. The first arrow explains why the vector is borrowed. The
second explains what goes into `first`. A later push through the vector
name can start only after the shared borrow ends.

## What to check

* The two references in [pair](76/two_positions_in_a_row.rs) start
  on one row. The first borrow ends on L6 and the second on L7.
  Each arrow links its own brackets, binding and last use.
* [Copying a number](76/copy_the_number.rs) needs the loan only until
  Rust reads the element. In `borrow` the vector is behind a mutable
  reference and the print needs the loan.
* In [read](76/read_a_range.rs) the start and end are separate copies.
  In `prefix` the caller receives a reference to the slice. In `pass`
  the reference goes to `show`.

Two ranges in [choose](76/part_of_text.rs) give different possible
slices. Both arms leave the same place borrowed by `piece`. Its column
lists the two ranges. The column for `text` states the common restriction
once and links both bracket pairs.

## Why the words follow

[Membership](../src/steps/written/indexing.rs) checks the resolved
trait, receiver, key and result. The [listing check](../src/steps/audit/listing/fields.rs)
matches the indexed expression to the first operand and each key to
its expression in the compiler's tree. A copy must have a corresponding
load. The [label](../src/steps/page/describe.rs) uses the receiver's
column name and the bracket tokens. The [second reading](../src/steps/audit/contract.rs)
checks the receiver, reconstructs the label and reserves a final
`]` for a verified subscript. A method named `index` keeps its name.

The [result check](../src/steps/audit/contract/references/claims.rs)
matches both arrows to the same operation. It checks the recipient and
the date separately. An [altered key, receiver or date](../src/steps/audit/tests/answers/sentences.rs)
can give a grammatical sentence and still fail this check. The
[page tests](page/answers.rs) check which brackets are underlined and
try the push between the prints.

This changes the captions on the existing drawings. Shadowed receivers
keep their column numbers. Whitespace and comments are omitted. A key
with more than 40 characters including its brackets, or with punctuation
outside the short set in the label reader, appears as `[…]`. The
source links still give the whole expression. A drawing of a borrow
does not establish that the index is in bounds or that a byte position
is a character boundary.
