# A projection through a method can name a place behind an anonymous reference

[In this wrapper](view-0.png) rustc lets `s.0` move. `*s` borrows the inner String through `Deref`, even if no previous loan remains. [In the Box](view-1.png) the same star can move the value. Another [example](view-3.png) needs two stars to reach the result through a reference. [A field selection](view-4.png) can also require a dereference that Rust inserts.

## The missing decision

The previous header asked if the receiver itself was a reference. The answer belongs to the target of a reference returned by the selected operation. Testing headers of named references or visible projected destinations missed the hidden address. So did a count of the loans, since the picture already told the borrow of `s`. The final version identifies the language operation in `checker/calls.rs`. The operand routes already know each store of the address. `checker/routes.rs` uses the unique receiver store, including each intermediate result, and consults the existing Copy answer for the pointee. The declaration carries the number of stars. The words use the existing form for a place that cannot move through another.

## Where else it happened

[The independent inventory](../../tools/overload_headers.py) follows the first MIR argument of each Deref or DerefMut call through compiler Borrow operands and preceding results. It stops at the column's actual place or a published alias. The first screen counts ordinary written stars and simple field selections with compiler source spans. The reverse check follows every new claim back to a real call and checks its depth and printed item. It retains counts for other adjustments and receivers it cannot relate to a column. The separate index counts include other language operations.

Among [the original 4,706 pages](main/before.json), 50 hidden results have a written star. 34 refer to Copy values. Of the other 16, 15 have a column. The remaining `*pick(true, false)` in `try_no_drop_glue_1137` is an unnamed operand without a header. Six simple field selections also needed the restriction. That put the number missing on identified columns at 21 across 14 pages. The original [extra](extra/before.json) and [controls](examples/before.json) were missing one and 25 respectively. One site can be repeated or share a single header with another.

The [first version](main/type-wide.json) remembered selected types. It gave 30 restrictions on main pages, including five without a use on that receiver. In [the extra set](extra/type-wide.json), a star applied to one String made two other Strings gain the rule too. Selecting each actual input removed those. Two guard addresses needed the same binding alias as the visible column. Dereferencing that compiler pointer does not add a star in the source.

## Verification

[The compiler trials](compiler.json) use [ordinary wrappers and generic types](../../tools/deref_probes.py). Rustc accepted 188 insertions and rejected 96. They include the difference between assigning through DerefMut and taking the same value by move. [All 378 active tests passed](test.log) with three ignored. The tests also cover direct fields, unrelated bindings, Copy targets and dereferences in guards.

[The final comparison](main/mark-pairs.json) found changes to 23 main headers on 17 pages. The main drawing run had 4,705 ordinary pages and one existing macro notice. [All 24 restrictions](main/overloads.json) lead back to their actual operands. For all 49 identified star uses and six field accesses in the first screen, the presence or absence of the rule agrees with Copy of the target. A single header can forbid moving through both `**pair` and `***pair`. [All 365,734 sentences](main/hover-links.json) retained their links. The 73 extra pages have [two such rules](extra/overloads.json). [The controls](examples/overloads.json) have 21. A stopped check was resumed on the saved drawings for the main [header](main/header-targets.json) and hover comparisons. The nine remaining index candidates belong to the next comparison.

[A separate pass](../../tools/overload_plants.py) changed the receiver or number of stars, removed or doubled a claim on each controlled operation. The checker refused [all 84 mutations](mutations.json).
