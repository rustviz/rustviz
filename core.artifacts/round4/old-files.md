# What remains from the old plugin

The page no longer takes sentences about closures, alternative header text or function descriptions from the renderer. All hover text must go through a typed caption. Compiler queries are still outside the intended boundary. The biggest one is a separate control used only to check completeness.

This table covers every Rust file in `rustviz-plugin/src` at `4e69977a` outside the deleted `facts` and `account` trees. The explicitly retained graph geometry is in `drawing/graph_lines`. The words crate and the new checker and drawing modules are included in the machine counts.

Compiler tokens and string literals are measured from written38 to written39b. The count includes the driver and verification exports. The lexer ignores comments, test-only modules and the dedicated checker tests. It counts every `tcx`, `hir::`, `mir::` and `rustc_*` outside `src/checker` and every string or byte string containing a space outside `words`, including raw strings, diagnostics, CSS, XML and machine labels. This deliberately overcounts possible hover literals. No file gets credit for another file's reduction. Adding a file, exceeding its count or leaving an allowance after deleting a file fails the test.

The full table went from 80 files, 810 compiler tokens and 278 strings to 79 files, 691 tokens and 239 strings. Of the 691 tokens, 277 are in the two independent controls. The numbers count syntax, not distinct calls. A second check inspects every nonempty hover on the finished SVG.

“Table” means a compiler question or an input needed only to build the plan. “Source” means code-panel data to split at the source-span boundary. “Paint” means layout or presentation with remaining dependencies called out. “Control” is separate evidence for tests, “driver” is the compiler entry point.

| File inside rustviz-plugin | Disposition | Compiler | Strings | What it supplies and next change |
|---|---|---:|---:|---|
| `src/annotated_source_gen.rs` | source | 50 → 46 | 0 → 0 | Pairs source tokens with column and call ids. The path through a synthetic borrowed field could never match and is gone. Move HIR queries to the checker. |
| `src/annotated_source_gen/occurrences.rs` | source | 11 → 11 | 0 → 0 | Attaches missing identifier uses only at their spans. Take tokens and offsets from source. |
| `src/annotated_source_gen/words.rs` | paint | 0 → 0 | 2 → 2 | Wraps the marked source words on their rows. |
| `src/bin/cargo-rv-plugin.rs` | driver | 3 → 3 | 0 → 0 | Command line and Cargo entry point. |
| `src/bin/rv-plugin-driver.rs` | driver | 4 → 4 | 0 → 0 | Starts the compiler driver and its callbacks. |
| `src/body_columns.rs` | table | 16 → 15 | 2 → 2 | Maps the plan's columns, function starts, bindings and calls to ids. Removed shadow notes and the unused call maps. Move remaining HIR and local identity lookups to the plan. |
| `src/expr_visitor_utils.rs` | table | 100 → 52 | 2 → 1 | Labels repeated bindings, records forwarding and resolves source names. Removed the other Copy, Drop, previous binding and scope queries. Keep the binding index in the checker. |
| `src/lib.rs` | driver | 69 → 69 | 17 → 17 | Cargo and compiler setup, diagnostics and invocation. Move size accounting and per-body policy into the checker. Use a closed diagnostic list. |
| `src/loan_flow.rs` | table | 4 → 4 | 0 → 0 | One solver for loan and origin liveness used by the checker. No layout consumer. Belongs with the input facts. Removed unused accessors. |
| `src/plugin.rs` | table | 92 → 90 | 11 → 11 | Orchestrates body selection, compile, columns, annotation, drawing and export. Separate driver entry, checker decisions and rendering from plain data. |
| `src/portable.rs` | table | 80 → 67 | 2 → 2 | Supplies borrow sets and facts for the checker, overrides rustc queries and bounds cache lifetime. Removed unused opened-type cache. Built-MIR scratch cache now participates only in the session isolation test. |
| `src/row_space.rs` | source | 3 → 3 | 1 → 1 | Converts byte positions to source rows. Also stores mapping to panel and SVG rows. Removed unused per-thread line-number mirror. Separate compiler side and plain numbering. |
| `src/rustc_events.rs` | control | 265 → 265 | 4 → 4 | No input to any mark. Independently records MIR locations, places, drops and runtime paths when checks are requested. Keep under checker test support. Do not use the product table to test itself. |
| `src/rustc_events/c9.rs` | control | 12 → 12 | 0 → 0 | Checks the independent inventory exception for a skipped body. No page facts. |
| `src/rustviz_library/mod.rs` | paint | 0 → 0 | 0 → 0 | Module for rendering and data exchange. |
| `src/rustviz_library/rv.rs` | paint | 0 → 0 | 0 → 0 | Builds panels from recorded data. Dropped unused shadow-note, synthetic-place and callee maps. |
| `src/svg_generator/data.rs` | paint | 3 → 1 | 3 → 2 | Column, event, arrow and row data. Removed mutable and Copy flags, obsolete reference counting calls, extra type rules and unused maps. Replace remaining static item id with plain data. |
| `src/svg_generator/mod.rs` | paint | 0 → 0 | 0 → 0 | SVG module declarations. |
| `src/svg_generator/svg_frontend/arrow_cost.rs` | paint | 0 → 0 | 0 → 0 | Measures geometric conflicts. |
| `src/svg_generator/svg_frontend/arrow_layout.rs` | paint | 0 → 0 | 3 → 3 | Assigns routes and arrow rows. |
| `src/svg_generator/svg_frontend/closure_inline.rs` | paint | 46 → 0 | 2 → 2 | Merges and shades ranges supplied by the checker. Deleted all queries about closure traits, moves, call counts and definition lines. Frames have no hover. |
| `src/svg_generator/svg_frontend/code_panel.rs` | source | 1 → 1 | 6 → 6 | Shows the annotated source. Needs character widths as data or a compiler-independent width function. |
| `src/svg_generator/svg_frontend/layout.rs` | paint | 0 → 0 | 0 → 0 | Lanes and column sizes. |
| `src/svg_generator/svg_frontend/mod.rs` | paint | 0 → 0 | 0 → 0 | Panel module declarations. |
| `src/svg_generator/svg_frontend/names.rs` | paint | 0 → 0 | 37 → 0 | XML and HTML escaping only. Removed borrowed, assignment, shadowing, closure and call prose. |
| `src/svg_generator/svg_frontend/page_texts.rs` | paint | 0 → 0 | 1 → 1 | Places the private words caption on a mark and exports that same caption as evidence. Deleted ordinary-string and bare-name alternatives. |
| `src/svg_generator/svg_frontend/render_ctx.rs` | paint | 0 → 0 | 0 → 0 | Holds per-render columns, identities and marks. Split the binding cache off before the page boundary. |
| `src/svg_generator/svg_frontend/rv_attrs.rs` | paint | 0 → 0 | 10 → 10 | Stable element ids, row coordinates, endpoint references and links to the reasons in the plan. |
| `src/svg_generator/svg_frontend/scope.rs` | dead | 0 → 0 | 0 → 0 | Empty obsolete module removed. |
| `src/svg_generator/svg_frontend/single.rs` | table | 1 → 1 | 0 → 0 | Associates a model column with its layout and records the endpoints of each arrow. Move static and body identity grouping into plan data. |
| `src/svg_generator/svg_frontend/single/graph_page.rs` | paint | 0 → 0 | 19 → 19 | Renders lines, brackets, stops and branches. |
| `src/svg_generator/svg_frontend/single/listed.rs` | table | 1 → 1 | 2 → 2 | Maps scheduled steps to dot and arrow anchors. Supply the body id and anchor facts without compiler types. |
| `src/svg_generator/svg_frontend/single/render.rs` | paint | 0 → 0 | 1 → 1 | Assembles the columns, strokes, dots and remaining endpoints. |
| `src/svg_generator/svg_frontend/svg_generation.rs` | paint | 0 → 0 | 5 → 5 | Combines the panels and computes document size. |
| `src/svg_generator/svg_frontend/syntax.rs` | source | 1 → 1 | 4 → 4 | Uses the Rust lexer for token colours. Supply spans and token categories from the checker. |
| `src/svg_generator/svg_frontend/templates.rs` | paint | 0 → 0 | 6 → 6 | SVG and CSS templates. |
| `src/svg_generator/svg_frontend/themes.rs` | paint | 0 → 0 | 14 → 14 | Colour palettes, CSS and contrast. |
| `src/svg_generator/svg_frontend/timeline_panel.rs` | paint | 0 → 0 | 29 → 29 | Coordinates, labels, glyphs and routes. Deleted alternative header and call text. No final hover text is assembled here. |
| `src/used_mut.rs` | table | 22 → 22 | 2 → 2 | Collects rustc's unused-mut result once for the checker, then restores the user's lint behaviour. Keep beside the borrowck hook. |
| `src/utils.rs` | source | 10 → 7 | 2 → 2 | Source markers, source annotation and character escaping. Isolate the span helpers and keep pure escaping on the page. Unused lookup removed. |
| `src/work.rs` | table | 6 → 6 | 0 → 0 | Counts work against the per-body limit. Only the checker needs compiler identity. Removed counters with no callers. |

## Update 45b on compiler inputs

Refs outside checker fell from 411 to 314. Literals with a space outside words fell from 226 to 225. The original 4,706 and all 28 additional page files are byte-identical to 44b including the control data. See core.artifacts/round4/compiler-session. The counts below track nonblank lines including tests from 44b, normalized for whitespace. Matching content in a new path counts as a move. Other differences include rewrites.

| Retired | Moved | Removed or rewritten | What remains necessary |
|---|---:|---:|---|
| portable.rs | 104 | 238 | Query registration, pinned facts, cross-host drop handling in checker/session. The process-global file switch and rescans of all bodies are gone. |
| work.rs | 17 | 58 | Original cost model and limits under checker/budget. One active owner and one current body. |
| used_mut.rs | 43 | 55 | rustc lint adapter in checker/mutability, restoration on unwind and a single debug-name index per body. |

All changed files together gained 81 nonblank lines. 169 moved, 441 removed or rewritten, 522 added or rewritten. This is a boundary improvement. New controls continue to count both.

## Update 46c on rows and columns

The layout has its own crate now. It builds on stable Rust. The old renderer no longer sees the compiler's binding cache, source maps, definition identifiers or MIR place types. The number of compiler references outside checker fell from 314 to 291. Strings with spaces outside words fell from 225 to 222.

| Retired | Moved | Removed or rewritten | What remains necessary |
|---|---:|---:|---|
| body_columns.rs | 67 | 123 | checker/columns resolves body and place aliases once, registers calls by point, and joins source annotations to the plan. The empty skip set, second local lookup, unpopulated binding order, absolute call map and duplicate header computations are gone. |
| row_space.rs | 117 | 20 | checker/rows resolves compiler spans. page/rows keeps the distinct coordinates and row conversion test. |
| svg_generator/data.rs | 170 | 195 | page/data keeps the geometry and endpoints. The checker hands out the three display kinds, group, source and header start. Rustc definitions and place IDs stay in the checker. |

Across all changed files 366 lines moved, 534 were removed or rewritten and 515 were added or rewritten, a net reduction of 19. The three retired paths account for 354 of the moves and 338 of the deletions or rewrites.

## Update 47c on reading the source

One lexer in checker/file identifies markers, code and syntax. The page receives byte ranges in the displayed line and emits XML. The renderer no longer parses its own markup. Compiler references outside checker went from 291 to 259 and strings from 222 to 219.

| Retired | Moved | Removed or rewritten | What remains necessary |
|---|---:|---:|---|
| utils.rs | 98 | 244 | The selected compiler source, line ranges and filtered comments in checker/file. Width and escaping in page. The old separate helper is gone. |
| annotated_source_gen/words.rs | 60 | 41 | Plain code lines and linked words in page. |
| svg_generator/svg_frontend/syntax.rs | 190 | 167 | Token classification and tests in checker, range composition and tests in page. |

The three paths lost 800 nonblank lines, 348 moved and 452 removed or rewritten. Across all changed files including tests 445 moved, 609 were removed or rewritten and 584 were added or rewritten. Net change −25.

## Update 48 on the page package

The graph and the renderer are plain layout. Both are needed. They now live in the stable page package. A complete serializable figure is their only input apart from which exports to keep. The plugin sends no compiler references. The 259 references outside checker and 219 strings stayed level.

| Retired directory | Moved | Removed or rewritten |
|---|---:|---:|
| src/drawing/graph_lines | 1,341 | 40 |
| src/svg_generator | 5,096 | 73 |

Across all changed files from 3608b2ff, 6,577 moved, 271 removed or rewritten and 360 added or rewritten. Net change +89. The checker and driver are still coupled to the source visitor.

## Update 49b on source links and callees

The existing body visitor now handles written paths, direct calls, operators, overloaded adjustments, bindings and projections. Links share resolution by HIR or definition identity with the checker. The renderer works with byte ranges only. The second item pass for definitions and the annotation expression visitors are gone.

| Retired path | Moved | Removed or rewritten |
|---|---:|---:|
| src/annotated_source_gen.rs | 201 | 471 |
| src/annotated_source_gen/occurrences.rs | 14 | 134 |
| src/expr_visitor_utils.rs | 104 | 175 |

[Compared to 9fe4b775](written-callees/lineage.tsv), across all changed files 339 lines moved, 1,025 were removed or rewritten and 651 were added or rewritten. Net change −374 nonblank lines. The compiler reference count outside checker fell from 259 to 144, including 7 in bins, 10 in drawing/inspect, 66 in lib, 4 in loan_flow and 57 in plugin. String literals fell from 219 to 215.

### 50e

The drawing inspector takes source slices and anchors as data. It and the compiler-only census share one checker table traversal. [Against a16339f9](holder-exits/lineage.tsv) the changed Rust files have 8 matching lines at different paths, 160 removed or rewritten and 405 added or rewritten, net +245. The [boundary report](holder-exits/boundaries.tsv) counts 134 compiler references, down from 144. There are 66 in lib, 57 in plugin, 7 in the bins and 4 in loan_flow. The drawing inspector went from 10 to zero. String literals went from 215 to 214.

### 51h

Origin propagation and the inspector now share a checker table of live reads and destructor uses. The old loan_flow entry disappeared. The boundary went from 134 to 130 compiler references, 66 in lib, 57 in plugin and 7 in the bins, with 214 strings unchanged. [Changed files since ed75840b](origins-and-lanes/lineage.tsv) have 501 matching lines at different paths, 120 removed or rewritten and 538 added or rewritten, net +418.

### 52e and 53e

[Since d2acd3af](local-scopes/lineage.tsv), 2 matching lines have changed paths, 117 were removed or rewritten and 673 were added or rewritten. The increase is 556 nonblank lines including tests. The [85 files in the boundary check](local-scopes/boundaries.tsv) have the same 130 references, 66 in lib, 57 in plugin and 7 in the bins. There are still 214 string literals.
