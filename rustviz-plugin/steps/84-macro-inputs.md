# Written inputs inside a list or a print

A library expansion owns its packaging. The expression that
supplies each input belongs to the author. Re-enter that
expression with its real source span. Apply the same count of
decisions as for arguments to a function. The page reader counts
continuations from compiler syntax. It must also see a negation
inside an expansion, including one which consumes its own
exclamation mark. No part of the packaging earns a decision.

## One loan and two cleanup edges

In `(ready || !vec![&book].is_empty()) && more`, consider a
visit that makes the vector. The switch can go either way.
The compiler can destroy the owner and end storage at a
different instruction on each edge. One global live bit would
make the second edge look like another destruction.

Use the set of visits through each block. The normal graph is
acyclic and in topological order. At StorageLive put exactly
its visitors in the slot. Every touch needs all its visitors
still in that set. StorageDead subtracts all its visitors. No
visitor can occur twice at an end and no visitor may be left.
Thus the deaths partition the visits of the beginning. Require
the beginning and each private step of the expansion to have
the visits of the call. A partitioned death is checked by the
partition, not charged again as if it were an unconditional
step. The temporary reader independently pairs the actual drop
and end on each visit with the loan and destruction site.

## A reservation by a method on a temporary

The call which activates a reservation is also the source of
its return arrow. The end word on this arrow is dated at the
completion event. Its key on a shared page has the written
location of that call. Look up the same transfer and require
its exact endpoints, occurrence, visits, date and words.
The ordinary proof that each transfer is paid once still
applies. A key without a required transfer cannot pay.
