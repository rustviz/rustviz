# One borrow kept by two names

In [one](68/separate_needs.rs), `q` receives a copy of `p`.
Just before the call on line 4, `a` may be borrowed by
**both**. In `both_arms` the same two statements,
“`a` may be borrowed by `p`” and “`a` may be borrowed by
`q`”, are true separately. No arrival has both. The
same words separately are true in `varying`, where one
arrival requires two borrows and another requires neither.

In [maybe](68/changed_base.rs), before the assignment,
`a` is still borrowed mutably **through** `p` and `q`.
On line 14 the words “`b` may still be borrowed mutably
through `p` and `q`” would suggest that `q` can point
to `b`. It cannot. But withdrawing the constraint of
`q`'s type from the explanation would lose an actual
reason. Say “`b` may still be borrowed mutably **for**
`p` and `q`”. There is only one borrow of `b`.

## Rule

Retain the language, histories and operations of
[68](68-receipts.md) and the [rule for simultaneous
ends](68-releases.md). Change the explanation of
restrictions at a break. The rule applies also to a
break with one arrival. Keep the known permissions,
lookup and links of 67 and 68.

Fix a written statement position, a slot and the set
`C` of all arrivals there. On each arrival take all
demands for that slot. Index each by

* mode, including the distinction between the slot
  and its referent, and
* the declaration or saved call that needs the loan,
  distinguishing an input lifetime as such.

Different calls with the same spelling remain different
occurrences. For each index take the set of arrivals
that contribute the index and the weakest description
warranted by **all** its contributing demands.

1. A present actual reference or a saved address can
   be named as a borrower.
2. For a mutable borrow a derived address, including
   one used only as a shared reference, warrants
   “through”. Use this also for a chain with several
   names and only actual addresses.
3. A moved value, a lifetime without the corresponding
   address, or a required input lifetime warrants “for”.
   The input lifetime can also subsume the need for
   the same parameter in the same mode on this arrival.
   A reservation has its own pending call. Only the
   call can reserve that borrow.

Within a mode conjoin exactly the names with identical
sets. Apply the weakest of their descriptions to this
conjunction. Use “may” for a proper subset of `C`. List
the modes in the order of 19 and each group at the
position of its first name in declaration and call
order. Take the last required operation on each arrival
with a demand. Give its distinct dates in increasing
line order. Say “the last of these borrows” exactly if
some arrival has at least two distinct issues. If no
arrival does and the account has several separate
clauses, use “any such borrow”. The permission concerns
the whole break.

## D2, E and F

A to D1 are unchanged. By the demand theorem of 68,
the pairs (arrival, demand) are exactly the reasons
to be accounted for. Projecting them onto the above
indices and taking the union for each index is equivalent
to existential quantification over particular loans
on a single arrival. The description order is sound
because any actual use also requires the corresponding
lifetime. A conjunctive clause is now supported at
every arrival it describes. It uses every reason for
its names, and cannot attach the additional requirement
of a different name to any one of them. Two names for
one issue do not add another issue to the count.
The date computation maximizes before projecting onto
rows. This proves the account of what lasts and the
clause on its duration.

In particular, at the break inside `push` on line 40 of
[waiting](68/separate_needs.rs), `p` points to `a` on one arrival
and `q` points to `z` on both. The lifetime of `q` also
requires the immutable borrow of `a` on the first.
The reservation on `a` is present on **both** arrivals.
The same demand cannot turn this reservation into a
contingent or merely lifetime requirement. At a break
crossing a reservation the call is still evaluating its
arguments. The reservation precedes the argument,
there is no intervening activation, and all arrivals at
that break have entered the same call. It is unique
by exclusion of another exclusive borrow of the same
place. This justifies the unqualified wording and the
limit “until `push` begins”.

The [writer](../src/steps/page/branch/table/gaps.rs)
takes unions by declaration and occurrence. The
[reader](../src/steps/audit/marks/branch/family/gaps.rs)
sorts the contributing names and partitions their
runs. In addition, [statements](../src/steps/audit/contract/statements.rs)
checks every local requirement against the demands and
[conclusion](../src/steps/audit/contract/conclusion.rs)
expands each group, checking equality of supports,
exact strength, dates, coverage and absence of a second
clause for that same mode and set. A uniform explanation
with several dates must agree with **every** whole
premise after substitution of its own date. The grammar
then reads the visible connectors, modalities, keepers,
number and permissions against the verified claims.
See the [rejected alterations](../src/steps/audit/tests/paths.rs)
and [driver checks](page/receipts.rs).

The inverse at a break recovers the public statement
and all its links. The comparison to the individual
sets uses the recovered visits and their contracts.
Two instances of “may” alone cannot distinguish disjoint
from partly overlapping sets. No claim of such an inverse
from English alone is needed or made. This rule concerns
editable intervals. A general construction covering also
the alignment of ordinary operations, their consequences
and the stretches between them is separate.
