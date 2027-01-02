# Continuing to the header

## What `break` still assumed

Leaving an arm and leaving a loop were the same cut in 87-break.
And a visible departure had an instruction of its own. Neither
holds for `continue`. It abandons a suffix of the current body
and all the interrupted joins. It can still supply a later use
at the same header and the same question can recur. In MIR a
continue has no value to store. Two statements can share all
their drops and the last goto, or share a successor with the
ordinary completion. A block, its final instruction and the
current change of possession are all insufficient identifiers.

Keep the kind and written origin of the transfer, the chosen
target and the two cuts bracketing the closes. A visit answers
separately whether its arm completes and whether it contributes
a header arrival. A fallthrough can do both. A continue supplies
an arrival but never completes the abandoned arm. A break does
neither. Each unwinds from the last active scope down to and
including the current body, with a close for every active
binding even if it has moved. No outer binding closes on a
continue. No local introduced anew on the next iteration
carries over.

## The two readings

The source follows the resolved HIR role through nested
statement and unit-arm contexts. Cancel the remaining statements
and expressions at the jump. At its target the enclosing loop
either consumes the break and resumes below, or consumes the
continue and starts its next test or body. Retain only the
current visit's transfer in the paid suffix. When a prefix
witness included a continue it still supplies dates and operands,
but its departure cannot belong to a later visit as well.

On the other side follow the selected outgoing **edge** in the
compiler's ordinary walk. In a switch this requires the ordinal
of the actual scalar or otherwise case, even if two targets
coincide. At that boundary the matched construction graph gives
the ordered original gotos. A bare break still needs its unit
write and jump. A continue must have its own resolved original
goto without that write. Recover it before consuming the
intervening storage ends, even if its first successor is a
shared suffix or the header itself. Match nested completed
choices in order before unwinding the interrupted ones. Refuse
an extra origin, a missing one, or a selected target not paid
by the ordinary successor. The arrival at the header must not
close a scope twice.

## How many visits

The old key suffices for this control change. All body entries
still begin at the one head. The same state, installed set and
supplier relation at two arrivals determine the same future
local instructions with the same substitutions of entry
evidence. Include every continuing edge when closing this
relation. Distinguish an edit reaching another copy of itself
from one whose suffix cannot reach it. Every future demand or
conflict has a finite witness. A repeated equal arrival on the
way to a first such witness can be removed with the same
substitution as in 86. The case with no repeated arrival is
the ordinary finite branch argument.

## The direction of a line

The origins of upward arrows are ordinary completion and every
continue token. Recover their supports separately. In particular
the loans that stay live and the destinations reached on one
arrow need not be those reached on another. For each arrow,
test certainty only over the arrivals it supplies. Multiple
origins with the same target can have different witnesses.
Check the names, positions, versions and occurrence of every
stated use independently from the compiler walks. Failed
tests and breaks still lead down to the common resumption.
A loop with every arm continuing has no ordinary completion
arrow and no invented return or final scope close.

At a single continue the denominator for “always dropped” is
the set of incoming records at that token. In a loop with
`let copy = make(); if send { take(copy); continue; } continue;`
both continues close copy, only the latter owes a drop and it
owes a filled triangle. There is no question in the first arm
after its jump. The question before the second jump has one
predecessor arm.

## Predictions before inspecting rustc

Expect the pinned edition 2024 compiler to accept that example
and a plain loop consisting only of continue. An assignment to
an immutable outer variable before continue, even with a break
on another arm, should get E0384. A move of an incoming book
without a repair on a continuing path should get E0382. A read
of a carried reference before an assignment each iteration
can require the loan on a continue and forbid a conflicting
replacement there (E0506). The same replacement may be legal
before a break when no later read is reachable. Taking a fresh
local once per visit is legal. Adding a mutable borrow of an
immutable, already moved local after a conditional continue
can get E0382 and E0596 together.
