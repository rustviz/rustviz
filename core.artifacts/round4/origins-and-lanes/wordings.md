# Wording use before SVG layout

Each occurrence is a sentence on a projected mark, including separate ends of an arrow. The projection covers 4,529 test programs. A merged SVG glyph can combine several such marks.

| Kind | Form | Occurrences | Approved template |
|---:|---|---:|---|
| 1 | Own | 58,888 | `{x} owns a {T}.` |
| 1 | Hold | 51,013 | `{x} holds a {T}.` |
| 1 | Reference | 4,385 | `{r} is an immutable\|mutable reference to {place}.` |
| 1 | Carry | 4,699 | `{x} holds a {T} that borrows {s}.` |
| 2 | Empty | 825 | `{x} has no value yet.` |
| 2 | MaybeEmpty | 325 | `{x} may have no value yet.` |
| 3 | Moved | 10,396 | `{s} moved on L{n}, so you can't use {s}.` |
| 3 | MaybeMoved | 2,542 | `{s} may have moved on L{n}, so you can't use {s}.` |
| 3 | MovedUntil | 267 | `{s} moved on L{n}, so you can't use {s} until it gets a new value.` |
| 3 | MaybeMovedUntil | 241 | `{s} may have moved on L{n}, so you can't use {s} until it gets a new value.` |
| 4 | Part | 2,491 | `{s.part} moved on L{n}, so you can't use {s} as a whole.` |
| 4 | MaybePart | 1,757 | `{s.part} may have moved on L{n}, so you can't use {s} as a whole.` |
| 5 | ExclusiveUntil | 3,103 | `{s} is borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | SharedUntil | 5,272 | `{s} is borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | MaybeExclusiveUntil | 399 | `{s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | MaybeSharedUntil | 716 | `{s} may be borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | Exclusive | 889 | `{s} is borrowed mutably by {r}. You can't use {s} here.` |
| 5 | Shared | 2,926 | `{s} is borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 5 | MaybeExclusive | 113 | `{s} may be borrowed mutably by {r}. You can't use {s} here.` |
| 5 | MaybeShared | 209 | `{s} may be borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 6 | Other | 11,602 | `The code beside this belongs to another path.` |
| 7 | Gets | 35,715 | `{x} gets a {T}.` |
| 7 | MayGets | 368 | `{x} may get a {T}.` |
| 7 | Caller | 4,446 | `The caller gets a {T}.` |
| 7 | MayCaller | 151 | `The caller may get a {T}.` |
| 7 | Temporary | 0 | `The result of {f} is a temporary {T}.` |
| 7 | Passed | 16,854 | `The caller passes a {T} as {x}.` |
| 8 | Move | 4,735 | `{x} moves to {y}.` |
| 8 | MayMove | 2,156 | `{x} may move to {y}.` |
| 8 | MoveInto | 6,820 | `{x} moves into {f}.` |
| 8 | MayMoveInto | 523 | `{x} may move into {f}.` |
| 9 | Copy | 2,201 | `{x} is copied to {y}.` |
| 9 | MayCopy | 1,147 | `{x} may be copied to {y}.` |
| 9 | CopyInto | 3,025 | `{x} is copied into {f}.` |
| 9 | MayCopyInto | 256 | `{x} may be copied into {f}.` |
| 10 | Read | 6,177 | `This line reads {x}.` |
| 10 | MayRead | 417 | `This line may read {x}.` |
| 11 | Change | 1,360 | `This line assigns to {x}.` |
| 11 | MayChange | 53 | `This line may assign to {x}.` |
| 11 | Through | 146 | `This line assigns to {x} through {r}.` |
| 11 | MayThrough | 2 | `This line may assign to {x} through {r}.` |
| 12 | Lend | 11,707 | `{r} borrows {s} immutably\|mutably.` |
| 12 | MayLend | 1,114 | `{r} may borrow {s} immutably\|mutably.` |
| 12 | LendUntil | 24,625 | `{f} borrows {s} immutably\|mutably until it returns.` |
| 12 | MayLendUntil | 900 | `{f} may borrow {s} immutably\|mutably until it returns.` |
| 12 | Relend | 3,973 | `{r} reborrows {place} immutably\|mutably.` |
| 12 | MayRelend | 313 | `{r} may reborrow {place} immutably\|mutably.` |
| 12 | RelendUntil | 6,413 | `{f} reborrows {place} immutably\|mutably until it returns.` |
| 12 | MayRelendUntil | 436 | `{f} may reborrow {place} immutably\|mutably until it returns.` |
| 13 | Last | 14,318 | `{r} isn't used after this, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | Unused | 1,159 | `{r} isn't used on this branch, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | End | 2,819 | `The immutable\|mutable borrow of {s} ends here.` |
| 13 | MayEnd | 2,884 | `The immutable\|mutable borrow of {s} may end here.` |
| 14 | Scope | 26,603 | `{x} goes out of scope.` |
| 14 | MayScope | 847 | `{x} may go out of scope here.` |
| 15 | Drop | 10,365 | `Its {T} is dropped here.` |
| 15 | MayDrop | 370 | `If it does, its {T} is dropped.` |
| 15 | IfPresent | 1,518 | `If it still has its value, that is dropped here.` |
| 15 | NoDrop | 3,690 | `Its value moved on L{n}, so nothing is dropped here.` |
| 15 | Old | 442 | `The old value of {x} is dropped here.` |
| 15 | MayOld | 52 | `If it does, the old value of {x} is dropped.` |
| 15 | IfOld | 248 | `If {x} still has its old value, that is dropped here.` |
| 16 | NotMut | 25,292 | `{x} isn't mut, so you can't reassign it or borrow it mutably.` |
| 16 | AlreadyAssigned | 0 | `{x} isn't mut and may already have its value, so you can't assign to it.` |
| 16 | ImmutableReference | 5,553 | `{r} is an immutable reference, so you can only read {place}.` |
| 16 | BehindReference | 2,538 | `{place} can't be moved out through {r}.` |
| 16 | Index | 179 | `{v}[{i}] can't be moved out of {v}.` |
| 16 | HasDrop | 225 | `{T} has its own Drop, so its parts can't be moved out.` |
| 17 | Reserve | 66 | `{f} borrows {v} mutably. Until its arguments are done, {v} can still be read.` |
| 18 | Guard | 266 | `Until the guard is done, {x} can't be reassigned or borrowed mutably.` |
| 19 | Raw | 96 | `{p} gets a raw pointer to {n}. {n} isn't borrowed by it.` |
| 20 | Signature | 0 | `The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used.` |
| 21 | UntilDrop | 176 | `{s} stays borrowed until {g} is dropped on L{n}.` |
| 22 | Lifetime | 0 | `The type of {x} asks for a borrow that lasts for all of {'a}.` |
| 23 | MoveType | 16,933 | `{T} isn't Copy, so assigning or passing {x} moves it.` |
| 23 | CopyType | 14,137 | `{T} is Copy, so assigning or passing {x} copies it.` |
| 23 | PassMut | 2,790 | `{x} is a mutable reference, so passing it on moves or reborrows it.` |
