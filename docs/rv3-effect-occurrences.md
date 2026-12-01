# Binding RustViz marks to MIR occurrences

The remaining #1884 and #1966 changes need effect identity and leg-specific
observations from the same fact-layer analysis. Adding an `Occurrence` to each
existing display event leaves two inputs missing. A display event can cover
several compiler effects, and a single compiler instruction can be reached by
several distinct incoming histories.

## Where the inputs are lost

- `facts/body.rs` gives each `Ev` an instruction and adds a successor for
  edge-specific effects. The normal row-plan sample builder then keys by
  `SegmentPoint` and keeps one arm path computed from the source location.
  It omits an edge sample when the target enters a new arm. At a common
  cleanup instruction the point snapshot is already joined. In addition,
  `ScopeEnd::across` clears the point when several occurrences contribute to
  one displayed scope end.
- The visitor builds `ExternalEvent`s separately. Some carry bound reference
  ends in `DrawnReferenceEffects`, but the walk-time arm-end mover (since removed) could move or clone an end and transfer only
  its loan IDs. `event_order.rs::direct_reference_end` has to search again
  when the event has no bound end. `row_plan.rs::plan_leg` chooses among
  reference ends, general segment points, moves, receipts and scope ends to
  find an anchor. For reference scope ends it also constructs an edge by
  subtracting one from the storage-end statement index.

## Compiler witnesses

- In `labeled_block_move_in_arm_1531::local`, the labeled break releases the
  loan on `bb2[3] -> bb3[0]`. The normal fall-through moves `m` and its call
  returns on `bb4[6] -> bb5[0]`. The outer else has its own call return on
  `bb6[3] -> bb7[0]`. Adding `s.clear()` before the fall-through move gives
  E0499. Adding it on the break leg and after the fall-through call compiles.
  The facts already contain all three releases. With the arm-end mover disabled the L8
  return disappears because the existing placements do not cover it.
- In `repoint_ref_cond_call_loan_1557::in_if`, `bb5` and `bb7` define the same
  reference slot with different lenders. The old-slot borrow ends for `a2`
  and `b2` share `bb9[2] -> bb10[0]` on the path to the replacement. The
  compiler edge, selected arm and slot are identical for both releases.
  The two reaching definitions establish why the old reference can return
  either loan. A mark claiming both loans were held would be wrong.
- In `for_copy_elems_1372::main`, the `y` slot is initialized by copying the
  item in `bb10`. The printing path and the bypass enter `bb17` from `bb15`
  and `bb16`, respectively. Both reach `StorageDead(_15)` with `y` initialized.
  Its instruction and next in-block point are the same for both paths. The
  stroke from the drawn join to the scope-end mark needs a proof that the
  cleanup input is initialized on both live incoming edges.

## Fact-layer change needed

Emit effects before creating marks, with the typed place and role, the
instruction and execution edge, and the incoming edge or reaching definition
when the effect is conditioned on earlier flow. Keep multiple proofs when one
mark summarizes alternatives. For a borrow end, associate its actual holder
projection and reaching definition with the loan and edge. For shared cleanup,
retain the named and synthetic state samples per incoming history until the
fact layer can prove that a drawing leg can use a common state. Keep the
compiler's checked paths for access and executable paths for drop claims.

Have mark construction consume those effects and establish the display anchor
once. The row planner can then join agreeing observations on that leg without
searching the event tree for the corresponding effect. The three witnesses
above can pin sibling coverage, alternative old-slot definitions and common
cleanup input before removing the arm-end mover and the planner's competing anchor lookups.
