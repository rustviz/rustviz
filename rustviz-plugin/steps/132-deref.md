# 132 · Which side of the pattern has the star?

Compare `match p { &Some(n) => …, rest => … }` with
[`match *p { Some(n) => …, _ => … }`](132/starred.rs).
Rust inspects the same discriminant and supplies the same
number. A plain name on the second way would receive two
different things. In the first program it would get `p`,
in the second `*p`.

## Rule

At a decision of [131](131-indirect.md), also allow a
single built-in `*` on a local reference. The pattern
then starts at the pointee. All binding modes, types,
limits and other restrictions stay in force. In particular
this extension requires a test. A single irrefutable arm
is still governed by [111](111-arms.md).

## A and D · Where the walks meet

The [position](75-roles.md) of a matched expression and
the initializer of a conditional `let` is now `Subject`.
At this position a dereference can inspect even a non-Copy
place. Require a scalar or a discriminant and use the
result solely as the input of this decision. An ordinary
copy through a pointer still requires Copy. The `*` must
have an unadjusted reference operand, no overloaded
operation, and the indicated result type.

Associate with the test the pair of places mentioned and
inspected. For `p` of reference type the pair was (`p`, `*p`).
Here it is (`*p`, `*p`). On the source side begin the
pattern at the first component, counting the single
dereference already made. On the instruction side the
projection of `PlaceMention` distinguishes these pairs.
In the new case require the written `*` within that same
expression on the very pointer read. Check the scalar copy
or discriminant as before. In particular the impossible
default, when present, mentions the **first** component.
Each receiving local must still be installed from precisely
the selected projection in the instructions. Thus no
distinction can be lost by giving both pairs a common
inspection rule. In `change` a `ref mut` in the last arm
reborrows the whole referent. In `pair` the two reborrows
select different fields through the same pointer.

## B and C · No insertion at the star

Computing `*p` in a mention requires the base, even when
an unprojected mention alone would require only liveness.
The actual read of `p` in the same group follows immediately.
There is neither a definition nor an edit site between
them. Both therefore give the same incoming demands, and
the same dates in the table of 131. Keep all occurrences
in the liveness equations. The test cannot take the
referent or consume the pointer. The subsequent events
and the arm and join questions are exactly those of 131
at the selected places.

## E and F · Three sites

In `grouped` the link for the reference is on `p`. The
date of inspection is on the next line, at the end of the
operand of `*`. Grouping around the whole comparison can
delay the split. The arrow for `text` comes at entry,
on the line of the opening brace. It links back to the
identifier in the pattern. The listing reader requires
the inspection as the unique producer consumed by this
decision and checks its date and exact end against the
operand. The binding reader starts at the pointee, reading
the referent type from the pointer declaration. The
installed reader also peels the one star and grouping
before checking the links of a selected field. A test
cannot be paid for by a copy into the pattern, even when
both copies read the same number and occupy the same line.
