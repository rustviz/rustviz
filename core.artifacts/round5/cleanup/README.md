# A checked path can prevent a read without making a drop optional

For `if let _=a && { t=a; c } {}`, rustc rejects a read of `t` at the
next statement. It nevertheless emits an unconditional drop of `t`.
Compare [this page](seen-0.png) with [a real test](seen-1.png). In
the second drawing either `a` or `t` may still own the string at the
brace. Replacement has the same distinction between [a required
drop](seen-2.png) and [an optional one](seen-3.png).

## How the two answers are checked

The line still uses the borrow checker's inputs, including the extra
predecessor for failure of the pattern. Cleanup used those same inputs
to make a surviving drop conditional. It needed to ask whether a normal
path can complete this particular cleanup without calling the destructor.
The answer is already available for each place from rustc's MIR after
drop elaboration. Each entrance to shared cleanup still has its own
inputs, and a variant or partial move can matter. A surviving move of a
part matters even when the allocation is always released. A move only
in a detached block cannot by itself make an otherwise compulsory drop
conditional.

Two tests had required conditional cleanup on paths that exist only
for borrow checking. For the [irrefutable pattern](checked-0.png)
the test now checks both inputs, the same written fork, just one
ordinary successor, the unavailable read, the unguarded drop and the
[triangle](checked-1.png). The real short circuit still needs two
outcomes and a fork. For [the three patterns](checked-2.png) rustc
checks three possible moves but gives the first pattern the only
ordinary path. Both other fields have unguarded drops. The test checks
their projections separately. Also compare [the surviving field](checked-3.png)
and [its sibling](checked-4.png), and see [an unreachable move](restored-0.png)
and [a field filled again](restored-1.png).

Earlier tests checked for a fork behind each conditional statement.
A fork in the checked graph was enough for those tests, even when no
ordinary path could skip cleanup. [This comparison](../../tools/necessary_drops.py)
uses the compiler's tagged basic blocks, ordinary entrances and exits,
actual places and glue, then follows both Cleanup and Member witnesses
to claims and bullets. Removing the drop instructions or adding a
bypass invalidates each positive proof. The comparison records
unmatched places too. It does not assume that a whole-value instruction
proves every field is present.

## Findings

* On the parent there were 29,720 occurrences on the main pages.
  Of the 12,316 required instructions, 12,249 stayed required, 66
  became conditional and one became absent on its particular way.
  All 66 had independent evidence that the instruction was required.
  They included 17 whole strings, eight replacements, 33 parts and
  eight cases with a partial move. Three of those eight had only
  unreachable moves of parts still reaching the drop.
* Now 12,310 stay required. Five still say conditional. Three are
  boxes whose non-dropping contents may have moved out. Two are
  structures where a non-dropping field may have moved. The drop
  instruction alone does not distinguish the value left from the
  original value. These five need further work. The separate absent
  case is the successful `Result` arm in `learner/generics_stack_limit`.
  Its mutable reference has moved, the error arm can still drop a
  string. The dot covering both arms is conditional.
* The strict caption check reports three remaining cases with a
  checked-only edge in the body, down from 63. It includes only
  single-witness captions and is narrower than the five above.
  The prior and new JSON files include both counts. The run with
  `--baseline` keeps all differences for inspection.
* 63 dots changed on 38 main pages. 62 changed triangle data.
  No mark appeared or disappeared. One owner's statement split into
  a scope end and a drop of the surviving field. Proofs from checked
  edges alone fell from 2,018 to 1,924, with line proofs unchanged
  at 1,481. Ordinary proofs fell from 10,554 to 10,553. On 75 extra
  drawings only the five affected dots in [the new control](../../../rustviz-plugin/tests/rare/normal_cleanup.rs)
  changed. No hover link errors on either set.
* [332 copies](cleanup-probes.json.gz) gave 132 acceptances, 176
  E0382 and 24 E0381 at the requested use. [Generator](../../tools/cleanup_probes.py).
  All 401 active tests passed, with three ignored. The browser
  transcript retains a first capture below the viewport and the
  successful repeat with a taller viewport.
