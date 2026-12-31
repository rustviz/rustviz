# Before the checks on nightly-2026-05-01, edition 2024

For [letters](letters.rs) I expect all six functions to check.
The struct has two standard Strings and no destructor of its own.
The entry and simple-let and pattern sequences are predicted in
[the argument](../60-parts.md). The first five should have ordinary
runtime Drop places `n,p.name`, `name,p.note`, `name,n`, `p`, and
`n,p.note`. The last should have `n,p.note`. A single intact `p`
stands for `p.name` before `p.note`. I expect a scheduled Drop of
the parameter even where it has no remaining String.

In keep_name I expect the borrow to end just after the ForLet
inspection of q. Above q rustc should accept a short exclusive
borrow of note only before the take. After the take it should
accept refilling note, refuse replacing the whole, moving name
or borrowing name mutably, then accept all three after q. Reading
the whole stays refused. With fixed p a refill fails even after
both takes. In last_copy the holders just above t are r and s.
The issue ends with u. After the following move, copying any of
r, s, t and u fails. A second borrow touching only note should
not delay the move of name. In open, neither moving the whole nor
taking name before the pattern works. Taking note there works
because the scrutinee mention does not need both fields.

For every other edit in this grammar the prediction is the table
in B for that cut, independently for each field, the whole and
each local. Test by inserting one statement into the original
source with the rest of the function intact. Keep refusals
separate from lint failures.

## Edges and combinations

In [lending](lending.rs), a borrow and copy should not give
either field a move path. All four author edits in read_title
work above last. Replacing b there fails. In read_again both
issues cross the break before t. Only the second crosses the
break before u. The first demand on b.author at entry is the
borrow into r. The two fields of no_borrow drop in declaration
order. In open_book, title can be taken before the pattern.

In [spelling](spelling.rs) I expect raw, ordinary and canonically
equivalent names to resolve to the same member. Date the operation
at the actual selected token and the inspection at the end of
the parenthesized expression. No break in the block comment.
The two one-line empty bodies still give all the answers at their
braces. Both allow shared and by-value uses. Only keep_both allows
mutable borrows and assignments.

For each field independently, either it is missing or it is
present with any combination of a current holder wanted later
and a later direct demand. Cross these five cases for the two
fields, with and without mut. Repeat using simple moves,
shorthand patterns, and copies with two current holders. I expect
150 compilable programs, and the answers of the table in B at the
one break of each. If a later demand takes a field as well as
borrowing it, the first of the two is the obstacle. Each earlier
copy of an invalidated reference should be unusable.

The two-field rule should leave mutable locals, adjustments, ref
bindings, explicit field renaming, whole transfers, extra arguments,
extra fields, an attributed record or one with its own destructor
to earlier membership decisions. A parameter followed by fifteen
unused borrows on one row fits. Sixteen with the parameter crowd
the row, and moving the last down should suffice. At 26,000
possible breaks even just the parameter and its two Strings should
exceed the parts limit.

Two more examples for the review page follow the original six.
In borrow_twice, moving p.name should never invalidate a pointer
to p.note. The first borrow of note should end at first_copy.
The second should prevent replacing p until second_copy. Drop
name, then p.note. In closed the one-line empty question should
give twelve yes answers and the only triangle should say name
then note.

The named type still owes step 13's 512-byte spelling bound. The
graph charge is five here, counting the struct, variant, two fields
and one shared String node. I expect the type limit to distinguish
512 from 513 bytes. A local record named String must appear as
`crate::String` at the crate root. Its two fields have type
`String` from the library. A long *binding* is not a long type.
