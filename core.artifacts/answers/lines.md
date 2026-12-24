# Lines at insertions

The question is whether rustc accepts the use immediately above a given row. For example, a use inserted before `} else {` runs inside the first arm. After a final `match` the same question sees the joined state, even if only one arm extends to the last line of the source.

Two copies locate the questions. One contains a wildcard binding for each name. It stops after expansion and name resolution. Rustc reports the actual local in each expression as `Res::Local`. A declaration key consists of the defining body and ordinal of its binding pattern. Wildcards add no binding patterns. The other copy has zero-argument marker calls alone. A marker supplies the body, arms and adjacent instructions. Keeping these copies separate matters. Borrow checking an added use can extend the range of a loan. The drawn program has neither change. Its columns carry the same declaration keys, including captured roots in inner bodies.

[The checker](../tools/at_binding.py) reports both comparisons. It counts questions about different declarations or bodies separately. It does not remove a conflict for pointing to a different instruction, arm or kind of row. For each operation a restriction can contradict the reply. For a refused read there can also be no explanation. The counts of compiler flags describe some of the same operations as the wording counts.

| Count | [Before](lines-binding.json) | [After](lines-boundaries.json) |
| --- | ---: | ---: |
| Questions with a solid line on the same binding | 144,954 | 145,716 |
| All wording conflicts by spelling | 648 | 511 |
| All refused reads without a restriction by spelling | 401 | 65 |
| Wording conflicts on matching bindings | 152 | 15 |
| Refused reads without an explanation on matching bindings | 345 | 9 |
| Flag conflicts on matching bindings | 2,410 | 883 |
| Of these, inserted move meets itself in a loop | 784 | 793 |

The drawing takes lexical boundaries from HIR and maps them to the MIR instruction where the statement could stand. It uses the entry of the following statement, the implicit unit result before scope cleanup, or the exit of a tail expression. The same state supplies the brush and the words. [Changes in coverage](lines-coverage.json) count every earlier conflict again, including the two for which there is no longer a solid line. The [comparison](../tools/answer_delta.py) also counts six newly visible conflicts.

## Which place is restricted?

A limit shown on the line of a reference may be on what the reference points to. The [first probes](through.json) include both assignments. In seven cases rustc lets the reference itself be replaced and reports E0506 for an assignment through it. The lines now take their subject from the corresponding entry in rustc’s borrow set. They say “what r points to”. [The original check](place-lines.json) continues to count the same 15 and 9, including those seven. It asks only about the column.

[The additional check](../tools/subject.py) spells the named subject as a Rust expression and queries rustc about it at the same insertion. The [1,656 replies](subjects.json) include 504 new queries. At 503 occurrences of fields and 211 of referents, reading and trying to borrow mutably gave the predicted answers. There are 228 assignment questions about shared loans. All were refused at the insertion. For 34 of the other questions, [the specific reason was E0501](subjects.jsonl). In every one of them the diagnostic names unique access by a closure. These count separately from E0502 and E0499.

The check could not spell 208 places, could not match 640 bindings and lacked a comparison for one program. A place with the same spelling as the column is already in the main check.
