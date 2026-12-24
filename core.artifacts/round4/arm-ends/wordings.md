# Wording use before SVG layout

Each occurrence is a sentence on a projected mark, including separate ends of an arrow. The projection covers 4,542 test programs. A merged SVG glyph can combine several such marks.

| Kind | Form | Occurrences | Approved template |
|---:|---|---:|---|
| 1 | Own | 58,303 | `{x} owns a {T}.` |
| 1 | Hold | 51,176 | `{x} holds a {T}.` |
| 1 | Reference | 4,553 | `{r} is an immutable\|mutable reference to {place}.` |
| 1 | Carry | 4,700 | `{x} holds a {T} that borrows {s}.` |
| 2 | Empty | 829 | `{x} has no value yet.` |
| 2 | MaybeEmpty | 323 | `{x} may have no value yet.` |
| 3 | Moved | 10,393 | `{s} moved on L{n}, so you can't use {s}.` |
| 3 | MaybeMoved | 2,430 | `{s} may have moved on L{n}, so you can't use {s}.` |
| 3 | MovedUntil | 268 | `{s} moved on L{n}, so you can't use {s} until it gets a new value.` |
| 3 | MaybeMovedUntil | 242 | `{s} may have moved on L{n}, so you can't use {s} until it gets a new value.` |
| 4 | Part | 2,487 | `{s.part} moved on L{n}, so you can't use {s} as a whole.` |
| 4 | MaybePart | 1,668 | `{s.part} may have moved on L{n}, so you can't use {s} as a whole.` |
| 5 | ExclusiveUntil | 3,196 | `{s} is borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | SharedUntil | 5,471 | `{s} is borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | MaybeExclusiveUntil | 380 | `{s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | MaybeSharedUntil | 703 | `{s} may be borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | Exclusive | 834 | `{s} is borrowed mutably by {r}. You can't use {s} here.` |
| 5 | Shared | 2,810 | `{s} is borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 5 | MaybeExclusive | 111 | `{s} may be borrowed mutably by {r}. You can't use {s} here.` |
| 5 | MaybeShared | 175 | `{s} may be borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 6 | Other | 11,747 | `The code beside this belongs to another path.` |
| 7 | Gets | 35,669 | `{x} gets a {T}.` |
| 7 | MayGets | 379 | `{x} may get a {T}.` |
| 7 | Caller | 4,452 | `The caller gets a {T}.` |
| 7 | MayCaller | 148 | `The caller may get a {T}.` |
| 7 | Temporary | 0 | `The result of {f} is a temporary {T}.` |
| 7 | Passed | 16,908 | `The caller passes a {T} as {x}.` |
| 8 | Move | 4,743 | `{x} moves to {y}.` |
| 8 | MayMove | 2,154 | `{x} may move to {y}.` |
| 8 | MoveInto | 6,834 | `{x} moves into {f}.` |
| 8 | MayMoveInto | 528 | `{x} may move into {f}.` |
| 9 | Copy | 2,227 | `{x} is copied to {y}.` |
| 9 | MayCopy | 1,137 | `{x} may be copied to {y}.` |
| 9 | CopyInto | 3,037 | `{x} is copied into {f}.` |
| 9 | MayCopyInto | 256 | `{x} may be copied into {f}.` |
| 10 | Read | 6,194 | `This line reads {x}.` |
| 10 | MayRead | 417 | `This line may read {x}.` |
| 11 | Change | 1,354 | `This line assigns to {x}.` |
| 11 | MayChange | 53 | `This line may assign to {x}.` |
| 11 | Through | 154 | `This line assigns to {x} through {r}.` |
| 11 | MayThrough | 2 | `This line may assign to {x} through {r}.` |
| 12 | Lend | 11,813 | `{r} borrows {s} immutably\|mutably.` |
| 12 | MayLend | 1,138 | `{r} may borrow {s} immutably\|mutably.` |
| 12 | LendUntil | 24,647 | `{f} borrows {s} immutably\|mutably until it returns.` |
| 12 | MayLendUntil | 904 | `{f} may borrow {s} immutably\|mutably until it returns.` |
| 12 | Relend | 3,944 | `{r} reborrows {place} immutably\|mutably.` |
| 12 | MayRelend | 307 | `{r} may reborrow {place} immutably\|mutably.` |
| 12 | RelendUntil | 6,408 | `{f} reborrows {place} immutably\|mutably until it returns.` |
| 12 | MayRelendUntil | 436 | `{f} may reborrow {place} immutably\|mutably until it returns.` |
| 13 | Last | 14,511 | `{r} isn't used after this, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | Unused | 1,186 | `{r} isn't used on this branch, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | End | 3,004 | `The immutable\|mutable borrow of {s} ends here.` |
| 13 | MayEnd | 2,536 | `The immutable\|mutable borrow of {s} may end here.` |
| 14 | Scope | 26,167 | `{x} goes out of scope.` |
| 14 | MayScope | 742 | `{x} may go out of scope here.` |
| 15 | Drop | 10,374 | `Its {T} is dropped here.` |
| 15 | MayDrop | 296 | `If it does, its {T} is dropped.` |
| 15 | IfPresent | 1,520 | `If it still has its value, that is dropped here.` |
| 15 | NoDrop | 4,027 | `Its value moved on L{n}, so nothing is dropped here.` |
| 15 | Old | 435 | `The old value of {x} is dropped here.` |
| 15 | MayOld | 52 | `If it does, the old value of {x} is dropped.` |
| 15 | IfOld | 255 | `If {x} still has its old value, that is dropped here.` |
| 16 | NotMut | 25,337 | `{x} isn't mut, so you can't reassign it or borrow it mutably.` |
| 16 | AlreadyAssigned | 0 | `{x} isn't mut and may already have its value, so you can't assign to it.` |
| 16 | ImmutableReference | 5,526 | `{r} is an immutable reference, so you can only read {place}.` |
| 16 | BehindReference | 2,535 | `{place} can't be moved out through {r}.` |
| 16 | Index | 180 | `{v}[{i}] can't be moved out of {v}.` |
| 16 | HasDrop | 214 | `{T} has its own Drop, so its parts can't be moved out.` |
| 17 | Reserve | 66 | `{f} borrows {v} mutably. Until its arguments are done, {v} can still be read.` |
| 18 | Guard | 267 | `Until the guard is done, {x} can't be reassigned or borrowed mutably.` |
| 19 | Raw | 96 | `{p} gets a raw pointer to {n}. {n} isn't borrowed by it.` |
| 20 | Signature | 0 | `The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used.` |
| 21 | UntilDrop | 178 | `{s} stays borrowed until {g} is dropped on L{n}.` |
| 22 | Lifetime | 0 | `The type of {x} asks for a borrow that lasts for all of {'a}.` |
| 23 | MoveType | 16,817 | `{T} isn't Copy, so assigning or passing {x} moves it.` |
| 23 | CopyType | 14,167 | `{T} is Copy, so assigning or passing {x} copies it.` |
| 23 | PassMut | 2,796 | `{x} is a mutable reference, so passing it on moves or reborrows it.` |
