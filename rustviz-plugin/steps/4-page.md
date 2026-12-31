# 4 of 5 • From a checked history to a page

This preview uses the new drawing code only with `--lesson page`. The ordinary plugin changes in the next PR, after an independent check of the two panels.

Run `cargo test --locked -p rustviz-plugin --test steps page::` and `cargo test --locked -p rustviz-words`. With this plugin installed, try the following in a small crate containing [book](4/book.rs). Set `STEPS` to the absolute path of this directory.

```sh
cargo rv-plugin --lesson page > page.json
python3 "$STEPS/show.py" < page.json > page.html
```

Open the local page. Hover over a name, stroke, dot, arrow or ƒ. A filled triangle marks a drop. A thick stroke gives read and mutable access. A double stroke gives read access. Short double dashes mean there is no usable value. Only a stroke with a hover offers an insertion. Its shape alone makes no promise about a future take or assignment. The history describes the ordinary path, conditional on reaching each step.

## Which marks are owed?

**Only a member with an agreed history contributes a drawing.** The [schedule](../src/steps/page/mod.rs) visits the entire inventory. An author's omission is silent. Other refusals keep their evidence and contribute one qualified name to a group for their reason. In [neighbors](4/neighbors.rs), two functions share a notice, one gets its own capacity notice, and only the supported neighbor contributes marks. Its dates count visible rows. The comment between its statements has no insertion inside it.

**Each transfer uses its own producer, even if two sentences are identical.** [The description](../src/steps/page/describe.rs) indexes consumers by the supplying read or call. Each such operand has one destination, except an unkept scalar with no destruction. Walk the events in order. A transfer into a named slot accounts for both supply and receipt. A self-transfer says it once. A surviving replacement drop goes immediately before the receipt on the receiving dot. A closing dot uses the final contents and the exact loss or drop. A constant assignment has no supplier arrow. In [tokens](4/tokens.rs), two dots on line 6 carry assignment claims with distinct evidence. The literal on line 11 returns without a variable.

In [book](4/book.rs), the String passed on from keep on line 19 earns a sentence on the incoming ƒ. Without an incoming transfer there is a separate sign. A scalar passed directly on needs no such sentence. A discarded String has its own column and closing triangle. [The vocabulary](../src/steps/words.rs) has no compiler or layout dependency. The [standalone crate](../words/Cargo.toml) compiles the same file with only Serde. Every sentence receives its subject and cause.

**An arrow chain on one height follows one value at each binding.** Read top to bottom. A dot may begin with an installation (a parameter, declaration or write). It may then show reads of that value, then the end of the binding. A self-transfer is one installation reading the old contents first. A replacement destroys the old String before installation. A drop at the end of a binding is last. A dot cannot have two drops.

For each binding on a track, the first installation finds an empty position. Any installation at an occupied position starts a later track, even without an arrow. Claim by induction on moments. Only a read or closure can join the occupied dot, and the history forbids another read after a move or a closure. Two reads without an intervening write can only be copies. A chain can therefore be followed through its intermediate dots. On two tracks the earlier moment is always higher. [Order](4/order.rs) contrasts a read of the old b with a read of the new b. The swap, the two writes from opposite sides, a literal overwrite and the return to x from keep all need a second height.

This determines the flow of displayed values, up to reordering independent actions. It does not determine the whole history. A call can have effects outside the function, and the drawing has no order for independent calls on one height. Use the source links to tell calls of the same name apart. The checked history keeps the order, including reverse declaration order at the closing brace. The picture omits the result transfer of a final call returning unit, but keeps any transfers into the call. A final read of a named unit still has a caller arrow.

## Why is there room?

**Every accepted function has a finite placement without retrying any neighbor.** The [layout](../src/steps/page/layout.rs) reserves the two sides of every column, each at least 52 units. A call sign sits 34 units from its dot and extends 10 on either side. A self-transfer turns on the left, with its outgoing and incoming segments on opposite sides of its horizontal axis. In [results](2/results.rs), the result of String::from goes straight into id. When a free sign feeds another result sign on its row it goes beside it, 24 units further right. A backward pass finds the final sign even in a chain. Reserve that extra width on the receiving side, using the largest group for each column. A sign without a column takes fresh space at the body's right edge.

Process each written row in event order. Keep arrow interiors disjoint on the current track and exclude unrelated dots from them. An endpoint may coincide with another endpoint at the same binding. Combine the dot's words in order. A second destruction at that dot needs a fresh track. Whenever a placement conflicts, append one empty track. One transfer always fits it. Each moment therefore needs at most one new track. Heights increase by 36, with a separate band for headings. [Tracks](4/tracks.rs) includes two loops, nine transfers on one row and two bodies sharing a row. Admitted bodies cannot nest because an item in a block excludes its enclosing function. At a shared boundary, continue beyond the last body's right edge. A prefix sum then aligns both panels. This argues existence, assuming representable dimensions and space for the output. It makes no claim of minimum width or height.

**Every hover on a vertical stroke describes an insertion interval.** Merge the ordered nonoverlapping intervals with each column's dots. An interval starts at the last track of the preceding row and ends at the first track of the next statement's row. Only the intervening connectors use the state after the preceding dot. In book, x already has a complete line on the two remaining rows of its initializer.

The [writer](../src/steps/page/svg/mod.rs) keeps each sentence's evidence and its ranges in UTF-16 units for [the browser](lesson.js). Source contents use the normalized file, omitting only whole hidden rows. Characters forbidden in XML are displayed as control pictures or a replacement character. The [tests](page.rs) inspect real serialized examples. The next PR must check every delivered panel independently, including the links, geometry and visible words.
