# Where does the result arrive?

In [direct](119/receiving_place.rs), `pick(&name, t)` can return an
address from its first input. Its second input lets it print the title.
Read the two ways through the caller.

| Question | Then | Else |
| --- | --- | --- |
| What address does `shown` get? | The result of `pick` | A copy of `t` |
| What requires `title` at the print? | The lifetime of `shown` | Its value |
| What does `pick`’s signature require of its result? | It keeps `name` borrowed | No call on this visit |

The first row follows the selected address. The second also has to
account for **every way to fill the same place**. A loan reaches a
later requirement only along an unbroken interval from its issue.
The third row uses the function signature alone.

## Where two intervals touch

Giving `t` to `pick` needs its loan until the call completes.
On this visit the call writes [directly](119/receiving_place.rs)
into `shown`. Its output place needs the loan through the other way
to fill it. Both demands include the return instruction. The events
`Complete`, `Call` and `Write` keep separate roles on the page. Allowing
a break between the first two here would end the borrow too soon.

In `reversed` the call comes second. On this compiler its address
goes to a separate place. Rust then reborrows through that place
into `shown`. No other arm supplies the call's private output. The
title loan can end at the call on this visit. A later requirement
after a gap cannot revive it. In `typed` this happens even in the
first arm. Read the typed adjustments on each expression. Arm
number, the presence of braces and the spelling of the type are
insufficient to infer the storage.

## Finding the place

[Step 96](96-arguments.md) follows delivery to the final consumer
from the outside. For the place a call fills immediately, walk
**from the call out**. Stop at the first boundary below.

| Enclosing operation | What receives this value? | Other possible inputs to its lifetime |
| --- | --- | --- |
| Unadjusted block tail or chosen arm | Pass the question to the enclosing expression | Its alternatives can use the same place |
| Reborrow, slice conversion or hidden index result | Private input to that adjustment | Only suppliers of that input, including choices inside it |
| Initializer | New binding | All assignments to the binding |
| Assignment | Private right operand, moved into the target after evaluation | Suppliers of this right operand |
| Direct argument | Storage for this argument position | Suppliers of this argument |
| Return | Caller’s result place | All returning ways checked against the declared promise |
| Discard | Unused result | Only suppliers of this expression |

These rules compose. For example, in `nested` the adjusted inner
choice has its own receiving place shared by both inner arms.
In `local` a bare match arm supplies the assignment temporary.
`pick("Ada", t)` returns an address with no local issue at all.
The lifetime of its output can still require the title.

The [typed reader](../src/steps/written/result_places.rs) sees
adjustments before enclosing expressions. For each place, union
the supplying names of all possible tails. Descend through a call
only at positions its signature requires. A direct borrow has its
own issue. A read or reborrow through a name can bring further
issues from the [whole-body transfer graph](../src/steps/values/choices.rs).
A path contributes only its own issued loans to that graph.
The [instruction check](../src/steps/audit/witnesses/holders/lifetimes.rs)
starts from the compiler local defined by the call or consumed in
an argument position. It follows definitions backwards across all
normal ways, using the instantiated formal regions. It reconstructs
[the overlapping intervals](../src/steps/audit/witnesses/holders.rs)
independently of the typed reader's table.

## Even without a choice at the call

In [binding](119/other_assignment.rs) `p` can get `r`, and `q` can
get `p`. So `q`’s lifetime can require the loan of `b` even after
`p` gets a new value. The call to `first` puts its result straight
into `q`. Moving `b` before the `if` gives E0505. In `temporary` the
call fills a private operand of the assignment. The same move
before the `if` is allowed. [Try both edits](result_places.rs).

## A place can wait for a later argument

In [quiet](119/saved_place.rs) choose both literals. The first
argument place could also have received `t`. The second test can
still need `t`, so the loan lasts long enough to reach the first
save. At the line before `let n`, neither chosen input carries this
address. The lifetime of the first temporary still requires the
loan until `wait` completes. Rust rejects moving `title` on that
line and accepts the move after the call.

Keep the [selected suppliers](109-arguments.md). Charge a private
place only for an issue still unaccounted for at this call. A
later selected use can pay for the end. At a break, prefer the
names and selected operands whenever they already explain that
loan. In `earlier`, `t` in the second position supplies the only
actual occurrence on the first way. A lifetime alone adds no
arrow from the other arm. In `both` the first argument can pass
the requirement on through the result.

## One call inside another

In [last](119/inner_arguments.rs), the first input to `show2` has to
wait. The first input to `longest` has to wait too. The `match`
gives one argument to `pick`. Its result goes to `longest` and
that result goes to `show2`. Only the last call uses the address
of `name`. Taking `name` inside the match would break that use.

* [In the text](../src/steps/written/branches.rs) a call can
  itself be a whole written argument. Apply the same rule to its
  arguments. Compose successive sets of visits by multiplication
  and reuse the lanes after each join. A calculation or a block
  around the call still has its own work and stays outside this rule.
* [At a switch](../src/steps/replay/loans.rs) take a private
  address needing to cross it. Its last use must be at the
  instruction consuming that exact local in that formal position.
  A later operand at that instruction has to cover the whole choice
  in its source span and receive its value after the switch.
* [On each visit](../src/steps/audit/contract/basis/coverage.rs)
  walk the later input edges back through calls. A save covering
  the choice must supply one of them. Each step has a strictly
  earlier event, and going before the test fails. This check
  does not use the span of any compiler operand.

In `count` a number goes through the inner call. The earlier
address waits just as long. In `incoming` a reservation to
change `note` still allows `note.len()` while the inner call
is choosing an argument. Only the outer call activates it.

## Moving a returned mutable reference

In [update](119/moving_the_result.rs) the result of `bigger` requires
both mutable loans. On the second way Rust moves `top` to a private
place and reborrows through it for `best`. Each adjustment belongs
to the operand it follows. [Trace](../src/steps/replay/loans/relations.rs)
that operand back through its selected receipts, reborrowed bases
and contributing call inputs. Demand exactly the public loans and
the private links already issued on this chain at the definition.
A link belonging to another occurrence or a later adjustment
cannot supply it. In `twice` the second move can need both links.

The [tests](../src/steps/audit/tests/paths/result_place.rs) alter
both histories alike. They shorten a connected demand, bridge a
real gap, change the private place and attribute each of two
reborrows to the original call. They also change the words to
claim that `pick`’s signature requires the title.

## When a call borrowed through a pointer

In [pointer](119/moving_the_pointer.rs), `m` holds a mutable
reference to `a`. The call `m.as_str()` borrows `*m` immutably
and gives the view to `t`. It needs two loans, the one for `*m`
and the earlier one for `a`. The unused view’s borrow ends on
L9. The move on L10 answers a different question. What would
prevent using `t` again?

| Later action | What happens if we try to use the view afterward? |
| --- | --- |
| `let k = m;` | Moving the pointer conflicts with the loan of `*m` on this installation of `m`. |
| `*m = String::new();` | Replacing the referent conflicts with that same loan. |
| `let k = a;` | Moving the owner conflicts with the earlier loan for `a`. |
| `m = &mut b;` | This write installs another pointer. A later write through the new `m` can change `b` while the old view of `a` remains usable. |
| `m.len()` or another shared view | A read or shared borrow permits the shared loan. Such an access would obstruct an exclusive loan. |
| `m.push('!')` | Reservation still allows a shared loan. Activation requires exclusive access to the referent. |
| `let u = &mut *m;` | An immediate mutable borrow obstructs both shared and exclusive loans of the place. |

**One test per loan.** Take every issue required by the address
and every ancestor of each issue. For each, find the first
incompatible access on the same installation before the reference
being queried goes away. A new pointer in the slot ends the search
through that slot. A pointer going out of scope does the same.
Losing storage for an owner is itself a conflict. Keep the first
obstacle across all these loans, and keep all the individual ones
for the [test of a proposed edit](67-carriers.md).
A plain reborrow and a result of a call use this same test.

The [source walk](../src/steps/values/carriers.rs) discharges
pending issues in event order. The [instruction walk](../src/steps/replay/loans/invalidations.rs)
checks rustc’s invalidations at their actual instruction points,
including reservation and activation. The [contract](../src/steps/audit/contract/basis/conflicts.rs)
scans backward from each incompatible access, stopping at a write
of a new pointer. These independent checks of the rule also work
when the value was returned by another call.

**Two places in one sentence.** “m moved on L10” names the place
of the later action. “By as_str’s signature, using t would keep
what m points to borrowed” names the place of the original loan.
A signature is cited only for a direct requirement of a written
call. In `original` the move affects an ancestor. In `maybe` a
subscript supplies the result. Neither cites a signature. In
`several` the result also requires `b`, even though `m` moved.

[Check each place](../src/steps/audit/contract/loans/conflicts.rs)
at its own event. The [statement check](../src/steps/audit/contract/statements.rs)
goes back from the current receipt to the implicated issue. The
[join](../src/steps/audit/contract/conclusion.rs) and the
[sentence reader](../src/steps/audit/speech.rs) use that issue’s
place for membership in the result’s requirements, and the other
place for the change. In `either`, one arm moves `m`, the other
replaces `*m`. [Tests](../src/steps/audit/tests/answers/returned.rs)
exchange these places, including changing the loan and the words
together. [Compiler edits](result_places.rs) check both sides of
the first three actions and the new pointer in `rebound`.
