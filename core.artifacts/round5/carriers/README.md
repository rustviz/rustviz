# Which loans does the value here require?

The two screenshots show the same variable and the same candidate lenders. In [the conditional version](changed/choice-0.png) one arm supplies `DATA` and the other supplies `fallback`. The [old line](original/choice-0.png) said both. In [the call version](changed/choice-1.png) the call couples both inputs to its result. Both names stay on that line.

## What admitted the claim

`Table::lenders` used `State.carries` as a list of simultaneous lenders for a container. A reachable loan need only get there on one path. Worse, `resource` reduced a selected entrance to the instruction after the merge. The relevant question is whether each named input reaches this storage on every way represented by this interval.

`History` already tracked required shared inputs. It now intersects the required origins of values, including aggregates, written arguments and copies. This is a separate question from which loans are live or where a reference points. A lender can be certain for a pair while changing fields across a branch. Updating one field invalidates that proof for the pair. It need not end a lifetime on a whole call result. The tests exercise both directions, a pointer reached through a field and an earlier pass of a loop that may never have run. For `ref_last_line` the earlier expectation put the input into `last` even on entry from `let mut last = None`. The new assertion checks both the per-interval fact and the complete sentence where the lender list would be false.

## What missed it

Accounting for each event, checking the legality of a borrow and challenging a move at the join can all pass. A move at the join is rejected even if only one way borrows the value. The [60 compiler trials](carrier-probes.json) include both branch-local moves, the same moves at the join, reads and moves after the last use. Rustc rejected 23 moves and accepted 37 controls. The [27 drawing checks](carrier-controls.json) compare the holder, every lender, the typed claim and the actual hover. Each caught a wrong holder and an extra lender. A subsequent [separate test](independent.rs) found the corresponding mistake for reference results, below.

## All uses on the combined branch

The [before](original/main/inputs.json) and [after](changed/main/inputs.json) walks start from every line or bracket that names lenders. They rebuild ordinary and borrow-checker predecessor paths independently from rustc records. Each distinct state retains its own route. The counts below concern lender and interval pairs. One mark can cover several intervals, each with several names.

| Main set of 4,706 | Before | After |
|---|---:|---:|
| Programs with such a line or bracket | 890 | 837 |
| Marks | 2,831 | 2,562 |
| Interval causes | 4,165 | 3,762 |
| Reference causes | 1,034 | 1,034 |
| Container causes | 3,131 | 2,728 |
| Input found along every route | 4,765 | 4,695 |
| Input present on some routes only | 593 | 0 |
| Input could not be traced | 30 | 10 |

The [mark comparison](changed/main/mark-pairs.json) pairs the same sources and compiler inputs. Exactly 120 timeline panels changed. Only lines changed, including coalescing adjacent intervals that now give the same answer. There were 113 paired changes, 343 removals and 164 additions. On the 73 extra examples [one line changed](changed/extra/mark-pairs.json), with opposite incoming paths. Of the eight controls 50 opposite paths became zero. In Chromium [1,638 triggers](original/examples.browser.json) became [1,608](changed/examples.browser.json) with no reported issues. All [358 active library tests](tests.log) passed. Three remain ignored.

There is a cost. The count of inputs with routes on every path fell by 70. Some true names are omitted where the complete list cannot be proved. The simpler [direct operand replay](changed/main/carrier-paths.json) found opposite paths on 377 of the 403 changed intervals and lacked a route on 26. The expanded walk additionally follows writes through references and possible dependencies at calls. A route is necessary evidence for a name. A route alone cannot prove a returned address or the callee's implementation.

All ten remaining untraced cases are five line and bracket pairs. A shared cell or a store through an iterator result obscured the route. In [48 more trials](lifetimes.json) the only later use was a read of the holder. In all 24 pairs rustc rejected the proposed move or mutable borrow before that read and accepted it after. This includes all five, the repeat array and constructor-call field controls, and examples where the wording became less specific.

## Repeating the checks

Run [pages.py](../../tools/pages.py) with `--checks` on each version, with the same sources. Run [mark_pairs.py](../../tools/mark_pairs.py) with old, new, new as its three directories. On the new directory run [carrier_paths.py](../../tools/carrier_paths.py). Run [carrier_census.py](../../tools/carrier_census.py) with input and output directories and `--inputs` on each version. The latter uses [carrier_inputs.py](../../tools/carrier_inputs.py). The checks exit nonzero for unresolved cases and keep both paths in the compressed records. [carrier_probes.py](../../tools/carrier_probes.py) takes the controls directory and an output directory. [carrier_lifetimes.py](../../tools/carrier_lifetimes.py) takes rustviz-plugin/tests and an output directory. Both use the pinned compiler, write metadata and never run the programs. [carrier_controls.py](../../tools/carrier_controls.py) takes the eight drawn controls.

## A second case

In [independent.rs](independent.rs) both loans can be kept live elsewhere while only one is passed to `id` or `unwrap`. [Four marks, six interval causes](inputs.json) still report both at this stage. The reference code checks one producing call and globally certain loans. This example separates those facts from the actual inputs to that call.
