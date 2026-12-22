# Moving old tests into these tables

Each file here, `p01.rs` and so on, is one part: a batch of programs whose
tests in `corpus.rs` expect the old wording. An entry keeps the *point* of the
old tests, stated on the figure and the texts users get today. The form of an
entry is described in `common/figures.rs`, and how to write a true one in
`rustviz-plugin/tests/learner/README.md`. Never copy a text into a table
because the plugin prints it.

A new part needs its file, a `pub mod` and a line in `TABLES` in
`regressions.rs`.

## Steps

The scripts stand in `scripts/`. `DUMP` is a folder of yours. Use
`RV_REGRESSIONS_PROGRAMS` for all programs of a part at once.

1. **Write out the figures.**

       RV_REGRESSIONS_PROGRAMS=known_bugs/a,rv3_issues/b RV_REGRESSIONS_DUMP=DUMP \
         cargo test -p rustviz-lib --test regressions -- --ignored dump_programs

   A program can exist in `known_bugs/` and in `rv3_issues/`. These are two
   programs.

2. **List the faults that repeat**, before you read a page:

       scripts/old-test-finds.py DUMP > finds.tsv

   Every row is a candidate. "The borrow ends for None and continues for Some"
   is right, for example, as long as there is only one borrow. The script finds
   nothing it has no pattern for, so the pages still have to be read.

3. **Find all old tests of a program**, also those that name it through a
   constant (`CLOSURE_RESULT_1689`), and those of `tooltip_v2` that may cover
   it already:

       scripts/old_tests.py known_bugs/1689_kept_field_loans

4. **Read old test, program and figure together:**

       scripts/old-test-view.py DUMP known_bugs/1637_drop_holder_return
       scripts/old-test-view.py DUMP known_bugs/1637_drop_holder_return:27-38:value,guard

   Below the source stand each column's lines with their states: `=` usable,
   `ro` read only, `lent`, `DASH`, `+skip` for a lane that skips a branch, and
   `~L5-7` for rows that are dashed although the line's state is another. Look
   at these before you call a line wrong: a dash is easily missed in the texts.
   `PNG=1` also makes a picture.

5. **Ask rustc**, with one table for the whole part:

       scripts/old-test-probe.py probes.tsv

   A row is `known_bugs/1581_nested_shared_ends <tab> 7: drop(s); <tab> E0505`.
   All rows are compiled in one go. When one comes out otherwise than expected,
   suspect the expectation first.

6. **Write the entries**, run them, and record a verdict for each old test:
   converted, covered (by which V2 test), a drawing test that stays, obsolete.

       RV_REGRESSIONS_ONLY=known_bugs/1581_,rv3_issues/1598_ cargo test -p rustviz-lib --test regressions

## Drawing tests that stay in `corpus.rs`

These check lines, dots and arrows, and often one text on the way. Run a
single one with `RV3_TOOLTIP_V2=1`. Without it `corpus.rs` draws the *old*
words, whatever the plugin shows users:

    RV3_TOOLTIP_V2=1 cargo test -p rustviz-lib --test corpus -- --exact NAME

If only the words differ, put the new words into the test, after checking that
they are true, in a commit of its own, and list the test with its new words in
the verdicts. From then on the test needs the variable: a run of `corpus.rs`
without it fails there. If something else fails too, it isn't a matter of words: look for
the fault first. The whole of `corpus.rs` needs more than 12 GB of memory.

## Which rule wrote a text

`RV3_TOOLTIP_LOG=FILE` writes the V2 texts' proofs as JSON: each record has its
mark, text, fact and the MIR evidence. `unproved` and `gaps` say why a mark has
no text. Pick one program with `RV_REGRESSIONS_ONLY`, because each render
overwrites the file. `RV3_ARROWS_DUMP=1` makes the plugin print its arrows, and
why it left some out.
