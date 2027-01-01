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
