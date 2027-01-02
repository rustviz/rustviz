# Which line answers here?

At the beginning of line 7 in [perhaps](21/perhaps.rs) can
you print `s`? Try it with `println!("{s}");`. The line at the
left has dashes. The sloping line at the right comes from the
same name but goes round the block. There is nowhere on that
side to insert the call.

## Rule · The inside of an arm

Retain the functions, histories, insertion intervals and captions
of [46](46-empty.md). Strengthen the test of [38](38-ink.md)
for a connection on a named leg. A row start has to lie **in
that arm's body**. Keep both earlier tests, settlement on
every visit and absence of words exclusive to a disjoint arm.
Apply all three at the start of the same row, with the same
clipping by stops. This still says nothing at a point where
there is no such row. Keep the precedence of actual answers
and declaration strokes, the pale slopes and the grey controls
and results.

In [visit](35/ink_on_arms.rs) the double line just above 9 is
on the left. The call has borrowed `book`. The right line there
is pale. Line 10 starts inside the first body. Line 11 starts
inside the second body. Above 14 the right leg has dashes.
The earlier picture in 35 gave answers for both legs on the
punctuation. In [destination](47/which_line.rs) the first arm
can take `item` but offers no insertion interval of its own.
It has no full-colour connection all the way down to the join.
The second arm has an interval for adding a statement before its
closing brace.

## A through C · Where to ask

The quantification over edits is exactly that of [43](43-contract.md).
The new test applies only to the connecting ink outside the
checked intervals. To see why it suffices, take any row start
admitting an insertion within a choice after dispatch and
strictly before resumption. Inserting into a block requires its
opening brace to have occurred and its closing brace still to
come. Thus the inserted position is strictly after the start
and before the end of the arm expression, even for an insertion
in a nested block. At each enclosing choice there is exactly
one such arm. Distinct arm bodies have disjoint byte interiors.
A bypass has empty interior. Consequently every leg belonging
to an incompatible choice is pale at the insertion. If a
column goes straight through an intervening choice, its insertion
answer still has the support of that break alone, by 35.

## D through F · A positive witness for the row

For a body from row `i` through `j`, precisely the starts of
rows `i + 1` through `j` lie inside it. The first token has
positive length. The byte of the last token on `j` is at or
after that row's start. Even when the two bodies meet on
`} else {`, only one contains that row start. The earlier word
test matters when executable text of the next arm also occurs
on that row. A one-line body and an absent one supply no starts.

Identify the leg by its nonempty set of visits. Two siblings
or arms in disjoint subtrees have disjoint visit sets. In
strictly nested choices the inner set is strictly contained
in the outer. Choices in sequence admit all combinations, so
one can visit either arm without visiting the other. Thus each
set identifies at most one arm. This argument requires the
total, nonempty alternatives and absence of early exits of
this step. It is also checked at [collection](../src/steps/audit/marks/branch/family.rs).

The [writer](../src/steps/page/layout/flow.rs) adds two
intervals to the union of excluded row starts for the leg,
through `i` inclusive and after `j` exclusive. For a skip add
the entire line range. The [reader](../src/steps/audit/marks/branch/lane.rs)
enumerates starts from the measured edges and tests the body
of the arm in the independently checked fork. This gives the
same set by the preceding argument. Removing the parts owed
to answers clips both calculations at precisely the same
heights. A visit set can identify an outer arm while several
inner arms share the vertical. In this case all actual answers
retain priority. Every other tested state remains the meet
over that vertical's visits.

No new incidence, order, crossing or hover target is introduced
apart from cutting or joining successive parts of a rail. The
caption of the rail still identifies its own arm at either
strength. The reader insists on the corresponding opacity and
presence or absence of the state attribute. Compare [adding a
permission to a bypass](../src/steps/audit/tests/paths.rs)
with [reading both legs](page/choices.rs), including the
continued call on lines 7 through 9 of `visit`.
