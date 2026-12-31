# What did the call actually require?

In [first_or_second](35/first_or_second.rs), the function returns A.
Only b has to stay borrowed until printing. Try moving b before the
print, then after it. A signature can require a loan without
identifying what a returned reference points to.

## Compare the declarations

**The two readers must agree on each lifetime vertex and each direct
bound.** Give each lifetime parameter its declaration index within
the crate, including an elided parameter. Give static its own name.
For the function and every local callee compare the parameter set,
the vertex at each reference input and output, the set of direct
ordered pairs, and the selected input positions.

The [source reader](../src/steps/written/interface.rs) uses the
resolved names in HIR, including declarations that appear only in
bounds. It follows bounds to shorter lifetimes. The [instruction
reader](../src/steps/lowered/interface.rs) uses the item arguments
and the late binder. It follows predicates to longer lifetimes.
An early index looks up an item parameter. A late index looks up a
named region declaration in that binder. The compiler keeps the
declaration identity even after elision. [Agreement](../src/steps/mod.rs)
therefore compares the edges before taking transitive closure.
Repeated pairs count once. Reflexive and static bounds count too.
Replacing a → b → c with a → c on just one side fails even when the
selected positions do not change.

**The assumptions and applications are checked even for ground
values.** [ground_bounds](35/ground_bounds.rs) has a function with
no arguments and another returning an integer. Each still has two
lifetime parameters and an obligation. [Replay](../src/steps/replay/loans.rs)
always checks the universal inventory and assumptions at entry.
At each local call it checks the [actual instance](../src/steps/replay/loans/instance.rs),
including any variables without operands. Empty reference input
and output lists imply an empty selection. They say nothing about
the bounds.

## Find the obligation

**A direct literal supplies its own operand region.** Compare the
three calls in [literals](35/literals.rs). An operand may occupy
a temporary or be a string slice constant at the terminator. In the
latter case, match a constant on the source side, require a shared
reference to str, and read the region from that MIR constant.
Its only edge goes to the formal at this call. It is private to the
operand. There is no local to read and no loan of a local owner.
The [call check](../src/steps/replay/loans/calls.rs) binds that
formal and verifies the result edge just as for a saved argument.
Returning or discarding the result changes neither check.

**Check the recorded self type of a qualified program call.**
When HIR retains a self type on the path, the
[source check](../src/steps/written.rs) requires that recorded type
to be closed. It may still be a projection, as in `<<S as T>::A>::f`.
An elided lifetime of an alias can also have disappeared already.
In [P::f()](40/tied_inputs.rs), `type P<'a> = S` leaves just S.

For a function operand with both an annotation and early lifetime
arguments, [replay](../src/steps/replay/loans/calls.rs) separately
requires a closed self type there, normalizes it in the caller and
compares with the inherent impl type. This check applies to that
annotation. It makes no assertion about every token of the qualifier,
about a call with only late lifetimes or about an operation such as
the standard String::new. Keep the constraints on f itself.
[Three spellings](constraints.rs) have the same two required owners.

**Static already outlives every choice of a lifetime.** In
[static_bounds](35/static_bounds.rs), compare `free` with
`S::local`. On nightly-2026-05-01 the function operand takes one
of two routes in `rustc_borrowck/src/type_check/mod.rs`,
`visit_const_operand`.

* Without a path annotation, the predicate goes into a query at
  the call. Its free regions, including static, are replaced by
  variables. The returned constraint restores their identities.
  Require the edge at the call.
* With an annotation, rustc checks the path at all points. The
  query starts with the item and its arguments. It instantiates
  the predicates inside the query, so a static in the declaration
  is still static. `make_subregion` discards `'static: 'a`. Require
  both path equalities as in [step 33](33-associated.md), and each
  remaining bound between the written variables at every point.
  In particular `S::forever` still needs the reverse edge to static.

Both routes discard reflexive constraints. Check the exact incidence
of each private vertex on its route. The omitted implications are
identities or start at static. Following them cannot add a local
owner after the [permanent input test](31-bounds.md). The declared
graph and the instance must therefore select the same positions.

The compiler paths are `rustc_hir_analysis/src/hir_ty_lowering/mod.rs`
(`lower_resolved_lifetime`), `rustc_infer/src/infer/canonical/canonicalizer.rs`,
`rustc_trait_selection/src/traits/query/type_op/ascribe_user_type.rs`,
`rustc_infer/src/infer/region_constraints/mod.rs` and
`rustc_borrowck/src/constraints/mod.rs`.

## Check what the reader sees

**Receiving a shared parameter copies the reference.** The [caption
check](../src/steps/audit/captions.rs) reads the verb, the receiving
name and the type independently of the writer. It distinguishes a
slice supplied by the caller, a known literal and a result supplied
by a call. The [driver tests](constraints.rs) also check what happens
when the owner of a required loan moves before a later result use.
The edits at a gap concern the existing binding. Shadowing it with
a different reference can change which signature requirements apply.
