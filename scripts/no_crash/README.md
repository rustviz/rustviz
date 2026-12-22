# No program may crash RustViz

`full.sh OUT [JOBS]` renders about 26,000 programs RustViz's authors didn't
write and sorts the outcomes by kind: rustc's own `tests/ui`, the examples in
the core, alloc and std docs, the Rust Reference and Rust by Example, and
Rustlings' solutions. It downloads them at pinned commits, builds this
checkout's plugin and writes `OUT/table.tsv` and `OUT/summary.md`. It can be
stopped and started again. Needs `rustup`, `git`, `python3` (3.9+) and network.

The programs are compiled and drawn, **never run**. (Don't give rustdoc a `.md`
file: it runs the examples whatever its output format. `extract_docs.sh` says
how it avoids that, and checks.)

- `extract_docs.sh`: doc examples as rustdoc's JSON
- `collect.py`: all programs as one index
- `run.py`: plain rustc first, then the driver on what rustc accepts; the
  kinds of failure are listed at the top of the file
- `summary.py TABLE [OLD_TABLE]`: counts, causes, what changed
