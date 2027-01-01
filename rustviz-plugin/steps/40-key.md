# Which ways count here?

On line 9 of [perhaps](21/perhaps.rs), which ways drop a
String? On line 10 of [maybe](21/refill.rs), ask the same
question. In each function just one way does. In the first
function the other way took the String. In the second it never
gave `s` one. The same hollow triangle works for both dots.

Now look at the two triangles on line 8 of
[first](32/two_endings.rs). Each drop occurs on just one way.
Both triangles are filled. **Take the ways through the dot.**
Each of the two dots here belongs to one arm.

## Statement

Keep [the rule per function](36-with-19.md), the completion
order of [37](37-order.md), the strokes of [38](38-ink.md)
and [the print rule](39-paper.md). Keep the pinned compiler,
edition 2024 and their hypotheses. In particular a way is a
normal visit of the borrow-check body. Both arms of `if false`
count. A, B and C are unchanged.

Fix the [drawing key](../../rustviz-lib/src/key/key.html), in the
book or playground. Read a sign in its column or on its arrow,
with the source and the qualifications in the key. Use the
drawing at rest. For every checked page the explanation for that
sign follows from the public facts at the occurrence. An action
is read on a visit to it. A claim about a proposed statement
is read at the break in the specified block, over **all** visits
to the break. Selection has a separate claim below.

This extends [19](19-key.md). It is an implication from an
occurrence to a row. For example, the single wildcard on a place
in [after](33/already_gone.rs) has a dot but no fork. The
source word `match` alone would be insufficient evidence for
a fork.

## B and C · From answers to signs

Use [the insertion lemma](36-with-19.md#b--which-statement-can-be-added)
at the break. A failed read on any visit suffices for short
dashes when the name is in view. A hidden declaration keeps
the earlier precedence rule. It gets dots on the line if its
value would otherwise be usable. If reading is allowed, the
thick line requires both a mutable binding and the absence
of a restricting loan on every visit. A double line leaves
at least one obstacle to borrowing the binding mutably.
In particular a shared loan on **just one** arrival suffices.
Such a loan can also prevent a move. These conditions imply
the four rows of 19. The statement about writing through a
pointer still uses the hover. Neither thickness grants a move
irrespective of later demand.

The intersection here is over the frontier of the proposed
insertion. At the final brace of the second block in
[visit](35/ink_on_arms.rs) a read inside that block has
only the second leg. Both legs can have ink at that height.
After a join use all incoming prefixes, even when following
a particular one. This is why a line has to be read **in
that block**. Use the same rule on a column running straight
through a choice. The two cuts of [38](38-ink.md) still
apply. Neither a pale connection nor a thin line carrying a
result offers an edit.

## D1 and D2 · What determines the row?

The [page reader](../src/steps/audit/marks/branch) requires
the incidences, coordinates, dates, sets of visits and words
from 21–38. Write `V(m)` for the visits to a mark `m`. For a
choice `c` and one of its alternatives `i`, let `L(c,i)` be
the visits taking that alternative. Here are the cases added
to 19 and the facts that justify them.

* **Fork and ring.** At a column ring of `c` take the incident
  legs on its divided side. Their sets are exactly `L(c,i)`,
  disjoint, nonempty and covering `V(m)` by
  [the path lemma](21-if.md) and [pattern order](22-match.md).
  Their positions give written order, including a final bypass
  for an omitted `else`. The ways part at an upper ring and meet
  at a lower one. [The incidence argument](34-joins.md) needs
  only the lower ring on `z` in [choose](23/choose_one.rs)
  and only the upper one on the result of `get` in
  [first](32/two_endings.rs). Every choice still has a lower
  ring somewhere. A fork without a heading carries just the
  alternatives. In [first](34/no_new_value.rs) it supplies the
  inner choice. It has no receipt dot.
* **Thin grey line from a dot.** Start with the result supplied
  at the dot. [Saving](29-stored.md) retains it up to the write.
  [Testing](32-tested.md) retains the temporary up to its end
  on this visit. Those are the two sources of the stroke. To
  trace one through a ring, use the same leg as in the first
  case. In [assignment](29/first_receipt.rs) `s` is empty before
  the dot on 15 or 17. The right leg already had two connecting
  pieces there, pale and then dashed. From the dot to the
  installation on 18 the line carries a result. All three
  readings occur under the ordinary heading `s`. Thus the
  heading alone could not identify the result.
* **Triangle.** For a dot `m` let `D(m)` be the visits on which
  it pays a destruction. By the checks of the destroying event,
  cause and location, `D(m)` is contained in `V(m)`. There is no
  triangle for the empty set, a filled one for equality, a hollow
  one for a nonempty proper subset. At a replacement count the
  old occupant before installation. At an exit count the last
  occupant. [The order of 37](37-order.md) also covers a store
  through a pointer. The star and triangle then apply together.
* **Ring on a dashed arrow.** Here the call is common. By
  [28](28-fresh.md) one reference has an issue on each of
  two arms. The upper tip has the first issue's set of visits,
  the lower the second's. At the call these sets partition the
  visits to the stem. Each member owes one end. Its arrow leads
  to the column of the selected owner, which can be the same
  column on both arms as in [same](28/same_address.rs).
  Read the dashed arrow under the row for the **end of a
  borrow**. The ring has no column legs. It introduces no
  choice. The hover supplies the number of ends at the call.

A separate result heading now says “the result of the if
expression” or “the result of the match expression”. The
[writer](../src/steps/words.rs) and
[reader](../src/steps/audit/speech.rs) spell out those phrases
independently. The checks of the keyword, occupancy,
links and whether “still” applies follow [29](29-reading.md).
The old literal backticks fail that check even if both copies
of the sentence agree.

## E and F · Reading a sign and following it

The other event signs have the readings of 19 on each projection.
In particular the arm supplying an argument can give the
function sign of [30](30-arguments.md). That sign belongs
to the receiving call. A grey result heading names an
expression. A bare fork has no heading. Neither uses the
subscript rule for declarations. A rail can name the arm
without offering an edit. Read its stroke as a connection,
a state, a result or a continuation of an unlabelled fork
according to the cases above and [35](35-with-16.md).
These exhaust the additions, including on an excerpt since
every retained incidence and both tips of a shared stem
are required together. The sole change of sentence is
injective in the same arguments as before. All links and
the assignment of marks to visits are preserved. Thus the
inverse on the delivered panels is unchanged. The key
alone does not encode a hover's sites or exact reason.

**Selection lemma.** A nonempty family of pairwise compatible
leg choices in this function has a common visit. Indeed each
leg requires its own arm and those of every enclosing arm
on its way in. These requirements suffice. At a sequence take
the product of the two sets of visits. At a choice take the
required arm if specified, and otherwise any arm. Recurse on
that arm. An unsatisfied inner request would also have required
a different outer arm. Two conflicting requirements at a
single choice would come from disjoint legs. This proves the
claim by induction, even for successive tests of the same
expression.

In [nested](34/join_twice.rs) the outer `if` is on line 4.
Follow the left slope into the lower ring beside line 12.
Both ways through the inner choice remain. Selecting a line
of a fork fixes one alternative at that fork. A shared line
above or below it offers no such selection.

The [helper](../../rustviz-lib/src/helpers.js) keeps just the
pins compatible with a new leg, then adds it. Repeating the
selection removes that pin. A preview uses the same rule
temporarily. Starting empty, pairwise compatibility is
preserved. Hence the selected set `S` is never empty.
The helper dims a mark exactly when `S` misses `V(m)`.
In particular all copies of the selected leg stay together.
The hollow triangle on a dot has a further test of its own.
The extra ring round the dot appears exactly for
`S ⊆ D(m)`. Thus **every** selected way then reaches the dot
and drops a value there. If none drops there the triangle dims.
The helper changes no answer. [Printing](39-paper.md) returns
to the full family of visits.

## Evidence and limits

The key is fixed client text, outside the per-function checker.
The [tests](page/key.rs) require a row for each kind on the
example pages and check the exact words and SVG crops. For
the [fork samples](page/key/forks.rs) they follow the legs
of one choice and compare sets of visits. At every dashed
arrow with a ring they check that each tip goes with the
right loan and dot and belongs to the ordinary row for an end.
They also check a result under an ordinary heading and the
triangles at the start of this note.

The implication assumes the stated readings of the words
and a display resolving the shapes, including hollow and
filled triangles. A printout gives these shapes but cannot
supply the links of a hover. How readily a student can use
the key remains a question for readers.
