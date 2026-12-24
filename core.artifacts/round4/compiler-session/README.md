# Input to the checker

Release 44b is the baseline for the package split. [4,706 original outputs](pages.json) and [28 additional outputs](rare.json) matched it byte for byte in run 45b. Each file contains both panels, dimensions, all typed claims and the seven sections of the independent checks. The [comparison](../../tools/same_pages.py) reads both full streams before recording their hashes. All 184 active plugin unit tests passed, three were ignored by the suite.

Compiler mentions outside the checker fell from 411 to 314. The first attempt had one extra mention each in `drawing/inspect.rs` and `plugin.rs` because each caller passed a compiler context for both the body budget and its skip status. They now request the two together. The per-file limits still apply. [The new table](boundaries.tsv) also reduces string literals with spaces outside words by one to 225.

## What was removed and what moved

- `portable.rs` went away. `checker/session.rs` owns the compiler input by local definition, with one installation per choice of file. The process-wide file switch, integer key reconstruction and repeated scan of every closure for every enclosing body are gone. The checker still needs to intercept the borrow-check query, preserve pinned inputs for this compiler session, and apply the host-independent drop convention for platform synchronization primitives. The session isolation and distinct-input cache tests exercise these paths.
- `work.rs` went away. `checker/budget.rs` keeps the active body and its enclosing function together. A closure retains its own failure location while sharing work with its enclosing function. The original deterministic limits stay. The size estimate now accrues once when the body arrives. The second current-body record in the driver is gone.
- `used_mut.rs` went away. `checker/mutability.rs` indexes the first debug identifier per local once. It records only answers rustc supplies for eligible bindings. It keeps lint level restoration and reporting at the user's own level. The previous diagnostic hook is now restored on unwind too. Rustc keeps the lint's name private, so the adapter still recognizes its debug spelling on the pinned toolchain.

[By content](lineage.tsv), the three retired paths contained 515 nonblank lines. 164 have a match elsewhere and 351 were removed or rewritten. Across all changed files there were 169 moves, 441 lines removed or rewritten, and 522 added or rewritten. This increased the total by 81. These counts include tests and comments. The [method](../../tools/lineage.py) pairs whitespace-insensitive occurrences at the same path first, then between paths. A reflowed paragraph or reformatted statement can count as a rewrite. Code retained in meaning is described above.

## Compiler inputs

[Seventeen paired runs](compiler-inputs.json) cover file selection across modules, the three cost limits and six lint settings. Each of five successful lint settings gave the same two binding answers, including under `allow` and `expect`. The `deny` case failed in both drivers. The [test](../../tools/session_checks.py) checks the diagnostic exactly, accounting for the one changed `-Ztrack-diagnostics` emission site at the old and new file and line. The warnings, exit code and the other message text agree. Under each of the original test limits only `big` is omitted and `small` remains visible. Both module choices match the earlier driver, as does the default.

The [outside run](../../outside/session/45b.md) reproduced every [previous status](../../outside/session/44b.md) on 26,009 inputs. 13,930 of 13,934 valid programs were drawn. Four reached the size limits. Ten other compiler failures still reproduce independently outside the accepted set. 3,327 draws have no caption, warning or note. A successful render alone says nothing about whether those programs needed one.

The retrospective [independent reader run](reader.md) on 45b gave 6,151 flags across 2,094 programs. [All retranslated inputs](judge-inputs.json) were also compared with those of 44b. They match byte for byte.
