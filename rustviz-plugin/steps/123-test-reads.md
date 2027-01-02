# Which address can I use after the test?

An example from [117](117-tests.md) can be made into a loop.
Give page a mutable address of open, read open as the test,
and put the address of spare into page in the body. The read
precedes the split. It bars a new use of the old address both
at the top of the body and after the loop. The new address
can be used just after the assignment. There is a way to reach
the exit without the assignment. A later test of open must
not invalidate an address of spare simply because the old
and new holders have the same name.

Check more than the first change in permission. Reinstall the
address of open before a continue. That address should be usable
on the way back and become unusable at the next read. Instead
put the address of spare there. The next read does not touch its
owner. Put a break after the installation. There is no further
test on this edge. Putting the installation only on the break
must not make the address usable on the exit of a while that
has run zero times.

Separate the dates of evaluation and dispatch. Try copying a bool
to a temporary, testing the scalar directly in the switch, loading
through an outer address, comparing a number, passing a shared
borrow to a call, reading a discriminant and taking a by-value
argument. Repeat with a test in a block where an explicit statement
comes between two reads. The operation belongs to the place read
by the compiler instruction. The split alone cannot supply the
reason why an old address has become unusable.

For each working example, attempt a borrow of the old address
after the test and another use after a replacement. A unique
borrow cannot remain in use over an intervening read of its owner.
A shared borrow can. Compare actual permission and the name,
date and support of the first loss independently.
