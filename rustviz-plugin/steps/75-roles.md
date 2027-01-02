# Where can this expression stand?

Consider `items[0]`. In `let x = items[0];` the initializer can copy an
element. In `let x = &items[0];` the address reader sees the brackets.
In `items[0] = 1;` the position demands a destination. This lesson
has no destination for an index. The position and the form together
choose which question to ask.

## Statement

Within **one HIR body**, each expression occurrence has one position
and one first reader or exclusion. The [positions](../src/steps/roles.rs)
cover all expressions reached from the body value by rustc's visitor
without entering another body. This includes arms, guards, initializers,
tails and expressions in expansions. A closure and a constant have
separate bodies. An expression in a statement in a loop has a position
even though the loop prevents this lesson from drawing the function.

List every expression in a parent's fields. Give each occurrence its
HIR identity, its parent's identity, a role and, where necessary, its
operand number. A child reached through a block, arm, statement, local
or named field has that node for its immediate parent. For example,
a range limit has an expression field as parent and the expansion of
a range as grandparent. The compiler's evaluation order can put the
right operand of an assignment before the left. The positions still
come from the fields. Equal spans cannot identify the children.

At publication the [second walk](../src/steps/audit/roles.rs) starts
from every expression the compiler visits. For the root it requires
the body role and no parent in this tree. For every other occurrence
it asks rustc for the parent and checks the identity in the indicated
field. An index has to lead back to that very child. Distinct HIR
identities, no repeated entries, successful lookups and equality of
the two counts give a bijection. The check includes functions that
have only a notice. A first refusal cannot shorten either walk.

## The table

The [dispatch](../src/steps/roles/rules.rs) contains the exhaustive
match on rustc's expression forms and the exhaustive match on roles.
The test expands these 48 rows against all 35 forms of the pinned
compiler. It compares all 1,680 cells with this table. The middle
column applies to every form except those in the last column. A zero
in parentheses represents any valid operand number.

| Role | First reader or exclusion | Other entries by compiler form |
| --- | --- | --- |
| Body | Exclude(Block) | Block → Body |
| Initializer | Value(Finish) | Index → Value(Element) |
| Statement | Value(Finish) |  |
| Semicolon | Value(Finish) | MethodCall → Value(Statement), Ret → Terminal |
| Tail | Value(Tail) | Ret → Terminal |
| Callee | Exclude(Call) | Path → Path |
| Argument(0) | Value(Call) |  |
| Receiver | Receiver |  |
| MethodArgument(0) | Value(Argument) |  |
| Object | Exclude(Projection) | Path → Path |
| Key | Value(Argument) | Struct → Range |
| Bound | Value(Argument) |  |
| Address | Exclude(Projection) | Call → Address, MethodCall → Address, Unary → Address, Field → Address, Index → Address, Path → Address |
| Projection | Exclude(Projection) | Unary → Prefix, Field → Prefix, Path → Path |
| Field | Value(Field) |  |
| Base | Exclude(Expression) |  |
| Target | Exclude(Projection) | Unary → Destination, Field → Destination, Path → Destination |
| Assigned | Value(Finish) |  |
| UpdateTarget | Exclude(Projection) | Unary → Destination, Field → Destination, Path → Destination |
| Increment | Value(Calculation) |  |
| Left | Value(Calculation) |  |
| Right | Value(Calculation) |  |
| Pointer | Exclude(Projection) | Path → Path |
| Negated | Value(Calculation) |  |
| Inverted | Value(Finish) | Unary → Condition, Let → Condition |
| Condition | Value(Finish) | Unary → Condition, Let → Condition |
| Then | Value(Finish) |  |
| Else | Value(Finish) |  |
| Matched | Value(Subject) |  |
| Guard | Exclude(Match) |  |
| Arm | Value(Finish) |  |
| Tested | Value(Subject) |  |
| Returned | Value(Return) |  |
| Array(0) | Exclude(Expression) |  |
| Tuple(0) | Value(Field) |  |
| Repeated | Exclude(Expression) |  |
| Used | Exclude(Expression) |  |
| Cast | Exclude(Expression) |  |
| Ascribed | Exclude(Expression) |  |
| Temporary | Exclude(Expression) |  |
| BreakValue | Exclude(Branch) |  |
| Become | Exclude(Branch) |  |
| Yielded | Exclude(Branch) |  |
| BinderCast | Exclude(Expression) |  |
| AssemblyIn(0) | Exclude(Expression) |  |
| AssemblyOut(0) | Exclude(Expression) |  |
| AssemblyInOut(0) | Exclude(Expression) |  |
| AssemblySymbol(0) | Exclude(Expression) |  |

## How to read an entry

* `Value` calls the [expression reader](../src/steps/written.rs).
  Its input tells it where evaluation finishes. A tail inherits its
  enclosing consumer. A semicolon can supply the end of a temporary.
  Resolution distinguishes a tuple constructor's fields from an
  ordinary call's arguments. Only the initializer has the element
  copy rule. A written operator can require a calculation.
* `Path` asks for a name, `Destination` for an assignable place.
  `Prefix` extends the same projection, including a possible
  initial dereference. It does not supply a separate operand.
  The [address and receiver readers](../src/steps/written/borrowing.rs)
  check types, adjustments and access. The [bracket reader](../src/steps/written/indexing.rs)
  handles a range key. Conditions can consume a pattern or leading
  negations before passing an operand to the value reader. Only a
  final return in the outer block can give its operand to the caller.
* `Exclude` gives a structural reason if the enclosing operation
  reaches this question. An earlier restriction on the enclosing form,
  type, expansion or adjustment may take precedence. Generated children
  inside a recognized macro are checked by its own reader. The table
  does not materialize a student operation for each generated node.

## Limit

Choosing a reader is total. That reader can still refuse an input.
The later [position check for a choice](../src/steps/written/branches.rs)
also asks whether evaluation has to wait for an earlier argument or
operand. It must agree with the [independent check of a specific
reason](../src/steps/audit/choices.rs). This change by itself does
not prove that agreement, correspondence to MIR, a complete loan
history or successful publication. Each needs its own check.
