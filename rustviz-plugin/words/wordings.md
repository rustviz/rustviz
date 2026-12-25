# Everything RustViz can say: 23 kinds, 77 wordings

This is the whole language of the page. What stands in braces is filled in (names, lines, types, places); `immutable|mutable` is one word for the other. Nothing is put together from pieces: a text that isn't a line of this page can't be made.

**1. What it is**
- {x} owns a {T}.
- {x} holds a {T}.
- {r} is an immutable|mutable reference to {place}.
- {x} holds a {T} that borrows {s}.

**2. No value**
- {x} has no value yet.
- {x} may have no value yet.

**3. Moved**
- {s} moved on L{n}, so you can't use {s}.
- {s} may have moved on L{n}, so you can't use {s}.
- {s} moved on L{n}, so you can't use {s} until it gets a new value.
- {s} may have moved on L{n}, so you can't use {s} until it gets a new value.

**4. Moved in part**
- {s.part} moved on L{n}, so you can't use {s} as a whole.
- {s.part} may have moved on L{n}, so you can't use {s} as a whole.

**5. Borrowed**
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

**7. Gets a value**
- {x} gets a {T}.
- {x} may get a {T}.
- The caller gets a {T}.
- The caller may get a {T}.
- The result of {f} is a temporary {T}.
- The caller passes a {T} as {x}.

**8. Moves**
- {x} moves to {y}.
- {x} may move to {y}.
- {x} moves into {f}.
- {x} may move into {f}.

**9. Copied**
- {x} is copied to {y}.
- {x} may be copied to {y}.
- {x} is copied into {f}.
- {x} may be copied into {f}.

**10. Reads**
- This line reads {x}.
- This line may read {x}.

**11. Changes**
- This line assigns to {x}.
- This line may assign to {x}.
- This line assigns to {x} through {r}.
- This line may assign to {x} through {r}.

**12. Borrow made**
- {r} borrows {s} immutably|mutably.
- {r} may borrow {s} immutably|mutably.
- {f} borrows {s} immutably|mutably until it returns.
- {f} may borrow {s} immutably|mutably until it returns.
- {r} reborrows {place} immutably|mutably.
- {r} may reborrow {place} immutably|mutably.
- {f} reborrows {place} immutably|mutably until it returns.
- {f} may reborrow {place} immutably|mutably until it returns.

**13. Borrow ends**
- {r} isn't used after this, so the immutable|mutable borrow of {s} ends here.
- {r} isn't used on this branch, so the immutable|mutable borrow of {s} ends here.
- The immutable|mutable borrow of {s} ends here.
- The immutable|mutable borrow of {s} may end here.

**14. Scope ends**
- {x} goes out of scope.
- {x} may go out of scope here.

**15. Dropped**
- Its {T} is dropped here.
- If it does, its {T} is dropped.
- If it still has its value, that is dropped here.
- Its value moved on L{n}, so nothing is dropped here.
- The old value of {x} is dropped here.
- If it does, the old value of {x} is dropped.
- If {x} still has its old value, that is dropped here.

**16. Allowed at all**
- {x} isn't mut, so you can't reassign it or borrow it mutably.
- {x} isn't mut and may already have its value, so you can't assign to it.
- {r} is an immutable reference, so you can only read {place}.
- {place} can't be moved out through {r}.
- {v}[{i}] can't be moved out of {v}.
- {T} has its own Drop, so its parts can't be moved out.

**17. Prepared borrow**
- {f} borrows {v} mutably. Until its arguments are done, {v} can still be read.

**18. Guard**
- Until the guard is done, {x} can't be reassigned or borrowed mutably.

**19. Raw pointer**
- {p} gets a raw pointer to {n}. {n} isn't borrowed by it.

**20. Tied by a signature**
- The signature of {f} ties {r} to {a} and {b}, so both stay borrowed while {r} is used.

**21. Kept by a drop**
- {s} stays borrowed until {g} is dropped on L{n}.

**22. Kept by a lifetime**
- The type of {x} asks for a borrow that lasts for all of {'a}.

**23. Copy or move** (on the variable's name; the maintainer's yes on 24 December)
- {T} isn't Copy, so assigning or passing {x} moves it.
- {T} is Copy, so assigning or passing {x} copies it.
- {x} is a mutable reference, so passing it on moves or reborrows it.

**In front (3 phrases, never a condition):** When ? succeeds|returns early, ... / On each pass, ... / After the last pass, ...

**"May" instead of a condition (the maintainer, 24 December: "I don't think we need guards rewritten in messages ... May move?").** A text never repeats a condition or a pattern of the program. If an event happens on only some of the ways on which its variable's line comes to that row, the sentence takes its form with "may": "x may move to v." An event that happens on all of them has the plain form, also inside a branch: a variable of an arm "goes out of scope" at the arm's end, and v "gets a String" if every way that reaches v brings one. The plain form and its "may" are one sentence in the code with one flag, not two decisions.

## Rules
- **Three things are called a variant; only the third is growth.** A filled-in name is none. A choice between two fixed words (`immutable|mutable`) is none. **Another wording is one, and each has its own line here.**
- Why a kind has more than one: the reader has to conclude something different (is moved / may have moved; until a line / no common line; dropped / perhaps dropped / not dropped). A wording that leads to the same conclusion as another goes.
- **The number may fall. It rises only with the maintainer's yes,** for a kind and for a wording alike.
- The words' crate and this page are compared by a test, line by line. Each round reports which lines occur on our programs and how often; a line that never occurs is looked at.
