# Which identifier did the student write?

The name in the compiler is normalized. The source and the code panel keep exactly the characters the student typed. Decomposing an accent in the declaration used to hide the entire variable. Decomposing it at just a use could remove a highlight. The reason was the comparison of a raw byte slice with rustc’s normalized symbol at the entrance to the core. The question is whether this is the spelling of that identifier according to the lexer. The core now asks the lexer and keeps the original span.

## What was missing

The main inventory on the preceding pages found no decomposed identifiers in 49,221 debug names. Of 26,190 directly matching names, only 13 used non-ASCII letters. The existing hover checks started with what survived the filter. They could see a missing underline for a sentence but never a binding which had disappeared along with all its claims.

The [four controls](controls) use the same program with composed letters, decomposed letters, or mixed spellings in both directions. They include a raw identifier, multiple combining marks, shadowing a name in Korean, a guarded pattern, and two names differing only in their accent. Before, the [decomposed program](before/unicode.json) had seven columns and 53 hovers beside the composed program’s 18 and 158. [23 of 26](before/normalization.json) decomposed debug names in the four programs lacked a direct header.

[All four now agree](examples/unicode.json) on 18 columns, 54 occurrences, 192 other marks and 158 hovers each. [The two remaining indirect matches](examples/normalization.json) are the compiler’s guard pointers. The name is at the target of the anonymous reference, in the same column as the later successful match. The same two indirect matches occur for composed names.

## Checks

* [unicode_inventory.py](../../tools/unicode_inventory.py) compares source bytes with rustc’s own debug names, using Python’s Unicode database independently. It reports indirect matches and omissions separately. [unicode_pages.py](../../tools/unicode_pages.py) compares actual words and link targets, numbering, claims, geometry by row, and the original substrings selected by every piece. It verifies the untouched code first. All 24 planted omissions and a swap of two similar bindings were rejected.
* The [compiler trials](unicode-probes.json) used all eight combinations of spelling at a declaration and two uses, with five names and two layouts. [unicode_probes.py](../../tools/unicode_probes.py) checked 320 compilations. Rustc accepted 160, rejected the remaining 160 with E0382 or E0505 on the inserted use. The shared helper now checks diagnostic byte offsets in encoded source. Its own 70 ASCII trials also passed.
* Browser views of [a declaration](view-0.png), [a shadowing declaration](view-1.png), [adjacent names](view-2.png) and [a move](view-3.png) select the original characters. [The browser log](views.log) records the selected ranges. [The library tests](test.log) passed, 380 active and three ignored. [All 9,068 marks](extra/mark-pairs.json) in the previous 73 extra programs are unchanged. The extra set now includes the new regression program.

The [main inventory](main/normalization.json) still finds 316 matching names without an exact header, 190 represented indirectly. Neither number counts a decomposed name. These are debug records, which can include aliases and intentionally hidden names. This check does not decide whether each remaining name needs a column. The [two main draws](main/mark-pairs.json) agree on all 582,306 marks in 4,705 ordinary pages and the existing macro notice.
