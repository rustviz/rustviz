# Reading the arms of a match

In [choose](22/order_of_arms.rs) the declaration begins with
`Left`, and the match begins with `Right`. Follow the first leg on
both columns. Only `y` moves. Follow the last one. Only `x` moves.
Below the join neither can be read. The match itself reads `a` once
and leaves it in place, even though `Action` does not implement `Copy`.

## Rule and reading

Keep [21](21-if.md), including its limits. Wherever a unit choice
can occur, allow a unit `match`. The subject is a straight expression.
Each arm has a body of type `()` under the rule for an implicit tail.
It may be unbraced. No guard, binding, range or disjunction. Require at
least two arms, distinct explicit alternatives, and a nonempty set of
values covered by each arm. Use these patterns in source order.

* For `bool` use its two literals, or one and a final `_`.
* For `char` or a primitive integer use literals and a final `_`.
  Include byte literals and negative integer patterns. Compare values
  at the subject type, including its width. Neither floating point
  equality nor matching a named constant enters this rule.
* For a named place of a local enum type or `Option` from the
  [whole type language](13-wholes.md), use unit variants. Give all
  variants or end with `_`. An omitted variant may have fields.
  Nothing in this match looks inside it. For example `None` and `_`
  cover `Option<String>`.

Read the legs left to right. Their order is that of the written
patterns, even for `false` before `true`. Pointing to a leg gives the
arm number and marks the corresponding pattern. As in 21, each
column takes the same leg and the lower ring brings them together.
A direct read of the subject gets one dot. It makes no transfer.

## A · Reconstruct the alternatives independently

Use the pin, edition 2024 and normal-completion convention of 21.
Distinguish the full borrow-check graph G from its ordinary walks O.
Two facts about pattern lowering now matter. A mention alone need not
read a value. And G can have more paths than O, even in the absence of
guards. See `rustc_mir_build/src/builder/matches/{mod.rs,test.rs}`
on this pin, in particular building candidates, switching on the
scrutinee and connecting pre-binding blocks.

The [source reader](../src/steps/written/branches.rs) identifies
each written alternative by its pattern span and either the exact
bits of a typed scalar literal, the resolved variant index, or the
remainder. Require one explicit case even for a final wildcard.
Use the type checker's literal conversion including the sign.
Compare the number of distinct cases with the domain cardinality
for booleans and enums. The smallest integer domain has 256 elements.
Every admitted integer or character match has at most seven explicit
cases. Thus each remainder in a member is nonempty. The question
here is whether a value of the type could select the arm. Constant
scrutinees and repeated tests do not prune the list.

**Control lemma.** The compiler supplies a bijection from the written
alternatives to *ordinary* cases of its switch. The extra edges in G
can neither suppress one of these nor add a different whole-slot
initialization state at its entry.

The lowering premises for this lemma are quite specific. The pin
emits a place mention, followed for a scalar by a switch copying that
place. For an enum the final assignment reads the discriminant of
the very same place and the switch takes this integer. There is one
direct target per candidate. All except the last candidate first
enter an empty block with a real edge toward the body and an imaginary
one to the next candidate. These are flat patterns on one place.
There is no intervening test, guard evaluation or binding work.
After listing the entire enum the otherwise edge is a fake read
and an unreachable terminator. These facts are premises about which
graphs the pin generates. Check their consequences on every graph.

1. [Decode](../src/steps/lowered/flow/cases.rs) the subject from
   the actual operands. Require an unprojected place, the mention
   immediately before the test sequence and matching subject spans.
   For an enum require a private integer with the discriminant type,
   one assignment and just its switch use. Map actual table keys
   by rustc's discriminants, including signed and explicitly numbered
   representations. Require a fieldless variant at each such key.
   The numerical order of discriminants is immaterial.
2. A scalar table lists bits and otherwise. A boolean table tests
   zero, so otherwise means one. For an enum, otherwise is ordinary
   exactly when some discriminant remains. In the exhaustive case
   require the entire failure block just described with the same
   place, span and a unique predecessor. Do not give it a history.
3. Start with the ordinary targets, all distinct. Find their unique
   head with only the switch for predecessor. Remove it, follow
   the imaginary link and repeat. Each subsequent entry must have
   exactly two predecessors, accounted for by the direct dispatch
   and the link just traversed. Require every connecting block
   empty apart from its false edge. Consume every special terminator
   in the entire graph exactly once in these checks. Every other
   instruction remains subject to the earlier recognizers.
4. This chain visits exactly the targets, in source order by the
   candidate construction. The actual values, order, spans of
   connecting edges and arm witnesses must agree with the source
   reader. Replay uses the [outline](../src/steps/replay/outline.rs)
   for source anchors and whether the last pattern is a wildcard.
   On a boolean the final complement has just one value, whether
   written explicitly or with `_`. For every other subject the
   distinction follows from the table itself.

For O take the switch case and only the real edges. For G an extra
arrival at a later candidate has passed through one or more of those
empty blocks from the same switch. Replace that prefix by the direct
edge to that candidate. Neither the imaginary edges nor their empty
blocks change initialization. In the two analyses used in
`rustc_borrowck/src/lib.rs`, `MaybeUninitializedPlaces::new` leaves
`mark_inactive_variants_as_uninit` off and `EverInitializedPlaces`
makes no switch-edge refinement. See
`rustc_mir_dataflow/src/impls/initialized.rs`. The move of a private
integer at the switch precedes every edge alike.

More precisely, fix any point `p` on an ordinary walk, either a
primary effect boundary or **one particular ordinary edge**. In a prefix ending
there, repeatedly replace a maximal imaginary detour as above.
Each replacement removes at least one imaginary edge. If `p` is
an edge, the replacement is strictly before it. Even for an edge
out of a candidate, it leaves that same candidate by that edge.
Thus the result visits `p` in O with the same absence bit and the
same set of initialization indices for each whole root. In particular
the two bits for an insertion agree. Conversely O uses edges of G.
The extra failure block has no outgoing edge and contains no such
ordinary point.
By the union-preserving transfers in 21 this proves equality of
the joined bits *at p*. There is no substitution between different
points. This proves the second assertion of the lemma. A shadowed
arm could have an imaginary arrival without a direct selection.
And the substitution does not establish equality of loan ends.

The sum rule for histories and the intersection of postdominator
chains in 21 now range over all the ordinary targets. The control
lemma supplies the index of each summand on the compiler side. For
a braced arm use the previous scope induction. For a bare expression
use the straight operand rule and deliver to the inherited destination
at the arm's own end. A direct call can be the only operation before
the join. It has its own span, even in the absence of a closing brace.
For an enum record a discriminant read of the current receipt. Only
the private integer is taken. By the lemma this agrees with the
typed source operation. All other cases of the visit and drop
inductions are unchanged. The runtime walk uses the actual case
value of the recorded arm after false edges have gone.

## B and C · Reading without taking

Use the frontier proof of 21, running the compiler analyses on G.
The control lemma is exactly what permits the disjunction over O
for the two initialization facts. The edit rule has the same four
questions. A new kind of demand now matters for the third.

Consider [inspect_twice](22/remaining.rs). Taking `s` between tests
would leave the second test without its input. Taking it after both
tests is legal. No move of `s` in the original program distinguishes
these breaks. The source scans backward, counting each discriminant
as a demand up to the supplying write. Independently replay indexes
the last use of **each receipt**, including a read of the tag. A
full non-Copy slot at a cut forbids a take on this walk exactly if
that receipt has a use at or beyond the cut. An installation changes
the receipt. A potential drop is not such a use. This is the same
consumer argument as 21 with the additional non-consuming read.
A full slot's refusal witnesses a future demand and an empty fixed
slot's refusal to accept a write witnesses a future installation.
Take the disjunctions across the frontier, alongside the checked
absence and prior installation bits. No loan enters the new class.

## D–F · Reading the drawing back

The sum induction of 21 uses the ordered partition by arm. A case
key and a written pattern identify a leg even when its effects are
empty. By the control lemma there is one nonempty part per leg.
At the join take the intersection of permissions and the exact
support of each destruction, including those of enum values.
The [page reader](../src/steps/audit/marks/branch.rs) requires the
ordered disjoint strips, checks the linked pattern at each leg,
and follows every history through measured endpoints. The actual
ink must supply a plain test dot for a discriminant read, with
unchanged access and no transfer.

For a fan with at least three legs, measure the largest distance
between the extreme child lanes over the participating columns,
including nested lanes. For each 66 pixels or fraction beyond 132,
give the outgoing and returning slopes one more 36-pixel track each.
Keep their final 16 pixels next to the adjoining vertical strokes.
The reader computes this requirement from the measured child
extrema. The extra tracks must be occupied by the slopes, with no
other dot or ring on them. The two ports for any one arm must still
connect to the same lane. These conditions give the same unique
reading as in 21, under its display assumptions. They do not prove
that any particular student can follow a wide drawing.

## Boundary

[mention](22/mention.rs) shows the difference between a mention
and a read. `let n: u8; match n { _ => take(s) }` can compile
with no initialized `n`. Adding a `0` arm or putting `n` in its
own block makes that use an error. This step gives no test dot to
the bare mention and no page for the function. Guards, bindings,
overlapping patterns and different control lowerings need their
own rules. The neighboring members keep their pages.
