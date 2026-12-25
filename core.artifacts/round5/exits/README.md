# Which return reaches the binding?

In `learner/question_map_err` the `?` on line 7 can leave before `n` has been introduced. Rustc can use the same end-of-storage instruction there and on the return of a negative value on line 9. Only the latter ends the scope of `n`.

## Why the mark was possible

`Table::in_scope` was asked at the shared instruction. The compiler's `EverInitializedPlaces` records whether *any* incoming path has initialized storage. `drawing::plan` then put the resulting scope mark on *every* entrance. An anonymous temporary was also treated as a declaration without an initializer whenever there was no source binding.

## Why the property missed it

The existing unit case covered two distinct end instructions. The [earlier independent comparison](../../tools/scope_changes.py) looked for a reaching definition at the instruction itself. The event check accounts for the source of a mark. None asked whether this particular jump reached that definition. [scope_visits.py](../../tools/scope_visits.py) starts at the jump in each cause, follows the raw predecessor edges back to a definition or a previous storage end, and repeats the question with the borrow checker's extra edges. [scope_visit_changes.py](../../tools/scope_visit_changes.py) compares the complete multiset of changed exits, retaining the source lines of bare declarations for review. Its planted errors leave an unjustified exit in place or remove a second, justified exit.

The [compiler trials](trials.json) distinguish three cases. Eight uses of a yet-to-be-introduced name gave E0425. In the bare declaration case it was known but uninitialized, giving E0381. Twenty-one controls compiled, including a read of the older binding of the same name. The [generator](../../tools/scope_visit_probes.py) compiles metadata only.

## All exits

Before the change the [main set](main/before.json) had 49,866 contributing causes on 30,456 exit marks in 4,610 of the 4,706 inputs. For 61 causes an assignment reached the common instruction but did not reach this entrance. Two were bare declarations. Of 33 causes with no assignments, 21 were bare declarations and 12 were temporaries with no value yet. The earlier changes to call inputs changed lines only, so the same exit inventory applies to both comparisons.

The drawing now uses the checker's existing cleanup entrances. For each one the binding has to have been entered there. A declared but uninitialized binding can leave scope. Merely reserving storage for the upcoming result of an expression cannot introduce a temporary value.

In [the complete comparison](main/scope-changes.json) exactly 59 named and 12 temporary causes disappeared and all 23 bare declarations remained. No other exit changed. Of [581,927 marks](main/mark-pairs.json), 71 dots on 62 panels differed, 70 of them in their claims. The other dot stands on `let x = a?; let y = b?;`. Its scope sentence for x still applies to the second `?`. The first expression has ceased to be highlighted by that sentence. See also the [old](before.png) and [new](after.png) hovers of `question_map_err`. The [extra set](extra/scope-changes.json) lost exactly three causes. The [two new controls](examples/scope-changes.json) lost ten, the [six focused cases](focus/scope-changes.json) lost two. [360 active tests](tests.log) passed.

Run `scope_visits.py` on each archived `pages.py --checks` directory with an output directory for its results. After [mark_pairs.py](../../tools/mark_pairs.py), run `scope_visit_changes.py` on the before and after output directories with the latter containing the new pages. The full run was interrupted after 737 files. I verified the archive files before resuming with the same binary, then compared all the inputs.
