# 2 of 5 • Who has the value now?

Run `cargo test --locked -p rustviz-plugin --test steps`. For the trace of [pending](2/pending.rs), use

```sh
SHOW_LESSON=1 cargo test --locked -p rustviz-plugin --test steps pending_arguments -- --nocapture
```

With the plugin installed, `cargo rv-plugin --lesson values` adds a history to each [Inside](1-membership.md) record. Slots index bindings. Event numbers index `values.Ok.events`. Both start at zero. The effects are conditional on ordinary execution reaching each operation. Calls may diverge. Only a history that passes [the comparison](3-instructions.md) can contribute a drawing.

## Read a history

**After each expression or statement, each slot in scope has one state and each live String in this frame has one owner.** A slot is empty, full with the number of its receipt, or moved with the number of the read that took it. The owner can be a slot or a pending operand. The [interpreter](../src/steps/values.rs) starts parameters full. A declaration enters after its initializer, or empty if there is none.

Induct on the expression. A literal leaves slots alone. A read requires a full slot by borrow checking. Copy leaves it full. A move records the loss and preserves the fact that the slot was initialized. Evaluate arguments left to right. Each result belongs to its own operand until the call consumes them and supplies a fresh receipt on success. In `pick(x, x = y, x)`, events 3 and 6 take receipts 0 and 5. The middle operand is unit. Looking up x at call time would lose the first transfer. A [calculation](9-operators.md) consumes its operands once too. A compound assignment reads the target after its right side, computes and writes back to that target.

**Every ordinary destruction consumes exactly the value still due.** Assignment evaluates the right side first, drops the previous String if still full, installs the result and yields unit. In `replace`, only the second assignment drops. An expression statement destroys its unused String at statement end. A named drop cites the last Enter or Write. A discard cites the Read or Call producing the operand. A Return records a transfer to the caller. A returned name or call has one even for unit. A non-unit literal or a calculation has one too. Implicit unit, `()` and the unit left by assignment need none. Close the remaining full Strings in reverse declaration order, with parameters last. In the pinned rustc, `rustc_mir_build` schedules the arguments in order in `builder/mod.rs` and visits the drops in reverse in `builder/scope.rs`. In [results](2/results.rs), event 9 destroys the discarded result and the four exit drops consume receipts 6, 4, 1 and 0. Each slot in the exit snapshot records the state before its own frame closes.

**Each visible effect has one written row.** A name contributes its own token. A literal contributes no operation. An arithmetic or comparison result takes its last operand's date, including a literal's first token or a block's closing brace. A store waits for its target and its right side. A call takes its last contributing argument's row or the row of its path's first token. A [call taking a reference](11-calls.md) also waits for the end of its argument list. This follows by induction since arguments occur in order. A returned scalar literal uses its own token. A discarded String drops at statement end. A surviving one drops at the closing brace. In [dates](2/dates.rs) the outer assignment waits for the inner one on line 6 even though its result is unit. A long string literal in [results](2/results.rs) cannot postpone a receipt.

**Parentheses outside an expression do no work.** Distinguish the
span used for ordering, membership charges and a statement cut from
the tokens of the operation itself. On the [source side](../src/steps/file.rs)
match each closing parenthesis with the most recent unmatched open,
remembering the last nontrivia token before that close. While the
two ends of the expression are a matched pair, move both limits
inside the pair, skipping trivia. For a tuple, including `()`, keep
the last such pair. In this grammar every other enclosing pair is
grouping. In particular the parentheses of a call cannot enclose
its callee. In `((f))(x)` neither pair around `f` encloses the call.
An admitted expansion starts with its own invocation site.

Induct on an expression. Adding one pair around it changes neither
the order of evaluation nor any demand, definition or drop. The
operands, the operator and any delimiter belonging to it are still
at the same tokens. A name still contributes its read, move or
address there. The last operand of a calculation keeps its date.
A [construction](14-construction.md) and a call needing a reference
keep their own ends. The parent receives the same value and can
pass it on under the same rule. This includes the sole operand of
an explicit return and the tail of a block. A discarded result
still owes its disposition at the end of the entire statement.
The [tests](page/grouping.rs) insert two pairs and line breaks.
They compare the resulting dates and check the strokes between
rows against borrows tried in rustc.

## Read a gap

**The answers describe inserting one well-typed statement while preserving the rest of the body.** Consider the rows from the one after the preceding statement or opening brace through the next statement's first row. Insertion is just above the row. Split this interval at every excluded break inside a block comment, where the inserted text would itself be comment. Each remaining run is a gap. A quoted `/*` has no effect on tokenization. Include the tail as a statement. Only a unit result permits insertion before the closing brace after the last statement, adding a semicolon to a unit tail. For a direct unit tail this last cut follows evaluation and precedes outward delivery. Between consecutive items on one row also take the byte just after the first item's final token. This includes a block statement ending in `}` and a statement followed by the tail. The [same-row rule](19-strokes.md) gives no extra position at either edge of a block or inside a comment. Repeat the rule inside [each block](8-scopes.md), with no final insertion after an explicit return.

**The block supplies the boundaries.** The [file reader](../src/steps/file.rs)
advances from the opening brace over the written statements, including
a semicolon when present. An explicit return has its own statement.
For an implicit tail HIR supplies only the fact that it exists. Take
the first remaining token after trivia and empty statements, and the
last non-trivia token before this block's closing brace. Those are
the two limits of the tail. Lexing the file once gives the latter
token for each brace. A brace in a string or comment is never a
boundary. The boundary belongs to the complete written statement.

The [instruction reader](../src/steps/replay/outline.rs) starts from
the compiled expression or local declaration for **every** statement.
On its left it reads from the preceding end or opening brace. Apart
from trivia and initial empty statements, only opening parentheses
can remain. Read exactly as many closing parentheses on the right,
skipping trivia. A local declaration already includes its semicolon.
For an expression statement marked `Semi` require the next real token
to be a semicolon and include it. For an unterminated statement stop
at the expression. For a tail check all the way to the brace.

**A statement can already be complete at a brace.** In the
extensions for [blocks](8-scopes.md) and [choices](21-if.md), a
plain block, `if` or `match` of type `()` can stand on its own.
When it is the entire expression statement, without grouping, count
the break following its right brace even if a semicolon follows
on a later line. That semicolon can be an empty statement or finish
the insertion. This changes no expression, delivery or destruction.
Keep checking the original statement including the semicolon.
Source identifies the complete expression at the two outer tokens.
Replay uses the compiled kind, type and absence of outer parentheses
in the reconstructed enclosure. In both accounts the next interval
can now contain an empty statement. In [after](21/positions.rs)
the read just above the semicolon would fail. The same extension
does not apply to [grouped](21/braces.rs), a let initializer,
a call or a discarded value with a destructor.

These rules recover a unique sequence by induction from the opening
brace. Each step fixes the starting point of the next. Neither a
semicolon in a comment nor the extent of an inner producer can supply
a terminator. Compare the complete lists at each block close, even
within one line. This matters for a [comment after a tail](check.rs)
and for the [separate terminators](15/boundaries.rs). Merely allowing
trivia beside the anchor would let either boundary swallow a line of
comment. A truncated statement could otherwise put a gap before a required semicolon.
The instruction reader counts all whitespace newlines in the residual
intervals and rejects any token there except trivia and empty statements.
Consequently no part of an expression becomes a gap, and every eligible
break outside the expression appears in a gap. For adjacent items ending and starting on the same row the instruction reader takes the left boundary of that same residual interval, even when the interval has length zero.
A call or a move still has the date of the supplying operation.
See the [grouped invocation](12-formatting.md) for the distinction.

At each cut, save all slots in scope. The questions below apply to the selected binding. A hidden one keeps its state and allows none of these actions by that name. A backward pass retains just the first later read or write per slot. No alias or branch can change that answer. For [gaps](2/gaps.rs) on line 11, try these four questions.

These conditions apply without references. [Shared borrows](10-shared.md) add restrictions on access to the owner and on extending a reference.

| Insertion | Exact condition | Why |
|---|---|---|
| Read | Full | The value exists and nothing borrows it. |
| Borrow mutably for this statement | Full and mutable | The borrow ends before the suffix. |
| Take a String | Full and no read before replacement | A later read would need this value. A drop alone can disappear. Compare s and t. |
| Assign | Mutable, or empty with no later write | A fixed slot permits one initialization. Compare fixed and spare. Moving never renews it. |

The drawing will need the receipt numbers for arrows, dates for marks and both positive and negative answers for lines. This PR interprets accepted source. The next compares these claims with rustc's instructions independently.
