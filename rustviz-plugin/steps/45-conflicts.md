# Which change stops a later use of a returned reference?

In [reserve](45/kept_slice.rs), pair gets slices of x and y.
Before push_str returns you can still copy the result in
its argument. Afterwards that extension would cross an exclusive
use of y. Rustc points at the start of the receiver use on line 8. The
exclusive use begins at the call after evaluating its arguments,
on line 11. The change to x comes later. The body of pair always
returns the first argument, but its signature ties both inputs
to the result.

## Where to look in the compiler

**A saved result has a definite set of local issues.** Use the
[instantiated signature](40-witnesses.md) for this call. Follow
each required operand back through the [actual copies](44-holders.md)
and [conversions](34-coercions.md) to earlier calls or to a base
case. Each edge goes to an earlier operation. The set for a local
borrow consists of that occurrence alone. A literal and an incoming
reference contribute no local issue. Union gives exactly the issues
required by a new use of the receipt. Different paths to one issue
do not create a second loan.

**Every such issue borrows a whole named local.** The base rule
accepts a direct shared borrow of a ground value, including a
receiver borrowed at a method call. A projected field result in
the callee reaches the caller through its receiver parameter.
Reborrowing through a shared reference and converting to a slice
carry their required inputs forward. A reborrow through a mutable
pointer cannot supply a stored result. A borrow of an unnamed
clone goes only to push_str. Check the actual place, kind and
reserve point of each watched issue in the compiler's BorrowSet.

**Each issue has its own first obstacle.** Apply the
[first conflict rule](29-conflicts.md) separately at each index.
The [search](../src/steps/replay/loans/invalidations.rs)
orders the start points of `loan_invalidated_at` along the ordinary
visit after that issue. Skip a pure reservation only after finding
the corresponding activation for this very index. Consider
intervening points too. An unexplained first point stops the page.
In [again](45/second_view.rs) the mutable argument to write stops
a later use of a and b. The next borrow of s starts a new search.
The change at write cannot explain the later loss of c.

## From several issues to one answer

**The earliest change among the required issues wins.** Restrict
the first obstacle of each issue to this binding's scope. In
reserve the copy called part is already out of scope at the
activation. For r and copy keep both causes. Before the earlier
one every required extension is compatible on this path, subject
to the other [tests at the break](10-shared.md). From the earlier
one on, at least one required extension fails. A later value for
the same owner cannot renew the old borrow. The [reason on the
dashes](46-dates.md) dates a reassignment by its target token.

Compare the [instruction dates](../src/steps/replay/loans.rs),
including storage ends. Within an instruction operands precede
the destination. In [change and reverse](45/change_order.rs)
the move from y occupies a separate instruction before
the store to x. Reversing the inputs leaves that order intact.
In [leave](45/closed_pair.rs) x and y end at the same brace.
Follow the storage ends in reverse declaration order. No insertion
point interrupts destruction at that brace.

The [source prediction](../src/steps/values/carriers.rs) records
the first incompatible operation for each pending issue. The
[page reader](../src/steps/audit/witnesses.rs) finds the nearest
effect on the owner in a backwards scan. Both must agree with
the compiler search, including causes which never become the
first one displayed. The [tests](../src/steps/replay/loans/invalidations.rs)
reverse the relation and separately remove an activation for each
input. The [edits](witnesses.rs) try extending the references.

The argument assumes the ordinary nonrepeating visit and the
compiler and access rules of [29](29-conflicts.md). A choice
between reference values or a loop would require a new argument.
