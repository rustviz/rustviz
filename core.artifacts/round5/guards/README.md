# The binding is there during a match guard

In [the Book example](book-0.png) the learner now sees the restriction on `x`, its read, its assignment and its scope end. The compiler makes a hidden reference for the guard. RustViz formerly hid both the pointer and the start of the binding it denotes. The check on visit order correctly accepted the read before the final assignment. It never required an introduction for access through that pointer.

The ledger uses the issue of that loan at the binding span. Each [alternative](guard-3.png) contributes its own range. The later transfer keeps the pattern, on the way that reaches the arm. The permission is different for `Copy`. Rustc permits a copy during the guard but forbids moving an owned `String`. Both kinds forbid exclusive access. The new non-Copy sentence is the 98th wording, agreed in note 168. See [the String example](page-1.png) and [a guard containing statements](guard-0.png).

## Which earlier uses need that introduction

[guard_first.py](../../tools/guard_first.py) uses the same body, the original name and span, a real dereference and a reaching input. Of the [199 dots with changed text and an early use](main-early.json) in the order comparison, 136 used the guard pointer, 65 Copy and 71 non-Copy. The other 63 used a previous value, with an earlier definition on 54 and a parameter on nine. The [extra set](extra-early.json) had 17 and four respectively. A swap of previous values still needs separate handling.

[guard_bindings.py](../../tools/guard_bindings.py) starts independently with every compiler guard reference, including one issued several times and a binding already formed by reference. It checks the identity, order on the dot, and permission. Substituting the pointer itself or reversing the Copy distinction failed for every introduction.

| Programs | Compiler guard pointers | Introductions before | After | Gaps with the rule before | After |
|---|---:|---:|---:|---:|---:|
| [215 of 4,706 main](focus/before.json) with a guard binding | 289 | 0 | [302](focus/guard-bindings.json) | [0](focus/missing.json) | [25](focus/guard-strokes.json) |
| [73 extra](extra/before.json) | 19 | 0 | [37](extra/guard-bindings.json) | [0](extra/missing.json) | [0](extra/guard-strokes.json) |
| [Three controls](examples/before.json) | 19 | 0 | [21](examples/guard-bindings.json) | [0](examples/missing.json) | [18](examples/guard-strokes.json) |

## Why the additional warnings

The first trial still painted gray strokes in a guard block. The line builder asked whether the arm's own variable had storage. It now also accepts the initialized guard pointer while its loan is active. The concrete storage check on each drawn edge still runs, including an assertion that the pointer belongs to this binding and is live there.

[entrances.py](../../tools/entrances.py) still counts a stroke before the arm has storage as an error. There are [36 reports on main](focus/entrances.json) and [28 on the controls](examples/entrances.json). These include two ways of detecting the same absence. [guard_strokes.py](../../tools/guard_strokes.py) checks each report against an actual Ref assignment, a live loan into that pointer on the entrance, the matching binding, printed restriction and stroke. All were accounted for.

The original [order screen](extra/dot-steps.json) went from nine to 37 reverse pairs in the extra set. In `nested_guard_bindings` eight attempts at one guard contribute eight introductions and eight reads to two statements. A later introduction follows an earlier attempt's read in all 28 pairs. On **both** compiler graphs the check found each attempt's own prior introduction and its own later read of the same operand. The [main selection](focus/dot-steps.json) still flags 21 partial drops and one pair of checks on a slice.

[148 rustc trials](compiler.json), including short, multiline and or-pattern spellings, had 36 expected refusals and no other differences. [375 library tests passed](test.log) and three remain ignored. The earlier four-item regression now checks all five, including the new pointer issue. Separate tests check the numbered ranges in the published items and the guard line.
