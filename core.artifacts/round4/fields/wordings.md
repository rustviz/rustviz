# Wording use before SVG layout

Each occurrence is a sentence on a projected mark, including separate ends of an arrow. The projection covers 4,553 test programs. A merged SVG glyph can combine several such marks.

| Kind | Form | Occurrences | Approved template |
|---:|---|---:|---|
| 1 | Own | 59,236 | `{x} owns a {T}.` |
| 1 | Hold | 52,615 | `{x} holds a {T}.` |
| 1 | Reference | 4,451 | `{r} is an immutable\|mutable reference to {place}.` |
| 1 | Carry | 2,830 | `{x} holds a {T} that borrows {s}.` |
| 1 | OwnCarry | 849 | `{x} owns a {T} that borrows {s}.` |
| 2 | Empty | 885 | `{x} has no value yet.` |
| 2 | MaybeEmpty | 331 | `{x} may have no value yet.` |
| 3 | Moved | 10,464 | `{s} moved on L{n}, so you can't use {s}.` |
| 3 | MaybeMoved | 2,466 | `{s} may have moved on L{n}, so you can't use {s}.` |
| 3 | MovedUntil | 281 | `{s} moved on L{n}, so you can't use {s} until it is assigned a new value.` |
| 3 | MaybeMovedUntil | 248 | `{s} may have moved on L{n}, so you can't use {s} until it is assigned a new value.` |
| 4 | Part | 2,572 | `{s.part} moved on L{n}, so you can't use {s} as a whole.` |
| 4 | MaybePart | 1,719 | `{s.part} may have moved on L{n}, so you can't use {s} as a whole.` |
| 5 | ExclusiveUntil | 3,258 | `{s} is borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | SharedUntil | 5,619 | `{s} is borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | MaybeExclusiveUntil | 367 | `{s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}.` |
| 5 | MaybeSharedUntil | 693 | `{s} may be borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.` |
| 5 | Exclusive | 840 | `{s} is borrowed mutably by {r}. You can't use {s} here.` |
| 5 | Shared | 2,844 | `{s} is borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 5 | MaybeExclusive | 108 | `{s} may be borrowed mutably by {r}. You can't use {s} here.` |
| 5 | MaybeShared | 159 | `{s} may be borrowed immutably by {r}. You can only read {s} or borrow it immutably here.` |
| 6 | Other | 11,868 | `The code beside this belongs to another path.` |
| 7 | Assigned | 14,754 | `{x} is assigned a {T}.` |
| 7 | MayAssigned | 2 | `{x} may be assigned a {T}.` |
| 7 | Caller | 3,898 | `A {T} is returned to the caller.` |
| 7 | MayCaller | 15 | `A {T} may be returned to the caller.` |
| 7 | Temporary | 0 | `The result of {f} is a temporary {T}.` |
| 7 | Passed | 2,194 | `The caller passes a mutable reference as {x}.` |
| 7 | MovedParameter | 5,668 | `The caller moves a {T} into {x}.` |
| 7 | CopiedParameter | 9,236 | `The caller copies a {T} into {x}.` |
| 7 | CallMoves | 18,511 | `{f} moves a {T} into {x}.` |
| 7 | MayCallMoves | 0 | `{f} may move a {T} into {x}.` |
| 7 | CallReturns | 660 | `{f} moves a {T} to the caller.` |
| 7 | MayCallReturns | 0 | `{f} may move a {T} to the caller.` |
| 7 | ReferenceResult | 1,429 | `{x} is assigned an immutable\|mutable reference that borrows {s}.` |
| 7 | MayReferenceResult | 0 | `{x} may be assigned an immutable\|mutable reference that borrows {s}.` |
| 7 | StringLiteral | 107 | `{x} is assigned an immutable reference to a string literal.` |
| 7 | MayStringLiteral | 0 | `{x} may be assigned an immutable reference to a string literal.` |
| 8 | MoveInto | 16,823 | `{x} moves into {f}.` |
| 8 | MayMoveInto | 8 | `{x} may move into {f}.` |
| 9 | CopyInto | 6,672 | `{x} is copied into {f}.` |
| 9 | MayCopyInto | 0 | `{x} may be copied into {f}.` |
| 10 | Read | 6,676 | `{x} is read.` |
| 10 | MayRead | 15 | `{x} may be read.` |
| 11 | Through | 156 | `{x} is assigned a {T} through {r}.` |
| 11 | MayThrough | 0 | `{x} may be assigned a {T} through {r}.` |
| 12 | Lend | 15,647 | `{r} borrows {s} immutably\|mutably.` |
| 12 | MayLend | 6 | `{r} may borrow {s} immutably\|mutably.` |
| 12 | LendUntil | 25,623 | `{f} borrows {s} immutably\|mutably until it returns.` |
| 12 | MayLendUntil | 12 | `{f} may borrow {s} immutably\|mutably until it returns.` |
| 12 | Relend | 4,787 | `{r} reborrows {place} immutably\|mutably.` |
| 12 | MayRelend | 0 | `{r} may reborrow {place} immutably\|mutably.` |
| 12 | RelendUntil | 6,888 | `{f} reborrows {place} immutably\|mutably until it returns.` |
| 12 | MayRelendUntil | 6 | `{f} may reborrow {place} immutably\|mutably until it returns.` |
| 12 | Borrowed | 297 | `{s} is borrowed immutably\|mutably.` |
| 12 | MayBorrowed | 0 | `{s} may be borrowed immutably\|mutably.` |
| 12 | Reborrowed | 30 | `{place} is reborrowed immutably\|mutably.` |
| 12 | MayReborrowed | 0 | `{place} may be reborrowed immutably\|mutably.` |
| 13 | Last | 14,785 | `{r} isn't used after this, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | Unused | 1,266 | `{r} isn't used on this branch, so the immutable\|mutable borrow of {s} ends here.` |
| 13 | End | 3,310 | `The immutable\|mutable borrow of {s} ends here.` |
| 13 | MayEnd | 2,117 | `The immutable\|mutable borrow of {s} may end here.` |
| 14 | Scope | 29,776 | `{x} goes out of scope.` |
| 14 | MayScope | 2 | `{x} may go out of scope here.` |
| 15 | Drop | 11,398 | `The {T} it owns is dropped here.` |
| 15 | MayDrop | 2 | `If it does, the {T} it owns is dropped.` |
| 15 | IfPresent | 1,502 | `If it still owns a {T}, that is dropped here.` |
| 15 | NoDrop | 3,742 | `Its {T} moved on L{n}, so it owns nothing to drop.` |
| 15 | PartMoved | 489 | `{s.part} moved on L{n}, so it owns nothing to drop.` |
| 15 | Old | 492 | `The {T} that {x} owned is dropped here.` |
| 15 | MayOld | 0 | `If it does, the {T} that {x} owned is dropped.` |
| 15 | IfOld | 267 | `If {x} still owns a {T}, that is dropped here.` |
| 16 | NotMut | 25,474 | `{x} isn't mut, so you can't reassign it or borrow it mutably.` |
| 16 | AlreadyAssigned | 0 | `{x} isn't mut and may already have its value, so you can't assign to it.` |
| 16 | ImmutableReference | 5,548 | `{r} is an immutable reference, so you can only read {place}.` |
| 16 | BehindReference | 2,544 | `{place} can't be moved out through {r}.` |
| 16 | Index | 180 | `{v}[{i}] can't be moved out of {v}.` |
| 16 | HasDrop | 219 | `{T} has its own Drop, so its parts can't be moved out.` |
| 17 | Reserve | 69 | `{f} borrows {v} mutably. Until its arguments are done, {v} can still be read.` |
| 18 | Guard | 303 | `Until the guard is done, {x} can't be reassigned or borrowed mutably.` |
| 19 | Raw | 96 | `{p} is assigned a raw pointer to {n}. {n} isn't borrowed by it.` |
| 20 | Signature | 0 | `The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used.` |
| 21 | UntilDrop | 183 | `{s} stays borrowed until {g} is dropped on L{n}.` |
| 22 | Lifetime | 0 | `The type of {x} asks for a borrow that lasts for all of {'a}.` |
| 23 | MoveType | 16,994 | `{T} isn't Copy, so assigning or passing {x} moves it.` |
| 23 | CopyType | 14,245 | `{T} is Copy, so assigning or passing {x} copies it.` |
| 23 | PassMut | 2,806 | `{x} is a mutable reference, so passing it on moves or reborrows it.` |
| 24 | Closure | 0 | `The body of the closure.` |
| 24 | ClosureNamed | 0 | `The body of the closure {c}.` |
| 24 | ClosurePassed | 0 | `The body of the closure passed to {f}.` |
| 24 | CaptureReference | 0 | `{c} captures {s} by immutable\|mutable reference.` |
| 24 | CaptureMove | 0 | `{c} captures {s} by value, so {s} moves into {c}.` |
| 24 | CaptureCopy | 0 | `{c} captures {s} by value, so {s} is copied into {c}.` |
