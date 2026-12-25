# Which paths moved?

The compiler records moves by path. A single written operand can have several move records. A direct comparison of the two places also fails when the field carries different inferred lifetimes. A check that accepts only identical operands misses both cases.

In [the array example](../../../rustviz-plugin/tests/slice_patterns_all_elems_1302.rs#L19-L24), L21 takes element 0 and L22 takes `tail @ ..`. The compiler makes two moves at the second instruction, one each for elements 1 and 2. There is no single path for that slice. The [individual reference checks](array.json) use a separate `ref` pattern for each position. Each key gives the line before which the use was inserted, then the element index. Empty diagnostics mean the compiler accepted it.

The [guarded stock update](guarded.json) showed a second difference. At `bb24[6]` the types of the first field of `Some` are `&'?57 mut i32` and `&'?46 mut i32`. The exact place comparison fails. Rustc's `rev_lookup.find` gives the very same path 102 as move 60. Both observations survive in the check data.

## Archive totals

| Archive | Bodies | Paths | Move outs excluding storage ends | Storage ends | Exact operand indices | Operands without an exact index |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Main](main.json) (4,706 pages) | 11,903 | 246,187 | 120,537 | 214,832 | 120,454 | 1,246 |
| [Extra](rare.json) (72 pages) | 245 | 2,634 | 1,256 | 1,855 | 1,256 | 10 |

Each of the 121,793 non-storage indices matched one operand occurrence. The check compares the multiplicity of every index within its own body. The original decoded exports matched on all 4,778 pages after removing the new field. The main group has 4 split operands accounting for 82 elements and 1 more move with a different inferred region. Together with the 120,454 direct matches they account for all 120,537 non-storage records. The other 1,241 operands without a direct index have no corresponding move out. The 72 additional programs have 10 such operands.

## Reading the archive

The added `checks.rustc[].move_data` is present only with compiler inspection enabled. Array positions retain rustc's indices.

* An entry in `paths` holds the parent index or null and the compiler place.
* An entry in `moves` holds the location, path index and a flag for `StorageDead`. Clearing storage also makes a move record, even without any user operand.
* An entry in `inits` holds a location or argument local, the path index and the kind of initialization. A successful call need not initialize its destination on an unwind edge.
* An optional `canonical` entry relates an event index and a move index when rustc maps a different place to that same path. It includes the type on the path. The original event still records the operand's type and every literally equal move.

The [comparison](../../tools/move_records.py) removes just this new field before requiring exact equality of the two complete decoded archives. It checks the original operand indices, the compiler lookup and each element of a split operand. It reports both direct operand matches and operands without direct matches. The latter include indirect reads for which rustc does not track a move out of an owned place. They remain visible in the counts.

Run `python3 -IB core.artifacts/tools/move_records.py BEFORE AFTER REPORT` on two `pages.py --checks` outputs for identical sources. These records establish what rustc extracted. Determining which transfers still reach a later use requires a separate comparison with the incoming paths and intervening assignments.
