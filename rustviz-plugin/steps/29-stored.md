# Assigning the result of a choice

Two programs can differ by just a `let` and have different orders
of transfer. In [direct](29/first_store.rs) each arm of the `if`
initializes `s`. In `later` both arms fill one temporary. The
assignment writes `s` **after** the arms meet. This holds even
though `s` is empty. In [close](29/close_a_local.rs), try the
first arm. First `t` gives up its String. Next the local `b` is
dropped. Then the old String in `s` is dropped. Only now does the
new String reach `s`. On the other arm `s` gives its String up
and gets it back.

## Rule

Extend [27](27-suppliers.md) at statement and unit tail positions.
For a simple assignment to a name, the entire right hand side may
be a non-unit `if`, `if let` or `match` returning a ground value.
It starts a result position as in [23](23-results.md). In
particular a plain block inside an arm can contain statements of
the enlarged class and end in another choice. Count the paths of
the right hand side once, using the same addition, multiplication
and limits. The left side contributes no choice. Neither compound
assignment nor a choice under an operand acquires this rule.
[28](28-fresh.md) is a separate class.

## A · Ordinary ways

Fix an assignment occurrence and a word reaching it. Until the
evaluation of the right hand side has completed, the left name
has exactly the history its uses **in** that expression give it.
It can be moved, refilled, even assigned by an inner choice.
There is no evaluation of the simple place which could change it.
Give every arm the same new result place. A terminal supplier
records a `Save` of its value there as in 23, with its own
leaf and the extent of the **outer** choice of this assignment.
An inner assignment has its own place. A nested tail choice
inherits the one already given to it.

Return from that terminal to the assignment. By induction the
only steps on this unwind of the syntax are block exits and joins.
Every arm has a supplier and every call under consideration
returns normally. The saved result has no source-level name.
There is exactly one such waiting value until the assignment
consumes it. Its type contains no reference in this lesson.
On this word, drop an old occupant requiring drop if and only if
there is one, then write the saved value. This gives a fresh
receipt even in `s = if c { s } else { s };`. The same argument
applies to the next statement with that receipt in the store.

**Why does the compiler put the transfer there?** Contrast the
two [first receipts](29/first_receipt.rs). In `binding` the
destination passed into the selected arm is the local for `s`.
In `assignment` the destination must be writable even if `s`
still holds its old value. The pin makes the same provision for
`let s;` and for a parameter.

Here are the compiler premises, all in
`rustc_mir_build/src/builder` on the edition 2024 path.
`expr/stmt.rs` lowers `Assign` by `as_local_rvalue` on the right,
then `as_place` on the left. In `expr/as_rvalue.rs` a choice
requires an operand. It has neither the form of a place nor of
an immediate. By `expr/as_operand.rs` the operand is a move out
of a fresh temporary, including for a Copy type. The builder
lowers the choice *into* that temporary. The delivery lemma of
23 therefore applies with that one substitution. In particular
the selected arm writes the temporary before closing the blocks
around its tail. No other arm on this walk writes it. A second assignment
that makes its own choice in an earlier statement gets a different
temporary. A parenthesis adds no place.

After the common continuation, evaluating a local as a place
adds no action. For a type needing drop,
`scope.rs::build_drop_and_replace` uses the span of the left
place for the replacing drop and the assignment. Its second
assignment is in cleanup. For other types the builder emits one
ordinary assignment at the span of the whole assignment. In
either case the operand is the move just described. Its use
finishes the temporary. A drop of the old occupant cannot reach
the saved value, whose address is unavailable. When drops are
elaborated it is the initialization of the **named local** on
this visit that decides whether the replacing drop happens.
The selection of the supplier of the other value has no part
in that test. Apply the destruction argument of 21 with the old
receipt, then advance the named local to its new receipt. Never
count the cleanup assignment as a second installation.

**Independent check.** The [outline](../src/steps/replay/outline.rs)
enumerates the assignments entered on the compiler walk. Recognize
a selected right hand choice by its HIR identity. Recover the
terminal expression by descent on the selected arms. Find the
unique ordinary instruction writing this resolved local at the
appropriate span above. Read backwards through its move to a
non-return, unnamed local of the same type. Index these obligations
by the actual local. Equal spelling or a common date on the page
is no reason to identify two obligations.

[Replay](../src/steps/replay/mod.rs) is forward. Require a write
into that local inside the selected turn. Check the source of
its operand against the selected leaf as in 23, and charge the
write as a `Save`, recording its event index in the temporary.
A move out must deliver that very index. Require the turn already
closed, the expected left token, the installing instruction's
location and the next named write in order. Neither a second
pending installation nor a remaining obligation is allowed.
One pending installation suffices by the unwind argument above.
A computed operand retains its complete expression. A call
returning into this place pays at the call. A copied source can
be read again even though the saved **operand** is moved in MIR.
Compare each visit, including the supplying leaf, turns and both
transfers, with the source history.

## B and C · Breaks and loans

A break inside a supplying arm is before the expression
providing the value **finishes**. A block in a later argument
can already follow a move in an earlier one, as in
[wait](29/after_s_moves.rs). There is no break after the
non-unit tail of the arm.
A break after the assignment is after the common write, including
in a unit tail with the optional semicolon of 21. Thus no edit
can name or interrupt the waiting result. A break before the
right hand side must still account for any later use of the old
receipt **in** that expression. A write after the join kills the
old demand on every way. Do not propagate a use of the new value
back through that write.

More formally, the transfer at `Save` has empty domain on named
places. Project it away for initialization and demand. Keep every
contributing read, move, issue and call at its old position.
The common installation is one unconditional write to the same
name on each incoming word. The replacement drop, if retained,
belongs to the old receipt on that word only. On the analysis
graph the replacing drop is already a write for loans, irrespective
of its later retention. The checks of 27 still include that point.
The assignment does not change which reference aliases a particular
issue. In [finish](29/after_show.rs), `r` loses its use at `show`
or at the entrance to the other arm. The old owner can be replaced
or moved after that end. An edit adding a use has to pass the same
conflict checks as before.

The break brackets and the census of 24-reading apply unchanged.
In particular, a write in the first arm to the temporary does not
license any right on the destination. The proof checks the
initializations and moves for the named slot against their actual
instruction points. No break on this route can have a lower bound
at `Save` and a permitted position before its installation. A
statement nested in an arm can create a waiting result, but then
its own installation is over by its next break.

## D1 and E · Two moments, sometimes one column

Fix the following public questions for one occurrence. What
does each arm supply, and when? Which drops come between supply
and installation? Does the assignment replace a value needing
drop, and what does the name have after the assignment? Charge
one delivery to each terminal and one common installation. On
each visiting word the incoming delivery follows its operand.
On the way back towards the root it precedes every close of an
enclosing tail block. The installation follows all those closes
and the lower ring. The result has no intervening use, permission
or destruction of its own. A [local pointer](116-waiting.md) can
leave storage during that interval. Its retirement belongs to a
different place.

For a transfer into a waiting column the incoming dot and
the arrow share the date of the supplying operation. Keep
the private `Save` as a receipt for the later installation.
In [replace](114/saved_number.rs), `*r` supplies a number.
The loan of n ends just after this read. Dating the arrow
at the load but its tip at the save would put a loan end
between the two ends of one arrow. In `either` the date
comes from the selected load on each visit.

The [page check](../src/steps/audit/contract.rs) uses this
rule for transfers from reads, loads, borrows and calls.
A finished construction already has a check that its
diamond and receipt share one track. A literal or calculation
with no incoming arrow has only the result dot to date. The
[order test](../src/steps/audit/tests/calls.rs) requires the
two ends of the transfer to agree and leaves a separate date
for assignment. The release still has its own track.

The [drawing](../src/steps/page/branch.rs) can put the waiting
result in the named column exactly when the name is empty
throughout evaluation of the choice on **all** visiting words.
On one word look back from the supply. Collect the writes
to this place inside the choice and find the last action
changing the occupant before entry. There is one, at least
the parameter or declaration. An installation or parameter
witnesses occupancy at entry. An empty declaration or a move
rules it out. A write inside the expression witnesses occupancy
during evaluation even if a move follows it. These cases
exhaust the changes. In particular the left place is in
scope throughout and cannot itself be going out of scope.
Nothing changes it after supply before the replacement under
consideration. Take the disjunction over the words.
Thus [a move before the assignment](29/vacant_again.rs)
can free the column. Even an installation in just one arm can
make it necessary to use two.

In either layout a thin grey stroke goes from the supply to
the installation. It has no statement insertion along it. Link
the supplying name, call or scalar expression to the keyword of
this choice. Mark its transfer as in 23. Use one dot for the
result of a calculation or a literal. An incoming move applies
to the source name, even when that very name is to be refilled.
The last dot on the grey stroke links the left name and the
keyword. Its date is the last line of the choice. The distinct
tracks of 21 preserve the order even on one line.

* On a shared column the initial stroke is that of an existing
  empty name. Use both rings. Start the grey part on each leg,
  continue it through the lower ring and change to the new
  occupant at the common dot. There is no arrow to the same
  point.
* Otherwise the new column starts with the supplier dots.
  Apply the new-column rule of 23, with only the lower ring,
  through exactly the tail choices passing this result back.
  An inner assignment completed inside an arm gets no split
  of its result column at an enclosing choice. As in
  [34](34-joins.md) a result column can show the only join.
  Order the extra columns by expression starts after
  the named columns. The [heading](29-receipts.md) links
  the destination to the choice and explains why they need
  distinct columns. At the common installation close this
  stroke and transfer to the name with the usual move or copy
  sign. The name's own old stroke, even a stroke showing a
  possible loss, has continued up to that dot.

For either layout use the support of visits to the installation
and the subset with an old drop as in 21. A proper nonempty subset
requires a hollow triangle. This is about the value **before**
installation. Every visiting word gives a new receipt to the name.
The word “still” on a hollow triangle requires an earlier
occupant on every such word.
[Compare the two arms](29/may_have_one.rs) of the preceding
choice. This distinction depends on the earlier visits even if
the second choice and its entire continuation look the same.

The factoring invariant of 23 now carries the common waiting
place out of the child descriptions and up to the installation.
Inside a word even a deeply nested assignment finishes before
another operand can start waiting. Across words there is one
supplier per selected arm and exactly one continuation for this
occurrence. The support sets therefore partition and rejoin as
before. No extra width beyond the ordinary recurrence per column
is needed. A waiting place has neither a declaration sign
requiring a code name nor an exit track of its own.

## D2 and F · Follow the grey stroke

Start with the [consumer](../src/steps/audit/contract/results.rs)
in each checked visit. Verify the assignment, its incoming
result, the selected arm interval and the keyword recovered from
the code. Scan **forward** for occupancy. Count a parameter or
write before this expression as occupied and cancel it at a
move before this expression. Retain every inner write. This
computes both parts of the disjunction by the last-change
argument. Require identical type and name
across the visits. An incoming change to a named column must
find it empty. A separate column must have no earlier change.
Check one supply, the conservation of every incoming operand,
and one use at the correct write, separated only by drops.
Recover the old receipt independently of this pairing.

The [family](../src/steps/audit/marks/branch/family.rs) groups
these obligations before the page is read. It requires the
appropriate full or lower ring, the actual changes and the
precise support of every incoming transfer and replacement.
Read the stroke, its colour, the dots, the headings, the arrow
endpoints and the words with their source selections. Apply the
order and projection checks of 21–24 to the physical tracks,
including the ordering of each lower ring against installation.
An outgoing result dot is paid by that transfer. It cannot stand
for a variable leaving scope.

For the inverse, first read the fork tree as in 21. On a selected
leg start at the dot whose sentence supplies this choice.
Follow its grey stroke through each join, taking the same leg
in the other columns to read any intervening closes. The common
installation either changes the same column to the new value or
has the unique arrow out to that name. A bare control fork has
no such dot or installation. An ordinary let starts with the
colour of the new name and already owns its value before the
arm closes. The two [orders](29/first_receipt.rs) can therefore
be read back even though neither allows a statement between
the two events. The old-drop triangle and the ordinary leg
selection supply the remaining support information.

The statements inherit the pin, single-edit and readability
premises of the earlier steps. [Visit tests](stored.rs),
[page tests](page.rs) and independent alterations in
[replay](../src/steps/replay/tests.rs) and the
[page reader](../src/steps/audit/tests.rs) exercise those
obligations. They cannot establish the universal claim or
settle how readily a student will distinguish the two orders.
