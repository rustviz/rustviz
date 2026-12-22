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
- `summary.py TABLE [OLD_TABLE] [--known FILE]`: counts, causes, what changed;
  with a list of known failures, exit 1 on any other

`LIMIT=65 KNOWN=scripts/no_crash/known-failures.tsv scripts/no_crash/full.sh OUT`
is the short form for CI and for every change: the same 500 or so programs each
time. After a compiler update, take `KNOWN` away once and look at everything.

## Every construct

`constructs.py` answers another question: is there a construct of Rust that
none of these programs has? `constructs.rs` lists what a program contains, from
rustc's own syntax tree and MIR, and `constructs.py` joins that with the table:
for every construct the number of programs drawn and the smallest one, or the
reason there can be none; and for the 30 most common expressions, each inside
each. A compiler with a new construct doesn't compile `constructs.rs`.
