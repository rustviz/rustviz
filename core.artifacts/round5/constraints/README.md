# Which value does the restriction come from?

In [next](constraints.rs), `h` already holds the reference to `a` when `s`
gets the new one to `b`. The compiler nevertheless refuses `b.clear()`
until `drop(h)`. The [new line](seen-0.png) says that `h` keeps the loan
active. It used to say that `h` borrowed `b`. An assignment in the opposite
order gives another [example](seen-3.png).

The drawing used to ask if a mutable reference had been borrowed again
while making the sentence about a lender. This missed restrictions due
to region constraints. The checker now asks, at this point on this way
through the program, **is the named value known to contain the borrowed
reference?** A lifetime constraint can be sufficient to explain the
restriction. It is insufficient evidence of receipt. The checker also
looks at the remaining stores if part of a value has moved. See the
[before](seen-1.png) and [after](seen-2.png) lines at `drop(p.0)`. Rust
still checks `x` as borrowed up to `let n=p.1`, an integer use.

## What we counted

The old check of prohibited uses could see the right refusal and the
right last use while missing a wrong explanation of who holds what.
[The new check](../../tools/lifetime_holders.py) counts the whole local
names in lender captions, links each to its loan in the proof and
compares against rustc's region constraints. It also checks the order of
the loan and the named local's stores in the compiler graph. On the
main pages at 5b6bb3c63 there were 9,875 restrictions, 10,508 certain
and 1,050 possible attributions. In 72 certain ones on 23 pages only
a lifetime tie connected the two. For 25, all recorded stores to that
binding preceded the loan, including 21 reference bindings and four
aggregates. All 72 explanations failed the new check. Five more failed
on the 74 extra pages.

All 72 and five now have the distinction in the proof and claim. The
31 mutable cases on the main set and four on the extra set say it in
the sentence too. The check rejects each of six planted changes to
each of those 35, covering evidence, claim, kind, certainty, holder
and missing text. **The shared form is still missing** from the approved
words at this step. The check continues to fail on 41 main and one
extra. See the [shared example](seen-4.png). Use `--baseline` to collect
the failures without stopping.

[The sibling check](../../tools/remaining_reference.py) separately reads
field uses at releases. Four of 2,257 on main followed a move of a
different field, none a reference. The `left` control has one, which
now explains the restriction without claiming the tuple still contains
the moved reference. [The compiler checks](../../tools/lifetime_probes.py)
inserted a use in 520 small copies, including shadowing, assignment,
sibling reads and writes, before and after the last use, on one or
many lines. Rust accepted 412 and refused 64 with E0502 and 44 with
E0499 at the expected source. No examples ran.

## What changed

Of 4,706 main inputs, 4,705 drew and one gave the same macro notice.
All 74 extra inputs drew. The mark comparison pairs 70 changed main
lines on 24 pages, of which 32 have different text on 13 pages.
Two lines on `edition2024__fork_edge_places_1884` split in four as the
explanation changed between points. Main line count rose from 84,292
to 84,294. Five extra lines changed including four texts. The two
other changed main explanations involve partially moved values in
`struct_update_ref_field_1126` and `borrow_struct_field_overwrite_var`.
No dot or arrow changed. The hover links check found zero errors.
395 unit tests passed, three ignored. The files under each set include
the changed marks and the previous and current counts. The controls
are separate from the main and extra sets.
