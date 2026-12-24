# Independent reader

`reader_check.py` is an unmodified copy of the first complete reader from j7729-g1, supplied in note 60. It reads the rendered pages independently of the compiler event dump. `rules.txt` preserves all 37 names from that report, including the rules with zero findings. [The counter](../tools/reader_round.py) compares the script byte for byte to that snapshot and measures both cases and programs for each rule. Each full round runs on its translated pages with `--rustc-sample 4000 --seed 42 --summary`. The samples are predictions of compiler behavior, separate from the deferred human review. A finding can be a page error, a rule error or a question requiring more evidence. See [the first comparison](../round4/container/reader.md).

## The new approved wording

For the runs beginning with written43b, use [reader_current.py](../tools/reader_current.py) to make the two working copies from these archived readers. It replaces only the grammar entries for the four shared loans, fixed bindings and the guard restriction, along with three diagnostic messages quoting that fixed-binding wording. `reader_round.py` requires the archived script to match the supplied one and the active copy to equal the result of these substitutions byte for byte. The stored checksum is that of the script used. The number of rules and every prediction rule stay the same.

For written44b and later, set `RV_READER_73=1` both when preparing the scripts and when running the checks. This adds exactly the four approved kind-11 replacements following the [source census](../round4/closure-rights/stores.json). `RV_READER_72` still names the output directory. The old grammar remains reproducible by leaving the new switch unset.
