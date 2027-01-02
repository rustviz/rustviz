# What can I tell from the key alone?

Try `*r = 9;` just before lines 14 and 15 of
[same_place](19/same_place.rs). Only the second edit works.
The double line is right both times. At both breaks `&r` works
and `&mut r` fails. The last use of q changes the answer about
writing through r. It leaves the binding of r immutable.

The [key](../../rustviz-lib/src/key/key.html) makes a one-way
claim. Given a checked drawing through [73](73-through-fields.md),
take a mark, its column or endpoints and the facts explained at
that occurrence. They imply the row for the sign. The reader
sometimes needs the linked source to select the row. For instance,
two dashed arrows in [two_left_arrows](15/key.rs) point left.
The first leaves price and the second returns to price.

In the key each dashed arrow has a dot at the borrowed end.
It stays on the left so one can compare the two directions at
either thickness. In a drawing there may be dots at **both**
ends. Follow the source or the hover to identify the borrowed
place.

## B · Reading a line

Keep the single edits of [16](16-exclusive.md#b--which-edits-work)
and [17](17-reborrows.md#b--can-i-use-it-one-more-time), with
independent, well-typed replacements of sufficient lifetime.
In [either](19/one_statement.rs) try the two pushes above
line 47. Inserting both in that order fails. **That one
statement** means each edit is tested against the original
program. Read means short shared access. A move takes the value away.
Copying a value leaves it there. Apply the four line rows at
a break where a statement can be added. As in [2](2-values.md),
finish a tail of type `()` with a semicolon before inserting the
statement. By the [partition of the strokes](delivery-proof.md),
each such answer has full ink and a hover. Every [join](19-strokes.md) has a hover too. Within an
expression it gives a fact without offering an edit. This holds
even where the join has full ink, as on p above line 8 of
[through](18/store_tracks.rs). A faded stroke gives no permission
information. It can still locate a declaration's semicolon.

A join cannot generally repeat the answer next to it. In
[replaced](15/joins.rs), name owns a String just above line 139
and again just above 143. Between the two, the dashes above 141
are at full strength. The first argument of keep has taken the
String and the assignment has yet to restore it. Neither nearby
answer applies. The [test](page.rs) tries a use there on both
sides of the line break. The two rows that mention a line's hover promise the edit explanation only where a statement can be added.

At a break take the [reader's derivation](../src/steps/audit/contract/basis/permissions.rs)
of the contents and the restrictions still needed. Call a value
usable as a whole if fully present, still valid and free of an
active exclusive restriction on any part. When reading a field,
apply these tests just to that field and its ancestors. A hole
or restriction on a sibling does not prevent the read. These
tests precede name lookup.

* **Short dashes.** Usability fails. At least one reason is given.
  For example a read of x can already prevent a further use of r
  in [obstacles](17/obstacles.rs). Giving the binding a fresh value
  is a different question. A moved, visible mutable binding can
  receive a fresh value. When a later binding hides it, an edit
  using the same name tests the later binding.
* **Dotted.** The value is usable but lookup chooses a later binding.
* **Thick.** The place is visible, usable and writable, with
  no remaining restriction on it. A field of `*r` can be writable
  even if the binding of r is fixed. Both kinds of short borrow
  work. So does replacement. A later demand can still forbid
  a move, and a field behind a reference cannot move out at all.
* **Double.** The place is visible and the value usable. Mutability
  rules or a remaining restriction rule out an exclusive borrow.
  Either a shared loan or a reservation suffices to prevent a
  move. Where the type and route permit a move, taking the
  current receipt away fails if the suffix still needs it. A use of a
  replacement value or a drop at scope exit does not require
  keeping this one. Passing a Copy value leaves the original
  in place.

  In [before](17/obstacles.rs) look at the double line for r
  just above lines 5 and 6. In both places no borrow blocks
  a move. Inserting `let other = r;` above 5 would leave the
  next reborrow without its supplier. Above 6 the same edit
  works. The two hovers give the same answer about writing
  through r.

For the last case let r have type `&mut T`. Without a restriction
the line's sentence grants writing through r. A shared issue
or reservation on `*r` or on one of its fields forbids writing
the whole. A disjoint field can still be writable. A loan on `*r`
can even admit a shallow assignment to a mutable r.

There is one more possibility. A formatting invocation can
borrow r **itself**. An argument evaluated next can have a
statement break. In [both](73/subjects.rs) after `let n = s.len();`
the loan of `*r` has ended and the loan of r remains.
`&mut *r` would still fail. So would assigning a new pointer
to r, even if the binding were mutable. The hover answers
the through question for either subject, including when both
are present.

The implication uses the heading as well as the explanation
at the break. On r after line 4 of [obstacles](17/obstacles.rs),
the line's sentence permits writing through r. Its heading
supplies the reason why `&mut r` still fails. The implication
does not require each sentence to list every obstacle.

## D2, E and F · Reading the other signs

Read the page as in [19](19-pointers.md#d2--what-the-reader-of-the-page-can-check).
Project each occurrence as follows.

* For headings like x₁ and x₂, the name is the same and the
  suffixes give declaration order. A column explicitly headed
  “the temporary …” has no binding name. Such columns count
  completions across types, omitting the first suffix.
  [Excerpts](15-excerpts.md) keep these counts. A dot can
  carry several events. A triangle records destruction.
  A star records a value access through a reference. That
  includes `self.name = name` in [rename](73/account.rs).
  Both apply on a replacing store with a drop, which destroys
  the old contents of the place reached through the pointer.
  A field has its own heading in a group. Otherwise a label
  identifies the field at that mark. Read the labels in transfer
  order on a loop. At an indirect field use the label narrows
  the subject of the star.
* A solid arrow carries a value. A straight arrow or a loop
  gives the mode by width, thick for a move and thin for a copy.
  A bend to or from above identifies the caller. A mutable
  reference arriving from the caller can itself be a fresh
  reborrow. A numbered diamond identifies a construction.
  A function sign identifies a call, including the call made
  by a formatting macro. Several signs can have the same call.
  A solid arrow [between two such signs](19-arrows.md) carries
  the first call’s result into the second as an argument.
  For a ƒ with no arrow the [check](../src/steps/audit/marks.rs)
  requires a result that isn't kept. This implication goes one
  way. An unused String with a destructor can have an arrow to
  a temporary. Different calls can share a colour. The occurrence
  linked by each sign identifies the call.
* For a dashed arrow find the borrowed place. It can be x,
  `*r` or a field of either. In [a print](60-print-fields.md)
  the name beside the arrow narrows the subject to that field.
  Its dot still belongs to the column of the owner. With a
  separate field column the arrow leaves that column instead.
  Thin means shared.
  Thick means a mutable borrow. For a two-phase borrow this
  includes the reservation. The width alone gives no date of
  activation. On lines 33–36 of [activation](19/activation.rs)
  the thin arrow can still follow the thick one before push starts.
  An arrow back keeps that width and ends that loan. Other loans
  can remain. An end can be included in the issue or on a dot.
  On line 30 of [change](16/change.rs) both arguments finish
  with the call and only x gets a separate arrow back.

A call's own borrow is the one shown on a dashed arrow to
that call. Its only consumer is that argument. Through a
shared pointer the field address can inherit all its restrictions
from the supplier. In that case the call still finishes its
own access at return. It incurs no new restriction end.
No call can
return a reference or keep an argument in a value. Thus the
holder interval ends at completion. On a pointer the restriction
can end **earlier** if the slot itself goes away. In
[local](19/braces.rs) the loan through r on line 29 ends at
the brace on 30 as a restriction on `*r`. The saved argument
still needs what r pointed to. The [last use](19-answers.md#c--two-dates-for-one-issue)
and the end of the original loan on x are both on line 32.
The page reader requires the end of each such issued loan at
completion or an earlier storage end. This bound says nothing
about the end of a supplying loan. Passing a copy of an
existing reference on a solid arrow starts no loan of its own.

These cases exhaust the timeline marks. They imply no converse
from an absent sign. A calculation can need a read dot without
a copy arrow. See [compare](18/compare.rs) on line 33.
In [swap](19/swap.rs) compare line 5 with lines 24 and 29.
The two stars need different heights on a single column or
across an intervening end. The same rule about an intervening
end applies to a copy into an ordinary variable. The key names
both this case and the [two dots](19-rows.md) for a transfer
across rows. The [delivery rules](delivery-proof.md) also explain the omissions
between calls and calls with no displayed transfers or result.

The [key tests](page/key.rs) require a row for each kind encountered
in page examples. They compare the SVG samples with checked drawings
and fix the words beside them. Take the three arrows on line 4 of
[reservations](16/reservations.rs) and the thin arrow back on line 5
of [activation](19/activation.rs). Each sample includes the dot at
the borrowed end on that track, checked against the same fact and
links. Reflect both outgoing samples horizontally. Reflection
preserves width, dashes and whether the arrow points at the dot.
The additional sample in [point](60/field_prints.rs) keeps its
original orientation so the name above the arrow reads `p.x`.

The implication above uses the meanings of those words as a
premise. A comparison of strings cannot establish that premise
or that a student will read a row as intended.
