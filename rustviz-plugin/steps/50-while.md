# One test, more than one visit

In [replace_then_take](50/while_examples.rs) the first trip brings a
String to the assignment. A later trip brings none. The old value is
dropped on Entry only. At the following call the variable has a String on
**every** visit. Yet moving it just above the call is an error. The call
still needs it. Compare [take_then_replace](50/while_examples.rs) at the
bottom of the body. The use that would fail is higher on the page.

## Class and claim

Add one family to [29](29-stored.md). Take a plain free function with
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
Both outcomes count on every test, even after a trip that left c alone.
The compiler comparison includes cleanup. It makes no claim about how
many times the program will run.

## A · The invariant that changes

The old path is a complete word. An occurrence has one date on that
word, a local has one state at a cut on that word, a loan once issued
has a single interval and an end. A walk may now come back to the same
token with a different occupant, or never reach Return. Counting visits,
remembering the first state at a block, or unrolling the body once would
each lose obligations.

Take whole arriving records at **ports**. Keep the incoming edge, the
current owner or unrepaired move with its site and age, and the prior
installations in this storage lifetime. c starts full and never changes
in the original. No private operand survives the body. Entry carries the
argument. Back carries the result of a whole trip, aging a surviving
installation or loss to earlier. Refilling erases a loss. Leave alone
leads to the function close. A join is set union of whole records.
In particular a drop and a transfer on a row must have the same prefix.

Start at entry and add every successor. Each new record has a finite
derivation through records discovered earlier. Closure under all labelled
outcomes proves coverage by induction on prefix length. In the empty
body the argument survives. Otherwise the last action fixes the owner
or loss on return and all written installations have been visited.
Thus Entry and Again suffice, even when their contents agree. This is
a bound on records, never a bound on trips. Repeated visits to the same
record have identical labelled continuations. Pair the two readers at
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
loans. An extension with loans must track issues on each visit and
first losses along continuations, including a cycle without an end.

## B and C · One written edit

Fix the physical newline first. Insert a fresh well-typed statement on
**every** visit there. A fresh k lives to the actual enclosing close.
A ground borrow saves an address, inspects k and has no further demand,
reference-bearing destructor or competing loan. Thus it requires a full
place, and mutability for an exclusive borrow. A by-value bool use copies.
The fixed bool parameter is already initialized. A replacement of the
mutable String has an independent supplier on each visit. Potential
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
An original missing input implies a failure by that visit. Otherwise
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

T should fail on re-entry and TT within a trip (E0382), with no page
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
