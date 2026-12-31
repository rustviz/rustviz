# What does P::new do?

In [factory](33/factory.rs), compare `P::new` with `plain`. Both
copy n into field 0, construct a P and move it to the caller. In
`build`, follow the move of first into last. Moving first once more
just before that statement would break it.

## One qualified path, one direct call

**The path supplies no implicit receiver.** Here the inherent
function belongs to a concrete local type. The
[source check](../src/steps/written/interface.rs) visits the
written impl type and checks for a self parameter. The
[instruction check](../src/steps/lowered/interface.rs) requires
the inherent impl and the same closed type. For P::new there is no
self parameter and no inherited obligation. For a method or bounds
on the impl, see [shared receivers](39-methods.md). Keep the ordinary
[interface](30-results.md) for the function itself. A caller can
use its signature even if its body needs a notice.

**A call transfers exactly its written arguments.** In
[own_box](33/own_box.rs), the first function returns a local
`crate::Box`. Only the second invokes the standard box operation.
The source walk uses path resolution. Replay reads the function and
actual operands from the call instruction. Link the entire qualified
name, also when written `Self::new`. [Issue 1781](../../rustviz-lib/tests/rv3_issues.rs)
checks that `other::String::from` keeps its qualification, moves
an `other::String` and leaves no destructor to run.

**A constructor supplies all the fields of one value.** In
[spellings](33/spellings.rs), `Self(text)` and `Self { tag, count }`
use the [construction rule](14-construction.md) after checking the
identity of the impl and the type of the expression. The head of the
first constructor has a function type. Counting it as a second build
would add an event. Bare `Self` for a unit struct can be a zero-sized
constant. For a store or return, [replay](../src/steps/replay/construction.rs)
checks the exact constructor occurrence, type and lack of fields.
A bare unit `Self` embedded directly in a call or field operand
is outside this step. There may be no separate instruction dating it.

## Where is the lifetime bound?

**The qualified path can carry the constraint.** In
[picker](33/picker.rs), a and b stay borrowed until the inspection
of q. The bound is on the function. On nightly-2026-05-01 the
compiler keeps a type annotation on the path `Choice::pick`.
For each early lifetime distinguish three variables.

| Variable | How to identify it |
| --- | --- |
| Actual | Substitution on the MIR function operand |
| Inferred | Same position in the annotation's inferred function type |
| Written | Fresh instance of the corresponding placeholder in the annotation |

The [edge check](../src/steps/replay/loans/calls.rs) requires the
same definition and impl type, and the canonical placeholders in
order. At the call, rustc relates actual to inferred in both
directions. At every point, including the entry before any call,
rustc relates inferred to written in both directions. Thus the
unique outgoing edge of the inferred variable at entry identifies
the written one. Check both directions everywhere. Require the
non-reflexive bounds between written instances everywhere, except
when the longer lifetime is static. The [two compiler routes](35-constraints.md)
explain why the annotation omits this implication. A bound in the
opposite direction is still required. Static keeps its shared identity. All other variables must be private to
this application, with exactly the required incidence.

At the call these equalities transport the declared bounds to the
actuals. The [selection rule](31-bounds.md) therefore applies unchanged.
[Erase just one edge](../src/steps/replay/loans/instance.rs) away
from the call, or add a shortcut at the call. Both changes preserve
the selected owners. Both must fail verification. The
[driver tests](associated.rs) also try the compiler edits and check
paths through an intermediate lifetime, static and reflexive bounds.
