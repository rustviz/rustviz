# What does x mean on this leg?

In [shadow_in_arm](104/other_arm.rs) the left leg of x₁ goes
dotted while x means the integer x₂. On the right it still
means the String. That leg passes the integer declaration at
exactly the same height. It is pale there because the statement
opposite it belongs to the left arm. Its width still says what
the owner can do. On the right `x.push_str("!")` works.

## A–C · The name

A declaration selects its binding on entry after the initializer.
The previous binding becomes visible again on exit from the
inner scope. Within one frame the old name never comes back.
Each of these changes has two coordinates, a position in the
program and the visits on which it occurs. Earlier versions
kept only the position in both the drawing and the page check.
The words about the value had both coordinates.

* The [writer](../src/steps/page/describe.rs) changes the
  previously selected column. Use the visits owing the new
  binding's scope end. Even an empty binding owes that end.
  Entering a block and leaving it are paired in each visit.
  An inner declaration changes only its immediate predecessor.
* The [reader](../src/steps/audit/contract.rs) takes the bindings
  actually introduced on a visit, by entry, empty declaration
  or receipt. For a given binding it takes **all** later
  declarations of that name within its scope on this visit.
  It [counts](../src/steps/audit/marks.rs) the intervals that
  cover the point. A positive count means that following the
  writer's predecessor chain would pass through this binding.
  The two tests agree by nesting, including a second inner scope
  during an earlier shadow.

Stop on both edges of a change where the row leaves its position
uncertain. Use the finer [statement cuts](51-answers.md) when
known. A name lost and regained in one such change stays visible
afterwards. Independent changes at the same height affect only
their own visits. On a physical edge take the union of the cuts
for its visits. An answer within that edge can have fewer visits.
Read the name on the visits to **that answer**.

## D–F · The other inks

The [writer](../src/steps/page/layout/flow.rs) carries the
incoming state into each arm. The [reader](../src/steps/audit/marks/branch/lane.rs)
follows the rings and every change on a single visit before
combining visits. The slope into an arm carries the incoming
state. The slope out carries the state that arm leaves. A slope
names the arm and offers no edit.

On each vertical piece there are two accounts of permission.

1. Follow the preceding mark, a loss even on another column,
   or a release. An empty place, a move, a conflict or an
   exclusive loan leaves no use. A shared loan leaves reading.
2. Reconstruct the [fact behind the words](../src/steps/audit/marks/stretches.rs)
   from receipts, moves and loan intervals. For example, a
   reborrow for the caller has no local release. In
   [digit](62/write_through.rs) that accounts for the dashes on
   x. In [bigger](88/higher_score.rs) the fact for a holds on
   just one arm. Qualify it below the join.

For a connection compare read and write rights **on each visit**
before shortening a scope sentence or combining explanations.
An exchange of the two arms could preserve their intersection.
On the common line use the intersection. Waiting results and
bare control have their own tracks. Where use remains, dot the
line only if the name has changed on every visit there. Keep
the original explanation and name the change too. A shared
connection with conflicting selections stays pale. Where there
is an edit, require the actual state there before applying the
[answer for that insertion](90-joined.md).

Opacity has a separate test. Check which arm's body and code
own each row start and whether a change is pending there on
any incident visit. The reader requires both the measured
stroke and the words, even on a pale rail. See the
[neighbours](104/inner_name.rs), the [ink tests](page/visibility.rs)
and the [altered sibling](../src/steps/audit/tests/strokes.rs).
