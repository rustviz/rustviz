# Rust Book corpus

127 short programs in the style of *The Rust Programming Language*
(chapters 4 to 15, plus extras). The test is `rustviz-lib/tests/book.rs`.
Its `BOOK` table says what each page must tell the reader. Every claim was
reviewed by hand against real Rust semantics.

File names start with the probe id (`c4_09`, `m_13`, `x16`, ...) that
issues and PRs cite. `c<N>` is Book chapter N, `m_` is misc, `x` is crash
minimizations and controls. Don't renumber or rewrite a program, since that
breaks those references. Add a new file instead.

## An entry

- `says`: a mark, as the start of its `data-rv-id` (`"s1>s2@L4:arrow"`), and
  a sentence its tooltip must contain.
- `no_drop`: a scope end where no destructor runs. Its tooltip must not say
  that one does.
- `never`: a false sentence a page once showed, with the part of the mark's
  id it is false on (`"@L3:"`, or `""` for anywhere).
- `known_wrong`: a false sentence a page still shows.

The test also fails when a program doesn't render, a panel is not valid SVG
or draws outside itself, a tooltip is empty, an entry and a file don't match,
or a `known_wrong` sentence is gone.

## When a page changes

1. See what the plugin prints now:
   `RV_BOOK_DUMP=/tmp/book RV_BOOK_ONLY=c4_09 cargo test -p rustviz-lib --test book`
   writes `/tmp/book/c4_09_first_word_str.txt`, one `L<line> <text>` per
   tooltip.
2. Decide from the program, not from the page, what is true at the mark. Then
   change the entry. Don't copy a new sentence into the table before you have
   checked it.
3. When a false sentence is gone, move it from `known_wrong` to `never` and
   add the true one to `says`.

The test runs the installed plugin (`cargo rv-plugin` on PATH), so
reinstall after plugin changes: `cargo install --locked --path rustviz-plugin`.
`RV_BOOK_ONLY=c4_,m_1` runs only the programs whose id starts with one of
those prefixes; `RV_BOOK_JOBS` sets the number of parallel runs (default: the
number of cores).
