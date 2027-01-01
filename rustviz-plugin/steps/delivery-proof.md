# Construction and read-back

Fix an accepted file, its compiler records and the positive histories H used by [the page](5-delivery.md). Assume the premises of [the instruction comparison](3-instructions.md). The intended correspondence is per occurrence. It permits common endpoints, grouping words on a dot and spreading one source row over several tracks. It never identifies two events merely because their sentences coincide.

A page says which name a call uses. It makes no claim about which
import supplied that name. In particular, changing an import or
a configuration flag can change the resolved definition in the
compiler record without changing the picture. The correspondence
assumes the same compilation, including name resolution.

## From a history to obligations

**A supplying event has at most one consumer.** Induct on the written expression. A literal has no supplying event. A read, a successful call or a [calculation](9-operators.md) creates a fresh occurrence. Its parent consumes the operand once, or the surrounding statement leaves the scalar unused or destroys the unkept String. Assignment consumes its right side and produces unit without a fresh supply. The return consumes the final operand if there is one. The induction for arguments retains earlier pending operands while the following arguments execute. A new write cannot change the identity of a retained operand.

The writer indexes these uses at their producers. The reader charges producers from their consumers, rejects duplicate charges and inspects all uncharged reads and calls. A read used in a calculation is charged once and adds no mark. A stored calculation is an installation and its return to the caller links the expression. Unkept Strings can never be left over. A named write from an operand has that operand's row since the target precedes the right side. A literal directly assigned to a name takes the target's row. In a block supplying an initializer, a nonunit literal keeps its row and an anonymous unit uses the closing brace. In each column the receiver's write immediately follows the supply, except for a possible replacement destruction. Those are the steps that form the receipt on the destination dot. Moving from and to the same slot leaves a hole before the write and so cannot drop a previous occupant.

**Each [whole result](13-wholes.md) has a disposition, including a Copy result.** An argument to a call leaves no local receipt. A direct incoming read can share its ƒ with the result exactly when both have the same row and consecutive event numbers with no intervening [closing dot](8-scopes.md) or [statement break](19-strokes.md). A read into a call always gets a moment. When the event immediately before the call is such an operand and no binding ends or break falls between them, it is the last moment at that point. Conversely the writer checks the destination and event number of that moment, so it cannot take an earlier input across a later argument. The reader checks the producer’s operands directly.

Every other forwarded whole call result gets a separate ƒ. Two results can be grouped only if the first feeds the second and their events are consecutive on the same row without an intervening closing dot or break. By induction a group consists of an uninterrupted interval ending at its last call. Moving that interval onto the last call’s track crosses no event outside the interval. Each step consumes one sign and advances to a larger event number, so grouping terminates. The reader dates the result sentences as well as arrows and dots. A result above an earlier event or below a later one fails even when all its words and links agree.

**Discards and scope exit.** Each abandoned whole expression is a statement in its own block and has one discard. In completion order match the statements to their ends. A remaining operand without glue ends unused and needs no extra column. Among the drops, the nth statement supplies the semicolon and the nth temporary label. At exit a full slot needing glue owes one drop naming its receipt. Empty slots and moved values have none.

**Every insertion interval lies between dots of its column.** The opening change occurs by the end of the declaration or at parameter entry. The closing change is at the brace. An insertion is between items in a block while the slot is in scope. No interior change lies strictly inside the interval. The permitted breaks can be disconnected because comment interiors are excluded. A write fills the slot, a move empties it, and a copy leaves it alone. These dots determine the contents, including during the rest of the same statement. [Lexical visibility](8-scopes.md) turns a full stroke into round dots while another declaration is selected. At each insertion the shape agrees with the read and exclusive answers. An empty stroke promises neither assignment nor a take. The missing-value reason at a moved gap refers to a unique move number. Only a mutable binding can receive a new value after a move. The additional clause states the condition for renewed use and makes no prediction of a later assignment.

## From obligations to coordinates

**One dot follows a single value.** At any binding, the opening Enter or Empty has no predecessor. Each Write enters through the receipt constructor, including a literal or a self-assignment. A receipt may use a track only if its column is still unoccupied there. A self-assignment is one receipt. Its old value is read first. Each temporary is fresh and closes once. A dot can therefore continue only with uses and finally a closure. A replacement destruction is inside the receipt, before its write. It and an exit destruction cannot share a dot.

The reader does not see the receipt flag. It matches a dot to a nonempty consecutive slice of required changes in its column. After the first change, every nonclosing change must be a Read of that column in H. For example the destination of an assignment is checked at the Write index even if its words refer to the earlier supply. An incoming arrow followed by an outgoing arrow on one height thus carries the received value onward. Two outgoing arrows at the same dot are copies, since a move would forbid another read without a Write. The condition at every shared endpoint, together with nondecreasing tracks, fixes the order of conflicting changes to displayed values. It places no ordering requirement on external effects of separate calls. A call returning unit directly to the caller still occurs in H. Only that result arrow and its sign are omitted.

**A new moment always fits an empty track.** There is at most one transfer in it. The two-sided column margin is at least 52 units and reserves 16 units per heading cell plus 8 units between labels. The reservation allows for wider fallback fonts. The proof assumes a label fits that bound. A turn or a sign center lies 34 units away, and the sign extends 10 units. Additional same-row signs take 24 units each on the receiving side and the largest such group is reserved. Standalone returns and unpaired signs use fresh space at the right. A loop bends into the left margin and returns at a different inclination. The head is tangent to the final segment. Horizontal travel can cross a vertical life line, but a shaft interior may not cover an unrelated dot, sign or another shaft. The writer tests occupied open intervals, endpoints and destruction count, adding a track on conflict. Common binding endpoints can share their dot, whose words append in program order and whose last change fixes the contents of the next stroke. Two drops at that point require separate tracks.

**Adding a body preserves all earlier placements.** Start rows are nondecreasing. Keep the ending row and reserved right edge of each earlier body on a stack. Pop a top entry if its ending row precedes the new start. Each push has right edge at least that of the old top. When the top survives it bounds every earlier body still present. Placing to its right works for repeated, touching and nested definitions. An expired entry below a live one is harmless. A body is pushed once and popped at most once. The reader instead compares measured extents using the greatest right edge whose end row has not passed.

**Two tracks on one row leave room for both targets.** Measure
above and below each centre, taking both maxima over all bodies on
the row. Count the invisible hit strokes too. Reserve 6 units each
way for a dot or straight shaft, 15 above a dot with a star, 14 above a bend
to or from the caller and 16 each way for a loop (10 plus half the
11-unit hit stroke, rounded up). Allow 13 each way for a function
sign and 15 for a diamond, assuming the lettering fits as before.

Take the least even step of at least 22 strictly greater than
the sum of the upper track's downward reach and the lower track's
upward reach. In [siblings](19/call_ends.rs) two 26-unit function
targets need 28. Require at least 28 also in two cases.

* Between adjacent dots of one column. This leaves 16 units
  between their radii for the [stroke target](19-strokes.md)
  even within a statement, as in [around](4/order.rs).
* Before a track bearing a star. In [last](19/swap.rs) line 29 both the read through b and the write through a are 28 from the intervening return.

The reader measures the tracks at the marks, including their
checked shapes and targets, and at the two ends of each same-row edit. It requires separation and the applicable minimum,
then checks that two units less would fail one of these conditions.
An edit between two items on a row forces a new track. This does not change horizontal packing within a track. The largest possible step remains 34 (two loops).
This is a geometric clearance. It makes no claim about the accuracy
of a finger.

**A star is closer to its own dot than to the ink on another
event track.** Measure from the edge of the one-unit caps and
strokes. At the six-unit dot the nearest ray ends at (7, −8)
relative to its centre. The gap is √113 − 7, about 3.6. To
another track require at least 9. Consider the one above, at
distance 28 or more.

* A straight shaft comes down at most 2, the star reaches up 15.
  For a dot directly above, the top ray is closest at 28, with
  gap √296 − 7. The tight case is an arrow arriving from the right.
  Its lower corner is at (15, −23) when the step is 28. The nearest
  point of the vertical ray is (10, −14), giving √106 − 1, about
  9.3. To check the other two strokes, project on the normal
  (−5, 9) of the sloping edge. Even their closest ends project
  at least 104/√106 units beyond the edge before subtracting 1.
  Increasing the step separates all these pairs further.
* The loop and the opposite arrowhead lie to the left. Their
  tips are at least 6 left of the axis. The loop shaft reaches
  rightmost at its start near (−4, −3), well above the star.
  A bend to the caller is on the left and a bend from the caller
  is 34 to the right. Other columns are at least 104 away.
  Signs on the right start at least 24 from the axis, checked
  against every column, leaving 9 beyond the star's right edge at
  15. Allow another 2 for a diamond's corner. On the left keep
  more than 6 clear of the axis. Even the leftmost ray reaches
  only to 6 on the right. As elsewhere we assume the lettering
  fits its box.

Below, 22 suffices since the star ends 5 above its centre and
the next track reaches up at most 16. The same reasoning applies
across rows. Bodies sharing a row have disjoint horizontal ranges,
each reserving at least 52 around its columns. A new body with a
column has a full heading band above it.

On a row that contains a split, a join or the common stem of
a paired return, keep the 36 unit step on the entire row. A slope
can occupy a whole sequence of steps. A paired return has its two
tips exactly one step above and below the stem. These are the
dimensions checked by the branch reader. Elsewhere take the union
of the extents of all the legs, including tracks belonging to just
one visit. Group dots by their actual horizontal position.
An unchosen sibling can occupy a track between two of those dots.
The 28 unit minimum applies to adjacent tracks only.

**Every mark on an event track lies nearer its own source line.** The line of code is centered between its first and last tracks. For adjacent stacks of half-heights a and b, separate their nearest tracks by at least 36 units, or 54 if either row has a split or join, plus 36 for a heading if needed. Increase this distance to |a − b| + 18 if larger. The midpoint between the two text centers then lies at least 9 units from both stacks. Even the baselines, 5 units lower, give the same nearest line. The reader recovers both extremes from the baseline and the declared distance from first to last. It checks them and the count against the measured tracks, tests the midpoint and spacing, and checks the page boundaries. An empty row has one track. Every track of a larger stack must bear a mark or an endpoint of an edit.

**Full ink shows an answer or a settled state.** Fix a surviving
column. An answer belongs to that column and a sequence of physical
breaks or a single [same-row position](19-strokes.md), as established
in B. For the former, read the last track above the first break
and the first track below the last break. For the latter, read
the two consecutive tracks that separate the items. Both give a
nonempty vertical interval. No event changes the column in its
interior. Two such intervals can meet only at an endpoint.

A **stop** on a column is a dot there or a change that reaches
the column from elsewhere. A reference can lose its target at a
dot in another column. A joint loan end can fall at the last
input of a call. Both give the exact track. For a [change of spelling](8-scopes.md) take the first and last tracks of the part of the row containing its terminator. This includes
the end of a `let` whose receipt was drawn earlier.

Cut at every stop and every answer endpoint. An endpoint alone
does not change the state. Where neither an answer nor an
unfinished `let` covers the line, cut also wherever it
stops or starts being settled, as defined below. Each two successive
cuts bound one required segment. The writer merges ordered dates.
The [reader](../src/steps/audit/marks.rs) takes the union, including
dates recovered from other columns. It consumes one stroke per pair,
checking every path against the preceding change and lexical mask.
It also requires the following exhaustive alternatives.

* At the start of an answer require its exact other end, shape,
  state, hit path, dates and caption. No attenuation is allowed.
  Discharge the answer once.
* Before the declaration's final part require the scope explanation,
  opacity 0.32 and no access label.
* For every other segment derive the [expression fact](19-strokes.md).
  Where the state is settled require full ink and the access label.
  Elsewhere require opacity 0.32 and no access label.

In all three cases check the dates, caption, hit path and interactive
group, including its source links. The same target covers both rails.

A second stroke on the same interval, a missed interval, or an
interval crossing another cut leaves an unmatched obligation or
mark. The closed SVG grammar rules out another style, transform
or child overriding the ink. This proves both directions without
assuming that a reader can hover. It assumes the checked stylesheet,
an unmodified host and a display that preserves opacity. The interval is read from the
segment endpoints, with the prescribed widths, dashes and round
caps. Event dots and crossing arrows are separate marks.

**A fact on a join offers no edit.** The key gives edit permissions only at places where you can add a statement. That limit is part of this
argument. The [compiler walk](../src/steps/replay/questions.rs)
finds each specified position itself, including those within a row and the break before
`}` in a block without a value. Its list, with an answer for each name in
scope, must equal the proposed one. The page reader then requires
each of these answers. No statement fits between a final `n` and
`}`, so there the key makes no promise. The exception is code after
an explicit `return`. The borrow checker skips the code there and
accepts even the use of a moved value. That stretch stays faded.

In [value and leaving](15/parentheses.rs) the operand moves on
the row of `name`. Before the close of the operand, try a pair
`(name, { let _ = &name; }).0`. This fails with E0382 in either
function. But before line 14 the operand in `leaving` has closed.
In `(return (name), { let _ = &name; })` the second operand can
never run. Waiting until the semicolon to fade would give an answer
there. Use the end of the [return expression](2-values.md), keeping
all grouping around its operand. Independently read the last statement.
The only allowed explicit return begins with zero or more opening
parentheses and the keyword. Remove the semicolon if present
and take the keyword as the head of the expression.

**Read the completion from the head.** The [page reader](../src/steps/audit/mod.rs)
can now start at a known token. For an ordinary call use the path
in the callee or the method identifier. For a macro use its invocation.
For a construction use the constructor or the opening token of the
tuple. For a [copy through a pointer](18-dereference.md)
use the leading `*`. Read up to the full extent, counting parenthesis depth from
zero at this head. Ignore trivia and any `)` met at depth zero.
Such a parenthesis closes an open **before** the head. For instance
in `((read))(&book)` the two after `read` are ignored, and the one
after `book` counts. Every parenthesis belonging to an operand or
argument list matches an open at or after the head. No other token
of a surrounding pair can follow the operation. Thus the final
token left gives the required date. This works on the keyword
above too. Require agreement even if changing the date would
change no visible line. The [test](../src/steps/audit/tests.rs)
moves a return from a call, an assembly, the end of a function
and a copy through a pointer in turn, with both histories
agreeing and the page redrawn.

Inside a statement you can still add an expression. So ask at every
row, whatever is on it. A state is settled above a row if the changes
drawn above that row are exactly those that have happened before its
first token. A row that starts inside a comment or a string has the
moment of the next token, since neither changes anything.

Between consecutive stops on rows `a` and `b`, the candidate rows
are exactly `a + 1` through `b`. Start just below the upper stop.
End each row's piece at its last track, clipped at the lower stop.
If `a = b` no row starts there and any part left after taking out the same-row edits stays faded. Cutting out
an answer does not restart the count. The writer follows successive
changes and skips to the next change of ink. The reader finds both
neighbours of each piece among all stops and tests each candidate row.

In [nested](15/stops.rs) the triangle for the old book is on the
first track of line 6. The transfer crosses `done`, forcing the dot
of `done` down one track. The first candidate for `old` after the triangle
is line 7. It is too early, since `(title, { let _ = &old; }).0`
still works inside the parentheses. After the assignment the use
fails with E0506. In `whole` even the replacement is assembled
over several rows. Conversely in `immediate` the last dot of `old`
and the loss are on one row. No row supports a read between them.
In `passing` the move has taken place before the next argument and
the dashes have full ink. The [test](page/stops.rs) checks both
ends of each affected stroke.
In `repeated` on the [joins](15/joins.rs) page the
borrow of `price` ends at the second dot of `day`. The same rule
applies **after** a change at a distance. In
[through](36/which_write.rs) the loss on `old` is a stop at the
first dot of `p` on line 19. Above that row `old` was still usable.
That observation cannot justify the dashes below the stop. Apply
the assignment exception below from that height, even across the
second track on 19.

The [row check](../src/steps/audit/marks/connections.rs) also
serves [legs and joins](38-ink.md). It starts from the measured
lines. On a declaration with any line above the final row it
includes both stops of that row, even below the lower ring.

Reads, borrows, moves, constructions and returns of loans have their
dots on the row where they happen. An operand that takes several rows
that is just a name is read, borrowed or moved on the row of
that name. A copy through a pointer must wait until the end of
the base expression. A waiting argument already shows in the line. A [call](11-calls.md) finishes
using its inputs at its own closing parenthesis, even if further
parentheses enclose it or delivery of unit waits for a closing brace.
In `waiting` the line of `book` is double from the row of `&book` to
the return. An added `&book` is accepted at each row between and an
added `&mut book` is refused.
These are the exceptions, on both sides of the check. Each is a pair
of rows, that of the dot and that of the change, and no row between
them is settled.

* An assignment has its dot beside its operand but happens at the
  end of the statement. Beside the first `);` in `assigned`, `fresh`
  has no value yet (E0381). If the variable was full before, the
  state is the same on both sides, as for `price`. In `same` one dot
  shows both the move out of `name` and the store, and between them
  `name` is empty. A reference to the replaced value is lost at the
  same moment, so `r` stays faded. An assignment used as an argument
  can finish sooner. The line is then faded for longer than needed.
* A formatting macro borrows a mutable name where it's written but
  has its dot on the last row. Beside `);` in `printed`, `&mut price`
  is refused (E0502). A name inside the text is only borrowed after
  the other arguments, so that line can also be faded for longer.
* A loan can end with the initializer that made it, as in `grouped`,
  or with the assignment, as in `later`. A name without `mut` can be
  read before and after that, so in `lent` its line stays full.
* A parameter belongs to the body. Nothing above the row of the
  body's `{` settles it.
* A temporary has no name to use.

These are all the kinds of change a column can have. An item, a
closure or an inline constant in a body excludes the function, so no
row lies where the names can't be used for that reason. The
[page test](page.rs) tries a shared and a mutable use at every such
row of this example, after the operand above and before the one
below. Rustc agrees with each full line and contradicts each faded
one. The test names the rows where nothing can be added.

**An observation must preserve the original demands.** The
[grouping test](page/grouping.rs) puts the probe before the next
operand in a block or after a value as a second tuple element,
projecting the first value for its consumer. For the cases tested,
the saved value is ground or already needed by the original
continuation. One case needs a different edit. In `renew` on the
[holders](11/holders.rs) page the last `q;` copies a reference and
discards it. Try `{ q; let _ = &mut x; }`. It works. Trying
`(q, { let _ = &mut x; }).0` would now use the saved copy to assemble
a tuple **after** the mutable borrow. Rustc rejects that change.
A prediction for a break concerns the original program. It cannot
be used to predict an edit that gives a reference another use.

**A receipt can precede scope.** The source walk uses the enclosing
statement. The [compiler walk](../src/steps/replay/outline.rs)
recovers the local including its terminator, independently of the
display date. Require equal byte bounds and the actual semicolon.
For a simple `let` the binding's scope starts immediately after that
terminator. The final row may already contain uses. The scope
sentence names the numbered binding and links its declaration token
and that exact semicolon. Its segment ends by the first track of the part containing that semicolon. The permitted gaps for the new name can begin only at or below the last track of that part. A previous binding can have
its own answers in the initializer. The scope links add no edge to
a different declaration in the [excerpt](15-excerpts.md) graph.
See [lines](15/lines.rs) for same-row uses and a continuation
inside a comment.

## Visible text and links

Each physical row outside a hidden helper contributes exactly one numbered row. The reader compares the XML text to the compiler's normalized source, including the documented control-character substitutions. A shebang is visible text outside the Rust token stream. Inside an admitted body the binding and occurrence tokens are ordinary identifiers or raw identifiers. Callee paths have no braced block. Each identifier component of a path shares that occurrence's function link. Repeated input rules out a drawing. The [excerpt rule](15-excerpts.md) removes directive comment suffixes and omits precisely the rows of an approved helper. Only printed rows enter the spacing test. Line numbers stay fixed. An XML character substitution anywhere in the selected file rules out every drawing in that file. See [S and R](source-and-arrival.md).

**Token order.** The code line sets a left-to-right override. Each styled token or non-ASCII token has its own isolated span on each line it occupies. Within the token stream, the remaining text between spans is ASCII. Direction marks in whitespace and right-to-left names can therefore affect the inside of a span only. The reader checks both the text and the span boundaries. Without this rule, even [two different argument lists](delivery.rs) could both appear as `g(x,0)`.

The writer converts UTF-8 byte offsets to browser units by subtracting the cumulative encoding difference. The reader counts UTF-16 units within each source row. Splitting each linked byte range at line ends and dropping empty pieces gives identical triples. Equal sites on one mark share a number on first occurrence. Every number is used and its range checked. Matching the text of the flattened title alone would miss both changed groupings and changed source positions.

The proof concerns the [serialized elements](../docs/element-ids.md) and the specified painting rules. It assumes the source recognizers and the instruction check, a faithful compiler source map, the fixed CSS and vocabulary, XML and JSON parsing and the arithmetic and resource bounds in [the claims](5-delivery.md). It does not assert that a host cannot transform the result later.
