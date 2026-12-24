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
     2 Empty "{x} has no value yet."
     2 MaybeEmpty "{x} may have no value yet."
     3 Moved "{s} moved on L{n}, so you can't use {s}."
     3 MaybeMoved "{s} may have moved on L{n}, so you can't use {s}."
     3 MovedUntil "{s} moved on L{n}, so you can't use {s} until it gets a new value."
     3 MaybeMovedUntil "{s} may have moved on L{n}, so you can't use {s} until it gets a new value."
     4 Part "{s.part} moved on L{n}, so you can't use {s} as a whole."
     4 MaybePart "{s.part} may have moved on L{n}, so you can't use {s} as a whole."
     5 ExclusiveUntil "{s} is borrowed mutably by {r}. Until L{n}, you can't use {s}."
     5 SharedUntil "{s} is borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably."
     5 MaybeExclusiveUntil "{s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}."
     5 MaybeSharedUntil "{s} may be borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably."
     5 Exclusive "{s} is borrowed mutably by {r}. You can't use {s} here."
     5 Shared "{s} is borrowed immutably by {r}. You can only read {s} or borrow it immutably here."
     5 MaybeExclusive "{s} may be borrowed mutably by {r}. You can't use {s} here."
     5 MaybeShared "{s} may be borrowed immutably by {r}. You can only read {s} or borrow it immutably here."
     6 Other "The code beside this belongs to another path."
     7 Gets "{x} gets a {T}."
     7 MayGets "{x} may get a {T}."
     7 Caller "The caller gets a {T}."
     7 MayCaller "The caller may get a {T}."
     7 Temporary "The result of {f} is a temporary {T}."
     7 Passed "The caller passes a {T} as {x}."
     8 Move "{x} moves to {y}."
     8 MayMove "{x} may move to {y}."
     8 MoveInto "{x} moves into {f}."
     8 MayMoveInto "{x} may move into {f}."
     9 Copy "{x} is copied to {y}."
     9 MayCopy "{x} may be copied to {y}."
     9 CopyInto "{x} is copied into {f}."
     9 MayCopyInto "{x} may be copied into {f}."
    10 Read "This line reads {x}."
    10 MayRead "This line may read {x}."
    11 Change "This line assigns to {x}."
    11 MayChange "This line may assign to {x}."
    11 Through "This line assigns to {x} through {r}."
    11 MayThrough "This line may assign to {x} through {r}."
    12 Lend "{r} borrows {s} immutably|mutably."
    12 MayLend "{r} may borrow {s} immutably|mutably."
    12 LendUntil "{f} borrows {s} immutably|mutably until it returns."
    12 MayLendUntil "{f} may borrow {s} immutably|mutably until it returns."
    12 Relend "{r} reborrows {place} immutably|mutably."
    12 MayRelend "{r} may reborrow {place} immutably|mutably."
    12 RelendUntil "{f} reborrows {place} immutably|mutably until it returns."
    12 MayRelendUntil "{f} may reborrow {place} immutably|mutably until it returns."
    13 Last "{r} isn't used after this, so the immutable|mutable borrow of {s} ends here."
    13 Unused "{r} isn't used on this branch, so the immutable|mutable borrow of {s} ends here."
    13 End "The immutable|mutable borrow of {s} ends here."
    13 MayEnd "The immutable|mutable borrow of {s} may end here."
    14 Scope "{x} goes out of scope."
    14 MayScope "{x} may go out of scope here."
    15 Drop "Its {T} is dropped here."
    15 MayDrop "If it does, its {T} is dropped."
    15 IfPresent "If it still has its value, that is dropped here."
    15 NoDrop "Its value moved on L{n}, so nothing is dropped here."
    15 Old "The old value of {x} is dropped here."
    15 MayOld "If it does, the old value of {x} is dropped."
    15 IfOld "If {x} still has its old value, that is dropped here."
    16 NotMut "{x} isn't mut, so you can't reassign it or borrow it mutably."
    16 AlreadyAssigned "{x} isn't mut and may already have its value, so you can't assign to it."
    16 ImmutableReference "{r} is an immutable reference, so you can only read {place}."
    16 BehindReference "{place} can't be moved out through {r}."
    16 Index "{v}[{i}] can't be moved out of {v}."
    16 HasDrop "{T} has its own Drop, so its parts can't be moved out."
    17 Reserve "{f} borrows {v} mutably. Until its arguments are done, {v} can still be read."
    18 Guard "Until the guard is done, {x} can't be reassigned or borrowed mutably."
    19 Raw "{p} gets a raw pointer to {n}. {n} isn't borrowed by it."
    20 Signature "The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used."
    21 UntilDrop "{s} stays borrowed until {g} is dropped on L{n}."
    22 Lifetime "The type of {x} asks for a borrow that lasts for all of {'a}."
    23 MoveType "{T} isn't Copy, so assigning or passing {x} moves it."
    23 CopyType "{T} is Copy, so assigning or passing {x} copies it."
    23 PassMut "{x} is a mutable reference, so passing it on moves or reborrows it."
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
    assert_eq!(actual.len(),77);
    assert_eq!(kind,23);
}
