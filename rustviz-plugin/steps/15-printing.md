# Printing a whole value

In [queue](15/print_whole.rs) the last use of `view` is in the
string on line 9. A mutable borrow of `bag` just above that line
would conflict with the shared loan. Just below it the borrow works.
The move to the caller works too. In `reuse` we can even drop the
old vector and still use the text that describes it.

## Membership

Allow any [whole](13-wholes.md) or one shared reference to it in
each **address** position of [step 12](12-formatting.md).
Keep the same grammar of direct standard invocations, templates,
bare local arguments, captures and counts. In particular, a width
or precision supplied by a variable still takes a plain `usize`.
`println!("{p:?}")` can print `p: Option<String>`.
`println!("{:?}", Some(s))` still has a computed argument.
The later [extension for calls](printing-calls.md) admits
`println!("{}", bag.len())`. It leaves `Some(s)` outside.
An implementation of `Debug` or `Display` in this crate is allowed.
Its body is a separate function with its own membership decision.

## A · What passes to the formatter?

Fix the checked call at one of the formatting sinks and its ordinary
continuation. For an argument of type `T` rustc builds a tuple field
of type `&T`. A formatting record reborrows through that field and
uses the appropriate `Argument::new_*`, with the actual type parameter
`T`. See `core/src/fmt/rt.rs` on nightly-2026-05-01. The formatter's
receiver is shared. The other argument, the mutable Formatter, belongs
to the machinery of the sink. Neither the new record nor the sink
moves a field out of the caller's value.

This is a statement about the caller's borrow check. A user
implementation might print something unexpected, inspect a box,
delegate, change unrelated state, panic or never return. The borrow
checker needs its signature, even if the body is available. Nothing
here assumes a traversal, particular text, absence of effects or
even one dispatch per record. The allowed sinks return `()` or
`String`. No region from an input is passed back to the caller.

## B and C · Which addresses keep loans alive?

Let `U` be closed under the whole-type rule. There are exactly
two cases for the new argument types.

* For `T = U` there is a new loan of the slot. No local reference
  is stored in `U`. The use of its address is a shared access even
  when the whole is Copy. In `tuple` no copy of `p` is passed by
  value. In `mail` the box remains inside the option.
* For `T = &U` the new loan is of the **reference slot**. The
  corresponding tuple field also carries the old origin through
  that reference. A shared reference to an external input has no
  local lender to invent. A local origin, as in `queue`, has to
  remain valid through the use.

A trait obligation may impose a longer lifetime. For example, if
the only Debug implementation is for `&'static P`, a reference to a
local `p: P` cannot supply it. The issue would have to survive
invalidation of `p` at storage death or function exit. Analysis MIR
here has a route to that end even when a callee never returns in
execution. Rustc rejects that body before membership. An external
static referent would impose no such demand on a local owner. Its
reference slot is still borrowed for the print. Extensions with loops
must check this reasoning on the borrow checker's graph, including
false unwind edges to cleanup and unwind resume.

Thus the lifetime positions visible in the admitted caller are
precisely those in the [address and record proof](12-formatting.md).
The same argument applies through recursion in `U` because the
closed graph introduces no additional region. Every address has
a record, every record reaches the packaged arguments, and there
is no editable cut inside that chain. The old origin can be needed
longer by another holder. An address made only for the sink expires
on return. No new address escapes in the result. In particular
a later assignment in `reuse` cannot invalidate `earlier`.

For an insertion before the invocation a take must still leave
each future addressable slot initialized at its use. An exclusive
access must respect every earlier loan needed through the sink.
An insertion after it need only respect the remaining holders.
These are exactly the [whole-value tests](13-wholes.md) on the
extended suffix. No new rule for editing is needed.

## D1 and D2 · Match the call and its marks

The [source reader](../src/steps/written/format.rs) requires
unadjusted local arguments under generated shared borrows. It
predicts one issue per tuple field and charges the actual records
to their field indices. The [instruction reader](../src/steps/formatting/instructions.rs)
starts at the sink and reconstructs the package. In particular
the type of the record's shared input must agree with the field
reborrow and the instantiated constructor. The tuple operand must
be the address of the corresponding actual user local. Equality
here is of compiler types modulo regions, before replacement by
display names. The [loan replay](../src/steps/replay/loans/format.rs)
checks the regions and uses separately. Compare issues, old
origins, records, sink, ordinary ends and subsequent disposition.

Apply the [page check](../src/steps/audit/contract.rs) of step 12
to these events. Each direct arrow with the words “until it returns”
accounts for both a new issue and its end when the two fit together.
A loan behind a reference can need a separate returning arrow, as
`bag` does on line 9. The end of this loan says nothing about a
different loan that might survive. Match the borrow links to the
written argument or capture, the sink to the right invocation and
each return to its own issue.

## E and F · Read it back

At a call read the incoming dashed arrows in evaluation order.
Count addresses, even for types whose values can be copied. In the
[custom formatter control](wholes.rs) `"{x:?} {x}"` needs two
conversions of the same capture. Its single address has one arrow.
Two explicit arguments naming `x` would have two. Read the return
of each loan at its own sign or at the combined sign just described.
Follow any resulting String as an ordinary owned result, including
its drop if unused. The records and private tuple create no source
variables, editable cuts or additional public transfers. Conversely
every argument and every loan behind one has been accounted for.
The [page controls](page.rs) distinguish the combined and separate
ends. The [driver cases](wholes.rs) compile both edits in `queue`.

### Names and exclusions

The actual definition and field index still determine where
each value goes. Render named definition components with their
raw prefixes and retain the compiler's disambiguators. For a named
field read its written label after resolving the index. Compare
[raw_names](15/raw_names.rs), including the shorthand on line 12.
An anonymous enclosing block can still have a compiler name such
as `_#1`.

An outside function can supply a more specific notice when the
source reader stopped at a written `if`, `match` or assignment with
a block on the right. Demand the delimiters of the source block.
Destructuring assignment is also lowered to a block, with a let
introduced by `AssignDesugar`. Its span can be entirely ordinary
source. The let identifies the translation even if a span has
surprising endpoints. See [pair and ignore](16/reasons.rs).
For a function defined in an `impl` the enclosing item already
settles membership. Check the definition itself. Neither calling
such a function nor defining a trait's default method makes that
body an impl item.

Each notice names one sufficient reason for exclusion.
Use the recorded rejection, never a search for syntax elsewhere in
the function. The [mixed example](15/notices.rs) has a later `if`
in `pattern`. Its binding already failed. A loop and a lowered
match used by another construct do not earn a written `match`
notice. Group the same reasons in definition order, keep author
omissions silent, and check the entire inventory and each sentence
before publishing the neighboring bodies.
