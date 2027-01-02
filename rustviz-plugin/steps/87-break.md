# Leaving a loop

## The missing assumption

A choice need not have a common next instruction. Even a test
inside a loop can send one arm out of the loop altogether. In
particular these three questions have different answers.

* Did this visit enter the body?
* Did it reach this arm's closing brace?
* Does it lead to another test?

An exit with an empty list of drops is still an exit. Neither
the last event nor a difference of line numbers tells us where
it took place. A drop block can belong to several ways out.
A shared storage end says nothing about how many values it
destroys on any one of them.

Retain a departure on the visit. Name the written token, its
target and the exact cut through the active scopes. An ordinary
completion and a jump can go to the same destination. Preserve
which one supplied the edge. Give each departure a start, an
ordered list of closes and an end, even when zero events
separate them. Close the scopes left by that edge from the
inside out and each one's bindings in reverse order. In this
step a bare break writes unit and leaves the loop. It leaves
the enclosing function active. The next statement after the
loop has all the exit arrivals, including failure at the first
test of a while. The next statement *inside* has only the ways
that reach it. The header has the incoming edge and the actual
returns to the header. There may be none of the latter.

## Two derivations

The source interpreter can stop its evaluation of a sequence
at a jump, unwinding the frames up to the target. This pays the
reached statements, as well as every close at its actual token.
There is no question at a newline after a jump in that arm.
In particular never complete the abandoned statement, add a
gap at an abandoned brace or make the following arm owe a
destruction merely because another arm owes it.

The compiler reader must establish the transfer independently.
Check each resolved destination, adjustment and role in typed
HIR. In construction MIR, before simplifying gotos, find the
corresponding reachable entry, its store (or absence of a
store), incoming scope, ladder and successor. A generated
break is a different origin. An unreachable construction
suffix is no witness. Follow ordered operations together with
the borrow checker's graph from the two starts. Compare both
successors of a choice with their actual labels, local
storage, effects, cleanup and unwind. Preserve the cuts crossed
on empty gotos. Stop revisiting equal pairs, detect an unmatched
silent cycle and refuse a lost boundary. This is a relation
between visits. A dictionary keyed only by the target block
would identify different jumps with a shared ladder. Replay
the paid operations against G and the later drop elaboration
with the same word. Charge no effect twice for a shared suffix.

Cutting each edge to the header still gives finite trees.
A jump changes the terminal and the active suffix of a word.
It adds no new state to a returning arrival once its closes
have been paid. The old equality of arrivals, substitutions,
loan searches, liveness at a repeated edit and finite witnesses
therefore apply with the actual continuations. A proposed
move on a route from which the edit cannot recur can still
be forbidden by a read *after* the loop.

## What the page owes

Draw a departure at its token, with the closes in order, a
destination and no line to an abandoned statement. At that
token the denominator of “always” is the visits reaching
**this jump**. A destruction on all of them has a filled mark
even if another departure never destroys that value. Conversely
a binding can close at the same jump in both a moved and a
full state. Only the latter pays a drop. Draw the following
code once with just the exit evidence. A back arrow needs a
returning visit and a failed-test arrow needs an actual test.
Recover each edge, its support and endpoints and the order
of payments from the visible marks using compiler visits.
Reject extra, missing and incorrectly joined marks.

## Predictions before inspecting the pin

A plain loop with a bare targeting break has type unit and
can be followed by a statement. A break on the only way round
allows a single move of an incoming String there. It also
allows a single assignment to an immutable uninitialized
binding. After such a plain loop the assignment supplies every
exit. The corresponding while admits a zero-iteration exit,
so an unconditional read gets E0381. A take followed by a
conditional break with no repair on the falling arm still
gets E0382. A take confined to the breaking arm can leave
only the later read in doubt. On a break an owned body local
drops at the departure. A moved body local still closes and
does not drop. Expect a separate unit write for every
reachable break, but only one storage end on a shared suffix.

## The records used here

`History::piece` retains a `Departure` on a breaking visit. Its
target is a written loop keyword. Its site is the written jump.
The interval starting at first and ending just before end contains
the effects of leaving the intervening frames. A frame close at a
cut identifies the slots even if the interval contains no effect.
The distinction matters in `same_drop_different_breaks`. Both
exits owe the same destruction but on different source lines.

An open arm has two ways of finishing. A surviving arm has a
join. On an interrupted arm the departure and its closes replace
the join. In the payment table the closing delimiters still give
the lexical nesting of the rows. They create no marks or questions
on the interrupted arm. Partition the rows of the next statement
by survival. In particular, if the left arm always breaks, no
left-arm row is a premise at the next statement in the body.
For a branch in a branch use this rule from the inside out.
The number of continuations is the sum over surviving arms.
Only those continuations multiply the cost of the next statement.
All escapes retain their separate costs.

The machine independently identifies a loop entry in G. An
incoming goto to a repeated header and the real edge of a
FalseUnwind folded into a one-visit prefix can both delimit
a visit. Check the actual endpoint against the next block on
the walk when checking the loan relations. In particular an
isolated prefix ending in an arbitrary goto is insufficient.
The source and machine look up arrivals as in 86. Besides the
first-arrival distinction the key still includes the states,
installation sets and reference suppliers. An early exit goes
to no new header. All paths after it are finite within this
step. Consequently the same closure proof applies to paths
using any number of iterations. Costs of reached declarations,
private storage, walks and payments still count.

### Recovering early exits

The unoptimized graph comes from the compiler's normal MIR
builder before SimplifyCfg. Save the local inventory and each
reachable instruction's role, source, uses and successors.
`loops/compiler/construction` compares those records with
borrow-check MIR. It allows a finite run of gotos on either
side of one instruction. Keep the ordered original SourceInfo
records on the boundary, indexed by outgoing edge. Check these
records even on re-encountering an instruction pair. A switch
pays its actual scalar labels in order. A cleanup edge cannot
turn into a normal successor. Full place, type and operand
validation then uses the actual borrow-check body and the
ordinary replay. The role comparison alone would be too weak
to establish operand equality.

A bare break stores unit. The store's first construction goto
has that store's source and the same destination local must
serve every written and generated break. Match the written
tokens one to one on reachable paths, counting the generated
exit separately. Start with the construction gotos reachable
from the entry. Match those against unit stores. At publication
take the union of the jump sites in all fresh compiler walks and
require precisely this set again. If a store loses its record
after the typed control is established, failure to account for
it prevents publication even when the inventory calls the
function unchecked. The unreachable second break in
`after_a_break` still has a typed target but has no incoming
edge, no new question and no arrow. The dead read on line 9
similarly creates no demand for a moved value.
The final construction edge into a repeating header bears the
loop's span even if an arm lends the simplified goto its span.
A match arm's goto uses the last statement's SourceInfo or the
match's closing brace on an empty final block. Consume crossed
edges in order. The same shared death or drop block can then
lie on several paths without confounding their origins.

For a targeting break, a conversion from never to the required
type requests a private, mutable `!` local at the converted
expression. Count these directly from typed HIR, including
the generated while exit. Compare the declarations in order.
The existing use census requires zero occurrences of these
locals, including storage markers. The live
destination of a diverging plain loop belongs to the distinct
calculation in 87-loop. This is specific to the pinned builder.
The relevant places are `builder/expr/into.rs` (NeverToAny),
`builder/expr/as_temp.rs`, `builder/matches/mod.rs` at the
arm gotos, and `builder/scope.rs` at the drop trees.

### Reading the figure

The reader derives the complete support of each exit from the
verified visits. Each continuing variable needs an incidence
at its own lane on the departure track. With no such variable,
the control lane still witnesses the transfer. Follow selected
legs in lexical nesting order to recover that lane. Subset of
visit masks alone fails here. In `three_books` a later if has
only visits surviving an earlier if and lies outside that if.
Each broken arm has the outward slope only. All non-local
columns resume at the same exit height and a payment on a
leaving local precedes the departure, even on one source line.
Every column must use the same transfer heights. Check both
ends, direction, reach, arrowhead, ring, hit area, text and
source links. A header with no back arrow has its own ring.

An end at a use can be owed by fewer visits than the number
crossing the corresponding column. The reader finds the
operation end byte in the current part of each compiler walk,
restricted to its enclosing choices. For an entrance it uses
the actual decision. An entrance on a failed while test is on
the resumed column. Both failed tests and breaks cross that
mark. Only the failed tests can owe that particular release.
The first choice of a plain loop has no such exception.

A filled triangle spends a destruction on every arrival at the
specific token. At a common jump `before_break` drops cover
on all four arriving records, book only on two. At different
jumps never combine the denominators. To say “zero iterations”
the reader requires exactly the visits whose first compiler
turn on the initial arrival failed the while test. To say
“first iteration” it checks the position of the replacement
inside the body as well as the initial arrivals. The writer
instead dates the installation against the cut before the
departure. Reaching a jump in the first iteration leaves no
room for the zero-iteration inference.

An arm selection still filters a single visit. A returning
selection cannot rule out a later exit. The key and the viewer
use the same rings as the checked panels. Browser interaction,
compiler diagnostics for invented edits and the pin's ordinary
lowering conventions are tested observations. The page reader
checks the SVG and compiler evidence. It does not prove browser
behavior or recompile the edits at publication time.

## Predictions checked on the pin

* Rust accepted the ordinary loop that assigns an immutable
  local once and leaves, then reads it. In the corresponding
  while the read gets E0381. A conditional break after taking
  a book with no repair gets E0382.
* In a group with and without a fresh local book, one
  conditional break and up to one action on either side, Rust
  accepted 32 programs out of 50. A move of the argument on
  a returning path needs a repair there. A moved copy cannot
  be consumed again before leaving its iteration. Each of
  the four programs that take the argument twice without a
  repair gets two E0382 reports. There were 22 reports on
  18 rejected programs. All accepted members drew. Of 2,592
  proposed edits rustc refused 1,254 and agreed with every
  answer. The larger class in this step is not justified by
  extrapolating those counts.
* At first the page for `first_break` said “Its String is
  dropped here only after zero iterations.” Rustc enters the
  body on every exit. The String can reach the final drop
  when the first iteration breaks. The test changes the
  repaired hover back to the old one and requires refusal.
* In `borrow_at_break` rustc accepts a mutable borrow after the
  last read and inside the arm that breaks. In
  `borrow_again_after_writing` an assignment to book before
  going round again is legal. That arm ends its shared
  borrow. The breaking arm keeps it through the later read.
  `borrow_and_leave` also has a first assignment in each of
  two breaking arms. Their common later read owes both
  possible suppliers.

The six page groups exercise 66 loop functions. At every
offered source position the edit comparison inserts one
statement at a time into its own copy of the function. Rustc
refused 3,000 of 4,729, and the verdicts agreed on every edit.
The last group includes a label resolving to this loop, an
unreachable second break and an unreachable use of a moved
argument. The last two have no charged operation at their
tokens. Of 394 arrows on the page, 206 leave by break, 48 by
failed test and 140 lead back. A browser found a hover on
4,416 targets and exercised 142 arm selections.

### Bounds

The grammar here adds a unit break targeting the single
enclosing loop, including a label resolving to that loop.
The positions that can accept an interrupted expression are
statement and unit-arm positions. A break carrying a value
requires a separate receipt at its destination. A second loop
needs another active header, independent incoming and outgoing
edges and a way to compose a saved operand with an intervening
loop. Neither follows just from this change. This step gives
no coverage promise for such programs or for arbitrary
unreachable declarations, deductions made only by the
optimizer or user-defined destructors. The existing limits
on number of visits, source work, row crowding and page size
continue to apply.
