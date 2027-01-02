# Page and history formats

`cargo rv-plugin` and `cargo rv-plugin --lesson page` emit the same JSON.
`cargo rv-plugin --lesson checked` exposes the compiler comparison.
Install matching builds of the plugin and the clients.

## Checked input

An array in file order, one record per function body. `name` is a qualified Rust name. `owner` is rustc's numeric local definition index and is the unique key within one crate. `heading` is a Site. All Sites have first and last physical row (one-based, both included), start and end UTF-8 byte offsets (zero-based, end excluded) in rustc's normalized file. The leading BOM and CR in CRLF are gone. A last newline gives one additional blank row.

Before the page the decision tag is one of Inside, Outside, Unchecked, Crowded and TooLarge. Size refusals carry the failed comparison. The author projection and aggregate limits affect only the page. `written` and `lowered` are tagged Result values. For Inside records, `written.Ok` gives block Site, result Kind, count of parameters, bindings in slot order, typed statements and optional tail. A binding has compiler name, token Site, ty and mutable. The printed identifier is rustc's display spelling, e.g. r#type retains its required prefix but r#ordinary is ordinary. `lowered` records admission evidence. An Inside record also has `values`, and if evaluation succeeded, `proof`. A positive proof has event, gap and answer counts plus the MIR blocks of retained drops in order. An Err records a failed check.

`values.Ok` is History. See [history.rs](../src/steps/history.rs) for every field. Id and Slot are zero-based usize indices. Place is {slot,token}. The simple value kinds are I8, I16, I32, I64, I128, Isize, U8, U16, U32, U64, U128, Usize, F32, F64, Char, Bool, String and Unit. Whole carries a printable type name, a vector of local definition indices and a transfer mode (Copy, Move or MoveWithDrop). The row is physical. Each event has an op tag plus the fields of its variant at top level. Other enums follow default Serde JSON, a string for a unit variant (e.g. "Constant"), a single-key object otherwise (e.g. {"From":3}). An input From references the Read, Load, Borrow, Call or Build supplying the operand. Computed references a Compute event. A Build lists contributions in source order with their field positions, including constants. A state Full references the Enter or Write receipt, Moved the consuming read. A gap cut is the number of events performed. Slot answers follow the slot indices in `active`, which is omitted for the sequence 0, 1, … in order. An ordinary gap permits insertion immediately before any physical row from first through last. When `inline` is present, first and last are equal. Insert on that row at the indicated UTF-8 byte offset in the normalized file, immediately after the left statement. Two gaps can share a cut and row. Exit is the state before ordinary scope destruction. Slot labels for discarded temporaries occur only on the page, following the bindings.

A shared reference kind wraps the referent, for example `{"Shared":"String"}` or `{"Shared":"Str"}`. Borrow records a place and its receipt. Inspect follows completion of a reference initializer. The optional shared object maps each reference slot to its installation, origin and first loss, and each loan to its owner, receipt, final obligation and last holder. An outstanding demand names the issue and its holder. An invalid reference carries the earlier move, write or scope end. The checked proof records the borrow set indices, first and last MIR locations and region paths in loans. See [the shared reference rules](../steps/10-shared.md).

A mutable reference has a kind such as `{"Mutable":"String"}`. A Borrow can have an access record giving the kind Shared, Mutable or Reserved and whether it borrows through a pointer. Omitted access means a shared borrow of the slot. A mutable pointer's gap answer adds `through` with separate read and write decisions. Assignment affects the pointer itself. A reference can also become unusable at an immediate mutable Borrow or at the Activation of a reservation. In `proof.Ok.loans`, `forwarded` gives the compiler's additional issues on temporary pointers and `activations` pairs a compiler loan index with its actual call location. The [rules for calls](../steps/16-exclusive.md) explain which phases share a mark.

A [reborrow](../steps/17-reborrows.md) of `*r` also names a parent issue when r has a local supplier. Follow `shared.loans` through `parent`, including across a move of a pointer. The `ancestor` on a reference identifies a first conflict higher in this chain. A read, shared borrow, compound update or reservation can already obstruct extending a mutable loan. `Retire` dates the end of storage for a local mutable pointer. A restriction on its dereference ending at this instruction has a `Storage` witness. The two locations of that transition coincide. On the pointer's closing dot a `Storage` fact gives the first index in `shared.ends` and the number of such restrictions. Private forwards that can end before the last demand record the storage end of their base in `storage`.

A [dereference](../steps/18-dereference.md) uses the pointer slot and its receipt. Load gives a copied result, `implicit` distinguishes the target read in a compound update, and `direct` names a binding initialized at the very same instruction when present. DropThrough and Store give the indirect destination. They leave the pointer initialized. The optional `shared.contents` maps an event to a root slot and the event since which its contents have been current. A normal read or drop needs an entry only when that date differs from the slot's receipt. An external root is identified by the parameter that supplied the address. The optional `shared.writable` lists those observations for each call's effective mutable inputs, in argument order. On return describe their contents by the call event. There need not have been a write.

A shared reference obtained by borrowing through another shared reference can have a Read with mode Share. It keeps the supplier's origin. A [mutable block result](../steps/19-pointers.md) can travel through private reborrows before installation. Both `shared.forwarded` and `proof.Ok.loans.forwarded` are indexed by the operand event, including a Read for a move. The optional `shared.at_reservation` maps each public reservation that overlaps earlier shared loans of its place to the receipts of their current users, in binding order. Two receipts can have one origin.

For a drawing, the [page reader](../steps/19-answers.md) starts
from the agreed operations and their positions in the typed
program. It reconstructs the other history fields before checking
the marks. The operation positions used for this check are private.
The checked trace alone does not certify a delivered page.

## Delivered output

One object with inventory, optional notes, optional `author_warnings`, integer height, code_panel and timeline_panel. Author warnings refer to physical lines and go to the author separately. The two panels are XML SVG documents. Use an XML parser once. **After decoding an attribute, its contents are plain text or JSON.** In particular, `<Text>::from` is a name. Each inventory record gives owner, name, heading and the flattened publication decision. Author carries the directive line and a hidden flag. It is true exactly when a [helper](../steps/19-hide.md) also loses its code. Page limits can change an Inside record to TooLarge. A [failure in a drawing](../steps/19-errors.md) gives the page decision and notice InternalError with drawn set to false. The original decision stays in the checked trace. The record also has drawn and a nullable [notice](../src/steps/words.rs). The notes array contains the visible notices in groups.

The roots carry width and height in px, viewBox, xml:space and data-rv-panel. The embedded stylesheet includes the palette. The source layer has id code. Each numbered source row has one text element, a leading space and a tspan with class line-number followed by the code itself. Row numbers on **both panels** count every source row. In place of each maximal run of omitted helpers and their comments there is one unnumbered text element with `data-rv-kind="omission"`. It gives the original range and helper names in source order, in the colour of comments. It has no data-rv-id, data-rv-line or tracks. Find a source row by its data-rv-line, since the numbers can jump. Elsewhere a directive removes its comment suffix and keeps the row. Classes var and fn mark linked identifiers. For var, data-hash is the list of stable subject keys, space-separated. For fn, hash is that list and data-hash starts at 0 before hover. Repeated input prevents the timeline of either occurrence. Classes kw, comment and string style static tokens. Unstyled non-ASCII tokens have a plain tspan for direction isolation. Browser offsets exclude the entire gutter. Forbidden XML controls are rendered as control pictures, U+FFFE and U+FFFF as U+FFFD. If any character needs such a substitution, the entire file is withheld from drawing.

The timeline has one group per drawn owner, including an empty body. `data-rv-owner` gives its number. A confirmed group can be empty, including after an [excerpt](../steps/15-excerpts.md). The children with data-rv-kind are groups. Read the actual shapes inside them. The subject key in data-rv-var and data-hash is v{owner}-{slot}, f{owner}-{call event}, d{owner}-{build event}, caller or literal. The name is data-rv-label. Marks carry a style setting the ink. data-rv-kind is header, temporary, line, scope, connector, dot, arrow, build or fn. Only a temporary heading lacks a tooltip. All lengths of a column, including both rails of a double line, are interactive.

An interactive mark has data-rv-body, unique data-rv-id, data-rv-line and data-rv-line-end, class tooltip-trigger, data-tooltip-text and data-rv-details. For an interval, the two rows name its bounding rows. Details JSON has items and pieces. Each item contains text, fact and a list of **one-based** indices into pieces. One piece is an array of triples [visible row, start, end] with zero-based UTF-16 offsets and exclusive end. On continuation lines the range skips indentation. Whitespace inside a literal or comment stays part of that token. A [fact](../src/steps/page/model.rs) is an externally tagged variant Heading(slot), Fixed(slot), Scope(slot), End(slot), Gap([gap index,slot]), Between([slot,event index]), Departure(slot), Event(event index), Direct([issue event,end index]), Element([build event,source ordinal]), ResultType(build event), Release(end index), Storage([end index,length]) or Function(call index). The end index refers to `shared.ends`. Storage covers a run of ends at an intermediate pointer's closing dot. The flat title joins the item texts with spaces. Neither occurrence identity nor evidence is determined by the text alone.

The text baseline is 5 below the midpoint of the first and last
tracks of that source row. `data-rv-tracks` counts them. Exactly
when the count exceeds one, `data-rv-spread` gives the distance
from first to last. The steps in between can differ. Read the
positions from the marks. Within a row allow at least 22 units,
at least 28 immediately above a track with a star and between
[adjacent dots in one column](../steps/delivery-proof.md).
Between rows allow at least 36. A heading needs another 36 above the
first track.

Headers center the variable columns. Dots are circles. A triangle on one has data-rv-drop on the containing group and data-rv-destruction equal to the drop's event index. Unfaded vertical lines carry data-rv-state. Their geometry encodes full_privilege, partial_privilege, hidden or full_privilege_uninit. Only a `line` answers an insertion question. Its `Gap` names the exact gap and slot. For a run of ordinary breaks, data-rv-line gives the row before the first break and data-rv-line-end gives the row of the final break. Equal row numbers denote an [inline edit](../steps/19-strokes.md). The last source range then identifies the terminator of the preceding statement. A `connector` is unfaded where its state is [settled](../steps/delivery-proof.md). Every other `connector` and each `scope` has opacity 0.32 and no data-rv-state. A connector's `Between` names the column and witness operation, or `Departure` identifies an outer binding as the function returns. Its dates bound the stroke. Neither fact offers an edit. A scope hover names the binding and the row of the semicolon after which it comes into scope. Its dates are the bounds of the `let` statement. An arrow's subject is its source, data-rv-to and data-rv-to-label describe its destination. data-rv-event is init_ref_param, move, copy, borrow or end_borrow. Borrow and end_borrow have dashed shafts. Their width is 4 for mutable loans including reservations and 2 for immutable loans. An end arrow carries no value. A construction sign has a hit rectangle, a diamond and its number. Its label is ◇ followed by the number. A shaft and a transformed arrowhead give the direction. Transparent hit paths are not extra transfers. A function sign has a hit rectangle centered on its track and a text ƒ six units below it. Events on a single row can use more than one track.

A [result passed directly on](../steps/19-arrows.md) can have a call event at both ends of an arrow. The source is the supplying call and the destination is the call with that argument. Match their keys even when the names coincide. Each sign names one call. Two arrows may meet at a sign and several signs may have the same key. The result sentence and both source links belong to the arrow. An unused result without a drop can have its own sign with no arrow.

On a dot, a six-ray star above and to the right of the circle means a value access through that pointer. The path is a child of the dot after the circle and optional triangle. A triangle here belongs to the old contents of the pointed-to place. Match an arrow's endpoint to its dot by subject and occurrence, since a transfer into a star does not install a reference. An indirect read saved before a loan ends and the subsequent receipt can be two separately dated dots with links to both uses.

In [swap](../steps/19/swap.rs) the thin arrow on line 5
and both starred dots share the load's `Event`. Follow that
index to the store consuming the load. The links name the
source pointer and then the destination pointer, followed by
the local owners in that order when present. When a copy
needs both stars in one column or on opposite sides of a
release, the dots have separate `Event` indices and no copy
arrow.

Indices in `shared.ends` keep issue order for ties. Read
separate marks at one operation from top to bottom, children
before parents. In [append](../steps/19/call_ends.rs) on
line 4, `Release(1)` precedes `Release(0)`. Both date the
same return. In a multiline print the borrow dot is on the
last row of the invocation. The reason for an earlier reference
becoming unusable cites the row of the underlined operand.

On a public reservation with earlier readers, both the dot and the arrow link the place, the call and each reader's declaration. Read the item's piece indices in order. The dot can also carry an earlier item with links of its own. A transfer through a block can have a sending dot and a later receiving dot. Follow the links to the supplier, binding and closing brace on both dots.

The [drawing key](../../rustviz-lib/src/key/key.html) uses crops of these same groups.
A dashed arrow includes the dot on the borrowed column. The two
outgoing samples reflect the whole crop to keep this dot on the left.
See [what the signs promise](../steps/19-key.md).
The [page tests](../steps/page/key.rs) check the visible shapes against the
named examples, look for a key entry for every mark and check the
words of each row. Each of the four kinds of line has a faded
sample in the row about joins. An unfaded join looks like an answer
and needs no row of its own. After a drawing
changes, run `RV_UPDATE_KEY=1 cargo test -p rustviz-plugin --test steps page::key::key_samples_match_rendered_marks`
from the workspace and check the viewBoxes in both clients.

## Reading an id

Treat ids as opaque outside the current page. A code row has id
`code:L5` for visible row 5. A timeline mark such as `b3m8` belongs
to owner 3 and has ordinal 8 within that owner. Ordinals count
interactive groups in document order from zero. Find the containing
group with `closest('[data-rv-id]')` when the pointer hits a path
or a glyph. Use the subject keys and the caption's evidence to
identify transfers. Different marks may refer to the same event.
The hover event format groups `scope` and `connector` with `line`.
Use the SVG group's own kind to distinguish an insertion answer.
