# What the header names

Of 36,999 headers in 4,706 main inputs, 23 in 17 inputs give a restriction on moving through an overloaded dereference. Before this change, 18 of the 24 restrictions used stars as part of a name. Six already used words for unnamed temporaries. Two more used stars on the 76 extra inputs. All now follow the approved direct and transitive forms. No star was removed from a source program or from a column heading such as `pair | *pair`.

In `lengths` the receiver of `pair.1.len()` is reached through a reference, a `Ref` and an `Rc`. Moving out of either of the last two targets is restricted. Both count as transitive. The header gives that restriction once and keeps both compiler depths, 2 and 3, in its evidence. This is the one such main header. The sentence alone still cannot distinguish those targets. That wording question remains open with the maintainer. A direct and a transitive target still get separate sentences.

## What let it through

The word maker used the presence of a variable number to pick an expression with stars. The question should have been which approved name describes the target at this depth. The earlier check of overloaded calls followed receivers and counted depths but accepted those stars. Its wrong-depth, wrong-receiver, omitted and duplicated cases could all fail as expected while the original words were wrong. One test even required the stars. The tests now check the route depths, the exact evidence and the printed restriction, including the absence of raw stars.

The updated independent check follows each call through the compiler's hidden addresses. It also compares the depths in the explanation, claim and sentence, and checks the actual text. A new omission test on `grouped_operators` exposed another gap in the check. A comment between a star and the receiver could hide an explicit operator. It now skips nested comments there.

## Checks

Run `target_depths.py` and `overload_headers.py` on the checked pages from `pages.py`. Use `overload_plants.py PAGES CHANGES` on the affected subset and `header_lengths.py` for the existing length limit. The `prior-` files are from the preceding build, 92a5e9c6a. The examples are `deref.rs` and `overloaded.rs` here.

| Inputs | Depths accounted for | Changed headers | Changed pages | Planted errors caught | Headers over 45 words before and after |
|---|---:|---:|---:|---:|---:|
| Main | 24 of 24 | 17 | 12 | 116 | 173 → 174 |
| Extra | 2 of 2 | 2 | 2 | 10 | 2 → 2 |
| Examples | 21 of 21 | 20 | 2 | 105 | 3 → 4 |

The increases in long headers are real. On main the number of pages with a long header rose from 144 to 145. The 168 long headers involving indexing and an immutable reference remain. No other marks changed. The new tests also catch using a literal star in the text and dropping one of two depths from the shared rule. `deref_probes.py` ran 284 compiler trials with 96 expected refusals and no disagreement. The three library test sets passed 56, 326 and 20 active tests, with three ignored. The two sets of pictures and `views` show the pointer locations and the words on seven pages.
