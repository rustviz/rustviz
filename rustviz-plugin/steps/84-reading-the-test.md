# A copy and a mention

The ordinary use of row[i] as the operand of a scalar
pattern can end in the switch itself. A copy in an
assignment, a copy in a switch and a borrow passed to a
formatter all require the same evidence for the brackets.
Only the consumers differ. Derive a location and the actual
projected place from the operation. Check the successful
edge of the bounds test, and use the same pointer and saved
index as the projection there. For a switched place, the
[ordinary test reader](117-tests.md) separately requires
the same place, unaltered, in the mention and in the switch.
Its span supplies the actual written operand to replay.
The operator span of a test can be the pattern instead.

A mention without a copy cannot earn a sign saying the
number was copied. If no data is read, the key can still be
evaluated, and an out of bounds key can panic. In particular
the question about access to a named key is independent of
the question about the pointer used to find the length.
One index occurrence can make two different access questions
relevant. In
```rust
let before = &mut *row;
let position = &mut i;
let price = row[{let j=i; USE; j}];
```
a use of before at USE precedes the length observation.
A use of position follows the copy of i. Checking the
second issue at the projection instead would have missed
the real obstacle to asking for the old position at USE.
An earlier read in another input, such as row.len() in
the key, also counts in its own right. For a bypass the
answer cannot be read from a visit which reached the key.

## Two dates, one occurrence

With an older exclusive loan of *row, rustc 2024 reports
E0503 twice when a use of the old pointer follows a scalar
copy or direct pattern. The conflict facts are at the fake
raw pointer used for the length and at the projection.
For a lone wildcard it reports E0503 once, at the first
only. A use on the bypass, or at USE above, works. At USE
the old address of i gives E0503.

Keep the finish date of the element as the date of the copy,
in particular when settling the last use of the row itself.
For finding the first obstacle also index the same occurrence
at the observation of the length. It can be separated from
the copy by private operations and a branch. Bind them by
their definitions, locations and places. Require the right
number of invalidations at the first instruction. Keep the
two sites in the evidence for one loss. Only the original
operand earns a citation, once.

Independently of that table, for a claimed read of a slice at
the expense of an older exclusive loan, check the raw address
against the place borrowed. The next conflicting read must be
the actual projection, through that same pointer. Read the
bounds operands and verify the same saved key there. Do this
on the actual visit and require the conflicts from the
reserve to that projection to be exactly these two. Thus a
later projection of the same slice cannot stand in for the
first one.

## Counting the read

In 250 programs varying previous borrowing, the key and the
consumer, there were 144 unverified cases and four pages
with an error. Fifty were bounds tests without a following
assignment. Ninety-four were first conflicts at a length
observation. A four-line pair of subscripts in a vector
revealed the remaining error. The source limit charged the
line of the name. The public reader charged the closing
bracket where the picture puts the copy. Other transfers can
make either line the busiest one. Require the source reader
to count the operation when it finishes, as for a list.

## Which occurrence does a label accuse?

In the installed edit after `row[row.len() / 2]` the page
identifies the shared borrow needed to ask for the length.
Rustc reports E0502 on that receiver. It also reports two
E0503 diagnostics spanning the entire subscript. Those are
later reads through the *outer* row. The check treated each
as an objection to *both* occurrences and rejected a correct
answer. Use the operation's place for a diagnostic that
covers a compound expression. For an assignment or update
it is the left operand. For a subscript it is the receiver.
A nested key has its own accesses. A diagnosis of the
containing expression cannot pay for them.

There was a second assumption in the edit control. It used
the line of the pointer for the loss, even across a four-line
key. In [in_the_key](84/reading_a_seat.rs) the page says L81. Rustc reads the
index inside the block first, then uses row. It labels
the subscript through L81. As for the copy sign, resolve
the whole pointer occurrence to the closing bracket. This
is specific to a read. Lending a collection for a library
call has its own date.

The 250 cases and the earlier 300 all draw. The installed
reader checked 403 edits of [these 13 examples](84/reading_a_seat.rs).
Removing either conflict now fails replay. Giving the first
copy the second copy's genuine date fails the separate check.
A wildcard on a subscript retains the previous notice for
a wildcard on a computed place. It would need a mention
carrying a length observation without a copy.
