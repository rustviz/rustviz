# What reached each place

The [agreed list](../../../../rustviz-plugin/words/wordings.md) now has 24 kinds and 93 forms. A Copy argument is copied into the parameter. The caller passes a mutable reference because the function does not know whether its caller moved or reborrowed it. Other non-Copy arguments move. A value owns what needs dropping and holds the rest. A written borrow names the lender. A call result can have several lenders under the one signature. The closure forms are in the list. The hover on the closure border is a separate change.

## A shared field store

A small [example](../../../../rustviz-plugin/tests/rare/receipts_on_each_way.rs) made the first version say `right moves a String into row.name.` on the arrow out of `left`. Both calls write the same scratch place on separate ways. A single entry for the last supplier made one explanation overwrite the other. The route table now preserves the supplying instructions separately. Each arrow takes the explanation from its own call. The field's upper dot has both facts. An equivalent test uses a named value on one arm and a call on the other.

The same distinction matters after a join. With a string literal on one way and `x.as_str()` on the other, the two assignments are about different expressions. The line after they meet says that the field holds an immutable reference. It cannot name `x` as its lender on both ways. A test for a reference supplied by the caller caught the same mistake on the outside strand. With one call to `longest` that ties both arguments to the result, the dot, arrow and both strokes describe the same two lenders. For a shared reborrow for which rustc made no entry in the borrow set, the checker requires the same definition of the actual call operand on all incoming ways.

[78 compiler checks](receipt-probes.json) test the lifetime signatures and the two ways into a field. Rustc rejected 27 inserted uses, all as predicted. Even a function returning a literal in its body can tie both arguments to the returned lifetime at its call site. Changing the signature to require only the first keeps the second available for a mutable call.

## What left a field

In `let n = p.name`, the move itself explains the arrival at `n`. The field dot at the bottom says `p goes out of scope. p.name moved on L8, so it owns nothing to drop.` The owner and the Copy part each say simply `p goes out of scope.` No move of the whole person took place.

[72 more checks](part-probes.json) asked rustc about a whole owner, a selected part, a sibling or the tag after taking an enum payload. Rustc refused 35 uses with E0382. The primary diagnostic identifies a partial move separately from a whole move. All 72 checks matched, including the controls without an extra use. Both [parts](../../tools/part_probes.py) and [receipts](../../tools/receipt_probes.py) use `rustc --crate-type=lib --emit=metadata`.

## Tests

Build 65l passed all 214 active plugin tests, with three ignored, plus 33 page tests and 15 wording tests. All 837 focused inputs drew. The SVG escaping test now expects `a moves into b.` as agreed in note 111. It still checks the element, the wording, the ID and the absence of the old label.

## Pages and checks

[Replaying](references-changes.json) both builds from 2fdbdf5d through 49db3bcf1 reproduced their shared inputs. The filename and step title in this log still say “references” from the previous run. The hashes and page comparisons are for the new wording. All 4,772 pages changed in their claims, 4,759 in the timeline, 60 in the code panel and seven in height. The 4,706 main programs, 67 extra examples including the new test, and 24 formatting controls all drew. The [compiler checks](probe-counts.json) paired all 853 state tests and 31 wording tests.

The number of [field columns](field-events.json) without a dot in the first row fell from 3,419 to 1,089. The count without one in the last row fell from 2,882 to 1,150. The comparison includes places behind references and temporary owners. A column labelled with a field name does not imply that the function creates or destroys the field. The records in [field-events.jsonl.gz](field-events.jsonl.gz) include the places and rows to check individually.

### Reading the sentences

The old 77-form [reader](before-grammar/reader.md) reported 110,430 findings. Its [parser](before-grammar/hover-language.json) could only read 323,140 hovers. I kept those results and added the agreed vocabulary to copies of the two readers. The [adapter](../../tools/release_grammar.py) retains both the published form and the category for the reader's rule. The [current parser](hover-language.json) read all 414,732 hovers and 487,728 sentences. It rejected added prose on every hover. On the [extras](names/rare/hover-language.json) it read 4,675 hovers and 5,664 sentences. Across both sets the [inventory on the drawing](wordings-on-svg.json) found 70 of the 93 forms. Six of the 23 missing forms belong to the closure border, still to come at this point.

| Reader | Before, findings / programs | With the new words | Of these, disputed subject | Later use after scope exit |
|---|---:|---:|---:|---:|
| [37 rules](reader-delta.md) | 1,057 / 419 | 3,187 / 1,112 | 1,555 / 815 | 642 / 168 |
| [49 rules](reader2-delta.md) | 1,305 / 545 | 3,485 / 1,225 | 1,675 / 879 | 642 / 168 |

The source can now be the grammatical subject on the receiving column. [A separate check](../../tools/reader_110.py) looked for the operand and store in MIR, following intervening moves where necessary. It found that evidence for [1,100 of 1,555](reader-receipts.json) and [1,145 of 1,675](reader2-receipts.json). For 626 of the 642 later uses, the continuation is unreachable from the early exit in the compiler's normal successor graph. Sixteen remain open. These tests check particular objections. They cannot certify all the words on those marks.

### Exporting a return

The first [comparison](results.json) missed 674 main programs and 12 extra programs in the supplied truth check. The exporter used the key `caller` both for a nested claim and for a flag on a copied return. A destination which denoted the caller also lacked a name. In 65m those destinations carry `the caller` and the flag is `to_caller`. No code under `scripts/truth` changed. [Comparing every exported leaf](../../tools/returned_claims.py) found only these differences on [673 main](names/return-destinations.json) and [12 extra](names/rare/return-destinations.json) programs. Both panels were identical on every input. All 214 active plugin tests and 16 wording tests passed, with three plugin tests ignored.

| Questions | Before | After the exporter fix | Extra tests alone |
|---|---:|---:|---:|
| Confirmed | 398,805 | 404,244 | 4,521 |
| Disputed | 11,899 | 12,854 | 269 |
| Undecided | 1,934 | 2,557 | 111 |

The [main check](names/truth-all.json) now covers 4,705 programs. The remaining `no_crash/type_names_itself` still encounters E0391. The [extra check](names/rare/truth-all.json) covers all 67. The [ninth review](names/review9.json) leaves 5,960 disputes on 1,645 programs, up from 4,998 on 1,350. Questions about destruction and the remaining value account for 714 of the increase of 962. For example, the checker compares the type of the entire `app` with the type of the dropped `app.tasks` field. This calls for an independent check of each field and its type.
