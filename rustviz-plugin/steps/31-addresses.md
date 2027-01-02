# A first address from a choice

In [one and two](31/one_or_two_writes.rs) `r` has a column
before the test and each leg gives it an address. The code has
one left token for the first choice and two for the second.
Can we insert a use of `r` just after the borrow inside the
arm? In `two` there is a break after each assignment. In
`one` the address is the result of the whole arm. There is no
statement position after that result. By the next break `r`
has received its value.

The [general rule](67-carriers.md) now covers this case. The
specialized checks described here are in `written/branches/fresh.rs`
and `lowered/paired.rs` at `980af6043`.

## The rule

Keep the earlier classes, including [30](30-arguments.md).
Extend just the two fresh alternatives of [28](28-fresh.md).

* The boolean and two String parameters may occur in any order.
  As before the test reads the boolean. Each arm borrows one
  of the Strings. The choice of owner is independent on each
  arm, even when one arm takes the other String by value.
* A result previously written as the initializer of the
  single fixed `r` may instead be the right side of its
  **first assignment**, immediately following `let r;` or
  `let r: &String;`. Keep the same required unary use.

So [an earlier pointer or another installation](31/previous_address.rs)
is still outside this rule. The recognizer
checks the statements and the result of each arm. A call
spending the other String can follow a completed assignment
within an arm. In the new form such a call must precede the
address. Each arm must end in a direct immutable borrow.

Number parameters in token order as usual. Permutation is an
isomorphism of the local names and all tests of identity up
to the final exits. At exit **recompute** the order from the
parameter list. The order of the two Strings in the source
decides their relative destruction order where both remain.
The instruction test checks the actual ordinals and the
ordinary drops. All remaining arguments use only the identity
and mutability of each input, never a privileged ordinal
for the test.

## A · What the arrow covers

In [first](31/first_pointer.rs) what does the borrowing
arrow into `r` mean? This arm supplies this address to this
binding. It covers a chain of transfers. The arrow is dated
at the issuing expression. The actual named write has its
own compiler location, as for the coerced initializer of 28.
We give a precise criterion under which the chain pays for
one public delivery.

**Lemma.** On each visit the interval from taking the address
through the write of `r` has no other public action, no
intervening inspection of the address, no destruction and no
statement break. The destination is empty until that write.
Exactly one use of the chosen address reaches the write.

In the [source walk](../src/steps/values.rs), the declaration
first introduces the fixed name empty. The test reads only
the boolean. Any move and call end before the borrowing
expression. Its owner is present. There are no declarations
inside the arm, no old value in `r`, no aggregate to finish
and no test temporary needing drop. Only a result can end
the arm. Nothing may be inserted after a non-unit tail.
Each delivery can therefore be contracted to the same two
public actions as in the initializer, issue and installation,
with the selected result attached to the latter.

For the instruction half, work on the pin in Rust 2024 and
ordinary returning evaluations as before. An assignment of a
chosen value first prepares an operand, as in 29. Here the
operand holds a shared address. Along a selected arm,
following the reference destinations gives the chain of 28,
up to and including the local `J` written on both arms.
The shared coercion to an annotated type can occur even
**after** those two definitions. The assignment ends with
a move of the resulting anonymous pointer into the named
local. The move here is an instruction on a temporary.
It does not move an owner's String.

For example, in [give](31/common_address.rs) the two visits
write the same anonymous local, the common code reborrows
through it into another, then moves this latter value to
`r`. In `first` the common code can instead start by ending
storage for the anonymous boolean used in the switch. It
has no destructor. These are precisely the extra possibilities
from the ordinary boolean test, shared coercion and lowering
to an assignment operand.

To see why the destinations agree, start at the final call
as in the check of pairs.
Require the last reference destination to supply its sole
operand, the preceding one to be the named local and the
entire suffix strictly after `J` to agree across the two
walks in both local numbers and actual instruction positions.
Require a single chain with no repetition on either walk.
The first source must be a String root, every subsequent
pointer comes from the preceding one. The two definitions of
`J` and the instructions producing them must be private to
their respective arms.

[Replay](../src/steps/replay/control.rs) finds the physical
join independently. A named store associated with a selected
reference result on the right of an assignment requires the
empty declaration. Walk the **entire** common interval from
that join through the receipt. Permit storage end only for
the anonymous boolean moved into the switch, at most once.
Match the intervening destinations in sequence with the
common chain, requiring each intermediate transfer to be a
shared reborrow through the immediately preceding pointer.
Require the final move into the right named place at the
span of this assignment. The first common place cannot be
the named one in this case. The earlier initializer still
allows a direct definition on each arm or common reborrows
only. In both cases require the issuing action immediately
before the receipt in public order and follow the unconsumed
operand through the transfer. This proves the instruction
half of the lemma.

Include the delivery in the arm's event interval only after
these checks. Compare the actual source token of the address,
the issue, target, selected expression and ordering as in 28.
Retain the physical join and the instruction point **after**
the named write in the proof of the edits. Ordinary drop
accounting still distinguishes the leg which spent the
other String. This finishes A.

## B and C · A visible empty name

At any editable break prior to the assignment or inside its
chosen result the name `r`, if in scope, is empty. Reading
or copying it therefore fails. An independent write there
would encounter a later write of a fixed name on at least
one arrival, in fact on every continuation of that break.
There is no route out by early return. This proves the
additional negative answers, including before the literal
address on its own leg. After the common write, the operation
on `r` at the unary call supplies the required use. Any new
use after that call is checked exactly as in 28.

For the compiler frontiers, no break can be in the contracted
chain by the lemma. The last possible cut on a leg precedes
the issue. The first one after the assignment has as lower
bound the actual point of the common write on both visits.
Even an anonymous reborrow in the common block therefore
cannot leave `r` uninitialized at that cut. The checks on
the active roots, support and brackets are unchanged.

For loans the extra anonymous destinations add only forward
edges from a pointer to a shared reborrow or a copy of the
same address into the holder. As in 28 there is no input
region or other use generating a return constraint. Every
destination from `J` onwards must have **both** issuing
ancestors in the region graph, including each new intermediate
local. On a single visit only the selected issue supplies
the actual contents. The reader checks both projections and
the union against the compiler cursor. In particular there
is no new generator on a common prefix and no operation on
the issuing owner while its address is being forwarded.
The single-edit argument of 28 now applies verbatim to each
owner. In [choose](31/spend_the_other.rs) both Strings may
have moved. Below the join only `r` gives access to the
selected String. In [same](31/twice_the_same.rs) both
issues concern the same owner, so the other name may
receive a new value even before the call.

## D1, D2, E and F · One left token

Use the existing empty column up to the choice, and split
that column. The first arrow in each arm that supplies the
address links the owner and the **left token of the
assignment**. The named destination is the same on both
ways. It becomes the demanding holder at delivery. The
coloured connection past the lower ring summarizes the
result on the way to the next answer. There is no claim
of an insertion between the selected address and the
actual installation.

This is why the drawing can use the arrow of 28. In
[29](29-stored.md) a local drop can intervene even when the
destination stays empty. There the extra event separating
supply and receipt remains visible on the grey stretch.
Here no such event or break can separate them. There is
also no use of the old holder to explain. A condition, a
move of the other input and all breaks still retain their
order. In particular a claim of occupancy at any earlier
break in the arm would fail the inverse.

For the inverse use the empty declaration to require the
incoming stroke and both rings. In the initializer the
same rule requires just the lower ring because the first
change is the delivery itself. Read both endpoint names,
each issue site, the two selections of the assignment and
the possible and certain answers under the original support
sets. Apply the return argument of 28, including the two
tips even for one owner. The two links at the supply, the
unbroken checked chain and the answers on either side
recover the occasion prescribed above.
See the [compiler comparisons](paired.rs), the
[altered chains](../src/steps/replay/tests.rs) and the
[underlines and intervals](page.rs).
