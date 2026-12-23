# Handover: the drawing (j5967/j6828)

**State:** branch `j5967-graph-lines`, hash and last round in "Next" below; nothing half finished. Based on 20b146af. Orders: `inbox/coord-*.md` of j5967-g1, newest coord-unseen-3 (done). Diary: PROGRESS.md of j6828-g1.

## How it works
rustc's MIR and borrow facts → a plain graph per function → lines, dots, arrows → SVG, and the same marks for the texts.

`rustviz-plugin/src/facts/graph_lines/`
- `collect.rs`: the graph (a node per instruction, with its row), every column's state on each edge, and its marks (init, move, borrow, drop …). `gathered`: a `let` whose branches rustc collects in a temporary.
- `rows.rs` (and `facts/rows/points.rs`): the row of each node; unrolls jumps and loop ends. Every edge goes down.
- `states.rs`: what a place holds on an edge. `barred.rs`: rustc would refuse a use. `../left.rs`: what of a value is left, way by way; what a drop finds.
- `lines.rs`: the rules. `share`/`join`/`whole_region` merge ways that agree, `Events::exclude` keeps apart what excludes each other, `place` gives lanes, `falls` the triangle. Knows no rustc.
- `through.rs`: where a moved, copied or lent value arrives, also through temporaries. `carried.rs`: which places a loan's reference goes into. `ends.rs`: where a loan ends and who had it last.
- `arrows.rs`: the one list of arrows, from the three above. `marks.rs`: lines and dots as `facts::marks::Mark`, which the texts read. `strokes.rs`: brushes. `svg.rs`: a small picture for debugging.

`rustviz-plugin/src/svg_generator/svg_frontend/`
- `single/graph_page.rs` puts lines and dots on the page, `single/listed.rs` the arrows, `arrow_layout.rs` finds their routes, `timeline_panel.rs` paints them and places the ƒ (`place_signs`, `lay_gutter`), `rv_attrs.rs` writes the `data-rv-*`.

`rustviz-lib/tests/page/`: rules that compare every page with rustc's own facts (`events.rs`, `values.rs`, `ways.rs`, `arrows.rs`, `shape.rs`, `texts.rs`), `damage.rs` (each rule must notice its damage), `known.tsv` (known flaws, each with its cause; a new one or a gone one fails the test).

## Decisions, and why
- No rule asks which Rust construct is written: each such rule needed a second one for the next construct.
- Triangle: filled = dropped on every way that comes to the dot, hollow = on some, none = on none; none on the way into a panic, none for a freed empty Box. The text reads the dot's own answer (`Mark::falls`): it had asked by row, and a `continue` ends its scopes on the row of the brace.
- Two dots share a lane only if a way leads from the upper to the lower one: else it reads "first this, then that". A dot with a tick on a line that goes on is no flaw (ruling): the tick is the exit's own spur.
- One lending is one arrow, from the last dot whose reference went on; a loan goes to who can hold it by type, if several can by lifetime.
- No arrow: back where the lender's own line has ended, at a loop's end from element to list, from the end of a range, for a loan nobody keeps. ↱ once per row; a closure's result isn't shown there.
- A field has a dot at the closing brace only if something of it is dropped (coordinator, 12-23).
- References end at their last use; double line with short dashes = not usable, long dashes = waits; a moved-out field = thin line; `*x += 1` marks x not owner; `static` keeps its column.
- Changes to the fields of `Mark` are announced in PROGRESS.md first; the texts (j5923, j6421) are made from them.

## Next, in order
1. Read `inbox/` of j5967-g1 for anything newer than coord-unseen-3 and round `@@HASH@@`.
2. Known flaws (`known.tsv`, 201 findings; causes in its last column), largest first: `arrow-over-sign` 34 and `sign-covered` 16 (a row that grows when there is no free place: `arrow_layout::lay`, `extra`), `move-unsaid` 18 into a variable (`through.rs`), `arrow-along-line` 25, `way-broken` 11 (two jumps that share a clean-up: `rows.rs`, `unroll`).
3. `arms-on-one-line`: an arm's event and the next arm's test on one row (`slices_command_patterns` L3).
4. When the texts are rebuilt (28 sentences): merge, then the 19 `drop` lines of `pages_known.tsv` should go.
5. Unused: `BodyFacts::diverging_scope`. Open marks of j5923: `reassign_same_loan` s4, `because` naming h (r5).

## Traps
- Test binaries run without cargo need `RV3_STRICT=1` (set in `.cargo/config.toml`), else refused programs look drawn.
- `RV_RENDER_JOBS` caps renders over all processes: with several targets side by side raise it.
- The end of a scope has the span of the closing brace, also on the way of a `continue` or `return`: never ask by row, follow the graph (`tails`, `Mark::exit`).
- rustc writes a store twice for `x = …` with a drop (the second in a clean-up block): filter `is_cleanup`.
- A `break`'s goto has a dummy span: the row where ways meet then needs another source (`points.rs`, `meet`).
- Local numbers and temporaries are per function: never compare them over two bodies.
- `share` merges longest first and starts anew after each merge; a change there moves lanes everywhere. Always look at `wide.py` over all sets, then at pictures.
- Programs are only compiled and drawn, never run. No `rm`, no push (guards).

## Tools (`cp90.artifacts/tools`, Python 3, macOS and Linux; `B` = directory with an optimized `rv-plugin-driver`)
- `draw.py B out/book @book`: draws a set (`sets/`: book, shapes, learner, bugs, w6, unseen_c1 to c3; ~2 s each), with `.graph`, `.lines`, `.arrows` per function. Also single files.
- `look.py /tmp/x.png old/learner,out/learner match_guard`: a picture, before and after (headless Chromium; `RV_SHELL=` names another).
- `wide.py old out book shapes`: which pages change, and by how many pixels. `arrowdiff.py old out book`: arrows gone and new. `textdiff.py old out book -v 5`: texts.
- `dropsay.py out/book`: triangle against text. `arrowsay.py out/book`: arrow against text.
- `findings.py triangle-missing F.tsv`: new findings of a rule, by kind (`DRAWING_FINDINGS=F.tsv` when the test runs). `mkknown.py D.tsv R.tsv -w`: writes `known.tsv` from the findings of `drawing` and `drawing_routes`; lines with cause `?` need one.
- `fromround.py ROUNDDIR -w`: brings `known.tsv` and `pages_known.tsv` to what a round's logs say, new lines with a cause.
- Build: `cargo build --release --locked -p rustviz-plugin --bin rv-plugin-driver`. Full rounds: a line `ROUND PLEASE <all 40 digits>` in PROGRESS.md, results in `inbox/round-…`.
