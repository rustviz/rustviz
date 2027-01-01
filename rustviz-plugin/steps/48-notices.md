# What stopped the drawing?

In [this example](48/early.rs), the two uses of `if` in
`before` and `store` have the same condition and call. In
`store` the block also contains `return`. A reader who stops
at the type of that block has already established exclusion.
But neither the type of the block nor the mere presence of
`if` explains the difference to a student.

## Rule

Keep the class of [47](47-beside.md) exactly. A function can
supply a proof that **some necessary condition** of this class
fails. It need not supply the whole complement of the class.
Keep the first membership failure in the trace. It plays no
part in selecting the proof below.

Take an ordinary free function that has a written `if` or
`match` and a unique faithful source. Its declarations,
expressions and patterns belong to this body, excluding items,
nested bodies and compiler-generated dispatch. A short-circuit
operator can appear anywhere in the body, including an operand
of the condition. It creates a control edge whether or not
either operand has effects. We do not attempt to evaluate it.

Collect triples of start byte, end byte (exclusive) and reason.
For each occurrence use the following construction.

* Select an explicit lifetime, type or const parameter at its
  declaration. Elided lifetimes and the synthetic parameter of
  `impl Trait` supply no such evidence.
* Select a destructuring `let` at a tuple, struct, tuple
  constructor or slice pattern. Select `&&` and `||` at their
  operators, a loop at its expression and a nonterminal
  `return` at the return expression. A return occupying the
  entire final statement or tail of the function is exempt
  from this last test.
* For a guarded arm take the guard. Otherwise inspect the
  whole pattern. Look for a binding at any depth. In its
  absence distinguish a range, an or-pattern, fields written
  in a constructor pattern and a path resolved to a constant.
  Apply the same pattern test in a direct `if let`. A `_`
  there is itself an obstacle.
* For a lone unguarded `_` arm two further obstructions are a
  subject other than a local place named by a path, and a
  result type other than `()`. Take the subject and the
  wildcard respectively. A lone unguarded arm testing one
  scalar literal or unit variant supplies its own pattern.
* In a longer match select a pattern covered by earlier
  unguarded patterns, as defined below.

Use the lexicographic minimum. Reason order for ties is the
inventory order. This convention fixes which true sentence is
owed when several apply. There is no promise that removing
one obstacle will make the body drawable. When the set is
empty retain the older positively checked specific refusals
or the general exclusion. In particular the keywords `if`
and `match` have lost their sentences.

## A through C · Sufficiency

All admission rules and all three readings of an admitted
history remain unchanged. The additional relation is on
source occurrences. For every triple we need to prove
incompatibility with admission, including when the occurrence
could never be evaluated.

The signature rules reject explicit parameters. A `let` in
the language binds exactly one plain name. A loop has no
production. The only return production occupies the function
exit. The scalar calculation rules exclude the two operators
that can skip their second operand. The closed forms for
standard invocations contain no further student operations of
these kinds. These are syntactic restrictions, preserved
under embedding at any depth of the admitted grammar.

For a decision the alternatives must be unguarded, without
bindings, and selected by individual literals, fieldless
variant constructors or the residual pattern. Resolution
distinguishes a constant from a constructor even under
renaming. The sole exception for one arm is the local
mention of [33](33-mentions.md), in unit position. It puts
no demand on the value of that place. The `if let` rule
requires a proper test.

For the coverage test accumulate unguarded literals and
unit-variant constructor identities, and separately remember
any unguarded wildcard. A scalar key stores sign and
magnitude, equating the two signs of zero. Byte, character
and Boolean literals contribute their numeric values. The
scrutinee fixes the scalar type. Equality of keys implies
equality of selectors. The converse is unnecessary. For a
Boolean or an enum whose list of variants is closed **in
this crate**, the number of distinct such keys can also
exhaust the domain. The qualification matters here. The
function may have failed membership even before the first
arm. See the [correction for an open list](54-domain.md).
Induct on arm number. Each remembered
selector is covered by the preceding arms, whether it was
first added by an already covered arm or by a reachable one.
After a wildcard or exhaustion all selectors are covered.
Thus whenever the algorithm identifies coverage there is
no remaining case for this arm. This contradicts the
nonempty alternatives of [22](22-match.md). The argument
uses no information about the particular value tested.

## D through F · An independently locatable sentence

[One traversal](../src/steps/barriers.rs) descends from the
body, retaining a running minimum. The [other](../src/steps/audit/barriers.rs)
enumerates the indexed nodes of the compiler owner and
selects those belonging to this body. The body edge of a
closure or anonymous constant changes the enclosing body.
An item has its own index. Thus each considered expression
or declaration corresponds to the same occurrence in the two
enumerations, regardless of order. The parent decision
enumerates its arms, in source order, on both sides. Both
depend on rustc's resolution, types and mapping of spans.
The second reading uses the listing's source addresses. It
knows neither membership failure nor proposed obstacle.
Taking minima commutes with enumeration. The listing check
also demands absence of such a proof on an admitted function.

The [inventory](../src/steps/page/mod.rs) gives the kind and
the exact range as `notice` and `notice_site`. The reader
validates presence, kind and range before grouping by kind,
then recovers the names and parses each grouped sentence in
order. Author omissions stay silent. Limits and the file
boundary retain precedence. The coordinates are available
to an editor. The visible sentence identifies the reason
and functions, without promising a visible selection of the
occurrence. The panels, marks and insertion intervals are
unaffected.

In the [mutation test](../src/steps/audit/tests.rs), even
the second of two identical `&&` operators in the same
function fails as a replacement. [These comparisons](page/notices.rs)
read the individual locations, including a repeated case
written in a different radix. The English interpretation and
the trust in the compiler interface are premises throughout.
