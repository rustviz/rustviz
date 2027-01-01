# Written constants in a format

The following two lines take different paths on the pin.

    println!("{}", 7);
    println!("{}", 7 + 1);

In the first line the compiler has already put a literal in
the template before making the typed tree. There is no
tuple member, no borrowed variable and no formatter for
the 7. In the second line an argument survives. Rust makes
a reference to a promoted value. An overflow test can
remain in the caller. Neither line gives a student a local
owner for the number. Both still owe the call to println!.

## Where a literal went

Use a partition of the original tokens. Require the macro
path, delimiters and template as before. Every explicit
argument after a comma and optional name must be either
a complete surviving expression at its own position or
one integer or string literal, possibly inside parentheses
and references. No path, other invocation, calculation or
statement can vanish under this rule. Record each such
missing expression by its whole extent. Captures come
from within the template and consume no argument tokens.

The typed reader and the instruction reader supply the
surviving expressions independently. Agree on their order,
the missing intervals, the records for the surviving
arguments and the length of the template data. Check the
resolved constructor against the type and the presence
of original arguments. The nullary package is from_str
for a plain template. With every argument folded it is
from_str_nonconst. A literal partly folded and still used
as a count or debug argument remains in the tuple. Count
that operand once.

The page check will get the constructor and the tuple
from rustc's own expressions. Compare every surviving
address with the recorded supplier. Separately take all
claimed omitted intervals and all actual explicit inputs
in source order. Check their borders, their contents and
every intervening token, including a trailing comma. This
obligation also applies when no argument or completion
mark was proposed. A deleted invocation, a lost variable
or an invented constant must leave a hole.

No output characters are promised. The compiler supplies
the result of formatting. There is no new sentence for a
folded argument. Ordinary call words, numbers of marks
and links to operands still have to read back to the
proved answers. A student reads the spelling of a constant
once, in the source. The reader still judges the key and
the choice of words.
