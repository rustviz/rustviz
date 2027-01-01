# Two names at a comparison

After [the sample](20-third-week.md), consider
`let same = old == new;` with two owned Strings. The interesting
fact is that both can still move into a list. No comparison
result on the page should say whether they are equal.

## Read a resolved operator as an ordinary call

There is already a proof for a call that borrows two arguments
independently and returns a bool. A comparison with that signature
has exactly those obligations. The *written* adjustments must
give a shared borrow of each place or a shared read through an
existing pointer. Use the receiver rule on each operand. Its
Self type is the corresponding actual type parameter. Check
the independent bound regions and the adjusted argument types.

On the other side require the trait method and its actual
signature on the compiler's call instruction. The implementation
can be user-defined. Its body is opaque. A named whole can be
a String, a Vec, or any other admitted comparable value. A
comparison of two pointers would borrow the pointers themselves.
The nested pointer must be accounted for before using that rule.
A temporary String too needs an account of its owner and drop.
Neither can silently be treated as a borrow of a named String.

On this compiler the FnDef operand has the extent of the entire
comparison, grouping included. Link the operator only, once for
both loans, including both characters of a two-character operator.
At a line below the left operand the right one may still be due.
Take the completion row from the end of that operand. Nested
grouping around the entire operation adds no extra row of use.
Only primitive operations without a resolved callee have the
calculation obligations instead.

## What is compared

For each such operator the page check has the original binary
expression, the selected item, the operator token and the type
reported by the compiler. Compare the [two producers in order](20-operands.md),
the expression's result, the completion row and the two links.
Borrow counts include two issues even in `a == a`. Apply the
usual holder, release, permissions, result and arrow comparisons
of [19](19-answers.md). A comparison used as a list element has
the [position](20-lists.md) of the bool it supplies. One human
reading interprets the shared call sign and the verb “borrows”
for an operator. The page never evaluates the comparison.
