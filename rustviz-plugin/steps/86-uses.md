# Where a later use stands

The page for a loop that replaces s on each visit and then takes
it says “take(s) on L8 needs it in the next iteration”. Rust reports
E0382 at the call **after** the loop if we insert a move before the
closing brace. Removing the call makes the edit compile. Assignment
can restore s on any new visit. It cannot restore s on the way out.

## A route and its destination

Keep the independent searches in [85](85-while-visits.md). On the
source side the missing occupant travels along labelled edges. On
the checking side start at the insertion and follow the compiler
operations up to a replacement, a new lifetime, the next use or a
second encounter with the insertion. The two searches must still
agree on the supplier, the use and whether a back edge intervenes.
Crossing that edge justifies a link to the brace and the keyword.
It cannot date the use by itself.

Consider a written demand after such a crossing. Between two header
cuts a while evaluates its test, then either enters the body or
leaves for the following code. Its last control edge therefore
classifies the use. A return to the header alone puts it in the
test. A subsequent entry puts it inside the body. A departure puts
it after the loop. No branch inside the body has one of those three
edge labels. A second encounter with the proposed move is a separate
kind of demand with no written use. The same finite search suffices.

Independently, on the path which actually reaches the compiler
operation, compare its index with the first operation on the
selected arm of the loop test. Earlier operands belong to evaluation
of the test, including its final read. After that cut the selected
arm distinguishes a body from the continuation. This uses neither
the proposed route nor line order. All three can be on the same
line. A first refusal due to a borrow can already say that the
pointer cannot move. In that case keep the future use and say the
refusal once.

## Predictions

In **86/where_the_use_is.rs** expect a move at a brace to get E0382
at the following call, read, return, write through an address or
tail result. The same move with no later use and a replacement at the
start of every visit should work. With a consuming test expect the
conflict at the next test. With the first read inside the body
expect a use in the next iteration. With an empty body and no
later use the proposed move conflicts with itself. The page reader
must distinguish these answers even if the same line number would
work for several of them.

## Reading the example

The hover just above L7 now says “s owns a String. You can’t move it
here, because take(s) on L8 needs it after the loop.” The call and
its operand have links, as do the brace and keyword. At L64 the
use belongs to the next test. At L71 it belongs to the next body.
A pointer can have two concurrent reasons. At L49 the shared
borrow already prevents the move. The next use of m at L48 also
needs the address.

On the Linux nightly of 2026-05-01, Rust 2024, testing the call
with and without a move gave the predicted pair. Removing the call
also removed E0382. The 11 functions add 394 distinct edits at
editable breaks. Rust refused 222. Changing just the date, even
with matching visible and stored sentences, fails publication.
