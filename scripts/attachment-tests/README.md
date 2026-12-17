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
