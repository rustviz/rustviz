# Plugin fixture corpus

The installed plugin compiles each Rust input as an edition-2024 library.
The integration tests never run the examples. After a plugin change, install
the matching binaries and run the library checks from the workspace root.

```sh
cargo install --locked --path rustviz-plugin
RV_RUNNER=local RV3_ORACLE=1 cargo test --locked -p rustviz-lib -- --nocapture
```

## Coverage

[corpus.rs](../../rustviz-lib/tests/corpus.rs) discovers every Rust file
here and under `edition2024`, [known_bugs](known_bugs) and `geometry_1907`.
It also builds the inline examples and transformed variants. The
[Book](book) and [issue](rv3_issues) suites use the same
[page checks](../../rustviz-lib/tests/common/page.rs). A crash, a compiler
disagreement or an unexplained omission fails the suite. There is no
expected-failure list.

The [first lesson](../steps/1-membership.md) handles simple moves and
copies. An example about loans or branches may produce only source and
a notice. This checks how the reader learns of the omission. It cannot
establish the truth of the historical loan or branch assertions. The
previous tests and tables remain available in the base revision.

The tests read the public XML, inventory, notice groups, mark identities,
source text and evidence ranges. With `RV3_ORACLE=1` (also `RV_ORACLE=1`),
they ask rustc about each [offered gap](../steps/2-values.md#read-a-gap)
with separate shared and mutable uses. For [references](../steps/10-shared.md) they also insert a use by value. The [delivery check](../steps/5-delivery.md)
also runs in the plugin on every page, independently of these tests.

## Reproducing a failure

* `RV_INVARIANTS_ONLY` accepts comma-separated name prefixes for the main
  file collection. `RV_INVARIANTS_EXTRA` adds Rust files from a directory.
* `RV_BOOK_ONLY` and `RV3_ISSUES_ONLY` select prefixes in their own suites.
  CI sets `RV3_ISSUES_STRICT=1` to require the whole issue collection.
* `RV_JOBS`, `RV_BOOK_JOBS` and `RV3_JOBS` set the respective worker limits.
  `RV_ORACLE_VERBOSE=1` prints the accounting for each successful input.

Put the reproduction next to similar fixtures. For a specific claim,
add an assertion for the correct result and reject the original mistake.
Include an example that must draw when testing a boundary. A blanket
refusal can hide a wrong statement.
