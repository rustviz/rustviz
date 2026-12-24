# Wording use before SVG layout

Each occurrence is a sentence on a projected mark, including separate ends of an arrow. The projection covers 4,486 test programs. A merged SVG glyph can combine several such marks.

| Kind | Form | Occurrences | Approved template |
|---:|---|---:|---|
| 1 | Own | 58,815 | `{x} owns a {T}.` |
| 1 | Hold | 51,470 | `{x} holds a {T}.` |
| 1 | Reference | 4,784 | `{r} is an immutable\|mutable reference to {place}.` |
| 1 | Carry | 5,144 | `{x} holds a {T} that borrows {s}.` |
| 2 | Empty | 821 | `{x} has no value yet.` |
| 2 | MaybeEmpty | 325 | `{x} may have no value yet.` |
| 3 | Moved | 10,336 | `{s} moved on L{n}, so you can't use {s}.` |
| 3 | MaybeMoved | 2,488 | `{s} may have moved on L{n}, so you can't use {s}.` |
| 3 | MovedUntil | 266 | `{s} moved on L{n}, so you can't use {s} until it gets a new value.` |
| 3 | MaybeMovedUntil | 241 | `{s} may have moved on L{n}, so you can't use {s} until it gets a new value.` |
| 4 | Part | 2,498 | `{s.part} moved on L{n}, so you can't use {s} as a whole.` |
| 4 | MaybePart | 1,724 | `{s.part} may have moved on L{n}, so you can't use {s} as a whole.` |
| 5 | ExclusiveUntil | 2,851 | `{s} is borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | SharedUntil | 5,416 | `{s} is borrowed immutably by {r}. Until L{n}, you can read {s} but not change or move it.` |
| 5 | MaybeExclusiveUntil | 361 | `{s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | MaybeSharedUntil | 787 | `{s} may be borrowed immutably by {r}. Until L{n}, you can read {s} but not change or move it.` |
| 5 | Exclusive | 675 | `{s} is borrowed mutably by {r}. You can't use {s} here.` |
| 5 | Shared | 1,910 | `{s} is borrowed immutably by {r}. You can read {s} here but not change or move it.` |
| 5 | MaybeExclusive | 111 | `{s} may be borrowed mutably by {r}. You can't use {s} here.` |
| 5 | MaybeShared | 123 | `{s} may be borrowed immutably by {r}. You can read {s} here but not change or move it.` |
| 6 | Other | 11,459 | `The code beside this belongs to another path.` |
| 7 | Gets | 35,618 | `{x} gets a {T}.` |
| 7 | MayGets | 338 | `{x} may get a {T}.` |
| 7 | Caller | 4,436 | `The caller gets a {T}.` |
| 7 | MayCaller | 143 | `The caller may get a {T}.` |
| 7 | Temporary | 0 | `The result of {f} is a temporary {T}.` |
| 7 | Passed | 16,782 | `The caller passes a {T} as {x}.` |
| 8 | Move | 4,723 | `{x} moves to {y}.` |
| 8 | MayMove | 2,115 | `{x} may move to {y}.` |
| 8 | MoveInto | 6,777 | `{x} moves into {f}.` |
| 8 | MayMoveInto | 505 | `{x} may move into {f}.` |
| 9 | Copy | 2,191 | `{x} is copied to {y}.` |
| 9 | MayCopy | 1,150 | `{x} may be copied to {y}.` |
| 9 | CopyInto | 3,044 | `{x} is copied into {f}.` |
| 9 | MayCopyInto | 214 | `{x} may be copied into {f}.` |
| 10 | Read | 6,180 | `This line reads {x}.` |
| 10 | MayRead | 404 | `This line may read {x}.` |
| 11 | Change | 1,335 | `This line changes {x}.` |
| 11 | MayChange | 52 | `This line may change {x}.` |
| 11 | Through | 165 | `This line changes {x} through {r}.` |
| 11 | MayThrough | 2 | `This line may change {x} through {r}.` |
| 12 | Lend | 12,328 | `{r} borrows {s} immutably\|mutably.` |
| 12 | MayLend | 1,099 | `{r} may borrow {s} immutably\|mutably.` |
| 12 | LendUntil | 23,936 | `{f} borrows {s} immutably\|mutably until it returns.` |
| 12 | MayLendUntil | 878 | `{f} may borrow {s} immutably\|mutably until it returns.` |
| 12 | Relend | 4,097 | `{r} reborrows {place} immutably\|mutably.` |
| 12 | MayRelend | 520 | `{r} may reborrow {place} immutably\|mutably.` |
| 12 | RelendUntil | 6,251 | `{f} reborrows {place} immutably\|mutably until it returns.` |
| 12 | MayRelendUntil | 226 | `{f} may reborrow {place} immutably\|mutably until it returns.` |
| 13 | Last | 14,218 | `{r} isn't used after this, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | Unused | 1,185 | `{r} isn't used on this branch, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | End | 3,225 | `The immutable\|mutable borrow of {s} ends here.` |
| 13 | MayEnd | 2,848 | `The immutable\|mutable borrow of {s} may end here.` |
| 14 | Scope | 25,896 | `{x} goes out of scope.` |
| 14 | MayScope | 751 | `{x} may go out of scope here.` |
| 15 | Drop | 10,313 | `Its {T} is dropped here.` |
| 15 | MayDrop | 408 | `If it does, its {T} is dropped.` |
| 15 | IfPresent | 1,471 | `If it still has its value, that is dropped here.` |
| 15 | NoDrop | 3,695 | `Its value moved on L{n}, so nothing is dropped here.` |
| 15 | Old | 454 | `The old value of {x} is dropped here.` |
| 15 | MayOld | 38 | `If it does, the old value of {x} is dropped.` |
| 15 | IfOld | 248 | `If {x} still has its old value, that is dropped here.` |
| 16 | NotMut | 17,597 | `{x} isn't mut, so you can't change it.` |
| 16 | AlreadyAssigned | 0 | `{x} isn't mut and may already have its value, so you can't assign to it.` |
| 16 | ImmutableReference | 5,536 | `{r} is an immutable reference, so you can only read {place}.` |
| 16 | BehindReference | 2,262 | `{place} can't be moved out through {r}.` |
| 16 | Index | 177 | `{v}[{i}] can't be moved out of {v}.` |
| 16 | HasDrop | 225 | `{T} has its own Drop, so its parts can't be moved out.` |
| 17 | Reserve | 65 | `{f} borrows {v} mutably. Until its arguments are done, {v} can still be read.` |
| 18 | Guard | 258 | `Until the guard is done, {x} can't be changed.` |
| 19 | Raw | 96 | `{p} gets a raw pointer to {n}. {n} isn't borrowed by it.` |
| 20 | Signature | 0 | `The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used.` |
| 21 | UntilDrop | 181 | `{s} stays borrowed until {g} is dropped on L{n}.` |
| 22 | Lifetime | 0 | `The type of {x} asks for a borrow that lasts for all of {'a}.` |
| 23 | MoveType | 16,819 | `{T} isn't Copy, so assigning or passing {x} moves it.` |
| 23 | CopyType | 14,078 | `{T} is Copy, so assigning or passing {x} copies it.` |
| 23 | PassMut | 2,776 | `{x} is a mutable reference, so passing it on moves or reborrows it.` |
