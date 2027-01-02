# Which answers come from the two readings?

In [before](17/obstacles.rs), q comes from r and r from x.
The read of x on line 6 prevents another use of **both**
pointers. Accounting for the invalidations of the loan on x
can establish the first obstruction to that loan. To answer
for q one still has to find every loan q needs.

## The boundary

Consider a complete function selected for drawing through
[73](73-through-fields.md). The artist has the proposed history.
The [page reader](../src/steps/audit/mod.rs) has the agreed
operations of the compiler walk. These are the premises for
reading its two panels.

| Premise | What it supplies |
|---|---|
| The normalized file and compiler identities | Bytes, line starts, expansion and symbol information, the source and type of each declaration, the selected file, edition and author requests |
| The accepted typed program | Body and statement extents including tails, expression forms and types, binding order and scopes, parameters and result, adjustments of addresses and block tails including the storage scopes of private bases |
| The numbered operations | Their order, display rows, source places and roles, entry, declaration, read mode, borrow kind and place, load, store, inspection, retirement, calculation, call and completion, construction, installation, discard, destruction and return |
| Operands of these operations | Use of a particular receipt, producer or constant, result types, operators, resolved calls and formatting records, constructor identities, field order and roles, constants with their positions, drop causes and the destination of a direct load |
| Source witnesses of the walk | The byte position of each operation, including ties, and the span of the constant installed into the return place, if any |

Some premises have further checks. For instance, the reaching
receipt must agree on every use, the consumer must account for
the supplied value, and the actual HIR gives separate checks of
[expression extents and completion rows](../src/steps/audit/listing/fields.rs).
The page reader does not rediscover the path from MIR, infer the
types again or run the borrow checker. If both walks omit a
whole operation and all its evidence, the argument for A and D1
still matters. Likewise it assumes the meaning of each proposed
edit, including an independent replacement of sufficient lifetime.

With [calls inside formats](printing-calls.md), the
[expression walk](../src/steps/audit/contract/basis/blocks.rs)
pairs every written call with a call event in evaluation order.
This also checks each input of a formatting tuple, including
the identities and dates of scalar producers with no result arrow.

The typed program also carries cached results. Recount declaration
numbers by symbol and byte offset. Require the declared extent and
scope of each local to agree with the enclosing statement and block.
Recover the end of a terminal return from its tokens. The
[listing cost](../src/steps/audit/listing/cost.rs) recomputes
the busiest row and the extra height for adjacent items on one row. The page reader ignores the source walk's set
of rows inside tokens. It checks the saved discard sites against
the expression statements.

The choice of functions is a separate premise. The
[listing](../src/steps/audit/listing.rs) checks the inventory
against the compiler and requires evidence for notices. The
[page limit](../src/steps/audit/capacity.rs) charges events,
answers and demands in the two histories before drawing and
checks the cost order and actual bytes. The claim below concerns
the functions kept for drawing, before [excerpts](15-excerpts.md).
It gives no third membership test for an omitted function.

[`Basis`](../src/steps/audit/contract/basis.rs) has no access
to the proposed or observed answers. The operation list is
borrowed. Every other field of `History` is rebuilt. The table
below is exhaustive. Each row is compared in full, even fields
with no hover and fields omitted in the serialized trace.

| Required answer | Independent derivation |
|---|---|
| Every close with its statements, slots, cut and outer flag, the discard sites and every private forwarding step | [Blocks and adjustments](../src/steps/audit/contract/basis/blocks.rs) |
| Every break with its first and last row, optional same-row byte, cut and active slots | Whole-body token stream, complete item extents and operation positions |
| State at exit, reference suppliers, loans and their parents | [Installations and uses](../src/steps/audit/contract/basis/chains.rs) |
| The parts of each owned record, receipts, missing fields and surviving drops | [One scan per member](../src/steps/audit/contract/basis/members.rs) including the effect of a whole transfer. No local child installations behind pointers. |
| First loss and the affected link of every reference, including absence | [Next incompatible access](../src/steps/audit/contract/basis/conflicts.rs) |
| Waiting operands, each restriction end and its witness, including a later demand across the close | The intervals of all holders on all paths from suppliers and a reverse scan over deliveries between holders |
| The root and ordered selectors at each pointer receipt, including narrower shared addresses, contents and grants of write access at calls | [Objects and versions](../src/steps/audit/contract/basis/contents.rs), unwinding the suppliers including selections without a fresh issue |
| Readers at a reservation and all answers at a break, for the whole and each field | [Permissions](../src/steps/audit/contract/basis/permissions.rs), including state, lookup, exact keepers, loss, read, exclusive borrow, move, assignment and both accesses through a mutable reference |

For a field occurrence the [independent syntax walk](../src/steps/audit/listing/fields.rs)
also recovers the base declaration, both tokens, field definition,
type, adjustments and role. It requires one account for each
occurrence, including the paired read and write of an update.
The [rule for paths](73-through-fields.md) explains why the
address in the object table and the subject of a restriction
can be different even at the same use.

The [sentence tables below](#b-and-f--what-the-sentences-assert)
give the next comparison, from these answers to the words and
their linked ranges.

Only the resulting `Facts` enter the contract and geometry
checks. Adding a field to `History` breaks the exhaustive
decomposition at the boundary. Adding one to an answer record
requires constructing it again here. A new operation or a new
field on an operation requires a decision in the exhaustive
match on uses. These are review points. They cannot prevent a
future change from deliberately adding a premise.

## B · Exactly the places for a question

Scan all tokens of the body once. A line start qualifies just
when the preceding newline belongs to whitespace and the start
is in a margin between complete immediate items of a block.
Include the margin after the opening brace. At the other end
include the margin before the closing brace exactly for a unit
result with no final return. The edit can supply the missing
semicolon on a unit tail. Treat a terminal return, including
grouping and a possible semicolon, as one item.

By [8](8-scopes.md), the margin follows every action of the
previous item and precedes every action of the next. Thus its
cut is the count of operation positions strictly before the
line start. In particular a unit delivery at the closing brace
is still ahead. A child block in an item has its own margins,
disjoint from those of its parent. Taking consecutive starts
in each margin gives all and only the runs of [2](2-values.md).
Even two successive margins with the same cut remain distinct.
For two consecutive items ending and starting on one row, take
one more break, immediately after the last token of the left item.
At this byte p include operation positions **through** p.
[Strokes](19-strokes.md) gives the tie rule, the independent
derivations and the account of the resulting ink.

At a line start a declaration is in scope if its last row is past and the row
of its closing brace has not passed. There is no break on the
row of the declaration before the semicolon that would admit
the declaration itself. For the extra break compare bytes instead.
The declaration ends at or before p and its scope ends strictly later.
The last active declaration of a name
wins. A close includes the operations at its brace and excludes
those just beyond it. Thus closes can be ordered even at one cut.

## A and C · Two questions about the same chain

For a named receipt, take the interval from installation to its
last use, including inspection. With no use, take installation
itself. For a saved argument, take the interval from evaluation
to completion of that call. Give the holder's interval to every
issue on its path. A formatting address can supply two paths.
Keep the identities of **all** operands, including two to one
call. At cut k the holder is due just when its first event is
strictly before k and its last event is at or after k. Remove
the restriction on a retired pointer, continuing to count the
other links. The [carrier argument](17-reborrows.md) exhausts
the possible holders. In particular a child continues to demand
a parent's loan without keeping the parent **name** in use.

Take the maximum last event separately for each issue. On a
tie at a call take its last contributing operand. Cap that
maximum at the retirement of this issue's base. This gives the
restriction end and its witness even if the interval contains no break.
Conversely at each break the resulting open issues must be
exactly the projection of the due holders. Check both the full
ordered lists and this projection. Just before a reservation
collect earlier receipts still to be used on that place and
require them to cover the earlier loans surviving to this
point, restricting the search to overlapping subjects. Every
such loan must end before activation. In [add](73/queues.rs),
the older reader of old can survive the call on new. In whole,
the reader of old requires the original loan of all of inbox.

A possible **additional** use asks a different question. In a
reverse scan keep the next incompatible operation at each place
for a shared and for an active mutable loan. A read, shared
borrow or reservation obstructs an active mutable loan. A move,
replacement, mutable borrow or activation obstructs both kinds.
The implicit read in an update comes first and cites the store.
At a whole include every child. At a child include only the
whole and that child. Query before adding the current borrow. The next conflicting
access cannot be to a different value installed later in that
slot, since removing the current value is itself a conflict.
For a direct owner include its lexical close. The close of a
pointer alone leaves its child usable.

Induct in issue order. Every parent precedes its child. The
first obstruction on a path is the earlier of the one at its
last link and the first on its parent's path. Compare closes
by brace position before the next event. Restrict the minimum
to the scope of each remaining receipt. A moved slot has no
reference left to extend. The prefix before a break now decides
loss or absence of loss independently of the answer proposed
for that break. Apply [16](16-exclusive.md#checking-an-answer-from-the-events)
to the actual slot, outstanding demands and suffix uses.

## C · Two dates for one issue

In [across](19/last_use.rs), q holds a borrow of what r
points to. At line 8 there ceases to be a place `*r` to
restrict. At line 9 q still writes to x. The question about
the place and the sentence about the borrow have different
subjects.

For issue i let U(i) be the last event demanding i by any of
the paths above. Let R(i) be the earlier of U(i) and retirement
of the base of i, taking an absent retirement as infinity.
These dates are **events**, ordered by evaluation. Printed row
numbers need not increase. The restriction, its effect on edit
answers and its closing mark use R. The sentence “this borrow
ends” on a line or a connecting stroke uses U. When R precedes U, record both in
the storage end. Charge the end of the restriction at the
intermediate pointer's closing dot. Do not draw a return to a
column after it has closed.

* The [source walk](../src/steps/values/carriers.rs) records
  the last demand before capping at retirement.
* The [instruction walk](../src/steps/replay/loans.rs) checks
  the actual kill against the complete borrow set. Independently
  take the latest use of any carrier with that compiler loan
  on its path, including operands in formatting storage. The
  path still records this supplier after the kill. Require a
  later instruction and recover its demanding event from the
  named receipt or last contributing argument there.
* The [page reader](../src/steps/audit/contract/basis/chains.rs)
  takes the end of the union of the holder intervals for U,
  and checks the retirement separately. Equality of the whole
  record is required even for an issue with no intervening line.

There is a second way to read the date at a break. Give a
waiting operand the completion of its call. Give a receipt its
last direct use, or installation if unused. Give it also the
dates of all the references subsequently supplied from it,
including by copy, move and reborrow. Take the maximum, D(h),
for each such holder h. No reference comes back from a call,
and a delivery into a name has an earlier supplier. Thus a
reverse traversal of installations suffices. This computation
uses neither loan ends nor the parent relation.

**Claim.** At any break where i restricts its base,

```text
U(i) = max { D(h) | h is a keeper of i at this break }.
```

Take a future demand for i. If its holder is already present,
its interval crosses the break. Otherwise follow the deliveries
back to the break. Each supplier passes on all the earlier
issues the delivery needs. There is no unaccounted reference
in flight at a break by [19](19-pointers.md). Thus one of the
present keepers reaches that demand. Conversely a later use
of a keeper or of any reference derived from it requires
every issue the keeper carries. In particular a reborrow, a
move into another name and the formatting of the reference
itself all continue that demand. A saved operand has just the
one continuation. This proves both inequalities.

The [comparison](../src/steps/audit/contract/loans.rs) requires
the equality separately for **every** open issue before taking
the last of several ends. It links the use, including the call
name for completion. Listing all pairs of columns is unnecessary.
One date per receipt or saved operand gives equal contributions
to every column that names it. Equal groups imply equal last
events. A larger group can have a later end. In `another` just
above line 18, the lines for p and r both name q. Each links
to line 20 via last. The line for x also names p and links to
line 21. Grouping by spelling would confuse separate calls
with the same name. Each comparison fits within the existing
visits to deliveries, carrier paths and keeper lists, with
ordered lookups by identity.

## B and F · What the sentences assert

Fix the answer for one break and one column. All edits below
are alternatives, one independent statement with a well-typed
operand of sufficient lifetime. In [either](19/one_statement.rs)
before line 47, either push in the comment works. Inserting
both, in the order shown, gives a later use of r across the
first push. The answer to the first question then changes.

An editable line has its own [vocabulary](../src/steps/words.rs)
`Line`. The checker rejects an event sentence at a break and a
line sentence on a dot. Every editable line carries [permissions](../src/steps/answer.rs) obtained
from the particular binding or field answer. Only this module can construct them.
In particular, neither the explanation of a loss nor the
description of a restriction takes a mutability flag to
authorize reassignment. The [check of assertions](../src/steps/audit/contract/statements.rs)
walks the breaks against **all** columns before excerpts. It
matches the line forms exhaustively and checks the permissions
against the independently derived answer at that exact break.
A genuine permission from another line is insufficient.

The [grammar](../src/steps/audit/speech.rs) consumes every
word of the delivered text against the resulting obligation.
It recognizes reassignment offers only at their position in
the sentence and requires presence exactly where offered.
[Captions](../src/steps/audit/captions.rs) bind these words to
the fact number, visible title and exact source ranges. The
table gives the predicates for each family of line phrases.
Names and types stand for their checked spellings. In each row
the assertion check and grammar apply in addition to the more
specific comparison named there.

| Phrase | What must be true | Where compared |
|---|---|---|
| “has no value yet” | Empty, visible and unreadable. This says nothing about the first assignment. | `Empty` against state and lookup |
| “holds”, “owns” | A visible readable ground value of the displayed type. “Owns” uses the destruction class. | `Full` and the heading's type |
| “has a value”, “has no value”, “moved on L…” beside a hidden name | Full, empty or moved at the stated event. A full slot can contain new contents. | `Shadow`, or `Borrowed` for a full slot with keepers |
| “here x means x₂” | The named later declaration wins lookup. No edit using x names the older slot. | `hidden_by` and the two linked declarations |
| “is an immutable reference”, “is a mutable reference”, “to …” | An available reference of that kind, with this local object, incoming referent or literal. | `Reference` and `MutableReference` against the [object table](../src/steps/audit/contract/basis/contents.rs) used for stores and calls |
| “you can read or write through r” | Both through answers are yes. | `MutableReference` |
| “moved on L…”, “so you can’t use …” | The last occupant moved. No read, exclusive borrow, move or through access works. | `Lost` and the move event |
| “moved”, “was reassigned”, “went out of scope”, “was updated”, “was read”, “was borrowed …”, “once … arguments were ready” causing loss | The first incompatible operation on the required chain, with its subject, kind and date. No use of this pointer works. | `Invalid`, [first conflict](../src/steps/audit/contract/basis/conflicts.rs) and [witness](../src/steps/audit/contract/loans.rs) |
| “borrowed … by”, “still borrowed … through”, “has reserved” | All the named holders and waiting calls, the right kind of issue and the right place. A shared child can require a mutable ancestor. | `Borrowed` and the receipt, operand and issue checks in `Loans::gaps` |
| “p.x was borrowed immutably …” in [a field print](60-print-fields.md) | The original loan concerns p. Its first obstruction takes the shared address of the named field. | `Invalid` checks the original owner and the selector from `SharedBorrow` separately. Both tokens of the conflicting access must be linked. |
| “You can’t use … as a whole”, “can still read”, “can also move”, “can assign to” | On a partial or blocked whole, each list enumerates the corresponding yes answers, in declaration order. Refill names only moved members. | `Record` against the parent and every child, including fields without columns |
| “has no value yet” or “moved” on the parent of an absent field | No child is installed or usable via this base. | `MissingRoot` against parent and child |
| A list of restrictions, possibly on r, `*r` and r.x at once | Every required issue on a comparable place, with the right subject, holders, kind and end. Only a restriction through r can leave a shallow assignment available. | `Record`, [field loans](../src/steps/audit/contract/loans/record.rs) and `through` |
| “this borrow ends”, “the last of these borrows ends” | One or several distinct issues respectively. The stated row contains the last demand for this group. | Both derivations of U above |
| “you can’t use … here” on the owner | An active exclusive issue on that slot prevents every use and assignment of the whole. | `Borrowed`, read, exclusive access, move and assignment |
| “until … begins”, “while it’s borrowed”, “only read … or borrow it immutably” | A reservation or shared restriction on the variable. Short shared access works. Exclusive access, moving and replacement fail. | `Borrowed` and the [phase table](16-exclusive.md#b--which-edits-work) |
| “can’t move … or read or write through”, “can read through … but …” | No move and no write through the pointer. The first forbids a through read, the second permits it. | `Borrowed` against `take` and both `through` answers |
| “until you assign it a new value”, “you can reassign” | `assign` is yes **here**. The assignment replaces the slot, even when access to the old value fails. | `Lost`, `Invalid` and `Borrowed`, plus `Reader::offer` |

At a lost value or invalid reference give the offer when
assignment works. Give it also on a visible pointer with a
restriction through it when assignment works. Omit both forms
for a parameter of type `&mut T`. Its incoming lifetime may
require much more than a fresh local. The omission leaves
the assignment question unchanged.

For example, try `r = &mut y;` just before `*q += 1;` in
[incoming and local](19/one_statement.rs). The value parameter
y lives long enough for the local r. In `incoming` it would
have to live for the caller's lifetime (E0597). Even in `local`,
`r = &mut 5;` fails here (E0716). The later use of q requires
the replacement to outlive the temporary. The same statement
works one line later. Each offer concerns the left side with
a suitable right side. Silence leaves that question open.

Likewise a heading gives the transfer mode
of the type. Whether an extra move *here* works depends on
the suffix too.

### Facts away from statement breaks

| Phrase family | What it asserts and where compared |
|---|---|
| Fact on an intervening stroke, including a release date, withdrawal of a value, or an unfinished operation | Each row of the [stroke table](19-strokes.md) gives the subject, the evidence and the comparison at the two measured ends of the stroke. A `Between` or `Departure` fact never carries `Permissions`. |
| Type, “can be moved”, “can be copied”, “isn’t mut”, scope and numbered names | A property of the declaration, type or lookup order. [Declarations](../src/steps/audit/contract.rs) check these against bindings and source, including the semicolon. |
| “You can’t move it out through r” | A non-Copy member of the record reached by r. A field behind a reference never grants a move. |
| “reading it makes a copy”, “can’t move the … out of `*r`” | The transfer mode of the pointee and the [rule for a direct read](18-dereference.md). This says nothing about calling a function that replaces the contents. |
| Entry, installation, move, copy, calculation, transfer across a block, result and return, “isn’t kept” | The named operation, receipt, consumer and type in the [contract](../src/steps/audit/contract.rs). “Point to the same value” at a copy means the same referent then. |
| “through …”, “what … points to”, “old value … dropped first” | Pointer and object, mode of access, saved input and preceding destruction, if any. See [indirect accesses](../src/steps/audit/contract/indirect.rs) and the object table. |
| Part of a construction, field number, variant, empty vector, finished result | The supplied operand, product and destination of the [checked construction](../src/steps/audit/contract/construction.rs). A type alone cannot establish the variant or emptiness. |
| Borrow, reborrow, weakening, reservation, allowed readers, activation, return and surviving borrow | Place and issue, effective argument, live predecessors, phase or particular release. [Loan checks](../src/steps/audit/contract/loans.rs) distinguish a closing pointer's storage from the surviving object. |
| “stay borrowed” at a closing pointer | Surviving places and holders after that close. Include its whole pointee even if a field loan survives too. See [send](73/remaining.rs). |
| “goes out of scope”, destruction and temporary | Lexical close, exit state and the actual named or temporary drop, checked by the contract. |
| Function name and “Not drawn” | The linked call or the [inventory and exclusion evidence](../src/steps/audit/listing.rs). |

There is **no** answer for preservation of a value since the
last named installation. A store through a second name can
replace it and a call with write access can leave the outcome
unknown. The former “still has its value” would require such
an answer. There is also no general answer for a particular
replacement expression, for a sequence of edits or for which
facts a student will infer. The [key](19-key.md) and the
English interpretation in the tables remain explicit premises.
A new line form forces a decision in the writer, grammar and
assertion check. No type system here detects a change of
English meaning made in concert in all three.

## D2, E and F · Refusing a consistent mistake

Equality is required before deriving the marks. Omitting even
an empty break changes the comparison. A false extra keeper can
leave every permission unchanged and still fail. A lost ancestor
can change the entire line, with the same error in the two
histories and both SVG panels, and still fail. See the
[paired changes](../src/steps/audit/tests/answers.rs).
The [page argument](delivery-proof.md) then checks coverage
and the unique reading of the actual marks. Agreement of these
finite checks is evidence for the implementation. The connection
of the premises to rustc, including the single-issue
[conflict argument](29-conflicts.md), remains a separate claim.
