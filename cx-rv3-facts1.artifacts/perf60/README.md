# Repeating the budget investigation on Linux

Use a checkout with the base object `894e054a2a5f60bde60e627982c9189f71c7ec98`, the specified nightly, and the locked dependencies in Cargo's cache. From the checkout root, set `A=$PWD/cx-rv3-facts1.artifacts`. Use separate writable directories on disk for the two experiments. The first creates the directory named in its argument.

```bash
bash "$A/phase60.sh" "$RUNDIR/compare-phases"
bash "$A/pins60.sh" "$RUNDIR/compare-work"
```

`cp45.patch.gz`, `cp59.patch.gz` and `cp60.patch.gz` contain the Rust plugin and library source changes for those checkpoints from the base object. There are no manifest changes. The two scripts produce disposable source copies without a Git store. Their probes stay out of the production build. The ordinary release gate runs `cargo test --locked -p rustviz-lib --test render_budget -- --nocapture` with the installed plugin first on PATH.

## Timings

`raw60.py` makes a fresh single user crate per invocation from `shapes/cr_p27_big.rs`. Its space-separated output gives build tag, mode, CPU and wall seconds, stdout SHA256, bytes and peak RSS in KiB where available. It checks the compiler exit, whether hover text was produced and whether Brief text occurs in the requested mode. The CPU measurement sums child user and system time and checks it against wait4. `timing60.py` checks the hashes within each mode and reads the phase timestamps in the driver from `/proc/self/stat`. The host's clock tick length determines their resolution. The model and tooltip costs exclude the unrelated startup costs of cargo and rustc. The rows partition elapsed CPU as follows.

* `solve.facts` covers full and modified-input Polonius solves during extraction. `facts` is other work in extraction. `table` builds the state table.
* `model` measures building the drawn body. `paint` covers rendering from that model.
* `solve.tooltip` is Polonius during the final text pass. `tooltip` is other work in the legacy or V2 pass. `other` includes process launch, compilation outside the plugin stages, surrounding setup, freezing and serialization.
* `solves` gives the counts during extraction and during the tooltip pass. The large fixture has one body. Times fluctuate with host load and frequencies, including CPU seconds. Neither this run nor the gprofng profiles change a pass criterion.

## Work counts and cross-checks

`pins60.sh` uses the first four repetitions and final print from the same fixture. The counted driver must select the row once per sample, build one table per place in this fixture with no branchless early exits, and solve twice. A modified loan set for untracked loans needs its own solve. The verifier must still inspect the original per-point Polonius relations. The two negative runs use CP16. The two positive runs use the CP60 source.

The positive driver also checks the indexed set of initializations against scanning all ever-initialized paths at the cut. It compares each queried block entry slice with a scan of every reaching definition and compares the complete use and store maps against the original work lists. The five additional Rust programs exercise loops, divergent branches and partial moves. The counts after each file record places, samples, row computations, cell table builds, point lookups, initialization comparisons, entry slice comparisons, optimized queue visits and original queue visits in that order.

The unit test `same_thread_render_and_session_guard_cleanup` removes all issuances after finding a live loan in rustc's input. It checks the modified query independently and requests the untouched input again. Only V2 should retain it across calls. Both the original and new assertions must hold. The separate rustc event export and final SVG reader do not consume the cache.
