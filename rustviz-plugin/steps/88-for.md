# Asking the iterator for an item

## Three different extents

A while can give every operation around its test to the
same returning visit. That assumption loses a distinction
made by a for expression. The range endpoints are evaluated
once. Every arrival calls next, even the arrival that discovers
exhaustion. Only a successful selection installs the item.
The fresh binding belongs to the body. It closes before the
next arrival and on a break. A return to the head supplies no
earlier copy of that binding, and no second use of either
endpoint. Deleting any one of these boundaries can invent
a move, hide one or pay a close twice.

Start with `for i in 0..n` on i32 values. Keep the resolved
lowering and the written item, range and body separate. One
prefix constructs a range and delivers it to an iterator.
One recurring selection supplies either the successful binding
or the exhaustion exit. Keep the ordinary two arms, body
scope, visits, holder and loan transfer, and edit checking.
In particular the borrow of the private iterator does not
borrow either endpoint. A break abandons the selection suffix.
A continue goes to next with no new setup. Exhaustion can be
the first selection. No distinction based on integer values
is available to these ownership questions.

## What must pay for each answer

On the source side require the resolved for desugaring and
resolved range, iterator and option items at their typed
positions. Place setup, test and binding separately following
their evaluation order. Use the same body reader as in while.

Independently follow borrow-check MIR from the range inputs
through the particular range aggregate and call operands to
the iterator place. Account for every read and write. On each
arrival check the receiver loans and the call destination,
the discriminant switch, which index is Some and the exact
field read. Check the alternative edges and the last None
without an installed item. Keep imaginary edges for borrow
checking. They supply no execution on the page. Follow every
close and jump with the ordinary compiler walk. Checking the
two public histories against each other could miss the same
omission on both. Rebuild the compiler evidence for publication.

The entry partition stays finite. Only the private iterator
and the usual outer bindings can persist between visits.
Range<i32> has neither a public carrier nor drop glue. Each
next has the same ownership precondition, consumes no owner
from the outer scope and can reach either arm. If these
facts are established anew, the private index and remaining
count add no ownership state. Every proposed edit still has
to work on every visit reaching its written position.

## Before the first run

Expect rustc on the pinned nightly in edition 2024 to accept
a read of n after setup, a move of a fresh String once per
item and a move immediately followed by break with no later
use. A loan of a separate book can survive a continue when
the next body may read its handle. A move of that book before
the next read should be refused. Even 0..0 and 0..1 should
give E0382 for a repeated move. A break after the move can
still leave a later use without a value. A write followed
by break in 0..1 cannot definitely initialize the destination
after the loop, so expect E0381. Replacing an outer immutable
binding once per body without break should give E0384.
Expect an ordinary unsupported-loop notice from the previous
page for all positive examples.

## Pause after the compiler walk

The twelve loops in 88/numbers.rs pass replay. All 428 proposed
edits agreed with edition 2024 rustc, which refused 266. The six
functions of 88/after_counting.rs are deliberate compiler refusals.
The last move draws both E0505 and E0382. Even an empty range does
not save a repeated move. The old page gave an expansion notice.

A generated StorageDead closes the user's item. The exhausted
selection must reach the real successor of the empty FalseEdge.
Its imaginary successor can still see the next read of r in
use_the_index. Stopping on the empty candidate led the replay
to report a change to that loan inside a gap after the loop.

This checkpoint does not establish the picture. Keep the stop
in page/mod.rs out of the finished step. In development remove
it to reproduce the page checks. Eight tail expressions reach
the assignment lookup in describe::unsettled with no enclosing
statement for the item. The obstacle inventories disagree on
use_the_index. Three isolated pages passed without explaining
the setup and next separately. Those explanations, independent
checks and regression tests are due before publication.
