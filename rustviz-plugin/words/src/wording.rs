//! One identifier per wording, also used for the coverage report.

macro_rules! wordings {
    ($($n:literal $form:ident $line:literal)*) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        #[repr(u8)]
        pub enum Wording { $($form,)* }
        impl Wording {
            pub const ALL: &'static [Self] = &[$(Self::$form,)*];
            pub const fn number(self) -> u8 { match self { $(Self::$form => $n,)* } }
            pub const fn template(self) -> &'static str { match self { $(Self::$form => $line,)* } }
            pub const fn id(self) -> u8 { self as u8 + 1 }
        }
    }
}

wordings! {
     1 Own "{x} owns a {T}."
     1 Hold "{x} holds a {T}."
     1 Reference "{r} is an immutable|mutable reference to {place}."
     1 Carry "{x} holds a {T} that borrows {s}."
     1 OwnCarry "{x} owns a {T} that borrows {s}."
     2 Empty "{x} has no value yet."
     2 MaybeEmpty "{x} may have no value yet."
     3 Moved "{s} moved on L{n}, so you can't use {s}."
     3 MaybeMoved "{s} may have moved on L{n}, so you can't use {s}."
     3 MovedUntil "{s} moved on L{n}, so you can't use {s} until it is assigned a new value."
     3 MaybeMovedUntil "{s} may have moved on L{n}, so you can't use {s} until it is assigned a new value."
     4 Part "{s.part} moved on L{n}, so you can't use {s} as a whole."
     4 MaybePart "{s.part} may have moved on L{n}, so you can't use {s} as a whole."
     5 KeptUntil "The mutable borrow of {s} is kept alive by {r}. Until L{n}, you can't use {s}."
     5 MaybeKeptUntil "The mutable borrow of {s} may be kept alive by {r}. Until L{n}, you can't use {s}."
     5 Kept "The mutable borrow of {s} is kept alive by {r}. You can't use {s} here."
     5 MaybeKept "The mutable borrow of {s} may be kept alive by {r}. You can't use {s} here."
     5 ExclusiveUntil "{s} is borrowed mutably by {r}. Until L{n}, you can't use {s}."
     5 SharedUntil "{s} is borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably."
     5 MaybeExclusiveUntil "{s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}."
     5 MaybeSharedUntil "{s} may be borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably."
     5 Exclusive "{s} is borrowed mutably by {r}. You can't use {s} here."
     5 Shared "{s} is borrowed immutably by {r}. You can only read {s} or borrow it immutably here."
     5 MaybeExclusive "{s} may be borrowed mutably by {r}. You can't use {s} here."
     5 MaybeShared "{s} may be borrowed immutably by {r}. You can only read {s} or borrow it immutably here."
     6 Other "The code beside this belongs to another path."
     7 Assigned "{x} is assigned a {T}."
     7 MayAssigned "{x} may be assigned a {T}."
     7 Caller "A {T} is returned to the caller."
     7 MayCaller "A {T} may be returned to the caller."
     7 Temporary "The result of {f} is a temporary {T}."
     7 Passed "The caller passes a mutable reference as {x}."
     7 MovedParameter "The caller moves a {T} into {x}."
     7 CopiedParameter "The caller copies a {T} into {x}."
     7 CallMoves "{f} moves a {T} into {x}."
     7 MayCallMoves "{f} may move a {T} into {x}."
     7 CallCopies "{f} copies a {T} into {x}."
     7 MayCallCopies "{f} may copy a {T} into {x}."
     7 CallReturns "{f} moves a {T} to the caller."
     7 MayCallReturns "{f} may move a {T} to the caller."
     7 ReferenceResult "{x} is assigned an immutable|mutable reference that borrows {s}."
     7 MayReferenceResult "{x} may be assigned an immutable|mutable reference that borrows {s}."
     7 StringLiteral "{x} is assigned an immutable reference to a string literal."
     7 MayStringLiteral "{x} may be assigned an immutable reference to a string literal."
     8 MoveInto "{x} moves into {f}."
     8 MayMoveInto "{x} may move into {f}."
     9 CopyInto "{x} is copied into {f}."
     9 MayCopyInto "{x} may be copied into {f}."
    10 Read "{x} is read."
    10 MayRead "{x} may be read."
    11 Through "{x} is assigned a {T} through {r}."
    11 MayThrough "{x} may be assigned a {T} through {r}."
    12 Lend "{r} borrows {s} immutably|mutably."
    12 MayLend "{r} may borrow {s} immutably|mutably."
    12 LendUntil "{f} borrows {s} immutably|mutably until it returns."
    12 MayLendUntil "{f} may borrow {s} immutably|mutably until it returns."
    12 Relend "{r} reborrows {place} immutably|mutably."
    12 MayRelend "{r} may reborrow {place} immutably|mutably."
    12 RelendUntil "{f} reborrows {place} immutably|mutably until it returns."
    12 MayRelendUntil "{f} may reborrow {place} immutably|mutably until it returns."
    12 Borrowed "{s} is borrowed immutably|mutably."
    12 MayBorrowed "{s} may be borrowed immutably|mutably."
    12 Reborrowed "{place} is reborrowed immutably|mutably."
    12 MayReborrowed "{place} may be reborrowed immutably|mutably."
    12 BorrowedBy "{s} is borrowed immutably|mutably by {r}."
    12 MayBorrowedBy "{s} may be borrowed immutably|mutably by {r}."
    12 ReborrowedBy "{place} is reborrowed immutably|mutably by {r}."
    12 MayReborrowedBy "{place} may be reborrowed immutably|mutably by {r}."
    13 Last "{r} isn't used after this, so the immutable|mutable borrow of {s} ends here."
    13 LastMany "{r} aren't used after this, so the immutable|mutable borrow of {s} ends here."
    13 Unused "{r} isn't used on this branch, so the immutable|mutable borrow of {s} ends here."
    13 UnusedMany "{r} aren't used on this branch, so the immutable|mutable borrow of {s} ends here."
    13 End "The immutable|mutable borrow of {s} ends here."
    13 MayEnd "The immutable|mutable borrow of {s} may end here."
    14 Scope "{x} goes out of scope."
    14 MayScope "{x} may go out of scope here."
    15 Drop "The {T} it owns is dropped here."
    15 MayDrop "If it does, the {T} it owns is dropped."
    15 IfPresent "If it still owns a {T}, that is dropped here."
    15 NoDrop "Its {T} moved on L{n}, so it owns nothing to drop."
    15 PartMoved "{s.part} moved on L{n}, so it owns nothing to drop."
    15 Old "The {T} that {x} owned is dropped here."
    15 MayOld "If it does, the {T} that {x} owned is dropped."
    15 IfOld "If {x} still owns a {T}, that is dropped here."
    16 StaticItem "{x} is a static, so you can't move it, reassign it or borrow it mutably."
    16 StaticCopy "{x} is a static, so you can't reassign it or borrow it mutably."
    16 StaticField "{s} is a static, so you can't move {x}, reassign it or borrow it mutably."
    16 StaticCopyField "{s} is a static, so you can't reassign {x} or borrow it mutably."
    16 StaticMove "{x} can't be moved out of a static."
    16 NotMut "{x} isn't mut, so you can't reassign it or borrow it mutably."
    16 AlreadyAssigned "{x} isn't mut and may already have its value, so you can't assign to it."
    16 ImmutableReference "{r} is an immutable reference, so you can't reassign {place} or borrow it mutably."
    16 ImmutableNonCopy "{r} is an immutable reference, so you can't reassign {place}, borrow it mutably or move it out."
    16 BehindReference "{place} can't be moved out through {r}."
    16 Index "{v}[{i}] can't be moved out of {v}."
    16 HasDrop "{T} has its own Drop, so its parts can't be moved out."
    17 Reserve "{f} borrows {v} mutably. Until its arguments are done, {v} can still be read."
    18 Guard "Until the guard is done, {x} can't be reassigned or borrowed mutably."
    18 GuardRead "Until the guard is done, you can only read {x} or borrow it immutably."
    19 Raw "{p} is assigned a raw pointer to {n}. {n} isn't borrowed by it."
    20 Signature "The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used."
    21 UntilDrop "{s} stays borrowed until {g} is dropped on L{n}."
    22 Lifetime "The type of {x} asks for a borrow that lasts for all of {'a}."
    23 MoveType "{T} isn't Copy, so assigning or passing {x} moves it."
    23 CopyType "{T} is Copy, so assigning or passing {x} copies it."
    23 PassMut "{x} is a mutable reference, so passing it on moves or reborrows it."
    24 Closure "The body of the closure."
    24 ClosureNamed "The body of the closure {c}."
    24 ClosurePassed "The body of the closure passed to {f}."
    24 CaptureReference "{c} captures {s} by immutable|mutable reference."
    24 CaptureMove "{c} captures {s} by value, so {s} moves into {c}."
    24 CaptureCopy "{c} captures {s} by value, so {s} is copied into {c}."
}

#[test]
fn the_whole_list_and_nothing_else() {
    let mut kind = 0;
    let mut approved = Vec::new();
    for line in include_str!("../wordings.md").lines().take_while(|l| *l != "## Rules") {
        if let Some(n) = line.strip_prefix("**").and_then(|l| l.split('.').next()?.parse().ok()) { kind = n; }
        if let Some(text) = line.strip_prefix("- ") { approved.push((kind,text)); }
    }
    let actual: Vec<_> = Wording::ALL.iter().map(|w| (w.number(),w.template())).collect();
    assert_eq!(actual,approved);
    assert_eq!(actual.len(),112);
    assert_eq!(kind,24);
}
