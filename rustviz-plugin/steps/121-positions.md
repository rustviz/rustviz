# A use in every position

## Predictions before compiling

Each example has one proposed operation on a mutable parameter.
Copy a page number by value to read it. Use a String to distinguish a
short shared borrow, short mutable borrow, move and replacement.
Use both while and loop. In each body one conditional arm breaks
and another continues. Check just before each transfer, immediately
after it in unreachable text, and on the surviving path below its
arm. Also check before and after the whole loop, in the test of
a while, and at both ends of the body.

There is one statement at the proposed place, whatever the number
of visits to it. A use before the loop happens at most once. A use
in the test can repeat and can occur even when the body is skipped.
The break arm cannot return to the header. The continue arm can.
The line after the arm is on the surviving path. A statement
immediately after an unconditional transfer has no visit.

| Existing use | Prediction on reachable paths |
| --- | --- |
| None | Reject a move if the proposed use can reach itself. |
| Replace the book at the end of the body | This repairs a move below the conditional continue. Above it there is still a way back without a replacement. |
| Read the address below the loop | Require the loan at every proposed place. |
| Read the address just before the break position | The proposed place on this exit is after the read. Elsewhere in the body and in the test, another visit can reach that read. |
| Read the address just before the continue position | Even here the address is needed on a later iteration. It is no longer needed on the break arm. |
| Read the address before the test position | A later test can need the address again. This case occurs only in a while. |

For a needed shared loan expect only a read and a shared borrow
to work. A needed mutable loan bars all five direct uses. At the
post-loop place only a use still to come below it can keep the
loan active. An unreachable operation has no edit on the page,
no compiled occurrence and no borrow conflict.

This gives 11 places in a while, 10 in a loop, five uses and
respectively 10 and 8 contexts. Check all 950 programs. For every
reachable place ask the unedited page first. Compare the predicted
answer with rustc on the singly edited program. For each accepted
program require a checked picture and look for the event on the
edited row, including the distinction between no occurrence and
a repeated occurrence.

## Repaired moves

The first pass through the table found a move before the loop,
followed by an optional replacement at the bottom. Rustc accepts
this. The drawing had lost the certainty of the earlier move at
the closing name and the page check rejected it.

The relation of entries also answers a historical question. Given
the move tokens cited at a place, could an arrival have reached it
without any of those moves? At the entry to the function, yes.
Follow each edge with no such move to saturation. At the queried
place check the current prefix up to the installation independently.
A move is certain if no path can avoid one of the cited operations.
Use this only during the storage of that binding. Earlier iterations
of a fresh local belong to other bindings. A cycle is not a path
from the function entry.

The reader can start at the current receipt instead. Check all
incoming compiler edges backwards, stopping at a cited move or a
new declaration. An unblocked route to the function entry disproves
certainty. The set with a move still unrepaired comes separately
from the state at the question. This avoids splitting equivalent
full receipts just to keep the history of one question.

## What the table found

Of the 950 single edits, rustc accepted 532 including 180 in
unreachable text. It rejected 418. Each reachable edit on the
unedited page has the predicted permission. Ask for a copy of
a number and a short shared borrow of a book separately even
though both have the same read permission.

A separate pair in [121](121) moves a mutable reference to a
saved name. I expected that this would separate the lifetime of
the saved reference from later assignments to the old name.
Rustc rejects [the later use](121/borrow_from_an_earlier_iteration.rs)
with E0499. The old name receives a borrow of a second book
on each returning way. The later use of the saved name requires
the region that now also contains this borrow. It would conflict
with another borrow of that book on a later visit. Move the
last use above the loop and [the program](121/move_before_a_loop.rs)
is accepted. Here the page must still explain why *adding* a
use below can be forbidden, even though the saved address came
from the first book.
