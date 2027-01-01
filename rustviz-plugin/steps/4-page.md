# 4 of 5 • From a checked history to a page

The ordinary plugin and `--lesson page` use this drawing followed by [the panel check](5-delivery.md).

Run `cargo test --locked -p rustviz-plugin --test steps page::` and `cargo test --locked -p rustviz-words`. With this plugin installed, try the following in a small crate containing [book](4/book.rs). Set `STEPS` to the absolute path of this directory in a checkout. A packaged copy of `show.py` also accepts the path to `rustviz-lib/src/helpers.js` as an argument.

```sh
cargo rv-plugin --lesson page > page.json
python3 "$STEPS/show.py" < page.json > page.html
```

Open the local page. Hover over a name, stroke, dot, arrow or ƒ. A filled triangle marks a drop. A dashed arrow starts an [immutable borrow](10-shared.md). A dashed arrow back ends it. A [direct borrow by a call](11-calls.md) can show its end on the outgoing arrow and dot. Otherwise a later dot on the owner records the return. Read use permissions only on an unfaded stretch. A thick stroke there gives read and mutable access. A double stroke gives read access. Short double dashes mean there is no usable value. Round dots mean the column still holds a value while a [different binding](8-scopes.md) has that name. A faded stretch joins marks. It says nothing about using the variable. Only an unfaded stretch with a hover answers for an added statement. Before the end of a declaration it can tell you where the new binding comes into scope. No stroke alone promises that you can take the value or make an assignment. A read used only in a calculation or comparison has no mark. Its [variable must receive no other value before delivery](9-operators.md). The history describes the ordinary path, conditional on reaching each step.

When [several inputs make a whole](14-construction.md), direct
arrows into a fresh column show the inputs. Only the last receipt
starts its full stroke. A numbered diamond identifies a construction
without a fresh column or with intervening effects. Follow arrows to
the number and from it, within the same function. A field label or
position appears on the transfer. Read written constants in the
source. The receipt or outgoing diamond names the resolved variant.

An [empty vector list](15-vectors.md) has no incoming elements.
With a fresh name, its receipt alone shows the construction.

A [mutable loan](16-exclusive.md) uses thick dashes. An immutable
one uses thin dashes. A dashed arrow back has the width of its loan.
A short call can include the end on the outgoing arrow. A reservation
can leave a double stroke while later arguments still read the value.

## Which marks are owed?

**Only a member with an agreed history contributes a drawing.** The [schedule](../src/steps/page/mod.rs) visits the entire inventory. An author's omission is silent. Other refusals keep their evidence and contribute one qualified name to a group for their reason. In [neighbors](4/neighbors.rs), two functions share a notice, one gets its own capacity notice, and only the supported neighbor contributes marks. Its dates count every source row. The comment between its statements has no insertion inside it.

**Each transfer uses its own producer, even if two sentences are identical.** [The description](../src/steps/page/describe.rs) indexes consumers by the supplying read, call or construction. Each such operand has one destination, except an unkept scalar with no destruction. Walk the events in order. A transfer into a named slot accounts for both supply and receipt. A self-transfer says it once. A surviving replacement drop and the installation share the receiving dot. The caption puts the old drop before the new receipt. The two [internal orders of packing](14-construction.md) have the same effect on the binding. A closing dot uses the final contents and the exact loss or drop. A constant or [calculated](9-operators.md) assignment has no supplier arrow. In [tokens](4/tokens.rs), two dots on line 6 carry assignment claims with distinct evidence. The literal on line 11 returns without a variable.

In [book](4/book.rs), the String passed on from keep on line 19 earns a sentence on the incoming ƒ. That requires the argument read to immediately precede the result and share its row. Otherwise the result gets a separate sign. [Forward](5/forward.rs) shows why a sign cannot cross another argument’s assignment. A scalar passed directly on needs no such sentence. A discarded String has its own column and closing triangle. [The vocabulary](../src/steps/words.rs) has no compiler or layout dependency. The [standalone crate](../words/Cargo.toml) compiles the same file with only Serde. Every sentence receives its subject and cause.

**An arrow chain on one height follows one value at each binding.** Read top to bottom. A dot may begin with an installation (a parameter, declaration or write). It may then show reads of that value, then the end of the binding. A self-transfer is one installation reading the old contents first. A replacement destroys the old String before installation. A drop at the end of a binding is last. A dot cannot have two drops.

For each binding on a track, the first installation finds an empty position. Any installation at an occupied position starts a later track, even without an arrow. Claim by induction on moments. Only a read or closure can join the occupied dot, and the history forbids another read after a move or a closure. Two reads without an intervening write can only be copies. A chain can therefore be followed through its intermediate dots. On two tracks the earlier moment is always higher. [Order](4/order.rs) contrasts a read of the old b with a read of the new b. The swap, the two writes from opposite sides, a literal overwrite and the return to x from keep all need a second height.

With its hovers and underlined source, the picture determines the flow of displayed values up to reordering independent actions. A literal assignment adds a sentence on a dot without an incoming arrow. On one row `let c = b;` and `b = 5; let c = b;` can therefore have identical shapes. Hover over b to tell them apart. It does not determine the whole history. A call can have effects outside the function, and the drawing has no order for independent calls on one height. Use the source links to tell calls of the same name apart. The checked history keeps the order, including reverse declaration order at the closing brace. The picture omits the result transfer of a final call returning unit, but keeps any transfers into the call. A final read of a named unit still has a caller arrow.

## Why is there room?

**Every accepted function has a finite placement without retrying any neighbor.** The [layout](../src/steps/page/layout.rs) reserves the two sides of every column, each at least 52 units. A call sign sits 34 units from its dot for a transfer and 50 for a dashed arrow. It extends 10 on either side. Reserve at least another 4 beyond the far edge. The longer arm leaves room for three dashes between the dot, arrowhead and sign. A self-transfer turns on the left, with its outgoing and incoming segments on opposite sides of its horizontal axis. In [results](2/results.rs), the result of String::from goes straight into id. When consecutive calls with no intervening scope close have result signs on one row, an argument sign goes beside the result it feeds, 24 units further right. A backward pass finds the final sign even in a chain. Reserve that extra width on the receiving side, using the largest group for each column. A sign without a column takes fresh space at the body's right edge.

Process each written row in event order. Keep arrow interiors disjoint on the current track and exclude unrelated dots from them. An endpoint may coincide with another endpoint at the same binding. Combine the dot's words in order. A second destruction at that dot needs a fresh track. Whenever a placement conflicts, append one empty track. One transfer always fits it. Each moment therefore needs at most one new track. Consecutive tracks leave [room for their marks](delivery-proof.md), with a separate band for headings. [Tracks](4/tracks.rs) includes two loops, nine transfers on one row and two bodies sharing a row. The initial preview assumed that bodies could only overlap at a shared boundary. A definition nested in a written type and a module compiled twice both break that premise. PR 5 reserves the whole extent of each earlier body that still covers the new one's first row. A prefix sum then aligns both panels. This argues existence, assuming representable dimensions and space for the output. It makes no claim of minimum width or height.

**A line has full ink wherever its state is known to hold.** Merge the ordered nonoverlapping intervals with each column's dots. An interval starts at the last track of the preceding row and ends at the first track of the next statement's row. The preceding dot gives the state. A later binding of the same name can hide it until the inner scope ends. That gives every insertion answer. Inside a statement the line keeps its ink too, above each row where the changes drawn so far are just those that have happened. In [joins](15/joins.rs) `day` has its ink all the way through the call in `waiting`, but `fresh` has no value yet beside its `);`. Fade the line only where a change is drawn early or late, between two changes on one row, and before the end of a `let`. A change can come from another column, as when the triangle on `book` ends the use of `old` in [nested](15/stops.rs). The [page reader](delivery-proof.md) checks the partition and the actual ink.

In [lines](15/lines.rs), the declaration of price starts on line 4. Its dot is next to the 2 on line 5. Only after the semicolon on line 6 can the name refer to that binding. A faded line links the name and semicolon. On line 13 the name in the initializer still means price₁. On line 14, after the semicolon, it means price₂. On lines 23 and 24 the declarations have finished, but the break is in a comment. In [book](4/book.rs) x has a faded thick line through its initializer.

The [writer](../src/steps/page/svg/mod.rs) keeps each sentence's evidence and its ranges in UTF-16 units for [the browser](../../rustviz-lib/src/helpers.js). The code panel retains every normalized row up to any [directive comment](15-excerpts.md). Characters forbidden in XML are displayed as control pictures or a replacement character. The [tests](page.rs) inspect real serialized examples. The [publication check](../src/steps/audit/mod.rs) covers the links, geometry and visible words.
