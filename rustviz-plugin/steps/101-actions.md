# Two calls before a print

Read the line of `r` inside the print in [both](101/after_push.rs).

> b was borrowed mutably on L15, and a may have been borrowed
> mutably on L13. A borrow needed to use r can’t extend this far.

The call of `pick` requires both inputs. On the first visit
`a.push` is the first conflict. On the second it is `b.push`.
Both visits execute `b.push`.

## A–D · Which visits?

Fix a piece of a column between two successive marks. On each
visit through it, take the current receipt and the first conflict
for that receipt from [the loan rule](71-joined.md). The
[column](../src/steps/page/layout.rs) chooses the conflict once
its date is at or above the start of this piece. Its
[reader](../src/steps/audit/marks/stretches.rs) queries the
interval of lost use at that height. The two agree because loss
begins at the conflict and a new receipt ends that interval.
A receipt cannot change in the interior of the piece.

Let `W` contain the visits through the piece. Let `C` contain
those on which the conflict applies there. Each of those visits
contributes one first action. For each such action `a` compute
`W ∩ V(a)` by [incidence](69-witnesses.md). This includes every
visit on which the action is first. It can include others.
In the example both `C` and the visits to `b.push` equal `W`,
though only one visit contributes that action.

## E–F · What can a line say?

[Combine](../src/steps/page/branch/strokes.rs) the equal kinds
of explanation and retain the union of their links. The
[reader](../src/steps/audit/marks/branch/strokes.rs) accounts
for each bit once. Use the same [clauses](../src/steps/words/across.rs)
and [independent grammar](../src/steps/audit/speech/across.rs)
as at a break. Each clause takes its certainty from the union
of visits to its alternatives. The consequence takes its
certainty from `C`. In [sometimes](101/before_print.rs) only one
visit has a conflict. In `either` a borrow or reassignment
accounts for every visit. If `C` is empty there is no such clause.

Inside a statement this describes the current reference.
[Testing an additional use](page/paths.rs) requires
a break at which the student can insert it.
