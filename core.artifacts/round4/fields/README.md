# What reached each place

The [agreed list](../../../../rustviz-plugin/words/wordings.md) now has 24 kinds and 93 forms. A Copy argument is copied into the parameter. The caller passes a mutable reference because the function does not know whether its caller moved or reborrowed it. Other non-Copy arguments move. A value owns what needs dropping and holds the rest. A written borrow names the lender. A call result can have several lenders under the one signature. The closure forms are in the list. The hover on the closure border is a separate change.

## A shared field store

A small [example](../../../../rustviz-plugin/tests/rare/receipts_on_each_way.rs) made the first version say `right moves a String into row.name.` on the arrow out of `left`. Both calls write the same scratch place on separate ways. A single entry for the last supplier made one explanation overwrite the other. The route table now preserves the supplying instructions separately. Each arrow takes the explanation from its own call. The field's upper dot has both facts. An equivalent test uses a named value on one arm and a call on the other.

The same distinction matters after a join. With a string literal on one way and `x.as_str()` on the other, the two assignments are about different expressions. The line after they meet says that the field holds an immutable reference. It cannot name `x` as its lender on both ways. A test for a reference supplied by the caller caught the same mistake on the outside strand. With one call to `longest` that ties both arguments to the result, the dot, arrow and both strokes describe the same two lenders. For a shared reborrow for which rustc made no entry in the borrow set, the checker requires the same definition of the actual call operand on all incoming ways.

[78 compiler checks](receipt-probes.json) test the lifetime signatures and the two ways into a field. Rustc rejected 27 inserted uses, all as predicted. Even a function returning a literal in its body can tie both arguments to the returned lifetime at its call site. Changing the signature to require only the first keeps the second available for a mutable call.

## What left a field

In `let n = p.name`, the move itself explains the arrival at `n`. The field dot at the bottom says `p goes out of scope. p.name moved on L8, so it owns nothing to drop.` The owner and the Copy part each say simply `p goes out of scope.` No move of the whole person took place.

[72 more checks](part-probes.json) asked rustc about a whole owner, a selected part, a sibling or the tag after taking an enum payload. Rustc refused 35 uses with E0382. The primary diagnostic identifies a partial move separately from a whole move. All 72 checks matched, including the controls without an extra use. Both [parts](../../tools/part_probes.py) and [receipts](../../tools/receipt_probes.py) use `rustc --crate-type=lib --emit=metadata`.

## Tests

Build 65l passed all 214 active plugin tests, with three ignored, plus 33 page tests and 15 wording tests. All 837 focused inputs drew. The SVG escaping test now expects `a moves into b.` as agreed in note 111. It still checks the element, the wording, the ID and the absence of the old label.
