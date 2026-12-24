# Independent reader

`reader_check.py` is an unmodified copy of the first complete reader from j7729-g1, supplied in note 60. It reads the rendered pages independently of the compiler event dump. `rules.txt` preserves all 37 names from that report, including the rules with zero findings. [The counter](../tools/reader_round.py) compares the script byte for byte to that snapshot and measures both cases and programs for each rule. Each full round runs on its translated pages with `--rustc-sample 4000 --seed 42 --summary`. The samples are predictions of compiler behavior, separate from the deferred human review. A finding can be a page error, a rule error or a question requiring more evidence. See [the first comparison](../round4/container/reader.md).

## The new approved wording

For the runs beginning with written43b, use [reader_current.py](../tools/reader_current.py) to make the two working copies from these archived readers. It replaces only the grammar entries for the four shared loans, fixed bindings and the guard restriction, along with three diagnostic messages quoting that fixed-binding wording. `reader_round.py` requires the archived script to match the supplied one and the active copy to equal the result of these substitutions byte for byte. The stored checksum is that of the script used. The number of rules and every prediction rule stay the same.

For written44b and later, set `RV_READER_73=1` both when preparing the scripts and when running the checks. This adds exactly the four approved kind-11 replacements following the [source census](../round4/closure-rights/stores.json). `RV_READER_72` still names the output directory. The old grammar remains reproducible by leaving the new switch unset.

## Fourth independent reader

[The fourth reader](v4/reader_check.py) is the unmodified copy from j7729-g1 used for [the extra run on 57b](../round4/arm-starts/reader4/README.md). SHA-256 is `ecfbbaf57dab455ba23a3774f8c0dc341cf564ceef5b13292d20983a9f1e8631`. Keep the earlier readers running too. Their counts help compare successive versions.

Use a round directory `PAGE` with its `translated` directory, `sources.json` and results from the earlier readers. Use a fresh path for `PAGE/reader4-cases`. The following commands run in one Steve allocation with the pinned compiler on PATH. `TARGET` is the output directory.

```sh
mkdir -p "$TARGET"
python3 -IB core.artifacts/tools/prediction_controls.py > "$TARGET/controls.json"
python3 -IB core.artifacts/tools/direction_controls.py > "$TARGET/causes.json"
python3 -IB core.artifacts/tools/reader_errors.py "$PAGE/reader4-cases" "$TARGET" \
    "$PAGE/translated" -j "$STEVEDORE_THREADS" --rustc-sample 41000 --all-rustc \
    --seed 42 --summary --stats-out "$TARGET/reader4-stats.json" \
    -o "$PAGE/reader4-findings.jsonl" 2> "$TARGET/reader4-summary.txt"
gzip -cn "$PAGE/reader4-findings.jsonl" > "$TARGET/reader4-findings.jsonl.gz"
python3 -IB core.artifacts/tools/direction_replay.py "$PAGE" "$TARGET"
python3 -IB core.artifacts/tools/collection_controls.py > "$TARGET/collection.json"
python3 -IB core.artifacts/tools/reader_interruptions.py "$PAGE" "$TARGET"
```

[The observer](../tools/reader_errors.py) calls the reader's own group evaluator and returns its original answers. It saves a copy of the compiler diagnostics, compiles the original program as a control and runs a second copy of each probe on a branch that cannot rejoin. The count of requests must match the reader's decisions plus its skips. Results from the extra compiles never enter the independent reader's counters. [Capture comparisons](../tools/direction_replay.py) use the same debug binding in the same MIR closure on either side of an insertion. A reference to a closure in a caption is insufficient evidence.
