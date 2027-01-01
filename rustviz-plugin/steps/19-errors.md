# When just one drawing fails

A function can fail after it has already taken space on the page.
If two functions touch the same row, its first and last tracks can
depend on both. Deleting a group from finished XML would leave the
wrong row, sometimes the wrong column for the other function, and
links in the source to marks that no longer exist.

## A new page from the same reading

Fix the normalized source, compiler records in order, author requests
and transport bound. First require the [whole inventory check](15-checks.md).
An internal omission may replace only a drawing that had a positive
comparison and was actually attempted. Keep its definition, heading,
name and source. Give it the decision and notice `InternalError`.
An unsupported function, an author omission and a disagreement with
the compiler keep their separate meanings.

**Claim.** Given the set of such failures, the reply is byte for byte
the reply obtained by starting with those functions outside the drawing
pass for that reason. This includes a failure on a later size trial.
It does not mean deleting their Rust definitions. It also does not
promise the same size decisions as a page with different notice text.

Only the confirmed omission survives a failed attempt. Restart before
reserving work. The [cost and byte comparisons](15-checks.md) therefore
see precisely the same candidates and counts as in the claim. A
previously refused neighbor can now fit. For a fixed trial:

* All headings, including those without a drawing, count for
  disambiguation. Names of types still come from the whole crate.
  Notice groups use source order. A caller still has the original
  callee and signature.
* Each drawn body starts with its own slots, labels, event numbers,
  colours, excerpt and marks. The author gets credit only for requests
  realized on the new page. Rebuild occupied widths, row envelopes,
  headings, track heights and both panel dimensions. Rebuild token
  links in body order, including the first colour for a shared token,
  and the browser ranges. The [key](19-key.md) is fixed.
* The reader starts again from the compiler records. It counts the
  inventory and notices, derives a contract per survivor, reads all
  source rows and links, consumes exactly the required groups, and
  checks tracks, separation, styles and byte counts. No earlier grid,
  group size, parsed element or successful trial is available to it.

Thus the full trial is the same. Induct on the measured byte trials
to get the same reply or size refusal. Every restart removes a new
owner from consideration. Even if the last drawing fails, the source,
inventory and notices still have to pass the ordinary check.

## Which failures have an owner?

Bind a failure to the definition being described, projected, placed,
painted, or checked against its history and marks. For a timeline group
first require the next expected owner in the XML. A missing group,
an exchanged identity, a bad wrapper, a wrong listing or notice,
a collision between functions and an unjustified page limit concern
the whole page. They still stop publication. Never extract an owner
from diagnostic text. The owner identifies the checked operation
that failed, not necessarily the cause of the bug.

Catch unwinding only around operations on one drawing. Require
`UnwindSafe`. Pass immutable inputs, and move working storage such
as the row table into the operation. It can come back only on success.
On either a panic or an error, abandon the complete attempt. This
argument assumes the drawing code has no side effects on compiler
state or caches. It does not extend to compiler queries, the census
of sources and definitions, I/O, aborts or resource exhaustion.
These stay outside recovery. In particular an ordinary Rust error
still produces no page.

A checked reply is success for scripts and mdBook. Print the internal
error and its place on standard error. Keep those details out of the
student's notice. With `RUSTVIZ_STRICT=1` an internal error fails the
command. The driver tests and installed-plugin tests use this mode.
The direct tests of the reader still submit a single proposed page
and require rejection of every deliberate fault.
