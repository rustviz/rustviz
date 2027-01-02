# Page and history formats

`cargo rv-plugin` and `cargo rv-plugin --lesson page` emit the same JSON.
`cargo rv-plugin --lesson checked` exposes the compiler comparison.
Install matching builds of the plugin and the clients.

## Checked input

An array in file order, one record per function body. `name` is a qualified Rust name. `owner` is rustc's numeric local definition index and is the unique key within one crate. `heading` is a Site. All Sites have first and last physical row (one-based, both included), start and end UTF-8 byte offsets (zero-based, end excluded) in rustc's normalized file. The leading BOM and CR in CRLF are gone. A last newline gives one additional blank row.

Before the page the decision tag is one of Inside, Outside, Unchecked, Crowded and TooLarge. Size refusals carry the failed comparison. The author projection and aggregate limits affect only the page. `written` and `lowered` are tagged Result values. For Inside records, `written.Ok` gives block Site, result Kind, count of parameters, bindings in slot order, typed statements and optional tail. A binding has compiler name, token Site, ty and mutable. The printed identifier is rustc's display spelling, e.g. r#type retains its required prefix but r#ordinary is ordinary. `lowered` records admission evidence. An Inside record also has `values`, and if evaluation succeeded, `proof`. A positive proof has event, gap and answer counts plus the MIR blocks of retained drops in order. An Err records a failed check.

On a straight path, `values.Ok` is History. See [history.rs](../src/steps/history.rs) for every field. Id and Slot are zero-based usize indices. Place is {slot,token}. The simple value kinds are I8, I16, I32, I64, I128, Isize, U8, U16, U32, U64, U128, Usize, F32, F64, Char, Bool, String and Unit. Whole carries a printable type name, a vector of local definition indices and a transfer mode (Copy, Move or MoveWithDrop). The row is physical. Each event has an op tag plus the fields of its variant at top level. Other enums follow default Serde JSON, a string for a unit variant (e.g. "Constant"), a single-key object otherwise (e.g. {"From":3}). An input From references the Read, Load, Borrow, Call or Build supplying the operand. Computed references a Compute event. A Build lists contributions in source order with their field positions, including constants. A state Full references the Enter or Write receipt, Moved the consuming read. A gap cut is the number of events performed. Slot answers follow the slot indices in `active`, which is omitted for the sequence 0, 1, … in order. An ordinary gap permits insertion immediately before any physical row from first through last. When `inline` is present, first and last are equal. Insert on that row at the indicated UTF-8 byte offset in the normalized file, immediately after the left statement. Two gaps can share a cut and row. Exit is the state before ordinary scope destruction. Slot labels for discarded temporaries occur only on the page, following the bindings.

For a [named struct](../steps/61-places.md), `members` on a binding or
instruction root lists fields in preorder, in declaration order within each parent,
including private fields. On `Read`, `Borrow` and
[`WriteField`](../steps/71-stores.md), `field` records a selection
by definition, index, token, spelling and type. A loan
names this index too. Each answer has a parallel list `fields` of
answers for its children. Empty lists can be omitted. A `Partial`
state still identifies the root installation. Consult the child
states for individual moves and installations. `WriteField` has
a `target` place for the owner, a `field` selection and an `input`.
Its event number becomes the receipt for this child only.

In `parts`, `remaining` maps a field move or installation event
to the positions and receipts present immediately afterwards.
`drops` maps a destruction event to the portions due in order.
A `Drop` with cause `Field {slot,index}` pays for just one old
occupant. `exit` maps a binding to the child states just before
leaving scope.

A shared reference kind wraps the referent, for example `{"Shared":"String"}` or `{"Shared":"Str"}`. Borrow records a place and its receipt. Inspect follows completion of a reference initializer. The optional shared object maps each reference installation to its slot, origin and first loss, and each loan to its owner, receipt, final obligation and last holder. An outstanding demand names the issue and its holder. An invalid reference carries the earlier move, write or scope end. The checked proof records the borrow set indices, first and last MIR locations and region paths in loans. See [the shared reference rules](../steps/10-shared.md). The optional shared.slices list identifies the supplier event for each [conversion to a string slice](../steps/34-coercions.md). In the proof, loans.slices maps each such event to the input and output locals and location of the implicit Deref call. The path in loans.flows for that output includes its fresh lifetime.

A mutable reference has a kind such as `{"Mutable":"String"}`. A Borrow can have an access record giving the kind Shared, Mutable or Reserved and whether it borrows through a pointer. Omitted access means a shared borrow of the slot. A mutable pointer's gap answer adds `through` with separate read and write decisions. Assignment affects the pointer itself. A reference can also become unusable at an immediate mutable Borrow or at the Activation of a reservation. In `proof.Ok.loans`, `forwarded` gives the compiler's additional issues on temporary pointers and `activations` pairs a compiler loan index with its actual call location. The [rules for calls](../steps/16-exclusive.md) explain which phases share a mark.

A [reborrow](../steps/17-reborrows.md) of `*r` also names a parent issue when r has a local supplier. Follow `shared.loans` through `parent`, including across a move of a pointer. The `ancestor` on a reference identifies a first conflict higher in this chain. A read, shared borrow, compound update or reservation can already obstruct extending a mutable loan. `Retire` dates the end of storage for a local mutable pointer. A restriction on its dereference ending at this instruction has a `Storage` witness. The two locations of that transition coincide. On the pointer's closing dot a `Storage` fact gives the first index in `shared.ends` and the number of such restrictions. Private forwards that can end before the last demand record the storage end of their base in `storage`.

A [dereference](../steps/18-dereference.md) uses the pointer slot and its receipt. Load gives a copied result, `implicit` distinguishes the target read in a compound update, and `direct` names a binding initialized at the very same instruction when present. DropThrough and Store give the indirect destination. They leave the pointer initialized. The optional `shared.contents` maps an event to a root slot and the event since which its contents have been current. A normal read or drop needs an entry only when that date differs from the slot's receipt. A parameter names a place supplied on entry. For a [returned reference](../steps/65-copy.md), the first binding receiving the result names its contents. Different returned references could still point to the same place. The optional `shared.writable` lists those observations for each call's effective mutable inputs, in argument order. On return describe their contents by the call event. There need not have been a write.

For a [string range](../steps/64-ranges.md), the written call and the checked event both give `range` as `Full`, `From`, `To` or `Between`. After the receiver, `args` lists the expressions for the written endpoints in order. A vector position has no `range` field.

A shared reference obtained by borrowing through another shared reference can have a Read with mode Share. It keeps the supplier's origin. A [mutable block result](../steps/19-pointers.md) can travel through private reborrows before installation. Both `shared.forwarded` and `proof.Ok.loans.forwarded` are indexed by the operand event, including a Read for a move. The optional `shared.at_reservation` maps each public reservation that overlaps earlier shared loans of its place to the receipts of their current users, in binding order. Two receipts can have one origin.

For a [method](../steps/methods.md), element zero of `Call.args` supplies the receiver, including [by value](../steps/everyday.md). In `written.Ok` each member of `Format.args` is either a Place or a [scalar call expression](../steps/printing-calls.md) with `site`, `ty` and `form`. In the corresponding history Call the `From` input identifies the Borrow of the named place or the Call that produced the scalar. These are in tuple order, explicit inputs first, then captures. Several records can refer to one input. In `proof.Ok.loans.formatting` the optional `scalars` map gives the compiler loan `index` and `reserve` location for each private result address, keyed by the producing event. The private slot has no column or public Borrow event.

A reference result has origin `Result` with the event index of its
call. The call lists the positions and source sites in `requires`,
including both positions when one name is used twice. The entry in
`shared.results` gives the sorted union of their required issues.
It can be empty. In `shared.arguments` each pending operand has a
`call` and an ordered list of `issues`. Follow each issue through
`parent` for its earlier requirements. The first incompatible
access for each affected issue appears in `conflicts` on the
receipt in issue order. The earliest one in execution order gives
`lost`. See [the combined rules](../steps/51-joined.md).

For a drawing, the [page reader](../steps/43-contract.md) starts
from the agreed operations and their positions in the typed
program. It reconstructs the other history fields before checking
the marks. The operation positions used for this check are private.
The checked trace alone does not certify a delivered page.


## Families of histories

[Choices](../steps/21-if.md) introduce parallel arrays under
`lowered.Ok.normal`, `values.Ok` and `proof.Ok`. Each entry has a
`via` key and a `value`. A key lists the test Site, arity and
zero-based arm at each choice in evaluation order. Entries follow
source order at each split, including a possible unwritten skip.
A value is respectively a list of ordinary block numbers, a History
or a proof. Interpret event ids within that entry only. The declaration
table belongs to the function. A gap lists the active slots in order.
An absent `active` field means consecutive indices from zero.

`turns` in a History give the written region, test, arms, test input,
selected index and half-open interval of arm events. A fork's
`extent` includes grouping around the choice. Its `join` is the
row of the closing brace. The upper split uses `test.last`.
A [saved result](../steps/35-with-16.md) assigned to a variable
waits for `extent.last`. A skipped scope
has no close. Its locals have no exit on this path. The proof gives
one `cuts` entry for each gap, omitting the field for no gaps. `Before`
names a block and statement index. `Edge` names a from and to block,
after the successful edge effect and before joining the other arm.
## Delivered output

One object with inventory, optional notes, optional `author_warnings`, integer height, code_panel and timeline_panel. Author warnings refer to physical lines and go to the author separately. The two panels are XML SVG documents. Use an XML parser once. **After decoding an attribute, its contents are plain text or JSON.** In particular, `<Text>::from` is a name. Each inventory record gives owner, name, heading and the flattened publication decision. Author carries the directive line and a hidden flag. It is true exactly when a [helper](../steps/19-hide.md) also loses its code. Page limits can change an Inside record to TooLarge. A [failure in a drawing](../steps/19-errors.md) gives the page decision and notice InternalError with drawn set to false. The original decision stays in the checked trace. The record also has drawn and a nullable [notice](../src/steps/words.rs). The notes array contains the visible notices in groups.

For `Outside` the [writer](../src/steps/words.rs) and
[library](../../rustviz-lib/src/lib.rs) list the `Notice` variants.
A notice names all the functions in the group. Some identify
an unsupported [expression position](../steps/75-reasons.md).
For example `IfArgument` and `MatchArgument` locate a choice
[inside an argument](../steps/71-positions.md).
`IfWithReference` and `MatchWithReference` apply when the choice
itself supplies a restricted input, a method receiver adjusted
to a reference or an operand of an indexing operation.
[ReassignedReference](../steps/71-reassigned.md) identifies
a later input that assigns to the mutable reference through
which an earlier input of the same call borrows.
`TooLong`,
`Crowded` and `Unchecked` have separate notices. A failed proof
also gives `Unchecked`. Author omissions have no notice.

The roots carry width and height in px, viewBox, xml:space and data-rv-panel. The embedded stylesheet includes the palette. The source layer has id code. Each numbered source row has one text element, a leading space and a tspan with class line-number followed by the code itself. Row numbers on **both panels** count every source row. In place of each maximal run of omitted helpers and their comments there is one unnumbered text element with `data-rv-kind="omission"`. It gives the original range and helper names in source order, in the colour of comments. It has no data-rv-id, data-rv-line or tracks. Find a source row by its data-rv-line, since the numbers can jump. Elsewhere a directive removes its comment suffix and keeps the row. Classes var and fn mark linked identifiers. For var, data-hash is the list of stable subject keys, space-separated. For fn, hash is that list and data-hash starts at 0 before hover. Repeated input prevents the timeline of either occurrence. Classes kw, comment and string style static tokens. Unstyled non-ASCII tokens have a plain tspan for direction isolation. Browser offsets exclude the entire gutter. Forbidden XML controls are rendered as control pictures, U+FFFE and U+FFFF as U+FFFD. If any character needs such a substitution, the entire file is withheld from drawing.

The timeline has one group per drawn owner, including an empty body. `data-rv-owner` gives its number. A confirmed group can be empty, including after an [excerpt](../steps/15-excerpts.md). The children with data-rv-kind are groups. Read the actual shapes inside them. The subject key in data-rv-var and data-hash is v{owner}-{slot}, f{owner}-{call event}, d{owner}-{build event}, caller or literal. The name is data-rv-label. Marks carry a style setting the ink. data-rv-kind is header, temporary, line, scope, connector, dot, arrow, build or fn. Only a temporary heading lacks a tooltip. All lengths of a column, including both rails of a double line, are interactive.

An interactive mark has data-rv-body, unique data-rv-id, data-rv-line and data-rv-line-end, class tooltip-trigger, data-tooltip-text and data-rv-details. For an interval, the two rows name its bounding rows. Details JSON has items and pieces. Each item contains text, fact and a list of **one-based** indices into pieces. One piece is an array of triples [visible row, start, end] with zero-based UTF-16 offsets and exclusive end. On continuation lines the range skips indentation. Whitespace inside a literal or comment stays part of that token. A [fact](../src/steps/page/model.rs) is an externally tagged variant Heading(slot), Fixed(slot), Scope(slot), End(slot), Gap([gap index,slot]), Between([slot,event index]), Departure(slot), Event(event index), Remaining(event index), Direct([issue event,end index]), Element([build event,source ordinal]), ResultType(build event), Release(end index), Storage([end index,length]) or Function(call index). The end index refers to `shared.ends`. Storage covers a run of ends at an intermediate pointer's closing dot. The flat title joins the item texts with spaces. Neither occurrence identity nor evidence is determined by the text alone.

The slot in a `v` key is a **column** number. Binding numbers
come first. Additional field numbers follow in order of binding
then declaration, before temporarily labelled results. The headings
appear in reading order, with each field next to its binding.
A `rect` with `data-rv-family` set to the binding key and a
bracket path sit behind an open group. Neither is interactive.
Use the `header` text and the linked declaration and selection
tokens to identify a field column. A `Gap` fact names a gap index
and a column. Its answer for a field is in the corresponding
binding's `fields` list.

On a shared column a selected field has its name on the arrow,
or on the dot for an operation with no arrow. This `text` belongs
to that mark's hover. With two shared columns each name belongs
to its own end of the arrow, in source then destination order.
A loop has one label, `p.x` or `p.x to p.y`.

The source dot of a field move carries a `Remaining` fact with
the move event number. For a direct move into a field of the same
binding use the receiving dot and its installation event instead.
A repair of the last missing field also uses this latter form.
The fact describes the state after the event it names. A [format
address](../steps/60-print-fields.md) links both tokens and the
macro. It can have one `Direct` fact for the issue and end, or
separate marks when the field waits through a calculation.

On a [family of visits](../steps/100-fields.md) use
`RemainingAt` with the byte of the final selector of the
changed place. The question on an open member retains both the
heading's selection and each cited move, sharing identical links.
A `ResultColumn` for assignment to a field links the target
binding, the choice keyword and the selector. Follow its outgoing
transfer to the same three links. The drop mask of a product is
the **union** of visits paying for individual fields. It can
cover every visit with no single field charged on all visits.

The text baseline is 5 below the midpoint of the first and last
tracks of that source row. `data-rv-tracks` counts them. Exactly
when the count exceeds one, `data-rv-spread` gives the distance
from first to last. The steps in between can differ. Read the
positions from the marks. Within a row allow at least 22 units,
at least 28 immediately above a track with a star and between
[adjacent dots in one column](../steps/delivery-proof.md).
Between rows allow at least 36, or 54 beside a split or join. A heading needs another 36 above the
first track. Tracks on a row with a split, join or two tips
returning to a common stem stay 36 units apart for the slants.

Headers center the variable columns. Dots are circles. A triangle on one has data-rv-drop on the containing group and data-rv-destruction equal to the drop's event index. Unfaded vertical lines carry data-rv-state. Their geometry encodes full_privilege, partial_privilege, hidden or full_privilege_uninit. Only a `line` answers an insertion question. Its `Gap` names the exact gap and slot. For a run of ordinary breaks, data-rv-line gives the row before the first break and data-rv-line-end gives the row of the final break. Equal row numbers denote an [inline edit](../steps/19-strokes.md). The last source range then identifies the terminator of the preceding statement. A `connector` is unfaded where its state is [settled](../steps/delivery-proof.md). Every other `connector` and each `scope` has opacity 0.32 and no data-rv-state. A connector's `Between` names the column and witness operation, or `Departure` identifies an outer binding as the function returns. Its dates bound the stroke. Neither fact offers an edit. A scope hover names the binding and the row of the semicolon after which it comes into scope. Its dates are the bounds of the `let` statement. An arrow's subject is its source, data-rv-to and data-rv-to-label describe its destination. data-rv-event is init_ref_param, move, copy, borrow or end_borrow. Borrow and end_borrow have dashed shafts. Their width is 4 for mutable loans including reservations and 2 for immutable loans. An end arrow carries no value. A construction sign has a hit rectangle, a diamond and its number. Its label is ◇ followed by the number. A shaft and a transformed arrowhead give the direction. Transparent hit paths are not extra transfers. A function sign has a hit rectangle centered on its track and a text ƒ six units below it. Events on a single row can use more than one track.

A [result passed directly on](../steps/19-arrows.md) can have a call event at both ends of an arrow. The source is the supplying call and the destination is the call with that argument. Match their keys even when the names coincide. Each sign names one call. Two arrows may meet at a sign and several signs may have the same key. The result sentence and both source links belong to the arrow. An unused result without a drop can have its own sign with no arrow.

For [an explicit String::as_str](../steps/38-views.md) the input arrow
has event `copy` on a saved shared reference or `borrow` on a named
owner. An assignment of the result has event `copy` from this call.
Its pieces identify the callee, destination and sole argument.
The `slice` event delivers a slice through an existing shared
reference to a String.

For [a call of trim](../steps/52-trim.md) on a named String, the
`borrow` arrow describes the conversion to a string slice. A call
on a shared str uses a copy. When the returned reference goes
straight to len, the copy arrow between the two ƒ signs links
trim, len and the receiver. Its row is the end of trim. The
`end_borrow` arrow identifies len as the last call using this
borrow if there is no later holder. For a forwarded reference
that becomes a string slice, the event on the arrow is `slice`.
See [returned references between calls](../steps/79-joined.md).

For [an address of a field](../steps/50-field-slices.md), the
arrow from self to the caller has event `borrow`. Its two pieces
are the receiver and the field name or tuple index. When the
address is converted to a string slice, the same arrow explains
the conversion. The read of the field is then in `shared.slices`.

For a [method in the program](../steps/39-methods.md) the receiver
is argument zero. A dot call links the method name and a path call
links the qualified name. A result may require other arguments
without requiring the receiver.

For a discarded reference the ƒ on the last input arrow carries
the result description. If there is no input arrow, look on the
first separate end arrow from this call. The fact is Function
with the call's identity. Its position dates the arrow. If neither
arrow exists, the result has a separate ƒ with an Event fact at
the return. In all cases the pieces identify the callee and each
required argument. See [unused results](../steps/37-unused.md).

## Branch marks

[Repeated names](../steps/59-names.md) keep one column for each
declaration. The subscript counts declaration tokens in source
order, including the arms that a particular visit misses. The
first link on an answer belongs to its own declaration. If the
spelling selects another declaration, the next link belongs to
that declaration. The state is `hidden` when only the spelling
blocks a read. Missing or unusable on any arrival still gives
`full_privilege_uninit`.

On a branching page, `data-rv-ways` on a mark below the headings
is a nonzero hexadecimal mask. Bit zero belongs to the first complete
key. `data-rv-choice` is the byte offset of the test. A `fork` has
a circle at each end and a `leg` has the two slants of one alternative,
except on a new result or a tested temporary as described below. A `rail`
continues a leg without offering an edit. Both link the arm's source
anchor with `data-rv-line` and `data-rv-line-end`. A slope can meet a
ring several rows below its anchor. The leg hover has a
`Way([test offset, arm])` fact. `data-rv-control` identifies a fork
without a variable. A `line` still gives one actual insertion interval,
even inside an arm. Its mask selects visits to the break.

On a named `leg` the groups painting its slants have opacity
0.32 and no access label. A `rail` has the same ink and label
rule as a connector, with the [additional requirement](../steps/35-with-16.md)
of pale ink beside the other arm's code. Where a `scope` is due
its hover explains the declaration. It carries the visit mask
of the corresponding stroke. Rings, bare control paths and
thin grey result paths keep their ordinary ink.

A [branching occurrence](../steps/115-occurrences.md) has an
`At([start,end,op])` fact. The first two fields give the **entire**
first link of this item in normalized UTF-8 bytes, end exclusive.
Read its piece number from the item even when another sentence
comes first. The last field is the `op` of the local event. Each bit
in the support resolves the triple in its own visit. For instance,
if `r.len()` starts at byte 40, a copy of `r` has `At([40,41,"Read"])`
and a selected argument supplied by the call has
`At([40,47,"Save"])`. Calculations use the same rule. This replaces
both the numeric `At` and the `Calculated` pair through step 114.

`Prior(offset)` identifies the destruction before a replacement.
`Function` and the call subject key use
the start byte of the path. `Gap` uses the first physical row for
insertion and the slot. These keys locate obligations in each selected
entry. `data-rv-drop-ways` gives the subset with at least one
destruction, in place of one event id. A private tag test inside a
drop can owe different lists on the same written way. The nonempty
subset that can also owe an empty list has `data-rv-drop-mixed`.
Subtract this subset to get the ways with a certain destruction.
`data-rv-drop` is `true` if these exhaust the visits to the dot and
`may` otherwise. A ring on a selected way requires certainty on
every selected way. None of these attributes occurs on a dot with
no destruction.

[Pointers in arms](../steps/70-pointers.md) use `StoreAt(offset)`
for an indirect store or a separate receipt from a column.
The offset selects the target token. This separates the store from
the copy in `*p += 1` or `n = *r`, and a delayed receipt from the
earlier move or borrow, even when both dots link to the source. A single transfer can still carry
both ends under the supplier’s key. `StorageAt([slot,length])` on
an intermediate pointer’s close accounts for a run of restrictions
ending with that slot. `Storage.last` is the last requirement for
the object. It is an operation number or `{"turn":i}` for an entrance.
`shared.carried` indexes the last dispatch with a possible later
use of each named receipt of a local loan. A test itself can use
the pointer. Only uses after that test count here. A `Mention`
with a `former` receipt needs the lifetime after a move without
reading the moved value.

For [alternative suppliers](../steps/67-carriers.md) distinguish
three sets of visits. A `line` speaks for all visits to that break.
The mask on a release dot identifies exactly the visits paying
at that point. A return arrow and its sender can have a smaller
mask, restricted to visits with an actual transfer. The column
continues even on arrivals
absent from that mask. Each stroke still carries all the visits
to that part of the column. A `StorageOn([slot,count,mask])`
on a common closing dot groups the stated consequence on the
indicated visits. Count the total incidences of storage ends on
those visits. The uniform `StorageAt` counts on one visit.

At the [end of a pointer's storage](../steps/68-kept.md),
`shared.at_retirement` maps a local `Retire` event to public issues
and their active users. Include the reborrows ending there and the
original loan of the object behind the last receipt if still required.
A temporary awaiting installation can leave an empty list.
Omit empty issue maps.

For a common close let `V` be the visits paying for ends and `W`
the visits with a continuing need for the selected object.
A `StorageAt` item has both sets equal to the domain of the dot.
With `StorageOn` the sets are equal to its mask. When the need
extends to other visits, `StorageAcross([slot,count,V,W])` charges
the total number of ends on `V` and speaks for `W`.
A `StorageFor([slot,mask])` item gives additional users on precisely
that proper subset of `W`. It pays no end. The common explanation
includes the users supported throughout `W`. As in `StorageOn`,
masks within facts are JSON integers. The attributes of a mark
use hexadecimal.

The checked history distinguishes `Named` from `Lifetime`.
The latter can keep an issue via a type constraint without
receiving its address. A missing receipt in `Lifetime` means
the name has yet to be installed. An `argument` identifies a
saved operand and its call. An `interference` on a gap answer
identifies an objection to the *added* use. Interpret the issue
and any conflict in `visit`, counting from zero in the same order
as the bits. The witness can be outside the mask on the line.
A null conflict means the extended loan would conflict with
the proposed use itself.

With [reassignment](../steps/68-receipts.md), key a supply by
the visit and the receipt of the destination. Each reference
in `shared.references` has its own `lost`, even when the
action causing the loss also supplies the next receipt.
`Replaced` on a loan end gives the base pointer and the last
requirement for the object. The restriction on the old pointer
ends at `after`, possibly earlier. `Parameter` as a keeper
indicates the lifetime of the named input. `shared.caller_bound`
lists the mutable references tied to such a lifetime. An
affirmative assignment answer there makes no offer in words.
The proof's `flows` and `reborrows` list paths for a given
destination in definition order.

For a joined loss follow `items[i].pieces` in order, including
repeated indices. After the binding and any hiding declaration
comes a triple per distinct first conflict, with the declaration
of the base, issuing site and conflicting occurrence. A single
verb can account for more than one triple. There can be further
links to present restrictions or prior moves. For an interference
there is just one such triple or, at a self-conflict, a pair.
The links to alternative addresses follow it. Names in
[alternatives](../steps/68-sentences.md) follow declaration
order. A plural subject with one date still needs every
individual conflict triple. On a reservation read the
earlier readers independently of the arrow's mask. Names
joined with “and” under one qualification require the
same contributing visits.

For a branching body use the start byte of the constructor head
in `d{owner}-{offset}`, `ResultType(offset)` and `Element([offset,index])`.
The head of a tuple is its opening parenthesis inside any grouping.
Each retained diamond has one number in source order over the union
of visits, before an author excerpt. Follow its first item's fact
for the transfer or contribution and the additional `ResultType`
on delivery for the completed type. Both have the sign's visit mask.
A fresh binding can receive several contributions directly. The
last can be on the same dot as the whole receipt. Follow the first
item for the arrow in this case and the last for installation.

In a [match](../steps/22-match.md), each arm has a `Case` label.
Its `pattern` is the original site, including a wildcard if present.
Its `selector` is `Bits` (hexadecimal string at the operand width,
without leading zeroes), `Variant` (zero-based declaration index)
or `Rest`. The corresponding `Way` links the pattern. Its spoken
arm number counts from one in **source** order. A `Discriminant`
read leaves the named receipt in place. Imaginary edges are absent
from the ordinary block lists.

For a [result choice](../steps/23-results.md), `arm_value` on a
write or return gives the supplying expression in the selected arm.
The entry is omitted on other events. A column initialized on the
legs has only the lower circle in its `fork`, with only the lower
slant in each `leg`. Its first dot starts the stroke on that way.
Its join can be the only ring of the choice. Follow [the lower
slopes](../steps/34-joins.md) to recover all arms. Use a bare
fork with both rings when no variable or result supplies this
join, and between two such forks on a nested leg.

For [`if let`](../steps/24-if-let.md), the first label is `Let`.
Its `pattern` and `selector` have the same meanings as on `Case`.
The first leg links that pattern. The second label is `Else` or
`Skip`. In both a match and a refutable let the test site belongs
to the subject, so on `if let` it follows the pattern.

For [direct arguments](../steps/25-calls.md) in a branching
function, `DirectAt(offset)` identifies a borrow and its return
together. A separate return with uniform links and the same
support at both ends gets `ReleaseAt(offset, anchor)`. Use
the start byte of the borrowing occurrence for both. The second
offset is the start of the end anchor. The proof under each
`via` lists just the loans issued on that visit, with the compiler's
indices for the whole body. Two visits can agree on an occurrence
and have different local event or end numbers.

In [one reference before a choice](../steps/26-ends.md), the
same issue can end at different marks. The second offset of
`ReleaseAt` distinguishes them. In `shared.ends` on one visit,
either `after` and `by` give a last operation, or `turn` indexes
the selected entrance in `turns`. Its `departed` array gives the
names, issuing receipts and still reachable uses before dispatch
that the selected arm no longer needs. In this case the first
link at the arrow is the arm token, followed by the issue, holder
and uses on other visits. The loan evidence records the precise
pair of MIR locations for either kind of transition.

With [several names](../steps/27-suppliers.md) for one address,
`departed` lists every demanding name in declaration order.
On one visit an end with all the named addresses has one arrow
from the first such name, with the full list linked. With a
lifetime alone among those demands, read the list on the owner
dot. Distinct issues can end at the same entrance. Distinguish
their first offsets on that visit. The links on a break
give the last end of the current borrows on each visit. Several
visits can supply different links even on the same line.
A description of a borrowed owner also links each contributing
copy and its original borrow. A last use or departing name inside
a choice has “In this branch” or “In this arm” when another
alternative uses the name on a later line.
A first conflict can be an immediate mutable borrow or activation
of a reserved one. The [check](../steps/29-conflicts.md) keeps
them distinct. A [joined description](../steps/29-reading.md)
uses one verb for both and retains all their source links. A
[call starting on an earlier row](../steps/36-with-19.md)
is named with the date when its arguments are ready.
Within one entrance, read `shared.ends` in issue order.
`proof.Ok` keeps the actual transitions in `loans.ends` in
analysis walk order. Use the issue to match them. A single
entrance can collect transitions from two edges of a pattern
candidate in the opposite order.

For [alternative ends](../steps/68-releases.md), use
`ReleaseOn([offset,anchor,first])` when links differ by visit
or only some payments have an arrow. The first two bytes
identify the issue and end anchor **on the first visit paying
on the owner dot**. The third number is the lowest bit of
that dot's mask as an integer. This key also identifies the
corresponding arrow and sending dot even if their masks omit
that bit. For each marked element read its item's `pieces` in
increasing bit order of its own `data-rv-ways`, one list per
bit. The first index of the first list starts each list.
Every list begins with the anchor and that visit's issue.
Keep repeated indices even for identical lists. For example
two visits to the same call can have `[1,2,3,1,4,3]` with the
call at 1, the two issues at 2 and 4 and the argument at 3.
Recover a return to a name by its arrow destination. A call
sign at this height has precisely the mask of the arrow.

When the last use is an [inspection, write or dereference](../steps/69-joined.md),
the name can be on an earlier row. The payment keeps the anchor and issue first. If the last
token of the operand is on a later row, it follows them
unless already linked. For a multiline token use its last row.
A promise of the next assignment keeps its target last, preceded
by its own operand's ending if that is on a different row.
A stroke or answer citing this use keeps both the name and
the ending when they are on different rows.

In the [two fresh suppliers](../steps/28-fresh.md) example with
distinct owners the final call has one common `stem` with an open ring.
Its `OneEnd` lists the call offset and both issuing offsets in
arm order. Read it with two `end_borrow` arrows. The higher tip
has the first leg's support and the lower one has the second's.
Each tip carries `ReleaseAt` for its own issuing offset and the
common call. Two arms borrowing the same name here have one
ordinary return with both issues and no stem.
On a common gap, links to both issues distinguish the
incoming addresses. In the instruction proof `loans.joint`
lists all indices reaching each common carrier’s region. On
one visit only the selected issue is in `loans.issues`.

For [assignment from a choice](../steps/29-stored.md), a
`Save` records the terminal `arm_value`, the extent `choice`
of the expression, and the input in this visit. The `Write`
takes this event index as input. A grey stroke with
`data-rv-state="result"` connects the incoming dot through
the join to the assignment. An empty named column can carry
that stroke. Its subject key stays that of the name. This
stroke offers no insertion. When the name can already have a
value, a separate `header` with a `ResultColumn` fact identifies the result
column. The outgoing arrow and its two dots have the support
of the assignment. Only the named dot can bear a triangle
and `data-rv-drop-ways` for a replacement. To find the source
links follow the incoming transfer to the `if` or `match`
keyword and the installation from the left token back to the
same keyword.

For [a choice of argument](../steps/30-arguments.md), the
`Save` is consumed at one index in `Call.args`. The arrow from
a named supplier points directly at the function sign. Both
have the evidence and support of that transfer. A forwarded
whole result still has its sign on the supplying call. For a
literal, calculation or scalar call a separate ƒ with `At`
evidence starts at the selected expression and links the
receiving call. Its subject identifies the latter. Several
such signs can share a subject and a row, even on one visit.

For [a temporary subject](../steps/32-tested.md) a `TestColumn`
fact names the start of the choice. Read `At` at the call path
for its delivery and `TestEnd` for the destruction. The latter
carries the start of that path and an optional zero-based arm.
In an `if let` there is an upper ring only. Each `leg` consists
of the upper slant. Each end names its own arm, even for a skip.
In a `match` there is no fork in this column. The common end
has `null` in the arm field. Each `Drop` in a visit has a `Test`
cause with the turn index and the complete region for the
payment. Its operand is the turn's input, also the result of
the particular supplying call.

A [single wildcard on a place](../steps/33-mentions.md) has a
`Mention` event with `source`, `pattern` and an optional `receipt`.
The receipt can be `null`. It is not an input operand. The
corresponding dot links the name and the underscore. It uses
`Event` on a straight history and `At` for a family. No `Turn`,
`Way` or test read is owed for this match.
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

On a reservation with earlier readers, both the dot and the arrow
link the place and the call, the last use of each earlier name in
argument evaluation, each corresponding loan end and the supplying
writes back to the original address. Read the item's piece indices
in order. A site can serve several readers and occurs only once in
the item. The dot can also carry an earlier item with links of its
own. A transfer through a block can have a sending dot and a later
receiving dot. Follow the links to the supplier, binding and closing
brace on both dots.

The [drawing key](../../rustviz-lib/src/key/key.html) uses crops of these same groups.
A dashed arrow includes the dot on the borrowed column. The two
outgoing samples reflect the whole crop to keep this dot on the left.
See [what the signs promise](../steps/19-key.md) and
[which ways count](../steps/40-key.md). The [two fork
samples](../steps/52-forks.md) each take both legs and their
verticals from one choice. The first includes a move of a named
value. The second has no heading or dot. The ring sample
shows a variable with its incoming line. A thin grey stroke comes
with its receipt dot. A dashed stem and both its tips share
the entry for a returning arrow. On each visit read just one tip
and its dot. On a hollow triangle at least one possibility owes a
destruction and at least one owes none. These samples keep the visible geometry and
paint without mark identities, hit paths or links.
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
