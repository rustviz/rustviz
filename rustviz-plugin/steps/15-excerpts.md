# An excerpt of a proved page

[The author](../src/steps/author.rs) can request two operations on a
listing. A teacher may want to show a call without teaching the
helper, or to leave out the life of an unrelated variable. In both
cases a student must be able to believe every remaining mark. For
example, after `let t = s;` the absence of t's column must never
leave s visibly owning its String.

## Rule

Read directives only in ordinary end-of-line comment tokens. Allow
space around the colon and text after the first word of the request.
A documentation comment, a string containing the same bytes and
a block comment have no such effect. Remove the directive itself,
starting at its two slashes. Keep the preceding bytes. A directive
can address several starts on its physical row.

* `// rustviz: skip` on the start of a function omits its entire
  drawing, including nested functions. Its code stays. A call from
  outside that interval belongs to the caller.
* On the start of a `let`, `skip` requests all its binding columns.
  Omit a group only if it is closed under the full obligations
  below. Keep the declaration and all the rest of the code.
* `// rustviz: hide` on an item's start requests its entire source
  interval and contained drawings. Include visibility, attributes
  and documentation. Refuse to remove part of another visible item,
  a local inside a visible function or a definition on which a
  remaining interpretation depends.
* On an ineffective request or unknown keyword the author gets one
  diagnostic on the original physical line. A request which removes
  something on the row is effective. There is no student-facing
  notice about the request.

A start is the first row of the declaration, including its
visibility, independently of preceding attribute rows. The column
rule uses the statement's start, even when the identifier is on a
later line. A comment in the middle of a body has no default target.

## S · The listing

Take the compiler text and its resolved items. Recover complete
item intervals. HIR need not retain the full prefix, so extend the
item backwards across trivia, outer documentation and balanced outer
attributes. Only original declarations can begin a request. Follow
the compiler's built-in derive forwarding to the original item.
Ignore the extra method bodies it generates. Compare
[the examples](15/excerpts.rs), including an attribute with brackets
inside a literal, and the [public helper test](page.rs).

We allow a missing definition when a reader can tell a name is
external to the excerpt. For instance `take(x)` can remain after the
helper disappears. We have to exclude a very different case. Imagine
a second `take` whose signature would explain the same call. Erasing
the first declaration inside a block might make the other function
appear to supply the result.

**Sufficient conditions for hiding.** Work from enclosing definitions
and the whole crate's names. Admit only items in module scope or
eligible items of an inherent implementation there. Protect a
spelling with a competing declaration, including a primitive,
extern name or prelude entry. Account for the implicitly imported
prelude by following its path in the compiler's module metadata.
An explicit wildcard import leaves the competitors open, so refuse
the operation. Protect trait imports, user trait implementations,
out-of-line module effects and other unsupported item kinds. Check
inside the entire proposed interval, since a helper can itself
declare a trait implementation. For an inherent item require that
there is no other identifier occurrence to which the item could
contribute. When the lexical test cannot establish this, keep the
item. Built-in derived implementations of a removed declaration
move with the declaration. Reused source is ineligible.

To see the role of these checks, consider a remaining operation.
Local bindings and the extent of the enclosing function have not
changed. In the language of these steps any nonlocal value or type
in that operation has a resolved path, or an adjustment or method
with a resolved implementation. For a different visible choice
after erasure one needs a competing name or a changed implementation.
The former is protected even across namespaces. The latter is why
a trait implementation cannot disappear even if its item name is
absent from every hover. In [copy](15/excerpts.rs) removing the
`Copy` implementation would give an apparently convincing move.
A definition needed for a disambiguating address is protected by
name competition too. This is a claim about the reading of the
drawn vocabulary. It assumes ordinary name resolution and faithful
source locations, as in [S](source-and-arrival.md). It is no claim
that arbitrary omitted helpers, macro expansions or external modules
can be reconstructed from the excerpt.

**Rows lemma.** Sort the eligible intervals by their starts and take
the transitive closure of overlapping *rows*. For a component to
vanish, require every nontrivia token in those rows to belong to
the selected items, and every intersecting token to be wholly on
the removed rows. This also prevents an unmatched end of a block
comment. The residual tokens retain their order and their separating
line breaks. On a retained row only a recognized line comment suffix
can disappear. In particular a line containing both a closing brace
of a previous function and a new item cannot normally disappear.

[The audit](../src/steps/audit/listing/authors.rs) scans forward
from tokens, including complete attributes, and recovers candidate
sites from the crate's definitions. It independently accounts for
competitors, prelude and implementations, reconstructs the erased
intervals, the retained prefixes and the nested function decisions
and compares these sets exactly. A function's inventory entry
remains, with the directive's row and whether its source is hidden.

For every retained physical row i let `v(i)` be i minus the number
of erased rows before i. This is a strictly increasing bijection
onto the printed numbers. The compiler text, all source spans and
all histories stay in physical coordinates. Type labels, refusal
names and dated explanations use v. The source and caption readers
verify the printed numbers, each retained prefix and every UTF-16
range. No erased row is an endpoint or an interior row of a retained
link. Within an intact function v subtracts a constant.

## E · Which columns can leave?

Freeze the complete obligation account of one admitted, verified
function **before placement**. In particular, combine an immediate
argument with its release or combine an input and a forwarded result
on one sign using the *full* event order. Neither operation may be
repeated after deletion.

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
initializer of t can go. In `relay(String::from("a"))` one
sentence about the two calls is due even if t goes.

Write `C(X)` for all vertices in a component meeting X. The exact
exception to E is

`C(Q) ∖ C(K)`.

**Necessity.** A fact kept at one endpoint requires its other endpoint,
its whole shared sign, its reasons and its links. The same is true
of each newly required occurrence. Induction on the length of a walk
forces every vertex reachable from K. A component disjoint from Q has
no author request. Thus no further deletion is authorized. In
[joint](15/groups.rs) the sign on t's input to relay also says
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
loan origins and held arguments. A second sentence required on an
input sign, a free result and a completion without a recipient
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
