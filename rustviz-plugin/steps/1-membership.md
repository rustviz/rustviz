# 1 of 5 • Which functions can the moves lesson explain?

This PR adds a review command. Ordinary page generation still uses the existing plugin. The next PR will evaluate the accepted source. Later PRs will compare that evaluation to the instructions, build a picture and check both delivered panels.

## Try it

From the workspace root, run `cargo test --locked -p rustviz-plugin --test steps`. To see the actual JSON for one file, run

```sh
SHOW_LESSON=1 cargo test --locked -p rustviz-plugin --test steps both_readers -- --nocapture
```

The tests invoke the real driver for each file. With this plugin installed, `cargo rv-plugin --lesson membership` in a small crate prints the same inventory. Use `--file` for a compiled module. Offsets refer to rustc's normalized UTF-8 file, with the end excluded. Rows are one-based.

## The language

A function here is a safe synchronous free function with a Rust ABI, no generics and no `const`. Values are i32, bool, unit and the standard String, all passed by value. Allow fresh names, optional `mut`, declarations with or without an initializer, expression statements and an optional tail expression. Parentheses are transparent. Calls take expressions as arguments. Assignment returns unit.

## Three claims

**Each function body in the selected file gets one decision.** [The driver](../src/steps/mod.rs) enumerates rustc's function and associated-function body owners before classification. It sorts by offset and definition index, retaining both even when two headings share a row. [Author directives](../src/steps/file.rs) use actual comment tokens. A skip selects the last declaration on the row or the innermost covering function when there is no declaration. This silently removes the entire owner, even for a local. A row shared with other code stays visible. In [authors](1/authors.rs), first survives a skip on second, and the hidden outer function takes its nested function with it.

**Every Inside record has two positive witnesses for the same bindings.** [The source reader](../src/steps/written.rs) replaces each accepted expression with a literal, a resolved local use, a local assignment or a direct call. It checks the by-value signature of the callee, without assuming its body returns. It recognizes the standard String constructor by compiler identity and its literal argument. The lexed item also rules out an invocation or attribute erased before type checking. See [boundary](1/boundary.rs), where the inner block disappears in MIR and the comments inside a string are harmless.

[The instruction reader](../src/steps/lowered.rs) separately checks the signature, all locals, debug roots, statements and terminators. Starting at entry there is one ordinary successor until return. Repeating a block on this path fails. Unwind targets must stay in cleanup, whose chains may share an already checked suffix. A final census excludes detached blocks. Both readers reject repeated names. Equality of counts and a match for every name, argument position, type and binding mode give a bijection. In [admit](1/admit.rs), inspect the normal and cleanup blocks of refill. A positive trace does not yet imply that the two instruction histories agree.

**A capacity refusal carries the failed comparison.** Each parameter, local value use and call contributes one unit on its first token row. A target and a constant supply no extra transfer. In [room](1/room.rs), the seventeenth read on one row exceeds sixteen. Moving its token down restores admission. The nested call on line 18 costs eleven and fits, even though arithmetic in the callee is outside this lesson. The other limits are `max(1, locals) × max(locations, rows) ≤ 1,200,000`, `max_uses × max(max_uses, locations) ≤ 1,200,000` and `edges × paths + subset facts ≤ 400,000,000`. Here locals excludes the return place and max_uses counts the most frequent local in the instructions, including scratch, return and cleanup. Saturating arithmetic cannot turn an excess into a pass. These are input limits. They make no claim that all arrows will fit.

An exclusion on the source side is sufficient even when lowering erased its cause. Missing evidence or a failed compiler comparison on a source member yields Unchecked. This claim assumes a successfully checked program, faithful compiler spans and identities, and the pinned toolchain. It covers neither arbitrary span fabrication by macros nor execution after a panic.
