# Claim family boundaries

The shared entry points are `stated::Registry::record` at production and
`Registry::dispatch` after layout. Extend `Template::frozen` alongside the
family hook. Returning `None` keeps the existing sentence and leaves its
support unknown. Each monitor evaluates one proposition on the final
domain. All B1 propositions have positive polarity and use Runtime.

| Family | Hook and B1 scope | Renderer ownership in svg_frontend |
|---|---|---|
| fam-1 | `borrow`, `Last(Used)`, last read of a holder at the mark. Extend to borrow ends, holder identity and computed LastUse. | `single/dot.rs` last uses and holder notes |
| fam-2a | `transfer`, occurrence of the whole-local source move at the displayed transfer. Owns support and path alternatives. | `single/arrows.rs` transfer clauses |
| fam-2b | `provenance`, typed source, record indices and temporary links. Extend to component paths and reaching definitions. | `single/arrows.rs` source and destination identity |
| fam-3 | `owner`, whole-local value present throughout. Owns state lines and permissions. | `single.rs::stroke_title` and helpers, `single/render.rs::emit_lane_span_segments` |
| fam-4 | `scope`, StorageDead or normal exit of a parameter. Drops require their own predicates. | `single/dot.rs` scope and drop clauses |
| fam-5 | `staging`, eventual completion of this initializer with a value. Extend to visibility. | Staged binding fragments in the fam-3 producer |

The fam-2 combiner in `dispatch` keeps the v1 `Moved` source occurrence
and adds `Flow` for two-ended statements. For the latter, fam-2b supplies
`transfer_provenance` from typed operands, including projected places,
aggregate fields and call sites. Fam-2a runs `transfer_support` once on
the displayed domain, including alternative installations. No support
buckets are combined. The independent compiler oracle lives under
`rustviz-lib/tests/common/text_claims` in fam2a (paths) and fam2b (values).

## Transport contract

Keep one id per request on the contributing clause. Reserve the `@`
prefix for private claim tokens. Statement-wide S5 tokens still describe
the whole statement. They cannot establish an individual proposition.
Use `Clause::made_from` for rewrites and `carry_claims` when subsuming
clauses. For raw titles supply the exact fragment and the producer's
typed subject and mark, or leave it unbound. Use `rv_attrs::Identity::claims`
only on the attribute string that accompanies the displayed text.

`svg_frontend/text_claims.rs` owns the final carrier inventory, offsets
and id serialization. `stated::Audit` owns final witness resolution,
asserted legs, resource accounting and verdicts. A witness belongs to
one body in one compilation. Preserve unknowns and empty domains.
A qualifier that cannot be linked to committed exits cannot justify
a conditional verdict. Add family integration fixtures under
`rustviz-lib/tests/common/text_claims/`. Check polarity, force and cuts
against MIR before turning an audit result into wording.
