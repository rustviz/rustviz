# Which value does this name pick out?

In [through](121/addresses.rs) the loan on L3 reads the reference installed
in `m` on L2. On L4 an assignment through `m` changes `a`. On L5 an
assignment to `m` installs a reference to `d`.

| Where the reader stands | What the hover can say |
| --- | --- |
| After L4 | What m points to was reassigned on L4, so you can’t use t. |
| After L5 | What m pointed to on L3 was reassigned on L4, so you can’t use t. |

There are three different dates here. L3 identifies an operand, L4 the
action that crossed its loan and L5 the first point where the original
words would invite a wrong reading. All three can be on one source row.
The links still identify the exact tokens.

## One rule

Fix the occurrence being explained and the mark at which it is read.
A present name for a past place requires the same meaning on **every
visit reaching both**. On any such visit a new installation between
the two defeats that description. Use the operand and its listing row
instead. Include visits on which a different reason or holder was chosen.
Exclude visits on which the operand itself was never evaluated.

* At a question the boundary is the event cut for that visit and that
  insertion position. Two positions on one line can have different cuts.
* At an action use the state that supplies its operands. A borrow or
  transfer starts with the receipt read by that action. A result
  lists the loans required by its signature. Check each operand at
  delivery, then check it again if a later reason quotes that list.
  In [either](121/addresses.rs) the obstacle concerns `b`. The *other*
  input still needs its L24 qualification.
* A connector describes the span between two coordinates. Include a
  new value installed above the lower endpoint, even if a separate dot
  will retire the old restriction just below the writing dot. This
  matters in [new_address](68/changed_base.rs) on L4.
* Distinguish the operation from the loan it prevents. Moving `m`
  concerns the binding. Writing through `m` concerns the place behind
  the binding. The move on L12 in [swap](121/addresses.rs) still says
  “m moved”. A later reason about the result of `trim` refers to what
  m pointed to on L11. Moving the reference does not install a new one.

A claim about the **current** value has a different starting point.
At a break the [permission check](../src/steps/audit/contract/basis/permissions.rs)
requires the receipt of *each* demanding issue to equal the receipt
present on its visit. A stale restriction would fail this check.
In [maybe](68/changed_base.rs) on L14, `p` can now point to `a` or
`b`. “What p points to may be borrowed mutably by q” applies on the
arrival still holding the old pointer. The return arrow on L15 has
only that arrival. [Replacement](68-receipts.md#c--two-boundaries-of-a-reborrow)
retires the restriction on the other arrival at the replacing write.
An ancestor can remain borrowed until its own last demand.

For a historical reason also count where the action reached that place.
The L16 update is certain as an operation. It reaches what p pointed
to on L11 only on the arrival without the replacement. Hence “may
have been updated”. The clause combines witnesses to the old place
before choosing the verb. An entry referent already says “on entry”.
A binding's column and numbered name always denote its declaration.

## The words in brackets

A subscript quotes an expression. The base label carries its declaration
number. Words **inside** the brackets are source text, so their names
must still resolve to the original declarations. Leaving the scope
of an inner `i` can restore that condition. Leaving the scope of the
`i` that supplied the key defeats it. Track the inputs of both bounds
of a slice, including reads through pointers. Count a store to the
object and every grant of mutable access to a call. Taking a mutable
reference without changing the value is harmless.

Start at each read, even inside an unfinished key. A signature alone
cannot tell us that two calls of `choose()` select the same element.
The name can itself be hidden by a later declaration. Quote the
particular evaluation. We assume only that standard `String`, `str`
and `Vec` lengths depend on their receivers, identified in both
readings by the compiler's resolved definition. A user method
also called `len` has no such privilege.

The [examples](121/subscripts.rs) include the separate questions
on the element's reference, on an owner kept borrowed by the result
and on a subsequent copy through that reference. At a join an old
and a current selection with identical spelling both get dates. The
two paths in `branches` yield “the element selected by names[i] on
L28 or by names[i] on L30”. Even on a single row the two bracket
tokens keep separate links.

## Evidence and shared assumptions

The [drawing](../src/steps/page/branch/table/names.rs) indexes writes,
effects on contents and key operands by aligned event and visit.
It tests the interval up to a question, action or segment. The
[check](../src/steps/audit/contract/basis/receipts.rs) goes back to
the independently replayed reads and writes. It indexes the *next*
installation in each slot backwards, then compares it with each
visit's own cut or measured dot. It recovers the row by counting
listing starts up to the actual source byte. For brackets it follows
replayed receipts, object histories and the declarations visible at
the reading position. It also verifies each alternative against its
source site. The text reader consumes the two kinds of date separately.

The checks share the occurrence model and the rule above. They rely
on the compiler facts, the [account of mutable arguments](19-pointers.md)
and the checked alignment of visits. Equal spelling, equal final
owners and agreement of two copies of a sentence provide no evidence
of continued identity. [Negative tests](../src/steps/audit/tests/answers/returned.rs)
replace both copies with grammatical old words or a wrong date. The
[page tests](page/referents.rs) read literal answers at specific rows.
The [drawing key](120-key.md) lists the checks for each row. Their
diagnostics carry the prefix `key:`.
