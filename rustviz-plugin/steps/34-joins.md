# Read up from the join

In [first](34/one_join.rs) point at the left slope on `n`. It
selects the first block. The right slope selects the second one.
Each dot says what `n` gets. Which one belongs to each block
is legible without pointing. There is nothing above those dots
on `n`. A second pair of slopes with another ring on the right
would repeat the same alternatives.

In [next](34/one_join.rs) follow the thin grey line instead. It
can stand for the result up to the common write to `c`. Again the
two legs show both alternatives. In [choose](23/choose_one.rs)
each of `x` and `y` already has a value on entry. These columns
split, the new one starts below, and all three have a join.
These are the same three readings of an arm as in
[23](23-results.md) and [29](29-stored.md).

## Rule and invariant

Keep exactly the domain, size tests, histories and compiler checks
of [33](33-mentions.md). Thus A, B and C are unchanged. In the
[description](../src/steps/page/branch.rs) first determine where
a choice acts, ignoring the unlabelled column. There are three
possibilities for a column with marks on the alternatives.

* A value or an empty named place was already there. The line
  divides at an upper ring. There is a lower ring, even if no
  value of that name can be used below the choice.
* A name or waiting result first receives its value on each
  alternative. There is **only a lower ring**. A new name local
  to just one alternative is a different case. Its column has no
  incidence at this choice.
* A tested temporary ends on both ways of an `if let`. There is
  **only an upper ring**. The rule for a `match` subject supplies
  no split at this choice, by [32](32-tested.md).

The invariant is **a lower ring with one incident leg per arm,
in source order, for every choice**. Use a bare fork on the right
when no column supplies such a ring. In [first](34/only_a_test.rs)
the grey legs end at their drops. The bare fork shows the join.
In [second](34/only_a_test.rs) the grey line never splits at all.
The bare fork shows the whole choice.

There is one continuity requirement. Between two bare forks on
the same descent, carry the unlabelled line through each intervening
choice, splitting it there too. In [first](34/middle_choice.rs)
the innermost test is visited on only one arm of the middle
choice. Placing it on an undivided outer line would say that both
arms visit it. In `second` there is no such test. The unlabelled
line can continue straight. In [no_new_value](34/no_new_value.rs)
the outer fork already has a join and there is no incoming
unlabelled line. Just the inner test needs a bare fork.

## D1 and E · Which slopes remain?

Let the nodes of the ordered containment forest be written
choices. Call a node empty if none of its columns supplies the
lower ring. Take all closed ancestor intervals with **both**
endpoints empty, including intervals of length zero. Their union
is the required set of nodes in the unlabelled column.

Here is a derivation without searching for pairs. Descend with a
flag for an empty strict ancestor. Return the width needed for
the unlabelled column. Zero means no empty descendant or self.
At a node with no incoming need and a supplied join, the largest
of the child widths suffices. At an empty node, or at a node
with the flag and a positive child width, split and add the
child widths, charging at least one for each bypass. Otherwise
charge zero. For a sequence take the maximum. Induction gives
both the stated zero criterion and the interval predicate,
since the flag witnesses exactly the upper endpoint and positive
width on return witnesses a lower endpoint. If a branch of
the forest has no empty endpoint on one side, no added arm
is required there.

For the other columns use the earlier recurrence throughout.
[Lay out](../src/steps/page/layout/flow.rs) the slopes and
tracks of a visible split as before. If there is no incoming
line, there is no upper ring, upper slope or upper track to
reserve. Keep the test, its word when due, the tracks of all
earlier effects, and the spacing for the lower slopes. This
includes the [eight arms](34/eight_values.rs), whose lower
slopes require more space than one track. Keep the previous
separation and target construction on every surviving slope.
The added unlabelled widths are bounded by the same sum as
in [21](21-if.md). Removing a duplicated mark does not change
the support of a leg, gap, issue, exit or any later event.

## D2 and F · What fixes the first position?

Use the [page reader](../src/steps/audit/marks/branch/family.rs)
with the checked histories. For each choice find which columns
require a change during its arms. Distinguish the continuing,
first receipt and final destruction cases by actual receipts and
the scope lemma of 32. Take the union over visits. Compute the
unlabelled obligations separately by testing **both** containments
of the source extents against the set of empty nodes, one for an
ancestor and one for a descendant. Require those and only those
forks.

At a choice require a common measured height for the join.
Require a common upper height exactly when there is a split.
A tested temporary still requires its upper ring at that height.
A first receipt requires the opposite incidence. Charge the
intermediate tracks of the long slopes at the ends actually
present. Require one possible target for each arm at least at
the join. Compare all legs with the same arm on all other
columns. Every mark still pays its own date, support, links
and word, including the test dot when present.

**Lemma.** Fix a visit and a column. All of its choices with
no incoming stroke form a single nesting chain before the first
dot of that column.

Indeed the first change of this column on the visit has to
supply it, and each of the choices has to enclose that very
supply in the selected arm. The distinct selected arm bodies
containing one written occurrence are nested. No earlier mark
of this column can precede the supply, even on the same row.
The order of opening these choices in the history must be
outermost first, with strictly reversed order at their joins.
This proves the lemma.

The [line reader](../src/steps/audit/marks/branch/lane.rs)
therefore takes this initial sequence in visit order, requiring
at each step the previous axis as centre and selecting the lane
of that leg. This costs no invented height. There is no line to
the first dot. Check that dot at the resulting axis and read
onward as before. Every join must return to the correct parent
from an active leg at the measured position. Restore the
parent axis. A missing dot, a slope in the wrong direction, an
upper ring on this column or the wrong choice of lane fails.
The same check applies if some other column does show the
opening. The global order of visible heights, the nonoverlap of
siblings including all nested lanes, and the order of all actual
effects and joins from [21](21-if.md) still apply.

For the human reading, one may start instead at the lower ring
and follow the desired slope up to the dot or to a smaller join.
In [nested](34/join_twice.rs) the left slope leads to a join of
its own, the right slope to `3`. In [two](34/short_calculation.rs)
the first join finishes before the next choice, though both use
one source row. In [choose](34/shared_height.rs) use the rings
on `d` to locate the same outer arm as on `s`. The older initial
values, new values and temporary endings are distinguished by
the visible incidence at the ends. The source and order of the
legs give their identities on paper. For pointing, the same
ordered supports on a single remaining join give a selectable
representative of every alternative.

See the [drawings](page.rs), [altered first dots, slopes and
rings](../src/steps/audit/tests.rs) and [library reader](../../rustviz-lib/tests/common/page.rs).
The latter can distinguish the first dot on a new leg without
consulting history. Its support is contained in this arm.
An earlier dot occurs under every continuation of its prefix
and so also meets every other arm.
