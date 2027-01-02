# Which variants suffice?

Remove the `_` arm of [away](54/variant_list.rs). Rust 2024
requires it (E0004), although all five variants are there.
Remove the `_` arm of `here` instead. Both enums have
`#[non_exhaustive]`. Only the second belongs to this crate.

## Rule and correction to 48

Keep [53](53-sites.md). The last clause about coverage in
[48](48-notices.md) requires that the alternatives used for
exhaustion be complete **at this match**. For an enum, the
list of declared variants is complete for this purpose
precisely when the declaration belongs to the current crate
or the variant list lacks `#[non_exhaustive]`. This is the
rule for the extra constructor in `rustc_pattern_analysis`
on the pin. An attribute on the fields of just one variant
does not open the list.

## A–F

There is no change to membership or to the accounts of
admitted bodies. In particular [22](22-match.md) and
[32](32-tested.md) enumerate only local enums and `Option`.
The notice proof applies also to inputs **outside** that
domain. This is where the old implication failed.

The [first search](../src/steps/barriers.rs) counts distinct
unguarded selector keys. A unit constructor resolves to a
variant of the subject enum, and equal variants have the same
constructor identity, including through different imports.
Thus a count equal to the closed list length accounts for
each variant. For an open list no such count suffices.
Induct as in 48, keeping the other two implications in both
cases. A prior unguarded wildcard still covers the remainder.
An identical unguarded selector still covers the same
selector, as in `twice`.

The [listing reader](../src/steps/audit/barriers.rs) checks
both Boolean values or looks up every actual constructor in
the set already seen. For an enum it separately tests crate
identity and the attribute on the list. A scan of the
variants is needed only when a newly inserted selector makes
the set as large as the declaration. This happens at most
once and the scan is bounded by the number of patterns. Thus
both readers keep the same invariant on the prefix. In
particular no equality of two incomplete lists licenses an
assertion about the remaining arm.

Use the usual minimum of the positively established obstacles.
When there is none in `away`, keep the general exclusion.
The [mutation](../src/steps/audit/tests.rs) supplies exactly
the old claim at the correct wildcard, with agreeing words
and inventory. The listing check must refuse it. The
[page comparison](page/notices.rs) also requires the
specific reason on a closed enum from another crate.
No marks or permissions change.
