# Does the text contain this word?

```rust
let present = text.contains(&query);
if present && !query.is_empty() {
    text.clear();
}
```

With two mutable Strings the search borrows text as a string
slice. Rust passes an address of query to the pattern parameter.
It need not turn the second argument into another slice. On
the pinned compiler this call instantiates the method with
`&String`. The answer is a bool with no lifetime. It cannot
keep either address. The next operation in this example has
its own reason to borrow query.

## One signature

Use the resolved inherent method on str. For a search, verify
the two inputs and the bool result at this instantiation. The
first input has the bound lifetime of a shared reference to
str. The pattern type occurs once, in the second position.
Neither the receiver nor the pattern shares a declared lifetime
with the answer. Thus the existing account of independent
arguments, including the separate lifetimes of an existing
reference and a borrow of its slot, applies unchanged. The same
rule covers contains, starts_with and ends_with. The call can
be written with a dot or with both inputs in parentheses.

The two reads of the signature are distinct. Start from the
compiler's adjusted written arguments and the chosen pattern
type. In MIR check the definition and the instantiated formal
types against the actual operands. Continue to require the
existing evidence for the creation, conversion and final use
of each reference and for the actual position of every input.
An identically named method cannot acquire these premises
from its spelling. A predicate closure has effects of its own
and requires the separate language for closures.

## Added uses

Rustc accepts reading text while computing the pattern.
It rejects changing text there with E0502 and moving text
with E0505. It accepts changing query in the same place
before taking its address. Both can change once the search
has returned, even with a later use of present. Each statement
is subject to other readers of the same variables.

I tried the parameter forms before changing the plugin.
Rustc accepts a char, a string slice, an address of a String,
an address of a string slice and a slice of chars. It rejects
an owned String, an address of an address of a String, and
an address of a char with E0277. These observations concern
the current standard library. The drawing must check the
signature for the program at hand.

## The address of a slice

The first test of `text.contains(&query)` for query of type
`&str` found an assumption left over from comparisons.
An argument of type `&T` with T instantiated as a reference
has a bound outer lifetime. An argument P instantiated as
`&&str` gets **both** lifetimes at instantiation. The MIR
of the search gives three edges at the call. Each actual
position feeds its own formal position and the formal inner
lifetime outlives the formal outer one. The two positions
must be distinct. Use those edges to justify this second
case. The ordinary check for the outer call argument applies
to both. A borrow of the variable holding the slice must
therefore survive until the search uses it.

## The receiver can be a place

Compare `names[0].to_string()` on a list of Strings and on
a list of string slices. In the first case the method borrows
the String *in the list*. The index call already supplies
its address. Rust passes a shared reborrow of that address
to the method. In the second case the same brackets give
the address of a reference. Rust can read the stored address
to use str, as in [84-passing-a-title](84-passing-a-title.md).
The list need only last through the read. Use the receiver
type and existing adjustment evidence to tell these apart.

A receiver borrowed in place uses the same rule as the
address for a print. Check the corresponding subscript, the
shared adjustment on that place and the first actual input
to the resolved method. Other arguments cannot affect which
input was the receiver. A slice of a String can itself be an
indexed place. Whether the address remains needed afterwards
depends on the returned value and its uses. Consult the usual
rule for such returns.

In `names.push(names[0].to_string())`, for Strings, the
reservation for push starts first. The list can still lend
to the subscript. The new String that to_string returns can
reach push without borrowing the list. Require the old loan
to end before push takes exclusive access.

For an indexed String, as_str receives an address of the element.
It is a call returning an address. The enclosing list cannot serve
as a named String in the special sentence for `s.as_str()`. Use
the usual result rule for a receiver that comes from a call.
For contains or trim reached via the implicit conversion, retain
the slice already found at the receiver. Read back “A string slice
is passed to contains” on the ordinary loan of the list, and
check the actual subscript and the later end. Giving the same
sentence to to_string would claim a conversion that never took
place.

## An input of an operator

The first test of `books[0] == books[1]` on Strings exposed
an additional assumption. Rustc passes the two element addresses
to PartialEq. The drawing asked for two copies of Strings.
On numbers the same expression copies two numbers. Use the final
adjustment for the question of whether the **place** was lent.
For the converse find the enclosing method or overloaded
operator, then check the exact position, adjusted type and
resolved signature at the actual consumer. A copy does not
satisfy a borrow, nor does a borrow at the opposite operand.

A function returning a shared reference also supplies an address
for a following method, e.g. `first(&a, &b).as_str()`. Check
its original signature including the lifetime requirements.
Like the result of Index the saved address needs a reborrow
before it can count as an implicit receiver. The actual
pointer proof must still follow it from definition to use.
