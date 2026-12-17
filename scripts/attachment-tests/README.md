# Attachment controls

These are independent input programs. Render each file separately with
RV3_TOOLTIP_V2, RV3_TOOLTIP_LOG, RV3_RUSTC_EVENTS, and RV3_CONTRACT enabled
for the pinned edition 2024 plugin. The checkpoint includes the render.py
runner. Its GENERATED option takes this directory. Use the resulting cache
with scripts/rv3_attachments.py, passing this directory as --examples, the
generator output as --generated and the combination programs as --combos.
Use a fresh --work directory for a different compiler. No compiler used
for probing is linked into the product.

Each diagnostic is a final text occurrence identified by SVG proof index,
mark and body. The two styles count once. Related side polygons carry the
same proof text and are excluded from independent counts. A failure exits
with status 1. No file or program name selects any predicate. To exercise
the checker itself on checkpoint 8 use the following controls.

| Program | Required challenge |
|---|---|
| a02_if_value_move and a03_match_value_move | K1 • name before the end of its let |
| r1_f1 | F1 • fallthrough can read before the actual join |
| r2_f2 | F2 • incompatible scope ends lose their distinction |
| r3_f3 | F3 • return inside a loop |
| r4_f4 | F4 • incompatible loan origin |
| r5_m1 | M1 • extent of nested field restriction |
| c13_11_sort_by_key_fnmut | M2 • closure’s access through its capture |
| r6_m3 | M3 • surviving field omitted |
| x03_free_fn_mut_ref_field_compound | M4 • mutable reference parameter |
| m5 | M5 • simultaneous pattern moves |

The controller uses raw MIR events, a separate HIR walk, actual diagnostics
from edited programs and the SVG's final structured claims. A candidate
without a legal insertion is counted separately. A name error is evidence
against use, including where an earlier binding would otherwise mask
the scope change. The checker also uses HIR extent when no edit is possible.
The review counts describe the stated predicates. They are not a general
decision procedure for the truth of text or arbitrary paths through Rust.

## Checking the final words

Run `python3 scripts/rv3_attachment_words.py RENDER_DIR ...` on the same
render directories. The driver must export RV3_RUSTC_EVENTS, including
the indexed NLL rows. Every proof range in a timeline is checked against
both strings in the SVG. For supported words the reader also checks MIR
operands, calls, regions and initialized alternatives. Storage death or
a kill can stop tracking a loan inside its region. That does not justify
saying the lifetime ended. An argument of the form &*(&mut x) may require
two different mutability words.

Build `python3 scripts/rv3_attachment_mutants.py SCRATCH` in a fresh
directory outside the checkout. Only this copy contains corruption
switches. Link INSTALL/bin to SCRATCH/target/debug and run the accompanying
`attachment-mutants.py INSTALL` with the same RUNDIR as render.py. Eight
faults must cause the intended diagnostic on an otherwise successful
render. Four more challenges exercise genuine MIR joins, destructor paths,
drop flags and the alternative target of an actual switch. The unmodified
predicate must reject the challenge and the mutant must accept that exact
candidate. A crash or an unexercised assertion fails the test.

## Names on adjacent columns

The probe also checks the destination that holds a loan and the binding
at the root of a field. Compare both legs of r.0 on line 86 in
p4_note_review.rs and the two different breaks in loop_break_ref_lender.rs.
For seed84905_000477.rs the first p.a stroke starts at a line outside the
function. The HIR let on line 37 disqualifies it even if rustc cannot
parse a use at the very first gap. A scope failure does not need to be
repeated for each row covered by the same claim.
