# A compiler-free page begins with its coordinates and columns

Run 46c compared [4,706 pages](pages.json) and [28 additional pages](rare.json) to 44b. All 4,734 complete files match byte for byte. That includes both SVGs, row numbers, captions, every mark's claims, the compiler control and all seven drawing checks.

The [stable toolchain](stable.txt) ran three tests in `rustviz-page` and 12 in `rustviz-words`. The plugin on its pinned nightly passed 183 and ignored three. One row test moved into the page. The two new tests check the distinct identities of a group and field, and the body, source and display coordinates of a closure grouped with its enclosing function.

- `checker/rows` is the only part of the row conversion that needs a span. The three coordinates and conversions between them live in `page/rows`.
- `checker/columns` assigns one body number and a point-indexed call list. Header inheritance follows the already registered enclosing body. A reverse index of guard bindings replaces a scan of every local for every column. Field aliases still use parent containment, now resolved once per figure. The earlier frontend did it in both the arrow prepass and final layout. The binding-name cache no longer enters the renderer.
- `page/data` receives display kind, group, body number, original row, header row and the plain list of places. No definition id or MIR local crosses that boundary. Three parallel column formats and paths that read empty maps have been removed. Most of the SVG frontend is still in the plugin at this step.

## Measures and trade-offs

The [per-file limits](boundaries.tsv) fell from 314 to 291 compiler references outside the checker and from 225 to 222 literals with spaces outside words. The [signature count](surface.tsv) grew by three `String`, one `str` and 16 `usize` occurrences because page types were counted for the first time. The drawing module remained at 18, 12 and 111. Words remained at 18, 10 and eight.

[The content comparison](lineage.tsv) uses 27169f64. The three retired files had 692 nonblank lines including tests and comments. 354 moved and 338 were removed or rewritten. Across all changed Rust files 366 moved, 534 were removed or rewritten and 515 were added or rewritten. The net change is 19 fewer lines. [The inventory](../old-files.md) gives each file separately.

## Independent checks

[All 494,093 translated assertions](judge-inputs.json) from 480,625 original claims reproduce the previous input. [The comparison](../../tools/same_translated.py) requires the same programs and compares every retranslated file byte for byte before reusing the [44b verdicts](../group-arrows/results.json). The strict totals are therefore unchanged. The previous exclusion of `type_names_itself` in the combined judge still applies.

[The 37-rule reader](reader.md) ran again on the new output and flagged 6,151 cases in 2,094 programs, with 3,989 compiler probes and 11 skipped. Its largest group remains 3,967 compiler method names. The source panel still has a separate issue. In `string_from_utf8_names_1631` the full absolute call is visible but lacks the function highlight. The typed call identity is needed there.

Clippy completed on the three libraries. It emitted 46 warnings for the plugin, including the unused call span that the code panel still needs. The page raised none.
