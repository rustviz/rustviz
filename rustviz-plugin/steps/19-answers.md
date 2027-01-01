# Which answers come from the two readings?

In [before](17/obstacles.rs), q comes from r and r from x.
The read of x on line 6 prevents another use of **both**
pointers. Accounting for the invalidations of the loan on x
can establish the first obstruction to that loan. To answer
for q one still has to find every loan q needs.

## The boundary

Consider a complete function selected for drawing through
[19](19-pointers.md). The artist has the proposed history.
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
the busiest row. The page reader ignores the source walk's set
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
| Every break with its first and last row, cut and active slots | Whole-body token stream, complete item extents and operation positions |
| State at exit, reference suppliers, loans and their parents | [Installations and uses](../src/steps/audit/contract/basis/chains.rs) |
| First loss and the affected link of every reference, including absence | [Next incompatible access](../src/steps/audit/contract/basis/conflicts.rs) |
| Waiting operands, each loan end and its witness | The intervals of all holders on all paths from suppliers |
| Contents and grants of write access at calls | [Objects and versions](../src/steps/audit/contract/basis/contents.rs) |
| Readers at a reservation and all answers at a break | [Permissions](../src/steps/audit/contract/basis/permissions.rs), including state, lookup, exact keepers, loss, read, exclusive borrow, move, assignment and both accesses through a mutable reference |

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
A declaration is in scope if its last row is past and the row
of its closing brace has not passed. There is no break on the
row of the declaration before the semicolon that would admit
the declaration itself. The last active declaration of a name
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
end and its witness even if the interval contains no break.
Conversely at each break the resulting open issues must be
exactly the projection of the due holders. Check both the full
ordered lists and this projection. Just before a reservation
collect earlier receipts still to be used on that place and
require them to cover the earlier loans surviving to this
point. Every such loan must end before activation.

A possible **additional** use asks a different question. In a
reverse scan keep the next incompatible operation at each base
for a shared and for an active mutable loan. A read, shared
borrow or reservation obstructs an active mutable loan. A move,
replacement, mutable borrow or activation obstructs both kinds.
The implicit read in an update comes first and cites the store.
Query before adding the current borrow. The next conflicting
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
