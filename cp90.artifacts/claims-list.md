# The claims behind the 28 sentences (for the check's reader)

Data as before: `{"when": "In the Some arm", "claim": {"Moves": {…}}}`. `May` wraps a claim. Everything else that `account/claim.rs` had is gone. Enum: `Claim` in `rustviz-plugin/src/account/claim.rs`.

| # | Claims |
|---|---|
| 1 | `Holds`, `IsReference`, `IsBorrowing`, `HoldsBorrowing`, `ComesFromOneOf`, `Is`, `ThisIs`, `LoopItems`, `KeepsBorrowed`, `ClosureBorrows` |
| 2 | `CanChange`, `NotMut`, `OnlyReads` |
| 3 | `Borrowed`, `Restricted`, `Reserved`, `StaysBorrowed` ("a is still borrowed by second"), `NotBorrowedAfter` |
| 4 | `MovedOut` (new field `until_new`; it says "so you can't use s" itself), `CantUse`, `MayLack`, `PartsMovedOut`, `StillUsable`, `TemporaryPart` |
| 5 | `Barred`, `DeadCodeCounts` |
| 6 | `NoValue`, `NotInScope`, `GuardReads` |
| 7 | `OtherPathBeside` |
| 8 | `GetsNew {what, noun}`, `GetsResult {what, noun, of}` (from a call), `Gets {what, noun, from}` (from a variable), `HoldsClosure` |
| 9 | `Passed` |
| 10 | `Moves`; new targets: `New(noun)` ("into the new Option"), `Out`. `ResultMovesInto {noun, of, to}`: a value without a name ("The String from to_string moves into push."); `to` can be "what the caller gets" |
| 11 | `CopiedTo`, `CopiedToCaller`, `CopiedIntoNew`, `CopiedIntoClosure` |
| 12 | `CantUseAfter` |
| 13 | `BorrowMade` with `then` = `OnlyHere`, `ResultKeeps`, `ResultOver`, `WhenReady` |
| 14 | `BorrowMade` with `Made`, `Lasts`, `Keeps`, `For` (also "something else", "the match"), `ForLoop`, `Into`; `LoopKeeps`, `CanKeep`, `IfMatches`, `ArmGets`, `BorrowLasts`, `MayComeFrom` |
| 15 | `ItBorrows`, `StillBorrows` |
| 16 | `ResultBorrows` (the only one), `GoesOnInCaller` |
| 17 | `BorrowEnds`, `MayEnd`, `Happens`, `AllEnd` |
| 18 | `PointsTo`, `SameReference` |
| 19 | `Reads` |
| 20 | `Changes`, `ChangesThrough`, `ChangesBehind`, `ChangesInside` |
| 21 | `OutOfScope {what}` (no `drops` any more) |
| 22 | `ItsDropped {noun}`, `DroppedIfThere`, `LeftDropped`, `LeftDroppedIfAny`, `TemporaryDropped`, `TemporaryLeft`: about the `what` of the `OutOfScope` before them |
| 23 | `Old`: `Dropped`, `Then`, `IfAny`, `Rest`, `MovedOut {line}` |
| 24 | `ItMovedOut`, `PartMovedBefore` |
| 25 | `GetsAsPart`, `PartMoves`, `PartDropped` |
| 26 | `CallerGetsThis`, `ResultIsTemporary` |
| 27 | `PathsPart {what}` |
| 28 | `Static`, `NeverRuns`, `WayNeverRuns`, `PathEnds` |

- **Words in front** (`when`): made only in `ways.rs`. New: `On L13` (the mark lies on another line than what happened; ask of L13), also with a condition behind it: `On L9, when c is true`.
- `scripts/truth/claims.py` of this commit reads all of this already, on the older base: `one()` and `read()` can be taken over.
- Variables' names at the head of a line have their own claims (`Assigning`, `LetMoves`, `StaysIn`, `MustBeMut`, `IsntMut`, `OnlyHoldsMut`): unchanged.
