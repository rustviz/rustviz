# A final return without a semicolon

Compare the three [functions returning a reference](49/last_reference.rs).
`return s`, `return s;` and a final `s` give the caller the same
value. The explicit return can occupy a whole last statement or
the final expression of the function body.

## Where the value comes from

A final transfer to the [return place](116-waiting.md) can precede
the drop of a local. The caller uses the result at the exit.

**There is one final transfer.** The [source reader](../src/steps/written.rs)
accepts a return with an operand in exactly two positions. It must
be the final expression of the outer block, or a final statement
with a semicolon and no expression after it. In both positions the
reader checks the operand with the ordinary return rules. Its type
must agree with the function's result. The control expression
itself diverges. Rust can coerce that never type to the result
type on the expression or on the block. Neither coercion creates
a second value.

**The operand keeps its own links and date.** In [value](49/last_field.rs)
follow `&self.0` or `&self.n` to the caller. The [check of the
field](41-fields.md) and [check of the signature](40-witnesses.md)
are unchanged. In [send](49/last_owner.rs) the move uses the
name s. The enclosing parentheses still belong to the interval of
the last statement. The other String has to be dropped.

## What is the last place to insert a statement?

**An explicit final return leaves no gap after it.** The
[history](../src/steps/values.rs) includes a gap before the full
statement. An implicit unit tail can also leave a gap before the
closing brace, where a semicolon lets a reader insert another
statement. An explicit return transfers control to the caller.
Even when the value is unit there is no further question in that
block. Look at the empty line after `return x` in done.

The [independent reading](../src/steps/replay/outline.rs) starts
with the outer block's last expression or final semicolon
statement. If it finds a return there it follows the operand to
its delivery, retaining the full return for the surrounding
interval. The usual replay into the return place and the check of
the possible insertions must both agree with the history.

[Early, nested and empty returns](49/earlier_return.rs) remain
outside this rule. Their neighbour last has a final value and can
be drawn. No path is cut short in the middle of a block.
The [tests](witnesses.rs) check the three spellings against the
compiler and the [page checks](page.rs) follow the marks.
