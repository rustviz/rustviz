# A refutable test

[empty](24/is_none.rs) tests `p` and then moves it. Both statements
are legal. Checking for `None` reads the discriminant and leaves the
whole value in place. Follow `s` instead. Entering the block moves
`s`. Skipping the block leaves it to be dropped at the end.

## Rule

Keep [23](23-results.md). Wherever an `if` condition is allowed,
also admit one `let P = e`. Use the subject and explicit pattern
of [22](22-match.md). An integer, character or boolean subject
can be computed. For an enum require a named variable and a path
pattern naming a unit variant. The complement must be nonempty. The ordinary `if` rules
give the arms, their result positions and the unwritten skip. Count
the same two alternatives even when testing a literal, even after
another test of the same variable.

Decide from [typed syntax](../src/steps/written/branches.rs).
Bindings, wildcards here, chains with `&&` and irrefutable tests
are outside. In [mention](24/if_boundaries.rs) a wildcard alone
could use the place without ever reading a value. The test in this
step must read a value. An enum supplied by a call or an entire
block stays outside. A borrow, a result saved as another argument,
and an assignment from a choice still have their earlier boundaries.

## A · Recover success and failure

Use the compiler and ordinary completion convention of [21](21-if.md).
In source, evaluate `e` once. For a named enum consume the test
read without moving its receipt. Otherwise evaluate a scalar.
Form the key of `P` from the typed literal at the subject width
or the identity of its constructor. Enumerate the single candidate
first and its complement second. Give the true child a `Let` label
containing the pattern occurrence and key. Give the other child the
label `Else` or `Skip`. There is no new declaration.

On this pin `builder/matches/mod.rs` in `rustc_mir_build` calls
`lower_match_tree` with one candidate, `refutable` set and the pattern
as the start span. This accounts for two differences from `match`.
The subject follows the test's start span. The candidate is followed
by the failure continuation even though only one pattern was written.
In particular the last explicit candidate has an imaginary edge.

Apply [22's inverse](../src/steps/lowered/flow/cases.rs). Require the
place mention, checked tag producer if present, and switch on this
place or tag. Require two ordinary entries. Their predecessor sets
and the one empty false-edge block determine a unique first entry
and its complement. Recover the candidate's key from the table.
For integers, characters and tags require the explicit key first,
then the default. For booleans either entry can be first. The
zero key always names false, including when the pattern is `true`.
Attributing success by a fixed switch index would interchange
[these two tests](24/if_bits.rs). Require agreement of switch and
candidate pattern extents with the written pattern in the compiler
[outline](../src/steps/replay/outline.rs). Require exact agreement
of keys, arms, bodies and ordinary visits with the first reader.
This also works with two empty blocks. No event inside a block
has been used to identify the candidate.

On a success, continue through the real edge into the first
block. Failure takes the direct edge. The extra incoming route
to failure through the empty candidate has precisely the same
initialization indices and absence bits as direct failure, before
any operations on the failure continuation. Substitute the direct
edge for the detour. The proofs about ordinary incoming prefixes
and two-bit joins in 21 and 22 therefore still apply. There is no
claim about ends of loans on those edges.

**Scopes in 2024.** This argument does not desugar `if let` to
`match`. A temporary holding the tested result can die before the
else block, and on success it can survive the then block. For this
rule a tested enum is an existing place. A computed subject ends
in a scalar, without a destructor or address. Every local in a
block computing it closes on exit from *that block* by the existing
rule. In [early](24/if_subject.rs) both Strings are gone before
either arm starts. Other operands have their ordinary consumers.
The only extra storage that can span the decision is private and
scalar. Its death changes no public slot. This is exactly where
the restriction on enum expressions is used.

## B and C · The edit

The named enum must still be full at the discriminant read. A
take earlier needs a replacement before **every** such read on
every continuation. The read itself supplies no replacement.
Afterwards a move of the very same receipt is possible, as in
`empty`. For each gap in an arm and after the join use the same
bracket, incoming edges and suffixes as an ordinary `if`. The
preceding edge argument applies before the join as well as after
it. The carrier set is still empty. No answer here depends on
solving the test. In [again](24/if_chain.rs) taking the same `c`
first as true and then as false is an ordinary visit.

## D, E and F · Reading it back

The first leg links the pattern, the second links `else` or the
`if` of an unwritten skip. Keep the ordinary words for those arms.
A named subject gets its read at its own occurrence. No receipt
is owed at the pattern. The [page reader](../src/steps/audit/marks/branch/family.rs)
checks the pattern is on the first leg, before the tested value,
with the block beyond it. Its exact site is owed in every selected
visit. In contrast, the pattern for a match arm follows the
subject. Require the ordinary keyword ranges for the other leg
from the code panel. The support, ordering, width and track proofs
of 21 are unchanged. Reading the legs left to right in every
participating column gives the two alternatives even where the
unwritten one has no other mark. Result positions use the same
lower ring and supplier proof as 23.

The [visit tests](conditions.rs) exercise both boolean polarities,
the read of the tag followed by a move, computed subjects, repeated
tests and the boundary of the rule. The universal claims inherit
the premises and exclusions of the preceding steps.
