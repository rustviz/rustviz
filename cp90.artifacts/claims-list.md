# The claims behind the sentences (for the check's reader)

Data: `{"when": "On each pass", "claim": {"GetsNew": {…}}}`. Enum: `Claim` in `rustviz-plugin/src/account/claim.rs`. Since 23.12. an option that occurs in at most 5 of 100 programs is out of the type; the maker says the plainer sentence. On the 100 programs: 95 forms (before: 217). What the maintainer approved word for word stays, however rare.

| # | Claims |
|---|---|
| 1 | `Holds {what, owns, noun}`, `IsReference {what, noun, to, into}` (to one place), `IsBorrowing {what, noun, borrows: [..]}`, `Is {what, noun}` (also "this temporary value" and "static"), `LoopItems` |
| 2 | `CanChange {through}`, `NotMut {what}` (never of what holds a `&mut` or a cell), `OnlyReads {because}` |
| 3 | `Borrowed {what, how, by: [..]}` (`by` empty: who has it differs from way to way, or a closure has it), `Restricted {what, line, limits}` (`line` null: "here"), `NotBorrowedAfter {of}` |
| 4 | `MovedOut {what: [..], lines, may, whole}`: "s moved on L5, so you can't use s.", "s may have moved on L5, ..."; with `whole`: "s.name moved on L5, so you can't use s as a whole." |
| 6 | `NotInScope {what, line}`. `Restricted` with `NoUse` and no `Borrowed` beside it: lent mutably on one of the ways here, no value yet, or rustc counts it as gone in code that never runs |
| 5 | `Barred {what, how, lender, does, line}` |
| 7 | `OtherPathBeside` |
| 8 | `GetsNew {what, noun}`, `GetsResult {what, noun, of}`, `Gets {what, noun, from}` |
| 9 | `Passed {caller, moves, noun, to}` |
| 10 | `Moves {what, to}`: `Place`, `Into` (a call, "the closure", "the match"), `New {noun}`; `ResultMovesInto {noun, of, to}` |
| 11 | `CopiedTo {what, to, into}` (also "the caller", "the closure"), `CopiedIntoNew {what, noun}` |
| 12 | `CantUseAfter {what, whole}`: also where only one way over the line moves it |
| 13, 14 | `BorrowMade {by, what, how, then}`: `by` = `Call`, `ThisLine`, `ForLoop`, `Holder`; `then` = `Made`, `OnlyHere`, `ResultKeeps`, `ResultOver`, `For [..]` (also "the for loop", "the match"). `ArmGets {who, what, line}` |
| 15 | `ItBorrows {what: [..], who}`: only lenders it surely borrows |
| 16 | `ResultBorrows {what, how, root}`: only of functions |
| 17 | `BorrowEnds {last, how, of}` (`last`: who had it and isn't used after this), `MayEnd {how, of}` |
| 18 | `SameReference {who, noun, like}` |
| 19 | `Reads {what}` |
| 20 | `Changes {what}` (also "the u32 behind r", "the value inside c"), `ChangesThrough {what, through}` |
| 21 | `OutOfScope {what}`: only where something is dropped, or may be |
| 22 | `ItsDropped {noun}`: all of it, on every way that comes there; `DroppedIfThere` (hollow triangle); `TemporaryDropped {noun}` |
| 23 | `OldDropped` |
| 24 | `ItMovedOut {lines}` |
| 25 | `GetsAsPart`, `PartMoves`, `PartDropped` (each `{what, whole}`) |
| 26 | `CallerGetsThis {caller, noun}`, `ResultIsTemporary {of, noun}` |
| 27 | `PathsPart {what}` |
| Names | `Assigning`, `LetMoves`, `StaysIn`, `MustBeMut`, `IsntMut`, `OnlyHoldsMut` |

- **Words in front** (`when`), made only in `ways.rs`, stand only before a value's arrival (`GetsNew`, `ItBorrows`, `CallerGetsThis`), the end of a scope (`OutOfScope`, `ItsDropped`) and, for a loop's last pass, `BorrowEnds`, `NotBorrowedAfter`, `TemporaryDropped`. `make.rs::on_a_way` says what the others become.
- A loop over a value: "for the for loop" says for whom, not until when.
- `scripts/truth/claims.py::fuller` turns a short claim into the one the judge knew before.
