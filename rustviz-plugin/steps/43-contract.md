# Which questions belong to this visit?

In [two_names](43/one_visit.rs) the user can insert a statement
above line 7. At that point `s` is borrowed through **two** names.
On entering the `if` block only `q` still matters. On skipping
the inner block the borrow ends without an operation on `q`. A
search for the last use along this one path would get both
questions wrong.

## Rule and claim

Join [19](19-answers.md) and [42](42-print.md). Keep the
language through [42](42-print.md), including its limits per function.
Extend the contract of 19 to the entire family of ordinary
visits. The page reader is given the same premises as there on
each visit. In particular it has the typed syntax, including
complete statements and the selectors of alternatives, and the
operations, including their operands and byte positions. For
each visit it can also consult a **candidate** word giving the
numbers of the arms and the sites and arities of the tests.

**Claim.** These inputs determine the words and turns, the
incidence of written operations, every close and statement
break with its preceding operations, every answer in `Shared`
and `Gap` and each departing state. The checks apply before
projection to an excerpt. Among other things the two readings
may agree on a wrong answer about a reference, even one the
user has asked to hide. That agreement cannot pay the obligation.

[The boundary](../src/steps/audit/contract/basis.rs) takes all
the words together. Only the operations, positions, constant
witness, program and candidate keys are available inside. The
reader constructs the other fields, compares them with every
observed field in full, then uses the derived records all the
way through checking the panels. This is a conditional
uniqueness result. In particular A and D1 must still justify
the operation semantics, their positions and operands, access
modes, target identities, the pattern tests and the relation
to MIR. No third borrow checker is assumed.

## A · Projection to a word

[Paths](../src/steps/paths.rs) requires a complete ordered
tree. Each internal prefix has a common next question, with
one nonempty group per alternative in order. At a terminal
prefix there is exactly one visit and no extension. Neither
condition alone identifies the tree of this function.

[Walk the typed blocks](../src/steps/audit/contract/basis/blocks.rs)
in evaluation order. Enter the arms named by the word. In a
straight context there is no decision. At an `if` or an
ordinary dispatching `match` the test itself is straight.
It fixes the next question, its site and all its arms, even
if its value is constant. A missing `else` selects the empty
sequence. A sole wildcard calls for one mention and a walk
of its body on the present word. The word must be exhausted
exactly at function end. Thus by induction on prefix length
every next question is the right one. By completeness every
possible answer occurs. The induction includes the common
continuation of a fork once under each extended prefix.

As a separate witness [the HIR pass](../src/steps/audit/listing/fields.rs)
visits the control expressions in preorder, excluding subtrees
rooted at unchosen bodies. This is the same decision order since
tests have no inner choices, and the restrictions on targets
leave no choice in a left operand of assignment. It requires
every reached test and wildcard, including their actual ranges.
For non-unit tails it locates the innermost supplying expressions.
A call with an argument choice interrupts a chain of block tails.
Its own result and the chosen argument can each owe a delivery.

**Incidence.** Erase data from the operations to obtain a string of
[occurrences](../src/steps/audit/contract/basis/blocks/order.rs).
The walk emits that same alphabet from syntax. A name contributes
a use with its resolved slot and token, including a mention
without a receipt. A statement of declaration adds its empty
slot or a write and any pointer inspection. A compound update
requires the right operand before the implicit read, calculation
and store. A call visits the operands in order and requires
completion for reference inputs. An immediate argument or
assignment from a choice requires a save, except for the fresh
addresses of [28](28-fresh.md). The body result determines the
transfer to the caller, including the absence of a transfer
for implicit or literal unit. This comparison includes operations
with no visible mark.

Erased retirement, discard and destruction have separate
witnesses. In particular every entrance or installation needing
drop glue incurs one debt on its receipt. Moving or destroying
it cancels that debt once. An installation cannot displace an
unpaid receipt and none may remain at exit. This is separate
from determining the right *cause* of destruction, including
the replacement pair of [37](37-order.md), the reverse order
of departing slots, and the tested temporaries of
[32](32-tested.md). To check the order, read backwards from
each close cut through its suffix of named destructions and
storage deaths. In declaration order expect a drop naming
the actual receipt for each full slot needing drop glue and a
retirement for each local mutable reference, even an empty
one. Each must be at that brace. The required suffixes cannot
share an operation since their slots are disjoint. Check that
their lengths account for all such operations.

An unentered declaration has no installation
or close. Its exit cell is the agreed padding `Empty`. This
cannot simulate an entered empty name since the occurrence and
the closing slot would both be missing.

**Cuts.** The result operation of the test is found by following
its block tails. A calculation, a producer and a constant are
distinct. The start cut counts positions through the end of the
test. The end cut counts positions strictly before the end of
the choice stripped of grouping. A block close uses the byte
of the brace. A write from the saved result and the common
destruction of a `match` can be at the following position.
There is one extra case in 2024. The destruction of an `if let`
subject at the end of the success block belongs to the leg on
both visits. When this position is the end of the choice,
include that operation, also for an enclosing `else if` ending
there. The occurrence comparison reaches the same boundaries.
At the lower boundary a non-unit destination surrounding the
choice still owes its own syntactic check. Exactly one transfer
through the selected tail has then occurred. A unit call
delivered to the caller can also have its return there.

## B · Every edit

Apply the margin lemma of 19 to the blocks entered on this
word. Use the completion lemma of 36 for a trailing optional
semicolon. A newline inside a token cannot create a break.
Counting positions before each admitted line start determines
the entire preceding sequence, even at a break just before the
closing brace. Intersect with the entered declarations whose
scopes contain this start and whose statements have ended.
This fixes both the ordered slots and the winning spellings.
A break on just one leg incurs no question on the other leg.

## C · Each name and each issue

Apply the receipt, chain, conflict and contents arguments of 19
to each path. A discriminant read leaves the slot occupied.
A mention requires the actual current receipt if one exists,
without requiring an initialized slot. For a shared pointer
it counts towards region liveness. The obstruction to further
use is still path specific.

**Extension lemma.** For a named carrier with a local issue,
take its last actual requirement on this visit as in 19.
Also consider each dispatch on this visit that has some
continuation with a use of this incoming receipt. The maximum
of these endpoints is exactly the last point at which this
carrier is needed on this visit.

Indeed, before such a dispatch the use is reachable. If an
omitted future use was reachable at some earlier point,
compare its word with this visit. Either the use occurs here
or the first different answer separates the visits after
that point and before the use. That dispatch was considered.
Ties between successive dispatches without operations are
ordered by the ends of their tests. An entrance precedes the
operation at the same cut.

[The calculation](../src/steps/audit/contract/basis/family.rs)
uses just the visits with the **same preceding answers**.
Their incoming operations and positions must agree. The
other arrivals at the same written test can even have
different receipt numbers, as in [earlier](43/one_visit.rs).
The only local loan carriers across dispatch are named shared
references, each with one installation on this visit. There is
no call holding a reference argument across a choice. In 28
the address originates on the chosen leg and has no further
choice before the final call.

Extend the keeper interval of each name separately. Take the
maximum over all holders of an issue for the end of that issue.
If the maximum is an entrance, every incoming carrier still
needed there loses all its uses on entry. Conversely each such
name has that same maximum, since a later reachable use would
give a later endpoint. This gives the entire ordered list of
departing names and all their uses. Losing one of two names
need not end the loan.

Obtain the permissions on each visit from these intervals,
reaching receipts, future requirements for a value, and first
obstacles. Then intersect **every** permission bit at each
written break and slot over **all** visits to that break.
An inserted statement is checked with all those predecessors
and successors. A different arrival cannot lend its receipt
or its contradiction to the explanation of this visit.

## D2, E and F · From obligations to the page

The page reader now starts with these derived visits. Thus
the supports in 36, the changes and released loans on each
leg, the words below a join and the fractions of visits owing
a destruction are all fixed before inspecting the marks.
The arguments for ordering, ink, print and selection through
42 apply to these same obligations.

[Shared changes](../src/steps/audit/tests/paths.rs) include
deleting a silent occurrence with its byte witness, displacing
an unpaid receipt, changing a cut on an empty leg, removing one
carrier or a whole question, and inventing a value for a slot
whose block was skipped. These distinguish the checks from
agreement of the two readings and from reconstruction of the
visible marks alone.
