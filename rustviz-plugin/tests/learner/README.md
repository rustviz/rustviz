# Learner programs

60 short, valid programs of the kind a learner types, six on each of ten
borrow and move shapes. They were written for a review of V2 text, not from its output, and
`rustviz-lib/tests/v2_oracle.rs` checks what V2 says about them against rustc.
File names are cited in reports: don't renumber or edit a program, add one.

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
