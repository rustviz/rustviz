# 61 · What is left after a move?

In [letters](61/letters.rs), stop before `let q = r`. The value
from `p.note` is in `n`. The whole cannot be borrowed. Reading
`p.name` and putting a new note in place both work. Taking the
name or replacing `p` would cut off the borrow still required
by `r`. Stop again below the copy. Both edits now work. The two
strokes for `p` can be identical. Their explanations cannot.

## A place in the fragment

Keep the restriction to ordinary paths to return. Keep the
[whole types](13-wholes.md), in particular no user destructor
or contained references. Use the immediate named field of an
owned local struct, as for [printing](60-print-fields.md).
Admit it also as a by-value operand or the object of an explicit
shared borrow. No intermediate adjustment or dereference. The
resulting value or reference follows the preceding rules for its
type. In particular a `Copy` field may come from a non-`Copy`
owner. A root assignment can replace a partial value. Direct
field assignment is an **edit question** here.

Keep the binding number for scope, shadowing and order of close.
For an immediate descendant add a declaration index. Two paths
overlap exactly if the bindings agree and either one is the
root or the indices agree. Resolve by definition. A use also
has two source tokens, which may be on different lines. Keep
both even when another field has the same type, the same name
is shadowed, or the same owner supplies two arguments.

Enumerate children from the declaration. A field never named
can still accept an edit, outlast a sibling, and need destruction.
A private field still counts for destruction. Where its name is
inaccessible no proposal to use that name succeeds. Keep tuple and packed
records in the preceding whole lesson. In the latter, an
address of even an initialized field may be unaligned.

Charge the grid of answers for every declared child, even one
without a line in the picture. Before enumerating them, allow
4,096 units per binding. Charge the UTF-8 lengths of the resolved
owner and field names plus 16 for each pair. This bounds the
repetition in explanations too. Check both counts independently.

An absent compiler move path says only that the analysis did not
need a separate bit for that field.

## A · Accounts of what is still there

For each binding distinguish an absent root from an installed root
with some or all of its children gone. A root receipt identifies the
installation. A field receipt also identifies its position. A place
is present when neither it nor any ancestor is missing. A present
place is full when no descendant is missing. Keep one cause for
each minimal hole. A use by value consumes the receipt of a full
place. For a move, remove just this subtree. A copy or an address
keeps it. Computing the other arguments does not change which
receipt was taken. A fresh installation fills the subtree, after
the right side, after any destruction, and before the next read.
A mutable call may of course change the contents. An installation
alone is no evidence that a particular String stayed unchanged.

The proof by induction uses this invariant on entry, exit and at
each transfer. A whole move makes all children absent with one
cause. Moving all the children separately leaves the root present.
They share no live contents with the original. At replacement
or close, enumerate the remaining children needing destruction in
declaration order. A wholly missing value owes none. Omit a
triangle exactly when that list is empty.

Follow the actual move of a projected operand in the instruction
account. Check the position, field type and mode at the source,
before any temporary. Follow the destination of that operand to
its consumer. Check each materialized move path at each cut
against rustc's initialization analyses, **including the root's
own bit**. A missing child must have its own tracked path. For
a field without such a path the bit at the root suffices, since
no admitted instruction can remove just that field unobserved.
For a borrow check the projection in the actual borrow set too.

A possible whole Drop of the checking instructions may become no
Drop, a whole Drop, or several projected Drops after elaboration.
Retain its identity across that change. A surviving whole accounts
for the type's ordered glue, a surviving projection only for the
child it names. Demand exact equality to the ordered list above.
One whole listing still accounts for just one occasion. The
clearing of checking bits at a scheduled destruction is independent
of whether there is anything to destroy.

In [label](61/records.rs) the move of a non-`Copy` tag breaks
the root and changes no destructor. On the pinned compiler
`ElaborateDrops` itself gathers paths only for types needing
destruction. A surviving whole `Drop` here still means `first`,
`second`, `spare`. Replacing the tag move by a move of `first`
precludes that very same instruction. Comparing the two ordered
lists after interpreting the whole instruction handles both
without inferring fullness from glue.

## B · An edit at a place

Retain the [cuts and scope of a binding](19-answers.md). Require
visibility of both names. For each place ask about a fresh
statement with the **same continuation**, one edit at a time.
A short borrow needs a full place. An exclusive one also needs
writability. Test all overlapping loans, with the distinction
between reservation and activation. Reading by value on `Copy`
is a shared read. Direct assignment needs writability and present
proper ancestors, plus the usual first initialization rule at
the root. It conflicts with every overlapping loan. No source
reference lives inside the value being replaced.

For a move require fullness and no overlapping loan, then send
the new hole forward. A read, a take or an address overlapping
it is an obstruction. An assignment strictly below it would need
a missing ancestor. A disjoint access preserves it. Installation
at or above the hole repairs it only after the inputs. A close
or destruction by itself requires no read. Thus the first
obstruction suffices. Until then only the new missing subtree
and the drops due for it can differ. If a new move creates a
first rustc path for an otherwise untracked field, overlapping
access is still exactly the same prefix test.

## C · Does this reference still work?

A reference keeps an issue, with one date of last demand and
one of release as in [19](19-answers.md). An issue restricts a
place. Preserve the issue's identity when collecting demands on
a parent. Several receipts can keep one issue. A single receipt
does not require two separate loans because it restricts both
the selected path and the whole.

The added use of an old reference needs a path to each original
issue. At every link take the first incompatible overlapping
access. A sibling is disjoint from a shared loan of `p.name`.
Taking `p` or `p.name` stops its extension immediately. A refill
cannot repair the lost grant. Even a copy of `p.age` can stop
another use of an expired mutable reference to the whole. Follow
rustc's actual regions and invalidations for these links. Check
the same decisions from the operations alone at publication.
The earlier argument about the final demand of a keeper applies
because no field holds a reference.

## D · Who is the sentence about?

Recount the fields from the declaration before accepting the
program as the basis of the check. Recover each written selector,
its binding, type, position and use from the typed body. Derive
the ledger from the operations. Neither reading supplies a list
of siblings, a permission, a reason for loss or a choice of lines
to the page checker. Retain all the earlier questions about the
caller, evaluation order and each consumer.

| Words | Obligation |
|---|---|
| `p.name` on a transfer | Source and destination, mode and receipt at this actual transfer. Link both name tokens and the consumer. |
| “remains” at the dot | That receipt still occupies that field immediately after this event. |
| “as a whole” and the missing name | This break has this partial root and the cited transfer made this hole. |
| “can still read” | This place's own positive shared answer here, including visibility. |
| “can move” or “can assign” | This place's own take or assignment answer at the same break. A binding's `mut` is insufficient. |
| `p.name` in an end or loss | The dated issue on that field, or the first actual obstruction on the affected chain, as appropriate. |
| A list beside a triangle | Exactly the surviving obligations here, in order and with their own receipts. |

## E and F · When to open the group

Decide **once for the scope**. Ask at every genuine break whether
any immediate field's two short borrow answers differ from those
of the whole. Also ask after each transfer whether any child is
still there while the root is incomplete. If either test holds
show the root and every field selected in the program, in
declaration order. Construction labels do not select a field.
Even a child nobody selects can make the second test true. With
no second line the full field label belongs at its mark.

The break test justifies sharing one stroke. It gives no
permission to move one field from the copyability of another.
The event test makes the distinction visible even on a single
source row. Name what remains at the transfer dot. The whole
stays a separate question throughout. At each close a single
triangle stands for the nonempty ordered list. Give distinct
occasions distinct heights in execution order. Read the actual
headings, tracks, sentences and links back with those obligations.

## A print can hold one field across a call

In [waiting](61/evaluating.rs), stop above `let n = p.name`.
Putting `&mut p.name` here works. Both `&mut p` and `&mut p.age`
would break the print. Below the move the address of `p.age`
still belongs to the print. The completion of `size` cannot pay
for its end.

This also explains the restriction to final addresses in
[60](60-print-fields.md). That restriction can now go for any
field which has its own answers. The prefix through the last
scalar producer is a sequence of ordinary operations. Date a
named address there at the operand. In the suffix the join test
can date a run of consecutive addresses at completion. In either
part, preserve the two tokens, projection, temporary and position
in the tuple. A live input at an insertion point must come from
the prefix, with that very issue in the carrier chain of the
format operation. Its effect on the edit is exactly the one in B.
An intervening computation, close, break or earlier end forbids
joining an issue and a release as one mark. Check the two marks
and the interval in that case. An aligned print of a packed
field still requires the final run, where no such interval is
offered.

The call returns once. Its last direct argument can carry its
own end, yet the earlier address has a separate completion dot.
The rule for ink between the two heights must be insensitive to
the order of simultaneous releases in the accounts. Retain all
changes until placement. A sweep counts open intervals in height
order. The other reader intersects the occupied intervals and
individual loan spans measured at the marks. Both must give the
same answer on every resulting piece of every stroke.

## Two routes to the same call

In `pointer` in [the same file](61/evaluating.rs), the address
taken by `println!` is of `r`. The print also needs the older
borrow of `p.name`. The issue on `r` can fit with its return
on one arrow. The issue on `p.name` began at `let r = &p.name`.
For this second end require the address of a pointer slot at the
actual operand, its current receipt, and the original issue on
the path of the pointer in that receipt. This path is reconstructed
from the assignments. A rule testing only which field is released
at return would conflate these cases.

In `both_paths` the print takes a fresh address of `p.name` too.
The fresh address and the earlier issue are separate, even when
their last user is the same. Conversely the two pointer arguments
in `through_copy` carry the same earlier issue. The end has to link
both operands. Counting distinct issues and counting uses are
different obligations.

## When the type is inferred later

In [later](61/records.rs), before `p = other`, both a field read
and an assignment to a field fail. The assignment to the whole
has yet to happen. Rustc can reject an edit naming `p.y` even
earlier. At that selection the type of `p` is still unknown.
In `typed` the type is known and the missing initialization
prevents the read. The assertion in B is about acceptance of
one edit. A failed field read need not produce a borrow error.
The tests check both rejection sites in both programs.
