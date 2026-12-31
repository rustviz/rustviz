# Which way does a lifetime bound work?

In [direction](31/direction.rs), both functions return x and both
declare `'a: 'b`. Try changing y before copying p and before copying q.
Only the first edit fails. In both places changing x fails.

## Select the inputs

**A bound can carry demand from the shorter lifetime to the longer
one.** Keep the closed types and single ordinary path of
[reference results](30-results.md). Add lifetime parameters occurring
only in the result or bounds, bare `'static` references and outlives
bounds between lifetimes, including in a where clause. Continue to
exclude type or const parameters, type predicates, explicit lifetime
arguments on the call and lifetime annotations on local slots.

Make a vertex for each formal lifetime. Repeated occurrences have the
same vertex. For `'a: 'b`, add an edge from a to b. A must include all
of B's points, so a later use requiring b also requires a. Follow
zero or more edges.

* An input reaching static must already be valid for static. Even a
  call statement needs that, and a result use adds nothing there.
* Of the remaining inputs, select exactly those reaching the output
  lifetime. If the result is a ground value, select none.

Static itself outlives everything. After the first test no remaining
input can reach it, so its implicit outgoing edges cannot change this
answer. In [permanent](31/permanent.rs), x moves before the result of
`fixed` is used. That result has no requirement on x. The caller can
also ask for a reference valid for static from `text`, which has no
input. Both calls still have a result to show.

## Compare the two readings

**Both readers must select the same input positions.**
The [source reader](../src/steps/written/interface.rs) identifies the
outer references by their resolved lifetime declarations and reads
the bounds on those declarations. It walks forward from each input.
The [instruction reader](../src/steps/lowered/interface.rs) reads
the declared type and instantiated identity predicates, including
any parent. It walks backward from the output and from static. An
early parameter is indexed in the item arguments, a late parameter
in the signature binder. Elision has already been resolved. Ground
referents have no further region to relate. No higher-ranked,
projection or type obligation is accepted as an outlives bound.
[Step 35](35-constraints.md) additionally compares each vertex and
direct edge and checks the bounds of functions and calls without
any reference values.

**At the definition the bounds are assumptions.** On the pinned
compiler, `UniversalRegionsBuilder` allocates static, the item's
lifetime arguments, its binder regions, then the body region, in that
order for these functions. The [boundary check](../src/steps/replay/loans/instance.rs)
compares the universal inventory and exactly the non-reflexive
`known_placeholder_subset` facts. Static outlives every region,
each outlives the body, and the rest come from the stated bounds.
Each reference parameter and the return slot must have both equality
edges to the right universal. The compiler checks the return for every
allowed choice. In [promises](31/promises.rs), `pair` can therefore
return y. The two formal regions still have distinct declarations.

**At a call the bounds are obligations on this instance.** The item
constant supplies fresh early arguments and imposes the instantiated
predicates. Subtyping the actuals and the destination supplies the
input and output edges as in step 30. Read the early arguments from
the MIR function item. Match each late region to the actual operand
edges by binder position. Require distinct, private instances. Check
every required edge at Mid for these free functions, including
edges touching static. For a qualified path, see the
[annotation rule](35-constraints.md). For every
private vertex check the entire incoming and outgoing incidence in
`subset_base`. This includes a region with no corresponding operand.
A missing edge or a shortcut fails even if the computed set of
borrowed owners remains unchanged.

In [through](31/through.rs), the two calls use disjoint instances.
The intermediate lifetime has no argument of its own. Follow the
edges through it. A later use of q requires all four loans on three
owners. Keeping the direction and taking the set of visited vertices
also handles cycles and repeated paths.

## Why the same drawing rule works

**Eliminating the private vertices leaves just the selected
dependencies.** For a new result use, trace demand from the result
destination through the actual [call constraints](../src/steps/replay/loans/calls.rs).
The only incoming paths to this instance start at arguments, static
or the instance itself. The only exits go to the destination or
static. Static cannot receive a local loan in an accepted program.
A cycle introduces no source of its own. Thus an additional use needs
exactly the local loans contributed by the selected operands.
Every operand is still needed up to the call. No point between the
private edges can hold an insertion.

This proves the one new case for the keeper, release and loss rules
of step 30. The page follows those same rules and links each selected
position. [Tests](bounds.rs) compare both sides of a bound and edits
at the original breaks. The [negative checks](../src/steps/replay/loans/calls.rs)
also remove a universal assumption and substitute a shortcut at the
call. Compiler references are to nightly-2026-05-01,
`rustc_borrowck/src/universal_regions.rs`, `type_check/mod.rs`,
`type_check/free_region_relations.rs` and `constraints/mod.rs`.
