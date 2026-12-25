# Where two lines meet

The reader can now measure every line on the same 4,706 main and 72 additional pages made at 473144eb4. No drawing was changed for this comparison. The first column of numbers comes from 7dca1b9dc. Both versions still report problems.

| Sample and suite | Reports before | Reports after | Damage trials before | Damage trials after |
| --- | ---: | ---: | ---: | ---: |
| Main drawing | 51,983 | 51,765 | 5,847 | 7,112 |
| Main routes | 23,899 | 23,871 | 940 | 1,118 |
| Additional drawing | 1,089 | 1,088 | 0 | 0 |
| Additional routes | 540 | 539 | 0 | 0 |

* A hollow line is two rails. At each bend their separation is measured across each adjoining segment. A pair entering another line is a separate leg. On a waiting path, a change of pen can split one line into several successive strokes. Previously more than two polylines made a shape unreadable and two were always averaged. All 102 main and five additional unknown shapes and 22 main height reports disappeared. The main reader now sees 69 legs with no matching pointer path, 49 further state discrepancies, 42 new reports of forks without dots and 48 more impossible ways. [Each rule](rules.tsv) shows changes in both directions. [The individual changes](changes.json.gz) include the reports that disappeared.
* The first attempt stopped reading a damaged shape too early. It missed 99 state and 121 route changes. The reader now reports the shape fault and preserves the pen and location for other questions. Six more inputs exercise incoming legs and changes of pen. On 46 programs, the tests caught 137 lost rails, 137 widened strokes, eight wrong column numbers on incoming legs and four losses of dashes from the last pen. One early version missed a false triangle on `y` at L34 in `p4_arm_review`. The [compiler record](borrow-at-return.json) shows an ordinary closure return, borrowing a captured place and no drop. The end of a block without successors used to excuse the triangle even when the compiler did not mark the instruction as diverging. Four additional main reports follow from checking that distinction.
* [All the totals](totals.json) include individual damage counts. Both cargo tests of deliberate damage passed with zero misses. The sample of three per program and damage shifted 16 indices on `for_break_borrow_end` when an extra stroke became readable. [Every drawing site](every-drawing.json.gz) and [every route site](every-route.json.gz) on that program were also tested, 1,273 and 80 respectively, all caught including the 16 indices. The extra pass uses [damage_all.py](../../tools/router/damage_all.py) with the reader binary, saved page directory, compressed result, suite and program name. The same tool accepts all the standard inputs if no name is supplied.

For the complete replay follow [the page check comparison](../page-checks/README.md), using the two revisions of the page reader on the frozen panels. The full runs still fail on unchanged findings. In particular the deliberate silent strokes inside expressions are included in the raw text and pointer findings.
