# What the signature gives us at a call

```rust
fn heading(mut page: String, query: String) {
    let line = page.trim_start_matches(&query);
    let saved = query;
    println!("{line}");
    page.clear();
}
```

The result needs the first argument. Passing a reference to
query for the pattern creates another loan. That one can end
when the call returns. Changing the order of the last two
lines would require the first loan to survive a change to its
owner. This distinction should follow from the two input
types and the result. No list of string searches or trimming
operations could establish it.

## The question about all calls

For a call of a resolved, safe Rust function with a signature
that can be expressed here, use that signature. Instantiate
the item with the arguments chosen at this occurrence. Its
own type parameters are just as useful as those of the
enclosing impl. Require a readable type at every actual input
and at the result. Match the types after adjustments, and
explain the adjustments themselves. A trait projection that
reduces to a closed result can be read by normalization.
Erasing a region to decide which address a result needs would
lose the very fact we want to show.

There are two different ways an instantiated type can carry
a lifetime.

* A region bound by the signature is fresh for this call.
  For the ordinary shared reference result collect every
  input with that same outer lifetime. This list can
  include a receiver, a later argument or several arguments.
  The receiver counts as an input in the type, regardless
  of the notation at the call. For a value result no outer
  input is required in this way.
* If a parameter T is replaced with a type containing
  references, repeated occurrences of T have matching
  lifetime positions. This can tie two arguments and the
  contents of the result. Use the existing
  [whole value relation](20-borrowed-lists.md) even for
  arguments borrowed mutably. Calling a function of type
  `fn(&mut T, &mut T)` can write a value of type T through
  either argument. A diagram of the loans can say that
  both places are borrowed. The signature doesn't say
  their values were exchanged.

Use the [existing result rule](30-results.md) for the first
relation, including its separate check of local function
declarations with early lifetime bounds. Link each required
actual operand to its own source occurrence. The MIR reader
checks the function operand, formal and actual types, input
adjustments, delivery of a by-value receiver or the loan and
activation of an autoref. The replay checks the actual
lifetime instantiation and the incoming and outgoing edges.
An instance of T whose type has references is accounted for
at those positions even when no formal says `&T`.

Read back the callee and selected argument positions from
the resolved source at this occurrence. Independently check
the instantiated lifetime edges against the input and
result places. Thus a writer and a walk agreeing on the
same wrong input still cannot discharge a required arrow.

## Where the item still matters

An arbitrary function of type `fn(&String) -> &str` can
return a literal. Its result still keeps its argument
borrowed. A verified [String view](32-slices.md) permits the
stronger words about a slice **of** that String. The
definition licenses those words. A name spelled the same
way never does. Other operations with compiler support can
have their own evidence. For example, the range key of
Index, the hidden conversions of Deref, promoted constants
and the expansion of vec! are instructions to account for.

A value of type T sent to a function of type `fn(T)` moves
or copies in the usual way. A call of drop on a String can
therefore have an ordinary move arrow. A call of drop on
a shared reference copies it. It cannot authorize changing
the referent before a subsequent use of the original.
A promise about exactly what gets destroyed **inside** an
opaque function would need other evidence.

## When a signature alone falls short

A call through a value may need the value of the callee
itself. A closure has captures and can borrow them before
the call starts. A foreign ABI, an unsafe operation or an
unknown type or lifetime projection needs its own account.
A reference stored inside an argument may itself be the
returned value, for example in `Option<&T>::unwrap`.
Matching that result with the outer address of the
argument would be wrong. A mutable reference result also
needs a checked place to which a later write belongs.
These are questions about the form of a transfer. Asking
for the method's name would answer none of them.

Before changing the readers the 60 library examples had
50 drawings and ten notices. Among 34 controls for free
functions, associated functions, generic methods and
comparisons, only repeat, == and to_string drew. Check
ordinary refills, a reference as Self passed by value in
addition, named inputs to String::from, a call before
each use and a call after a choice. Include references
inside collections and compare calls with similar names
but different lifetimes.
