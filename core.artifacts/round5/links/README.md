# From one browser item to all its reasons

The optional inspection data now spans the gap between the cause of an action and its printed location. No inspection data appears on ordinary pages. The [main comparison](main/mark-pairs.json) and [extra comparison](extra/mark-pairs.json) against 6c2c98a93 kept both SVGs, claims, compiler records, heights and 581,927 + 9,055 marks identical. The [366 passing tests](test.log) include a new case of a joined line with evidence in two bodies and an omitted cause. Three tests remain ignored.

Use `pages.py --checks`. In order to follow `data-rv-details.items[b]` on a mark with `data-rv-id` equal to `id`, look up `i` via `checks.marks.elements`. Then follow

1. `checks.bullets[str(i)][b]` to the contributing indices `n` in `claims[id]`. The browser gets one item for the statement and its immediate consequence. A consequence can have other prerequisites in earlier items.
2. `checks.steps[str(i)][n]` gives all the pairs `[p,k]`. For each of them, read `[body,part]` at `checks.marks.list[i].reason.parts[p]`, then `part.causes[k]`. This gives the actual body, point, transfer or operation key and the recorded way, jump and piece. Two contributions need not be from the same body.
3. Use the corresponding body in `checks.rustc` and `checks.witnesses` to inspect that point. An issue of a loan, its activation and an edge on which it ends can have different positions even on one row. A call and the store of the result can as well.

The two kinds of function sign have a narrower role. They show the names of the written tokens. Their transfers supply the steps and their token records supply the items. They have no bullets of assertions.

## What the check establishes

Run [hover_links.py](../../tools/hover_links.py) on a complete directory. It reads the XML, checks that the items partition each caption in order, checks its plain text with the introductions restored, and accounts for every number on each item from that item's inputs, using UTF-16 positions in the actual program. For a sign it checks all names and tokens in order. The earlier source comparison checked the set of ranges across a mark and could miss a permutation within it.

| Set | Triggers | Signs | Other items | Sentences in them | Joined conclusions | Linked inputs | Errors |
|---|---:|---:|---:|---:|---:|---:|---:|
| [Main](main/hover-links.json) | 326,010 | 40,086 | 340,946 | 358,769 | 17,823 | 488,385 | 0 |
| [Extra](extra/hover-links.json) | 5,252 | 503 | 5,700 | 6,046 | 346 | 7,767 | 0 |

Removing and then duplicating the first group in each of 285,924 + 4,749 captions failed the partition check every time. So did 43,041 + 762 rotations of several groups. Substituting the next piece number in 28,578 + 654 items with a choice of pieces always failed the range check.

The check can still pass if the same false text appears in both attributes, the reason itself is wrong or no mark was supplied for a required action. An independent matching to compiler facts still has to test all of those. In particular a guard's loan can be perfectly linked without introducing the name the guard uses. The earlier order change also increased the number of repeated adjacent statements. See the next comparison for these cases.
