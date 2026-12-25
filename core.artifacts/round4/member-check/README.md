# A field and its variant

A closure can own an intact `Option<String>` while a sibling field has already moved. The Option is dropped for certain. Its String payload drops only on the Some path. The old event check compared the sentence about the Option to the instruction for that String. It also looked for the enclosing object instead of the field's own column.

The revised check requires both places. The existing independent drop check matches the discriminant, the compiler drop instruction and the initialized move paths at every relevant entrance. The event check also requires a normal post-elaboration drop of exactly that payload tied to the same instruction and basic block. Only with that evidence can the field be named and its own drop be certain. A way which can skip the entire operation still needs conditional wording.

I drew the programs at 5e2574198 and ran both versions on the identical saved panels. The 4,706 main pages gave exactly the same counts. There were five affected field events on one of 71 rare pages, and 26 on 21 of 460 focused pages. These sets overlap. Each affected event produced two objections before. Those are the only counts that changed besides the new confirmations. Both checks now report zero errors across these sets. These results cover the event and drop checks alone.

The [counts](counts.json) and compressed results preserve both readings, including old objections. The extra 460 are the union by source name of the three intact-field samples used earlier. From the repository root, run these on saved pages with checks enabled, in one Steve allocation. For the last two commands `sample` must contain `p_003589` and `closure_0_6`.

```sh
tools=core.artifacts/tools
python3 -IB "$tools/event_coverage.py" "$sample"
python3 -IB "$tools/drop_paths.py" "$sample"
python3 -IB "$tools/member_controls.py" "$sample" event-controls.json
python3 -IB "$tools/intact_negative.py" "$sample" "$sample" drop-controls.json
```

The event reader caught all 13 alterations and accepted the unchanged example. The independent drop check caught all nine of its alterations and accepted both unchanged examples.
