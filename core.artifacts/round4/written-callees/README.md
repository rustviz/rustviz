# Evidence before changing call names

[The examples with complete programs](automatic.md) went to the coordinator before choosing names for adjustments. The 37-rule run found 3,967 names in 1,670 programs. [Individual findings](names.json.gz) include both explicit and implicit operations. The decision in note 76 is to name the written receiver of the adjustment, keep the loan and its real end, use the written sign for an operator and say “the call” for a called function value or closure.

## What changed with closures

The 49-rule column-subject count rose from 6 to 261 and the 37-rule count from 6 to 190. The 49-rule [header evidence](header-evidence.json.gz) and [counts](headers.json) separate 255 closure headers from six earlier warnings elsewhere. The sentence says that the place cannot be moved out through the closure. The rule compares the name after “through” to the column. The subject is the place before “can't”. In all 255 cases the typed target equals the column, the closure argument is local 1, the dereference and field select a compiler capture, and the root is written in the source.

There were 44 new warnings that a column has no written name. These comprise 41 descriptions of what a reference points to, one transitive reference and two descriptions of the value inside a box. The root is written in each case. The reader looked for the entire description as a Rust identifier. Both original counts are retained here. The [holder investigation](../closure-rights/README.md) covers the rise from 12 to 26, including 19 edits that change the capture.
