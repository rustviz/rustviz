# Learner corpus

Short programs of the kind a Rust course hands out: a vector of names, a
`HashMap` count, a method that takes `&mut self`, an `Rc` shared by two
owners. They were written to try the plugin on code nobody had tuned it for,
and kept because each one shows something it draws. Next to them stand the
smallest programs of the defects they turned up, and variants of shapes our
other tests hardly had (`pop_front`, `let … else` in a loop, `thread::scope`).

`rustviz-lib/tests/learner.rs` renders every program and holds the table of
what must be true of its figure:

    PATH=<folder of cargo-rv-plugin>:$PATH cargo test -p rustviz-lib --test learner

`RV_LEARNER_ONLY=maps_,rc_` runs some of them. `RV_LEARNER_DUMP=<dir>` writes
every mark of each figure, in the form the table uses, and the figure itself.
`rustviz-lib/tests/regressions.rs` checks tables of the same form for programs
of the other folders, on the same runner (`common/figures.rs`).

## A pass is not a measure of quality

These programs guide the fixes. Once a defect they show is fixed, they show it
no longer, and that says nothing about the next program a learner writes. Never
quote a pass rate from this folder. To estimate how often a figure is wrong,
write fresh programs, pick them at random, and judge them by hand.

## Files

All files are in this one folder, `<topic>_<what_happens>.rs`: `maps_`,
`vecs_`, `strings_`, `slices_`, `iter_`, `closures_`, `moves_`, `match_`,
`option_`, `question_`, `lets_` (`let … else`, chains, `let x = if`), `jumps_`
(`break`, `continue`, labels), `methods_`, `enums_`, `lifetimes_`, `generics_`,
`dyn_`, `box_`, `rc_`, `cell_`, `refcell_`, `mutex_`, `rwlock_`, `threads_`,
`drops_`, `async_` and so on. The name says what the program does, not which bug it
showed. The table refers to source lines, so don't add a comment above the code.

## Adding a program

1. Keep it short (about 10 to 30 lines, std only, edition 2024), and look for
   a near-duplicate here and in the other fixture folders first.
2. Find out from rustc what is true, before you look at the figure. To learn
   whether `x` can be read after line 7, put `let _ = &x;` there and compile:
   accepted, E0382 (moved), E0499/E0502/E0505/E0506 (borrowed), E0381 (no
   value yet). For a drop, look at the MIR (`rustc --emit=mir`).
3. Add an entry with one to four checks on what the program is about:
   - `must_contain`: a mark and a piece of its text that is true;
   - `lines`: what a line of the figure must show (`Usable`, `Unusable`,
     `Dashed`, `Solid`, `Notch`, `NoNotch`, `Leads`, `Forks`,
     `NoStop`, `Clear`, `HeaderClear`, `SameLane`, `OtherLane`,
     `NoLooseDot`, `Arrow`, `Told`).
4. If the figure says or draws something false, put it in `known_wrong` (the
   false text) or `known_wrong_lines` (what the figure *should* show), and say
   in `note` why it is false. `known_wrong_attributes` is for element ids and
   other attributes that break rustviz-plugin/docs/element-ids.md, and
   `known_wrong_marks` for a mark that should not be drawn at all.

Don't copy the plugin's text into `must_contain` because it is there. Read it
as a Rust teacher would, and leave out what you can't confirm.

A program the plugin can't draw gets `crashes`, with a piece of the error. The
test runs with incremental compilation on, as `cargo` does for users: some of
these crashes don't happen without it.

## When a fix lands

The test fails when something listed as wrong is wrong no longer:

- a `known_wrong` text is gone: move it to `must_not_contain`, and put the
  correct text in `must_contain`. If the mark only moved or the words changed
  and are still false, update the entry instead;
- a `known_wrong_lines` fact holds now: move it to `lines`;
- a `known_wrong_attributes` or `known_wrong_marks` entry no longer applies:
  drop it;
- a program in `crashes` renders: remove `crashes` and state what its figure
  must show, starting from rustc as above.

When a `must_contain` text changes because the wording was improved, check that
the new words still say the same thing, and update it.

## Further borrow and move cases

The 60 programs y01 through y60 also run through the rustc comparisons
in `rustviz-lib/tests/v2_oracle.rs`. Their names identify the examples in
the original reviews. The learner table checks what is left to drop at
the end of `main`.

| shape | programs |
|---|---|
| get-or-insert | y01 y02 y03 y04 |
| conditional-get_mut | y05 y06 y07 y08 |
| conditional-as_mut_str | y09 y10 |
| conditional-as_mut_slice | y11 |
| early-return-borrow | y12 y13 y14 y15 y16 |
| option-mut-kept | y17 y18 y19 y20 y21 y22 |
| match-returning-borrow | y23 y24 y25 y26 y27 |
| loop-break-borrow | y28 y29 y30 y31 y32 |
| method-returning-mut | y33 y34 y35 y36 y37 |
| conditional-method-mut | y38 y39 y40 |
| conditional-iter_mut | y41 y42 |
| let-else-borrow | y43 y44 |
| while-let-borrow | y45 y46 |
| shared-conditional | y47 y48 y49 |
| reassigned-mut-ref | y50 y51 |
| nested-conditional | y52 y53 |
| split-swap | y54 |
| closure-conditional | y55 |
| question-mark-borrow | y56 y57 |
| field-conditional | y58 y59 |
| push-of-len | y60 |
