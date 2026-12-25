# The repeated test of a loop

After the body runs, the graph repeats the condition to show how another pass can finish. Stopping at a new source line lost part of the test when the call and the pattern were on separate lines. Now the compiler's span of the loop head identifies its instructions, even when a call precedes a pattern in evaluation order and follows it in the file. The loop body has a different identity.

All 29 pairs with a known change in certainty now agree. `recheck.json.gz` records the individual comparisons. The [timeline of the split test](split.png) shows a return path to the combined scope end. If the pattern succeeded the temporary lost the string, and if it failed the temporary still owns the error. Only a hollow triangle covers both. With `ref` instead, both ways drop the temporary's contents and the triangle must be filled.

## Checks

- Drew 1,175 controls before and after. The same 47,271 compiler causes appear at dots. Six pages changed. They include the [two ways out of a chain](chain.png), now both attached to the closing brace chosen by rustc, and [a move within a test](cond.png), where the second evaluation now reaches the test's exit. The repository event check still reports the ten nested member discrepancies on `intact_drop_fields`. Both sets of counts are here.
- Drew 48 additional examples in four layouts each. No addition or loss among 4,464 dot causes. Of the 144 comparisons to the first layout, 104 differed before and none after. Both builds agreed with rustc on all 528 cleanup sites for the temporary. The number of temporary dots carrying those sites fell from 432 to 336. The number carrying a conditional drop rose from 80 to 96. The two builds differ on 128 of 192 pages.
- The plugin suite passed 234 tests, with three ignored. The page suite passed 51. The new test checks the loop head after a graph round trip and all three triangle decisions against the compiler for both `take` and `borrow`.

## Reproduce

With `old` and `new` naming the respective metadata driver binaries built at 12584f946 and here, use one Steve allocation for this script. The last command is expected to fail on the old layout. Each program is compiled for metadata only.

```sh
set -eu
tools=core.artifacts/tools
python3 -IB "$tools/loop_headers.py" make examples
python3 -IB "$tools/pages.py" before --checks --driver "$old" --suite examples
python3 -IB "$tools/pages.py" after --checks --driver "$new" --suite examples
python3 -IB "$tools/loop_headers.py" across before after compared.json
python3 -IB "$tools/loop_headers.py" after
python3 -IB "$tools/loop_headers.py" before
```
