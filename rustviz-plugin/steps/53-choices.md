# Which reference does longest return?

In [longest](53/choose_reference.rs), follow the first leg of the
if to line 5. The function gives the caller a copy of x. Follow
the other leg to line 7 for y. Now follow result in main. Moving
either String before the print fails. Moving b after it works.
Putting another use of result below the move would make it fail.

## A · One address reaches the caller on each path

**Every leaf names a shared parameter.** The
[written rule](../src/steps/written/branches.rs) starts at the
function result. Accept only shared references and scalar inputs,
no intervening statements, and blocks, ifs and matches ending in
one such name. Tests can use scalar literals and names, reads
through shared pointers, calculations and scalar calls on shared
names. They can neither install a new reference nor keep an
argument across a choice. The ordinary pattern, path count, lane
and page limits still apply.

**Each normal walk assigns the return place once.** The
[instruction rule](../src/steps/lowered.rs) counts assignments
on each walk. The source is a shared argument, copied directly
or reborrowed once through that argument. A call destination
cannot supply this place. Ordinary local installations retain
their previous rule. In [saved](53/returned_bound.rs) two values
could reach the same local. That case remains outside.

**The result comes from the occurrence on the chosen arm.**
The [page check](../src/steps/audit/listing/fields.rs) follows
the path from the switch to the selected expression, through
the last block and any further choice. Resolve the name there
to a parameter with rustc. Require the read, the receipt from
that parameter's entry, the exact token, the complete operand
and the transfer to the caller. In [middle](53/three_inputs.rs)
two paths use a. The occurrences on 13 and 17 remain distinct.

## B and C · What the signature requires

**The selected address reaches the promised lifetime.** Compare
the local regions of the parameter and return place, even when
they have the same universal lifetime. In pick the bound
`'b: 'a` permits the first arm to return x. Here rustc makes
a shared reborrow. Check both edges at the assignment in the
[compiler walk](../src/steps/replay/loans.rs). The second arm
needs one direct edge. Each local region is equated to its own
signature lifetime. Check that the input outlives the result
by identity, declared bounds or a static input. Neither route
borrows a local owner.

**The caller still needs every required input.** Apply
[the signature rule](31-bounds.md) at the call. There is no
branch selection at this point. Both inputs to longest are
required. In [the test](chosen.rs), inserting `let b = b;`
before the print is refused and after the print is accepted.
Using the same name here leaves a value for the later move.

## D · The star and the arrow mean different things

On line 4 of [larger](53/larger_number.rs), both starred dots
copy numbers for the calculation. Only one address is copied to
the caller on each leg. In flag, rustc copies the Boolean to a
temporary before dispatch. In number, the switch copies through
the parameter itself. Require the same place in the preceding
mention and the switch, with a single dereference of a shared
input and a scalar test. The [two switch readings](../src/steps/lowered/flow/cases.rs)
use the tested type for their case labels.

**Each visible dot owes the same kind of access on every visit.**
The [check](../src/steps/audit/marks/branch.rs) reads the access
from each event. A missing star, a star on an address copy or a
different selected name in both readings prevents publication.
See [the changes tested](../src/steps/audit/tests.rs) and
[the underlines](page.rs).

This step adds no borrowed local result of a choice, mutable
return, arm binding, or loop. The drawing describes each path
if reached. The reader need not predict the value of a test.
