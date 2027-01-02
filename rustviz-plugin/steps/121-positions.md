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
