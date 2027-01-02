# rustviz

[RustViz](https://github.com/rustviz/rustviz) draws timelines of straight-line
moves and copies in Rust. Use a plugin built from the same revision.
HTML shows notices for functions the lesson cannot cover. The SVG command
writes those notices to stderr, or as JSON on stdout with `--notes-json`.

```sh
cargo install rustviz
rustviz init                # one-time: pinned nightly toolchain + rustc plugin

rustviz svg foo.rs          # writes foo.code.svg + foo.timeline.svg
rustviz html foo.rs         # writes foo.html (both SVGs + tooltip JS inlined)
```

As a library, `rustviz` re-exports [`rustviz-lib`](https://crates.io/crates/rustviz-lib):

```rust
let rv = rustviz::Rustviz::new(code)?;
for note in rv.notes() { eprintln!("{note}"); }
std::fs::write("code.svg", rv.code_panel_string())?;
std::fs::write("timeline.svg", rv.timeline_panel_string())?;
```

This crate supersedes the unrelated 2022 `rustviz` 0.1.0 (RustViz 1) and
the `rustviz-cli` crate (still published; same binary). The pieces are
[`rustviz-lib`](https://crates.io/crates/rustviz-lib),
[`rustviz-cli`](https://crates.io/crates/rustviz-cli),
[`rustviz-plugin`](https://crates.io/crates/rustviz-plugin) and
[`mdbook-rustviz`](https://crates.io/crates/mdbook-rustviz). See the
[repository](https://github.com/rustviz/rustviz) for documentation and
known limitations, or try it without installing anything in the
[web playground](https://rustviz.github.io/).

Working on RustViz itself? See [Building from
source](https://github.com/rustviz/rustviz#building-from-source) in the
main README.

MIT licensed.
