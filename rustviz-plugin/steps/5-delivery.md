# 5 of 5 • Does the page tell the checked history?

Run `cargo test --locked -p rustviz-plugin --lib` and `cargo test --locked -p rustviz-plugin --test steps`. From a crate containing [receipts](5/receipts.rs), run `cargo rv-plugin` for the page, or `cargo rv-plugin --lesson checked` for the input to the drawing. [Part 4](4-page.md) has a local viewer. The [wire format](../docs/element-ids.md) describes the fields.

**Scope changed.** The earlier implementation attempted borrow lifetimes, branches, loops, projections, destructuring, closures and other Rust features. The new one shows [straight-line moves and copies](1-membership.md) and [shared borrows](10-shared.md). The wider tooltip, geometry and loan assertions depended on that old implementation and its `RV3_FACTS` schema. This change retires that schema and those claims. The Rust inputs remain in the test collection. Unsupported neighbors must be accounted for, including when none of the functions can be drawn.

The [integration suites](../tests/README.md) still compile the original
Rust inputs, including the Book, issue pairs, inline examples and
variants. They check both panels and all notices. Linux CI also compiles
a shared use and a mutable use separately at each offered break. References get a further use by value. [Issue
1620](../tests/rv3_issues/1620_same_var_assign_oneline.rs) pins the visual
order of three receipts, two replacements and the closing drop. The
earlier issue assertions remain as evidence on disk. A notice for a
borrow or branch gives no evidence about how to draw one.

## Reading a page

The [library](../../rustviz-lib/src/lib.rs) requires the inventory even when it is empty. `notes()` gives the ordered plain-text messages for the reader. `inventory()` gives one decision per body, including omissions. A successful compiler comparison is required as well as membership. Only `drawn` means the function appears on the timeline.

`rustviz html`, mdBook and the playground include these messages. `rustviz svg` sends them to stderr, or in a JSON array on stdout with `--notes-json`. The playground includes the messages in both caches. The CLI and preprocessor embed the [same browser code](../../rustviz-lib/src/helpers.js) for inline and object panels. It displays claim text with DOM text nodes and measures each underline in the matching source panel. The playground ships a checked copy.

Each code line reads from left to right in file order. Within a token,
text can read right to left. This also applies to names with no link.
Direction marks between tokens belong to the whitespace. On a
[mixed-direction token](5/names.rs), the underline also covers the
individual glyph extents because its logical end can fall inside the word.
A multiline link skips indentation on each continuation row. The writer
skips a leading whitespace token. The reader takes the first byte of
any other token on that row. These positions agree by the partition
into tokens, including when a literal spans several rows. A row of
indentation alone needs no underline.

The panel audit stops at SVG serialization. Font metrics, host CSS, browser event handling and the visibility of annotations under scrolling remain browser responsibilities.

Apply the [author projection](15-excerpts.md) and [page limits](15-checks.md) before counting the owed marks. Use [S and R](source-and-arrival.md) at the host boundaries.

## Three claims to check

**1. Every drawn owner has a positive instruction comparison, and a refused owner has no marks.** The [gate](../src/steps/audit/mod.rs) walks the ordered compiler records again. Each inventory entry must preserve the owner, heading, decision, name, drawn flag and notice. A record needs both a history and its successful check. A member without that confirmation keeps its original decision with an Unchecked notice. Author omissions are silent. All other notices are grouped by reason in source order within each reason. The reader consumes one SVG group per confirmed member, even for `empty` in receipts. A missing or extra group fails.

**2. Every delivered sentence has the required subject, reason, position and source link, and every owed occurrence has a place.** The [reader](../src/steps/audit/contract.rs) starts at consumers. An argument, write, discard, return or [calculation](9-operators.md) identifies its supplying event when it has one. A read consumed by a calculation owes no mark. For a transfer, the source and destination both owe that transfer. A self-assignment owes one occurrence at the shared endpoint. For a replacement, the old drop and the receipt must appear together in that order. In receipts the refill from keep has no old value to drop, the self-assignment takes x before writing, and the write from y drops exactly the current String.

A whole result, even if Copy, passed directly on owes one forwarding claim, on its own sign unless an input read immediately precedes it on the same row with no intervening [scope close](8-scopes.md). In [forward](5/forward.rs) the first example needs that sign after a new assignment and the second needs it before a self-move. In `take(with(s, num(1)))` the call to `num` separates the input from the result of `with`, even though `num(1)` has no mark. A discarded String owes a temporary column and a drop at the semicolon. A forwarded scalar result and an unused scalar call result are silent. An unkept scalar read still owes a copy on its source. A scalar literal can supply a write without an arrow. A non-unit literal returned by itself has an arrow to the caller. A leading minus dates a negative value and its [underline](5/names.rs) extends through the operand. Implicit unit, a unit literal, the unit left by an assignment and the result of a final call returning unit need no return arrow. A returned unit binding keeps its caller arrow. Scope closure accounts for every binding and every surviving drop.

The [marks check](../src/steps/audit/marks.rs) matches these ordered obligations, consuming whole changes on each dot. A second change there can only be a read of the same binding or its closure. [Order](4/order.rs) shows why a write needs its own height, even without an arrow. The two ends of a transfer must occupy the same track as its arrow. The [caption check](../src/steps/audit/captions.rs) compares each fact and text, both projections of the hover and the numbered evidence ranges. The [source check](../src/steps/audit/code.rs) reads back the gutter and visible code before matching the decorated spans to token offsets. For example, changing only the second of two equal claims in [tokens](4/tokens.rs) still changes a required occurrence.

**3. The drawing has space, and each verified path has the specified shape and ends.** The [placement](../src/steps/page/layout.rs) adds a fresh track for a conflict. The [reader](../src/steps/audit/tracks.rs) checks actual vertices, arrowheads, glyphs, column centers, hit regions and separation. It does not run the placement algorithm. In [shared](5/shared.rs), loaded twice through [modules](5/modules.rs), an insertion could affect both instances at once. [S](source-and-arrival.md) withholds both drawings. In [nested](5/nested.rs), a free function inside a type's const argument has a timeline within the outer row range. Only the call whose path itself contains a block is outside.

The [construction argument](delivery-proof.md) explains why these obligations fit. The [negative tests](../src/steps/audit/tests.rs) change the delivered data before the real gate. Among other changes they replace a move by a copy in *both* representations of the caption. The compiler comparison alone cannot catch that error.

## What reaches a reader

Only the verified result can be serialized as a page. On an [internal failure in one drawing](19-errors.md), start a new page without that drawing and check it in full. A failure of the page as a whole still fails the command. The [launcher](../src/steps/selection.rs) stages each candidate privately and selects one after Cargo succeeds. `--write-to-cwd` takes those same SVG strings and reports notices on standard error. There is one drawing implementation.

These are arguments relative to the [pinned compiler and the agreed history](3-instructions.md). The checker shares the file mapping, the presentation vocabulary, the palette and fixed style rules. Separate tests pin [the actual sentences](../src/steps/words.rs) and [the colours of the arrows and drop triangles](page.rs) in all five themes. It verifies the serialized page. It cannot establish the correctness of those shared definitions, of a host's CSS, of fonts or of a browser's hit testing. It assumes ordinary compilation, representable coordinates and sufficient resources. Browser tests exercise the last part of the path separately.
