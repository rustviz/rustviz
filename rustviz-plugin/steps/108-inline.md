# Which side of the test?

In [nested](108/after_skip.rs), take the outer arm and skip the
inner one. Just after the inner closing brace an assignment to
`e` is legal. The test of `n` is on that very line. No event
occurs between taking the skip and reaching the edit. Keeping
`q` as a reason against assignment here would be a mistake.

Use the [order for a last demand](68-releases.md) for a question
as well. The [instruction check](../src/steps/audit/witnesses/holders.rs)
counts events up to the gap and checks its location against the
whitespace or the end of the statement. Give that count its
insertion byte as a second coordinate. Use the start of the
first line for a run of line starts. The run lies in one gap
between statements so no test can fall inside it.

An ordinary use at event k can still need the reference after
k **previous** events. It has the greatest second coordinate
at that count. A departure at an entrance has the ending byte
of the test instead. A gap on the same count and beyond that
byte is past the departure, even on an empty arm. Apply this
comparison both to the holder and to the last demand reachable
from the issue. The source and instruction walks are unchanged.

In `selected` this accounts for both mutable inputs. In
`still_needed` the later use keeps the loan on the skip too.
The [page tests](page/paths.rs) try edits at the advertised
bytes. Putting the earlier demand back or losing the later
one in [both histories](../src/steps/audit/tests/paths.rs)
is refused by replay, the permission check and the holder check.
