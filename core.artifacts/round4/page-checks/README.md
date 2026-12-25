# Reading the page against the compiler again

Both `each_rule_notices_its_damage` tests pass. The rules on unchanged pages still fail. No production file changed. Both readers saw exactly the same 4,706 main and 72 additional saved pages from 473144eb4.

| Suite | Pages | Findings before | Findings after | Changes tried before | Missed before | Changes tried after | Missed after |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Drawing | 4,706 | 51,578 | 51,983 | 4,859 | 110 | 5,847 | 0 |
| Routes | 4,706 | 5,543 | 23,899 | 147 | 10 | 940 | 0 |
| Drawing | 72 | 1,081 | 1,089 | 0 | 0 | 0 | 0 |
| Routes | 72 | 64 | 540 | 0 | 0 | 0 | 0 |

The names on a mark say how it looks. Reading them as objects with a MIR location left the reader with no events. It also lacked the points along each line. It now reads each cause, translates its body’s location and edge numbers and keeps the predecessors that can actually enter each gap. The record of compiler actions remains separate. The copy of the page that a test changes has no access to that record.

* All 36 former inputs and four more exercise the rules. The old reader missed all 108 erased dot texts, two lost polylines, six missing pieces and four lost exit ticks. The old displacement and deletion tests still run on the last polyline of any line. In 88 cases the old name no longer matches a test at the same index, since an interior stroke can have ink alone. The comparison checks every former index under the unrestricted test names. The two additional tests move or erase only real pointer paths.
* With the locations restored the route suite tried 902 changes, missing four of five ticks and seven of 77 filled triangles. A separate comparison of the promised drop with the exact dot or exit caught all eleven. It runs alongside the independent compiler checks. A claim alone cannot establish whether a value actually falls. Changing the stated event to an invented destruction now exercises its typed cause. The final 38 changes also show a partial value as whole where the compiler reader finds a part missing on at least one way and a whole on none. The former `Partly` cases remain eligible.
* New raw findings include 96 moves, 207 borrows and 8,892 event rows in the main set. These need checking. For example the first instruction in a function body need not be on the row of the parameter. The reader also reports silent interiors and fails to read some lines with several pairs of rails. The compiler event rule lost 398 main findings and gained 17 because it can now see a dot at the very instruction. Missing triangles lost 27 and gained 15 as the match to a specific drop became possible. All changes in both directions are saved, including the additional set.

[Rules and affected programs](rules.tsv) lists the full counts. [Totals](totals.json) includes each kind of damage. [Differences](changes.json.gz) keeps each program, mark and finding that appeared or disappeared and both sets of changed trial names and indices.

For the same comparison build the [archive reader](../../tools/router/build) on each version. In the old tree use the new suite selector without the `Positions` argument. Run `check.py BINARY PAGES DEST drawing` and `check.py BINARY PAGES DEST routes`, separately on the main and rare pages, with destinations `main-drawing`, `main-routes`, `rare-drawing` and `rare-routes` under each version. The command writes the evidence before it fails on any finding or missed damage. Run [compare_checks.py](../../tools/router/compare_checks.py) with the two version directories and the output directory.
