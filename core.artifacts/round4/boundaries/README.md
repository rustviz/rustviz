# One outcome at a scope boundary

The [comparison](evaluated-effects.json) with 60i changes 161 event results on 38 pages out of 4,706. Only leaving scope changes. Every compiler point, operation, mark and stroke is accounted for. The old arrows stay as they were.

With `if let Ok(s) = call() { drop(s) }` the scrutinee can lose its payload or need its destructor. The drop ladder has a different instruction on each way. The instructions can belong to different operations even when they share the closing brace. A dot at the common end has to give the conditional answer. At two separate dots each has to keep its own outcome.

The checker proves the choice for competing outcomes in the same scope before the drawing places anything. The drawing knows which visits actually reach a dot. [The independent comparison](exit-projection.json) found 36 groups sharing a dot and 36 with separate dots. It inspected the instruction keys, branch points and incoming flags and checked every result. The complete records are [here](exit-projection.json.gz).

[The earlier search](shared-ends.json) caught 52 pairs of claims on one source row. Of these 35 had a common end and now give the conditional result. Fifteen have different jumps on distinct pieces and one pair has distinct assignments. One more needs work. In the loop with the guarded `Some(word)` a false guard can reach `continue` even though a cleanup has the span of the preceding `break`. Its written jump is still wrong.

[82 compiler probes](fixture-probes.json) include the accepted controls and 27 rejections. The [same eight pairs](format-pairs.json) retain the two reported differences. All 202 active plugin unit tests passed, with three helper tests ignored. In the additional controls 316 of 318 drew. Two newly added nested patterns fail in the choice for a conditional drop. The first invocation of the negative controls used an empty output directory. I drew those pages, ran it again and checked [the rejections](evaluation-controls.json).
