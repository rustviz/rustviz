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

