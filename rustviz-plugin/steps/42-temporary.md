# What lives until the semicolon?

Start with [duplicate](42/duplicate.rs). The same s occurs twice in
`s.push_str(&s.clone());`. The first occurrence reserves the right
to change s. The second reads s for clone. Follow the String that
clone returns into a separate column.

## Which calls get this drawing?

**The clone supplies one argument of a call statement.** The
[source reader](../src/steps/written/borrowing.rs) checks the
resolved standard operations on String, the shared address and the
[implicit conversion](34-coercions.md). Both receivers have names.
They may be the same. A receiver reached through an incoming mutable
reference uses the [reborrow rule](16-exclusive.md). The outer
push_str must have its own semicolon. Its argument must take the
shared address of the direct clone call. No nested operand inherits
the permission to use this rule.

## What is borrowed?

**The reservation and the shared read of s can coexist.**
The [source walk](../src/steps/values.rs) evaluates the receiver
before the argument. In duplicate, the shared borrow for clone
has its last use at that inner call. The [instruction check](../src/steps/lowered/borrowing.rs)
requires the return edge of clone, the conversion, push_str and
the drop of the very same temporary. The [activation check](../src/steps/replay/loans/activation.rs)
compares the reservation and its activating instruction against
both of rustc’s maps. The call to clone occurs before activation.

**The reference passed as a slice borrows the fresh String.**
At the successful return of clone, [replay](../src/steps/replay/mod.rs)
puts the result into an unnamed local. A shared Ref reads the
local and leaves its value in place. Check the loan index, borrowed
place, receiving pointer, kind, region and exact point in the
[borrow set and input facts](../src/steps/replay/loans.rs).
The conversion and its two shared reborrows carry this issue to
the second operand of push_str. Each step needs its own region
edges. The exclusive access at push_str is to the first receiver.
In [append](42/fresh_source.rs) distinguish all three Strings.

**Both call loans last through push_str.** Its result is unit.
The two immediate operands can have no later use. The source walk
therefore ends both loans at completion. Replay checks the required
issues against rustc before and after each instruction, including
the whole conversion. Both issues leave on the ordinary return edge.
The page check requires both ends and their respective operands.

## What is dropped?

**The unnamed String is still present when the statement ends.**
Its [move path](../src/steps/replay/places.rs) has one installation.
Only StorageDead can account for a move record on this path.
The drop has a separate check. Require the
[elaborated drop](3-instructions.md) of the same local after the
call and before StorageDead. The [access check](../src/steps/replay/loans/relations.rs)
matches the complete sets of definitions, uses and drops with the
compiler records. Panic paths are outside the drawing.

The column follows the named bindings, in order of disposal.
In [append_twice](42/two_temporaries.rs), two unused Strings
surround the two borrowed ones. Only the middle two get a borrow.
No temporary can be named and there is no statement gap between
creation and disposal. The [page check](../src/steps/audit/witnesses.rs)
numbers the columns again and checks the whole argument against
both the Ref and the operand at the call. In [inside](42/scoped_clone.rs)
the drop span must pick the semicolon on line 7. The local String
lasts to line 8.

The [driver tests](temporary.rs) cover ownership and edits at the
surrounding gaps. [Page tests](page.rs) check the links and
[internal tests](../src/steps/audit/tests.rs) change both histories
together. A saved address, a forwarded address and a call used as
the last expression of a block need their own lifetime arguments.
This rule leaves them out.
