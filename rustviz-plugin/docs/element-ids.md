# Page and history formats

`cargo rv-plugin` and `cargo rv-plugin --lesson page` emit the same JSON.
`cargo rv-plugin --lesson checked` exposes the compiler comparison.
Install matching builds of the plugin and the clients.

## Checked input

An array in file order, one record per function body. `name` is a qualified Rust name. `owner` is rustc's numeric local definition index and is the unique key within one crate. `heading` is a Site. All Sites have first and last physical row (one-based, both included), start and end UTF-8 byte offsets (zero-based, end excluded) in rustc's normalized file. The leading BOM and CR in CRLF are gone. A last newline gives one additional blank row.

Before the page the decision tag is one of Inside, Outside, Unchecked, Crowded and TooLarge. Size refusals carry the failed comparison. The author projection and aggregate limits affect only the page. `written` and `lowered` are tagged Result values. For Inside records, `written.Ok` gives block Site, result Kind, count of parameters, bindings in slot order, typed statements and optional tail. A binding has compiler name, token Site, ty and mutable. The printed identifier is rustc's display spelling, e.g. r#type retains its required prefix but r#ordinary is ordinary. `lowered` records admission evidence. An Inside record also has `values`, and if evaluation succeeded, `proof`. A positive proof has event, gap and answer counts plus the MIR blocks of retained drops in order. An Err records a failed check.

`values.Ok` is History. See [history.rs](../src/steps/history.rs) for every field. Id and Slot are zero-based usize indices. Place is {slot,token}. The simple value kinds are I8, I16, I32, I64, I128, Isize, U8, U16, U32, U64, U128, Usize, F32, F64, Char, Bool, String and Unit. Whole carries a printable type name, a vector of local definition indices and a transfer mode (Copy, Move or MoveWithDrop). The row is physical. Each event has an op tag plus the fields of its variant at top level. Other enums follow default Serde JSON, a string for a unit variant (e.g. "Constant"), a single-key object otherwise (e.g. {"From":3}). An input From references the Read, Borrow, Call or Build supplying the operand. Computed references a Compute event. A state Full references the Enter or Write receipt, Moved the consuming read. A gap cut is the number of events performed. Slot answers are in scope order, starting at slot 0. A cut covers insertion immediately before any physical row from first through last. Exit is the state before ordinary scope destruction. Slot labels for discarded temporaries occur only on the page, following the bindings.

A shared reference kind wraps the referent, for example `{"Shared":"String"}` or `{"Shared":"Str"}`. Borrow records a place and its receipt. Inspect follows completion of a reference initializer. The optional shared object maps each reference slot to its installation, origin and first loss, and each loan to its owner, receipt, final obligation and last holder. An outstanding demand names the issue and its holder. An invalid reference carries the earlier move, write or scope end. The checked proof records the borrow set indices, first and last MIR locations and region paths in loans. See [the shared reference rules](../steps/10-shared.md).

## Delivered output

One object with inventory, optional notes, optional `author_warnings`, integer height, code_panel and timeline_panel. Author warnings refer to physical lines and go to the author separately. The two panels are XML SVG documents. Use an XML parser once. **After decoding an attribute, its contents are plain text or JSON.** In particular, `<Text>::from` is a name. Each inventory record gives owner, name, heading and the flattened publication decision. Author carries a line and a legacy hidden flag, always false. Page limits can change an Inside record to TooLarge. The record also has drawn and a nullable [notice](../src/steps/words.rs). The notes array contains the visible notices in groups.

The roots carry width and height in px, viewBox, xml:space and data-rv-panel. The embedded stylesheet includes the palette. The source layer has id code. Each visible row has one text element, a leading space and a tspan with class line-number followed by the code itself. Row numbers on **both panels** count every source row. An author directive removes its comment suffix and keeps the row. Classes var and fn mark linked identifiers. For var, data-hash is the list of stable subject keys, space-separated. For fn, hash is that list and data-hash starts at 0 before hover. Repeated input prevents the timeline of either occurrence. Classes kw, comment and string style static tokens. Unstyled non-ASCII tokens have a plain tspan for direction isolation. Browser offsets exclude the entire gutter. Forbidden XML controls are rendered as control pictures, U+FFFE and U+FFFF as U+FFFD. If any character needs such a substitution, the entire file is withheld from drawing.

The timeline has one group per drawn owner, including an empty body. `data-rv-owner` gives its number. A confirmed group can be empty, including after an [excerpt](../steps/15-excerpts.md). The children with data-rv-kind are groups. Read the actual shapes inside them. The subject key in data-rv-var and data-hash is v{owner}-{slot}, f{owner}-{call event}, d{owner}-{build event}, caller or literal. The name is data-rv-label. Marks carry a style setting the ink. data-rv-kind is header, temporary, line, scope, connector, dot, arrow, fn or build. The noninteractive temporary and connector have no tooltip.

An interactive mark has data-rv-body, unique data-rv-id, data-rv-line and data-rv-line-end, class tooltip-trigger, data-tooltip-text and data-rv-details. For an interval, the two rows name its bounding rows. Details JSON has items and pieces. Each item contains text, fact and a list of **one-based** indices into pieces. One piece is an array of triples [visible row, start, end] with zero-based UTF-16 offsets and exclusive end. On continuation lines the range skips indentation. Whitespace inside a literal or comment stays part of that token. A [fact](../src/steps/page/model.rs) is an externally tagged variant Heading(slot), Fixed(slot), Scope(slot), End(slot), Gap([gap index,slot]), Event(event index), Element([build event,input index]), ResultType(build event), Direct([borrow event,end index]), Release(end index) or Function(call index). The flat title joins the item texts with spaces. Neither occurrence identity nor evidence is determined by the text alone.

The text baseline is 5 below the first track of that source row. Track spacing is 36. An extra 36 above the first track gives space for headings. Headers center the variable columns. Dots are circles. A triangle on one has data-rv-drop on the containing group and data-rv-destruction equal to the drop's event index. Unfaded vertical lines carry data-rv-state. Their geometry encodes full_privilege, partial_privilege, hidden or full_privilege_uninit. Only a `line` answers an insertion question. A `connector` is unfaded beside a row of [punctuation](../steps/delivery-proof.md) where its state holds. Every other `connector` and each `scope` has opacity 0.32 and no data-rv-state. A scope hover names the binding and the row of the semicolon after which it comes into scope. Its dates are the bounds of the `let` statement. An arrow's subject is its source, data-rv-to and data-rv-to-label describe its destination. data-rv-event is init_ref_param, move, copy, borrow or end_borrow. Borrow and end_borrow have dashed shafts. The end carries no value. A shaft and a transformed arrowhead give the direction. Transparent hit paths are not extra transfers. A function sign has a hit rectangle centered on its track and a text ƒ six units below it. A build sign has a hit rectangle, a diamond and its number. Its label is ◇ followed by the number. Events on a single row can use more than one track.

The [drawing key](../../rustviz-lib/src/key/key.html) uses crops of these same groups.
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
