# 3 of 5 • Does rustc tell the same story?

Run `cargo test --locked -p rustviz-plugin --test steps` and `cargo test --locked -p rustviz-plugin --lib steps::`. To inspect [replace](3/replace.rs) alone, run

```sh
SHOW_LESSON=1 cargo test --locked -p rustviz-plugin --test steps elaboration_removes -- --nocapture
```

With the plugin installed, `cargo rv-plugin --lesson checked` includes both the [proposed history](2-values.md) and the result of checking it. `proof.Ok.drops` lists original MIR blocks in runtime order. A disagreement remains visible as an error on a member.

## What has to match

**An accepted history has exactly the compiler's ordered effects, gap answers and final contents.** [The comparison](../src/steps/replay/mod.rs) requires equal lists, including duplicates, indices, sites and negative answers. It reports the first difference. [Thirteen alterations](../src/steps/replay/tests.rs) include changing a date, inserting a false permission and removing a drop. A page will require a successful check for each history it uses.

## Why an admitted source should pass

Fix a successfully checked [member](1-membership.md) on the pinned compiler with the plugin flags. Follow ordinary successors. The check relies on rustc's source maps, debug bindings, lowering and drop passes. It projects away storage bookkeeping and unwinding. A hidden temporary must still account for its value. It shares the evidence types and the selected file with the proposal. Its order, state, cuts and answers come from a fresh walk. Paths that panic or diverge promise no following effects.

**At each expression boundary a live named value has the same receipt on both sides, and an operand in flight identifies the same producer.** Parameters start in argument order. A scalar constant has no producer. A named MIR use supplies the current receipt and a new use number. A move removes that receipt. A copy preserves it. Anonymous stores and their consuming operands carry the number unchanged. In [copies](3/copies.rs) two reads of n therefore reach different arguments even though the first operand waits for an intervening store.

A direct call consumes its numbered operands in argument order and contributes one result on success. Its function operand supplies the path. `fn_span` can include the arguments. [Paths](3/paths.rs) also shows a tempting exclusion where writing out the trait input induces an adjustment. A call writes a binding, the return place or a scratch. Each store completes after its inputs, so the [target list](../src/steps/replay/outline.rs) orders written assignments by closing position, innermost first on ties. Each actual destination must match the next target. An uninitialized declaration starts at its storage instruction. The compiler's `rustc_mir_build/src/builder/expr` separates operand materialization in `as_operand.rs`, assignment in `stmt.rs`, and calls and destinations in `into.rs`.

Rows follow these producers. A literal contributes no delay to a store. The caller receives a direct scalar at the literal token. The unit constant left by an assignment carries that expression's span. Its preceding store supplies a row only inside that span. Inducting on nested stores gives both writes on line 8 in [unit](3/unit.rs). A later bare unit cannot inherit that row from a sibling.

**The two drop lists agree even when rustc emitted extra potential drops.** [Label the original drops](../src/steps/replay/runtime.rs) with distinct child scopes on a private copy, run rustc's analysis-to-runtime passes, and consume the surviving labels in order with the same places. On the unique ordinary path a whole String has definite initialization. A move clears it, a write restores it. Drop elaboration therefore retains precisely the full ones. At replacement the checked drop precedes the installing write and takes its date. At statement end an unconsumed String temporary dies. At scope end the survivors die in reverse order. In [replace](3/replace.rs) this leaves exactly the second refill, the discarded constructor and y.

**The same insertions give the same answers.** All effects of each outer statement occupy one ordered interval. No expression in the lesson has an internal insertion point. Partition the observed events there and look up each in-scope slot's last change at every nonempty gap. [The reader](../src/steps/replay/questions.rs) records every initialization and each receipt that a move consumes. For a full String, that move can only be ahead of the cut and before a replacement. This is exactly the read that the source's backward pass finds. A fixed slot permits an additional initialization exactly when no initialization exists anywhere. Read and mutable borrow follow present contents and mutability. Exact comparison includes the extent and position of every gap.
