# Release goals (approved by the maintainer, 2026-12-16)

The next release is meant to stand for a while, so it must support a strong semantic statement:

> Every sentence RustViz shows is proven from rustc's own analysis, and every ownership or borrowing event is stated, except for the kinds on a short published list (`carve-outs.md`).

Applies to the V2 (proof-first) tooltips. "Missing" is always counted after carve-outs; report stated / carved out / missing.

| Metric | Goal | At 9947d98a (12-16 morning; see the turn-3 note below) |
|---|---|---|
| False sentences | 0, confirmed on ~300 sampled programs | **1 class found** by the Opus review: path cues that read only the last switch (Book c6_10; ≥ ~25 sentences) |
| Misleading text (a wrong accept/reject prediction, demonstrated with rustc) | 0 in the Book; under 1% of programs elsewhere | 2 templates found by the review (one used 2,375 times); rate not measured |
| Text on the wrong mark | 0 | 0 |
| Checker mutants killed (perturb each proof predicate; something must fail) | all | **not measured**: the 105/105 test only checks text attachment (Opus review) |
| Strokes where rustc rejects a whole use but the text is silent (partial or `Box` moves) | 0 | 810 |
| Caller boundaries and reservations (own rows, not credited as ends or starts) | 0 missing | 1,183 + 1,500 were credited as ends and starts |
| Core events missing, Book / corpus | 0 / 0 | 1 of 787 / 4,844 of 52,650 |
| "Can't be used after a move" stated on the source (new requirement, 12-16) | 0 missing | not counted yet; silent in Book c4_04 |
| Wording follows `tooltip-style.md` | yes | no: V2's own phrasing so far |
| Call results missing, Book / corpus | 0 / 0 | ~11 of 357 / ~1,458 of 17,182 (C1 applied by estimate) |
| Value transfers missing, Book / corpus | 0 / 0 | 118 of 615 / 11,381 of 29,666 (no carve-outs sorted yet) |
| Book student questions answerable (156) | all, or a stated reason | of 40 tried: Explain 22 yes / 16 partly / 2 no; Brief 24 / 14 / 2 |
| Longest sentence | 25 words | 24 |
| Book sign-off by the maintainer | yes | ready for them |
| Workspace tests, oracles, clippy, gate | green | green (j623) |
| Programs that render | all, or listed as unsupported | 2,532 of 2,534 |
| Render time, heaviest program | ≤ 18 CPU s | 13.05 |

**Sampling note:** 0 misleading in ~300 programs bounds the rate at about 1% (95%); finding even one would leave the upper bound above 1%, so a pass needs either 0 of ~300 or a larger sample. State the interval, not just the count.

**At `ab247d3c` (turn 3, author's numbers, under review):** core 0 / 4 missing; results 0 / 0 in the proof count, 28 on invisible marks; transfers 0 / 0 under a NEW matching rule (10,763 under the previous one), 67 on invisible marks; silent restricted strokes 810 → 0; predicate mutants 35/35; false "can read" statements on 26 strokes (17 programs, none in the Book); 5,126 `exempt` rows outside the required list, still to be approved or required.

**Counting rule (12-16 evening):** an event counts as stated only on a visible mark in the column a student would look at (its own; else its owner's; else a variable used alongside; else a `(temporary)` column). Margin marks don't count. The combination suite (`ref/combos/`) is a second corpus with the same targets: 0 missing, 0 contradicted facts.

**Added 12-17 from the independent rustc event list (j922):** a reference's last use; a write through a reference, said on what it changes (`*w = &u`: y now points to u); replaced values dropped in destructuring assignments; student-written temporaries dropped at the end of a statement. Each in its own row, 0 missing. The list of required events must match rustc's own in both directions (two independent lists), after C1–C8.

**Status 12-17 00:30 (j849):** 0 missing on the previous checklist in all three suites, under the visible-mark rule.

**Independent truth review of checkpoint 4 (j942, 12-17):** false sentences 0 in 120 fresh programs (95%: under 3.1% pooled), 0 of 127 Book figures, 0 over-claims in 2,528 strokes. Misleading (strict, Explain): Book 18/127, fresh student programs 5/60, unusual 11/60, nearly all from partial permission lists. Questions: 98 yes / 46 partly / 12 no (stricter grader). New rule: no permission list unless complete; no restricted stroke without text.

**Independent integrity review of checkpoint 4 (j943, 12-17), its own count:** missing 0/850 (Book), 0/629 (100 fresh programs), 8/7,507 (corpus sample), 2/2,958 (combinations), 4/226 (hard targeted). Carve-outs fit their rules except C4 after panicking closures. Placement failures 2/120. **Weak point:** of 36 new checker mutants, 2 were caught by proofs, 11 only by pins, 6 survived, 17 had no effect. New requirement: the proof audit itself must catch wrong permissions, conditions, drop strength and mutability.

## How completeness is claimed (maintainer, 2026-12-18, revised 10:40)
- **Book, corpus and combinations: 0 missing**, every rustc operation stated (on the independent ledger: final drawing, same body, column and row) or under C1–C10. The maintainer wants the full zero, not a sample claim; next week (Christmas) is not a launch week, so there is time to do it right.
- **Order:** real gaps a student could see (S) first, by kind, across all programs where a kind occurs; then the link rules for sentences that exist, down to zero.
- **Progress measure along the way:** fixed-seed hand-sorted samples (400 corpus, 100 combinations) sorted R/S/I/C with 95% intervals, every ~4 checkpoints.
- **Budget:** RustViz uses at most **50% of the codex-pro weekly window** (window resets Thursdays ~17:19Z); the other half is for Hazel. When RustViz's share reaches the cap, the run stops at a checkpoint and resumes after the reset.
