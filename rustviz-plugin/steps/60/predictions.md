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
