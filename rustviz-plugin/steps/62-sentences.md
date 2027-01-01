# What does the end of this borrow tell us?

In [write_through](62/write_through.rs) two marks on line 10
answer different questions. The dot says “This value goes into
what c points to.” The arrow says “c isn’t used after L10, so
this mutable borrow of a ends here.”

**The arrow can name a even when the dot cannot.** The first
argument of `digit` keeps `a` borrowed through the use of `c`.
The [signature](56-answers.md) says how long the input must
remain available. It does not say that the returned address
is the address passed in. Starting with the receipt at a
[store or load](../src/steps/audit/contract/references/claims/places.rs),
follow assignments, pointer reads and reborrows backwards.
Each step goes to an earlier event. A direct borrow identifies
a local. A call or parameter leaves the target unnamed. Check
both the claim and the owner's link against that result. A
transfer can name its producer while a separate dot names the
store. They must describe the same destination.

**The reason for an end is fixed by its last holder.** For every
[visit](43-contract.md), check each [end sentence](../src/steps/audit/contract/references/claims/ends.rs)
against the issue, its access and its last use. A named holder
gives the last line. At arm entry the departing holders give
the names. A call must have completed even when it returns no
reference. A loan that ends on that call can share its mark
with the argument. In either presentation, “still borrowed”
means some issue of the indicated place has begun and has a
strictly later end, or escapes to the caller. Exclude all
simultaneous ends together.

**Only e came from trim.** In [two_readers](62/two_readers.rs)
the separate “by” before `e` makes that clear. The first
`println!` ends the borrow made for `d`. The one through `e`
lasts until the second print. In [keep_first](62/keep_first.rs)
the subscript is a call in the compiler. Its second sentence
says “Using first keeps v borrowed.” After the push on line 6
an extra use is impossible and the same explanation becomes
conditional. The spelling of the operation distinguishes
brackets from an explicit call.

**Each arm has its own source for the return.** In
[choose_title](62/choose_title.rs) the bound `'b: 'a` allows the
first two arms to give the caller `full`. The compiler can
[write a temporary](../src/steps/lowered.rs) in each arm and
reborrow through it after the arms meet. Trace the return
backwards on each walk. Require one earlier write per private
local and a shared parameter at the start. A second write on
the same walk fails. The [replay](../src/steps/replay/control.rs)
keeps the actual join and checks the intervening instructions
before attributing the return to the arm. The [loan check](../src/steps/replay/loans.rs)
requires both region constraints at each reborrow and matches
each intermediate local and region on the way to the caller.
This rule is for the shared parameter returns of
[53](53-choices.md). It does not permit another assignment to
a named reference.

**Agreement on English alone is insufficient.** After combining
marks, the [reader](../src/steps/audit/contract/references/claims.rs)
checks the claims above and [local facts](../src/steps/audit/contract/references/claims/basic.rs)
including names and permissions at a borrow, readers at a
reservation, field conversion, copy or move, and destruction
on replacement or exit. The [tests](../src/steps/audit/tests/answers/sentences.rs)
alter every copy of a claim and print the altered sentence.
The grammar accepts it. Those facts must reject it.

This check assumes the operations, source ranges, types, and
[reconstructed loans](56-answers.md). It applies to the
sentences on each visit before the page combines visits.
It does not give a second derivation of every phrase. The
general wording at a permission line, grouping of alternative
exits, and which reservations are worth explaining still
depend on the page rules and the English grammar.
