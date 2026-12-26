# Everything RustViz can say

The page uses 24 kinds and 112 wordings. Each line is one wording. Braces stand for names, lines, types or places. The choice between `immutable` and `mutable` is a choice of one fixed word.

**1. What it is**
- {x} owns a {T}.
- {x} holds a {T}.
- {r} is an immutable|mutable reference to {place}.
- {x} holds a {T} that borrows {s}.
- {x} owns a {T} that borrows {s}.

**2. No value**
- {x} has no value yet.
- {x} may have no value yet.

**3. Moved**
- {s} moved on L{n}, so you can't use {s}.
- {s} may have moved on L{n}, so you can't use {s}.
- {s} moved on L{n}, so you can't use {s} until it is assigned a new value.
- {s} may have moved on L{n}, so you can't use {s} until it is assigned a new value.

**4. Moved in part**
- {s.part} moved on L{n}, so you can't use {s} as a whole.
- {s.part} may have moved on L{n}, so you can't use {s} as a whole.

**5. Borrowed**
- The mutable borrow of {s} is kept alive by {r}. Until L{n}, you can't use {s}.
- The mutable borrow of {s} may be kept alive by {r}. Until L{n}, you can't use {s}.
- The mutable borrow of {s} is kept alive by {r}. You can't use {s} here.
- The mutable borrow of {s} may be kept alive by {r}. You can't use {s} here.
- {s} is borrowed mutably by {r}. Until L{n}, you can't use {s}.
- {s} is borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.
- {s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}.
- {s} may be borrowed immutably by {r}. Until L{n}, you can only read {s} or borrow it immutably.
- {s} is borrowed mutably by {r}. You can't use {s} here.
- {s} is borrowed immutably by {r}. You can only read {s} or borrow it immutably here.
- {s} may be borrowed mutably by {r}. You can't use {s} here.
- {s} may be borrowed immutably by {r}. You can only read {s} or borrow it immutably here.

**6. Other path**
- The code beside this belongs to another path.

**7. Receiving a value**
- {x} is assigned a {T}.
- {x} may be assigned a {T}.
- A {T} is returned to the caller.
- A {T} may be returned to the caller.
- The result of {f} is a temporary {T}.
- The caller passes a mutable reference as {x}.
- The caller moves a {T} into {x}.
- The caller copies a {T} into {x}.
- {f} moves a {T} into {x}.
- {f} may move a {T} into {x}.
- {f} copies a {T} into {x}.
- {f} may copy a {T} into {x}.
- {f} moves a {T} to the caller.
- {f} may move a {T} to the caller.
- {x} is assigned an immutable|mutable reference that borrows {s}.
- {x} may be assigned an immutable|mutable reference that borrows {s}.
- {x} is assigned an immutable reference to a string literal.
- {x} may be assigned an immutable reference to a string literal.

**8. Moves**
- {x} moves into {f}.
- {x} may move into {f}.

**9. Copied**
- {x} is copied into {f}.
- {x} may be copied into {f}.

**10. Reads**
- {x} is read.
- {x} may be read.

**11. Assigning through a reference**
- {x} is assigned a {T} through {r}.
- {x} may be assigned a {T} through {r}.

**12. Borrow made**
- {r} borrows {s} immutably|mutably.
- {r} may borrow {s} immutably|mutably.
- {f} borrows {s} immutably|mutably until it returns.
- {f} may borrow {s} immutably|mutably until it returns.
- {r} reborrows {place} immutably|mutably.
- {r} may reborrow {place} immutably|mutably.
- {f} reborrows {place} immutably|mutably until it returns.
- {f} may reborrow {place} immutably|mutably until it returns.
- {s} is borrowed immutably|mutably.
- {s} may be borrowed immutably|mutably.
- {place} is reborrowed immutably|mutably.
- {place} may be reborrowed immutably|mutably.
- {s} is borrowed immutably|mutably by {r}.
- {s} may be borrowed immutably|mutably by {r}.
- {place} is reborrowed immutably|mutably by {r}.
- {place} may be reborrowed immutably|mutably by {r}.

**13. Borrow ends**
- {r} isn't used after this, so the immutable|mutable borrow of {s} ends here.
- {r} aren't used after this, so the immutable|mutable borrow of {s} ends here.
- {r} isn't used on this branch, so the immutable|mutable borrow of {s} ends here.
- {r} aren't used on this branch, so the immutable|mutable borrow of {s} ends here.
- The immutable|mutable borrow of {s} ends here.
- The immutable|mutable borrow of {s} may end here.

**14. Scope ends**
- {x} goes out of scope.
- {x} may go out of scope here.

**15. Dropped**
- The {T} it owns is dropped here.
- If it does, the {T} it owns is dropped.
- If it still owns a {T}, that is dropped here.
- Its {T} moved on L{n}, so it owns nothing to drop.
- {s.part} moved on L{n}, so it owns nothing to drop.
- The {T} that {x} owned is dropped here.
- If it does, the {T} that {x} owned is dropped.
- If {x} still owns a {T}, that is dropped here.

**16. Allowed at all**
- {x} is a static, so you can't move it, reassign it or borrow it mutably.
- {x} is a static, so you can't reassign it or borrow it mutably.
- {s} is a static, so you can't move {x}, reassign it or borrow it mutably.
- {s} is a static, so you can't reassign {x} or borrow it mutably.
- {x} can't be moved out of a static.
- {x} isn't mut, so you can't reassign it or borrow it mutably.
- {x} isn't mut and may already have its value, so you can't assign to it.
- {r} is an immutable reference, so you can't reassign {place} or borrow it mutably.
- {r} is an immutable reference, so you can't reassign {place}, borrow it mutably or move it out.
- {place} can't be moved out through {r}.
- {v}[{i}] can't be moved out of {v}.
- {T} has its own Drop, so its parts can't be moved out.

**17. Prepared borrow**
- {f} borrows {v} mutably. Until its arguments are done, {v} can still be read.

**18. Guard**
- Until the guard is done, {x} can't be reassigned or borrowed mutably.
- Until the guard is done, you can only read {x} or borrow it immutably.

**19. Raw pointer**
- {p} is assigned a raw pointer to {n}. {n} isn't borrowed by it.

**20. Tied by a signature**
- The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used.

**21. Kept by a drop**
- {s} stays borrowed until {g} is dropped on L{n}.

**22. Kept by a lifetime**
- The type of {x} asks for a borrow that lasts for all of {'a}.

**23. Copy or move**
- {T} isn't Copy, so assigning or passing {x} moves it.
- {T} is Copy, so assigning or passing {x} copies it.
- {x} is a mutable reference, so passing it on moves or reborrows it.

**24. Closures and captures**
- The body of the closure.
- The body of the closure {c}.
- The body of the closure passed to {f}.
- {c} captures {s} by immutable|mutable reference.
- {c} captures {s} by value, so {s} moves into {c}.
- {c} captures {s} by value, so {s} is copied into {c}.

**The old value** in 8 and 9 names the operand before a replacement, as in “The old value of y moves into x.” and “The old value of y is copied into x.” A single transfer may have different times at its two ends.

**Introductions** group the claims for one way through a question mark or a loop. The three forms are “When ? succeeds|returns early”, “On each pass” and “After the last pass”.

**Certainty** belongs to the written expression. In a match arm, explain what happens when execution reaches that expression. A state after a fork can depend on which way reached it. Each “may” needs a pair of ways through a written choice. Keep the condition itself in the program.

## Rules

- A name and a choice of fixed word leave the count unchanged. Each distinct wording has its own line.
- A second wording earns its place when a learner should draw a different conclusion.
- The maintainer approves each new kind and wording.
- A test compares the words crate with this list. Each round counts the uses of each form and checks for missing ones.
