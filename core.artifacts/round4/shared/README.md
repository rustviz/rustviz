# Shared references without a local conflict

## Where the names disagree

[The cross-column reader at 8f55f5301](before/found.json) still reports 16 cases on 14 programs of the 31 in note 115. Six concern immutable statics, one concerns a mutable static, and seven concern fields reached through a shared reference. The other two name a closure as the borrower and the captured binding as the holder.

[The independent inventory](../../tools/static_addresses.py) starts at MIR locals with a static definition. It groups addresses by body and by the compiler identity of the item. Two declarations can have the same path string and different item numbers. In the other direction, one item can have several addresses. One read of `COUNT` followed by a borrow is enough to expose this. The arrow starts on the `COUNT` column, while its sentence names `COUNT₂`. The reader comparing columns misses that mismatch because it starts with the displayed name.

| Set | Bodies' distinct items | MIR addresses | Items with multiple addresses | Shared borrows of a static outside the conflict set |
| --- | ---: | ---: | ---: | ---: |
| [4,706 main](before/main.json) | 67 | 74 | 5 | 38 |
| [73 additional](before/extra.json) | 1 | 2 | 1 | 1 |
| [14 reported](before/focus.json) | 8 | 8 | 0 | 6 |
| [Four controls](before/examples.json) | 25 | 28 | 3 | 24 |

The [controls](controls/) cover repeated and overlapping borrows, copying a holder, rebinding the holder or the lender, a never-used borrow, an optional holder, different and identical lenders on the two arms of a choice, an opaque call, and a mutable static. Compile to metadata only.

## One spelling per item

The checker now assigns names to the compiler's static definitions in source order. It still distinguishes two identically spelled definitions and keeps every original MIR place. See [a repeated access](names/pic-0.png), [two fields](names/pic-1.png), [a genuinely different item](names/pic-2.png) and the [smallest repeated example](names/rare-0.png).

[The name check](names/static-names.json) matched all 74 addresses on the 67 main headers and both addresses on the [one additional header](names/extra/static-names.json). It requires the right definition on every projected place. The only permitted substitution in its mark comparison is the spurious number on a repeated address. It then compares all IDs, marks, reasons, claims and rendered captions with multiplicity.

| Set | Marks | Identical | Changed spelling | Of those, changed ID |
| --- | ---: | ---: | ---: | ---: |
| [4,706 main](names/mark-pairs.json) | 582,842 | 582,824 | 18 | 4 |
| [73 additional](names/extra/mark-pairs.json) | 9,053 | 9,048 | 5 | 0 |
| [14 reported](names/focus/mark-pairs.json) | 3,789 | 3,789 | 0 | 0 |
| [Four controls](names/examples/mark-pairs.json) | 928 | 915 | 13 | 0 |

The general pairing registers the header, line and call for `ORIGIN₂.y` as three removals and three additions. It pairs the renamed dot by its place. All four have the same compiler sites, and the [name comparison](../../tools/static_addresses.py) matches the three remaining pairs. In `rv3_return_provenance` the two borrows of `GLOBAL` are distinct operands on line 23. Both bullets retain their own pieces.

The frozen judge's [raw objections](names/truth-all.json) fell by one to 12,603 on 2,782 programs. The matched count is 10,814 on 2,354 and the frozen count is 10,214 on 2,205. The [six-rule](names/review6.json) and [nine-rule](names/review9.json) counts each fell by one to 8,679 on 1,995 and 5,818 on 1,613. It now recognizes the endpoints of the copy from `OTHER` into `NAME`. [The other changes](names/strict-changes.json) leave 312,317 confirmations and 2,351 undecided questions. Still 842 unread and one unchecked program. All 27,719 trials were detected. All 320 active library tests passed with three ignored.

The [cross-column reader](names/neighbours.json) now sees **one more silent lender in each repository set**. The `COUNT` that `r` or `b` borrows now has the same name on both columns. There are 599 main findings on 300 pages, including 17 silent lenders on 15 pages, and 14 on seven additional pages, including one silent lender. The controls went from 25 to 27. No other cross-column finding changed.

## What the compiler forbids

[Fourteen probes](before/permissions.json) insert one access while the holder still has a later use. The [probe program](../../tools/shared_probes.py) checks the diagnostic code and its primary byte span. All 14 agreed. The test uses the pinned compiler to emit metadata and never links or runs any of these examples.

| Place | Extra access | rustc |
| --- | --- | --- |
| Local or field reached through `&mut` | Read during a mutable borrow | E0503 |
| Local or field reached through `&mut` | Write during a shared borrow | E0506 |
| Field reached through `&` or immutable static | Read or take a shared reference | Accepted |
| Field reached through `&` or immutable static | Write | E0594 |
| Mutable static, outside an unsafe block | Read or write | E0133 |
| Mutable static, inside an unsafe block | Read during a mutable borrow or write during a shared borrow | Accepted by the checker |

Acceptance of the unsafe expressions tells us nothing about whether running them would be valid. The settled wording for a mutable loan on a line says the reader cannot use the lender. That restriction is absent from the compiler evidence for `ref_static_lender_mut`. Its borrow dot and arrow remain. I asked the coordinator about wording in the progress log.

## A later mention

Rustc puts the local for `r` at `Mid(bb0[9])` in [its use facts](before/var_used_at.facts) for `let _ = r.0;` in `inline/tooltip_static_pointer_and_reborrow_identify_the_static`. The ordinary event inventory intentionally has no read there. [Eight more checks](before/mentions.json), together with the original fourteen, distinguish a mention of the reference from a mention of an unrelated place. All 22 agreed. With `let r = &*q;`, inserting `q.left = 1;` before either `let _ = r;` or `let _ = r.left;` gives E0506. It compiles if the later line only mentions `q.right`. Borrowing just `q.left` also allows a write to `q.right`.

## Which field was read

In the [four product controls](projections/products.rs), a tuple contains an optional and an unconditional copy of the same reference. The [independent replay](../../tools/shared_products.py) follows the operands and tuple indices separately on every path. It reconstructs the projected value of each holder. An [intermediate build](projections/earlier.json) called four borrows certain, using the other field's input. The [revised build](projections/after.json) agrees with all 21 observations, including all four conditional ones. Projecting the definite field still gives a definite result. These two builds are recorded separately from the comparison against the last committed page.

[The interval check](../../tools/shared_lines.py) pairs the before and after states at the same body, place, gap, source span, point and entrance. It checks the reason, claim and visible words. It starts from the raw shared reference operand and propagates dependence through assignments and calls, including two-phase receivers. A call's result can depend on its inputs without identifying the address it returns. The check finds a later use before replacement, asking rustc for its liveness facts if there is no read event. For each conditional restriction it also follows unmerged paths through opposite sides of the cited fork. Changing a definite holder to an optional one changes the answer even if both paths reach the same bit in the region solution.
