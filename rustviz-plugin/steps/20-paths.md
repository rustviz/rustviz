# One function, a family of histories

The language is still [the one through construction](14-construction.md).
This step changes the unit of comparison. A decision, a declaration table
and a pair of panels still belong to a function. The histories accepted
for it form **one complete ordered family**. In this language the family
always consists of one history with the empty sequence of choices.

## The key and the comparison

Write a choice as (written test site, number of alternatives, index in
written order). Keep the implicit skip as an alternative. A path is a
word of choices in evaluation order, from entry to one ordinary exit.
The site includes byte offsets. No constraint equates two tests because
they look alike. A transfer or keeper within the family has the path
and its local occurrence number. Even two visits to the same source
operand can involve different pending values. Declarations, in contrast,
have one identity across paths.

**Lemma.** The keys accepted by [Paths](../src/steps/paths.rs) are
precisely the ordered leaf lists of finite trees with one labelled
choice of arity at least two at each internal node. Their tree is unique.

At a common prefix, one empty remainder alone denotes a leaf. Otherwise
the first next letter fixes the site and arity. Require one nonempty
consecutive group per child, in order from zero, with exactly that next
letter apart from the index. Exhaust the list. Each group has a shorter
remaining word and the same test applies. This proves necessity,
sufficiency and uniqueness by induction on remaining length. It rules
out duplicate leaves, gaps, a word ending at another word's internal
node and the empty list. The implementation uses a work list. It charges
each letter once and at most one further comparison per group boundary.
A leaf may be constructed directly, and mapping over a family preserves
all its keys. The lemma concerns shape. It cannot establish that a test
is present in the program or that its arity is correct.

The [source evaluator](../src/steps/values.rs) produces the proposal.
[Lowering](../src/steps/lowered.rs) supplies the compiler paths.
[Replay](../src/steps/replay/mod.rs) reconstructs a separate proof per
compiler path before inspecting the proposal. It compares the exact
ordered key lists, then the entire histories at corresponding keys,
including negative answers. In particular no zip can truncate either
list. A difference anywhere prevents confirmation of the function. A
correct extension must still derive the written alternatives and their
MIR edges independently and prove a single insertion verdict over all
visits to that break. A positive answer on one path cannot confer that
permission.

## Preservation on the present language

**A.** Induct over admitted expressions. Neither a leaf nor sequencing,
a plain block, a successful call, assertion, construction or destruction
introduces a choice between ordinary successors. A direct terminal
return has no following item. Independently, the instruction census
requires one ordinary successor before the final return, checks all
cleanup and excludes cycles and detached blocks. Hence the only word
in either family is empty. At a visited block the location of index
zero is its first statement or, for an empty block, its terminator.
Taking these locations from the replay therefore recovers exactly the
ordered ordinary block list by induction on successors. This equality
is now checked too. The retained-drop and operand comparisons are
unchanged.

**B and C.** The extra empty key is injective and its erasure is an
inverse. All cuts, active slots, receipts, waiting arguments, issues,
causes and ends have the same counterparts. Every arrival and suffix
used by the [edit](2-values.md) and [loan](11-calls.md) arguments is
preserved. Each reference still has at most one installation.

**D1, D2, E and F.** Under the premises of the earlier steps both
singletons exist and match. The new block comparison above succeeds.
There is still one inventory entry per body and one notice per refused
body within its reason group. The [artist](../src/steps/page/mod.rs)
projects only the sole empty-key proposal. The [reader](../src/steps/audit/mod.rs)
independently requires the sole empty-key replay. Neither can select a
representative of a larger family. The singleton serializes as its
payload. No decision, event, mark, grouping rule, source link, style
or placement changes. Apply [the same construction and inverse](delivery-proof.md)
to the same obligations. This proves preservation for all old inputs
under the same compilation and resource assumptions. It makes no claim
yet about a drawing with a fork.

Run `cargo test --locked -p rustviz-plugin --lib --test steps`.
The path tests include two equal leaves reached through different
choices. The compiler test also removes just the last block from an
otherwise intact census.
