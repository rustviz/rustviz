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
