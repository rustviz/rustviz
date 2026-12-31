# What justifies each underline?

In [operand_sites](40/operand_sites.rs), compare `pair(p, p)`
with the two calls to `id`. The first result needs one local
owner through two arguments. Neither literal needs a local owner.
Hover over the arrow to both or each ƒ on line 14. Each
argument has a separate link to its own occurrence.

## Reconstruct the requirements before reading the marks

**An argument is required exactly when its formal region outlives
the result and is not forced to be static.** See the
[signature rule](31-bounds.md). The page reader starts from the
[actual instantiation](../src/steps/replay/loans/instance.rs)
checked at the terminator. Starting at the result, repeatedly add
the longer end of every declared pair whose shorter end is in the
set. After n rounds this includes every predecessor at distance
at most n, by induction on the last edge. Stop at equality, which
must occur on this finite set. Repeat at static. Remove that second
set. An implicit edge from static to any other vertex cannot change
the difference, since every path using it already reaches static.
Compare [every formal](../src/steps/replay/loans/calls.rs) in
position order before coalescing owners. Equal regions need no
edge and select each occurrence.

**The whole operand determines the link.** In nightly-2026-05-01,
`rustc_mir_build/src/thir/cx/expr.rs` wraps the adjusted expression
in a scope carrying the HIR span. Dot notation puts the receiver
first. In `src/builder/expr/into.rs`, MIR construction retains the
span of each such argument on the call operand. The
[check](../src/steps/audit/witnesses.rs) compares that span directly
with the proposed bytes in the compiler’s normalized file. This
also covers a constant operand. Underlining just x in `&x`, or the
other occurrence of the same literal, fails the comparison.

**A claim about a slice needs the particular operation.** For
[an implicit conversion](34-coercions.md), compare the set of
supplier events with the checked Deref instructions. For
[the explicit method](38-views.md), compare the definition on the
terminator with the standard diagnostic item. Read the sole actual
operand to find the receiver. A user function called as_str may
return a literal.

## Check the end and any later loss

In [several_routes](40/several_routes.rs), a copy of p requires
both loans. At the end of the loan of y, find the links through
p and through b. Reconstruct each saved operand’s entire list from
the incoming issue, the receipt read or a call result. Formatting
also needs the outer address. Compare all operands, including ones
whose issues also arrive through another argument. The [holder
check](44-holders.md) verifies the origin of each receipt and the
last use on the compiler’s return or statement edge.

In [first_loss](40/first_loss.rs), y is the second argument of
both. It changes first. A later read of r would already cross the
first activation. To recover the conflicts, go backwards once.
For each owner, keep the nearest incompatible operation seen so
far. On crossing a move, write, replacing drop, exclusive borrow
or activation, replace the entry for that owner alone. On reaching
a shared issue, its entry is therefore the first such operation
after the issue. In particular a replacement with a drop records
the drop, and a reservation records the call where it activates.

Discard effects after the reference leaves scope. Include the
storage end if the owner leaves first and nothing intervenes.
Compare the causes in event order. A close precedes the event at
its cut and simultaneous storage ends follow reverse declaration
order. The earliest cause dates the change to the column even
when two conflicts share a row. Every later gap where the receipt
remains has to name that cause.

The [tests](../src/steps/audit/tests.rs) give both histories the
same altered claims. Separate [caption tests](../src/steps/audit/captions.rs)
check the words for a returned literal and an outgoing copy. The
reader assumes rustc’s resolved identities, operand spans and
checked region evidence. It need not decide which referent a
program function returns at run time.

See [tied_inputs](40/tied_inputs.rs) for the limits on
[formal independence](16-exclusive.md) and the
[recorded qualifier](35-constraints.md).
