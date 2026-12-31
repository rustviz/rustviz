# Which input does a method result need?

In [elided_receiver](39/elided_receiver.rs), compare lines 12 and
19. In `direct`, `y` can change before the copy of `z`. In `alias`,
`s` can change there. Both methods receive the same two types. Both bodies
return a literal.

## Determine the interface before the call

**The result lifetime is the name rustc resolved at the declaration.**
On nightly-2026-05-01, see `resolve_fn_params` and
`find_lifetime_for_self` in `rustc_resolve/src/late.rs`. With
`&self` the resolver sees Self and selects the receiver lifetime.
In `self: &A` the path resolves to the alias. Its definition differs
from that of S on the impl. The resolver clears that first candidate,
then selects the sole lifetime in y. This happens before type
normalization. The [source reader](../src/steps/written/interface.rs)
uses the resolved name on every outer reference, including the
output. The [instruction reader](../src/steps/lowered/interface.rs)
reads each type in the function binder. Early parameter indices and
late variables are mapped back to declarations. Require agreement
on the declaration graph and on the resulting input positions.

**The declaration includes the enclosing impl.** In
[impl_lifetime](39/impl_lifetime.rs), both versions of take return y.
Only Bound needs the borrow of s for a later use of r. The method
adds no predicate. Its parent supplies `'a: 'b`. Collect the parent
names and clauses alongside the method’s. On the other side,
`generics_of` counts parent parameters and `predicates_of` with
`instantiate_identity` visits the parent first. Compare every vertex,
input, output and declared pair under the [same correspondence](35-constraints.md).
The parent must be inherent on a concrete local type. Each predicate
must be an outlives relation between lifetimes. Every declared name
must occur in a reference type or a bound.
An unused parent name or a trait predicate on the impl still
excludes a call through that interface.

In [receiver_bounds](39/receiver_bounds.rs) neither declaration
alone is enough. A need for the result reaches `'out`, then `'middle`,
then `'long`. All three names are present at both applications. The
[definition check](../src/steps/replay/loans/instance.rs) reads
the universal regions in parent, item and binder order. It compares
the declared assumptions with the compiler's exported relation.
The [call check](../src/steps/replay/loans/calls.rs) instantiates
the inherited predicates with the actual function operand. Each
step of the chain requires its own evidence. The fact that both ends
include the same source line would be insufficient.

## Account for the receiver

**The receiver binding is the keyword self.** For implicit `&self`,
the debug span can include the ampersand, a lifetime and a comment.
[Find the token](../src/steps/file.rs) within that interval. Require
an immutable implicit binding in the first argument slot. For an
explicit receiver use the ordinary binding rule. Check its name and
position against the parameter pattern. [A receiver notice](43-headings.md)
belongs to the method whose receiver stopped this check.

**The receiver is the first argument.** For dot notation resolve the
method and check its first type against `&` of the impl type.
Evaluate the receiver before the written arguments. A named owner
needs exactly one shared autoref. A shared pointer supplies an
ordinary shared argument. In path notation the first argument is
already written. Both enter [one call rule](../src/steps/written/borrowing.rs).
[Replay](../src/steps/replay/mod.rs) reconstructs the inputs from the
actual operands in call order. The [outline](../src/steps/replay/outline.rs)
supplies one source interval for each position. Apply the
[bound rule](31-bounds.md) to every position, including zero.

With a unit call at the end of an inner block, finish the borrow
on the call’s last row. Its unit result leaves at the closing brace,
just as for [a qualified call](33-associated.md). The forwarding test
checks the two rows separately.

In [receiver_paths](39/receiver_paths.rs), select needs only `text`.
The caller can move d before printing z, even though v had to remain
usable long enough to call select. A method named as_str on Data
says nothing about the location of the slice it returns. Only the
[standard operation](38-views.md) gives that guarantee.

[Tests](receivers.rs) check the arguments, declared bounds and actual
applications. They compile edits to each candidate owner. The
[page tests](page.rs) follow the positions into the hover text.
A by-value or mutable receiver, a hidden reference in an aggregate,
a trait method and an unnamed temporary owner remain outside this rule.
