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

## A value borrowed by the printer

The expression `println!("{}", a && b)` has one address and
two possible definitions of its referent. Taking the nearest
instruction to the address in a list of blocks can select the
wrong definition. The compiler's address supplies the local.
Index the normal writes to that local and require them to
partition the visits of the address. Each must be inside the
input source extent. For an expanded input the verified
invocation supplies that extent. No extra touch is admitted.

On each visit the ordinary operation reader checks the actual
calculation, which must supply the address with no intervening
public event. A Boolean has a physical store date as well as
the date on which all its operands have finished. Keep the
former even when a cleanup separates them, and match the
store to the address's definitions. An already saved print
input must survive a subsequent choice. The two sides of the
choice inherit only the inputs actually saved so far. The
public check reads the generated argument tuple and the source
expressions at its addresses and requests each input in order.
It counts turns by reading those expressions independently.

## A list arriving at a test

A list can contain a loan needed only by the skipped expression.
In `if ready && shelf.len() == 2 { println!("{shelf:?}"); }`,
an edge can both skip the right side and determine the outcome
of the if. The second decision has only the continuation on
that edge. Counting all continuations again for a contained
loan would keep the list across a second choice the compiler
never made. Query the same continuation for every lifetime
position of the arriving name, including its contents.

A vector printed as an argument illustrates why the identity
above must be the *written input*. The package addresses of
two vector literals can refer to the same library source.
Recording those raw coordinates lost both lists in two_lists.
The checked vector producer already gives the invocation's
own extent. Use that same extent for a late StorageDead as for
the source link and the ordinal of the printed input.
