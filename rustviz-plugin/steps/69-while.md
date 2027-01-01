# One test, many iterations

This is the argument at `0f2713577`. [Step 85](85-while-visits.md)
uses the same examples and compiler class with the common visits.
For the separate readers and painter described below, see that commit.

In [replace_then_take](69/while_examples.rs) the first iteration brings a
String to the assignment. A later iteration brings none. The old value is
dropped only in the first iteration. At the following call the variable
has a String in **every** iteration. Yet moving it just above the call is an error. The call
still needs it. Compare [take_then_replace](69/while_examples.rs) at the
bottom of the body. The use that would fail is higher on the page.

## Class and claim

Carry the first loop family over [68](68-receipts.md). Take a plain free function with
parameters `c: bool, mut s: String` and unit result, up to distinct
names. Its block consists of a final plain `while c { … }` as a unit
tail or statement. The body contains zero to two actions, each either
`s = make();` (A) or `take(s);` (T). Calls are direct, with resolved
safe local monomorphic free helpers of type `fn() -> String` and
`fn(String) -> ()`. The helper bodies need not themselves be in the
lesson. Keep ordinary trivia and empty semicolons throughout. No label,
grouping, other operands or extra parameter. Keep the source, author,
size and display premises of [1](1-membership.md), [5](5-delivery.md)
and [21](21-if.md). Use the pinned Linux dev check, edition 2024, default
NLL, MIR level zero and the plugin flags. A failure to verify a member
counts against this claim.

Each accepted member owes one readable picture. It covers all finite
prefixes of ordinary alternatives, assuming successful calls and drops.
Both outcomes count on every test, even after an iteration that left c alone.
The compiler comparison includes cleanup. It makes no claim about how
many times the program will run.

## A · The invariant that changes

The old path is a complete word. An occurrence has one date on that
word, a local has one state at a cut on that word, a loan once issued
has a single interval and an end. A walk may now come back to the same
token with a different occupant, or never reach Return. Counting iterations,
remembering the first state at a block, or unrolling the body once would
each lose obligations.

Take whole arriving records at **ports**. Keep the incoming edge, the
current owner or unrepaired move with its site and age, and the prior
installations in this storage lifetime. c starts full and never changes
in the original. No private operand survives the body. Entry carries the
argument. Back carries the result of a whole iteration, aging a surviving
installation or loss to earlier. Refilling erases a loss. Leave alone
leads to the function close. A join is set union of whole records.
In particular a drop and a transfer on a row must have the same prefix.

Start at entry and add every successor. Each new record has a finite
derivation through records discovered earlier. Closure under all labelled
outcomes proves coverage by induction on prefix length. In the empty
body the argument survives. Otherwise the last action fixes the owner
or loss on return and all written installations have been visited.
Thus Entry and Again suffice, even when their contents agree. This is
a bound on records, never a bound on iterations. Repeated arrivals at
the same record have identical labelled continuations. Pair the two readers at
entry and compare local observations and all labelled successors until
no new pair remains. A first disagreement on an infinite path would
already occur on a finite prefix.

A receipt denotes the last installation **on that prefix**. To distinguish
two occurrences of a repeated site, mark any one installation on a walk.
Move the mark with the unique String, erase it at destruction or delivery
to a call, and start every other installation unmarked. Independently
mark a move as a loss at its source until the next store or close.
Agreement at each transfer for either input bit implies agreement for
every placement of the mark. In particular a second T after an A
cannot cite the loss from a previous T. This class has no original
loans. An extension with loans must track issues in each iteration and
first losses along continuations, including a cycle without an end.

## B and C · One written edit

Fix the physical newline first. Insert a fresh well-typed statement on
**every** arrival there. A fresh k lives to the actual enclosing close.
A ground borrow saves an address, inspects k and has no further demand,
reference-bearing destructor or competing loan. Thus it requires a full
place, and mutability for an exclusive borrow. A by-value bool use copies.
The fixed bool parameter is already initialized. A replacement of the
mutable String has an independent supplier on each arrival. Potential
drops need no old input. Its old drop, the private drops of k and
cleanup introduce no following named demand. Check the empty loan and
conflict inventory of the original even when no edit is offered.

For a proposed String move E, ask first for the input on all original
arrivals. Search from just **after** E up to a refill or the storage end.
A T reached first needs the removed value. So does the input of E
itself on any nonempty return. Keep the route and both endpoints.
Equivalently, in the edited compiler graph follow successful prefixes
up to the first missing input, tracing back to the last successful move
without an intervening store. Splitting before from after E is essential.
An original missing input implies a failure by that point. Otherwise
the first failure must follow an E with no refill, and conversely that
continuation forces a failure. This proves both directions without
relying on which diagnostics rustc chooses to report.

For certainty, fix **all** arrivals at this spelling or this particular
destruction before selecting the positive subset. Only equality with a
nonempty domain licenses an unconditional statement. A proper nonempty
subset licenses “may”. Never-set and moved together imply certain
absence only if they exhaust the arrivals. Earlier means the unrepaired
loss crossed Back in this invocation. Outside, locate the loss in the
loop and still compute its frequency. Selecting a row cannot change
the common verdict.

## On the joined base

The arguments of [67](67-carriers.md) and [68](68-receipts.md)
separate the arriving value, the demands of all continuations, and
the effect of editing the function. In this class the address and
lifetime parts have empty domains. Retain all the checks of that
emptiness. Replace a complete path only for a cyclic member. The
two incoming records at the header are its multiplier in the
instruction bounds. A count of paths to Return has no such meaning
on this graph.

Use the two independent workload counts of the joined page. Pay
for each reached transition and every slot of every offered break
on every arrival, including its reasons. Treat a line inside a
header, comment or unfinished statement separately. Its short
connection explains why there is no edit. An arrow between ports
describes control and offers no permission. Preserve author and
wire limits separately from membership. The accepted examples must
pay for every mark and may not escape through a notice.

## Predictions written before the compiler run

Use P before the loop, 0 just inside, i after action i and Z outside
before the function brace. A detached loop semicolon already admits Z
above it. A detached action semicolon still belongs to that action.
A block comment's interior newline admits neither. Read the middle
columns as separate insertions of `let k = s;`.

| Body | P | 0 | 1 | 2 | Z | Old drops at A | Close drops s |
|---|---|---|---|---|---|---|---|
| Empty | yes | E again | | | yes | | always |
| A | yes | yes | yes | | yes | always | always |
| AA | yes | yes | yes | yes | yes | both | always |
| AT | yes | possible earlier loss | breaks T | loss | possible loss in loop | Entry only | Entry only |
| TA | breaks T | breaks T | loss | breaks later T | yes | never | always |

T should fail on re-entry and TT within an iteration (E0382), with no page
for rejected crates. A loss, possible or certain, also rules out both
borrows. Other cells admit both. Replacing s works everywhere. Reading
or copying c works, borrowing c mutably gives E0596 and assigning it
gives E0384. Across 22 exposed breaks in the five accepted bodies this
predicts 61 refusals among 154 edits, plus 22 successful bool copies.
The empty body must supply E → E even though the original has no T.
At the full cell of AT just above T the refused move must link to T.
Expect identical answers for tail and terminated forms. Expect an
unexpanded unit discard only for the terminated form, distinct from
the generated discard with the same extent. In elaborated MIR expect
a common flag for the two conditional drops of AT and no replacement
drop in TA.

## Crossing the two readings

The [source reader](../src/steps/written/iteration.rs) uses the existing
binding, resolution, block and call checks. It accepts the new production
at the top of the function only. It locates the written keyword, test,
braces, helper paths, owner tokens and statement endpoints, accounting for
any intervening tokens. [Evaluation](../src/steps/values/visits.rs)
gets just those records, the file and the source function. The actions
have one public transfer apiece. One step is an ordered payment with its
input, result, replaced receipt if any, and continuation.

The [compiler reader](../src/steps/loops/compiler/mod.rs) gets its own
typed HIR, the selected file and the body with borrowck facts. Write G
for that MIR. Keep the provider and invocation of [3](3-instructions.md).
The outline identifies the generated wrapper, unit if, two coercions
from never, target of the generated break, desugaring kind and call
site. Only the user test and body return to ordinary syntax checks.
It gets the binding names independently. No guessed names or call effects
enter the comparison. It checks direct calls by identity at the call
instruction and on the HIR path.

For every newline the source uses inclusive row intervals split by
comment interiors. The compiler uses a token cursor in the two written
blocks. A third count in [coverage](../src/steps/audit/contract/basis/visits.rs)
classifies bytes against the verified extents. A line in a comment is
never a gap. The outside interval reopens at the loop brace. It cannot
reopen in the header or before an action semicolon. Adding a statement
in the outside interval can redirect an unaddressed unit result to a
discard. Both possible marker schedules end before closing the parameters.
Nothing used by the edit can observe that redirection. Reusing a question
at two such bytes keeps a separate address, mark and link at each.

### One iteration in G

[The recognizer](../src/steps/loops/compiler/skeleton.rs) consumes the
entry, FalseUnwind, bool scratch, copy, two labelled switch successors,
body, closing work on test failure, Return and cleanup. It checks every
declaration and occurrence. A terminated loop has a written unit discard
with the very same byte interval as the generated discard. Only the
written one receives the result. Span contexts and the complete use
schedules distinguish them. The two unused destinations of the never
coercions are interchangeable.

P is before entry, test is the FalseUnwind header, 0 the body successor,
i follows the last private work of action i, and Z precedes the outside
drop. There is no other entry into the private work within one step.
[Replay](../src/steps/replay/visits.rs) follows only ordinary
successors there. It saves a returned operand of A, accounts for the
potential old drop, then matches the move of that very scratch into s.
For T it removes the receipt at the save and requires that operand in the
call. A moved scratch has no payment left. No pending operand, unspent
candidate or test read can silently cross a port. One transition of the
source thus expands to the checked instruction segment and contracting
that segment recovers the original transition. The only choice is the
test. The two resulting successors are checked separately. In particular
there is no implicit edge from fallthrough to Z.

### Compiler facts, edited demands and retained drops

[Places](../src/steps/replay/places.rs) gathers all move paths.
Each is a whole local here. It checks the move and initialization tables
against the operands, then propagates missing places and prior
initializations. Drops and moves remove occupants. Only storage end
forgets the earlier installs. A call installs on the success edge.
Each transfer subtracts and adds fixed sets, so distributes over
nonempty unions. Decomposing finite prefixes by their last edge gives a
solution. Induction on prefix length puts that solution in every one
containing entry. The worklist finds this least solution. Compare it with
rustc's own two analyses before and after primary effects and on outgoing
edges before merging. Include all cleanup. Cleanup has no path back to
an ordinary port. The named unions at those ports must therefore agree
with the ordinary rows. The loan, activation, issue, kill and invalidation
inventories must all be empty. With no issue there is no live loan at
any phase, including on an infinite walk.

For [an edit in G](../src/steps/loops/compiler/edits.rs) give the insertion
its own phase. Carry missing and arrival to a fixed point, recording
every predecessor. Stop only the affected continuation at a failed
input. From each failure follow the missing bit backwards to successful
moves. Here a route with a missing input has no unconstrained whole iteration
between the loss and the demand. If both are inside, each iteration reaches
the demand or a refill. If a loss from inside reaches Z, another iteration
would first have to refill or fail. If E at P is the source then the
first iteration either needs the value, restores it or has no demand at all.
Consequently tracing a visited cursor once per failure preserves every
different causal route. The two arrivals of T that can explain a loss
at Z have distinct predecessors. The success and refusal arguments above
explain why deleting the private effects of k, including its drop at
scope end, preserves all these questions. In particular no diagnostic
text is taken as the set of reasons.

[Runtime comparison](../src/steps/loops/compiler/runtime.rs) labels
candidate drops, calls and the dispatch in a private copy. Run the pin's
analysis-to-runtime passes on that copy and a plain copy and compare
instructions, successors and locals. Pair G with the elaborated body,
including actual flag values and occupancy. Only explicit flag writes and
ordinary gotos may be skipped. A private cycle is an error. Check the
flag at its test, including the labelled destination, instead of assuming
it always equals occupancy during a transfer. Require exactly one
retained destruction on an owning arrival and none on a vacant one. Both
bodies take the same ordinary alternatives, keep call operands and stores,
and must finish together on Leave. The product is finite. A repeated
pair has the same future payments even if a new occurrence of a site
supplied the String. In AT the same flag guards replacement and function
close. In TA the replacement is absent on both arrivals.

## D1, D2 and E · What can be spent together

For n actions there are n + 3 structural questions, including those
with no physical break. P has one arrival. The test and the other
questions have two apiece. There are 2n + 7 reachable records in all.
[Coverage](../src/steps/audit/contract/basis/visits.rs) demands the full
domain and both test outcomes independently of list equality. It
also requires the question cases to enumerate those same records.
The comparison checks reachability, ranks and exact step, successor,
payment, state, answer and reason equality. An answer alone cannot
certify any of its reasons. At publication recover the typed syntax
and schedule again and require the complete replay, including cut
locations and the drop comparison, to match the saved proof. This
guards against changing both saved histories after their first
comparison. Independence between the source transfer and MIR replay,
plus the separate domain census, still matters if the mistake is
present from the start.

There are exactly two active, visible bindings at every port. The
argument dates precede all edit dates. No new name can hide either
parameter. The bool is full at every test, is copied and has no
destructor. The String has exactly one receipt or one loss with its
responsible site and age. Neither binding carries a loan. P, the
dispatch, the actions and the close exhaust the possible public uses
and installations. This assigns every owed fact to an observation
or the following printed conventions.

* The stroke answers the two short borrows. Its hover also spends
  the copy or move answer and the assignment answer. Either can be
  refused independently of the other. At a loss the wording ranges
  over all arrivals at that same spelling. The move above L7 links
  both the helper and the argument on L7. A future call above the
  proposed insertion links the threatened operand and the route
  back. In the empty body the threatened use is the edit itself.
* At a replacement the arrow, call sign, dot and optional triangle
  describe one transfer. A hollow triangle states its frequency
  and names the value in its hover. In AT the old String at L6 drops
  only in the first iteration. The later absence links the responsible
  loss on L7. At function close only zero iterations give a drop.
  Even an empty s closes before c.
* A thin connector carries no edit. Private argument and result moves
  belong to their calls. Erase private storage markers, unit delivery
  and unwind cleanup from the drawing. They have already been checked.
  No named destruction, restriction or possible ordinary outcome has
  been erased.

Use two header records as the multiplier in the inherited space bounds,
counting private work, occurrences and cleanup. Charge written names,
transfers and control at their tokens once. The number of ports, cut
types, private instructions, flags, registers, and states of each edit
is bounded here. Additional copies of a break cost their own rows and
links. No bound counts iterations around the loop.

## F · Reading back the drawing

[Placement](../src/steps/page/layout/flow.rs) uses the written history.
[The reader](../src/steps/audit/marks/branch.rs) uses compiler records,
the file and the actual panels. It sees no chart, tracks or list of
obligations from the artist. First check the inventory and source
spelling, including each declaration, test and occurrence of a helper.
For every new member require a successful comparison even if an
omission notice was substituted. Then read each element in layer order
under the closed XML and style rules of [5](5-delivery.md). Check both
forms of each caption, the represented fact, ordered links, geometry
and visible ink. A transparent hit stroke alone cannot stand for a
rail. An extra child or attribute fails too.

The header records are proof records. On each lane start on the stem
from the arguments. At the upper ring the stem meets the arrow coming
back. Follow it past the read to the fork. Continuing straight down
enters the body. At the lower end of the body the only continuation is
the left arrow back to the keyword. The right arrow from the fork
passes the body and reaches the stem to the end of the function.
This is still one reading when the keyword and test are on different
lines. Check the two matching pairs of rings, paths, arrowheads and
source links. The same direction is taken on both lanes.

[Follow](../src/steps/audit/marks/branch/repeat.rs) the entry edge
and both alternatives for every arrival. Check the transitions, payments
and endpoints of the central and side routes, including opposite
outcomes from the same arrival. The incoming edge distinguishes first
and later iterations even when their contents agree. Each finite
sequence of choices now determines one reading, and each reading
determines that sequence. Induct over successive ports. Returning to
a checked pair reuses its continuations without asserting an eventual
exit. No printed table or selection contributes evidence.

Consume one stroke per eligible newline on each of the three vertical
intervals, in order. Check the faded connectors between them. Split
a connector at each intervening event on its own lane. Check every
piece for ink, a reachable hit and a linked explanation. The
short connector from read to fork denotes control between two marks.
A connector through an unfinished statement or comment also offers no
edit. The two full-strength side arrows have control hovers. Neither
a downward continuation out of the body nor a second edit on the
way back can pass. On the line hover check the entire answer, each
refusal and every link. Determine the whole domain before checking
the words for a conditional destruction or a possible loss.

The [display assumptions](delivery-proof.md) apply. Column centres
leave at least 92 pixels on each side, increased for long headings.
The outer rails are 76 pixels from the stem with an 11 wide hit strip.
A call sign is 46 pixels from the centre with a 20 by 26 box, touching
its own shaft at the edge. The axis of the arrowhead is perpendicular
to the stem and ends at the rim of the correct ring. A return arrow
ends above the read, an exit arrow below the body. Check the visible
stroke and the hit line separately. The fixed layer order keeps their
common joins under the rings. No editable segment occupies a side
route. There is no other text between the columns.

The grid reserves 36 pixels between actions even on the same line,
with at least 54 between neighbouring lines in the block. Each
stroke hit begins and ends 9 from the nearest track, beyond the radius
8 conditional dot. The checks include headings, adjacent functions,
reserved side space and both outside margins. Browser shaping, hover
behaviour and a student's interpretation remain display premises or
matters for observation.

## Checks and reproduction

Run `cargo test --locked -p rustviz-plugin --lib --test steps` under the
job's build wrapper. [The integration checks](iterations.rs) run the
driver and edit the five accepted examples in three layouts. They
attribute the pin's JSON diagnostics by primary span. Each function
gets exactly one insertion. The 528 edits gave the predicted 183
refusals. The six additional T and TT functions got E0382. These are
finite tests of the insertion argument. They do not enumerate spelling,
layout or paths. The token tests vary the placement of comments,
line breaks, trailing commas, empty statements and split paths. There
are separate one-line and excluded examples.

[Changes to copies of our records and SVGs](../src/steps/loops/tests.rs)
cover missing reasons, age, backwards links, payment, control, ink,
hits, text and unpermitted selection. Compiler-side tests alter extracted roles,
cleanup, conflicts and flags. The offline example uses the two published
SVG strings unchanged, with the existing browser helpers. Pipe the
driver's page JSON for [the example file](69/while_examples.rs) to
[show_while.py](69/show_while.py) to reproduce it. The two rejected
functions are source listings outside the panels.
