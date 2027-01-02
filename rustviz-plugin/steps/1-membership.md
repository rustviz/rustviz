# 1 of 5 • Which functions can the moves lesson explain?

This first part defines the input to [evaluation](2-values.md). It runs before any page is drawn.

## Try it

From the workspace root, run `cargo test --locked -p rustviz-plugin --test steps`. To see the actual JSON for one file, run

```sh
SHOW_LESSON=1 cargo test --locked -p rustviz-plugin --test steps both_readers -- --nocapture
```

The tests invoke the real driver for each file. With this plugin installed, run `cargo rv-plugin --lesson membership` in a small crate. This [command](../src/steps/selection.rs) prints one JSON array after Cargo succeeds. By default it selects the root. Use `--file src/shapes.rs` for a module. Only targets that loaded the file can answer. Prefer a unique library, otherwise a unique binary. A tie or no match is an error. Offsets refer to rustc's normalized UTF-8 file, with the end excluded. Rows are one-based.

## The language

A function here is a safe synchronous free function with a Rust ABI, no generics except implicit input lifetimes and no `const`. Values are [integers, f32, f64, char](7-scalars.md), bool, unit, the standard String and [closed whole values](13-wholes.md), all passed by value. Also allow [shared references and their copies](10-shared.md), including [calls and two String methods](11-calls.md). Allow [reused names and plain blocks](8-scopes.md), optional `mut`, declarations with or without an initializer, expression statements and an optional tail expression or direct final `return e` in the function body, with or without a trailing semicolon. Parentheses are transparent. Calls take expressions as arguments. Assignment returns unit. Allow [primitive arithmetic, its compound assignments and comparisons](9-operators.md).

## Three claims

**Every compiled function body with a heading in the selected file gets one decision, excluding generated derive members.** [The driver](../src/steps/mod.rs) enumerates function and associated-function body owners before classification. It locates a heading by its source call site and sorts by offset and definition index, retaining both even when two headings share a row. An inactive `cfg` item has no body here. A generated derive method has no written body to explain. Other expansions may create bodies outside the lesson. A repeated input or an XML character substitution anywhere in the file prevents publication of its drawings. See [S](source-and-arrival.md).

[Author directives](15-excerpts.md) use comment tokens. Compute the membership and compiler evidence on the entire program. Only the page applies an omission. A `skip` on a function removes its drawing, one on a `let` requests omission of a closed group of columns. See the [additional checks and page limits](15-checks.md).

**For every Inside record, written bindings and named MIR roots correspond one to one.** First the driver requires a definition created outside any expansion. The resolver records the expansion that created it even if a macro discards half the item and returns the rest with every span intact. This rule also excludes an identity macro around the whole item.

[The source reader](../src/steps/written.rs) replaces each accepted expression with a literal, a resolved local use, a shared address, a local assignment, a primitive operation, a plain block or a direct call. It checks the signature of the callee, without assuming its body returns. It recognizes the standard String constructor by compiler identity and its literal argument. This reader alone has to enforce source restrictions that need not survive lowering, including written lifetimes, written bounds, inner items, blocks immediately on the right of an assignment and the forbidden attributes on a callee such as `track_caller`. Both readers additionally lex their item spans to rule out invocation or attribute tokens left behind by erasure. In [boundary](1/boundary.rs), `erased` and `forwarded` exercise this shared lexical rule. The inner block in `block` disappears in MIR. Its lexical boundaries still count for insertions.

[The instruction reader](../src/steps/lowered.rs) checks the lowered function type, all locals, debug roots, statements and terminators. Starting at entry there is one ordinary successor until return. Repeating a block on this path fails. Unwind targets must stay in cleanup, whose chains may share an already checked suffix. A final census excludes detached blocks. Equality of counts and a match for each distinct declaration token, name, argument position, type and binding mode give a bijection. In [admit](1/admit.rs), inspect the normal and cleanup blocks of refill. A positive trace does not yet imply that the two instruction histories agree.

**A capacity refusal carries the failed comparison.** Each parameter, marked local read and call contributes one unit on its first token row. A read supplied to an operator has no transfer of its own. The [rule for omitting it](9-operators.md) excludes a new value in that variable before delivery. These reads still count towards the instruction limits. A target and a constant supply no extra transfer, even when an update reads its own target. In [room](1/room.rs), the seventeenth read on one row exceeds sixteen. Moving its token down restores admission. The nested call on line 18 costs eleven and fits. The addition in the callee has its own budget. [The driver test](check.rs) also exercises the last accepted and first refused lengths of two chains, repeated writes to one place and a succession of fresh bindings. The other limits are `max(1, locals) × max(locations, rows) ≤ 1,200,000`, `max_uses × max(max_uses, locations) ≤ 1,200,000` and `edges × paths + subset facts ≤ 400,000,000`. Here rows counts physical rows plus the [additional insertion positions](19-strokes.md) between items on the same row, even if both items compile away. The same height applies to the ancestry bound in [19](19-pointers.md). The number of locals excludes the return place and max_uses counts the most frequent local in the instructions, including scratch, return and cleanup. Saturating arithmetic cannot turn an excess into a pass. These are input limits. They make no claim that all arrows will fit.

An exclusion on the source side is sufficient even when lowering erased its cause. Missing evidence or a failed compiler comparison on a source member yields Unchecked. This claim assumes a successfully checked program, faithful compiler spans and identities, and the pinned toolchain. It covers neither arbitrary span fabrication by macros nor execution after a panic.
