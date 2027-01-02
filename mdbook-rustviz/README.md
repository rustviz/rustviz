# mdbook-rustviz

An [mdBook](https://rust-lang.github.io/mdBook/) preprocessor that turns
` ```rv ` fenced code blocks into embedded RustViz visualizations.
Compiles each snippet through the rustc plugin at build time, writes the
resulting SVGs into the book's `src/examples/example-<n>/`
(`vis_code.svg`, `vis_timeline.svg`), embeds them in the chapter, and
adds the tooltip JS to the page.

The [RustViz tutorial](https://github.com/rustviz/tutorial) is a
full-scale book built this way;
[`test-book/`](https://github.com/rustviz/rustviz/tree/main/mdbook-rustviz/test-book)
in the repository is a small worked example.

This branch shows straight-line moves, copies, shared borrows and
construction of whole values. It lists the functions
outside this lesson above the two panels. Author omissions stay silent.
Use a plugin built from the same revision.

## Setup

The preprocessor needs the rustc plugin (`cargo rv-plugin`) installed
against the matching nightly toolchain. The fastest path is the CLI's
bootstrap:

```sh
cargo install rustviz
rustviz init
```

That installs the `rustviz` binary, then runs the toolchain + plugin
install. Then install the preprocessor itself:

```sh
cargo install mdbook-rustviz
```

It is built against mdBook 0.5.

Working on RustViz itself? See [Building from
source](https://github.com/rustviz/rustviz#building-from-source) in the
main README; it covers using a local build of the plugin and
preprocessor with a book.

## Usage

Enable the preprocessor in your book's `book.toml`:

```toml
[preprocessor.rustviz]
```

Then tag code blocks you'd like visualized with ` ```rv ` instead of
` ```rust ` (set `code-block = "..."` under `[preprocessor.rustviz]` to
use another tag):

````markdown
```rv
fn main() {
    let b = Box::new(7);
    let c = b;
    let r = &c;
    println!("{r}");
}
```
````

### Drawing key

Select **Drawing key** under a drawing to see the same illustrated key
as in the playground. Scroll inside it on a phone. Close it with ×,
Escape or a tap outside. The key follows the book theme and prints
once per document, even when closed. Turning off the playground links
leaves the key available.

### "Open in Playground" links

For every nonempty code block the preprocessor adds a small right-aligned
"Open in Playground" link. It opens the [RustViz playground](https://rustviz.github.io/)
with that figure's code (the full text of the ` ```rv ` block, including any
`// rustviz: hide` / `skip` markers) loaded and visualized. To point at a
different playground, or to turn the links off with an empty string:

```toml
[preprocessor.rustviz]
playground-url = "https://rustviz.github.io/"   # default; "" disables the links
```

The link has class `rv-playground-link`, so a book's `additional-css` can restyle it.

### Themes

Figures follow the book's theme. Each SVG carries a palette for each of
mdBook's five themes (Light, Rust, Coal, Navy, Ayu), and a small script
the preprocessor adds to every chapter sets the reader's current theme
on each figure, again whenever they switch. A book opened from `file://`
can't reach into its figures, so they stay light (navy if the system
prefers dark). The colours are CSS custom properties (`--rv-*`), selected
by `data-rv-theme` on the SVG's root; see
[`themes.rs`](https://github.com/rustviz/rustviz/blob/main/rustviz-plugin/src/steps/themes.rs).

### Usage logging (off by default)

The preprocessor adds no analytics or logging of any kind unless you ask for
it. To log how readers use your figures to a collector you run (the RustViz
collector is `playground/events/` in the repository):

```toml
[preprocessor.rustviz]
telemetry-endpoint = "https://events.example.org"   # unset (default): off
telemetry-consent = "opt-in"     # default; or "notice": no banner, recording starts without a click
telemetry-privacy-url = "https://example.org/privacy/"   # linked from the opt-in prompt
telemetry-surface = "book:example.org"   # default book:<host name>
telemetry-respect-privacy-signals = true   # default; false: ignore GPC / Do Not Track (see below)
telemetry-study-text = "…"   # optional: who runs the study, a contact; shown in the opt-in prompt
```

With an endpoint set, every chapter loads `rv-telemetry.js`, which records
events such as figure views, tooltip hovers and pointer paths over a figure. By default Do Not Track and Global Privacy Control turn it off
entirely; a book that never sells or shares the data and says so on its
privacy page can set `telemetry-respect-privacy-signals = false`, and then
logging stops only when the reader turns it off (the RustViz tutorial does). Figures get a `data-rv-figure-id`, and `src/examples/rv-figures.json`
maps each figure id to its snippet, so the snippets themselves are never
logged. Without `telemetry-endpoint` none of this is in the output.

**Consent modes.** With `opt-in`, a slim prompt at the top of each chapter
asks first, nothing is recorded before a yes, and a "Your data" link (to
`<privacy-url>#your-data`) ends each page. With `notice` there is **no banner and nothing injected into the
pages**: the book's own text is the notice. Put a paragraph in a page the
reader sees first (the front page, say) that says the site records how it is
used for research, links your privacy page, and links `<privacy-url>#your-data`. The off switch and the reader's random ID
live there, in the "Your data" section of the privacy page (the RustViz
playground's `/privacy/` page works for any site on the same origin as the
playground, since they share browser storage; a book on another origin needs
a privacy page of its own that turns recording off the same way). Paste-able:

```markdown
This site records how it is used, for research on learning Rust: pages
viewed, which parts of the diagrams you point at, and a random ID kept in
your browser (no name, IP address or cookies). See
[what is recorded and why](https://example.org/privacy/), or
[Your data](https://example.org/privacy/#your-data) to see your ID and turn recording off.
```

### Keeping boilerplate out of the diagram

Two comment markers, written at the end of the line an item starts on, work
in ` ```rv ` blocks (the marker is stripped from the displayed code):

- `// rustviz: skip` on a function keeps its code and omits its drawing.
  On a `let` it requests omission of those variables. Variables needed
  for any remaining explanation stay. To omit a whole group, mark each
  declaration in it.
- `// rustviz: hide` on a [simple helper at the crate
  root](../rustviz-plugin/steps/19-hide.md) omits its code and
  drawing. Give the function separate lines. Later lines keep
  their numbers. Calls to it still refer to the original helper.
  If RustViz cannot establish that the omission is safe, it keeps
  the code and handles the drawing as usual.

Ineffective requests give the author a build diagnostic. The full source
is always checked. See the [excerpt rules](../rustviz-plugin/steps/15-excerpts.md).

Run `mdbook build` (or `mdbook serve`) as usual. For verbose logs, set
`RUST_LOG=info`.

By default the preprocessor runs the plugin as a subprocess on the host
(`cargo rv-plugin`, the `local` backend of
[`rustviz-lib`](https://crates.io/crates/rustviz-lib)), which is why the
plugin must be installed. That is fine for your own book, but
**don't** build a book from untrusted sources this way: compiling a
snippet can run arbitrary code (proc-macro expansion). To compile the
snippets in a sandbox instead, set `RV_RUNNER=docker`. That needs Docker
and the `rustviz/rustviz-runner:latest` image (which carries its own
toolchain and plugin, built from the repository's `main`):

```sh
docker pull ghcr.io/rustviz/rustviz-runner:latest
docker tag ghcr.io/rustviz/rustviz-runner:latest rustviz/rustviz-runner:latest
RV_RUNNER=docker mdbook build
```

`RV_RUNNER_IMAGE` names a different image. The docker backend is much
slower (one container per figure).
