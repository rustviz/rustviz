# Everything RustViz can say: 23 kinds, 60 wordings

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
- {s} is borrowed immutably by {r}. Until L{n}, you can read {s} but not change or move it.
- {s} may be borrowed mutably by {r}. Until L{n}, you can't use {s}.
- {s} may be borrowed immutably by {r}. Until L{n}, you can read {s} but not change or move it.
- {s} is borrowed mutably by {r}. You can't use {s} here.
- {s} is borrowed immutably by {r}. You can read {s} here but not change or move it.
- {s} may be borrowed mutably by {r}. You can't use {s} here.
- {s} may be borrowed immutably by {r}. You can read {s} here but not change or move it.

**6. Other path**
- The code beside this belongs to another path.

**7. Gets a value**
- {x} gets a {T}.
- The caller gets a {T}.
- The result of {f} is a temporary {T}.
- The caller passes a {T} as {x}.

**8. Moves**
- {x} moves to {y}.
- {x} moves into {f}.

**9. Copied**
- {x} is copied to {y}.
- {x} is copied into {f}.

**10. Reads**
- This line reads {x}.

**11. Changes**
- This line changes {x}.
- This line changes {x} through {r}.

**12. Borrow made**
- {r} borrows {s} immutably|mutably.
- {f} borrows {s} immutably|mutably until it returns.
- {r} reborrows {place} immutably|mutably.
- {f} reborrows {place} immutably|mutably until it returns.

**13. Borrow ends**
- {r} isn't used after this, so the immutable|mutable borrow of {s} ends here.
- {r} isn't used on this branch, so the immutable|mutable borrow of {s} ends here.
- The immutable|mutable borrow of {s} ends here.

**14. Scope ends**
- {x} goes out of scope.

**15. Dropped**
- Its {T} is dropped here.
- If it still has its value, that is dropped here.
- Its value moved on L{n}, so nothing is dropped here.
- The old value of {x} is dropped here.
- If {x} still has its old value, that is dropped here.

**16. Allowed at all**
- {x} isn't mut, so you can't change it.
- {x} isn't mut and may already have its value, so you can't assign to it.
- {r} is an immutable reference, so you can only read {place}.
- {place} can't be moved out through {r}.
- {v}[{i}] can't be moved out of {v}.
- {T} has its own Drop, so its parts can't be moved out.

**17. Prepared borrow**
- {f} borrows {v} mutably. Until its arguments are done, {v} can still be read.

**18. Guard**
- Until the guard is done, {x} can't be changed.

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

**In front, only where one row holds more than one branch (5):** When {condition} is true|false, ... / In the {arm} arm, ... / When ? succeeds|returns early, ... / On each pass, ... / After the last pass, ...

## Rules
- **Three things are called a variant; only the third is growth.** A filled-in name is none. A choice between two fixed words (`immutable|mutable`) is none. **Another wording is one, and each has its own line here.**
- Why a kind has more than one: the reader has to conclude something different (is moved / may have moved; until a line / no common line; dropped / perhaps dropped / not dropped). A wording that leads to the same conclusion as another goes.
- **The number may fall. It rises only with the maintainer's yes,** for a kind and for a wording alike.
- The words' crate and this page are compared by a test, line by line. Each round reports which lines occur on our programs and how often; a line that never occurs is looked at.
