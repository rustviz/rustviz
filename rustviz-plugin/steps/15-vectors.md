# A vector with no elements

In [empty_vectors](15/empty_vectors.rs), both `first` and `call`
move a vector to `saved`. Only one has a ƒ on the page. On line 6
the writing is a list. It makes an empty vector without taking
any elements. On line 11 the writing is a function call. It too
returns an empty vector. Both have the same ordinary drop on the
closing brace, even though neither contains a Ticket.

## Which expressions count?

Add **a direct empty invocation of the standard vector macro**
to the [whole constructions](14-construction.md). Require the
[closed vector type](13-wholes.md), including its inferred element.
Any of the three Rust delimiter pairs works. Comments and spacing
do not supply inputs. Resolve the macro itself, including an alias.
Keep all earlier rules on the surrounding expression. Charge one
completion on the final line of the invocation.

Compare the two occurrences in `both` with `namesake` in
[which_vec](15/which_vec.rs). A macro with the same name, even one
expanding to exactly the same library call, is outside. So is an
intervening wrapper. There is no rule here for `vec![s; 0]`. The
repeat arm evaluates `s` and calls `from_elem`. An empty result
would be insufficient evidence for zero inputs.

## A through C · One new occurrence

Work at the same compilation and with the same ordinary successors
as in [13](13-wholes.md). On the pinned compiler, the empty arm in
`alloc/src/macros.rs` expands to `$crate::vec::Vec::new()`.
The actual `vec_new` in `alloc/src/vec/mod.rs` returns a vector
of length zero, with the global allocator. There is no named access
or user operation in the expansion. On return put a single
completed occurrence at the invocation. This is exactly the empty
prefix case of construction. The result goes to the one destination
in the induction for the enclosing expression.

The call is complete before a replacing drop. In `refill` the
first conflict with extending `old` is that drop, before the
installation. In `moved` there is no such drop. The previous
receipt is in `saved`. Its transfer to the caller leaves just the
new vector to drop on exit. A whole drop says nothing about freeing
storage. The old [retained-drop check](3-instructions.md) applies to
every candidate, even an emptied scratch.

The private computation has no input or carrier, and no editable
cut. It cannot change the obligation of an earlier pending argument.
In `waiting` in [empty_arguments](15/empty_arguments.rs) the
address saved for `compare` still needs `bag` above line 8. A take
or a mutable borrow there fails. Both work above line 11. The
insertion and keeper proofs therefore extend by the zero-input case.
In `grouped` a statement fits above line 25. It does not fit above
the invocation inside the parentheses or inside the comment.
The [block rule](2-values.md) supplies that extent independently
of the date of the list.

## D1 · Why there are two readings

Use the [standard invocation check](../src/steps/expansion.rs)
on a resolved expansion. Its parent must be the root and its call
site must be written. Check the nonlocal diagnostic item
`vec_macro` in `alloc`. Recover the path through the bang, the
matched delimiters and the empty token sequence between them. In
each reading consume one distinct bang of the original function.
The [formatting invocations](12-formatting.md) account for their
own bangs. A joint `!=` needs none. A forwarded occurrence whose
inner spans all look ordinary still leaves an unclaimed bang.

The [source walk](../src/steps/written/vector.rs) expects an
unadjusted HIR call to the resolved zero-argument constructor in
this very expansion. Check the function's type argument, result
and element under the same rule as an explicit `Vec::new`. Predict
one construction, with the actual invocation as address and no
element obligations. No visit to generated library syntax can
supply a second expression.

The [instruction walk](../src/steps/vectors/instructions.rs) starts
at the actual normal-path call. Check the function operand,
instantiated signature, annotation, zero operands, unprojected
destination and return type. Match the expansion of the terminator,
function span and callee. An anonymous result declared at a generated
location has a matching StorageLive before the call and StorageDead
after it. Check these in successor order. A return place or named
binding can be written directly. The returned value still takes the
ordinary installation, forwarding and drop path.

These cases exhaust `as_operand`, `as_rvalue` and `into` for the
generated call in `rustc_mir_build/src/builder/expr`. An operand
uses its own scratch. A direct destination is passed through.
The expansion introduces no other operation on the ordinary path.
The lexical outline checks one complete written site and the
corresponding canonical annotation per actual call. It makes no
call obligation for the same tokens twice. In `two` both generated
calls point into the very same library line. Their expansion
identities, written heads and destinations are distinct. Match
the two completions to the two eventual operands in order. No
private instruction bypasses path sizing, the audit of cleanup,
the loan comparison or runtime drop tagging.

## D2, E and F · What marks pay for the list?

Compare the entire histories, including the zero positions,
result type, occurrence, consumer and gaps. No standard call mark
is owed inside this checked construction. The [construction
rule](14-construction.md) gives the fresh binding its own receipt.
Otherwise it gives the list a number, even for a result going
directly to the caller. The receipt at a fresh column or the
outgoing diamond specifies **empty** and the type. Its link goes to
this written path and bang. A replacement has the same public order
as any other whole replacement. The
second panel reader requires those words, endpoint and dates.
In particular it still requires both occurrences on line 28.

Read a list exactly where the linked result is made. There are no
earlier element deliveries to find. Follow its one result through
the existing reading of installations, replacements, calls or
outer constructions. A later stroke describes ownership. It does
not assert that a future receipt of the same type must be empty.
The [tests](vectors.rs) check the cuts and actual compiler edits.
Other tests exchange evidence between the two invocations and
alter both copies of the visible assertion of emptiness.
