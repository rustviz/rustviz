# A temporary tested by its variant

Compare [two endings](32/two_endings.rs) and
[one ending](32/one_ending.rs). Both use `get(s)`. Choose the
way on which `t` goes to `take`. Has the result of `get` been
dropped by then? In `first` yes. In `second` no. The arrows
out of `s` and `t` are the same.

## The rule

Keep [31](31-addresses.md). Start from the ordinary choices
of [22](22-match.md) and [24](24-if-let.md). On Rust 2024
admit an additional subject for a variant test.

* Require an immediate call returning a whole enum of the
  ground class, local or `Option`. Apply
  the restrictions on calls in tests unchanged. The subject
  cannot contain another choice. An argument can borrow as in
  [25](25-calls.md).
* Require the tested choice to be in unit position. This includes
  a statement, a unit tail and an arm inheriting unit position.
  For example, inside an argument admitted by [30](30-arguments.md)
  one can now have a statement of this kind. Using the **result**
  of such a test for the argument stays outside.
* Keep the earlier patterns, including a possible final default
  in a `match`. No binding, guard or field inspection. One must
  actually inspect the tag. In [these four functions](32/binding_in_the_arm.rs)
  the notice on `first` and `third` names the binding. Moving the
  String out of `Some` would require accounting for the remaining
  value too.

[Check](../src/steps/written/branches.rs) these conditions before
constructing the histories. The test and number of arms cost as
before. At most one extra column per written test. This rule leaves
the other ways of obtaining an enum, constructing a new variant and
[inspecting a name](32/which_value.rs) unchanged. The tag read of a
name still leaves its receipt there.

## A · One subject per visit

Work on the pinned compiler and an ordinary returning evaluation,
with the branch convention of [21](21-if.md). In particular the
definition of `get` in `first` is no reason to remove the block
on the left. The tag switch in this function has both successors.

**Scope lemma.** The call produces one temporary per visit to the
test. The discriminant is read while that place is initialized.
If the type needs dropping, exactly one whole drop of the
temporary follows, in this order.

1. Success in an `if let`. Finish the block, including its own
   destructions. Then drop the temporary before the join.
2. Failure in an `if let`. Drop the temporary before the first
   operation of the alternative, even on an implicit skip. In
   [next](32/before_the_next_arm.rs) this precedes the call
   testing `y`.
3. In a `match`. Finish the arm, reach the common successor,
   then drop the temporary. The drop precedes any local
   destruction of the enclosing block, even when the match
   was its [last expression](32/earlier_in_a_tail.rs).

For the proof consult `rustc_hir_analysis/src/check/region.rs`
and `rustc_middle/src/middle/region.rs`. Follow the enclosing
scope chain in `default_temporary_scope`. There is no extending
borrow or binding of this rvalue. A `let` condition is not
terminating. The enclosing `IfThenRescope` is the lifetime,
both with and without `else`. In `rustc_mir_build/src/builder`,
the `If` case of `expr/into.rs` places the condition and
successful block in one scope. It lowers the failure exit from
that scope **before** lowering the other arm. Both exits use
the final byte of the successful block as the drop span.
They are distinct occasions even if the two blocks are empty.

For `match` the subject is evaluated outside the arms. The
arm still delivers its result before the common drop, even
when the result is unit. In `second` the call `take(t)` writes
the function's return place on the right. On the left unit
is implicit. Both ways then reach the same destruction of the
subject. The caller cannot resume before this destruction. In
`matches/mod.rs`, `lower_scrutinee` obtains its place and emits
the place mention. The tag test and false edges satisfy 22.
The temporaries in the arms have their own scopes. In the cases
admitted here the enclosing terminating scope of the subject is
a statement, a tail expression in a 2024 block, or an enclosing
arm when the inner match itself forms the body of that arm.
For this last case see `resolve_arm`, which enters a scope
with a destructor before resolving the arm body. This accounts
for [both matches](32/two_temporaries.rs). A different use
would need a different proof. For example, a non-unit choice
supplying a call argument can leave the subject waiting through
the call.

The ordinary call writes the whole return place on its successful
edge. None of the admitted patterns moves it, aliases it, binds
part of it or borrows from it. The address cannot be used in an
arm. Each ordinary edge leaving its scope therefore finds it
initialized, so the retained-drop lemma of 21 applies. The
statement concerns dropping the **enum**. It gives no assurance
that a particular field is present or that its destructor runs.
For [the two other transfers](32/just_the_variant.rs), a move
without drop glue and a copy, the scope is the same. No destructor
is needed. The same argument with the drop removed proves the
accounting for those tests.

In the [source walk](../src/steps/values.rs) record the call
receipt as the turn input. For a type needing drop charge one `Drop` with the receipt,
turn index and completing expression or statement at the point
specified above. The call's delivery to the test precedes opening
the choice. The start and end cuts of each turn count exactly the
events of that alternative. For `if let` the drop is the last
one on success or the first on failure. For `match` it is the
event just outside the arm. Structural induction now adds the
scope lemma to the delivery and exit lemmas. A preceding call
or a local can have its own drop at the very same byte. The
order in the history distinguishes them.

### Reconstruct the payment

In the [instruction reader](../src/steps/lowered/flow/cases.rs)
recover the whole place, mention, discriminant and switch.
For an anonymous place [look up](../src/steps/replay/control.rs)
its as yet unconsumed producer. Require precisely this enum
call at the tested expression, on the ordinary return from it.
Keep the local and its turn index pending. Retain the value
itself in the ordinary temporary table. Even using the right
local for a second call cannot silently replace its contents.
Without a destructor, discharge this obligation at the actual
`StorageDead` of that local. Require the same receipt and the
compiler's test of whether dropping is needed. The tag inspection
accounts for this use. There is no unkept result to claim too.

Start the inverse of a destruction at the actual `Drop` terminator,
with the independent [check of retention](../src/steps/replay/runtime.rs).
Require the same live operand and whole local and a scope exit.
In a match require the terminator of the common block and the
end cut of this very choice. For an `if let` require the open
turn, the corresponding extreme event of the alternative and
the successful block's closing token. Check also that the
instructions witnessing the body, including a lone assignment
of unit, occur on the proper side of the drop. Require an empty
table on return. The same history order, with these identities,
the actual drop spans and each lexical close, follows by the
scope lemma. Compare it with the proposed one. The absence
of a public event between two compiler operations cannot pay for
a missing destruction.

## B and C · At an added statement

Project the anonymous place away from the active roots. Its
changes commute with the transfers of each named place through
the arm. The tag and the whole drop make no use of the caller's
bindings. The argument effects of the original call remain.
In [read](32/the_borrow_ends_first.rs) the shared argument has
finished at the call. A move of `s` in the first block can be
legal while the enum still exists. A new use of the reference
after that move still fails by the rule of [29](29-conflicts.md).
The temporary contributes no demand on its own. Apply the
ordinary loan projection and join rules, then meet over all
visits reaching each physical break.

To check the cuts, include each new retained drop in the
instruction bounds. Use the end byte just beyond the successful
block for the private drop. Thus a break within that block has
yet to reach the drop, and a break within `else` follows it.
The close of the successful block charges through its last byte
exclusively of the new event. For a match, place the drop after
the arms and by the first following statement position. Its
ordinary terminator is common to all arrivals, so advancing
this lower bound preserves the common point of 21. Each private
end precedes the common stretch. These are all the new cases.

There are two ends to distinguish in [after](32/first_test.rs).
Rustc gives the original destruction the span of the semicolon
on L10. The ungrouped unit match already completes a statement
on L9. An added statement there can leave the semicolon to
stand on its own. The subject has then dropped before the edit.
Charge the end at this completion, with no intervening effect.
For a [grouped statement](32/grouped_match.rs) the semicolon
is needed. Use L11. Both walks retain the full extent for
comparison. The [outline](../src/steps/replay/outline.rs) checks
the actual compiler end independently of this projection. The
unit-tail simulation of 21 still applies. In 2024 the inserted
semicolon changes a tail's terminating scope to a statement
scope on the same side of the proposed edit.

## D1 and E · The grey line

For a result needing no destructor mark only the function sign,
with the type and variant inspection linked below. There is no
action to mark at the end of this temporary's life.

For a result needing drop give the call result a column.
Link its heading to the callee and
the control keyword. Link the receipt, arrow and function sign
to the callee and the pattern for `if let` or the `match` keyword.
Together they state the type and the inspection of its variant.
Only the temporary has this receipt. The grey interval grants
no permission and the name above it is a label. Number repeated
columns in source order.

Mark a destruction by a filled triangle linked to the call and
the final token at the completion above. On failure include the
`else` or skip anchor. In `if let` draw an upper ring and the
two outgoing slopes. Neither leg can continue past its own
triangle. There is no lower ring for this column. In `match`
nothing happens to the temporary on any arm. Draw one line to
one common triangle. The filled triangles in `first` are as
certain on **their own support** as the single one in `second`.
There is no inference that both drops occur on one visit.

The [fold](../src/steps/page/branch.rs) keys this payment by
the written call and, only for `if let`, the alternative.
The turn and the receipt are per visit. Prefix choices with
different history lengths can have the very same ending.
Conversely on the two exits through the same brace the arm
index distinguishes the ends. This gives exactly one charge
on every visit reaching the test. Other choices inside an arm
do not multiply an end, even when a local destruction precedes
it. The earlier track order gives that destruction a separate
position above the triangle.

## D2 and F · Recover the occasion

The [reader](../src/steps/audit/contract/subjects.rs) starts
with the compiler's tested inputs. Independently require the
call, type, variant test, incoming caption and anchor tokens.
Obtain the transfer kind from the checked value. Recover a
standalone sign for a type without drop glue. Otherwise require
a column position, a consuming drop and an exact cut. Require each
turn to have the right number of drops and consume all obligations. Group
them by the printed occurrence and side, checking the exact
support and the visible ranges in each group. Read the arrow,
dot and sign separately. Removing just the function sign still
loses a claim.

The [geometry check](../src/steps/audit/marks/branch.rs)
determines which column ends on both arms from those same inputs.
Use the fork and join on an accompanying column for the two
bounds, including in [quiet](32/no_other_name.rs). At the upper
ring require two slopes in source order. Follow each chosen
lane through its own dot. The corresponding closing stop now
requires **absence** of an active line. No lower slope, ring
or connector can be paid for there. The earlier converse case,
where a fresh name first receives a value on each arm, requires
the opposite pair of incidences. In a match require the common
stroke with no fork in this column. As before, check every
straight piece in both directions and the event, close and
boundary order on each visit.

This procedure is also a reading using the source and visible
marks. Locate the tested call by its incoming underline. Follow
the grey line. At an upper ring use the same arm order as on
the other columns. Its end and the associated link specify the
occasion even when both ends are on one row. At a common triangle
one finds the other order, after the join. No event number,
shade or knowledge of the value returned by the callee is needed.

See the [traces](tested.rs), [changed receipts and dates](../src/steps/replay/tests.rs),
[page examples](page.rs) and [altered ink](../src/steps/audit/tests.rs).
