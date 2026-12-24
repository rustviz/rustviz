# The timeout on a nested pattern

**13,930 of 13,934 valid programs drawn.** [Full results](44b.md) and [the previous run](42d.md) use the same pinned release toolchain and input set. The [complete table](44b-draw.tsv.gz) has 26,009 different paths. The only status change was `ui/drop/or-pattern-drop-order.rs`. It had twice exceeded the time limit. It now took 3.99 seconds in the full run, 2.44 seconds on its own. Neither run changes the timeout.

All four size refusals and ten failures in rustc itself [recurred on the second pass](44b-confirm.tsv.gz). The latter runs the unsuccessful inputs and exits with a nonzero status. The other 12,065 rejected programs are outside the 13,934. The no-crash script also lists constructs absent from drawn pages. Its count of pages with no caption, warning or note is 3,327.

[Comparison by operand](../../round4/group-arrows/pattern.json) gives 2,119 causes in both versions. The 20 groups of repeated transfers keep all 2,056 of their causes. The page has 83 directed marks. The compiler produces separate instructions for each successful combination of alternatives. They have the same written origin, source and destination, but different instruction IDs. [Every grouped ID](../../round4/group-arrows/pattern.json.gz) remains available.
