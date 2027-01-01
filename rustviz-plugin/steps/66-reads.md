# A read with one consequence on only one arm

Keep the functions, histories and edits of [66](66-edges.md).
Consider [score](66/common_reads.rs). On both visits `n * 2`
reads `n`. After line 9, using `p` would extend the mutable
borrow across a conflicting access. That access is already on
line 7 on one visit. The read on line 9 is the first such
access on the other visit. Put **one** dot for that read on
the common continuation.

## D2, E and F · Support of an occurrence

For a by-value copy in a calculation, write `w` for the pair
of binding and written operand. Let `V(w)` be the visits
evaluating it and `C(w)` the subset on which it is the first
conflict of a surviving reference receipt. Require a read dot
just when `C(w)` is nonempty. Its support is **all of `V(w)`**.
Keep the consequences for the individual receipts on exactly
the visits giving those first conflicts. Use the existing rule
for loads through a pointer and for the implicit read paid at
a compound update.

Why is this enough? By A and D1, at each ordinary continuation
every visit which reaches that operand evaluates the copy
exactly once. Each direct local operand of a calculation
has its own written name token. Two such occurrences cannot share the
same first byte. An implicit target read has its separate mode.
Thus the plan can take the union of keys for the required
copies before it draws any visit. Local event numbers need
agree only on a common prefix. For example, in `separate`
different visits require the first `n` and the `k` in
`n + k + n`. Both dots occur on both visits, each at its own
operand. Neither pays for the second `n`. An ordinary calculation
with no such conflict has no new mark.

Independently the page reader takes the complete token ranges
and bindings from its own first conflicts. At each input of a
calculation it demands the read at that event on that visit
when the token belongs to this set. It checks the binding and
the link. The per-visit mark checks and the support check now
require the full set `V(w)`. Conversely no added read mark can
be paid by a conflict of another operand. Restrict each stroke
as before by that visit's surviving loans before meeting the
permissions. The read does not create a new break. Every
explanation of a first conflict still points to the actual
access and only the affected receipts lose permission. There
is no change to A, B, C or D1.

A consequence of a joined loss is now phrased “you can’t use
`r`”, as on a straight line. This is the answer at that break.
Keep the additional clause about a possible new assignment
only with evidence for that offer.
