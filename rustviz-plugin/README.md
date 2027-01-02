# rustviz-plugin

The compiler-integrated heart of [RustViz](https://github.com/rustviz/rustviz).
This `rustc_private` plugin checks straight-line moves, copies and borrows
against rustc. It emits two SVGs, their height, an inventory of the functions
in the selected file and any notices as one JSON object for
[`rustviz-lib`](https://crates.io/crates/rustviz-lib). Built on Will
Crichton's [`rustc_plugin`](https://crates.io/crates/rustc_plugin) /
[`rustc_utils`](https://crates.io/crates/rustc_utils) crates (same
family as Flowistry / Aquascope).

These clients use the same plugin.

- the **`rustviz` CLI** in [`rustviz`](https://crates.io/crates/rustviz) (`rustviz svg foo.rs`, `rustviz html foo.rs`),
- the **`mdbook-rustviz` preprocessor** in [`mdbook-rustviz`](https://crates.io/crates/mdbook-rustviz) (` ```rv ` fenced blocks),
- the **playground** at <https://rustviz.github.io/> (source in [`playground/`](https://github.com/rustviz/rustviz/tree/main/playground)), or
- the **`rustviz-lib` Rust library** in [`rustviz-lib`](https://crates.io/crates/rustviz-lib).

Each of those routes calls into the binaries this crate produces
(`cargo-rv-plugin`, `rv-plugin-driver`).

## What the page covers

This lesson shows calls, moves, copies, reassignments and drops for
`String`, [integers, `f32`, `f64`, `char`](steps/7-scalars.md), `bool`
and `()`. It tracks [whole values](steps/13-wholes.md) including tuples,
local structs and enums, `Option`, `Box` and `Vec`. Follow the inputs of
[a constructor](steps/14-construction.md) or start with an
[empty vector](steps/15-vectors.md). In [a list](steps/20-lists.md)
such as `vec![a, b]` each name supplies a separate position.
[References in a list](steps/20-borrowed-lists.md) can keep several
owners borrowed. Compare the lines of a and b in
[add_a_book](steps/20/lists.rs) before and after `v.len()`.
In [a repetition](steps/20-repetition.md), compare `vec![word; 3]`
with `vec![word; 0]`. Both take word, even though the second
list is empty. In [first_number and show_list](steps/20/lists.rs)
follow the loan through [the brackets or the choice](steps/20-joined.md).
See also [the 19 Book examples with lists](steps/20-book.md).

The lesson also covers [immutable references and their copies](steps/10-shared.md),
[borrowed arguments](steps/11-calls.md), [formatting](steps/12-formatting.md),
[printing whole values](steps/15-printing.md),
[mutable borrows in calls](steps/16-exclusive.md)
and [local reborrows](steps/17-reborrows.md). Try
`change(&mut text)`, `text.push_str("!")` or `values.push(values.len())`.
A thick dashed arrow starts a mutable borrow or reserves it for a
call. In [leave_space](steps/16/reservations.rs), hover over the
double line for `words` just above line 11. Can you still read
`words` while `push` waits?

With `r: &mut String`, compare `let q = r;` with `let q: &mut String = r;`.
The first moves the reference. The second borrows through it. You
can use r again after q's last use in the second example. See
[the two timelines](steps/17/handoff.rs).

A star on a dot shows an [access through a reference](steps/18-dereference.md).
In `*r = y;`, the star is on r's column. The value of y goes into
the place r points to. The triangle inside that dot means Rust drops
the previous value first. Compare [two replacements](steps/18/through.rs)
and try [a copy through r](steps/18/copy_out.rs). In the
[swap](steps/19/swap.rs), follow the thin arrow from star to
star on line 5. The number is copied and both references stay
where they are.

The [pointer examples](steps/19-pointers.md) include `let q = &*r;`,
`r.len()` and `println!("{r}")`. Compare [passing r and passing {r}](steps/19/braces.rs)
in a call that takes a mutable reference. In `let r = &v; v.push(r.len());`,
hover over the reservation to see [why r can still be used](steps/19/activation.rs).

A [method](steps/methods.md) can borrow the receiver, as in `s.clear()`,
or [take it by value](steps/everyday.md), as in `item.unwrap_or(0)`.
In [`println!("{}", v.len())`](steps/printing-calls.md) the borrow
of v ends when `len` returns. Try changing v in the next argument,
as in [`again`](steps/everyday/measure.rs).
For [a calculation or a temporary](steps/20-printed-values.md),
compare `println!("{}", book.len() + 1)`, `println!("{}", book.clone())`
and [printing a list directly](steps/20/display_lists.rs).
A [comparison](steps/20-comparisons.md) such as `first == second`
borrows two Strings. Try moving both of them into a list afterwards.
When [the variables are references](steps/20-comparing-references.md),
the comparison can borrow each variable and keep the original
borrows alive too. In [earlier_title](steps/20/lists.rs), why does
the borrow of b end before the borrow of a?
With [a borrow of the contents](steps/20-call-conversions.md),
compare `first + &last` with `first.push_str(&last)`.
Both borrow last. Only the first takes ownership of first.
In [sort_titles](steps/20/borrowing_contents.rs), sorting the list of
references needs both books until the call returns.

[Compare two functions named `drop`](steps/19/which_calls.rs).
The standard `drop` gets an explanation. A call to the lesson's own
`drop` can have a drawing. The same example compares `vec![]` with
a list of elements.

Follow [inherent functions such as P::new](steps/33-associated.md),
[methods with a shared receiver](steps/39-methods.md),
[functions returning shared references](steps/30-results.md) with
[lifetime bounds](steps/31-bounds.md) and [static inputs](steps/35-constraints.md), plus
[shared String slices](steps/32-slices.md), [slices through a saved
reference](steps/38-views.md) and [conversions from
`&String` to `&str`](steps/34-coercions.md).
Explore the alternatives of an
[if](steps/21-if.md) or [match](steps/22-match.md). See how a caller can
[borrow the result of a choice](steps/36-joined.md). For an
[unused reference](steps/37-unused.md), hover over the call's ƒ.
Compare [the end of a borrow with the loss of a returned reference](steps/51-joined.md)
when a call needs two inputs. Follow [a slice through trim and len](steps/52-trim.md)
when no name is given to the slice. Compare
[the two paths in longest](steps/53-choices.md) with its caller.
Each path returns one address. A use of the result can keep
both arguments borrowed. In [next_count](steps/56/next_count.rs),
a [mutable result](steps/54-mutable.md) and a reborrow last
through different lines. Compare [copying a number and keeping
an element reference](steps/55-index.md).

RustViz compiles the example without running it. Read each operation
on the assumption that execution reaches it and each result on a normal
return. You can follow a [getter returning a field as a slice](steps/50-field-slices.md).
Compare [two getters](steps/57-getters.md) that select the same field
and keep different arguments borrowed. Other field access and features
beyond the lesson get a notice. Its neighbors can still have timelines. Use `// rustviz: skip`
to leave out a function's drawing. On a `let`, the directive asks
to omit its variables when every other drawing can still be read.
Use `// rustviz: hide` on the first line of a [simple helper at
the crate root](steps/19-hide.md) to leave out both its code and
drawing. Consecutive ordinary `//` lines immediately above the helper
leave with it. A blank line separates a note you want to keep.
One row identifies each gap. Later lines keep their numbers.
If a name could be ambiguous, including in code removed by `cfg`,
RustViz keeps the helper and tells the author why.
See the [rules for excerpts](steps/15-excerpts.md).

Start with [membership](steps/1-membership.md), then [follow each value](steps/2-values.md),
[compare the instructions](steps/3-instructions.md),
[draw the transfers](steps/4-page.md) and
[check the delivered panels](steps/5-delivery.md). The
[comparison argument](steps/15-checks.md) lists what each reading
establishes and what they share. See [which answers the page reader
derives](steps/19-answers.md) for the checks on every place where a
statement fits. For a returned reference the reader also checks
[which arguments the result needs](steps/56-answers.md) and
where the reference goes. [Source and arrival](steps/source-and-arrival.md)
covers the commands, book and playground.

## Installing

The standard install path is via the `rustviz` CLI's bootstrap, which
also installs the matching nightly toolchain:

```sh
cargo install rustviz
rustviz init
```

To install from source, from this directory of a
[checkout](https://github.com/rustviz/rustviz):

```sh
rustup toolchain install nightly-2026-05-01 \
    --profile minimal \
    --component rust-src,rustc-dev,llvm-tools-preview
cargo install --path . --locked
```

Working on RustViz itself? See [Building from
source](https://github.com/rustviz/rustviz#building-from-source) in the
main README.

## Usage

Run `cargo rv-plugin` in a crate directory (a lib crate with `src/lib.rs`,
or a bin crate with `src/main.rs`). By default it visualizes the crate
root, the file rustc compiles as `src/lib.rs` or `src/main.rs`.

To visualize another file of the crate, name it with `--file`, relative to
the crate directory:

```sh
cargo rv-plugin --file src/shapes.rs
```

The file must be compiled by the selected crate. A unique library
target takes precedence over a unique binary. If several candidates
remain the plugin reports the ambiguity. A failed build produces no
page. With `--write-to-cwd` the plugin saves `vis_code.svg` and
`vis_timeline.svg` beside the selected source and prints notices on
standard error. Without that switch the result goes to standard output.

## Inspect a decision

| Command | Result |
|---|---|
| `cargo rv-plugin --lesson membership` | One decision per function, including reasons and sites |
| `cargo rv-plugin --lesson values` | The decisions plus proposed histories |
| `cargo rv-plugin --lesson checked` | The histories with the result of checking each against compiler instructions |
| `cargo rv-plugin --lesson page` | The same checked page as `cargo rv-plugin` |

The old `RV3_FACTS` dump and `vis_facts.json` are retired. The
[wire format](docs/element-ids.md) describes the new inventory,
history and SVG fields. Identifiers are local to one output.

## If verification fails

A failed compiler comparison stays visible in the inventory. If a
single drawing fails, RustViz names the function in a notice, reports
the error on standard error and [checks the page again](steps/19-errors.md)
without that drawing. A verified page exits successfully. Set
`RUSTVIZ_STRICT=1` to fail the command on any such internal error.
A failure of the whole page always stops publication.

Report a failure with the source, toolchain and command. For the
original panic diagnostics when debugging the plugin, set
`RUSTVIZ_DEBUG=1` or `RUST_BACKTRACE=1`.
