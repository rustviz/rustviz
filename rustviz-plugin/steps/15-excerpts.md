# An excerpt of a proved drawing

A teacher may want to draw a call without explaining the helper's
body, or leave out the life of an unrelated variable. Every remaining
mark must still be true of the program on the page. For example,
after `let t = s;` the absence of t's column must never leave s
visibly owning its String.

## Rule

[The author pass](../src/steps/author.rs) recognizes directives
only in ordinary end-of-line comment tokens. Allow space around
the colon and text after the first word of the request. A
documentation comment, a string containing the same bytes and a
block comment have no such effect. Omit the directive comment
starting at its two slashes. Keep that row unless the whole helper leaves.

* `// rustviz: skip` on the start of a function omits its entire
  drawing, including nested functions. A call from outside that
  interval belongs to the caller.
* On the start of a `let`, `skip` requests all its binding columns.
  Omit a group only if it is closed under the full obligations below.
* `// rustviz: hide` on the first line of an [eligible helper](19-hide.md)
  omits its code, its drawing and ordinary `//` lines immediately
  above it. Otherwise the request has no effect, even on a `let`
  that could have been skipped.
* On an ineffective request or unknown keyword the author gets one
  diagnostic on the original line. A request which removes something
  on the row is effective. Students see the range of missing rows.
  The reason for a refusal goes only to the author.

A `skip` can address several starts on its row. A function
starts with its declaration, including visibility and independently
of preceding attributes. The column rule uses the statement's
start, even when the identifier is on a later line. A comment in
the middle of a body has no default target.

## S · The listing

A declaration can affect a drawing far from where it occurs.
An unused function can contain a macro invocation which contributes
an implementation to the crate. A type alias can connect `Copy`
to the type of a visible variable. An import can determine which
macro a call invokes. Even matching every printed name would leave
the question of changed implementations open.

Preserve the original coordinates. Omit the entire run of rows
of a hidden helper with its comments. Adjacent runs share an
unnumbered line giving the original range and function names. [The helper rule](19-hide.md)
requires an isolated declaration, without attached attributes, whose
removal cannot give a surviving name another meaning. Elsewhere
retain the prefix before a directive or the full row. The omitted
line comment supplies no item or expression. Its line break stays.
All surviving statements retain their original positions and dates.
The [source reader](../src/steps/audit/code.rs)
requires exactly one row for each remaining input row, in order,
including blanks. It checks the UTF-16 ranges on these very rows. If any
character needs a substitute for XML, the [file has no
drawings](source-and-arrival.md). The
[compiler edits](../../rustviz-lib/tests/common/page.rs) address
the original program including the comments.

**Which functions can `skip` cover?** Read complete
function intervals in the original source. Require an original
definition as well as an original span for a request to start.
A macro may forward every token of a generated definition. Keep
the maximal intervals requested by `skip`. In source order, two function
declarations are either disjoint or nested. An entry is omitted
exactly when its heading is contained in a requested interval.
Charge it to the outermost such start. Keep the inventory entry
and its physical address. In [the example](15/excerpts.rs),
`prefix` and `prefix::child` have no drawing. The request to hide
`take` is refused. Its attributes and nested definition stay visible.

[The audit](../src/steps/audit/listing/authors.rs) counts newlines
in the token stream and checks both the directive prefixes and
the requested rows. It obtains eligible function spans from the
compiler's item nodes and finds the first maximal interval ending
after each heading starts. An earlier interval cannot contain the
heading and a later interval starts too late. Compare the resulting
set of decisions exactly. A false claim of a skipped function
would otherwise lose a complete group without any notice.

For `hide` the writer and reader share the [compiler test](../src/steps/author/hide.rs)
and [printed name check](../src/steps/author/printed.rs). Only the
first declaration on a line could take the whole line. The writer
checks the text on either side of the function separately and walks
back over its comments. The reader matches the declaration rows,
less whitespace and the directive, to the text of one compiler
item and finds the comments by reading forward. It checks the
omitted rows, the name, the owner and the reason for each refusal. The [tests](page/hide.rs)
compare the surviving arrows with `skip`, the refused requests with
inert directives and the proposed borrows with rustc.

## E · Which columns can leave?

Freeze the complete obligation account of one admitted, verified
function **before placement**. In particular, combine an immediate
argument with its release using the *full* event order. A [result
arrow](19-arrows.md) already has both its endpoints. When placing
it, test adjacency on the original indices and retain every cut.
Deleting a transfer can never make distant events consecutive.

Form an undirected relation on occurrences. Identify a binding by
its slot, a call and a construction by their event indices and
a loan by its issue. Identity is local to this function. Never join
two calls just because they say `take`. Use the least equivalence
containing these incidences.

1. A column owns its heading, changes, destructions, intervals and
   closure. Bind declarations with the same normalized name together
   and bind the names of one `let` together. The number in x₂ already
   refers to x₁, even when no line mentions both.
2. A transfer joins its endpoints, its own sentences and all facts
   on its signs. An input to a construction and its completion meet
   at the same product or fresh recipient. Include immediate
   contributions, shared heights and separate signs. Include every
   addressed occurrence in a linked range, including a calculation
   or a name inside a format string.
3. Join a holder to its source. Include pending operands, the issue
   behind a formatting argument, every end and any cause of loss.
   The identity of a reference can constrain a sentence even after
   its loan ends.

Let Q be the slots requested by eligible `let` starts. Let K contain
all other columns, including parameters and temporaries, and all
independent obligations. These include delivery to the caller,
a result passed from one call to another, a constructed result
passed directly to a call and an anonymous result with its own
unkept sign. A call whose result goes only to one new variable can
go with the variable. For example, `String::from("a")` in the
initializer of t can go. In `relay(String::from("a"))` the
arrow between calls is due and keeps that component.

Write `C(X)` for all vertices in a component meeting X. The exact
exception to E is

`C(Q) ∖ C(K)`.

**Necessity.** A fact kept at one endpoint requires its other endpoint,
its whole shared sign, its reasons and its links. The same is true
of each newly required occurrence. Induction on the length of a walk
forces every vertex reachable from K. A component disjoint from Q has
no author request. Thus no further deletion is authorized. In
[joint](15/groups.rs) the arrow from t to relay and the arrow
from relay to take have separate signs for the same call. The second arrow says
“relay moves a String into take.” A test for t's name on x alone
would miss that sentence. A test of only immediate neighbors would
miss the last move in `chain`.

**Sufficiency.** Every generator of the equivalence has all its
participants on one side of this cut. Restriction therefore preserves
each remaining sentence with all its premises and the complete
ordered list of changes on each remaining column. Retain original
slot, event, loan and diamond numbers. The space between retained
occurrences may change. Their order, association, dates and multiplicity
cannot. In `order` the write to t is absent but it still intervenes
between the borrow of x and the return from `see`. The two dots
on line 29 remain separate. Erasing a column also removes the colour
of its occurrences in the code, never their text.

## D and F · Check this precise restriction

The [artist](../src/steps/page/project.rs) unites incident
columns, ports, word occurrences and source links of the completed
composition. It joins all indispensable participants to one fixed
point and removes just the requested classes that miss that point.
Each union realizes one of the incidences above. Conversely every
incidence occurs at a column, sign, transfer, loan or linked range
visited by this pass. The fixed point only coalesces classes that
must stay. After restriction a moment can lose independent closing
dots. Every surviving transfer still has its endpoints and signs.
An empty moment takes no track.

The [reader](../src/steps/audit/contract/excerpt.rs) has neither
these ports nor these equivalence classes. It starts with the
consumer obligations obtained from the replay. It indexes token
positions from the binding and instruction occurrences, relates
each sentence to its required carriers and adds the relations from
loan origins and held arguments. A delivery between calls, an unkept
result and a completion without a recipient
supply independent roots. Two walks of this graph compute `C(Q)`
and `C(K)`. A vertex is visited at most once per walk. Induction on
discovery gives a path from a root. Conversely the predecessor of
any missed reachable vertex of shortest distance would have
discovered it. This proves the computed exception exactly.

Only now check the two panels. Retain the sparse original indices
when checking links and headings. Read the actual horizontal
positions in increasing order for separation. Every retained change,
line, transfer, sign and link must be paid once, every extra one
fails. A group with no columns can still owe an independent return.
A completely empty group is still required by the inventory. Thus
[placement and read-back](delivery-proof.md) apply to the restricted
account. The exception changes neither A–C nor the permissions of
any remaining variable. The [paired tests](../src/steps/audit/tests.rs)
also give the artist a different set of requests, then submit both
consistent panels to the reader of the original. Both an excessive
and an insufficient deletion are refused.
