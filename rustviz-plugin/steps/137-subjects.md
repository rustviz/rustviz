# 137 · A borrowed subject

In [`conditional`](137/by_address.rs) the three closing
times of interest are the last demand for the borrow, the end
of `s` and the end of the temporary that matched `Some(s)`.
Even when two of these have the same date, the history needs
their order. In `split` a reference obtained from the pattern
can outlive *both* the pattern and its subject.

## Rule

In a decision with a test as in [131](131-indirect.md) or
[132](132-deref.md), admit also the built-in expression
`&p` or `&mut p`, possibly grouped. Use the address and
reborrow rules already available for a direct local
initialization at this position. Require the expression's
own reference type without further adjustment or forwarding.
Its referent is the scalar or sum of the test. Use the pin
and the Rust **2024** edition. Keep the other conditions of
133, including the conditions on the patterns and the bounds.
In particular this rule does not apply to a one-arm
irrefutable choice or to an address of an arbitrary call
result.

Count the reference as a binding in the structural, projection,
width and lifetime bounds, charging the address, installation,
inspection and pattern accesses. A private slot need not have
any debug name. The independent charge finds each mention and
its local even on arms absent from the first visit. A typed
pattern over this expression starts at the one-byte operator.
The printed number obeys the bound for disambiguating names.

## A · Two boundaries

Associate one slot `u` with the written address operator of
each such decision. Insert it before any declarations of that
pattern, even though in a conditional `let` its token *follows*
the pattern. Keep its actual position in the outer declaration
order. Resolve a name without consulting these slots. There
can be no shadowing by a temporary.

For the visit of this decision apply the following construction.

1. Evaluate the address, install the result in `u` and test
   `*u`. An install of this kind has no final inspection of
   the kind performed for a source `let`. Use the test itself
   at the point prescribed by [133](133-tested.md). The test
   always has this installation for its supplier, even if
   every pattern is free of names. Start the pattern at `u`.
   The effective mode and path decide any further access,
   exactly as in 131. An explicit `&` in a pattern is significant.
2. Obtain the temporary extent from the compiler's destruction
   scope for this very expression. For `if let` check that it
   ends at the first block's closing brace. On success finish
   that block and any pattern bindings before giving up the
   temporary. On failure give it up before the alternative.
   There need not be any written `else`. Both exits have the
   same date. Each visit uses just one of them.
3. In a `match` keep the temporary through dispatch, the
   selected arm and the join. Close it at the given expiry,
   in reverse installation order when several are due. In
   `split` the receiving `let` inspects its result first.
   In `together` the two decisions supply one call and close
   after it, second argument first. In `tail` a tail in a
   block gives up its temporary before the enclosing block
   ends.

Here is why the stack used for this rule suffices. A live
temporary on entry to a subexpression belongs to a containing
extent or to an earlier operand with the same containing
destruction scope. A fresh temporary may end within the
subexpression or share that outer end. In the latter case
the later creation leaves first. The two paths out of a
conditional `let` both restore the entering stack. On entry
to the next statement all the previous statement's subject
temporaries have left. This follows by the operand, arm,
statement and tail cases of the previous grammar. The
address expression is the subject of a test, so the extended
lifetime rule for a borrowed initializer does not extend this
slot to the receiving variable's frame. This argument concerns
the compiler's storage of a reference. A copy or reborrow can
still carry obligations out of that storage.

## B and C · Who needs the loan?

Keep the address operation, its installation, the test and
the receipt chain in the existing loan calculation. For a
shared projection the receipt of the new name can depend
directly on the original loan. In `name`, `n` keeps `name`
borrowed through `see`. For a mutable projection, `s` in
`conditional` requires both the reborrow through `u` and
the supporting loan of `o`. Replacing a pointer used in
making the temporary cannot change what the temporary
received. See `independent`.

At a source break partition live obligations by the declaration
of the obstructed place. All claims against editable
declarations, including claims due to a subject, enter the
usual answers. An obligation against a private declaration
must be a demand through an installed subject in its own
extent. Account separately for the entire multiset of these
demands. There is no legal insertion spelling `u`. Thus
projection onto the written names preserves every insertion
test, including tests that would prolong a loan. Keeping
the other obligations allows the release and its witnesses to
be checked even when the subject gets no question. In
particular neither storage death nor a cut at the join
can supply a fictitious last demand.

## D · Recover the same positions

[Read the body](../src/steps/lowered/subjects.rs) from the
switch. Require the inspected place to be one dereference
past the mentioned local. Account for the tag assignment
when present. Require a private reference local, the unique
storage start, the actual address instruction and destination,
and the mention, with coincident source extents. Identify
the operator in those bytes. Pair this local with its own
decision. Follow every normal visit from the start, requiring
one storage end on it and the same written endpoint across
the family. A second start, an unmatched death or a missing
death cannot pass. Ordinary rules still account for the loan
instruction and every subsequent use. Giving the local a slot
does not confer the status of user variable on other compiler
locals.

[Replay](../src/steps/replay/outline.rs) pairs these
occurrences with typed decisions, including unvisited ones.
It uses the actual recording of the storage end. The first
walk used the temporary scope tree. The last reader checks
the installation against the typed operand, the instruction
witnesses against the cut, the whole set of demands and
the order of closes. For equal end bytes enumerate intervals
from greatest start to least. Inside a pattern's frame count
its own retirement and the retirements of younger frames.
Exclude the retirements of parents at that byte. This also
orders a block and an enclosing pattern that end together.
Discovering a subject before an inner block may put its
record far from the end of that block in traversal order.
Indexing the frames by interval recovers the full set
inside each decision.

## E and F · Reading the column

[138](138-borrowed.md) replaces this display rule and its inverse.
The private column described below is still present in the history.

`&₁` names the first of these references in source order,
`&₂` the second, including through nested choices. Each
heading gives its type and links the corresponding operator.
It is neither a writable name nor an extra assignment in
the source. Its receipt and its test are distinct. The
pattern arrow has both a source and a receiver, including
the selection in the source type where necessary.

For an ordinary matched reference the old obligations hold.
For a conditional temporary give each incoming visit its end
on its own leg. There is no stroke arriving at the lower ring
from a departed slot. For `match` the column survives the
join. At a coincident boundary order the join and the close
accordingly. Partition the supports of the end marks by the
actual closing track. Heights and supports together distinguish
two ends even with identical dates. The reverse construction
requires just these supports and endpoints in the finished
drawing. Apply the preceding spacing, link and contact
arguments per track. The [installed
reader](../../rustviz-lib/tests/common/page/dates.rs) obtains
the conditional brace or containing expiry independently
from parsed source and checks the test and upper ring,
the lower ring when due and each final dot.

## Independent experiments on edited programs

Keep the experiments of [136](136-probes.md). In
[`empty` and `shared`](137/coupled.rs) a name lacks a value
on one way but an actual issuer on another way can still be
cited at a conflict. Require the initialization report and
keep it with all its labels when the cited issue is separated.
The same experiment applies when the stated reason is a
conflict with the insertion itself and another loan produces
a further objection earlier in the program.

In `through_both` two assignments can constrain the lifetime
of a mutable reference through a borrow of its own target.
At an insertion a further diagnostic can cite both a conflict
and a last use at that very edit. Require those two roles
and the right access mode. Recover the possible issuing
arrows through the declaration itself on intersecting ways.
Separating just one can let another take its place. Separate
all such alternatives, compile the base and require the exact
remaining reports as in 136.

In `before_and_after` the issue before the pattern and the
one in the other arm can compete at a common obstacle. When
testing them in isolation, a loan first created after the
earlier test cannot replace one cited there. Require the
earlier objections to disappear precisely in this case,
checking their issue and later use on the original edit.
Keep the full primary-span prediction at the common
obstacle. As in 136 these are checks on compiler evidence
in examples. No publication decision or general theorem
relies on which competing issue gets printed.
