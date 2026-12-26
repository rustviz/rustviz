# Which value is indexed

The [nine changed headers](main/mark-pairs.json) are all on the receiver of a real subscript. They include [a map](view-1.png) and the case where the [same wrapper](view-2.png) supports both dereference and indexing. The selected `Index` or `IndexMut` method supplies a reference. The receiver and the Copy and Sized properties of its target decide the restriction. A range taking a slice of a byte vector still leaves its individual bytes copyable.

## Why checking a type name missed these

The type rule for arrays, slices and the standard vector does not see a user implementation, an indexed map or a collection reached by automatic dereference. The earlier independent comparison also only expected the rule for those three type families. Now [header_targets.py](../../tools/header_targets.py) additionally follows every overloaded indexing result through the first MIR operand. Of 36,951 main headers, [264](main/before.json) received a non-Copy element that way and nine had no corresponding rule. The extra 73 programs had [no omissions](extra/before.json). The three [controls](controls) had [11](examples/before.json).

[The outside check](m4-before.jsonl) reported 22 omissions in 19 programs. [Comparing each projected receiver](../../tools/index_places.py) gives [16 already present, six missed and three further omissions](disputes.json). For `self.data[row]` the checker looked at `self`. The rule was on `self.data`. Matching only a local also loses a subscript reached through a hidden pointer. The first 16 cases are on 14 pages. Run `index_places.py` with the before directory from `overload_headers.py`, `m4-before.jsonl` and the desired output file.

## What rustc and the drawings say

[112 compiler trials](index-probes.json) gave 74 acceptances and 38 expected refusals. [index_probes.py](../../tools/index_probes.py) takes the before page directory, `disputes.json` and a destination directory. It inserts a borrow and a by-value use at each of the 26 disputed source rows, then tries Copy and non-Copy types through indexed collections.

The [outside rerun](m4-after.jsonl) went from 22 to 16 missing rules and **zero to two claims of a false rule**. Both new reports are check errors. Rustc accepts `&q[1]` on `&mut Other` and `&names[0]` on `Names`. It rejects taking either by value with E0507. The former has an Index implementation returning `Pair`, which the check does not establish as non-Copy. The latter goes through an unnamed reference to a vector. All 16 residual omissions are the field cases above. This run also retains the separate 41 static and one const reports.

The [main comparison](main/header-targets.json) now accounts for 1,794 index rules. [All 365,743 main sentences](main/hover-links.json) have their links. 4,705 main pages and one existing macro notice, [73 extra](extra/mark-pairs.json) and [three controls](examples/mark-pairs.json) were drawn. The [tests](test.log) passed, 379 active and three ignored.

The initial mutation run exposed a gap in the check itself. It missed deleting a rule about moving a field through its parent. Those rules were outside the question about an element. I added a separate check of the delivery of every typed declaration, including the parent's rule. This checks that the existing declaration is preserved. The source decision still requires its own proof. The rerun rejected [264 mutations](plant.log) on the controls, including the 28 on parent rules.
