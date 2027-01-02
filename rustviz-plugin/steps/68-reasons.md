# Which fact rules out a read?

In [actual](68/closing.rs) just before the inner brace on L41,
Rust refuses `&p`. There are two arrivals. On one `p` has
no value. On the other, `x` borrows what `p` points to
**immutably**. This second fact is quite consistent with
both `&p` and `&*p`. A correct refusal at the end of a list
of true facts can still give a false explanation.

> p may have no value yet, so you can’t use p. What p points
> to may be borrowed immutably by x. This borrow ends on L42.

## E · The premise of “so”

Keep A through D and the hypotheses of
[68](68-picture.md), including the
[permission for the particular edit](68-receipts.md).
At an ordinary break with the same lookup on all arrivals,
the read in question is an additional short shared borrow.
The answer to it is common to the arrivals. A refusal
attributed to a clause must follow already from that clause
and the current question. It need not follow from every
other clause in the account.

* An installation can be missing on some arrival, or a move
  can have consumed it. Either is sufficient. When using
  this explanation, attach the refusal to the last such
  clause, before any [present restrictions](68-words.md).
* A witnessed loss of a reference on some arrival also
  suffices. When present, keep the refusal on the account
  of these losses. A conflict due to the proposed extension
  itself has its own explanation and requires the previously
  intact case.
* In the absence of such causes a live loan can entail
  refusal of the read. Only an exclusive loan past any
  reservation phase has that effect. In the account of
  an ordinary owner, shared demands precede mutable ones.
  An outstanding reservation belongs to every arrival
  and excludes any other exclusive loan. Thus in this
  case the final clause names an actual impediment.
  For a mutable reference with an intact value, keep
  the separate answers about moving it and using its
  referent.

For the first two points a possibility suffices because
the edit has to work on **every** arrival. For the third,
the conflict is a property of the access mode and the
overlap of places, independently of initialization.
Lookup, assignment offers, dates of release and all links
are unchanged. In particular, loss of the value does not
erase the obligations of another arrival. For a hidden
name keep the lookup explanation.

In [owner](68/objections.rs) just before L11, one arrival
lost `book`, one has an immutable demand and one has neither.
The move explains the refusal to read. The present loan
rules out replacing `book`. At L12 the loan has ended. The
read is still refused, but now a replacement is offered.
In `pointer` at L30 the analogous reborrow restricts the
**referent**. An assignment to `p` can replace the pointer
itself. It is already offered.

## F · Independent checks

The [writer](../src/steps/words/across.rs) completes the
explanation of a missing value before emitting the
restrictions. The [reader](../src/steps/audit/speech/across.rs)
knows the individual causes from the
[obligations](../src/steps/audit/marks/branch/family/gaps.rs).
It consumes the refusal at the position of the required
cause. In the present-loan case it checks the mode of the
preceding clause. Moving only the consequence to the end
of a shared restriction therefore fails even when the
line, links, loan and final answer are all correct.
See the [alterations](../src/steps/audit/tests/paths.rs)
and the [public pages](page/receipts.rs).

The installed test also makes an independent prediction
about the *diagnostics* of the additional statement.
Recover the [modes of the loans](../../rustviz-lib/tests/common/page/loans.rs)
and require a [loan error](../../rustviz-lib/tests/common/page/loans/edits.rs)
on a new mutable borrow for any current loan, and on a read
for a current exclusive loan. Check the error against a
source of the conflicting mode. Do this even for a fixed
binding and even on a separate objection to initialization.
For example, at L41 in `actual` the errors for `&p` are
E0381 alone, for `&mut *p` E0502 and E0381, and for
`&mut p` E0502, E0381 and E0596. Error reporting order
and which of several conflicting loans rustc cites are
outside the claim.

This test reads the full subject list for each shared
verb and for an omitted verb with a fresh date. In
`two_dates` all four issuing sites and their respective
obstacles still need witnesses, though the predicate
is written once. These compiler checks test the theorem
on the examples. The argument for every member rests
on the permission rules and the independent reading.

## A compound assignment has two accesses

In [either_way](68/closing.rs) try a further use of `x` after
`*left += 1` on L108. On the first arrival `x` needs the
mutable loan at `p = &mut *left`. The implicit read in the
update conflicts with that loan. On the other arrival `x`
needs the shared loan at `x = &*left`. Now it is the **write**
that conflicts. The same source action explains both costs.

> What left points to was updated on L108, so you can’t use x.

Keep the two [event roles](68-table.md), two issue sites
and two payments on their respective visits. The
[conflict calculation](../src/steps/audit/contract/loans/conflicts.rs)
always distinguishes the implicit read from the store.
In particular it refuses a first conflict at the store of
such an update for a mutable loan. If only the store
accounts for a first loss, retain the precise “reassigned”.
If the read accounts for a first loss too, “updated”
already covers the entire operation. Name it once.

To decide between these, the
[writer](../src/steps/page/branch/table/gaps.rs)
uses the first losses indexed by owner and written action
at this very question. In this language a primitive update
has a single implicit read of the target and a single
store back to that place. They share the written target.
The [reader](../src/steps/audit/marks/branch/family/gaps.rs)
orders the links and the
[contract](../src/steps/audit/contract/conclusion.rs)
determines the joint claims using the source position of
the obstacle on each arrival. The same position suffices
because the target token belongs to one operation.
An ordinary assignment on the same line is distinct.
A later conflict with the same loan cannot change the
verb either. Only first witnesses count here.

### A check with competing diagnostics

A single compiler rejection can conceal one of these
objections. There is a further difficulty in
[earlier](68/objections.rs). The read on L78 is the *first*
conflict for the mutable loan. Adding a use after L79 gives
two diagnostics with that very same loan as witness. The
second points at the update. On a different arrival the
update is the first conflict for the **shared** loan, which
neither diagnostic names. The first losses are a read on
L78 and a reassignment on L79.

In the [installed test](../../rustviz-lib/tests/common/page/loans/edits/alternatives.rs)
read the diagnostic at the obstacle and the issuing arrow
it cites. Require either one of the asserted pairs or
a pair with an already verified earlier obstacle for that
issue. Require disjoint visits for the competing issues.
Keep one at a time and supply independent storage for the
others. Require a compiling control before the extra use.
Check the isolated diagnostic against the selected source,
the site of the action and the added use. Each pair and each
claimed action must be accounted for. Distinguish the
target of an update from an explicit use in the other
operand by parsing the primary span. In `count += count`
a diagnostic on the entire update cannot explain the
read of the second token. That read has its own span.

| New action | Earlier loan mutable | Earlier loan shared |
|---|---|---|
| Shared read | E0503 | allowed |
| Shared borrow | E0502 | allowed |
| Ordinary assignment | E0506 | E0506 |
| Compound update | E0503 | E0506 |
| Mutable borrow | E0499 | E0502 |

For these controls predict the *whole* multiset of primary
labels. A changed mode can affect a diagnostic citing the
removed issue. Check the original action and use the
corresponding entry above at exactly the original span
translated past insertions. An earlier read or shared
borrow that originally objected to an exclusive loan
must lose that objection if only the shared issue remains.
Require its earlier witness too. All other primary labels
retain their codes and positions. This tests the individual
causes where the compiler selects only one of several
conflicting loans. The reader of the plugin does not infer
an issue or a visit from this diagnostic experiment.
