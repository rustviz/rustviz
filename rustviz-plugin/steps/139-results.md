# 139 · Opening the result of a call

Compare [`by_reference` and `by_value`](139/from_calls.rs).
Both tests read the tag returned by `get`. On success one
pattern borrows a String and the other takes it. At the end
of the first `if let` Rust drops the temporary on both ways.
In the second, taking the only field leaves nothing to drop
on success. On failure no field requiring a drop is present
either. Can we leave the temporary out of the second drawing
without losing either the read or the transfer?

## Rule

Keep the pin, bounds and rules through [138](138-borrowed.md).
For a Rust **2024** decision inspecting a scalar or enum, if
at least one pattern binds a name, allow the following
additional subject. Use the result of a call or construction
in the existing language, with its own type, without a further
adjustment. It must be an owned value. The callee or
constructor is written as a path, a method name, a record
constructor or a unit constructor, possibly with grouping.
Keep all previous restrictions on the operation, its arguments,
the type, the test and the patterns.
Apply the earlier position restrictions within the expression
supplying a test. Keep [32](32-tested.md)
for calls tested just for the tag. This supersedes the
exclusion of `first` and `third` in [that example](32/binding_in_the_arm.rs).

When a binding receives a shared reference into the result,
require evidence that the result stays local. The [source
rule](../src/steps/written/branches.rs) accepts an ordinary
call which is not a promotable const function, or an operand
depending on a local or such a call. Follow dependencies
through arguments of path calls, fields of constructions,
tuples, field selection and block tails. For a method rely
only on the selected definition. This is a sufficient test.
It can decline a local result. In [`promoted`](139/from_constructors.rs)
the integer literal under `Some` gives no such evidence.
A mutable borrow in `literal` has the ordinary temporary.
The second reading still requires local storage in every case.

Charge the installation to a slot just as in [137](137-subjects.md).
Keep it in all the structural, path, lifetime and page bounds,
even when its column can be omitted. Count the opening and
the field accesses, the test and its visits in the same
bounds as for a named place. The enclosing source constructs still determine
where an edit is possible.

## A · One installation and two kinds of end

Reserve the result slot `u` on entering the decision. For a
conditional `let` also reserve the names in pattern order
before processing any argument. Reservation allocates a
place in the list of declarations. Its argument to name
resolution is the identity of a typed binding. Thus even a
shadowed name in an argument refers to the prior binding.
Neither a value nor a scope begins at reservation. In
[`inside`](139/from_constructors.rs) the column for `s`
precedes the one for `x`, yet `x` has already gone by the
time `s` receives its String.

On each visit evaluate the operands and the operation in
order. The result has just one destination, `u`. Immediately
install it there. Read the tag or copy the scalar from that
receipt. Apply the selected pattern of [113](113-variants.md)
with that same receipt at its root. Each binding pays for one
access to the whole or the selected path and one receipt.
These are the only possible consumers from `u`. This follows
by induction over the pattern, since binding a name introduces
a fresh destination and continuing into a subpattern keeps
the base. Further uses of a binding have its own receipt.
No expression can resolve to the private slot.

For the end of the value use the remaining paths of 113.
If nothing has been taken, an initialized whole with drop
glue owes a drop, including on an empty variant when Rust
drops the whole. Once Rust opens a value for partial moves,
test each still present component for a drop on its own
visit. Calls and constructions obey the same rule. The
constructor written by a student cannot rule out one of
the switch's successors. For instance `unit` has a visit
on which a String moves out of the subject `None::<String>`.
The drawing describes that alternative of the check.

For the end of *storage* keep the stack lemma of 137, with
one addition. At each retirement first pay exactly the drops
just computed for that receipt. On success of `if let` the
body and pattern have finished before this payment. On
failure the payment precedes the alternative even when
its text starts later. Both ends belong to the closing
brace of the first block. For `match` use the enclosing
temporary scope, including the earlier end at a block tail
in 2024. In `address` the write of `to` has already taken
place when the remaining String goes at the semicolon.
In `together` the two matches supply a single call. After
it the second result leaves before the first. The four
visits owe, respectively, drops of both, the first, the
second and neither. No property of a drop block's number
of predecessors can establish this order.

## B and C · Whose permission changes?

An owned subject of this class carries no reference to
an editable variable. It can **supply** a loan. As for
any other receipt, the loan needs the selected place while
the recipient or a continuation requires it. Another part
of the same result may have moved in the meantime. At a
gap check the installed receipt against the last change
before the cut, allowing a partial state with that receipt.
Check the exact issuing access, after installation and
before the cut. It is a direct borrow here, a projection
through a pointer in 137.

The only fresh root is `u`. Account for all obligations on
it in the separate part of the gap of 137. An inserted
statement can name none of its spellings. All accesses to
it for dispatch and installation of the pattern are over
before the first insertion in the body. No borrow of a
named place can be kept alive by the contents of `u`.
Uses through the new names and loans into the subject
retain the ordinary rules, including last uses. Projection
to the names available at an insertion therefore preserves
all the earlier answers and their reasons. See also the
separate [compiler experiments](139-probes.md) on identifying
the issuing operand in a refusal.

## D · Recovering an opened value

In [the instructions](../src/steps/lowered/subjects.rs)
collect the bases of copies, moves and borrows into user
locals over *all* normal blocks. Look for a private local
at the place mention of a switch. A non-reference of this
kind is opened if it belongs to that set. Necessity follows
from the first binding on any binding arm. For sufficiency
require the local declaration and mention to have the
same extent, the local to have its own storage, and the
switch to inspect this very local. The operand reading,
the pattern correspondence and the accounting for every
use are still due. Thus an unrelated copy cannot itself
justify an opening.

Require one storage start, a single endpoint over all
storage deaths and a unique test. On each normal route
require in order a start, initialization of that local by
an assignment or returning call, the test, then a death,
or none of them. Check the whole sequence across blocks.
In particular a local live while an argument is computed
is still empty. An argument's close cannot count as the
end of the result. Replay assigns the slot from the decision
and local and checks its uses, changes, field balances,
loans and destruction by the ordinary rules. Compare the
result to the typed trace on each visit.

In checking frames independently, when several extents
end at the same byte, an outer retirement **or its drop**
is already beyond the end of the inner one. Stop before
either. The independent reader checks which receipt survives,
the ordered paths of a partial drop and the positions of
each close. A test death in one arm cannot pay for a
missing death on another visit. The [tests](tested.rs)
exercise both the shared date and the later common end.

## E · Which results get columns?

Take the union, over visits, of slots with a drop at exit.
In this class the criterion of B and C rules out a private
slot as the sole keeper at an insertion. Require that no
omitted slot occurs as a named keeper there, including
keepers required by a lifetime. Decide the projection for
all visits together, before assigning tracks.

* If there is such a drop, retain the column on every visit
  of the test. Give it the last name of the call or constructor
  with its argument list abbreviated. Link to the final token
  of this occurrence. Distinguish repeated spellings in source
  order. Keep the supply to storage, the test, each transfer
  with its field, and each end. Use a separate upper fork
  and two local closes for `if let`, a common end after the
  join for `match`. At that end, `may` for a remaining field
  quantifies over the visits of the end.
* Otherwise give the call sign or construction diamond the
  inspection as well. Link both the producer and the result.
  The only intervening operation is installation of this same
  value. Each binding gets a dot which states the transfer
  and identifies the particular result and the receiver.
  Put any intermediate balance of fields on that dot too.
  In `both` the first move still leaves one String at this
  point, although the second leaves none. No shaft or end
  for the omitted value is due. All arrows from named
  arguments and all demands and releases on written places
  remain due.

This exhausts the [possible uses](../src/steps/page/branch/table/subjects.rs)
of a hidden result by A. The rule for a hidden address is
still the one in 138. A source place can be followed through
that address. An owned call result has no such source place.

## F · Inverse

Start independently with the destruction account, including
partial drops. This recovers exactly the result columns due,
even if the first visit needs no drop. Check headings and
their ranks from source. For a missing column follow the
operand of the test to the installed value and recover its
producer and final token. At a transfer require [an immediate
write](../src/steps/audit/contract/basis.rs) of the read or
borrow at the same date, its receiver, the base and both
source occurrences. Reconstruct the field balance for
that contact. Require the exact sign or column payments
and track order, including the split and join, under the
existing checks for the rest of the page. Two identical
calls are distinct even when their final tokens have the
same spelling. This determines every visible operation.
The installation and close when omitted are recovered
using the checked source and A.

The [installed reader](../../rustviz-lib/tests/common/page/dates/results.rs)
also parses the source and follows the code links. It
distinguishes a local from a unit constructor by the
binding in the code, locates the receiver on the leg
where it is introduced and checks the supplying column
or the unique result sign. For a column require receipt
before inspection, a drop, and the separate exits or
common end at the prescribed side of the join. For an
omitted column require the receiver dots on their own
visits, retaining any loan they introduce. These are
further checks on the finished page. The argument for the
entire field account uses the third reading above.
