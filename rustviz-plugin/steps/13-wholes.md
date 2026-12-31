# A whole value in one place

Start with [tickets](13/tickets.rs). On line 14, `first` loses a
Ticket. There is no triangle. On line 20, `q` keeps a pair.
In [parcels](13/parcels.rs), the pair in `p` on line 40 moves to a
temporary and the temporary drops. Three different histories arise
from the same one-name statement.

## Which functions?

Use the [straight path](1-membership.md), [blocks](8-scopes.md),
[operations](9-operators.md), [shared calls](11-calls.md) and
[standard formatting](12-formatting.md).
Extend ground types and admit two ordinary library calls. **Every use
is of the whole thing.** This part can receive a pair from a parameter
or a call. [Constructing one from its inputs](14-construction.md) is a separate
extension.
Reading a field, even by copy, dereferencing a box, indexing and
patterns taking a value apart are outside.

* Add nonempty tuples, local structs and local enums. A local
  definition has no parameters, predicates or destructor of its own
  (synchronous or asynchronous). Visit every field of every variant,
  including private and unchosen ones.
* Add the standard `Option<T>`, `Box<T, Global>` and `Vec<T, Global>`.
  Follow T. Stop at the library representation, as for String.
  Identify these definitions and the allocator by rustc's language
  or diagnostic items. `Box::new` takes the element by value.
  `Vec::new` has no operands. A type alias such as `Shelf` in
  [shelves](13/shelves.rs) works. A same-named associated function
  has no such privilege.
* Require a closed, sized type with a finite inhabitant at **every**
  visited node. The permitted leaves are the earlier ground types,
  including `()`. No references inside data, arrays, pointers,
  unresolved projections, opaque types, unions, user generics or
  other foreign representations. A shared `&T` can refer to any
  ground T, under the existing [single-installation rule](10-shared.md).
  Results still cannot be references.

Apply the test to the actual types after transparent alias expansion,
including intermediate expressions, inference and called interfaces.
Keep the written restrictions on the body and signature too. For
instance, erasure through an alias cannot hide a const block.
A callee outside the drawing language can have a suitable signature.
We claim a result only on successful return. The decisions on either
side of such a callee are independent.

[The type test](../src/steps/whole.rs) interns each compiler type.
Treat variant fields as a product, variants as a sum, Box as its
one-element product. Seed primitive leaves, String, empty products,
Option and Vec. Repeatedly enable a product whose last outstanding
field has become possible, then its sum. Soundness follows by building
a finite value tree at each enabling step. For completeness induct on
such a tree, applying the rule at its root after its immediate
subtrees. This is a statement about data shape, independent of privacy,
available memory or termination of any particular constructor.
Well-formed sized layout is a compiler premise. `List` qualifies via
`End`. `Cycle` has no seed. Even `Vec<Empty>` fails the test on its
argument in [whole_limits](13/whole_limits.rs).

Charge each distinct type, local variant and product field once per
type graph, up to 4,096 units (a wrapper's argument is an edge to a
type, with no private fields charged). Bound a ground spelling by 512
UTF-8 bytes. A small graph of tuple aliases can spell an exponentially
large tree. Stop expanding at nominal names and stop at the first
excess. These give measured type limits in addition to the existing
row, grid, use and path limits. The two library calls count like any
other call.

## A · What moves and what drops?

Fix the same successful compilation, compiler, flags and ordinary
successors as in the [instruction argument](3-instructions.md). The
following three questions are independent inputs to that argument.

| Question | Evidence |
|---|---|
| Does a read take the receipt? | Absence of Copy in the typing environment, checked against the actual operand on the named place |
| Could destruction be due? | `needs_drop` on the type |
| Is it due for this receipt here? | An ordinary whole Drop retained by rustc for this place at this position |

[Source](../src/steps/written.rs) uses rustc's
`type_is_copy_modulo_regions` and `needs_drop` in the body's
non-body-analysis environment. The [instruction reader](../src/steps/lowered.rs)
asks the [same classifier](../src/steps/whole.rs) about the actual
local types in the empty environment and checks whole locals in
the post-analysis environment as well. The type graph, its closed
and inhabited fragment, and the spelling of a definition are shared
premises. Comparing two uses of this code cannot establish those
premises. They rest on the argument above and the positive and
negative examples below. For transfers and destruction there is
further evidence in the actual operands and the retained drops,
where those operations occur.
There are no free parameters, projections or region-dependent
obligations left to change those answers. A declaration correspondence
checks types including local definition indices, declaration tokens
and binding modes. By the builder's operand rule
(`rustc_mir_build/src/builder/misc.rs`), a named by-value read copies
exactly when the type implements Copy. A Move from scratch can carry a copy.
The absence of a destructor says nothing about Copy. See Ticket,
a zero-sized Stub and the compiler-checked manual Copy example in
[the tests](wholes.rs).

Here and below compiler paths refer to nightly-2026-05-01,
`f53b654a8`. Assume rustc's standard library identities and contracts,
analysis MIR, borrow facts, queries and drop passes. In
`alloc/src/boxed.rs` and `alloc/src/vec/mod.rs` the two new calls
return the global container of precisely their type argument. Check
the resolved callee, instantiated inputs, actual operands and
destination. Preparation and transfer are ordinary call operations.
The new calls supply no reference inputs or output. Neither reading
makes a claim about an allocation in the callee.

**Prefix invariant.** A named slot has no receipt, has its most recent
receipt, or has lost it at a particular move. Every outstanding
non-Copy occurrence in this frame has one location, possibly a pending
operand. Copy makes a separate occurrence. Move takes the present
receipt, including for a zero-sized type. Block tails deliver under
the previous destination rule. A call consumes its distinct saved
operands and on return supplies one new occurrence, even when the
callee can return an input unchanged. Returning through `_0` ends the
obligation in this frame. These cases preserve the invariant in
[the interpreter](../src/steps/values.rs) and, following each actual
operand from its definition, in [replay](../src/steps/replay/mod.rs).
The latter consumes a scratch once. It checks the actual by-value mode
at the name, independently of that final consumption.

The rule also applies at a statement end. The source enumerates
discarded whole expressions in completion order. Independently, the
instruction walk observes a remaining anonymous value at a retained
Drop or at StorageDead. It matches the supplying event within the
corresponding statement. Only a type without glue can finish by the
second route. It records `Unused` even for an unused copy. There is
no new use of the old name at the semicolon.

**Drop lemma.** On the ordinary chain, for each public root needing
glue, all tracked subpaths agree on initialization. They start
together. A deep assignment or successful call result fills them all.
A whole move or drop clears them all. No user projection, discriminant
test, ordinary join or rejoining cleanup can introduce a difference.
Thus at a candidate the old value is definitely present or definitely
absent. In `rustc_mir_dataflow/src/move_paths/builder.rs` and
`rustc_mir_transform/src/{elaborate_drops,elaborate_drop}.rs` this
leaves static and dead ordinary drops. Flag writes on behalf of unwind
paths do not change the conclusion. The builder schedules candidates
for the remaining full temporaries, replaced values and exits with
glue (`builder/scope.rs`). The original [scope tagging
check](../src/steps/replay/runtime.rs) compares each survivor, place
and position, then replay checks the occupant. This accounts for the
two drops of `pairs`. In `empty` a take before refill eliminates the
old drop.

A triangle denotes **one whole operation** conditional on reaching
it. Glue is a separate body. In particular, dropping a value of type
`Option<String>` can select None and do nothing inside. An empty Vec
and a box of a zero-sized type need no allocation to free. The page
promises no element order, payload destruction, deallocation or
unwind-only action.

An overflow scratch can have the very same type as `coordinates`.
Only the [complete check sequence](../src/steps/arithmetic.rs) can
consume its projected flag and payload. Its definition, uses, operand
copies, assertion and absence of other mentions still have to match.
A public pair travels unprojected. Neither a new whole type nor a
user-defined trait implementation enlarges the scalar operators or
String methods. At step 13 the formatting operand test remains on
the preceding types in both readers, including through a shared
reference. [Step 15](15-printing.md) extends the formatter argument
to every admitted whole. Producing a String with
`format!` and passing it to `Box::new` does use both rules. The
formatting sink consumes its reference arguments before the resulting
String moves to the box call. Its private tuple and borrow of an
array remain entirely within the checked expansion.

## B and C · Which edits work?

Use the same [statement cuts](2-values.md) and one selected binding.
Preserve the types, resolutions, compilation context and suffix.
Consider a separate edit in each question. Use a fresh-name binding
for a by-value read, a one-statement shared or mutable borrow, and
`x = w;` for assignment with a fresh independent input w of exactly
the required ground type. The assignment must reach the store.
`x = Some(return);` is a different question. Ignore lints, resource
limits and unrelated failures.

A read or shared borrow requires fullness. A mutable borrow also
requires mutability and no live loan. A non-Copy take requires fullness,
no live loan and no later demand for this receipt before refill or
end. Assignment requires freedom from loans and either mutability or
the unique initialization of a fixed binding, including the untouched
suffix. A moved binding has already been initialized. The first
missing input, conflicting access or second initialization proves
necessity. These reasons can coincide. Taking `a` just above line 11
of tickets conflicts both with `r` and with the later take on line 12.
Conversely the fresh statement's borrow dies within it. A permitted
take can remove a later drop but no required read. A permitted
assignment creates a whole receipt and cannot smuggle in a loan.
The same induction, restarted after this statement, supplies the suffix.

A closed value cannot hold a local loan. The new operations therefore
add no case to the [keeper union](11-calls.md). In `replace` an
earlier argument still holds the borrow of `x` inside the block.
Provenance, each actual use and outlives path and the live loan set
at each instruction are checked as before. Reading an old reference
can extend demand through its **first** conflicting access. A copy is
harmless. A move, replacement or earlier end of the owner's scope
prevents that extension.

For replacement, `rustc_borrowck/src/lib.rs` visits a Drop with
`replace` as a write. In `refill` the old drop already conflicts with
extending `before`. [Source](../src/steps/values/carriers.rs) removes
the old receipt there. [Replay](../src/steps/replay/loans.rs) locates
the first conflict from the issue, checks the terminator and place,
and retains its instruction point even though the new store supplies
the display row. With no such drop, the store itself conflicts.
At scope exit the drop and storage end belong to one close. No
insertion splits either sequence.

## D through F · Read it back

* **Construction.** An ordinary transfer follows the existing two
  endpoints. A whole call result also has a visible disposition on
  forwarding and discard, including a Copy result. A glue-free unused
  read gets a dot on its source and an unused call gets a free ƒ.
  The latter uses the next free space at the edge, even without a
  column. Consecutive forwarded results can join it under the same
  ordering rule as a kept result. A discarded value with glue has a
  temporary column and one closing triangle. Its type participates
  in the width bound. The existing [placement proof](delivery-proof.md)
  applies to each of these moments.
* **Validation.** Compare both histories including gaps, keepers,
  closes, dispositions and negative answers. The [page reader](../src/steps/audit/contract.rs)
  starts from the compiler history's consumers. It requires each
  supplying occurrence once, checks the type of any discarded value,
  charges each retained drop to its occupant and checks the actual
  panels, words, links, height and geometry. At replacement, both the
  old drop and installation must have the same height. The old drop
  is first in the target caption. The outgoing reference stroke
  changes there. A mismatch on a member is a failure, never a new
  syntactic exclusion.
* **Coverage and inverse.** At each height read the old receipt before
  its replacing dot, then the new one. A triangle spends exactly one
  destruction. The loss without a triangle in tickets empties the name
  all the same. A copy leaves its source available subject to existing
  loans. A plain full line says “owns” for a type with glue and
  “holds” otherwise. This says which full values will need a drop
  if still present at closing. A long repeated name can be abbreviated
  on that line. Its linked header gives the whole type. After a move the extra clause about assignment is conditional
  on `mut`, regardless of whether the program later assigns. Follow
  each result's linked call or use to its single recipient or explicit
  discard. This determines the next receipts by induction, up to
  independent actions at one height. The printed rules above account
  for private representation and glue. The earlier limits on silent
  scalar operations, names, hovers and fonts still apply.

Run `cargo test --locked -p rustviz-plugin --lib --test steps`.
The [driver cases](wholes.rs) compile the edits separately. A
[history mutation](../src/steps/replay/tests.rs) moves the conflict to
the store while keeping the gap verdicts. The [panel tests](../src/steps/audit/tests.rs)
change type, date, replacement and discard claims after rendering.
These tests check the implementation. The argument concerns every member.
