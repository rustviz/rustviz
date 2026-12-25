# A drop behind two enum tests

All 4,510 accepted programs from the four combinations generators drew. The other 14 gave the same errors from rustc on its own. [The drawing results](drawings.json) include every rejection. This used edition 2024 and metadata only. The inputs were the combinations session’s four generators, with the generator limit raised to 10,000 extra rows to produce its full first set. Its coverage counts remain in its own report.

In `Some(Some((x, _)))` moving `x` leaves its sibling to be dropped only on the way through both `Some` variants. A later assignment can drop it before the scope ends. RustViz used to look for the outermost variant alone. If its lookup failed, either the scope end or the assignment could stop the page.

The checker now follows the discriminant at each enclosing place in MIR. A write or an exclusive borrow of an enclosing value forgets the earlier test. A new test of the place can establish a new result. The checker supplies the consequence for the whole or the surviving part, with the choice required for a conditional drop. The drawing gets that result directly. A missing proof is reported with the compiler point, incoming jump and place.

[Fourteen small functions](../../../rustviz-plugin/tests/rare/nested_drop_choices.rs) exercise both exits, a named field, different enum types inside one another, an exclusive loan before a pattern and explicit discriminants. [The independent replay](../../tools/nested.py) reads rustc’s discriminant and the switch that consumes it, and follows the successors to the actual destructor. In [27 tests](nested.json) the selected tag can differ from its index. The checks include `Code::B` with index 1 and discriminant 66.

| Drop of the surviving part | Always | Conditional |
|---|---:|---:|
| At scope end | 2 | 8 |
| On replacement | 3 | 1 |

The focused suite drew 333 of 333. All 204 active unit tests passed. Three helper tests were ignored. An earlier build missed the conditional payload drop on an early `?` return. That test stays in force. The owner can be certain to drop while the drop of its payload depends on the variant.

## Comparing the main pages

The main set of 4,706 programs drew. The check that compares changed pages with the build before the scope fix [flagged three changes in the evidence](comparison.json). The flags stay in the record. They concern five payloads in `iflet_tuple_pattern`, `tuple_scrutinee_drops` and `tuple_scrutinee_exit_drops`. In each, the temporary is a tuple and the discriminant is on a field. A path that fails the first pattern can skip testing the second field entirely. Both tags can arrive. The tuple itself is still dropped for certain.

The [full comparison](../../tools/nested_delta.py) uses the build with only the scope change as its starting point. It compares the compiler records, drawing, every mark and the explanations even when the picture is identical. [The changes](nested-delta.json) include the raw drop instructions and the possible variants at each changed cleanup.

Across all pages we found 21 changed drop records in 16 programs. There was no change in visible content. Fourteen records had the tuple-field explanation. The first comparison rejects the seven other records and the different branch evidence on one of them. [The additional check](../../tools/nested_review.py) keeps the rejections and [accounts for each](nested-review.json).

- Five now list both variants on a drop whose flag was already uncertain.
- One now distinguishes the tested payload after a mutable borrow from the unconditional owner.
- One uses the actual discriminator for a remaining field. The old choice had one imaginary successor. The new switch has two real ones. The selected target and the other target are checked against the independent dump. One reason in the paths and two copies at a mark have this difference.

## Restored follow-up programs

The other session restored a further generator. Its 131 files include 35 distinct programs on the accompanying list of earlier failures. All 35 drew. Of the full set, 130 drew. On the one other file, `move_in_while_false`, standalone rustc agreed with the renderer on E0382 at the moved `x`. The [receipts](followups.json) include each source digest. [The check](../../tools/followups.py) verifies that every file was included, reads the new drawings, then asks the pinned compiler for metadata on any refusal. The earlier coverage table belongs to the generator's author.
