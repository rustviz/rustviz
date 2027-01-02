# RustViz

**RustViz** draws an interactive timeline beside Rust source. This
branch shows moves, copies and borrows. Follow a String into a
function, see what gets dropped on reassignment, or find out why a
move in one arm of a match prevents a later read.

The plugin reads the source and rustc's instructions for the same file.
A timeline must pass [the instruction check](rustviz-plugin/steps/3-instructions.md)
and [the page check](rustviz-plugin/steps/5-delivery.md). The program
is compiled without running it. Earlier versions described in our
[VL/HCC 2022 paper](https://web.eecs.umich.edu/~comar/rustviz-vlhcc22.pdf)
used hand-annotated source.

> Looking for the original (annotation-based) RustViz? It lives on
> the [`rv1-final`](https://github.com/rustviz/rustviz/tree/rv1-final)
> branch and tag in this repo, with a matching
> [GitHub Release](https://github.com/rustviz/rustviz/releases/tag/rv1-final).

RustViz is a project of the [Future of Programming Lab](http://fplab.mplse.org/)
at the University of Michigan.

> **Try it live:** <https://rustviz.github.io/>

> **Status** 2.1.1 is the final 2.x release. The first RustViz 3 lesson
> has [a narrower scope](#limitations). The hosted site and published
> packages may use an earlier renderer. Use a matching plugin and client
> from this checkout to try the lesson.

Try [passing values](rustviz-plugin/steps/4/book.rs) or
[following several assignments on one line](rustviz-plugin/steps/4/order.rs).

---

## Local setup

The CLI, mdbook preprocessor, and library all share a runtime
dependency on the rustc plugin built from this workspace, which links
against `rustc_private` and so requires a specific nightly toolchain.
You need [`rustup`](https://rustup.rs/). The fastest way to get a
working install is:

```sh
cargo install rustviz       # the `rustviz` CLI binary
rustviz init                # installs nightly-2026-05-01 + the plugin
```

`rustviz init` runs `rustup toolchain install nightly-2026-05-01` (with
the `rust-src`, `rustc-dev` and `llvm-tools-preview` components) and
then `cargo install`s `rustviz-plugin` from this repository's git, at
the tag matching the CLI's own version (e.g. `v2.1.1`), so the plugin
matches the CLI. Pass `--dry-run` to see exactly what it would run,
`--plugin-rev` to install a different branch / tag / commit,
`--plugin-git` to install from a fork (its default branch, unless you
also pass `--plugin-rev`), or `--skip-toolchain` / `--skip-plugin` to
run one step only. See
`rustviz init --help` for the full flag list.

### Building from source

For working *on* RustViz. Besides `rustup` you need `node` 20+ (for
the playground frontend) and, optionally, Docker (for the playground's
sandboxed runner image).

```sh
git clone https://github.com/rustviz/rustviz
cd rustviz
cargo xtask setup
```

`cargo xtask setup` is the canonical bootstrap. From the workspace
root it:

1. runs `rustup show active-toolchain`, which installs the nightly
   pinned in [`rust-toolchain.toml`](rust-toolchain.toml)
   (nightly-2026-05-01) if it's missing;
2. `cargo install --path rustviz-plugin --locked`: the plugin
   (`cargo rv-plugin`, `rv-plugin-driver`);
3. `cargo install --path rustviz-cli --locked`: the `rustviz` CLI;
4. `npm install` + `npm run build` in `playground/frontend/` (the build
   pre-renders the playground's examples through the `rustviz` CLI just
   installed);
5. `cargo build --workspace --release`;
6. gets the `rustviz/rustviz-runner:latest` Docker image if it isn't
   already present (pulled from
   `ghcr.io/rustviz/rustviz-runner:latest`, or built from
   `playground/runner/Dockerfile` if the pull fails or you pass
   `--build-runner`). Skipped when Docker isn't running.

It does **not** install the mdBook preprocessor. To undo it, run `cargo
xtask uninstall` (see `--help` for what it touches and what it leaves
alone; by default it spares the rustup toolchain and the cargo
`target/` tree). The xtask driver is pure Rust, so it works the same
on Linux, macOS, and Windows.

The minimal manual alternative (no npm, no Docker), run from the
checkout so the pinned nightly is used:

```sh
rustup toolchain install nightly-2026-05-01 --profile minimal \
    --component rust-src,rustc-dev,llvm-tools-preview
cargo install --locked --path rustviz-plugin   # required by everything else
cargo install --locked --path rustviz-cli      # optional: the `rustviz` CLI
cargo install --locked --path mdbook-rustviz   # optional: the mdBook preprocessor
```

**Running the tests:**

```sh
cargo build --workspace --locked
cargo test --workspace --locked
```

The corpus tests in `rustviz-lib/tests/` (`corpus.rs`, `book.rs`, ...)
run the **installed** plugin by absolute path. After changing the plugin,
reinstall it with `cargo install --locked --path rustviz-plugin` before
running them, or they silently test a stale build. For a custom install
root, set `CARGO_INSTALL_ROOT` for the tests, especially on Windows where
Cargo adds workspace build directories to `PATH`. On Windows, run `build`
and `test` as `--workspace --exclude rustviz` and then `-p rustviz` separately:
`rustviz` and `rustviz-cli` both produce a `rustviz` bin, and linking
both in one invocation fails with LNK1104 (CI does the same).

**Checking timelines against rustc**

```sh
RV3_ORACLE=1 cargo test -p rustviz-lib --locked -- --nocapture
```

For each visible line segment that describes a binding between statements,
the [fixture tests](rustviz-plugin/tests/README.md) compile separate
edits at each offered line break. They add a shared borrow, a mutable
borrow and, for a reference, a use by value. They check whether rustc
accepts the edit and
where it reports any expected rejection. This includes uninitialized
bindings and immutable bindings. The test cannot check a claim that has
no insertion point. The plugin checks the history and the serialized
panels on every render.

The verdict cache lives in `target/tmp/rv-oracle-cache` or
`$RV_ORACLE_CACHE`. Use `RV_ORACLE_VERBOSE=1` for a per-program report.

**Running the playground locally:** `cd playground && cargo run
--release`, then open <http://127.0.0.1:8080/>. Without Docker, set
`RV_RUNNER=local` (fine on your own machine, never on a public
deployment). See [`playground/README.md`](playground/README.md).

**Using your build in an mdBook** (for example a clone of the
[tutorial](https://github.com/rustviz/tutorial)): install the
preprocessor and plugin from the checkout as above, then run `mdbook
build` or `mdbook serve` in the book. The preprocessor renders through
whichever `cargo rv-plugin` is installed, as a local subprocess (the
default `RV_RUNNER=local` backend), so reinstall the plugin to see
your changes.

### Working from multiple checkouts in parallel

If you keep several clones around (e.g. one branch per agent or per
issue), they share `~/.cargo` by default — so `cargo xtask setup`'s
`cargo install` from each one races for `~/.cargo/bin/rustviz`, and
concurrent playground builds collide on the `rustviz/rustviz-runner`
docker tag. To isolate them, this repo ships an
[`.envrc.example`](.envrc.example) for [direnv](https://direnv.net/)
that gives each checkout its own `CARGO_HOME` (and optional knobs
for the docker tag and playground bind address):

```sh
brew install direnv
echo 'eval "$(direnv hook zsh)"' >> ~/.zshrc   # then restart your shell
cp .envrc.example .envrc
direnv allow
```

After that, any shell — and anything it launches, including `claude`
— inherits a per-clone cargo home automatically when you `cd` into
the checkout. The rustup toolchain stays shared across clones since
they all pin the same nightly.

---

## Four ways to use RustViz

### 1. The playground

The hosted playground lets you paste a snippet into a CodeMirror editor and
get back the visualization with no local install. Available at
<https://rustviz.github.io/>; the SPA loads from GitHub Pages
and the compile API is on Google Cloud Run. You can also run the same playground
locally — it's the [`playground/`](playground/) crate in this workspace.

The playground offers mdBook's five colour themes and starts in Navy
(dark); the choice is remembered in the browser.

See [`playground/README.md`](playground/README.md) for the local quick-start
and the operational notes for the production deploy.

### 2. The mdbook preprocessor

Embed RustViz visualizations directly in an [mdBook](https://rust-lang.github.io/mdBook/)
by tagging code blocks with ` ```rv ` instead of ` ```rust `. The
preprocessor compiles each snippet through the plugin at build time and
embeds the resulting SVGs in the rendered HTML, with tooltip glue for
hover-driven exploration.

```toml
# book.toml
[preprocessor.rustviz]
```

````markdown
```rv
fn main() {
    let s = String::from("hello");
    let t = s;
}
```
````

The figures follow the book's theme (Light, Rust, Coal, Navy or Ayu).
See [`mdbook-rustviz/README.md`](mdbook-rustviz/README.md) for setup
instructions and `mdbook-rustviz/test-book/` for a small worked
example. The hands-on Rust tutorial at
<https://github.com/rustviz/tutorial> (deployed at
<https://rustviz.github.io/tutorial/>) is a full-scale example built
this way.

### 3. The command-line interface

For one-shot rendering of a single `.rs` file:

```sh
cargo install rustviz           # the `rustviz` binary
rustviz init                    # one-time: install nightly + plugin

rustviz svg foo.rs              # writes both SVGs and prints notices on stderr
rustviz svg foo.rs --notes-json # prints notices as a JSON array on stdout
rustviz html foo.rs             # writes one self-contained HTML page
```

`svg` is for embedding into your own HTML/Markdown workflow. `html`
produces a single self-contained file with both SVGs inlined and the
tooltip JS embedded — opens in any browser, no server, no external
assets. See `rustviz init --help` for the bootstrap flags.

### 4. The Rust library

For programmatic SVG generation (e.g. wiring RustViz into your own
authoring pipeline), `rustviz-lib` exposes a small Rust API:

```rust
use rustviz_lib::Rustviz;

let rv = Rustviz::new(code)?;     // calls the plugin under the hood
for note in rv.notes() { eprintln!("{note}"); }
fs::write("code.svg", rv.code_panel_string())?;
fs::write("timeline.svg", rv.timeline_panel_string())?;
```

A runnable example lives at
[`rustviz-lib/examples/render_to_files.rs`](rustviz-lib/examples/render_to_files.rs).
The crate's [API docs](rustviz-lib/src/lib.rs) cover the backends,
chosen with the `RV_RUNNER` env var: `local` (a subprocess on the host,
the default for library, CLI and mdBook use), `docker` (the sandboxed
`rustviz/rustviz-runner` image; the playground binary opts into it for
untrusted input) and `sandbox` (Cloud Run's per-request sandbox, used in
production).

---

## Repository layout

The workspace is organized around the four entry points above. Each
top-level directory:

| Path                  | Contents |
|-----------------------|----------|
| **`rustviz-plugin/`** | The rustc plugin — the heart of the project. Walks HIR/MIR for one source file of a crate (the crate root, `src/lib.rs` or `src/main.rs`, or another file chosen with `--file`; see [`rustviz-plugin/README.md`](rustviz-plugin/README.md#usage)) and prints the code-panel and timeline-panel SVGs on stdout, as one JSON object (`code_panel`, `timeline_panel`, `height`, `inventory` and optional `notes`). Built on Will Crichton's `rustc_plugin` / `rustc_utils` crates (same family as Flowistry / Aquascope). Produces the `cargo-rv-plugin` and `rv-plugin-driver` binaries. Pinned to nightly-2026-05-01 via `rust-toolchain.toml`. Published to crates.io as **`rustviz-plugin`**. |
| **`rustviz-lib/`**    | User-facing Rust library. Exposes `Rustviz::new(code)` which shells out to the plugin and returns the two SVGs. The shared tooltip JS for hover behavior also lives here, exported as `rustviz_lib::HELPERS_JS`. Published to crates.io as **`rustviz-lib`**. |
| **`rustviz/`**        | The namesake crate: `cargo install rustviz` installs the `rustviz` CLI, and `rustviz = "2"` as a dependency re-exports `rustviz-lib`. A few lines of glue over `rustviz-cli` and `rustviz-lib`. Published to crates.io as **`rustviz`**. |
| **`rustviz-cli/`**    | The implementation of the `rustviz` command-line interface — `rustviz svg`, `rustviz html`, `rustviz init`. Wraps `rustviz-lib` with file I/O + self-contained-HTML output, plus a one-shot toolchain/plugin bootstrap (`init`). Exposes `rustviz_cli::run()`; its own binary is the same `rustviz` (so `cargo install rustviz-cli` still works). Published to crates.io as **`rustviz-cli`**. |
| **`mdbook-rustviz/`** | An [mdBook](https://rust-lang.github.io/mdBook/) preprocessor. Replaces ` ```rv ` fenced code blocks with embedded RustViz SVGs at build time. Includes a `test-book/` worked example. The full hands-on tutorial that uses it is in a [separate repo](https://github.com/rustviz/tutorial). Published to crates.io as **`mdbook-rustviz`**. |
| **`playground/`**     | The web playground: Actix-web backend + a Vite/React/CodeMirror frontend. Hosted at <https://rustviz.github.io/> with the compile API at <https://rustviz-api-816769776225.us-central1.run.app/>. The same binary works as an all-in-one server for local dev. The per-request Docker sandbox image, deploy artifacts, and security threat model all live alongside it under `playground/`. Not published to crates.io. |
| **`xtask/`**          | Cross-platform driver for `cargo xtask setup` / `cargo xtask uninstall`. Installs the plugin + CLI, builds the frontend, pulls/builds the docker runner image; the uninstall subcommand reverses each step (with optional `--toolchain` / `--target` / `--everything` flags). Replaces the legacy bash scripts so the workspace boots the same way on Linux, macOS, and Windows. Not published. |
| `scripts/`            | `bump-version.sh` synchronizes the version field across all five published crates' Cargo.toml files (and refreshes Cargo.lock); run before tagging a release, see "Releasing" below. `bump-nightly.sh` moves every pin of the nightly toolchain (see [`CLAUDE.md`](CLAUDE.md#bumping-the-toolchain)). `probe-diff.sh` diffs two plugin builds' tooltips over every fixture. |
| `.github/workflows/`  | CI (`build.yml`, which also deploys the compile API), the playground's GitHub Pages deploy (`pages.yml`) and the crates.io release (`publish.yml`). |

---

## Limitations

The [moves lesson](rustviz-plugin/steps/1-membership.md) covers
straight-line free functions over `String`, integers, `f32`, `f64`,
`char`, `bool` and `()`.
It shows moves, copies, calls, reassignments and drops during ordinary
execution. [Nested blocks and shadowing](rustviz-plugin/steps/8-scopes.md)
give each declaration its own column. A direct final `return e;` is
treated like the function's last expression. [Arithmetic and comparisons](rustviz-plugin/steps/9-operators.md)
show where the result goes. A read used only in a calculation or
comparison has no arrow of its own. A compile error gives rustc's diagnostic.

[Shared references](rustviz-plugin/steps/10-shared.md) can be copied
and [passed to a function](rustviz-plugin/steps/11-calls.md).
A dashed arrow starts a borrow. The arrow back shows where it ends.
For a direct argument like `see(&x)`, the borrow ends at a dot on x
when the call returns. String's `len` and `clone` work this way too.
The reference can remain usable until its source moves, changes or goes
out of scope. [Reassigning a reference](rustviz-plugin/steps/68-receipts.md)
can change which object it points to.

A [function returning a shared reference](rustviz-plugin/steps/30-results.md)
can keep several arguments borrowed. In `let r = longest(&x, &y);`, if
both inputs and the output share a lifetime, both x and y must stay
borrowed while the result is needed. The result arrow goes from
`longest` to r. Its hover links the required inputs. A
[lifetime bound](rustviz-plugin/steps/31-bounds.md) can keep both
owners borrowed even when the inputs have different lifetime names.
In [`pair(p, p)`](rustviz-plugin/steps/40-witnesses.md), the hover
points to both occurrences of p even when they borrow one owner.
In a [getter](rustviz-plugin/steps/41-fields.md) that returns
`&self.n`, a dashed arrow connects self to the caller. Hover over it
to see the field name. For a parameter like `p: &mut u8`, read the line at
the point where you want to write through p.

The signature tells us which borrows must last. It can leave open
which place the result points to. In [next_count](rustviz-plugin/steps/56/next_count.rs),
follow the [mutable reference](rustviz-plugin/steps/54-mutable.md)
returned by `slot`. The borrow through `current` ends one line
before the borrow of `total`. Compare [a copied element and a
borrowed slice](rustviz-plugin/steps/55-index.md). Look for
[the same bound at opposite ends](rustviz-plugin/steps/64-ranges.md)
of two slices and see [which inputs a result needs](rustviz-plugin/steps/56-answers.md).
The [combined rules](rustviz-plugin/steps/51-joined.md) explain
why a reference can become unusable after its borrow ends.
If only one arm uses the result, [follow the two ends](rustviz-plugin/steps/63-results.md)
of the borrow of `s` in `optional_print`.
If an arm uses a slice or blocks a later use of a pointer,
look at [which operation matters](rustviz-plugin/steps/64-repairs.md).
In `a_score`, try changing either score before and after
[the copy through `m`](rustviz-plugin/steps/65-copy.md).
Compare a named index with [a choice inside brackets](rustviz-plugin/steps/65-brackets.md).

[Formatting](rustviz-plugin/steps/12-formatting.md) supports direct
calls to `print!`, `println!`, `eprint!`, `eprintln!` and `format!` with
a literal template. In `println!("{x}")` the print call borrows x.
In [`println!("{}", v.len())`](rustviz-plugin/steps/printing-calls.md)
only `len` borrows v. The print call borrows the number it returns.
A calculation such as `println!("{}", x + 1)` is outside this lesson.

[Whole values](rustviz-plugin/steps/13-wholes.md) include tuples, the
program's own structs and enums, `Option`, `Box` and `Vec`. You can move
a value, pass it to a function, return it or borrow it as a whole.
`Box::new(x)` and `Vec::new()` are supported. A triangle marks a drop
that Rust keeps. Moving a value and dropping it are separate questions.
Try the [Ticket example](rustviz-plugin/steps/13/tickets.rs).

When [constructing a whole](rustviz-plugin/steps/14-construction.md),
give every field once. In `let p = Pair(a, b);` both arrows go to p.
A numbered diamond keeps the inputs and result together when another
action comes between them or the result has no new binding. Hover over
the [examples](rustviz-plugin/steps/14/fields.rs) to follow each input.
An [empty vector](rustviz-plugin/steps/15-vectors.md) written as
`vec![]` needs no inputs. Lists with elements and repeat counts are
outside the lesson.

A thick dashed arrow starts a mutable borrow or
[reserves one for a call](rustviz-plugin/steps/16-exclusive.md).
In `v.push(v.len())` follow the reservation, the read and the return
of exclusive access. Try [the same question with an explicit `&mut`](rustviz-plugin/steps/16/reservations.rs).
You can also [lend through a reference](rustviz-plugin/steps/17-reborrows.md)
and see how long the original borrow lasts.

A star by a dot marks a [read or write through a reference](rustviz-plugin/steps/18-dereference.md).
In `*r = y;` the dot is on r's column. The value goes into the
place r points to. What if you pass r itself? Compare
[passing r and passing {r}](rustviz-plugin/steps/19-pointers.md).
Or try `let r = &v; v.push(r.len());` and hover over the
[reservation](rustviz-plugin/steps/19/activation.rs).

In [`s.push_str(&s.clone());`](rustviz-plugin/steps/42-temporary.md)
the clone has its own column. Follow it to the triangle at the
semicolon. The next statement can still use `s`.

The [first branching lesson](rustviz-plugin/steps/21-if.md) covers
unit-valued `if`, `else if` and `else` in functions without references.
[Matching](rustviz-plugin/steps/22-match.md) adds a choice between
literal patterns or fieldless variants, with an optional final `_`.
[Choosing a value](rustviz-plugin/steps/23-results.md) lets each
arm supply a new binding or return a value to the caller.
[A single `if let`](rustviz-plugin/steps/24-if-let.md) can use
one such pattern. [A test for `None`](rustviz-plugin/steps/24/is_none.rs)
leaves the Option in place.
[Calls in a choice](rustviz-plugin/steps/25-calls.md) can borrow
a variable for the call. In [waiting](rustviz-plugin/steps/25/wait_in_arm.rs),
compare the two arms. Can you read `s` while the next argument
is being evaluated? Both borrows end above the join.
[One reference before an `if`](rustviz-plugin/steps/26-ends.md)
can keep a String borrowed until different points on the two legs.
In [lesson](rustviz-plugin/steps/26/on_skip.rs) find the dashed arrow
on the skip. Can you copy `r` below the join? What about after
`push_str`?
[A reference with one supplier](rustviz-plugin/steps/27-suppliers.md)
can have several copies. In [read_again](rustviz-plugin/steps/27/read_again.rs)
compare `let q = &x;` with `let q = r;`. Does the same borrow
end on the skip? In [where_q_came_from](rustviz-plugin/steps/29/where_q_came_from.rs)
point at `x` just above each `if`. Follow the underlines back
from `q` to the borrow. See [reading the links](rustviz-plugin/steps/29-reading.md)
and [checking the first conflict](rustviz-plugin/steps/29-conflicts.md).
[Two fresh borrows](rustviz-plugin/steps/28-fresh.md) can supply
one reference. In [either](rustviz-plugin/steps/28/either_owner.rs)
follow the two tips of the dashed arrow after `show`. Only one tip
belongs to each way. Why can you read `a` just above that call?
[Assigning a choice](rustviz-plugin/steps/29-stored.md) can
drop a previous value. In [replace](rustviz-plugin/steps/29/replace_a_value.rs),
trace the String in `s`. Which leg gives it back?
A thin grey line holds the result of the expression until the
assignment. In [assignment](rustviz-plugin/steps/29/first_receipt.rs)
`s` stays empty, so the grey line fits in its column. In `binding`,
does `s` get its String before or after `b` goes out of scope?
In [flip](rustviz-plugin/steps/29/flip.rs) point at `r` before
each literal and after the assignment. What changes on L12?
See [when a name gets the new value](rustviz-plugin/steps/29-receipts.md).
In [back, close and replace](rustviz-plugin/steps/29/a_column_for_the_result.rs)
point at the grey heading in each function. Why does `back`
need two columns even though it drops no String at the assignment?
In [add_size](rustviz-plugin/steps/29/until_its_turn.rs) follow
the first arrow on L7. Why can `push` reserve a mutable borrow
even though `size` still needs `r`?

[A choice can supply an argument](rustviz-plugin/steps/30-arguments.md).
In [either](rustviz-plugin/steps/30/take_a_choice.rs) both arrows
go to `take`. At the transfer the value leaves its name. The call
waits for the arm to close and for any further arguments.
In [refill](rustviz-plugin/steps/30/refill_argument.rs) can the old
String in `s` still be there when `s` gets `u`?

[A first address](rustviz-plugin/steps/31-addresses.md) can
come from a separate assignment. In [one and two](rustviz-plugin/steps/31/one_or_two_writes.rs)
point at each arrow into `r`. Which left token does it underline?
In which function could you use `r` in a new line inside the arm?

A [temporary tested by its variant](rustviz-plugin/steps/32-tested.md)
has a grey line too when its type needs dropping. In [first](rustviz-plugin/steps/32/two_endings.rs)
both legs end in triangles. Only one drop belongs to each way.
In [second](rustviz-plugin/steps/32/one_ending.rs) both ways
share a single drop. Which one can drop the result before `take`?

A [single wildcard](rustviz-plugin/steps/33-mentions.md) can
mention a name without reading it. In [after](rustviz-plugin/steps/33/already_gone.rs)
the String has already moved. In [before](rustviz-plugin/steps/33/still_needed.rs)
follow the reference instead. When could you borrow `s` mutably?

Try [one possible move](rustviz-plugin/steps/21/perhaps.rs),
[three match arms](rustviz-plugin/steps/22/order_of_arms.rs) or
[three choices in a row](rustviz-plugin/steps/21/successive.rs).
Read left to right between the rings, in source order. Without `else`,
the right leg skips the block. In a `match` follow the order of
the patterns. Take the same leg in every column with those rings.
If no column brings the legs together, look for a
[bare fork](rustviz-plugin/steps/34-joins.md) at the right.
[Which grey lines carry a value?](rustviz-plugin/steps/52-forks.md)
Nothing changes hands on it. It can lead to another one inside a leg.
In [choose](rustviz-plugin/steps/23/choose_one.rs), `z` starts at
a dot on each leg and has just a lower ring. Below that ring, `z`
holds a String whichever way you came.
The stroke below the join answers for all ways through it. A hollow
triangle marks a drop on some ways, a filled triangle a drop on every
way through that dot. Point to a leg to follow it across the columns.
Click or tap to keep the choice. Repeat to release it or press Escape to clear.
A hollow triangle gets a ring if all the selected ways reach the dot
and drop there. The permissions below the join stay the same.
[Printing](rustviz-plugin/steps/39-paper.md) shows all ways again,
even when you have pinned one on screen.
In the book and playground, **Drawing key** shows
[the signs from the drawings](rustviz-plugin/steps/40-key.md).
Compare the ring on a column with the one on the dashed arrow
in [either](rustviz-plugin/steps/28/either_owner.rs).
How many borrows end at `show`?

A line on an arm answers for a new statement in that arm.
Beside the other arm’s code the connection goes pale. At
[the closing brace](rustviz-plugin/steps/35/ink_on_arms.rs)
follow the side of the block where you want to add a statement.
For a call and a choice ending on different lines, see
[which parenthesis closes what](rustviz-plugin/steps/35-with-16.md).
In [messages](rustviz-plugin/steps/22/messages.rs), follow the result
of `start` into a variable borrowed by `exclaim` in the caller.

The [combined rule](rustviz-plugin/steps/36-with-19.md) applies
per function. For example, a call may take a mutable borrow inside
a choice. [A pointer across the decision](rustviz-plugin/steps/70-pointers.md)
can still be needed once both arms have joined.
In [announce](rustviz-plugin/steps/42/read_aloud.rs) the first
`println!` needs `name` only on one arm.
[Printing beside a choice](rustviz-plugin/steps/42-print.md)
explains why the title can change on the other arm.
Compare [if !ready](rustviz-plugin/steps/44/turned_around.rs)
with the ordinary `if`. The [first leg](rustviz-plugin/steps/44-not.md)
still belongs to the first block.
In [cover](rustviz-plugin/steps/45/unkept.rs), which `String`s
does Rust [drop at a semicolon](rustviz-plugin/steps/45-temporary.md)?
In [basket](rustviz-plugin/steps/46/one_item.rs), trace the
[empty vector](rustviz-plugin/steps/46-empty.md) and the item.
One line goes around the block in [perhaps](rustviz-plugin/steps/21/perhaps.rs).
[Which line](rustviz-plugin/steps/47-beside.md) answers just above the closing brace?
[Why skip one function](rustviz-plugin/steps/48-notices.md) beside another with the same `if`?
[What does `!` apply to?](rustviz-plugin/steps/53-sites.md)
[What can follow](rustviz-plugin/steps/49-holders.md) a choice of reference?
[Why can a name help](rustviz-plugin/steps/50-expressions.md) when printing the length of a vector?
In [two_names](rustviz-plugin/steps/43/one_visit.rs), compare
the borrow just above lines 7 and 8. See how the page reader
[checks the answers](rustviz-plugin/steps/43-contract.md)
even when a choice has no action on one arm.
In [copies](rustviz-plugin/steps/36/which_write.rs) neither
`old` nor `copy` is usable after the join.
[Which one can receive a new value?](rustviz-plugin/steps/51-answers.md)
In [joined and assigned](rustviz-plugin/steps/38/after_the_ring.rs)
compare the line of `price` under the lower ring. The two declarations
[end on different rows](rustviz-plugin/steps/38-ink.md).
In [extend](rustviz-plugin/steps/57/receiving.rs), can you still
[call `len` through the reference](rustviz-plugin/steps/57-calls.md)
above `push` on each arm?
In [before_the_last_field](rustviz-plugin/steps/58/products.rs),
follow [both fields](rustviz-plugin/steps/58-products.md) of the
tuple to `pair`. When can you use it?
In [twice](rustviz-plugin/steps/59/letters.rs), `draft` on line 24
means the [third declaration](rustviz-plugin/steps/59-names.md).
Which `draft` reaches `mail`? What can Rust still
[drop](rustviz-plugin/steps/56-drops.md) on line 29?
In [outside](rustviz-plugin/steps/70/base_ends.rs) the name
`p` goes away on line 12. Why is `n` [still borrowed](rustviz-plugin/steps/70-pointers.md)?
In [turn](rustviz-plugin/steps/70/projected_test.rs) the match
copies a number through `p`. Can the borrow end at the test?
How can [one address](rustviz-plugin/steps/28/either_owner.rs)
arrive on either arm and [two loans](rustviz-plugin/steps/66-edges.md)
reach the same call?
Why is the [read on line 9](rustviz-plugin/steps/66/common_reads.rs)
marked on [both visits](rustviz-plugin/steps/66-reads.md)?
In [initials](rustviz-plugin/steps/67/two_strings.rs) which of the
two strings does `r` point to? Try changing either string above the
print and then below it. In
[answer](rustviz-plugin/steps/67/the_other_arm.rs) you know that
`r` points to `b` on line 14. Why would reading it there
[keep a borrow of `a` alive](rustviz-plugin/steps/67-carriers.md)?
In [praise](rustviz-plugin/steps/68/entrances.rs), which borrow
[ends at the switch](rustviz-plugin/steps/68-entrances.md)?
In [choose](rustviz-plugin/steps/68/longer.rs), `best` changes
on one arm. When is `a` free again? Try the commented read in
[two](rustviz-plugin/steps/68/two_intervals.rs). Why can it
[conflict with line 13](rustviz-plugin/steps/68-receipts.md)
even though `p` already points to `b` there?
Two [arms](rustviz-plugin/steps/68/teams.rs) borrow `red`.
How many [return arrows](rustviz-plugin/steps/68-releases.md)
should lead back to it on line 7? Compare `duplicate` in
[several ends](rustviz-plugin/steps/68/several_ends.rs).
In [first](rustviz-plugin/steps/68/direct_order.rs), both arms
go on to the same call. Why are the two arrows back [in this
order](rustviz-plugin/steps/68-picture.md) even though the
borrow of `a` for the first argument has no arrow back?
In [all](rustviz-plugin/steps/68/reserving.rs), which of
`p` and `q` [still needs](rustviz-plugin/steps/68-sentences.md)
`a` when `push` reserves its mutable borrow?
In [mixed](rustviz-plugin/steps/68/on_leaving.rs), `p`
goes out of scope. Why does `a` [stay borrowed for both
names](rustviz-plugin/steps/68-kept.md) even when `y` points to `b`?
In [another_arm](rustviz-plugin/steps/68/competing.rs), which
[choice](rustviz-plugin/steps/68-here.md) accounts for “In this arm”
on L15?
In [owner](rustviz-plugin/steps/68/objections.rs), why
can’t you [read or replace](rustviz-plugin/steps/68-reasons.md)
`book` just before L11? Which answer changes after the call?
In [first_kept](rustviz-plugin/steps/69/first_kept.rs),
why does [a borrow on just one branch](rustviz-plugin/steps/69-witnesses.md)
rule out `show(first);` after L11?

What changes when the reference comes from a call? In
[print_title](rustviz-plugin/steps/75/common_input.rs), `choose`
always returns its first argument. Why must a use of `title`
[keep the second argument borrowed](rustviz-plugin/steps/75-choices.md)?
If both arguments borrow the same `String`, how do you tell
[which borrow ends](rustviz-plugin/steps/71-joined.md)?

Why can `items[0]` work as an initializer and as the object of `&`,
yet still need another rule on the left of `=`? See the
[positions of expressions](rustviz-plugin/steps/75-roles.md).

[Methods that borrow their receiver](rustviz-plugin/steps/methods.md)
include `s.clear()`, `s.insert(0, 'x')` and `s.is_empty()`. Follow the
[two borrows at `clear`](rustviz-plugin/steps/methods/clear.rs).
When `v` holds strings, [`v.pop()`](rustviz-plugin/steps/methods/pop.rs)
gives back a whole `Option<String>`. A [method taking the value
itself](rustviz-plugin/steps/everyday.md) can copy it or move it.
Compare [`unwrap_or` on numbers](rustviz-plugin/tests/book/c6_09_option_unwrap_or.rs)
with [`expect` on a String](rustviz-plugin/tests/book/c9_03_expect_string.rs).

In a [print of several fields](rustviz-plugin/tests/book/c5_01_struct_field_read.rs),
each dashed arrow names the field being borrowed. The username
is still in the struct when printing finishes. Compare
[printing twice](rustviz-plugin/steps/60/field_prints.rs).

Follow the bracket around a [pair of Strings](rustviz-plugin/steps/100/parts_by_arm.rs).
In `choose` each arm takes one of the two. At the end of the
scope, why is the triangle solid if either field could have
moved? Compare the [closing dot in `replace`](rustviz-plugin/steps/100-fields.md).
A field can also have a [number](rustviz-plugin/steps/74-numbers.md) or
[fields of its own](rustviz-plugin/steps/74-paths.md).

A [pattern](rustviz-plugin/steps/110-bindings.md) can give a field
to a new name. In a [match arm](rustviz-plugin/steps/111-arms.md),
when does that name go out of scope? Compare `Some(s)` in
[three functions](rustviz-plugin/steps/131/inspect_option.rs).
Where does the String move? In which function can you
[change it through a reference](rustviz-plugin/steps/131-indirect.md)?
In [label](rustviz-plugin/steps/113/envelopes.rs) a single
pattern copies a number, takes a String and borrows another.
Follow the arrows from `mail`. Which String does Rust still
[drop](rustviz-plugin/steps/113-variants.md) when `mail` is replaced?

Functions using loops, guards, closures or unsupported
macros generally get a notice. Other functions in the same
file can still be drawn. A `// rustviz: skip` on a function leaves out its
drawing. On a `let` it requests omission of that variable. All
variables needed for a surviving explanation stay. On the first line
of a simple helper at the crate root, `// rustviz: hide` can also
omit its code and the ordinary `//` lines immediately above it. One
quiet row identifies each gap. Later lines keep their numbers. When
RustViz keeps a requested helper, it tells the author why. See the [author rules](rustviz-plugin/steps/15-excerpts.md).

See the [full list of known
limitations](https://github.com/rustviz/rustviz/issues?q=is%3Aissue+is%3Aopen+label%3Alimitation)
and the [known
crashes](https://github.com/rustviz/rustviz/issues?q=is%3Aissue+is%3Aopen+label%3Acrash)
(issues labelled `crash`). If you find a program RustViz gets wrong or can't
visualize, please [open an issue](https://github.com/rustviz/rustviz/issues/new)
with the snippet.

---

## Security

The playground compiles untrusted Rust source. It checks a fresh
dependency-free package, as a program for an entry point and otherwise
as a library. It never runs the submitted program. Every request runs
in a per-request sandbox (Cloud Run's `sandbox do` in production, a locked-
down container locally). The full threat model and operator
checklist are in [`playground/SECURITY.md`](playground/SECURITY.md). Report findings to
`comar@umich.edu`.

---

## Contributing

Issues and PRs welcome. Keep each PR focused on a single concern; see
[Building from source](#building-from-source) for setup and tests.
[`CLAUDE.md`](CLAUDE.md) has the project's ground rules (for human and AI
contributors alike): tooltips must be semantically correct, tests must pin
correct behaviour, and known gaps are tracked as issues labelled
`limitation`.

CI also lints the plugin for iteration over a `HashMap` / `HashSet`, whose
order changes from run to run (#211). To run that lint locally:

```sh
rustup component add clippy
cargo clippy -p rustviz-plugin --locked -- -A clippy::all -D clippy::disallowed_methods -D clippy::iter_over_hash_type -D unfulfilled_lint_expectations
```

If the order can't reach the output (a sum, a set union, a lookup), mark
the statement with `#[expect(clippy::..., reason = "...")]`; otherwise sort
first or use a `BTreeMap` / `BTreeSet`.

## Releasing

Five crates are published to crates.io in lockstep, all sharing the
same version:

| Crate                                                            | What it is |
|------------------------------------------------------------------|------------|
| [`rustviz-plugin`](https://crates.io/crates/rustviz-plugin)      | The rustc plugin (binaries `cargo-rv-plugin` + `rv-plugin-driver`). |
| [`rustviz-lib`](https://crates.io/crates/rustviz-lib)            | Rust library: `Rustviz::new(code)` returns the SVGs. |
| [`rustviz-cli`](https://crates.io/crates/rustviz-cli)            | The CLI implementation and a `rustviz` binary (`svg`, `html`, `init`). |
| [`rustviz`](https://crates.io/crates/rustviz)                    | The namesake crate: `cargo install rustviz` for the CLI; as a library, re-exports `rustviz-lib`. |
| [`mdbook-rustviz`](https://crates.io/crates/mdbook-rustviz)      | The mdBook preprocessor. |

Versions follow `vX.Y.Z`; the five crates always release together at the
same version. To cut a release:

```sh
# 1. Bump versions on a branch, open a PR, get it reviewed + merged.
./scripts/bump-version.sh         # next minor, same major
# (or: ./scripts/bump-version.sh 5  to set the minor, v2.5.0 for example,
#  or ./scripts/bump-version.sh 2.1.2  to set a full version)
git checkout -b release/v2.5.0
git add -A && git commit -m 'Bump RustViz to v2.5.0'
git push -u origin release/v2.5.0
gh pr create --fill                # land it on main

# 2. Once the bump PR is merged, tag the merge commit and push the tag.
#    Merging the PR does NOT auto-tag — tagging is a separate, deliberate
#    step so you have a clean "yes, ship this" checkpoint.
git checkout main && git pull
git tag v2.5.0
git push origin v2.5.0
```

The pushed `vX.Y.Z` tag triggers
[`.github/workflows/publish.yml`](.github/workflows/publish.yml), which
verifies all five manifests pin the tag's version and then publishes
them in dependency order (`rustviz-plugin` and `rustviz-lib` first,
then `rustviz-cli` and `mdbook-rustviz`, and `rustviz` last since it
depends on `rustviz-cli`). A `CRATES_IO_TOKEN` repo
secret with `publish-new` + `publish-update` scope on those five crate
names is required.

## Credits

RustViz is a project of the
[Future of Programming Lab](https://web.eecs.umich.edu/~comar/) at the
University of Michigan. The plugin is built on
[`rustc_plugin`](https://github.com/cognitive-engineering-lab/rustc_plugin) /
[`rustc_utils`](https://github.com/cognitive-engineering-lab/rustc_plugin)
by [Will Crichton](https://willcrichton.net/), and ports several
MIR / borrow-fact helpers from
[Aquascope](https://github.com/cognitive-engineering-lab/aquascope)
(another visualization tool for Rust) by
[Gavin Gray](https://gavinleroy.com/).

## License

[MIT](LICENSE).

## Citing

If you use RustViz in academic work, please cite the
[VL/HCC 2022 paper](https://web.eecs.umich.edu/~comar/rustviz-vlhcc22.pdf).
