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

## A table just for the read

Try each test with the same two names first and second. Let page
hold a mutable address of either name initially, and install a
fresh mutable address of either name in the body. The test always
reads first. Choose a plain body, an unconditional break, an
unconditional continue or a conditional break. Try to use page
just before the assignment, just after it and after the loop.

The first and third positions have the same refusal rule. Either
the initial address is of first, or the body can return and its
new address is of first. In the latter case a use at the start
of the next body or just after the failed test would require
that address across the next read. After the assignment in
this body, before any jump, expect permission in every case.
There is no read of first between that assignment and this use.

Of the 16 programs per test, two of the four unconditional
breaks and three of each other four have the refusal, in two
of the three positions. Predict 22 refusals in 48 edits per
test. In the eight rows predict 176 refusals in 384 edits.

## Results

All 128 unedited examples and all 208 accepted changes drew.
There were 176 refusals. Calling with a shared address gave
E0502. The direct reads, including the test of a discriminant,
gave E0503. The table in
[reads.rs](iterations/positions/reads.rs) also checks that all
visits to the same proposed edit have the same answer.

The [fourteen examples](123/reading_the_test.rs) gave 1,223
additional single edits in [try_loop_edits.py](121/try_loop_edits.py).
All agreed with rustc, which refused 333. The replacement helper
now supplies a generic result without an argument. Comparing
against the specialised replacements of 121 gave identical counts
for each of the 144 generated examples. The reader caught changed
subjects, changes of extent and the wrong date on a second read.

Two runs of the generator on the delivered 122 gave 360 checked
pages. Seed 4011 gave the original 144. Seed 2080, with 108 per
reference kind, added 216. Rustc permitted 90,540 of the 152,508
edits and refused 61,968. None disagreed with the page.
