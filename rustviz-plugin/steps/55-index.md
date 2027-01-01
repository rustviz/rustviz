# When does a subscript stop borrowing?

Compare line 10 of [first_item](55/first_item.rs) with line 7 of
[copied_number](55/copied_number.rs). Both use a vector. In the
first, try pushing another item before the print. Rust refuses.
In the second, the push before the print is already there.

## A · Read the brackets as a call

**Index::index returns an immutable reference.** In first, `&words[0]`
borrows through the reference returned by the method. The
[written rule](../src/steps/written/indexing.rs) asks rustc which
method the brackets mean. The [instruction check](../src/steps/lowered/indexing.rs)
requires the standard vector or String operation with the same key
and element types. Both brackets link to that one call. A name
between them has its own link.

**Using name keeps words borrowed.** In main the method borrows
the vector. Its signature ties the result to that input. The
[replay](../src/steps/replay/loans/calls.rs) checks the argument
and result against the region constraints at the call. It also
checks both edges of each [reborrow](../src/steps/replay/loans.rs)
at the instruction that makes it. The last use of name in the print
keeps the loan until line 11. The push on line 12 is allowed.

## B · Copy the element

**The copy still needs the vector.** In copied_number the method
returns a reference to an integer. A second instruction reads
through that reference and writes the integer into number. The
[page check](../src/steps/audit/witnesses/holders.rs) follows the
unnamed pointer from the call to that copy and checks its last use
and the receiving binding. Ending the loan at the call would be
too early, even on the same line.

**Using number after the push needs only the integer.** The
[value history](../src/steps/values/carriers.rs) keeps the loan
through the copy. It gives number no reference to the vector.
The push on line 8 can borrow values mutably.

## C · Pass a range

**The endpoints contribute two values to a single argument.** In
[text_range](55/text_range.rs) Rust copies start and end into a
range of byte positions. The [reader](../src/steps/lowered/aggregate.rs)
checks the compiler's range construction. The [page check](../src/steps/audit/listing/fields.rs)
matches each bound to its own expression, in order. The lifetime
of the resulting string slice depends on s alone.

**A full range contributes no endpoints.** In
[all_the_text](55/all_the_text.rs) the method takes the whole range.
The result goes to echo. Both signatures carry the requirement on
`line` through to the last use of word. The String can move after the
print. See the [edits checked by rustc](indexing.rs).

This step covers read-only indexing of a named vector by a usize
and a named String by `a..b` or `..`, including through shared
references. The copy rule covers a scalar in a direct let binding.
Writes, built-in array and slice indexing, other ranges and custom
implementations are outside this rule. The drawing follows a call
that returns normally. It makes no prediction about bounds or
whether the byte positions fall on UTF-8 boundaries.
