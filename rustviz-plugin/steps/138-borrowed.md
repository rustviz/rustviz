# 138 · Borrowing in a pattern

In `if let Some(n) = &name`, what does `n` borrow? Draw the arrow
from `name` to `n`, label it `name (Some)` and put the last use at
the return of `see` in [`name`](137/by_address.rs). There is a real
loan even on the way without `n`. Its end belongs on that way.

This replaces the display rule of [137](137-subjects.md). Keep its
rule for admission, all three readings of the temporary and the
bounds, including the charge for the temporary. In particular, the
edition is Rust 2024. No step in this change infers that the
referent is used just because it has a name.

## A through D · What may be left out of the picture?

Write `u` for the private reference slot of one such decision.
The following facts apply separately on every visit of the
decision.

1. There is a single installation. Its occurrence identifies the
   reference operator in the tested expression. The supplier is
   the address of a written place, including the existing rule
   for sharing through a pointer. Each use that gets the
   reference from storage names this installation.
2. The inspection reads the referent. All other such uses
   supply the bindings of **one** pattern. The parts come
   from the effective modes and paths on that visit. No other
   expression can resolve a name to `u`. The installation,
   inspection and selected bindings occur before any insertion
   in the selected body. They have no intervening statement
   boundary. A failure can have no pattern receipts at all.
3. At an insertion, distinguish a restriction *on* the use
   of `u` from one *held by* `u`. The former is quite real.
   In `conditional`, for example, `s` requires the reborrow
   through `u` in addition to the loan on `o`. Its delivery
   consumed the address before the first insertion. Every
   continuation requiring the original address after that
   boundary has to use a recipient, saved input or lifetime
   from the ordinary account. Neither a later load from `u`
   nor an assignment to `u` is possible. A visit without a
   binding cannot start such a demand by itself. The demand
   check requires each named keeper and each lifetime keeper
   without a saved argument to be in the active set of
   source bindings. That set excludes `u`. It still checks
   the obligations on `u` in the separate part of the gap.
4. References have no destructor. Giving up this storage
   does not release the captured object for reuse in the
   presence of a surviving demand. For example in `split`
   the last demand can come from `change(t)` after the
   temporary has already gone out of scope.

These facts concern the pinned grammar. In particular they do
not license suppressing a value returned by a call with its own
destructor. Registration of the private slot by operation and
the full checks of 137 precede the projection. The histories
retain the same closes, loans, losses and insertion answers.

## E · Visible operations

Order operations first. In the [table](../src/steps/page/branch/table/addressed.rs)
give the address and the inspection one dot at the receipt of
the address on the written place. It says that Rust reads the
place. The words for a bare pointer distinguish its referent
from the pointer. Both instructions precede the split. Between
them is only the private installation. There is no competing
use or edit to place on one side of just the inspection. In
particular the cost to another outstanding reference at
acquisition keeps its original date.

Give every binding its ordinary transfer on the selected leg.
Start it at the same place as the read and retain the receiver
as the occurrence identifying this transfer. Link the operator
as well. Append the pattern projection to the full written
place, even if a separate column already names a product
field. A binding receiving a reference borrows from this
place. A binding receiving a scalar from under an explicit
`&` in the pattern gets a copy. Moving the *reference*
out of `u` cannot draw a move of the owner. The ink on
the owner at a transfer depends on all outstanding restrictions
there, exactly as it does for the read.

Charge each end to the place it actually restricts. This
retains an end whose last action uses `u`, with no invented
sender. It removes the restoration of access through `u`
itself. Redirecting *that* restoration to the owner would
be wrong. In `several` access through the first field's
pointer can cease to be needed while the other field still
keeps the original loan alive. In `independent` a replacement
can end the restriction through `p` while a descendant still
uses the old address. The end on `p` names the original
date in that case. Ordinary names continue to have their
own last dots and loan ends.

Projection keeps the earlier ordering on all remaining
payments. It takes place before packing, taking the union
of columns requiring a fork, allocating widths or laying out
tracks. Each leg with a pattern arrow on the written place
therefore pays for a contact on it. Even an arm without
a binding needs a leg. As before a fork with no returning
column uses the control line.

## F · Recovering what was said

The [page reader](../src/steps/audit/contract/addresses.rs)
starts at the receiving write. It checks the operand even
for a receipt with no visible column. The installed reference,
its supplier and the field path in the pattern determine
the source of the arrow uniquely. The type and access of the
operand distinguish a whole reference from a borrowed part
and a copied part. The inspection must find the same
installation. No other receipt from the same named place
will do. The reader obtains the participating columns from
the resulting changes and measures the shafts against both
ends and the entire selected name. It checks the end of
the original restriction with the same completion and
outstanding issues as before. A drawing cannot insert
another return for a hidden receiver or give the read or
the binding to another way.

Thus the inverse recovers the visible account. The hidden
storage times follow from that account **and the checked
source** under 137. No inference of those times from a
student's last dot is required.

The [installed check](../../rustviz-lib/tests/common/page/dates.rs)
also parses the source independently. It matches an operator,
its base, field tokens and each pattern receiver to the read
and arrows. It checks support against the leg containing
that receiver's body. At an inserted statement, a diagnostic
on the address expression can cite the loan already present
before the split. The arrow in the arm also supplies its
own projection. Both occurrences survive in the check even
when their labels use the same name.
