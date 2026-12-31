# One destination, several suppliers

In [choose](23/choose_one.rs), point at the first arrow into `z`.
It comes from `x`. Follow the other leg. That arrow comes from `y`.
Below the ring both ways allow a read of `z`. Neither `x` nor `y`
can be read there. Yet exactly one of those two Strings still has
to be dropped at the end.

## Rule

Keep [21](21-if.md) and [22](22-match.md), with the same budgets,
names and ground types. Add **result positions**. Start one at
the initializer of a simple let, the implicit result of a non-unit
function or the operand of its final `return e;`. In a result
position allow a non-unit `if` with both arms, or a non-unit `match`
with the patterns of 22. Each arm supplies the same type. Pass the
position through plain block tails and the arms themselves. A
statement within such a block has the ordinary statement rule,
so it may in turn contain an initializer. A terminal supplier is a
name, scalar literal, calculation or returning call allowed by 21.

A test, argument, assignment source or input to a calculation is
still straight throughout. A choice of unit used to initialize a
variable stays outside too. Its right leg could have no written
supplier. Unit choices in statement and implicit unit tail position
keep their previous rule. Decide all this while [counting the
ways](../src/steps/written/branches.rs), before interpreting a
single visit.

## A · Delivery precedes the end of the arm

Use the premises of 21, in particular the compiler pin, edition
2024 and the convention of ordinary completion. Distinguish a
destination, the installation it receives on this visit, and the
point at which its name comes into scope. The distinction matters
even without references.

**Delivery lemma.** A visit to a result choice carries a unique
destination down to one terminal supplier. It delivers once, after
evaluating that supplier, before closing any blocks traversed by
following tails from the choice to that supplier. Its new binding,
if any, becomes selectable only after the entire let.

For source, index the induction by the destination. The function
starts with the caller. A let introduces its own slot, inactive
throughout its initializer. On a block evaluate its statements
in order, then pass the destination unchanged to the tail. A new
let in such a statement starts a separate induction. Induct on the
selected child of an `if` or `match` with the original destination.
Each choice takes one child. Every traversed block has a tail
because its result type is inhabited and non-unit and there is no
intervening jump. At a terminal use [the straight evaluation](2-values.md).
This includes any closes *within an operand* of the terminal.
[Deliver](../src/steps/values.rs) by a write to the inactive slot
or an event giving the result to the caller. Both consume that exact
input. A fresh slot cannot need a replacement drop. Pop blocks in
the reverse order of descent. An active local supplied by the
terminal can already be moved when its own block ends.

For the other direction use the destination-passing cases in
`rustc_mir_build/src/builder/expr/into.rs`, the ordinary let and
block cases in `builder/block.rs` and the direct return place. On
this pin a simple initializing binding is available to the builder
before its initializer runs. The place for the result of the
expression is passed into every arm. An ordinary call to that
destination supplies it on its successful return edge. This edge
can lead straight to the join or to an arm exit with drops. An
inspection of a completed let can follow the join. The schedule
of local scope exits follows [8](8-scopes.md). The pin's choice of
these lowering forms is a compiler premise.

Check the consequences independently. The [outline](../src/steps/replay/outline.rs)
uses the compiler's choice word to descend the actual HIR blocks
and selected bodies. Queue one expected store for each entered
initializer and one return when due. Its boundary follows the last
selected expression, including through nested choices. Independently,
[replay](../src/steps/replay/mod.rs) follows the actual MIR operands.
Require the right destination in order and a single consumer of
each supplying input. Match the selected expression against the
source of the operand. For an immediate use the compiler's constant
span, for a name or call its actual token or path, and for a
calculation the checked computation site. Keep the supplier site
`arm_value` on the installation or return in **both** derivations.
This is necessary even where the two possible literals share a row
and the same let token. The site identifies the supplying expression.
The operand identity and receipt number remain local to the visit.
Compare events, their order in the selected turns and the complete
scope and gap lists as before.

The [initialization inventory](../src/steps/replay/places.rs)
has one static index for each installing instruction. Every ordinary
arrival spends just its own installation. Thus after the choice the
union can have several indices for one let. There is still only one
occupant on a given visit. Subsequent replacement or consumption
uses that receipt. The [drop argument](21-if.md) is unchanged.
In [keep](23/arm_ends.rs) the new occupant is already installed when
`local` drops. In [later](23/afterwards.rs) a second choice can take
it, so the old value drops at the next store on just one of those
two continuations.

## B and C · Insertion and demand

No final insertion follows a non-unit tail inside its block.
All gaps inside the initializer are before the corresponding
terminal delivery or in earlier statements of its evaluation.
At those gaps the new slot is absent from the list of active
bindings. A break after the let includes its slot on every entering
word and follows every nested join and destruction. In
[inside](23/smaller_choice.rs) there is a break that admits `w`
while `z` is still being initialized. The two scopes give these
answers even though both names are printed in column headings.

Apply the location and join lemmas of 21 separately at these
frontiers. Every read of the new slot after the join requires
the installation arriving along that word. A later use of a
non-Copy input in even one arm prevents taking it before the
choice. Quantification over the entering prefixes and continuing
suffixes, and the four answers, are unchanged. In particular
`take(z)` prevents a second take just before that call, although
a short shared borrow succeeds. No part of this case uses the
unit redirection convention on a non-unit value. No reference or
hidden borrow has been added, so the empty loan proof still applies.

## D and E · Exactly the marks owed

An incoming transfer is owed on each way supplying a new binding
or the caller. The supplying name or call has its own link. A
literal or calculation in an arm has its own occurrence even
when the receiving name is common. Link its terminal expression,
also the binding for a let. The same name written in two arms has
two separate transfer obligations. There is no additional transfer
from a fictitious common value at the join.

For [factoring](../src/steps/page/branch.rs), extend the cursor
invariant in 21 by a pending destination, the same for the whole
group. The delivery lemma consumes that destination in every child.
Thus no different unpaid transfers meet when the cursors resume.
A destination inside one arm finishes within that arm unless it
is the inherited destination itself. For that destination put its
initial dot on each selected leg and keep its stroke to the common
lower ring. Until the dot there is no value or stroke in that leg.
Keep the upper ring on each previously active column that changes
in an arm. Where no such upper ring exists, include a bare fork
as in [constant](23/which_number.rs). This also applies inside a leg
already leading to a new slot. The width recurrence is unchanged.

The [page reader](../src/steps/audit/marks/branch/family.rs)
recovers a new recipient from the first change on the column in
each compiler visit. Its declaration precedes the choice. Its
first change must be the actual initializing write, without
replacement, supplied in the selected arm. Require the same
recipient across all ways and at most one such recipient at
each choice. Require an ordinary pair of rings in at least one
column. For the new column require exactly one lower ring, at the
common join, and a lower slope for each arm. All ordinary columns
still need both slopes and rings. Check these obligations against
the printed endpoints and the exact support of every mark.

## F · Start at the dot

Read the same leg in every column from left to right. For a
column with only the lower ring the first dot on that leg is
the start of the value. The ring joins complete legs. It cannot
indicate an earlier value at the declaration. A choice inside
one leg applies this rule recursively. In the [inverse](../src/steps/audit/marks/branch/lane.rs)
an upper ring pushes an incoming stroke and changes axis. For a
new slot push the axis chosen by the lower slope and require
the absence of any incoming stroke. Its first dot must be on
that axis, or on a subleg returning to it. Require a continuous
stroke from there to the lower slope. The ordered disjoint strips
and the common heights force a unique match of the dot, leg and
join, also when all alternatives transfer from the same variable.
Pop and resume on the parent axis with one joined answer.
The physical track and hit checks of 21 still apply before
projection. Pointing or tapping is optional.

The argument inherits the exclusions and trusted premises of
21 and 22. The [visit tests](results.rs), [presentation tests](page.rs)
and [alterations](../src/steps/audit/tests.rs) exercise different
claims. They do not establish the universal statement or how
readily a student will recognize the new form.
