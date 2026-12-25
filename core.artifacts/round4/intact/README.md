# A moved sibling and an intact enum

All 231 small programs now draw. The previous core stopped on 48. The two [generated](p_003589.rs) [programs](p_000678.rs) that prompted the change have an `Option` on every path to one specific exit, although a different part of the same closure has moved. Rustc accepted all 53 expected uses in the [86 checks](insertions.json.gz) and refused the other 33 with E0382 on the inserted use.

## The two dots

* [Early return](p_003589.png). On L11 the closure gives the first tuple field to `sink`. On L18 it still has an entire `u`. Replacing `u` on only one branch leaves either a fresh `Option` or the original `None`. The new dot is on the closure's `u` at `return`. Its hover says “The Option it owns is dropped here.” On the successful pattern path, borrowing `u` after the pattern gives E0382 and borrowing `le2` succeeds. The caller's `u` still says it moved into the closure on L10.
* [Ordinary exit](p_000678.png). After the move in `Some(x)`, borrowing `p` just before the assignment on L23 fails. Borrowing `p` at the closing brace on L29 succeeds. The paths that skip the assignment also skip the move. The added claim on the closure's `p` names an `Option`. This was the only changed claim in 176 previously drawn pages selected for relevant destruction patterns. The early-return example was the 177th page. It previously stopped.

Rustc can lower a single drop into several instructions that depend on the variant. The checker retains each instruction, its target, the incoming move paths and the tags on each enclosing enum. If a field is complete on every selected entrance, the instructions for its payloads explain one drop of the field. An enclosing variant test would itself need proof, so this rule only takes a prefix consisting of fields. When a variant is known and a sibling has moved, only surviving fields qualify. On replacement the owner in the evidence is the place being replaced, which can be one field of a partly moved closure.

A new assignment erases old tag knowledge. On mixed paths the checker first uses a direct discriminant test when it separates the alternatives. When one incoming path instead has a fresh value, the same search for two paths used for moves and loans can locate the written fork between the original tested value and an input admitting another tag. The [regressions](../../../rustviz-plugin/tests/rare/intact_drop_fields.rs) include a guard and a second test nested inside `Some`.

## Checks and failed trials

| Set | Drawn | Drop events checked on dots | Errors in final check |
|---|---:|---:|---:|
| [Focused examples](examples.json.gz) | 53 of 53 | 59 | 0 |
| Selected from the earlier runs | 177 of 177 | 321 | 0 |
| [Generated variations](../../tools/intact_cases.py) | 231 of 231 | 437 | 0 |

The sets overlap. The [results](results.json) include their keys, the changed claim and unit test counts. The [compiler evidence](evidence.json.gz) includes the concerned dots, source pieces, original drop sites, incoming states and lowered instructions for eight programs. The [probe script](../../tools/intact_probes.py) uses separate copies and asks rustc for metadata only. An earlier loop control moved its replacement on multiple passes and rustc refused it. It is outside the 53.

1. The [first change](trial-errors.json.gz) restored the captured `Option` but left a three-variant case unsupported. Correcting replacement left 19 stops out of 231. They included an assignment on the other side of a guard and a surviving field whose variant was known at just one exit.
2. With all 231 drawing, [72 checks on 42 pages](early-owner-errors.json.gz) still found the partly moved parent recorded for an intact field replacement. The corrected dump queries the place the replacement destroys. The [check](../../tools/drop_paths.py) also requires a tracked rustc drop of that place, initialized with no missing descendant, and the matching lowered instruction. It checks the field and the raw payload separately. The [negative controls](../../tools/intact_negative.py) accepted both unchanged examples and caught all nine alterations.
3. A trial that removed the direct discriminant proof still drew the pages but picked an enclosing `for` as the witness for a `match`. The existing guard test rejected it. Keeping the direct proof restored the correct witness. The final plugin run passed 232 tests, with three helper tests ignored.
