# Reading a number

```rust
fn price(text: &str) -> i32 {
    text.parse().unwrap_or(0)
}
```

Do we need any rule for the function named parse? Rustc has
already picked a method for the type argument i32. On this
compiler it returns a Result whose error type is the
associated type of that implementation of FromStr.
The success and error values are both whole values and
neither has an input lifetime.

## Which signature?

Look inside the result of a substitution for aliases. When
there are any, ask rustc to normalize the result and check
the answer for *any* remaining alias or lifetime. As in
[the argument for ordinary calls](84-library-calls.md),
use normalization which erases regions only for a result
which has none, even erased ones. Keep the original
lifetime binders and types on the inputs. Erasing the
lifetime of the first argument would hide the obligation
to hold the text through the call.

Use equality with the actual type of the expression, and
separately with the destination of the compiler call. A named
result must have the same type. For `parse().unwrap_or(0)`
account for the first result as the actual receiver of the
second call. The caller of either function sees only a
successful return, even when the source uses unwrap.

## Which types?

A Result has two variants and two type arguments. For the
closed case, both components must themselves pass the
whole-type checks. As for other whole values, each
component must be inhabited. This leaves an empty error
type such as Infallible outside. Use the order of the
arguments for the spelling. Distinguish the library definition from a
local name, even one spelled Result. Restrict constructing
and opening variants to those supported by the ordinary
tag and aggregate rules. A stored lifetime in one variant
would need an offset for that variant in the table of
positions. In particular the slot of E in Result<T,E> is
not in general the first. The closed rule makes no such
assertion about a stored address.

For a non-generic library type with a closed definition,
such as the error of integer parsing, use the same structural
check as for a local data type. See [whole values](13-wholes.md).
Read all fields, including private ones, and all variants.
There must be no hidden reference, user destructor, unevaluated
predicate or unhandled constructor. Use its compiler name,
qualified to distinguish it from similarly named local types.
These checks grant no right to name a private field or
construct the value. They are sufficient for receiving the
whole value, passing it, or letting it go out of scope. Use
the compiler's Copy and drop queries for each actual type.
A failure type can make the whole value move even for a
successful conversion to an i32. The drawing cannot know
which variant was produced.

## Experiments

Try an integer, a float and a bool. Take a default by value,
unwrap without a default and save the Result before making
the second call. Try both a String and a reference to the
text. After a parse of text borrowed from a local String, try
clearing the String before inspecting the Result. Compare
moving the Result and then examining it, with an entirely
Copy Result. A same-spelled local type is a separate control.

In the compiler controls an old String can be cleared or moved
after parsing to a number, char or bool, before unwrapping.
Moving a Result and then unwrapping the old name gives E0382
for all four parse results. A Result<i32, ()> instead copies.
A Result<i32, String> moves even when constructed with Ok.
A Result<i32, &String> can be copied, but clearing the String
before the last use now gives E0502. Typing by the success
case alone would have got two answers wrong.

## A name on the page

Reserve Result for the library definition, applying the
same local name rule as for Vec. A closed external type
can enter the graph without any change to the rule for
constructing one. In particular, recognizing a parse error
does not enable a match on its private representation or
assume that an external enumeration is exhaustive. A
displayed external path starts with ::. Verify that
abbreviations of long types at the next break still have
the same heading and the right transfer.

## Also ask for the old subscripts

In the first build all eighteen closed controls drew,
but three existing drawings of a title leaving its list
were lost. The page could not check the copy. Rustc accepts
it and allows the list to go out of scope. A projection can
occur *below* the lifetime of the result. For example the
declared output of Index is a reference to its associated
Output. The ordinary solution for a closed type would erase
a lifetime here. The earlier implementation kept the bound
type in this case. The walk for the lifetime positions of
an already checked Index call still needs that exact type.

Distinguish the two questions. Use a closed normalized
result for an alias only if there is one. Otherwise keep
the entire original binder for a position walk. For
admission by signature require an actual type with all
its aliases resolved. A reference to a projection cannot
gain admission by losing its regions. A separately proven
operation can still have its lifetime positions checked.
