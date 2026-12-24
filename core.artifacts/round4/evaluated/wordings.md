# Wording use before SVG layout

Each occurrence is a sentence on a projected mark, including separate ends of an arrow. The projection covers 4,548 test programs. A merged SVG glyph can combine several such marks.

| Kind | Form | Occurrences | Approved template |
|---:|---|---:|---|
| 1 | Own | 59,007 | `{x} owns a {T}.` |
| 1 | Hold | 51,487 | `{x} holds a {T}.` |
| 1 | Reference | 4,728 | `{r} is an immutable\|mutable reference to {place}.` |
| 1 | Carry | 4,750 | `{x} holds a {T} that borrows {s}.` |
| 2 | Empty | 885 | `{x} has no value yet.` |
| 2 | MaybeEmpty | 331 | `{x} may have no value yet.` |
| 3 | Moved | 10,447 | `{s} moved on L{n}, so you can't use {s}.` |
| 3 | MaybeMoved | 2,465 | `{s} may have moved on L{n}, so you can't use {s}.` |
| 3 | MovedUntil | 281 | `{s} moved on L{n}, so you can't use {s} until it gets a new value.` |
| 3 | MaybeMovedUntil | 248 | `{s} may have moved on L{n}, so you can't use {s} until it gets a new value.` |
| 4 | Part | 2,532 | `{s.part} moved on L{n}, so you can't use {s} as a whole.` |
| 4 | MaybePart | 1,674 | `{s.part} may have moved on L{n}, so you can't use {s} as a whole.` |
| 5 | ExclusiveUntil | 3,249 | `{s} is borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | SharedUntil | 5,614 | `{s} is borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | MaybeExclusiveUntil | 367 | `{s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | MaybeSharedUntil | 693 | `{s} may be borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | Exclusive | 839 | `{s} is borrowed mutably by {r}. You can't use {s} here.` |
| 5 | Shared | 2,833 | `{s} is borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 5 | MaybeExclusive | 108 | `{s} may be borrowed mutably by {r}. You can't use {s} here.` |
| 5 | MaybeShared | 159 | `{s} may be borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 6 | Other | 11,716 | `The code beside this belongs to another path.` |
| 7 | Gets | 36,090 | `{x} gets a {T}.` |
| 7 | MayGets | 2 | `{x} may get a {T}.` |
| 7 | Caller | 4,533 | `The caller gets a {T}.` |
| 7 | MayCaller | 15 | `The caller may get a {T}.` |
| 7 | Temporary | 0 | `The result of {f} is a temporary {T}.` |
| 7 | Passed | 16,974 | `The caller passes a {T} as {x}.` |
| 8 | Move | 6,919 | `{x} moves to {y}.` |
| 8 | MayMove | 2 | `{x} may move to {y}.` |
| 8 | MoveInto | 7,374 | `{x} moves into {f}.` |
| 8 | MayMoveInto | 6 | `{x} may move into {f}.` |
| 9 | Copy | 3,368 | `{x} is copied to {y}.` |
| 9 | MayCopy | 0 | `{x} may be copied to {y}.` |
| 9 | CopyInto | 3,287 | `{x} is copied into {f}.` |
| 9 | MayCopyInto | 0 | `{x} may be copied into {f}.` |
| 10 | Read | 6,626 | `This line reads {x}.` |
| 10 | MayRead | 15 | `This line may read {x}.` |
| 11 | Change | 1,408 | `This line assigns to {x}.` |
| 11 | MayChange | 0 | `This line may assign to {x}.` |
| 11 | Through | 156 | `This line assigns to {x} through {r}.` |
| 11 | MayThrough | 0 | `This line may assign to {x} through {r}.` |
| 12 | Lend | 12,964 | `{r} borrows {s} immutably\|mutably.` |
| 12 | MayLend | 6 | `{r} may borrow {s} immutably\|mutably.` |
| 12 | LendUntil | 25,564 | `{f} borrows {s} immutably\|mutably until it returns.` |
| 12 | MayLendUntil | 12 | `{f} may borrow {s} immutably\|mutably until it returns.` |
| 12 | Relend | 4,251 | `{r} reborrows {place} immutably\|mutably.` |
| 12 | MayRelend | 0 | `{r} may reborrow {place} immutably\|mutably.` |
| 12 | RelendUntil | 6,848 | `{f} reborrows {place} immutably\|mutably until it returns.` |
| 12 | MayRelendUntil | 6 | `{f} may reborrow {place} immutably\|mutably until it returns.` |
| 13 | Last | 14,744 | `{r} isn't used after this, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | Unused | 1,264 | `{r} isn't used on this branch, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | End | 3,369 | `The immutable\|mutable borrow of {s} ends here.` |
| 13 | MayEnd | 2,018 | `The immutable\|mutable borrow of {s} may end here.` |
| 14 | Scope | 26,994 | `{x} goes out of scope.` |
| 14 | MayScope | 2 | `{x} may go out of scope here.` |
| 15 | Drop | 10,780 | `Its {T} is dropped here.` |
| 15 | MayDrop | 2 | `If it does, its {T} is dropped.` |
| 15 | IfPresent | 1,447 | `If it still has its value, that is dropped here.` |
| 15 | NoDrop | 4,097 | `Its value moved on L{n}, so nothing is dropped here.` |
| 15 | Old | 489 | `The old value of {x} is dropped here.` |
| 15 | MayOld | 0 | `If it does, the old value of {x} is dropped.` |
| 15 | IfOld | 266 | `If {x} still has its old value, that is dropped here.` |
| 16 | NotMut | 25,390 | `{x} isn't mut, so you can't reassign it or borrow it mutably.` |
| 16 | AlreadyAssigned | 0 | `{x} isn't mut and may already have its value, so you can't assign to it.` |
| 16 | ImmutableReference | 5,531 | `{r} is an immutable reference, so you can only read {place}.` |
| 16 | BehindReference | 2,537 | `{place} can't be moved out through {r}.` |
| 16 | Index | 180 | `{v}[{i}] can't be moved out of {v}.` |
| 16 | HasDrop | 214 | `{T} has its own Drop, so its parts can't be moved out.` |
| 17 | Reserve | 69 | `{f} borrows {v} mutably. Until its arguments are done, {v} can still be read.` |
| 18 | Guard | 292 | `Until the guard is done, {x} can't be reassigned or borrowed mutably.` |
| 19 | Raw | 96 | `{p} gets a raw pointer to {n}. {n} isn't borrowed by it.` |
| 20 | Signature | 0 | `The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used.` |
| 21 | UntilDrop | 182 | `{s} stays borrowed until {g} is dropped on L{n}.` |
| 22 | Lifetime | 0 | `The type of {x} asks for a borrow that lasts for all of {'a}.` |
| 23 | MoveType | 16,847 | `{T} isn't Copy, so assigning or passing {x} moves it.` |
| 23 | CopyType | 14,202 | `{T} is Copy, so assigning or passing {x} copies it.` |
| 23 | PassMut | 2,799 | `{x} is a mutable reference, so passing it on moves or reborrows it.` |
