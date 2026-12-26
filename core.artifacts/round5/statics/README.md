# What is the result slot for?

`String::new` now delivers its String to [NAME](seen-0.png). The [destination dot](seen-3.png) has the same receipt. The [header inside the function](seen-1.png) explains why the String must stay there. [A Copy static](seen-2.png) omits the move ban. [A tuple](seen-4.png) keeps the arrows from each part and its own receipt.

## Why the caller appeared

Rustc reserves local zero for the result of a body. `Places::new` classified it as a function return even when processing an initializer. The route, delivery, reservation of a return arrow and structural audit all agreed on a false premise. A destination check that starts from this slot can confirm the wrong page.

The missing question was what definition rustc is checking. `DefKind::is_fn_like` separates callers, including those of const functions. The initializer writes directly to a static item. Other bodies access that item through a compiler address. A const expression has no storage column. The audit now demands the static's receipt and rejects any caller in these initializers. The new test removes the receipt and misdirects the arrow in turn.

There was another omission. After adding declaration columns, the [first trial](trial.png) disagreed on colour at 65 of 67 further headers for the same static. It also treated the item as present before initialization. The original pages already disagreed on all 19 repeated headers. The columns now get distinct IDs of the same palette colour for one definition and field path. Incoming values exist only at uses. All 67 agree.

## Scope and checks

On 7582a90ac there were 48 static, 21 const and two associated const arrows to an invented caller, plus one const dot. All are corrected. Real caller destinations stayed at 5,020 in functions, 816 in associated functions and 680 in closures. 48 visible static initializer stores each have one receipt on the result place at the MIR location of the write. The hidden and macro-generated declarations remain hidden. 89 immutable static headers now state the decision in note 153. 26 mutable static headers have no such ban.

The [whole comparison](main/mark-pairs.json) includes 45 changed timelines, 33 changed code panels, 26 changes in height and 31 more marks overall. Additional columns change IDs, colours and name disambiguators. The only matched dot whose words changed is the const reborrow in `rv3_facts_review_1854`. Main had 4,705 drawings and the existing macro notice. All 74 extra programs drew. The header length problem remained at 4,306. All [387 active unit tests](test.log) and [252 compiler trials](static-probes.json) agreed, with 52 refusals on the inserted use.

On the 34 main and extra pages with statics, j10877-g1's independent `check_allowed.py` [before](before-audit.log) and [after](after-audit.log) passed all 26 proof cases. Disagreements fell from 445 of 8,057 generated to 67 of 8,381. Skips increased from 252 to 264, all 12 additional skips were E0425. Neither run timed out. The remainder includes 22 field restrictions, one move out of a mutable static, 30 Copy reads under a shared loan now classified as unknown, and the same 14 disjoint-element questions. See [all remaining examples](after-found.jsonl).

Run `static_items.py` on each `pages.py --checks` directory to compare body kinds, destinations and headers. Use `mark_pairs.py BEFORE AFTER AFTER`, `hover_links.py AFTER` and `static_probes.py OUT`. Each compressed case file contains the item names, rustc stores, repeated header colours, caller claims and marks. [Examples](controls/items.rs) include a constant with the same initializer as a static, a const function, an associated const, a static with no uses, an inner binding and a mutable static.
