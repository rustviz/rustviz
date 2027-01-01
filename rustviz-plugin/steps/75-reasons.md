# Which expression uses the choice?

A whole `if` or `match` can supply a call argument here when it
produces a value, the call takes no references and the call is itself
a result or statement. The same words inside another operand need
their own check. The [position table](75-roles.md) identifies the
consumer of each occurrence.

* [Before a dot](75/before_dot.rs), the expression on the left
  supplies the first input. In `(if c { a } else { b }).trim()` that
  input is a reference. Putting braces around the choice puts it
  inside a block used as an argument. Naming the result in a separate
  statement leaves the method with a simple input.
* [Before or inside brackets](75/before_brackets.rs), the value
  being indexed and the index have different roles. A range has
  [written endpoints](65/two_limits.rs). The check follows each
  endpoint through the compiler's range expression.
* [In a field](75/in_a_field.rs), an unfinished construction would
  have to span the choice. Both a named field and a tuple element
  demand an operand. In `Number(id(...))` the inner call stands
  inside the argument of a tuple constructor.
* [When assigning](75/through_a_star.rs), the destination matters.
  The first `id(if ...)` supplies a local in a statement. The second
  supplies a write through `*out`. Only the first call is in result
  position. Even a local assignment loses that privilege when
  [the assignment itself initializes a variable](49/used_by.rs).

## Checks

[Membership](../src/steps/written/branches.rs) propagates the
position down the tree. [The witness](../src/steps/audit/choices.rs)
checks the reported bytes, includes the receiver when checking the
inputs, and climbs from the call through previously verified roles.
A block tail or an arm can pass along its consumer. A field or an
indirect write requires an operand even inside such a block.

The first [notice search](../src/steps/barriers/holders.rs) carries
the enclosing positions into the children. The [independent
check](../src/steps/audit/barriers/holders.rs) starts at the choice,
locates its enclosing operations through compiler parent links and
compares the selected explanation and source range. The [altered
examples](../src/steps/audit/tests/positions.rs) exchange the two sides
of the brackets or move a reason to an identical earlier expression.

These checks explain the refusal of a drawing. They add no new
borrowing rule. They do not imply that every well-typed input can be
drawn or that every later check will succeed.
