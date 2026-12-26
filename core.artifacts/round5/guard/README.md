# Can I use x here?

In [the first example](later.rs), the last read of `x` in the test
is on L4. Before L5 the compiler still refuses `x.clear()` or moving
`x`. On L7 the body may use its mutable reference. The old second
line simply identified that reference. The [new line](seen-0.png)
tells the reader which uses are allowed through the end of the test.

The checker previously asked whether the temporary shared loan for
the guard was still used. Rustc can end that loan on the last read.
The question for a new use is **which binding would this name refer
to here?** Rustc's `RefForGuard` identifies a shared pointer and its
corresponding arm binding. We check the initialized pointer, the
store reaching it on this way through the arm and either the live
loan or its enclosing HIR guard. The latter check follows the binding
through nested decisions too. This never extends the compiler's
loan on the matched value. The structural check previously required
a live loan, which would reject the right explanation in four main
gaps. It now requires the actual store as well as the loan or source
evidence, and still checks the binding and storage.

## What was missing

The existing guard trial tested uses before the read and after a
successful test. A trial after the last read but before the end of
the guard distinguishes the two rules. The [new trials](../../tools/guard_scope_probes.py)
also include an unused name, a nested condition, a jump, an or-pattern,
Copy, assignment and several modes of binding. All 522 agreed with
rustc, including the location and code of each refusal. Rust accepted
274 and refused 112 with E0596, 96 with E0507, 32 with E0594, four with
E0502 and four with E0499. Only metadata was compiled.

The [range check](../../tools/guard_ranges.py) rediscovers each binding
by compiler source span and name, independently of the pointer mapping.
It compares the HIR guard with each insertion point and follows the
reasons, claims, bullet numbers and actual hovers. The main set had 289
bindings and 302 stores, including 138 Copy bindings. All 292 guard dot
explanations were present. Three bindings under `matches!` had no
separate arm range in the source inventory. The check covers the dots
there, leaving interior positions in expansions untested. Of 21
insertable positions, four had no matching guard explanation, all
after the shared pointer's last use. All 21 now agree. The 19 bindings
on the extra pages have 22 guard dot explanations and no insertable
positions in their guard ranges. The new controls went from 14 of 26
to 26 of 26. Six planted changes per label were rejected, 1,848 on
main, 132 extra and 162 on the controls.

[The other reader's 205 C04 questions](guard.jsonl) come from
`j10877-g1/core.artifacts/allowed/all_109a.jsonl`. [The replay](../../tools/guard_permissions.py)
requires the correct column, source name, actual wording and hover.
All 186 single-line points already had a same-row dot. Of 18 block
questions, seven have that dot and eleven now have a line, up from one.
[The branch to continue](guard-0.png) and the [renamed binding](guard-1.png)
are examples. One closure question still has no exact answer on the
queried column. The [outer binding](guard-2.png) has a warning. The
capture has its own column. Counting another column's dot would hide
this distinction.

## Page changes

All 74 extra pages are identical. Of 4,706 main inputs, 4,705 drew
and one gave the same macro notice. Ten timelines changed. Six lines
were removed and thirteen added. Ordinary lines fell by three to 84,291
and branch lines rose by ten to 11,675. Eight paired marks changed
evidence. The hover link check reports zero errors. No main dot or
arrow changed. In the new return control, the [arrow](seen-1.png)
and [dot](seen-2.png) moved from L38 to the first instruction on the
branch at L39. Both identify the edge from point 17 to 18, matching
the highlighted `return`. Rust permits modifying `a` on that branch
before returning. The line leading there already permits it. The
continuing way still has to protect `a`. All 396 active unit tests
passed and three remain ignored.
