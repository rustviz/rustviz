# 5 of 5 • Does the page tell the checked history?

**This is an opt-in check.** The existing plugin, its default output,
the library, hosts and previous test collection stay in place. A separate
change proposes making this lesson the product.

Run `cargo test --locked -p rustviz-plugin --lib steps::` and
`cargo test --locked -p rustviz-plugin --test steps`. From a crate containing
[receipts](5/receipts.rs), run `cargo rv-plugin --lesson page` for the
verified preview or `cargo rv-plugin --lesson checked` for its input.
[Part 4](4-page.md) has a local viewer. The [wire format](element-ids.md)
describes the fields.

The preview includes one decision per body, including omissions. Only
`drawn` means the function appears on the timeline. The [viewer](lesson.js)
uses text nodes for claims.

Each code line reads from left to right in file order. Within a token,
text can read right to left. This also applies to names with no link.
Direction marks between tokens belong to the whitespace. On a
[mixed-direction token](5/names.rs), the underline includes individual glyph extents because the logical end can
fall inside the word.

## Three claims to check

**1. Every drawn owner has a positive instruction comparison, and a refused owner has no marks.** The [gate](../src/steps/audit/mod.rs) walks the ordered compiler records again. Each inventory entry must preserve the owner, heading, decision, name, drawn flag and notice. A record needs both a history and its successful check. A member without that confirmation keeps its original decision with an Unchecked notice. Author omissions are silent. All other notices are grouped by reason in source order within each reason. The reader consumes one SVG group per confirmed member, even for `empty` in receipts. A missing or extra group fails.

**2. Every delivered sentence has the required subject, reason, position and source link, and every owed occurrence has a place.** The [reader](../src/steps/audit/contract.rs) starts at consumers. An argument, write, discard or return identifies its supplying event. A read's source and its destination both owe that transfer. A self-assignment owes one occurrence at the shared endpoint. For a replacement, the old drop and the receipt must appear together in that order. In receipts the refill from keep has no old value to drop, the self-assignment takes x before writing, and the write from y drops exactly the current String.

A non-Copy result passed directly on owes one forwarding claim, on its own sign unless an input read immediately precedes it on the same row. In [forward](5/forward.rs) the first example needs that sign after a new assignment and the second needs it before a self-move. In `take(with(s, num(1)))` the call to `num` separates the input from the result of `with`, even though `num(1)` has no mark. A discarded String owes a temporary column and a drop at the semicolon. A forwarded scalar result and an unused scalar call result are silent. An unkept scalar read still owes a copy on its source. A scalar literal can supply a write without an arrow. A non-unit literal returned by itself has an arrow to the caller. A leading minus dates a negative value and its [underline](5/names.rs) extends through the operand. Implicit unit, a unit literal, the unit left by an assignment and the result of a final call returning unit need no return arrow. A returned unit binding keeps its caller arrow. Scope closure accounts for every binding and every surviving drop.

The [marks check](../src/steps/audit/marks.rs) matches these ordered obligations, consuming whole changes on each dot. A second change there can only be a read of the same binding or its closure. [Order](4/order.rs) shows why a write needs its own height, even without an arrow. The two ends of a transfer must occupy the same track as its arrow. The [caption check](../src/steps/audit/captions.rs) compares each fact and text, both projections of the hover and the numbered evidence ranges. The [source check](../src/steps/audit/code.rs) reads back the gutter and visible code before matching the decorated spans to token offsets. For example, changing only the second of two equal claims in [tokens](4/tokens.rs) still changes a required occurrence.

**3. The drawing has space, and each verified path has the specified shape and ends.** The [placement](../src/steps/page/layout.rs) adds a fresh track for a conflict. The [reader](../src/steps/audit/tracks.rs) checks actual vertices, arrowheads, glyphs, column centers, hit regions and separation. It does not run the placement algorithm. The two instances in [shared](5/shared.rs), compiled through [modules](5/modules.rs), use the very same source rows for a copy and a move. The two timelines need separate space and links to the same spelling. In [nested](5/nested.rs), a free function inside a type's const argument has a timeline within the outer row range. Only the call whose path itself contains a block is outside.

The [construction argument](delivery-proof.md) explains why these obligations fit. The [negative tests](../src/steps/audit/tests.rs) change the delivered data before the real gate. Among other changes they replace a move by a copy in *both* representations of the caption. The compiler comparison alone cannot catch that error.

## What reaches a reader

The [gate](../src/steps/audit/mod.rs) runs before the opt-in page can
be serialized. An inconsistency here fails the command. The
[launcher](../src/steps/selection.rs) stages each candidate privately
and selects one after Cargo succeeds. The ordinary plugin still follows
its existing path.

These are arguments relative to the [pinned compiler and the agreed history](3-instructions.md). The checker shares the file mapping, the presentation vocabulary, the palette and fixed style rules. Separate tests pin [the actual sentences](../src/steps/words.rs) and [the colours of the arrows and drop triangles](page.rs) in all five themes. It verifies the serialized page. It cannot establish the correctness of those shared definitions, of a host's CSS, of fonts or of a browser's hit testing. It assumes ordinary compilation, representable coordinates and sufficient resources. Browser tests exercise the last part of the path separately.
