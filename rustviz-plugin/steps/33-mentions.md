# The name in a match with no test

Can a program use the spelling of `s` after moving its String?
Can it use the spelling of `r` after moving what `r` borrows?

```rust
fn take(s: String) {}

fn first(s: String) {
    take(s);
    match s { _ => () }
}

fn second(s: String) {
    let r = &s;
    take(s);
    match r { _ => () }
}
```

Rust 2024 accepts `first`. It refuses `second` with E0505 at the
move. The point of the exercise is to **distinguish the need for
a value from the need for a region**. Both subjects have a place
mention and neither has a read. The second subject has a reference
type. Its region must still be live there.

## Rule

Add to [32](32-tested.md) an ordinary `match` in unit position
with exactly one unguarded arm, a wildcard as the whole pattern
and a local name as the whole subject. Require no adjustment.
Grouping is allowed. Check the body at the same position, with
the same rule for calls, nesting, local names and reference
suppliers as before. Include this form in the choice restrictions
even if the function has no forks at all. The [new case](../src/steps/written/branches.rs)
has the cost of its body, plus one occurrence on the row of the
subject. In particular it consumes no branch in the path budget.

Why a name? In [before](33/only_the_name.rs) `{ s }` is a
block with a value. Its evaluation can take that value from `s`.
Why an ordinary match? Even `if let _ = n {}` on this pin has a
`FalseEdge` to a second block, with an assignment of unit on
**each** path. A lemma about a straight sequence does not cover
that lowering. Keep its notice. A test with earlier candidates
and a final wildcard still falls under [22](22-match.md).

## A · One occurrence without dispatch

On a visit to such a match, let S be the slot denoted by its
subject, and R the id of its occupant, or absent. The history is

1. `Mention` of S, R, the name token and the wildcard token,
2. the ordinary history of the body on that visit, with its
   inherited destination.

R is evidence about the state, never an operand. No value is
required at S. This occurrence effects neither move, copy, tag
inspection nor initialization. The [source rule](../src/steps/values.rs)
enters the body in the same state and the same traversal. An
ordinary inner choice still has a test. An inner arm ending in
a block still has its close. In [check](33/the_only_arm.rs)
the inner `match` still produces just one common drop of its
temporary, on leaving the arm of the outer match.

To prove the rule, follow `lower_scrutinee` and the candidate
decision tree in `rustc_mir_build/src/builder/matches`. The
unadjusted name already has a whole local place. The
`PlaceMention` names it. Simplifying `_` leaves no binding,
subpattern or test. The only candidate has succeeded, has no
guard and has no candidate to which to add a false edge. The
body receives the result destination. In particular no switch,
read for a discriminant or impossible-edge inspection is needed.
The arm scope still has the ordinary lifetime of a match arm.
Earlier lemmas cover its unit body. This proves the induction
step even for [another match with one candidate](33/through_a_group.rs).

For the converse, the [instruction scan](../src/steps/lowered.rs)
has already charged the mentions belonging to the switch tables
of 22 and 24. For any other mention require an ordinary
unprojected root. On a compiler path recover each entered
[single candidate](../src/steps/replay/outline.rs) from HIR. Check
its form, types, resolution and position. Resolve the binding
id through the debug root and its declaration. Consume these
obligations in order at the **remaining instructions**. Require
the exact MIR local and span, including grouping. Dropping an
occurrence, substituting a different local or paying for one
twice fails. No choice symbol has been consumed. Track the
present receipt independently and compare it also with the
[move paths](../src/steps/replay/places.rs). Compare the histories
as before.

In [give](33/give_it_a_value.rs) S is empty at this instruction.
In [sometimes](33/already_gone.rs) it has an occupant on just
one arrival. In [fill](33/once_more.rs) only that arrival has
a replacing drop. Recording a read would fail already on A in
the first case. Ignoring the difference of arrivals would lose
the third case even if we drew the right pattern.

## B and C · Two backward questions

Use the ordinary completion and single edit conventions of
[21](21-if.md). The distinction is explicit in two compiler
consumers of the same statement.

* In `rustc_borrowck/src/lib.rs` the visit to `PlaceMention`
  performs no access check. On this unprojected place there is
  no index, pointer or other computation of a location. The
  initialization transfer is identity, and the suffix demand
  for the current **value** is exactly that of the body and
  continuation. A fresh assignment might conflict with a
  later write of a fixed binding. The mention is no such write.
  It cannot prevent an earlier take. In `full` one may move
  `s` just before the match and thereby remove the final drop.
* In `rustc_borrowck/src/def_use.rs` the place context is
  classified as a **use**. On a ground type with no regions
  there is no origin to keep alive. The independent lifetime
  of a parameter supplies no local issue. For a name holding
  a shared reference there is one more use in the ordinary
  liveness recurrence. Keep the original issue through it.
  Under the choice rule an admitted local reference has a
  single initializer, or belongs to the two fresh alternatives
  of 28 and 31, whose closed grammar contains no such match.
  Hence there is no ambiguity about the receipt of a reference
  at this occurrence. A shared pointer has no taking question.
  A mutable parameter has no incoming local loan to extend.

The [source projection](../src/steps/values/carriers.rs) can
therefore charge the last mention of an incoming reference just
as a use for its loan. Keep it among the possible later uses
when resolving [entrances](../src/steps/values/choices.rs).
The [other projection](../src/steps/replay/loans/relations.rs)
already counts actual uses for the whole MIR and compares
with `var_used_at`. Locate the last point on the path and
require its checked event, or reconstruct the departure and
all the abandoned uses. This gives both the continuation union
and the witness on the chosen way. In [sometimes](33/still_needed.rs)
the skipped use is a mention. In [both](33/another_name.rs)
two names keep one loan live up to the fork. The use in the
right arm is at `show`, even though a mention of the owner
precedes it in that arm.

The occurrence lies between the preceding statement cut and
the first possible cut in the arm. Nothing can be inserted
between the bare name and its pattern. For a test of a reference,
the first cut in the arm is already beyond this use. Apply the
bracket proof of 21 and the loan and conflict proofs of 27 and
29. The suffix cases above include uses in later arms, through
other names and in waiting call operands. The extra instruction
has no other effect on these proofs.

## D1, D2, E and F · Read the two links

Put a dot on the row of the name. Its links pick out the subject
and the underscore in that order. The sentence about the
reference is owed exactly for a reference type. A borrow ending
there still has its own return and use link. Mark no fork or
join for this match. The label, both ranges and the absence of
any test before this arm distinguish this occurrence from a
discriminant read, an ignored copy and a last default arm.

**Stroke lemma.** A dot in a common stretch need not restore
any access. For each visit the outgoing stroke of this
occurrence has exactly the access of the incoming place,
including absence of a value or restriction by an outstanding
loan. A separate loan end can then change access. Meet over
the support of the dot. In `sometimes` the dashes persist
through the dot whichever arm was visited first in the
enumeration. Keeping just the state of the first visitor would
give a false answer after interchanging the arms.

Indeed the [writer](../src/steps/page/describe.rs) obtains
occupancy and the loans at the occurrence, then takes the
[same meet](../src/steps/page/model.rs) here as at a lower ring.
The [contract](../src/steps/audit/contract.rs) requires one word
at the right name and underscore for each observed event. Begin
with the right access for a present or absent receipt and apply
the independent loan restrictions, including one which passes
the dot. The [ink reader](../src/steps/audit/marks/branch/lane.rs)
requires the meet of the observed visits for each piece.
Checking supports, occupancy, both links, last uses and the
event order is unchanged in the two directions. One can
recover every occurrence from the visible dot and its links
on just these visits, even on one row with another operation.
There is no hidden choice of candidate to recover.

See the [history checks](mentions.rs), [page checks](page.rs),
[altered instructions and receipts](../src/steps/replay/tests.rs)
and [changed dots and links](../src/steps/audit/tests.rs).
