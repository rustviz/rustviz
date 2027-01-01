# What does a String slice borrow?

In [namesake](32/namesake.rs), both calls return a shared reference
and both keep s borrowed. Only the method call lets us say that the
reference goes into s. The free function returns a literal.

## Three separate checks

**For the direct borrow the receiver is a named owner.** The [written reader](../src/steps/written.rs)
requires the standard String type, a whole local place, one implicit
shared borrow and the external diagnostic item `string_as_str` in the
inherent implementation for that type. The [instruction reader](../src/steps/lowered.rs)
requires a fresh borrow of an owned String, the actual function
operand and that same borrow as its only input. The
[replay](../src/steps/replay/mod.rs) recovers the owner from the
supplier of this input. The printed name has no role in resolution.

**The result keeps that loan for as long as it is needed.** The
receiver and result share the sole lifetime of
`for<'a> fn(&'a String) -> &'a str`. The
[instantiation check](../src/steps/replay/loans/calls.rs) requires
both edges at the call, from the input to the fresh region and from
there to the destination. The [result rule](30-results.md) now has
one required position. It carries exactly the loan created at the
receiver. A copy of the result carries the same requirement.
In [slice](32/slice.rs) compare the ends at the copy's inspection,
a discarded result, a store and an annotated let. In
[slice_argument](32/slice_argument.rs) the first slice waits while
the block runs. The next one travels through `id` to the print.

**The slice views the receiver's contents.** On nightly-2026-05-01,
`alloc/src/string.rs`, the standard `String::as_str` returns the str
view of `self.vec.as_slice()`. This extra fact licenses the words
“into s” at a direct assignment. The [page check](../src/steps/audit/contract/results.rs)
requires the replayed method, that exact owner, one requirement and
the corresponding issue. A copied reference can preserve its loan
even when a later call offers no such guarantee about its contents.
The [negative test](../src/steps/audit/tests.rs) changes the claim
and the proposed origin together. Publication must fail.

## What the caller can change

In [two_inputs](32/two_inputs.rs) both positions of `longest` are
underlined. The second copies a reference to a literal. Only the
first supplies a local loan. Immediately before printing, a mutable
borrow of string2 works and one of string1 fails. The
[tests](slices.rs) compile these edits in place and check the
corresponding caller in the Book's first `longest` example.

The branching body still has its own notice. This step covers dot
syntax on an owned String. See [the conversion rule](34-coercions.md)
for implicit `&str` arguments and [the saved reference rule](38-views.md)
for borrowed receivers and explicit paths. A temporary String
owner remains outside this rule.
