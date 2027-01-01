# A method on a string literal

In `let books = vec!["Sea".to_string(), "Sky".to_string()];`
there are two new Strings. Neither literal reads a named
String. No earlier value moves or has to stay available
until either call returns. Each result has its own place in
the vector argument list.

Use the ordinary method interface with Self equal to str
and a shared reference input. Require the string literal
of type &str and the built-in dereference followed by a
shared borrow. This leaves an immediate input of the same
type. It has a completion obligation like other reference
inputs. It has no column. This is also the account for len
or to_lowercase when the selected signature fits.

Require the actual constant of type &str, a fresh address
of its referent and delivery to this method. Use the usual
pointer proof. The input must still trace to that literal.
There must be a region edge at the reborrow and no local
loan in the borrow set. The last edge from the actual
operand leads to the call's own binder.

The page reader requires the immediate at this position,
the resolved method, its token, completion and type.
It checks the usual result arrow or scalar receipt,
including which written vector position gets each String.
It must find no invented source owner. The literal is
read in the source listing. There are no new words and
no claim about the text returned by the method.

## The actual result type

The first walk of `"Pine".to_owned()` stopped at the
method signature. The declared result is Self::Owned.
The compiler has already resolved this occurrence to a
String. The same question arises for the output of Add.

Use rustc to normalize an associated result in the concrete
instance. Accept that replacement only if the new result
has **no lifetime positions**. The query erases regions.
It can prove the identity of a closed type but cannot supply
a dependency on an input or establish independence of an
output reference. Preserve the actual inputs with all their
bound and instantiated regions. A lifetime mentioned by
the projection's parameters is not itself a lifetime in
the returned String.

On one side compare this result with the type of the
written expression, on the other with the actual call
destination. The page reader still checks both the
operation type and its consumer. The compiler's type
query is a shared premise of these comparisons.
