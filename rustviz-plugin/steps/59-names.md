# A second declaration before the first one ends

In [twice](59/letters.rs) `clone` borrows `draft₁` on line 23.
The expression on line 24 takes `draft₃`. The call on line 28
takes `draft₂`. The same spelling has been through three
declarations. The parameter is still there. Its String is
dropped on just the first way.

## Rule

Keep [58](58-products.md), allowing the ordinary [block
rule](8-scopes.md) for any number of declarations with a
common spelling. This includes parameters and declarations
on opposite arms. Use the limits on the **whole** function
before unfolding. In particular a single written row retains
the [limit on transfers](15-checks.md), even for transfers
into different variables with the same name. Retire the
`ParameterShadow` exclusion in [49](49-holders.md).

## A–C · Which variable does a statement mention?

Give every binding its own place. A parameter is present
throughout the body. A local enters lookup after the terminator
of its declaration, and leaves at its block's close. An
initializer can carry out every action in a nested scope
before that entrance. Use the checked resolutions of paths
for all the existing uses. For a proposed statement use the
latest active declaration of each symbol.

**Lemma.** At a written insertion the list of active
declarations in order of entrance is independent of the arriving
visit. Within a block all the preceding statements have
completed, except possibly one that contains this insertion.
A containing `let` has yet to enter lookup. A containing
decision has the same arm at this insertion on every arrival.
A completed arm's declarations have all gone. Induct on the
blocks containing the insertion, starting with the parameters.
There is no loop to repeat a declaration, no unstructured entry
and no early exit. Thus the winner and all the names it hides
are fixed. This argument would need a new case for declarations
in a pattern.

Consequently the lookup part of each answer commutes with the
intersection over arrivals. No direct edit can use a hidden
declaration. Apply the state and loan rules of [51](51-answers.md)
to the same individual places as before. In particular neither
hiding nor restoration kills a loan or drops a value. A keeper
can still be used when its source is hidden, as in
[inside](59/lookup.rs). Conversely the proposed use of the
visible spelling in `lost` would place no requirement on the
old borrow. Its obstruction remains part of the account of
`p₁`. On line 42 of `three` in the first example, `other₁`
can be empty, moved or occupied. None of these alternatives
changes the meaning of `other` there.

**Order of destruction.** The order is that of storage in
the entered block, also for declarations whose names are no
longer available. Removing a hidden binding at redeclaration
would get both the date and the support wrong in `twice`.
At a common close apply [56](56-drops.md) to each place,
requiring payment exactly where the last occupant owes one.

## D1 · Distinguishing the slots

The [syntax reader](../src/steps/written.rs) numbers the
declarations in order of their written names. A declaration
in an arm still counts on visits that miss it. The
[instruction account](../src/steps/replay/questions.rs)
looks up the active compiler locals at the cut. It recovers
the winner from the individual declarations, including at
breaks with no intervening instruction. The spelling alone
could neither select the compiler local to credit nor establish
which of two simultaneous storage intervals has ended. Use the
existing local correspondence and exact block exits of 8 and
[43](43-contract.md). There is one entry and exit for every
visited place, and neither for an unentered place. The common
numbering does not take an unvisited binding into scope.

## D2 and E · Statements and links

[Count](../src/steps/audit/contract.rs) the declaration tokens
at or before this one with the same resolved symbol to recover
the ordinal, even inside an initializer. The [writer](../src/steps/page/branch.rs)
and the [independent reader](../src/steps/audit/marks/branch/family.rs)
obtain the winner from their respective question tables.
A hidden answer links first to the old declaration and then to
the selected declaration. This second link can also identify a
holder. Use the one occurrence just once.

Separate the assertion about the value from the assertion
about spelling. Keep the alternatives about absence, moves,
obstructions and outstanding loans with their dates. When the
direct uses are all blocked by lookup, omit advice about an
edit to this name. In particular, even the *possibility* of
a shared loan without any move no longer entails that the name
can be used for reading. The [conclusion test](../src/steps/audit/contract/conclusion.rs)
checks each winner and the value alternatives in both
directions. A full hidden premise cannot explain the absence
of a value. A missing premise cannot be turned into harmless
shadowing. Each class still needs its own evidence. Excerpts
keep declarations of one symbol connected through the shared
headings as before.

## F · The dotted stroke

Start with the [stops of 38](38-ink.md). The name can change
without a mark in its column, even when there is no reason to
split that column. Take the first and last tracks of every row
where it loses or regains selection as additional stops. This
includes loss and recovery on the same row. Within this row
there is no intervening row start. The portion between the
stops has no answer of its own. Observe any incoming answer
before the first stop and any new one after the last.

The writer finds the previous winner when each declaration
enters. It schedules a restoration just when the block of the
new declaration is inside that of the previous winner. After
hiding within a block the older name never becomes visible
again in that block. Further nested shadows concern the new
winner. At coincident rows process temporary intervals before
a permanent one. Independently the reader takes the union of
the lexical intervals of **all** later declarations active
within the old one's lifetime. It counts how many span each
row, excluding those starting or ending on that row. A positive
count keeps the old name hidden across the row. At count zero
any endpoint can change the winner. These two descriptions
give the same stops and the same selection between stops by
the lemma. A declaration that contains the old one in its
initializer contributes no interval to the old column.

Take the intersection of the states of the measured edge as
before. When the name is hidden a readable occupant gets dots.
Missing or unusable on any incoming way gives dashes. Thus a
dotted line still has a value, and a dashed line can *also*
have a hidden name. This masking commutes with intersection
because the winner is common wherever a question is offered.
The relief on a slant or beside code on another leg remains
pale. It makes no promise of a statement there.

Between stops retain the track and row calculation of 38.
When a knee shortens the edge it can clip one of these
additional stops. The first and last tracks are spaced from
the next row, so clipping cannot remove a different row's
answer. The reader recovers the switches from the measured
rows, checks that an answer crosses none of them and accounts
for each intervening piece with its own ink, height and
support. Altering the spelling, the linked declaration, the
row of an end or the payment of a hidden drop therefore fails
the same comparisons as on a visible column.
