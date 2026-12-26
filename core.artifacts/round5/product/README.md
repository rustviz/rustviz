# One instruction can still drop several values

Moving a key without a destructor can leave an intact String behind.
When either key can move, the tuple is incomplete on both branches.
Its String still has to be dropped. Compare [the old dot](base/show-0.png)
with [the new one](c/show-0.png). In [the borrowed pair](c/show-1.png),
`t` stays borrowed up to the drop of `pair.2`. The [end](c/show-2.png)
accounts for both holders.

## What was missed

The occurrence builder asked whether the operand of a MIR drop was intact.
The written scope sentence needs the answer for each value destroyed by
that instruction. Rustc can keep whole-product glue if the only hole is
in a field that needs no drop. In that case the field that needs a drop
might never occur in any expression. Even an all-path answer for the
operand then answers the wrong question. The reverse drawing check asked
for an explanation of the right instruction, so a conditional sentence
about the owner could pass. Damaging an existing explanation could not
expose a missing field. Replaying conditional claims also started too
late when the builder concluded that nothing was dropped.

Before the change, 248 of 14,205 active main cleanup occurrences had
partial inputs among 29,721 total. Of these, 221 were allocation
destructors. Five had product fields. Two had holes in fields without
glue, `u.m` and `v.n` in `manually_drop_maybe_moved_1147`. The other
three had a missing field with glue on a checked edge, as in
[the preceding comparison](../checked-ownership/README.md). On the 76 extra
pages there were 14 partial inputs out of 294 active, none of these
products. The four examples had 29 of 40, including 23 products. See
`before-survey.json`. The survey used the build before two changes in
arrow layout. The direct comparisons use the build after both.

The checker now records the MIR operand once per occurrence and names
the values separately. It obtains the droppable siblings from the
compiler's type after a move without glue. It asks the existing move
analysis about each field, including when a new assignment drops the
old one. A field can have a column, be named on the parent's dot, or
be an unnamed part of a temporary.

The first revision, a, made six wrong duration promises. The release
was on a drop of the binding in MIR. The sentence named the binding,
even if the corresponding destruction was a field. The reader found
one of these, up from zero. The new check found six of seven. The
checker now follows the loan and its necessary origin into the same
surviving field across entrances. In b, four promises went missing
when the holder had no column. In c the drawing uses the parent's
visible drop for fields that share its dot. All seven agree, as do 183
main and three extra. These checks establish a match with a subject on
the releasing instruction. The two-lender regression also checks which
field holds which loan.

## What I checked

* `tools/product_probes.py` compiled 1,060 copies with an extra use on
  either arm, after the join, after replacement or at a scope boundary.
  Rustc accepted 604, reported E0382 on 432 and E0499 on 24. The first
  attempts are in `first-uses.json.gz`. I changed the tests to use
  `ManuallyDrop::into_inner` and equal reference lifetimes. I also
  corrected the predictions on 12 cases where taking or replacing only
  the holder field still keeps the original loan live. Replacing the
  whole product or leaving scope lets the lender be used again.
* `tools/product_drops.py` starts from 13,766 normal main drops, 288
  extra and 41 in the examples. For each matching product it expands
  the compiler's list of parts and replays move and initialization
  paths on the checked graph. It requires a claim for every survivor.
  Both main and all 23 example products failed before and passed after.
  On the 34 example fields it rejected 170 trials deleting a field,
  changing the instruction, substituting the owner, changing frequency
  or reversing the presence of the claim. Use `--baseline` only to
  collect failures without stopping.
* `tools/drop_census.py` still matches the exact physical operand and
  block. It additionally verifies the connection to the compiler's
  field and to the printed caption, including `FieldEnd` when the
  field has its own column. `necessary_drops.py` looks up the same
  physical operand. Both keep the old path for unsplit drops.
* The examples went from 58 to 69 logical occurrences. The number of
  physical normal drops stayed at 41. Explained drops went from 20
  to 35. Six still lack explanations in `pieces` and `variant`.
  These involve boxes, enum variants and arrays. Of 1,127 marks, 33
  dots changed, 29 with new words and 23 with different drop symbols.
  The earlier check of compulsory partial or mixed inputs now replays
  zero conditional claims here, down from eight with five errors.
  The field comparison above covers the 34 obligations directly.
* Two main dots changed out of 582,151. See [line 89](c/read-0.png)
  and [line 96](c/read-1.png). No extra mark changed out of 9,602.
  The main reverse count stayed at 12,989 explained. Compulsory
  instructions ending in a conditional statement went from 66 to 64.
  The preceding conditional replay sample went from 67 to 65. Nine
  whole fields without their own reported drop remain in that survey.
  The reader still has 142 main and 12 extra findings. It found none
  in the final four examples or the separate new regression program.
* All 411 active library tests passed, three ignored and one repeated
  separately. The new file `rare/partial_product_glue.rs` is in
  `focus` here. Its eight normal drops all have explanations. Six
  instructions account for eight surviving fields and the duration
  check covers four loans. The mark comparison uses the same set of
  76 extra programs on both sides.
