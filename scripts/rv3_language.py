"""Reader for the student-facing English in a drawing.

Recognize the complete predicate, including its complements. The lexicon
is independent of the V2 fact and template catalogues. A word or an
identifier alone isn't an assertion. The short names on call glyphs and
headers have their own productions. Return the path clause separately
from the action so it can be checked at the participant and row.
"""
from functools import lru_cache
import re


from rv3_words import atoms, clauses, path, pattern


# Use full matches. Lowercasing only the first English word keeps types
# and student identifiers intact in the matched string.
grammar={}


def rules(kind,*forms):
    for form in forms:
        grammar.setdefault(kind,[]).append(re.compile(pattern(form),re.I))


rules("calls",
    r'&(?:@id|\[(?:(?:@id|"[\w ]*")(?:, *(?:@id|"[\w ]*"))*,? *)?\]) becomes a temporary immutable (?:slice|trait-object) reference',
    r"&mut @id becomes a temporary mutable (?:slice|trait-object) reference",
    r"Rust converts &@id to a temporary &(?:dyn @id(?:::@id)*|\[&?@id\])",
    r"Rust converts &mut @id to a temporary &mut (?:dyn @id(?:::@id)*|\[&?@id\])",
    r"On @line, drop borrows @item immutably until return",
    r"Rust uses Deref to coerce &String to &str",
    r"Coercion from &String to &str via Deref",
    r"Rust reborrows @obj @how for (?:field @id of )?element \d+ of the new vector",
    r"@perm reborrow of @obj for (?:field @id of )?vector element \d+",
    r"(?:Element|Field @id of element) \d+ of the new vector holds this reference",
    r"(?:Vector|Field @id of vector) element \d+ holds this reference",
    r"(?:Move|Copy) from (?:the @perm reference in )?@obj to \+",
    r"The (?:closure|function) returns the result of \+",
    r"@obj gets the result of \+@timing",
    r"@obj gets the result of \+(?:, with @fn’s result moved into \+| \(move @fn’s result to \+\))",
    r"The (?:replacement )?String from \+ moves to @obj(?:, reinitializing it)?",
    r"The result of \+(?: with @item)? moves to @obj",
    r"Move from the result of \+(?: with @item)? to @obj(?: as a replacement)?",
    r"@item is initialized again with a move from the result of \+",
    r"@item owns a String from \+ again after the move@req",
    r"@item now owns (?:the replacement|a) String moved from the result of \+@req",
    r"@item gets (?:the replacement|a(?: new)?) String from \+(?: \(moved(?:, requires mut on @item)?\)|@req)",
    r"The result of @fn moves to \+",
    r"\+ reborrows the resulting slice immutably",
    r"Immutable reborrow of the resulting slice for \+",
    r"@item receives @fn’s @perm reference, with the result of \+ moved into @fn",
    r"@item gets @fn’s result \(move the result of \+ to @fn\)",
    r"The copy passed to \+ is the last direct use of @obj",
    r"Last direct use of @obj for \+",
    r"The @kind of @obj ends (?:when the addition finishes|after the addition)",
    r"@obj owns its @type(?: here,)? until (?:it moves|the move) into \+ on @line",
    r"\+ receives a reborrow of @obj’s contents as &str",
    r"Reborrow of @obj’s contents as &str for \+",
    r"Rust borrows @item immutably, then reborrows it for @target",
    r"Immutable borrow of @item, then reborrow for @target",
    r"This borrow is the last direct use of @obj",
    r"@fn’s result goes to @fn",
)

rules("write",
    r"(?:Another write|Write) to @obj",
    r"Another assignment writes a new value to @obj",
    r"@obj initially holds a struct of type @type with \d+ fields?",
    r"@item initially holds an i(?:8|16|32|64|128|size)",
)

rules("track",
    r"Rust stops tracking the reborrow separately",
    r"Tracking of the reborrow ends",
    r"The original borrow continues",
    r"This reborrow ends here",
    r"@item gets @ref by reborrowing &(?:mut )?@item",
    r"@item gets an? @perm reborrow of &(?:mut )?@item@timing",
    r"The gray stretch skips code outside @arm",
    r"This line tracks @item in @arm",
    r"This line shows @item until @item goes out of scope",
    r"The function has finished using @item directly",
    r"The @item column continues until @item goes out of scope",
    r"Body of the closure (?:passed to @fn|on line \d+)",
    r"The _ pattern binds no name",
    r"A temporary value with no variable name",
    r"@item, (?:an? )?(?:@perm(?: reference)?(?: parameter)?|field|parameter|reference)",
    r"@item, @perm static",
    r"No reassignment",
)
rules("state",
    r"Once bound, @item holds &str",
    r"The value for @item is an immutable reference",
    r"Immutable reference for @item",
    r"@item isn’t in scope (?:until the let ends|yet)",
    r"This temporary owns its @type",
    r"Only some paths create this temporary",
    r"Rust won’t let you read @obj here",
    r"This temporary now owns an? @type",
    r"This temporary now holds (?:a tuple with \d+ fields?|an array with \d+ elements?)",
    r"This temporary holds (?:a tuple \(\d+ fields?\)|an array \(\d+ elements?\))",
    r"@item (?:initially )?holds (?:the result of @fn|a (?:u(?:8|16|32|64|128|size)|value of type @type)|@ref to a (?:string literal|slice)|an array with \d+ elements?)",
    r"@item (?:still |now )?owns (?:its|an?) @noun(?: here)?@timing",
    r"@item (?:still |now )?holds (?:its|an?) @noun(?: here)?@timing",
    r"@item (?:still owns its @type|still holds a value) before the paths rejoin",
    r"@item has no value yet",
    r"Rust is still evaluating its initializer",
    r"(?:The new )?@item isn’t in scope (?:yet|until its let ends)",
    r"@item comes into scope after the let on L[1-9]\d*",
    r"@item gets its value when Rust finishes constructing @item",
    r"@item is @ref(?: to @obj)?",
)
rules("move",
    r"Both fields moved out: @id\.0 to @id, @id\.1 to @id",
    r"You can’t use @id or either field after this",
    r"@id\.0 and @id\.1 moved out",
    r"@id and its fields can’t be used",
    r"@id\.@id moved out, so you can’t use @id after this",
    r"@id can’t be used",
)
rules("scope",
    r"Rust hasn’t bound @item yet",
    r"Rust skips binding @item",
    r"@item was in scope but unreadable",
    r"Rust skips binding @item if it’s still evaluating @item’s initializer",
    r"Otherwise @item leaves scope",
    r"Rust skips binding @item if (?:\? returns early during|a return interrupts) @item’s initializer",
    r"Once bound, @item leaves scope (?:when \? returns early|on return)",
    r"(?:Parameter )?@item (?:goes out of scope|leaves scope)(?: (?:when the function returns|on return(?: at @line)?|with @item))?",
    r"(?:Execution leaves this scope|Scope ends|(?:Execution )?returns? at @line) without initializing @item",
    r"(?:The scope for @item ends(?: here)?|End of scope for @item)",
)
rules("drop",
    r"@tag has no fields to drop",
    r"No field of @tag needs dropping",
    r"Rust runs its Drop implementation",
    r"The skipped exit doesn’t drop @item",
    r"@item goes out of scope and Rust drops it",
    r"@item goes out of scope on both paths",
    r"For @id, Rust (?:skips this temporary|drops (?:(?:the @ord field of|field @id of|field number \d+ in) )?this temporary)",
    r"(?:Its )?(?:resource|value) (?:is )?dropped",
    r"Its (?:Rc|Arc) is dropped",
    r"@id\.@id was moved out, so only @id\.@id is dropped",
    r"@id\.@id dropped \(@id\.@id moved out\)",
    r"Nothing is left to drop: @id\.@id moved to @id, and @id\.@id is an? (?:bool|char|[iu](?:size|8|16|32|64|128)|f(?:16|32|64|128))",
    r"Nothing to drop",
    r"Some’s String moved to @id",
    r"On None, the function returned at @line",
    r"(?:The value in )?@obj (?:is )?dropped(?: here)?",
    r"Rust drops @list(?: here)?",
    r"Rust drops @obj(?: here)?",
    r"(?:There is )?[Nn]othing (?:is )?left to drop",
    r"Nothing (?:is )?left to drop from the captured @item on return",
    r"(?:No|The) resource (?:is )?dropped",
    r"Rust checks a drop flag and drops @obj only if it still holds a value",
    r"Rust checks a drop flag and drops @obj only if initialized",
    r"@obj dropped if initialized",
    r"Rust drops the old value in @obj before replacing it",
    r"Old value in @obj dropped",
)
rules("question",
    r"Rust skips this call to @fn",
    r"Rust checks the result of @fn",
    r"This early return is skipped",
    r"This function returns None",
)
rules("state",
    r"@item (?:owns its|holds an?) (?:\[@id; \d+\]|\(@id(?:, @id){1,3}\))",
)
rules("trait",
    r"@obj has a (?:non-)?Copy type",
    r"(?P<copied>(?-i:@item))’s type is Copy, so you can still use (?-i:(?P=copied))",
    r"@item is Copy: still usable",
    r"(?:This (?:@type(?: value)?|tuple|array)|@item) isn’t Copy",
    r"(?:This value’s type|The type of @item|@type) implements Copy(?:, so the copy leaves @item initialized)?",
    r"(?:Its type is Copy|The original stays initialized)",
)
rules("move",
    r"@alternatives may have been moved out",
    r"@obj may have been moved out, so you can’t read it",
    r"Either @obj or @obj (?:was )?moved out",
    r"Both fields of @id\(…\) or both fields of @id\(…\) (?:were )?moved out",
    r"@id\(…\)’s (?:first|second) field or @id\(…\)’s (?:first|second) field moved out, possibly both fields of that variant",
    r"@obj and @obj or @obj(?: and @obj)? may have been moved out",
    r"Possible move of @obj and @obj or @obj(?: and @obj)?",
    r"Possible move of @alternatives",
    r"Both fields of @item’s Some part move out, so you can’t use @item as a whole",
    r"(?:Move|Copy) from @obj(?: to @obj)?",
    r"@obj (?:was |may have been |may have )?moved(?: out)?(?: on an earlier path)?(?:, so you can’t (?:read it here|use @obj as a whole))?",
    r"(?:@id\[\d+\](?: through @id\[\d+\])?, )*@id\[\d+\](?: through @id\[\d+\])?(?:,? and @id\[\d+\](?: through @id\[\d+\])?)? (?:were )?moved out",
    r"@list (?:were |may have been )?moved out",
    r"(?:Part of @obj may have (?:been )?moved(?: out)?|Possible partial move|Possible move of @obj)",
    r"(?:This )?moves (?:the value in )?@obj(?: to @obj)?",
    r"Moving @obj out means you can’t use @obj as a whole",
    r"This temporary’s @id field moved out",
    r"@obj (?:now )?(?:owns|holds) (?:an? |the )?@noun moved from @obj@timing",
    r"The value for @item comes from moving @obj",
    r"@item moves (?:to|into) @call",
    r"@item(?:’s (?:resource|value))? has moved to @obj, so you can’t use @item after this(?: unless you assign it a new value)?",
)
rules("copy",
    r"This copies (?:the value in )?@obj",
    r"@item (?:gets|receives|(?:now )?holds) (?:a copy (?:of|from)|(?:an? |the )?@noun copied from) @obj@timing",
    r"@item (?:gets|receives) a copy",
    r"@item is copied to @obj",
)
rules("receive",
    r"@item (?:receives|gets) (?:an? @noun|the value)(?: from the caller| to @obj)?@timing",
    r"@item (?:gets|receives) (?:the (?:value|result) returned by @call|@call’s result)@timing",
    r"The call to @call supplies this function’s return value",
    r"@call’s result is returned",
    r"@call receives @tag",
    r"The closure receives a value as argument \d+",
)
rules("permission",
    r"@item stays initialized",
    r"It keeps mutable access through @item until @item’s last use",
    r"You can’t use @item after @line, where another closure takes mutable access through @item",
    r"Two closures can’t share that access",
    r"You can’t use (?:this value of )?@item after (?:@id|(?:e?print(?:ln)?)!|the move|the assignment|the (?:im)?mutable borrow of @item) on @line",
    r"That would keep @item @how borrowed(?: across (?:the (?:call|move|assignment)|that (?:im)?mutable borrow))?",
    r"You can read @item, but can’t move, reassign or mutably borrow it",
    r"You can read or copy @item",
    r"No reassignment or mutable borrow",
)
rules("drop",
    r"Rust drops this iterator once, on early exit or when next\(\) returns None",
    r"One iterator drop on early exit or when next\(\) returns None",
)
rules("borrow",
    r"The signature keeps @item @how borrowed for @item",
    r"Rust keeps @item @how borrowed for uses of @list",
    r"@list (?:keeps|keep) @item @how borrowed",
    r"Even after the write to @item, Rust keeps @item @how borrowed for @item",
    r"The write to @item leaves @item @how borrowed for @item",
)
rules("permission",
    r"(?:(?:You )?can |)(?:read, (?:copy, )?borrow(?:, change)? or (?:move|change)|(?:read|borrow|move|change)) (?:@obj|it)(?: here)?",
    r"@item mutably borrows the String in @item\.0 or @item\.1",
    r"@item borrows from @item\.0 or @item\.1 mutably",
    r"You can’t use @item as a whole during this borrow",
    r"No whole-@item use",
    r"You can still read @list",
    r"@list still usable",
    r"(?:No whole use of @obj|No read (?:here|there)|Unusable|No direct (?:access|use)(?: to @obj)?)",
    r"You can’t (?:read|use|move|reassign|change|assign to|access) @obj(?: here| as a whole| directly(?: here)?)?",
    r"You can read @obj, but can’t (?:move it, )?(?:assign to it|change it) or borrow it mutably",
    r"(?:While|During) (?:the |an? )?@kind of @obj(?: from @line)?(?: lasts)?, you can’t (?:move @obj, )?(?:change it|assign to it) or borrow it mutably",
    r"@obj is read-only (?:while borrowed through @list|during the immutable borrow)",
    r"This borrow allows (?:reads and calls|reads, copies and calls) through &@obj",
    r"(?:Reads and calls|Reads, copies and calls) through &@obj (?:are )?allowed",
    r"You can’t move @obj, assign to it or borrow it mutably",
    r"You can’t assign to @obj or borrow it mutably",
    r"No move, assignment or mutable borrow",
    r"Copies allowed", r"No assignment or mutable borrow",
)
rules("borrow",
    r"Rust borrows @obj immutably until it forms the (?:first|second) raw pointer for @call",
    r"@obj borrowed immutably until the (?:first|second) raw pointer for @call is ready",
    r"@obj is (?:(?:@how borrowed)|borrowed @how)(?: through @list)?",
    r"@obj borrowed(?: for @call)? \(@perm\)",
    r"@call (?:re)?borrows @obj @how(?: (?:as @item|for formatting))?(?: \(requires mut on @item\))?(?: until the call returns)?",
    r"@kind of @obj(?: for @call)?",
    r"(?:The |An? )?@kind of @obj starts here",
    r"The immutable reference @item keeps (?:the mutable borrow of @obj active|@obj mutably borrowed)",
    r"@item (?:receives|gets) @ref to @obj",
)
rules("end",
    r"The immutable borrow of @obj(?: created for @obj)? ends as Rust (?:forms|uses @obj to form) the (?:first|second) raw pointer for @call",
    r"The immutable borrow of @obj(?: created for @obj)? ends at the (?:first|second) raw pointer(?: from @obj)? for @call",
    r"The immutable borrow of @item for the call to @fn ends(?: here| when @call returns| on return(?: in @fn| from @call)?)?",
    r"The immutable borrow of @obj from @line ends (?:when @call returns|on return from @call)",
    r"(?:The )?@kind of @obj ends (?:when @call returns|on return (?:in|from) @call|after this step|here)",
    r"(?:The )?@kind of @obj ends",
    r"This (?:re)?borrow ends here(?: if \? fails)?",
)
rules("use",
    r"The last direct use of (?:the (?:current )?reference in )?@obj forms the (?:first|second) raw pointer for @call",
    r"Last direct use of (?:the (?:current )?reference in )?@obj for the (?:first|second) raw pointer for @call",
    r"(?:This is the )?last direct use of (?:the (?:current )?reference in )?@obj",
    r"(?:This is the )?last direct use of the current reference in @obj before reassignment",
    r"This is @obj’s last direct use",
)
rules("diverge",r"This call panics",r"It never returns a value")

rules("receive",
    r"@item (?:now )?(?:owns|holds) (?:an? (?:new )?(?:@type|tuple|struct|array)|the @tag variant)(?: with \d+ (?:fields?|elements?)| \(\d+ (?:fields?|elements?)\))@timing",
    r"@item (?:now )?owns the (?:new )?@type and its \d+ elements?",
    r"@item owns a new @type",
    r"(?:This )?call to @call produces a temporary @noun",
    r"@call returns a temporary @noun",
    r"@obj (?:receives|gets) @value@timing",
    r"Store @value in @obj",
    r"This provides @value for @obj",
    r"@value supplies @obj",
    r"@item shadows @item",
    r"It’s a new @perm variable named @item, declared on line \d+",
)
rules("move",
    r"(?:The value returned by|The result of) @call moves (?:to|into) @obj",
    r"@obj gets (?:an? )?@noun from @call \(moved\)",
    r"@obj(?:’s (?:resource|value))? (?:has )?moved(?: (?:into|to) @obj)?",
    r"@obj (?:is )?moved from @obj",
    r"@obj (?:moves|goes) (?:to|into) @obj",
    r"(?:Move|Copy) (?:from )?@obj (?:to|into) @obj",
    r"This moves (?:the value (?:in|from) )?@obj into (?:a temporary|@obj)",
    r"The move carries @obj into @obj",r"@obj carried into @obj by move",
)
rules("copy",r"This test copies @obj",r"It doesn’t move it")
rules("permission",
    r"Unusable until reassigned",
    r"Only some incoming paths leave it initialized, so you can’t read it",
    r"@obj isn’t initialized on every path because of a possible move",
    r"You can’t use @obj until you assign it a new value",
    r"You can read @obj, but you can’t (?:move it, )?assign to it or borrow it mutably",
    r"You can(?:’t)? (?:read and change|read|access|change|use) @obj through @obj",
    r"During @obj’s @kind(?: from @line)?, you can’t @deny",
    r"While the @kind of @obj(?: in @obj)?(?: from @line)? lasts, you can’t @deny",
    r"While @obj is borrowed @how through @obj, you can’t @deny",
    r"While @obj(?: and @obj are| is) mutably borrowed, you can’t use (?:either|@obj) through @obj or borrow the whole target",
    r"Mutable borrows of @obj and @obj",
    r"No use of (?:either|@obj) through @obj or borrow of the whole target",
    r"Through @obj, you can’t use mutably borrowed @obj, assign to immutably borrowed @obj or borrow the whole target",
    r"Through @obj, no use of mutably borrowed @obj, assignment to immutably borrowed @obj or borrow of the whole target",
    r"(?:Before|After the assignment on) @line, (?:you can still read @list|@list still usable)",
)
rules("borrow",
    r"(?:The )?@kind of @obj starts here \(requires mut on @item\)",
    r"@obj borrowed(?: for @obj)? \(@perm, requires mut on @item\)",
    r"@kind of @obj (?:through|for) @obj(?: \(requires mut on @item\))?(?: until return)?",
    r"@obj receives @ref to @obj \(requires mut on @item\)",
    r"@obj receives an? @kind of @obj",
    r"(?:The @kind of @obj|@obj’s @kind) reaches (?:this|the) test(?:, before the paths split)?",
    r"The call takes @ref to the closure in @item",
)
rules("end",
    r"(?:The )?@kind (?:of|through) @obj(?: created for @item)? ends(?: when @call returns| on return from @call| here)?",
)
rules("use",
    r"(?:There are n|N)o (?:further|more) direct uses? of (?:this|the current) reference in @item",
    r"This is the last direct use of the caller’s reference in @item",
    r"(?:This (?:re)?borrow is the )?last direct use of (?:parameter )?@obj(?: for this (?:re)?borrow| on both paths)?",
    r"This function finishes using @item directly by the end of either branch",
    r"The function never uses the reference it puts in @item",
    r"The returned reference in @item goes unused",
)
rules("drop",
    r"Rust drops @obj only if it still holds a value",
    r"Rust drops @obj here if @item is @id",
    r"Rust runs the Box destructor for @obj here",
    r"Rust frees the Box allocation for @obj without dropping its contents",
    r"The contents of @obj aren’t dropped", r"No drop of @obj’s contents",
    r"Rust drops the Box for @obj without dropping its contents",
    r"Only the Box is dropped",
    r"Box destructor for @obj runs",
    r"Only the Box allocation for @obj is freed",
)

rules("track",
    r"The loop (?:gets its items from this iterator|receives its iterator)",
    r"@item is (?:a field of the value behind|reached through) the @perm reference @item",
    r"@item(?:,| is) (?:an? )?@perm (?:variable|reference)(?: named @id)?",
    r"@item(?:,| is) (?:an? )?reference parameter",
    r"This temporary (?:has|holds) an? @type",
)
rules("state",
    r"@item (?:now )?owns (?:@tag\(@type\)|the Vec that vec! creates|the vec! result)@timing",
    r"@obj owns its @type (?:here, until it moves|until the move) (?:to|into) @obj on @line",
    r"@item (?:now )?holds (?:an? )?(?:immutable reference to a )?string literal@timing",
    r"@item (?:now )?(?:holds|owns) (?:an? )?@type with \d+ (?:elements|fields)",
)
rules("scope",
    r"The scope for @obj ends",
    r"@obj (?:goes out of scope|leaves scope) on return at @line(?: or @line)+",
)
rules("copy",
    r"The assignment to @obj uses that value",
    r"This assignment writes a new value to @obj",
    r"@obj is a copy of @obj",
)
rules("move",
    r"(?:All|Both) (?:fields|elements) moved(?: out of @obj)?",
    r"@obj (?:were )?moved out",
    r"Moving @obj carries the value from @obj into @obj",
    r"The value from @obj goes to @obj with @obj",
    r"Neither @item nor any of its fields can be used as a value",
    r"@obj moves into a temporary for @obj",
    r"@type isn’t Copy, so @obj(?:’s value)? moves to @obj",
    r"@obj receives @fn’s return value, with @obj moved into @fn",
    r"@obj gets @fn’s result \(move @obj to @fn\)",
    r"@obj now owns the replacement @type moved from @obj@req",
    r"@obj owns the replacement @type moved from @obj@req",
    r"@obj gets the replacement @type from @fn \(moved(?:, requires mut on @item)?\)",
    r"@obj’s resource moved to @obj",
    r"@obj’s (?:resource|value) has moved to @obj, so you can’t use it after this(?: unless you assign it a new value)?",
)
rules("receive",
    r"(?:The )?@fn result for @obj (?:goes|moves) to @call",
    r"Transfer of @fn’s result for @obj to @call",
    r"@obj gets @fn’s result",
    r"@obj gets an? (?:@perm )?reborrow of @obj",
    r"@obj receives an? constant",
    r"A constant goes into @obj",
    r"@obj takes a copy of @obj",
    r"@obj receives the value returned by @call",
    r"@fn borrows @obj @how, as a slice@req",
    r"\? returns @tag(?: to the caller)?",
)
rules("borrow",
    r"@obj is @how borrowed here",
    r"@obj (?:re)?borrowed",
    r"@call (?:re)?borrows @obj @how for @obj",
    r"@call compares @obj by immutable reference on the (?:left|right)",
    r"The guard’s @kind of @obj for @item prevents reassignment",
    r"The guard’s immutable borrow of @obj for @item ends(?: here)? on both paths",
    r"The guard borrows @obj @how for @item, preventing reassignment",
    r"@obj borrowed for @obj \(@perm\)",
    r"(?:An? )?@kind from @line",
    r"@obj (?:stays|is) borrowed through @item’s last direct use",
    r"Rust keeps @obj borrowed through the last direct use of @item",
    r"(?:The )?@kind of @obj continues through @item",
)
rules("reserve",
    r"The call needs a mutable reference to @obj@req",
    r"The call needs mutable access to @obj@req",
    r"The slice needs (?:a mutable borrow of|mutable access to) @obj@req",
)
rules("end",
    r"The checker stops tracking @line’s possible mutable borrow of @obj(?: created for @item)? here",
    r"Tracking ends for @line’s possible mutable borrow of @obj(?: created for @item)?",
    r"The checker stops tracking a possible @kind of @obj(?: created for @item)? here",
    r"A possible @kind of @obj(?: created for @item)? ends",
    r"(?:The )?@kind of @obj(?: (?:created|used) for @item)? ends(?: here| on return in @call| when @call returns)?(?: on both paths)?",
    r"The @kind of @obj ends for @id and continues for @id",
    r"At the test on @line, the @kind of @obj ends for None",
    r"For Some it lasts past that test",
    r"The @kind of @obj ends when the comparison @item [=<>!]+ @item finishes",
)
rules("permission",
    r"Only some incoming paths leave @obj fully initialized, so you can’t use it as a whole",
    r"@obj isn’t (?:fully )?initialized on every path",
    r"(?:No value left to read|No whole use|Read-only here|Direct access blocked|Allocation still owned)",
    r"@obj may have no value(?: here)?",
    r"You can’t use @obj after this",
    r"You can’t read @obj, but it still owns its allocation",
    r"You can’t read @obj, but you still own the Box", r"You still own the Box",
    r"During @line’s @kind of @obj, you can’t @deny",
    r"While the @kind lasts, you can’t (?:access|change) the borrowed value through @item",
)
rules("use",
    r"No further direct use of (?:the reference parameter )?@item(?: (?:is needed|once this reborrow ends))?",
    r"Indirect uses count separately",
    r"By the end of this reborrow, the function has finished using parameter @item directly",
)
rules("lifetime",
    r"In @fn’s signature, (?:the receiver|@id) \(from @obj\) shares a lifetime with the return type",
    r"@fn ties (?:the receiver|@id) \(from @obj\) to its result by lifetime",
)
rules("drop",
    r"(?:This write runs n|N)o destructor for @obj",r"No destructor runs for @obj here",r"No drop of @obj",
    r"Rust drops (?:the remaining )?initialized parts of @obj separately",
    r"Initialized parts of @obj dropped",
    r"Rust checks the variant of @obj to decide what to drop",
    r"Rust checks the variant of @obj",
    r"No @type left to drop",
    r"Rust checks a drop flag before dropping @obj",
    r"@obj dropped only if its flag is set",
    r"Any @type it held was moved out, so nothing is dropped",
)

rules("permission",
    r"At the @fn call, the @kind of @obj blocks direct access until it ends",
    r"No access through @obj",
    r"You can’t read it until it has a value",
    r"You can’t (?:move it, )?change it or borrow it mutably until that borrow ends",
)
rules("borrow",
    r"@kind of @obj at the @fn call",
    r"This call borrows @obj @how@req",
    r"Rust uses a temporary @perm reference to access @obj",
    r"Temporary @perm reference for @obj",
)
rules("track", r"This line skips code outside @arm",
      r"This path skips the (?:if body|else branch|loop body|right operand)")
rules("capture",r"(?:The closure in )?@obj captures @ref to @obj")
rules("state",
    r"@obj (?:now holds|gets) the @noun copied through the iterator’s next reference",
    r"@obj (?:now holds|now owns|gets) the @noun (?:moved|copied) from (?:the @ord field of )?the pair’s @ord field",
    r"@obj (?:now holds|gets) a copy of the iterator’s next @noun",
    r"@obj (?:now owns|gets) the String moved from the iterator’s next item",
    r"@obj (?:now holds|gets) a copy from the iterator’s next item",
    r"@obj now holds @ref received from @fn’s result",
    r"@obj gets @ref from @fn \(received\)",
    r"@obj (?:now )?holds a struct of type @type (?:with \d+ fields?|\(\d+ fields?\))",
    r"The loop holds (?:this iterator between iterations|its iterator here)",
)
rules("move",
    r"Move @obj for @obj",
    r"Move from @fn’s result for @item to @fn",
    r"The (?:replacement @type|value) returned by @fn moves to @obj",
    r"Move from @fn’s result to @obj as a replacement",
    r"Contents were moved out of @obj",
    r"It doesn’t move @obj",
)
rules("use",
    r"Borrowing the reference slot is the last direct use of parameter @obj",
    r"(?:This function returns without using the caller’s reference in @obj|@obj isn’t used)",
    r"This test reads @obj by copying it",
)
rules("store",r"@obj is written here")
rules("return",
    r"(?:The return value gets|This function returns) @ref by reborrowing (?:&(?:mut )?)?@obj",
    r"The function returns a @perm reborrow of (?:&(?:mut )?)?@obj",
)
rules("drop",
    r"Rust forbids calling Drop::drop directly",
    r"Rust drops @obj (?:only )?if its drop flag is set",
    r"Rust drops @obj here if @item is @tag",
)

rules("state",
    r"The hidden @obj still holds a value",
    r"@item (?:now )?owns the replacement @noun@req",
    r"(?:@item|This iterator) (?:now )?owns (?:its|an?) (?:new )?@noun(?: again after the move)?@req",
    r"@item (?:now )?holds the @noun that @fn creates@timing",
    r"@item owns the @fn result@timing",r"This temporary holds @fn’s result",
    r"@obj (?:now holds|gets) the @perm reference (?:moved|copied) from the iterator’s next item",
)
rules("borrow",
    r"Either @fn or @fn borrows @obj @how",
    r"@kind of @obj for @fn or @fn",
    r"@obj is borrowed \(@perm\)",
    r"@obj (?:re)?borrowed in @item",
    r"@line’s @kind of @obj (?:can reach here|may still count)",
    r"(?:This stores @ref to @obj in @obj|Borrow of @obj for @obj)",
    r"(?:The )?@call (?:re)?borrows (?:&(?:mut )?)?@obj @how for @item",
)
rules("end",
    r"(?:The )?@kind of @obj(?: for (?:@item|formatting))? ends (?:when the (?:method|call in @fn) returns|on method return|on return in @fn)",
    r"The @kind of @obj ends with (?:the reference stored in )?@item unused",
    r'The @kind of @obj ends if "[a-zA-Z0-9_]{0,24}" matches and continues to the comparison with "[a-zA-Z0-9_]{0,24}" otherwise',
    r'The @kind of @obj ends when the comparison with "[a-zA-Z0-9_]{0,24}" returns',
    r"The @kind of @obj ends when the comparison is (?:true|false) and continues when the comparison is (?:true|false)",
    r"The @kind of @obj \((?:the value in )?@obj\) ends(?: here)?",
    r"The @kind (?:of|through) @obj ends (?:when the comparison @item [!=<>]+ @item finishes|after the comparison @item [!=<>]+ @item)",
)
rules("shadow",r"This let creates @item, a new binding that shadows @item",r"@item is a new binding")
rules("track",r"The temporary iterator used by the loop",r"@item stays on the diagram past the last direct use of @item")
rules("use",
    r"This function needs no more direct uses of the reference originally passed as @item",
    r"No more direct uses of the incoming reference in @item",
    r"The function won’t use @item directly after either branch",
)
rules("drop",
    r"Rust checks which parts of @obj still need dropping",
    r"Only initialized parts of @obj are dropped",
)
rules("move",
    r"Contents may have been moved out of @obj",
    r"Move from @obj to the (?:for loop|(?:closure|FnOnce) call)",
    r"Move from the iterator item to @obj",
    r"Old location empty",
    r"Moving the whole value carries the result of @call into @obj",
    r"The result of @call goes to @obj with the whole value",
    r"The result of @fn moves to (?:argument \d+ of @fn|the for loop)",
    r"Move from @fn’s result to argument \d+ of @fn",
    r"The result of a call in @id! moves to argument \d+ of @id",
    r"Move from a call in @id!’s result to argument \d+ of @id",
    r"The value extracted by \? moves to @obj, leaving its old location empty",
    r"@obj receives ownership of the payload from @call’s result",
    r"@obj (?:receives|gets) the @perm reference moved from (?:the @ord field of |field @id of ){0,3}(?:the payload|field @id|the @ord field) of @call’s result",
    r"@fn takes ownership of @fn’s result for @obj",
)
rules("permission",
    r"You can read or copy @obj, but (?:you )?can’t assign to it or borrow it mutably",
    r"(?:While it lasts, |During it, |Until then )?[Yy]ou can’t (?:move it, )?change it or borrow it mutably(?: during @line’s @kind)?",
    r"While the @kind (?:in @item |from @line |in @item from @line )lasts, you can’t @deny",
    r"While the @kind in @item(?: from @line)? lasts, you can’t access the borrowed value through @obj",
    r"No (?:access|writes) through @obj while it lasts",
    r"You can’t use @obj (?:directly during the borrow|until this assignment gives it a new value|as a whole here)",
    r"No direct access during the borrow",r"Unusable until this assignment restores it",
    r"You can read through @obj, but (?:you )?can’t (?:change @obj through it|write through it)",
    r"No use of @obj as a whole",r"A possible move of @obj prevents reading @obj",
)
rules("lifetime",
    r"The reborrow’s lifetime continues",
    r"In @fn’s signature, @item shares a lifetime with the return type",
    r"@fn ties @item to its result by lifetime",
)
rules("receive",
    r"@obj receives the @perm reference returned by @fn@timing",
    r"@fn supplies the @type for @obj",
    r"@item receives @fn’s return value, with @obj moved into @obj",
    r"@item gets @fn’s result \(move @obj to @obj\)",
    r"(?:This converts|Convert) the result of @fn to @type for @item",
    r"@obj receives field @id of the result of @fn",
    r"(?:Store field @id of|This assignment moves field @id of) the result of @fn (?:in|to) @item",
    r"This supplies the value moved from @obj for @obj before the let finishes",
    r"The value moved from @obj prepared for @obj",
)
rules("capture",
    r"The closure borrows @obj @how and is passed to @call@req",
    r"@call receives a closure that borrows @obj @how@req",
)
rules("return",
    r"The function returns an? @perm reborrow",
    r"This function takes @ref to @obj and returns an? @perm reborrow",
)
rules("copy",
    r"The \? operator receives a copy of @obj", r"Pass a copy of @obj to the \? operator",
    r"@item gets a copy of @item",
)
rules("write",r"This writes a new value to @obj through @obj",r"@obj is updated through @obj")

rules("borrow",
    r'The (?:comparison with "[^"\n]*", if reached,|test against "[^"\n]*") reborrows @call’s result',
    r"(?:@obj (?:now holds|gets)|This gives @obj) @ref (?:into|to) @obj@timing",
    r"@obj (?:now holds|gets) an? @perm reborrow through @item",
    r"@obj is borrowed through @item",
    r"The call takes @ref to the closure in @item@req",
    r"@item borrowed for the call \(@perm, requires mut on @item\)",
    r"Rust accounts for @line’s @kind of @obj",
    r"(?:Rust reborrows @obj @how for|@kind of @obj for) the conversion",
    r"The (?:left|right) operand reborrows it",
    r"This stores @ref to @obj from index \d+ onward in @obj",
    r"Borrow of @obj from index \d+ onward for @obj",
)
rules("return",
    r"\? returns an error to the caller",
    r"\? moves the error into the (?:Err returned to the caller|returned Err)",
    r"@obj gets @ref by reborrowing @fn’s result",
    r"Rust calls @fn on @obj and gets @ref to @type",
    r"@fn on @obj returns @ref to @type",
    r"The caller receives ownership of @obj on return",r"Give the caller ownership of @obj",
)
rules("move",
    r"The @noun returned by @fn moves to @obj, reinitializing it",
    r"@obj is initialized again with a move from @obj",
    r"@obj (?:now holds|gets) (?:a |the )?@noun moved from (?:the iterator’s next item|@obj)",
    r"@obj owns a @type from @call again after the move@req",
    r"@obj again owns a String from @call@req",
    r"@obj gets a new @type from @call@req",
    r"The value extracted by \? moves, leaving its old location empty",
    r"Moving the whole value carries @value into @obj",
    r"@value goes to @obj with the whole value",
    r"Any @type in @item was moved out",
)
rules("receive",
    r"This provides the success value from \? for @obj",
    r"The success value from \? supplies @obj",
    r"@obj (?:now )?(?:holds|owns) the @tag variant with \d+ fields? from constants",
    r"(?:The \? operator receives @value|Pass @value to the \? operator)",
    r"@item (?:now )?(?:owns|holds) an? @noun with @item (?:set by|from) the @fn expression",
    r"(?:The result of @call goes|Transfer of @call’s result) to the \? operator",
    r"@obj receives the value from @obj",r"Store the value from @obj in @obj",
)
rules("end",
    r"The @kind of @obj used for @obj ends (?:when @call returns|on return from @call)",
    r"The @kind of @obj from @line ends on this branch",
    r"@line’s @kind of @obj ends here",
    r"The @kind through @item ends (?:on return in @fn|when the call in @fn returns)",
)
rules("copy",r"Copy from the iterator item to @obj")
rules("use",
    r"The function returns without using the (?:incoming )?reference in @item",
    r"(?:This function needs no further direct use|No more direct uses) of @item or @item",
)
rules("drop",
    r"Rust drops the old element of @item before storing the new one",
    r"Drop the old element of @item before replacing it",
    r"Rust drops the initialized fields of @obj separately",r"Initialized fields of @obj dropped",
    r"@obj’s (?:resource|value) is dropped when the function returns",r"@obj dropped on return",
    r"For @tag, Rust drops the payload only if its flag is set",
    r"@obj (?:is )?dropped during (?:unwind )?cleanup",
    r"There’s nothing left in @obj to drop",
    r"@obj has no @noun left to drop",
)
rules("diverge",r"The other branch diverges(?: and cannot reach this borrow)?")
rules("permission",
    r"While @obj is borrowed @how, you can’t @deny",
    r"You can’t read it until it’s definitely initialized again",r"No read until it has a value again",
)
rules("lifetime",
    r"In @fn’s signature, both parameters \(from @list\) share a lifetime with the return type",
    r"@fn ties both inputs \(from @list\) to its result by lifetime",
)

rules("move",
    r"The @fn result for @obj (?:moves|goes|is copied) to @target",
    r"(?:Move from|Copy from|Transfer of) @fn’s result for @obj to @target",
    r"(?:The result of @fn moves|Move from @fn’s result) to the \? operator",
    r"Moving the whole value carries @piece into @obj",
    r"@piece goes to @obj with the whole value",
    r"Move from @obj to the closure passed to @fn",
    r"Rust moves @obj",
)
rules("receive",
    r"@fn receives @tag \{ … \}",
    r"@fn receives @tag(?: \{ … \})? as argument \d+",
    r"This prepares the result of @fn in a temporary",
    r"The result of @fn prepared in a temporary for @obj",
    r"The caller passes an? @noun as parameter \d+",
    r"Parameter \d+ receives an? @noun",
    r"@obj receives @fn’s @perm reference, with @obj (?:moved into|passed to|copied into) @target",
    r"@obj gets @fn’s result \((?:pass|copy) @obj to @target\)",
    r"This temporary receives the value returned by @fn for @fn to borrow @how",
    r"@type implements Copy, so the copy leaves @obj initialized",
)
rules("permission",
    r"During @line’s @kind(?: through @obj)?, you can’t (?:change|access) the same value through the original (?:reference|@item)",
    r"Until then you can’t use it directly",
    r"You can’t reassign @obj during the guard",
    r"@line needs (?:to borrow @obj mutably|mutable access to @obj)",
    r"You can’t (?:move it, )?change it or borrow it mutably here",
    r"As this branch starts, @line’s @kind of @obj means you can’t (?:move it, )?change it or borrow it mutably",
    r"You can read parameter \d+ through @obj",
)
rules("borrow",
    r"@kind of @obj for @call@req until return",
    r"Rust takes @ref to @obj for this loop’s iterator",
    r"Iteration borrows @obj \(@perm\)",
    r"The @fn call takes @ref to @obj", r"@obj borrowed for the @fn call \(@perm\)",
    r"Rust takes @ref to @obj and passes an? @kind to @target",
    r"@obj borrowed \(@perm\), then reborrowed for @target \(@perm\)",
    r"The reference in @obj points to the result of @fn in a temporary",
    r"@item refers to the result of @fn in a temporary",
    r"@target receives an? @kind of @fn’s result for @obj",
    r"@kind of @fn’s result for @obj for @target",
    r"@target reborrows @fn’s result @how",
    r"@kind of @fn’s result for @target",
    r"@obj (?:gets|holds) @ref to (?:the (?:value|String) in @item’s @tag variant|the next element of @obj)",
    r"@obj starts this branch borrowed",
    r"@fn borrows @obj @how and copies (?:its value for )?the @side operand",
    r"@fn uses @ref to @fn’s result for formatting",
    r"Format through @ref to @fn’s result in @fn",
    r"The guard borrows @obj immutably",r"The guard’s immutable borrow prevents reassigning @obj",
    r"@fn borrows @fn’s temporary result @how",
    r"Rust borrows (?:this|the) guard @how",
    r"@fn borrows this temporary immutably until the call returns",
    r"@fn borrows it immutably for the call",
    r"@fn borrows this temporary mutably until the call returns",
    r"@fn borrows (?:this temporary’s @id field|(?:(?:field @id of|field number \d+ in|the @ord field of) ){1,4}this temporary) @how (?:until the call returns|for the call)",
    r"next borrows (?:the @item|@fn’s) iterator mutably until it returns",
    r"(?:find|nth|position) borrows (?:the @item|@fn’s) iterator mutably until it returns",
    r"next borrows @item mutably until returning",
    r"next returns Some\(item\) or None",
    r"next returns Some or None",
    r"Move next’s result into @fn for @obj’s mutable reference",
    r"The borrow starts with @fn and ends when @fn returns",
    r"It lasts for the @fn call",
    r"@fn borrows @fn’s result immutably for the call",
    r"@fn receives @ref to this temporary",
    r"@fn borrows it mutably for the call",
    r"@fn borrows it @how until assert_(?:eq|ne)! succeeds",
    r"This borrow ends when assert_(?:eq|ne)! succeeds",
    r"@obj is @ref to parameter \d+",
)
rules("end",
    r"(?:That|This) (?:re)?borrow ends when @call returns",
    r"The @kind of @obj used for @target ends on return in @fn",
    r"The @kind (?:created|made) for @item ends (?:when @call returns|on return (?:in|from) @call)",
    r"The @kind of @obj for @item ends(?: here)?",
    r"Rust stops tracking this loan through @obj when it goes out of scope",
    r"Loan tracking through @obj ends",
    r"The inferred lifetime of @line’s @kind through @obj ends here",
    r"The @kind of @obj and its @kind end(?: here)?",
    r"The @kind of @obj ends (?:when Rust drops the @type guard|at the @type drop)",
)
rules("lifetime",
    r"In @fn’s signature, the receiver shares a lifetime with the return type",
    r"@fn ties the receiver to its result by lifetime",
)
rules("write",r"This assignment writes a new @perm reference to @obj")
rules("drop",
    r"The @tag variant of @obj has nothing left to drop",r"Nothing to drop in @obj’s @tag variant",
    r"Rust checks @obj’s variant",
    r"Rust drops the temporary @type guard here",r"The @type guard is dropped",
    r"Rust skips @obj and drops the remaining initialized fields",r"Initialized fields dropped, skipping @obj",
    r"(?:The )?remaining fields of @obj (?:are )?dropped",
    r"The value in parameter \d+ is dropped here",
    r"Inside @call, Rust drops parameter \d+ here",
)
rules("use",
    r"This function returns without using the caller’s reference in parameter \d+",
    r"parameter \d+ isn’t used",
)
rules("state",
    r"Every path that repeats the loop leaves @obj initialized for the next iteration",
    r"@obj is initialized going into the next iteration",
)
rules("return",
    r"The caller receives a copy of @obj on return",r"Give the caller a copy of @obj",
    r"The caller gets the @id, computed with a copy of @obj",
    r"The return value is the @id using a copy of @obj",
)

rules("borrow",
    r"Rust keeps @list borrowed through the last direct use of @item",
    r"@list stay borrowed through @item’s last direct use",
    r"This provides @ref to @obj for the @fn message",r"@ref to @obj supplies the @fn message",
    r"(?:Rust borrows|Borrow) @obj @how for a reborrow into the @fn message",
    r"@fn borrows @obj @how and reborrows it for the @side operand of the comparison",
    r"The @side input to the @fn comparison receives an? @perm reborrow of @obj",
    r"The @side input gets an? @perm reborrow of @obj",
    r"Rust reborrows @obj through the temporary @perm reference",
    r"The temporary reborrows @obj @how",
    r"Rust (?:re)?borrows @obj @how to dereference it",
    r"@fn (?:re)?borrows @fn’s result for @obj @how",
    r"Rust checks @line’s @kind of @obj even here",
    r"Rust still counts @line’s @kind of @obj",
    r"@fn (?:re)?borrows (?:\*?@item\(\)|the value behind @obj) @how(?: until the call returns)?",
    r"@kind of (?:\*?@item\(\)|the value behind @obj) for @fn(?: until return)?",
    r"(?:Rust moves the success value of \? and reborrows|Move the success value of \? and reborrow) through it @how for @target",
    r"(?:This function returns|Return) @ref into @obj",
)
rules("end",
    r"The lifetime Rust inferred for the @kind through @item on @line ends here",
    r"That borrow ends after the write",
    r"Both borrows end when @fn returns",
    r"Reassigning @item ends tracking of this loan through the old reference",
    r"Tracking through the old @item ends",
    r"The @kind of @obj and its @kind end (?:when @call returns|on return from @call)",
    r"Its lifetime continues",
    r"The @kind of @obj ends when @test and continues when @test",
    r"It continues into the (?:first )?arm if the guard succeeds",
    r"The @kind created for @item ends here",
)
rules("receive",
    r"The caller passes an? @noun as argument \d+",
    r"@item receives @fn’s return value, with another @fn result moved into @fn",
    r"@item gets @fn’s result \(move another @fn result to @fn\)",
    r"@obj receives the success value from \?",r"Store the success value from \? in @obj",
    r"@item receives the value returned by @call, called with a closure that captures nothing",
    r"@item gets the result of calling @call with a noncapturing closure",
)
rules("move",
    r"This restores @obj with the value moved out of it",
    r"The original value moves back into @obj",
    r"The (?:new|inner) @type moves into @tag, which (?:is passed to|moves into the outer) @fn",
    r"The Box::new result moves into the (?:first|second) field of @tag, which is passed to Box::new",
    r"(?:This moves @obj|@obj moved) out for reuse in the assignment",
    r"This moves @obj to @obj",
    r"Moving the whole value puts the original value back in @obj",
    r"The original value returns to @obj with the whole value",
    r"Its value goes to @obj",
)
rules("state",r"@obj (?:now holds the assigned value|gets its value)",r"@obj now points to @obj")
rules("copy",
    r"This copies @obj to the return value",
    r"@item gets a copy of the pair’s @ord field",r"Copy the pair’s @ord field into @item",
    r"This prepares a copy of @obj for @obj before binding",r"@obj gets a copy of @obj at binding",
)
rules("drop",
    r"Parameter \d+ dropped",r"There’s no @tag field \d+ left to drop in @obj",
    r"@obj is @tag here, so there’s no payload to drop",
)
rules("write",
    r"This assignment changes @obj and requires mut on @item",
    r"Update @obj@req",r"Writing through @obj makes @obj point to @obj",
    r"(?:This assignment changes|Write to) an element of @obj",
)
rules("use",
    r"The function needs no further direct use of the reference originally passed as @item",
    r"Last direct use of the incoming reference in @item",
)
rules("return",
    r"This function returns the @type that @fn builds",r"The formatted @type is returned",
    r"This returns the @id, computed using a copy of @obj",
    r"The function returns the @id using a copy of @obj",
)
rules("permission",
    r"You can’t change it then",r"You can’t (?:change|use|access) @obj through @obj while that borrow lasts",
    r"While it lasts, you can’t use it directly",
    r"You can’t (?:move it, )?change it or borrow it mutably during it",
    r"While it counts, you can’t (?:move it, )?change it or borrow it mutably",
    r"You can’t use it directly during @line’s @kind",
    r"While @line’s @kind of @obj lasts, you can’t (?:(?:move it, )?(?:assign to it|change it) or borrow it mutably|use it directly)",
    r"During @obj’s @kind, you can’t @deny",
)

rules("state",
    r"@obj (?:now )?holds an? (?:@noun|unit value|value of type impl Fn\(\) -> @type)(?: here)?@timing",
    r"@obj is @how borrowed (?:as this branch starts|on entry to this branch)",
    r"(?:The reference in @obj points|@obj refers) to the value moved from @obj in a temporary",
    r"@obj (?:now )?holds an array with \d+ elements from constants@timing",
    r"Only some paths bring an initialized @obj to this assignment",
    r"@obj may be uninitialized before assignment",
    r"Parameter \d+ is @ref",
)
rules("move",
    r"Move the success value of \? and reborrow it @how for @fn",
    r"Move @obj for a possible assignment to @obj",
    r"Any @type was moved out",
    r"Move from @obj to the closure passed to @fn, which requires a 'static closure",
    r"Moving the whole value carries @obj into @obj",
    r"@obj goes to @obj with the whole value",
    r"Rust checks the move of @obj on @line even though it never runs",
    r"The move on @line never runs, but still blocks reading @obj after the join",
)
rules("permission",
    r"As this branch starts, @line’s @kind of @obj means you can’t @deny",
    r"You can’t (?:use @obj until reassignment|read @obj after the join)",
    r"The closure has unique access through @obj", r"Unique closure access through @obj",
    r"During part of @obj’s @kind from @line, you can’t @deny",
    r"You can’t move @obj or assign to it inside the guard",
    r"The guard’s @kind prevents moving or reassigning @obj",
)
rules("reserve",
    r"@fn reserves a mutable borrow of @obj",
    r"Until the call starts, (?:@item\((?:…)?\) can read @obj|you can read @obj), but another mutable borrow is blocked@req",
    r"(?:@item\((?:…)?\) can still read @obj|You can still read @obj)@req",
    r"(?:@item\((?:…)?\) can read @obj|You can read @obj)",
    r"Another mutable borrow is blocked@req",
    r"Mutable borrow of @obj for @call@req",
    r"The mutable borrow of @obj takes effect as the reference enters the new value",
    r"Mutable borrow of @obj during construction",
    r"The new value needs a mutable (?:reference to|borrow of) @obj@req",
    r"Rust borrows @obj mutably as the reference enters the new value@req",
)
rules("receive",
    r"@obj receives @obj@timing",
    r"@obj receives @ref as argument \d+",
    r"@obj receives @ref to field \d+ behind argument \d+",
    r"@obj receives @fn’s return value, with @fn’s result (?:moved|copied) into @obj@timing",
    r"@obj gets @fn’s result \((?:move|copy) @fn’s result to @obj\)@timing",
    r"This prepares (?:@ref to @obj|@value) (?:for @obj(?: if the assignment is reached)?|in a temporary)",
    r"(?:@ref to @obj|@value) prepared for (?:a possible assignment to )?@obj",
    r"This passes the prepared success value to @obj",r"The success value goes to @obj",
    r"This provides @obj for the return value",r"@obj supplies the return value",
)
rules("borrow",
    r"Rust takes @ref to @obj and makes an? @perm reborrow for the conversion",
    r"The guard borrows the value matched by @obj @how",
    r"This prepares @obj to reborrow for @obj", r"Reborrow through @obj for @obj",
    r"@fn reborrows @obj @how",r"@perm reborrow of @obj for @fn",
    r"Rust takes @ref to @obj for this loop’s iterator@req",
    r"Iteration borrows @obj \(@perm(?:, requires mut on @item)?\)",
    r"@fn’s @side operand borrows @obj @how for comparison",
    r"The closure takes a unique borrow of @obj", r"The closure borrows @obj uniquely",
    r"(?:Rust borrows|Borrow) @obj @how for a reborrow into @obj",
    r"@obj borrowed for @obj \(@perm\)",
)
rules("use",
    r"The closure never uses this reference",
    r"No more direct uses of the incoming @obj",
    r"Past this pattern, there are no further direct uses of the current reference in @obj",
    r"No further direct use of the current @obj past this pattern",
)
rules("end",
    r"Where present, the @kind of @obj ends here",
    r"The @kind of @obj ends where present",
    r"The @kind through @obj ends(?: here)? on both paths",
    r"This reborrow through @obj ends(?: here, with no further direct use of the incoming reference in @obj)?",
    r"The @kind of @obj and its @kind end on return in @fn",
)
rules("drop",
    r"Rust checks a drop flag to drop only the initialized parts of @obj",
    r"Only initialized parts of @obj dropped",
    r"Rust drops the captured @obj as part of the closure",
    r"The captured @obj dropped with the closure",
)
rules("copy",
    r"Copy the success value for @fn",
    r"@item uses a copy of @item",r"Copy of @item for @item",
)
rules("write",
    r"The FnMut closure writes to @obj through its captured mutable reference",
    r"@obj is written through the FnMut closure’s mutable capture",
    r"@item written through the FnMut closure’s mutable capture",
    r"This writes through @obj, a mutable reference yielded by the loop over @obj",
    r"The loop over @obj writes through @obj",
    r"This writes through the mutable RefCell borrow obtained via @obj",
    r"The write uses the RefMut obtained via @obj",
)

rules("reserve",
    r"@fn needs to borrow @obj mutably",
    r"@fn on @line needs to borrow @obj mutably",
    r"@fn uses the (?:mutable reference prepared earlier|earlier mutable reference) from @obj",
    r"The mutable borrow of @obj takes effect as Rust forms a slice reference for @call",
    r"Mutable borrow of @obj for the slice passed to @call",
)
rules("receive",
    r"Store @obj in @obj@timing",
    r"Pass @obj to (?:the iterable|@obj)",
    r"This provides @obj for @obj@timing",r"@obj supplies @obj@timing",
    r"The value for @obj comes from moving @obj",
    r"@obj holds a struct of type @type (?:with \d+ fields?|\(\d+ fields?\))@timing",
    r"@obj now holds a @noun received from @fn’s result",
    r"@obj gets a @noun from @fn \(received\)",
)
rules("end",
    r"The (?:unique|@perm) (?:re)?borrow of @obj(?: \((?:the value in )?@obj\))?(?: for @obj)? ends(?: when @call returns| on return(?: from @call)?| here)?(?: if present)?",
    r"It ends when @call returns",
    r"The borrow checker stops tracking a possible @perm borrow of @obj from another path",
    r"Tracking ends for the other path’s possible @perm borrow of @obj",
)
rules("borrow",
    r"@item @how borrows the value in @item’s @tag variant",
    r"@item immutably borrows the (?:String|value) in @item’s @tag variant until the call in @fn returns",
    r"(?:This makes @item point to|Point @item at) @obj in the temporary",
    r"(?:This prepares a copy of @obj to reborrow|Reborrow through a copy of @obj) for @obj",
    r"(?:@perm )?(?:re)?borrow of @obj for @obj",
    r"The @side side of @fn (?:uses an? @perm reborrow of|reborrows) @obj",
    r"@fn needs to borrow @obj mutably",
    r"Pass an? @perm reference to @obj to the receiver in @fn",
)
rules("copy",r"A copy of @obj prepared in a temporary for @obj",
    r"This copies @obj to @obj",r"Copy from @obj to the closure call")
rules("last",
    r"The copy passed to @fn is the last direct use of @obj",
    r"Last direct use of (?:@obj(?: for @fn)?|the incoming reference)",
    r"This function stops using parameter @item directly by the end of this borrow",
    r"No more direct uses of @item after this borrow",r"No such use when @test",
)
rules("scope",r"Argument \d+ (?:leaves scope|goes out of scope)")
rules("drop",r"Rust drops @obj here because @obj is @tag",r"Parameter \d+ dropped inside @fn",
    r"Rust skips @obj because it holds no value",
    r"Rust checks a drop flag before running the Box destructor for @obj",
    r"The Box in @obj is dropped if its flag is set",
)
rules("move",r"Move (?:the @ord field|element \d+) of argument \d+ into @item",
    r"It moves into @obj",
    r"Each @type moves into the array",
    r"The array moves to into_iter",
    r"This assignment moves @obj to @obj", r"@obj moved, no read here",
    r"This @type value isn’t Copy, so @item(?:’s value)? moves to @obj",
)
rules("write",r"(?:This writes|Write) through (?:the )?(?:@perm reference|raw pointer) @obj",
    r"This assignment writes a new value to @obj",r"@obj is written here")
rules("return",
    r"(?:This function returns|The caller receives) an? @perm reborrow through @obj",
    r"The caller gets the @id inside @tag, computed with a copy of @obj",
    r"The return value is the @id inside @tag using a copy of @obj",
    r"The new @type is returned", r"\? (?:produces the return value and exits|returns) early",
)
rules("permission",r"During it, you can’t use it directly",
    r"While the @perm borrow of part of @obj in @item lasts, you can’t use @obj as a whole")
rules("cast",r"(?:This converts|Convert) @obj to a boxed trait object for @obj")

rules("return",
    r"(?:The function|This) returns an? @perm reference to (?:the static )?@obj",
)
rules("move",
    r"@obj move[sd] into [+\-*/%&|^<>]+",
    r"@obj (?:can|may) move on @line",r"@line’s move of @obj never runs but still counts",
    r"Partial move",r"Move from @obj(?: to @obj)?",
    r"@item’s reference moves",r"Move @item’s reference for @obj",
    r"(?:The move carries the value|The value) from @obj (?:moves )?into @obj before binding",
    r"@item moves into @item as @tag\(@item\) when @test, and as @tag\(@item\) otherwise",
    r"You can’t use @item after either move",
)
rules("receive",
    r"@obj gets ownership of @obj@timing",
    r"@obj gets (?:@ref|the value from @obj)@timing",
    r"@obj gets a constant at binding",r"This prepares a constant for @obj before binding",
    r"(?:This stores|Store) @ref to @obj in @obj",
    r"@item now points to the same value",
    r"@item receives @ref to @obj",
    r"@obj gets @ref by reborrowing the result of indexing @obj",
)
rules("last",
    r"The arm taken when @test uses @obj directly, while the other arm skips that use",
    r"Direct use of @obj when @test",
)
rules("write", r"The write uses @item from @fn on @obj")
rules("permission",
    r"During @line’s @perm borrow, you can’t (?:change|use|borrow) the same value through the original @obj",
    r"You can’t use @obj as a whole until @obj is definitely initialized again",
    r"Reading all of @obj requires reinitializing @obj",
    r"You can’t use @obj directly until that borrow ends",
    r"You can read and change @obj through @obj here",r"Read or change @obj through @obj",
    r"You can’t assign to @obj inside the guard",r"No assignment to @obj",
    r"During @line’s @perm borrow of @obj from the previous iteration, you can’t move it, change it or borrow it mutably",
)
rules("shadow",r"A new binding can have a different type")
rules("copy",
    r"@obj (?:now holds|gets) a copy of the value selected by indexing @obj",
    r"@obj gets a copy (?:from|by) indexing @obj",
    r"Copy field \d+ behind argument \d+ into @obj",
    r"(?:Copy from|This copies the value in) @obj(?: to @obj)?",
    r"@obj now holds a copy of the @perm reference in @obj",r"@obj gets a copy of @obj",
    r"This supplies a copy of @obj for @obj before the let finishes",
)
rules("borrow",
    r"@item reborrows @obj @how",
    r"Rust accounts for @line’s @perm borrow of @obj from the previous iteration",
    r"This prepares @ref to @obj for the invocation",
    r"@ref to @obj prepared for the invocation",
    r"@obj reborrows the result of indexing @obj",
    r"The value moved from @obj supplies a reborrow for @obj",
    r"Reborrow the value moved from @obj for @obj",
)
rules("end",
    r"The borrow checker stops tracking the @perm borrow of @obj from the unreachable alternative",
    r"Tracking ends for the unreachable alternative’s @perm borrow of @obj",
)
rules("drop",r"Rust drops elements \d+\.\.\d+ of @obj")
rules("capture",
    r"Creating the closure borrows @obj for its environment \(@perm borrow\)",
    r"The closure borrows @obj with a unique immutable borrow and is passed to @fn",
    r"@fn receives a closure that borrows @obj with a unique immutable borrow",
)

rules("drop",
    r"Cleanup runs no destructor for @obj here", r"No drop of @obj here if this panic unwinds",
    r"Rust skips @obj here because it holds no value",r"Nothing to drop in @obj here",
    r"Rust skips the @tag drop because @obj is @tag",
    r"For @tag, the drop flag determines whether the contents are dropped",
)
rules("last",
    r"Cleanup needs no further direct use of @obj",
    r"No such use otherwise",
    r"This is the last direct use of @obj, and the function no longer needs @obj directly",
    r"Last direct use of @obj, no further use of @obj itself",
)
rules("borrow",
    r"@obj borrowed for @item \(@perm\)",
    r"Rust calls @fn on @obj and gets @ref to @type",
    r"@fn on @obj returns @ref to @type",
    r"For @item, @fn receives @ref to @obj",
    r"@obj is borrowed for @item via @fn \(@perm\)",
    r"The next @fn call reborrows @obj for @item @how",
    r"@perm reborrow of @obj for @item for the next @fn call",
)
rules("end",
    r"The @perm (?:re)?borrow (?:of|through) @obj created for @item ends(?: on return in @fn| when @call returns| on return from @call| here)?",
    r"Both @perm reborrows of @obj \(@item\) (?:used to prepare|for) argument \d+ of @call end(?: here)?",
    r"(?:The reborrow ends here if \? fails|Reborrow ends on \? failure) and continues on success",
    r"Local use of (?:this|the) @perm borrow of @obj ends(?: here)?",
    r"The lifetime of the @perm reborrow created for @item ends here on every path reaching this point",
    r"The @perm reborrow for @item ends on every path here",
    r"The @perm (?:re)?borrow of @obj for @obj ends on return in @fn",
    r"The @perm borrow made for @obj ends",r"The @perm reborrow of @obj through the temporary ends here",
    r"The temporary’s @perm reborrow of @obj ends",
    r"The reborrow of \*@id made for (?-i:as_bytes) ends here",
    r"The (?-i:as_bytes) reborrow of \*@id ends",
)
rules("receive",
    r"@obj (?:receives @fn’s return value, with separate @fn results moved into parameters|gets @fn’s result \(move separate @fn results to parameters) \d+ and \d+\)?",
    r"@obj receives ownership of @obj",
    r"@obj now owns a @type moved from @obj",
    r"The reference in @item points to @obj in a temporary",r"@item refers to @obj in a temporary",
)
rules("track", r"(?:Its body runs only|It runs) when polled")
rules("state",r"Parameter \d+ holds a value(?: here)?",r"Rust checks @obj")
rules("permission",r"Every arm reaching this borrow initializes @item",
    r"The diverging arm never gets here",r"All arriving arms initialize @item",r"One arm diverges",
    r"While @line’s @perm reborrow through @obj lasts, you can’t access @obj through @obj",
    r"While the @perm borrow of part of @obj lasts, you can’t use @obj as a whole",
)
rules("capture",r"@item captured by @perm reference for the closure \(Fn(?:Mut|Once)?\)")
rules("move",r"@item gets the value moved from @item into the temporary")
rules("move",r"This moves @obj into a temporary for @obj", r"Move from @obj to @obj")
rules("copy",r"Copy from @obj to the closure passed to @fn(?:, which requires a 'static closure)?")
rules("write",r"(?:This writes|Write) to @obj through the mutable reference @obj")
rules("cast",r"(?:This converts|Convert) a copy of @obj to @type for @obj")

rules("end",
    r"As @item goes out of scope, Rust stops tracking the possible @perm (?:re)?borrow of @obj",
    r"Tracking of the possible @perm (?:re)?borrow of @obj ends",
    r"On paths that reborrowed @obj through the temporary, that @perm reborrow ends here",
    r"The temporary’s @perm reborrow of @obj ends where present",
    r"Reassigning @obj ends tracking of this @perm reborrow",
    r"Reassigning @obj ends tracking of the reborrow through @obj from @line",
    r"Tracking ends for the @perm reborrow through @obj",
    r"The @perm borrow of @obj and its @perm reborrow for @obj end on return in @fn",
    r"The @perm borrow of @obj ends (?:after that drop|when @test and continues when @test)",
)
rules("receive",
    r"@item receives (?:the future returned by @fn|@fn’s future)",
    r"@item (?:now holds|gets) @fn as a function",
    r"@obj (?:holds|gets) an? @perm reborrow through @obj@timing",
    r"@obj (?:receives the @perm reference yielded by the iterator|gets the @perm reference from iterating) over @obj(?: for @obj)?",
    r"@obj holds @ref into @obj@timing",
    r"@obj receives @fn’s return value, with @fn’s result passed to @fn",
    r"@obj (?:now holds|gets) @ref to @obj@timing",
    r"Argument \d+ comes from the caller",
    r"The closure receives \(\) as argument \d+",
)
rules("write",r"This writes through @obj, which @fn returned after @fn borrowed @obj")
rules("move",r"@obj and @obj (?:were )?moved out",
    r"(?:This moves @obj|@obj moves) into a temporary for the invocation",
    r"The result of @call moves into @tag, which is passed to @fn")
rules("copy",
    r"@item gets a copy of the value the pair’s @ord field points to",
    r"Copy the value the pair’s @ord field points to into @item",
    r"(?:This supplies|Compare using) a copy of @obj for @obj",
    r"(?:This copies|Copy) the success value for @obj",
    r"Copy field @item of argument \d+ into @item",
)
rules("return",
    r"The return value is the result of @call cast to @type",r"@fn’s result is returned as @type",
    r"(?:This function returns @ref by reborrowing|The return value reborrows) the result of dereferencing @obj",
    r"(?:The caller receives ownership|The function returns the ownership) of @obj in @obj",
    r"This passes the prepared success value to @obj",
)
rules("drop",
    r"Rust must check the variant before dropping @obj", r"Dropping @obj requires a variant check",
    r"There’s no @tag field @id left to drop in @obj",
)
rules("permission",
    r"No read of @obj after the join",
    r"You can’t use the whole temporary",
    r"You can’t use @item until reassigned",
    r"Until it ends, you can’t use @obj as a whole",
    r"During it, you can’t move it, assign to it or borrow it mutably",
    r"You can’t move it, assign to it or borrow it mutably during it",
)
rules("borrow",
    r"@obj borrows @obj \(@perm\)",
    r"Rust calls @fn on @obj and gets @ref", r"@fn on @obj returns @ref",
    r"The @tag value for @fn’s @side operand borrows @obj @how for comparison",
    r"@line borrows part of @obj in @obj @how",
    r"Rust checks @line’s (?:@perm borrow of @obj despite the unreachable arm|unreachable @perm borrow of @obj)",
)
rules("last",
    r"This function needs no further direct read of the current reference in @item",
    r"No more direct reads of the current reference in @item",
    r"This is the last direct use of @item, even though _ leaves the value in place",
    r"The _ pattern still needs @item here for the last time",
    r"By the time @fn returns, this function has finished using @obj directly",
    r"No more direct uses of @obj after @fn",
)
rules("cast",
    r"(?:This converts|Convert) @ref to @obj to a shared trait object reference for @obj",
)

rules("move",
    r"Move elements \d+\.\.\d+ of argument \d+ into @obj",r"@fn moves @obj",
    r"Transfer of @fn’s result into @obj")
rules("drop",
    r"Rust drops the argument as the closure exits",
    r"Rust drops the temporary used as the @side operand of @fn",
    r"The temporary used as the @side operand of @fn is dropped",
    r"Rust drops @obj as part of @obj",r"@obj dropped with @obj",
)
rules("capture",
    r"The closure in @item captured a reference but remains unused",r"Closure @item is unused",
    r"Creating the closure(?: in @item)? borrows @obj for its environment \(@perm borrow(?:, requires mut on @obj)?\)",
    r"@obj captured by @perm reference for the closure(?: in @item)? \(Fn(?:Mut|Once)?(?:, requires mut on @obj)?\)",
)
rules("borrow",
    r"@fn uses @ref to @obj for formatting",r"Format through @ref to @obj in @fn",
    r"The call borrows @obj @how to supply a reference for @obj",
    r"Rust reborrows @obj mutably for @obj",
    r"Mutable reborrow of @obj for @obj",
    r"The next @fn call reborrows @obj @how",r"@perm reborrow of @obj for the next @fn call",
    r"@fn uses the mutable reference(?: prepared earlier)? from @obj for argument \d+",
    r"At this test, @obj gets a reborrow through @obj when @test, while the other arm skips that use",
    r"@obj reborrows through @obj when @test",
    r"(?:Rust borrows|Borrow) @obj @how for a reborrow into @obj",
    r"The closure call uses an? @perm reborrow of @obj",
    r"The closure reborrows @obj \(@perm\)",
)
rules("end",
    r"The @perm borrow of @obj and its reborrow (?:used to prepare|for) @obj end(?: here)?",
    r"(?:It|Reborrow ends on \? failure or) continues through @obj until @line",
    r"The @perm (?:re)?borrow of @obj created for @item ends (?:when the comparison @test finishes|after the comparison @test|on return)",
    r"The @perm reborrow through @obj used for @obj ends (?:when @call returns|on return (?:from|in) @call)",
    r"The local need for the incoming reference ends here",r"Use of the incoming reference ends",
)
rules("return",
    r"The result of @fn becomes the future’s output",r"The future returns @fn’s result",
)
rules("state",
    r"@obj (?:now )?owns the replacement @type",r"@item (?:now )?holds a callable value",
    r"@item now holds an array with \d+ elements? from constants",
    r"@obj holds a Copy struct of type @type (?:with \d+ fields?|\(\d+ fields?\))@timing",
    r"Parameter @item already holds its replacement",r"@obj has been reassigned",
    r"@obj owns a new @type@timing",
)
rules("receive",
    r"This gives @obj the value of @obj",r"@obj uses the value of @obj",
    r"@obj gets the value behind @obj@timing",r"@obj receives @ref to @obj@timing@req",
    r"@obj receives @fn’s return value, with another @fn result moved into @obj",
    r"@obj gets @fn’s result \(move another @fn result to @obj\)",
)
rules("copy",r"This copies the yielded @perm reference into @obj",r"@obj gets a copy of the yielded reference")
rules("permission",r"During @line’s mutable borrow of @obj from the previous iteration, you can’t use it directly",
      r"A mutable borrow of @obj from the previous iteration can reach here",
      r"While it lasts, you can’t use @obj (?:directly|through @obj)",
      r"During a mutable borrow of @obj from the previous iteration, you can’t use @obj (?:directly|through @obj)")
rules("last",r"By the end of either branch, this function has finished using parameter @obj directly",
    r"Direct uses of @obj stop on both branches")

rules("cast",
    r"(?:This converts|Convert) the result of @fn to @type for @obj",
    r"(?:This converts|Convert) @ref to @obj to (?:an? @perm|a shared) (?:trait object reference|slice) for @obj",
)
rules("last",
    r"This function needs no further direct use of the incoming reference or the current value of @obj",
    r"No further direct use of the incoming reference or the current @obj",
    r"After this drop, this function needs no further direct read of @obj",
    r"No further direct read of @obj after this drop",
    r"Matching the pattern is the last direct use of this reference in @item",
    r"Last direct use of @item in the pattern",
    r"Cleanup needs no direct read of parameter @item",r"No direct read of @item remains",
)
rules("state",
    r"@obj now holds a Copy struct of type @type with \d+ fields?",
    r"@obj (?:now )?holds @fn’s future",r"@obj (?:now )?owns a @type, @obj",
)
rules("return",
    r"(?:This|The function) returns a slice made from @ref to @obj",
    r"This returns the @id in @obj, computed using a copy of @obj",
    r"The function returns the @id in @obj using a copy of @obj",
)
rules("move",
    r"The result of @fn moves into @obj in @fn",r"Move from @fn’s result into @obj in @fn",
    r"This @noun isn’t Copy, so @item(?:’s value)? moves to @item",
)
rules("receive",
    r"@item receives @fn’s (?:return value|@perm reference), with (?:another @fn result|@fn’s result) (?:passed to|moved into) @obj",
    r"@item gets @fn’s result \(pass another @fn result to @obj\)",
    r"@obj gets (?:@ref by reborrowing|a reborrow of) @obj@timing",
    r"@obj receives the value returned by @fn, called with a closure that captures nothing@timing",
    r"@obj gets the result of calling @fn with a noncapturing closure@timing",
    r"@obj gets @fn’s result@timing",r"@obj gets an? @noun from @call \((?:moved|received)\)@timing",
    r"This prepares @obj for @obj before binding",
    r"This supplies @obj for @obj before the let finishes",
    r"@obj gets @obj at binding(?: \(@line\))?",
    r"@obj gets Some\(String\) on @line",
    r"The success value from \? prepared for @obj",
    r"This prepares the success value from \? in a temporary",
    r"The success value from \? prepared in a temporary for @obj",
    r"@obj now holds a value received from the closure’s result",
    r"@obj receives @ref to @ref to @obj", r"Store @ref to @ref to @obj in @obj",
)
rules("borrow",
    r"Rust borrows @obj @how for the conversion",
    r"@obj (?:gets @ref by reborrowing|reborrows) the result of dereferencing @obj",
    r"This passes @ref to @obj to @fn for @obj",
    r"@fn uses @ref to @obj to prepare @obj",r"@ref to @obj goes to @fn for @obj",
    r"Rust uses a temporary @perm reference to access @obj",
    r"Temporary @perm reference for @obj",
)
rules("end",
    r"Reassigning @obj ends tracking of a possible @perm reborrow through it",
    r"Tracking ends for a possible @perm reborrow through @obj",
    r"The @perm reborrow of @obj \(@item\) used to prepare @obj ends here",
)
rules("drop",r"It drops (?:the value passed as @obj|@obj on completion)",
    r"Rust drops the value moved from @obj during cleanup",r"Value moved from @obj dropped during cleanup")
rules("scope",
    r"On paths without initialization, (?:execution leaves this scope|scope ends) without initializing @obj")
rules("permission",
    r"Rust keeps @obj borrowed in case @obj drops during unwinding",
    r"You can read @obj, but can’t move, assign to or mutably borrow it",
    r"@obj stays borrowed for a possible drop of @obj on unwind",r"Read-only access",
)
rules("lifetime",
    r"In @fn’s signature, parameter \d+ shares a lifetime with the return type",
    r"@fn ties parameter \d+ to its result by lifetime",
)

rules("borrow",
    r"Rust counts the @perm borrow of @obj in @line’s pattern",
    r"Rust checks @line’s @perm pattern borrow of @obj",
)
rules("permission",
    r"Until it ends you can’t (?:use it directly|move it, change it or borrow it mutably)",
    r"You can’t use it directly during it",
    r"@item is read-only through the immutable borrow in @obj",
    r"You can’t read this binding again before it goes out of scope",r"No further read of this binding",
)
rules("write",
    r"This sets @obj to (?:@ref to|a copy of) @obj",
    r"@obj (?:holds the assigned value|gets its value)@timing",
)
rules("receive",
    r"@obj holds a value received from @fn’s result@timing",
    r"@obj gets the closure’s result",
    r"@obj receives the output of \.await",r"Store the output of \.await in @obj",
    r"@obj receives the value returned by a call in @fn",r"@obj gets a call in @fn’s result",
)
rules("lifetime",
    r"In @fn’s signature, parameter \d+ \(from @obj\) shares a lifetime with the return type",
    r"@fn ties parameter \d+ \(from @obj\) to its result by lifetime",
)
rules("copy",
    r"This makes a copy of @obj for the caller",
    r"Copying the immutable reference into @obj leaves the static @fn intact",
    r"Nothing moves out of static @fn",
    r"The type of the success value from \? implements Copy, so the copy leaves the success value from \? initialized",
)
rules("return",
    r"(?:This|The function) returns a copy of @obj(?: in @obj)?",
    r"The caller receives a copy of @obj in @obj",
)
rules("cast",r"(?:This converts|Convert) the value moved from @obj to a boxed trait object for @obj")
rules("lifetime", r"For @obj, the value moved from @obj is already a boxed trait object",
    r"For @obj, @ref to @obj is already an? @perm trait object reference",
    r"Rust checks its lifetime")
rules("move",
    r"(?:This moves|Move) the success value for @obj",
    r"The \.await expression takes ownership of @obj",r"Move @obj into \.await",
)
rules("drop",
    r"For the @tag variant, Rust frees the Box allocation for @obj without dropping its contents",
    r"For the @tag variant, only the Box allocation for @obj is freed",
    r"For the @tag variant, Rust drops the Box for @obj without dropping its contents",
    r"For the @tag variant, only the Box for @obj is dropped",
)

rules("permission",
    r"You can’t change @obj using @obj",
    r"You can’t assign to @obj or borrow it mutably(?: then)?",
    r"No assignment to @obj or mutable borrow of @obj(?: then)?",
    r"@obj is immutably borrowed on entry",
    r"You can read through @obj, but can’t assign to @obj or borrow it mutably",
    r"You can read through @obj",
    r"While @obj is borrowed immutably(?: through @obj)?, you can’t (?:move|replace) @obj as a whole, assign to @obj or borrow @obj mutably",
    r"During @obj’s immutable borrow, you can’t (?:move|replace) all of @obj, assign to @obj or borrow @obj mutably",
    r"While the immutable borrow of @obj(?: in @obj)?(?: from @line)? lasts, you can’t (?:move @obj, assign to it|assign to @obj) or borrow it mutably",
    r"During @obj’s immutable borrow(?: from @line)?, you can’t (?:move @obj, assign to it|assign to @obj) or borrow it mutably",
    r"While the immutable reborrow(?: in @obj)? from @line lasts, you can’t assign to @obj through @obj",
    r"No assignment through @obj while it lasts",
    r"Until it ends, you can’t (?:move @obj, assign to it|assign to @obj) or borrow it mutably",
    r"During @line’s (?:planned )?@perm borrow, you can’t (?:access|change) the same value through the original reference in @obj",
)
rules("return",r"The function returns (?:ownership|the value) of @obj in @obj")

rules("drop",
    r"(?:Using the mutable RefCell borrow via @obj, )?Rust drops the old value in @lhs before storing @incoming",
    r"Old value in @lhs dropped",
)
rules("write",
    r"The write uses the RefMut from @obj",
    r"The assignment stores @incoming",
)

rules("borrow",
    r"Rust borrows the callable returned by @fn immutably until the call returns",
    r"Immutable borrow of @fn’s result until the call returns",
)
rules("scope",r"The temporary (?:goes out of|leaves) scope")
rules("move",r"@item (?:moves|moved) to the callable returned by @fn")
rules("return",r"This function returns the call’s result",r"The call’s result is returned")
rules("receive",r"@item (?:gets|receives) the call’s result")

rules("drop",r"Rust drops the old value in @obj",
    r"Rust runs the Box destructor for the old value in @obj",
    r"Box destructor for the old value in @obj runs")
rules("state",r"@obj (?:now )?holds the new @type")

rules("permission",
    r"During the @perm borrow of @obj(?: for @id)? on @line, you can’t (?:use it directly|(?:move it, )?change it or borrow it mutably)",
)
rules("borrow",
    r"Rust reborrows (?:through )?@id mutably for @fn before @id changes",
    r"Mutable reborrow for @fn before @id changes",
    r"@fn uses a mutable reborrow of @id",
    r"@id\.@id\(\) then borrows @id immutably through @id",
    r"After @id changes, @id\.@id\(\) borrows @id immutably",
    r"@id\.@id\(\) borrows immutably through the new @id",
)
rules("last",
    r"The reborrow for @fn is the last direct use of the old reference in @id",
    r"Last direct use of the old reference in @id for @fn",
    r"@id\.@id\(\) is the last direct use of the new reference in @id",
    r"Last direct use of the new reference in @id by @id\.@id\(\)",
)

rules("permission",
    r"(?:During this borrow|While it does), you can’t use @obj (?:through @obj|directly|as a whole) outside the closure",
    r"You can’t use @obj (?:through @obj|directly|as a whole) outside the closure during this borrow",
    r"During the call, you couldn’t use it directly",
    r"While reserved, it prevented (?:moves, )?assignment and mutable borrowing",
)
rules("borrow",
    r"(?:The )?closure (?:borrows|reborrows) @obj mutably on @line",
    r"The closure has unique access to @obj from @line",
    r"Unique closure access to @obj from @line",
)
rules("end",
    r"@line’s @fn has returned, ending its mutable borrow of @obj",
    r"@line’s mutable borrow of @obj ended",
)
rules("calls", r"@fn returned")
rules("borrow",
    r"Rust borrows @obj @how for @obj to supply @obj",
    r"Rust borrows \*?(?P<root>(?-i:@item)) immutably to copy (?-i:(?P=root))\[(?:@id|…)\] into @item",
    r"Immutable borrow of \*?(?P<root>(?-i:@item)) to copy (?-i:(?P=root))\[(?:@id|…)\] into @item",
    r"Rust borrows the indexed element of (?P<root>(?-i:@item)) immutably to copy (?-i:(?P=root))\[@id\]\[@id\] into @item",
    r"Immutable borrow of the indexed element of (?P<root>(?-i:@item)) to copy (?-i:(?P=root))\[@id\]\[@id\] into @item",
    r"@kind of @obj for @obj to supply @obj",
    r"Rust reborrows the reference to @obj(?: returned by indexing)?",
    r"Reborrow of the reference to @obj",
    r"Rust reborrows the str slice that Deref returns for @obj",
    r"Reborrow of the str slice from @obj",
)
rules("calls", r"Indexing returns a temporary reference",
    r"Indexing returns a mutable reference to @item",
    r"Mutable reference to @item from indexing",
    r"Indexing returns an immutable reference",
    r"(?:Rust copies|Copy of) (?:@item|the selected value) (?:for argument [1-9]\d* of @fn|into @item|to update @item)")
rules("calls", r"index receives @ref to @obj for @obj")
rules("borrow",
    r"This function returns @ref to @obj by reborrowing the result of indexing",
    r"Return @ref to @obj \(a reborrow\)",
    r'Rust reborrows the reference to String::from\("[a-z]+"\)\[\d+\.\.\] returned by indexing',
    r'Reborrow of the reference to String::from\("[a-z]+"\)\[\d+\.\.\]',
    r"@obj stays mutably borrowed in case @obj drops during unwinding",
)
rules("permission", r"While it counts, you can’t use it directly")

# The independent semantic pass also checks these against each exact
# compiler occurrence and the matched sentence in the other style.
ptr_member=r"(?:that field|tuple field \d+|@id\.@id)"
ptr_type=r"\*(?:const|mut) @type"
ptr_call=r"@fn(?:\(@item(?:, @item)*\)| at column [1-9]\d*)?"
ptr_goal=r" for argument [1-9]\d* of "+ptr_call
ptr_source=r"(?:@item|an immutable reborrow of @item)"
ptr_short=r"(?:@item|Reference from @item|An immutable reborrow of @item)"
rules("calls",
    r"Here "+ptr_call+r" takes a "+ptr_type+r" as argument 1 and returns a "+ptr_type,
    ptr_call+r" takes "+ptr_type+r" as argument 1 and returns "+ptr_type,
    r"Rust still tracks @item’s original &@id",
    r"@item’s last direct use forms "+ptr_call+"’s first "+ptr_type+" to compare addresses",
    r"Original &@id for @item still tracked",
    r"The reborrow &@id supplies the second "+ptr_type,
    "Second "+ptr_type+" from the reborrow &@id",
    r"Rust converts @item to "+ptr_call+"’s first "+ptr_type+" to compare addresses",
    r"This is @item’s last direct use",
    r"Last direct use of @item as "+ptr_call+"’s first "+ptr_type+" for comparing addresses",
    r"Rust converts "+ptr_source+" to "+ptr_type+ptr_goal,
    r"Rust converts @item’s returned reference to "+ptr_type+" for "+ptr_call+r" \(argument [1-9]\d*\)",
    ptr_short+" as "+ptr_type+ptr_goal,
    r"Rust passes @id as "+ptr_type+" to "+ptr_call+r" \(argument [1-9]\d*\)",
    r"Rust converts @id, then (?:the reborrow &@id|@id\[\d+\]), to "+ptr_type+" for "+ptr_call,
    r"First @id, then (?:the reborrow &@id|@id\[\d+\]), as "+ptr_type+" for "+ptr_call,
    r"Rust converts @fn to a function pointer"+ptr_goal,
    r"@fn becomes a function pointer"+ptr_goal,
    r"function pointer to @fn"+ptr_goal,
    r"Function pointer to @fn"+ptr_goal,
    r"Rust converts the copy of @id to a function pointer"+ptr_goal,
    r"Copy of @id as a function pointer"+ptr_goal,
    r"Rust borrows @item immutably until it forms the (?:first|second) raw pointer for @fn at column [1-9]\d*",
    r"@item borrowed immutably until the (?:first|second) raw pointer for @fn at column [1-9]\d* is ready",
)
rules("store",
    r"&raw (?:const|mut) @id takes the address of @id without borrowing it",
    r"&raw (?:const|mut) @id takes @id’s address without a borrow",
    r"Rust converts &(?:mut )?@id to "+ptr_type+"(?:, then casts that pointer to "+ptr_type+")?",
    r"&(?:mut )?@id as "+ptr_type+"(?:, then as "+ptr_type+")?",
    r"Rust converts (?:the reference in @id|&(?:mut )?@id) to "+ptr_type+" for "+ptr_member,
    r"(?:@id|&(?:mut )?@id) as "+ptr_type+" for "+ptr_member,
    r"(?:That field|Tuple field \d+|@id\.@id) gets &raw (?:const|mut) \*@id",
    r"&raw (?:const|mut) \*@id for "+ptr_member,
    r"Rust converts the function @fn to this pointer",
    r"Pointer to @fn",
)
rules("write",
    r"Rust forms &raw mut \*@id and writes &@id through that pointer",
    r"Raw pointer &raw mut \*@id for storing &@id",
)

glyph=re.compile(pattern(r"(?:@fn|\?|[+\-*/%=!&|<>]+|@item)"))


rules("permission", r"You can’t change \*@id inside the guard")
rules("move", r"@obj already moved to @obj on @line")

rules("track",
    r"Rust stops tracking this reborrow through the temporary reference",
    r"Tracking through the temporary(?: reference)? ends",
    r"Tracking the input reborrow through the temporary reference ends",
    r"Tracking through the indexing result and the final temporary ends before return",
    r"The reborrow outlasts tracking through the temporary(?: reference)?",
)
rules("lifetime", r"The input reborrow’s lifetime continues")
rules("borrow", r"Rust borrows @obj mutably here \(requires mut on @item\)")
rules("return",
    r"Rust borrows @obj mutably through the indexing result and returns a reborrow",
    r"Mutable reference to @obj through the indexing result, then a returned reborrow",
)

# Tracking a temporary and validity of the returned reference are
# separate claims. Likewise, the input to indexing can end before
# a reborrow of the result. Keep complete predicates for each.
rules("track",
    r"Before return, Rust stops tracking this reborrow through the temporary",
    r"Tracking through the temporary ends before return",
    r"Tracking through both temporaries ends before return",
)
rules("borrow", r"Rust reborrows it")
rules("return",
    r"This function returns a second reborrow",
)
rules("lifetime",
    r"The (?:returned (?:mutable )?)?reference stays valid",
    r"Using @item keeps @item’s mutable borrow active",
)
rules("return",
    r"The closure returns this @perm (?:reference|reborrow)",
    r"The (?:closure returns|caller receives) (?:a mutable|an immutable) reborrow(?: of @item)?",
    r"The function returns a reborrow of that reference",
    r"Using the reference from indexing, Rust takes @ref to @item and returns a reborrow",
    r"Take @ref to @item(?: through the indexing result)?, then return a reborrow",
)
rules("borrow",
    r"Rust takes @ref to @item",
    r"Rust then (?:re)?borrows @item @how",
    r"Then (?:a mutable|an immutable) (?:re)?borrow of @item",
    r"The match receives an immutable reborrow of the slice @item",
    r"An immutable reborrow of @item for the match",
)
rules("calls",
    r"Rust passes this array reference to @fn as a slice reference",
    r"@fn gets the array reference as a slice reference",
)
rules("end",
    r'The immutable (?:reborrow through @item|borrow of @item created for @item) ends if "[a-zA-Z0-9_]{0,24}" matches(?: and continues to the comparison with "[a-zA-Z0-9_]{0,24}" otherwise)?',
    r'The immutable (?:reborrow through @item|borrow of @item created for @item) ends when the comparison with "[a-zA-Z0-9_]{0,24}" returns',
    r'Otherwise it ends when the comparison with "[a-zA-Z0-9_]{0,24}" returns',
)

rules("permission",
    r"You can’t use all of @obj",
    r"You can’t use @obj or any field as a value",
    r"While (?:@item borrows (?:part of )?@obj|(?:part of )?@obj is borrowed) immutably, you can’t (?:move, )?replace or mutably borrow @obj or reassign that part",
    r"During (?:@item’s|the) immutable borrow of (?:part of )?@obj, you can’t (?:move, )?replace or mutably borrow @obj",
)


# A visible bound of a temporary loan can also be on a drop or
# result mark. Syntax only. Typed linkage is checked independently.
rules("drop", r"Vector dropped")
rules("end", r"The mutable borrow ends when @fn returns", r"Vector borrowed mutably until @fn returns")
rules("borrow",
    r"@fn borrows this temporary @how(?: as argument [12])? (?:for the call|until the call returns)",
    r"@fn borrows @fn’s result immutably until the call returns",
    r"@fn borrows it @how as argument [12] for the call",
    r"@fn receives @ref to this temporary as argument [12]",
    r"@fn borrows the \? result immutably for the call",
    r"(?:eq|ne) borrows both temporary tuples immutably (?:for the call|until the call returns)",
    r"Rust borrows the value matched by @id immutably until the guard ends",
    r"Rust borrows this temporary immutably until (?:let _ discards the reference|assert_(?:eq|ne)! succeeds)",
)
rules("end",
    r"The immutable borrow of @id’s matched value ends with the guard",
    r"The immutable borrow of this temporary ends at let _",
    r"The immutable borrows of this temporary and its reference end when @fn returns",
    r"The immutable borrow of this guard ends at None or after copying through Some’s reference",
)
rules("permission",
    r"You can’t move or reassign @id during the guard",
    r"No move or reassignment during the guard",
)

# Construction inside a transfer. Accept a literal, a path or a
# numbered destination, never arbitrary prose between the verbs.
# The event reader checks types, slot ordinals and proof of the move.
def construction_rules():
    string = r'(?:"(?:[^"\\\n]|\\[^\n]){0,150}"|…)'
    scalar = r'(?:-?\d[\w_]*(?:\.\d[\w_]*)?|true|false|None|&@id|' + string + ')'
    path = r'@id(?:::@id)*'
    single = path + r'\((?:' + scalar + r'(?:, ' + scalar + r')?)?\)'
    record = path + r' \{ @id: ' + scalar + r' \}'
    ctor = r'(?:' + single + '|' + record + r'|@id(?:::@id)+|None)'
    pair = r'\(' + scalar + ', ' + scalar + r'(?:, ' + scalar + r')?\)'
    array = r'\[&@id\]'
    make = r'(?:String::new\(\)|String::from\(' + string + r'\))'
    result = r'(?:' + make + r'|@id\.clone\(\))’s result'
    place = r'@id(?:\.@id|\[\d+\])+'
    dest = (r'(?:' + place + r'|@id|field @id|(?:vector )?element \d+|(?:temporary )?tuple field \d+'
            r'|element \d+ of (?:the vector|this temporary vector)|@id in vector element \d+'
            r'|@id in the @id variant of @item|the @id payload of (?:this argument|@item)'
            r'|the @ord field of @tag(?: in (?:this argument|@item))?)')
    suffix = r'(?: as (?:argument [1-9]\d*|its receiver))?'
    rules('move',
          r'(?:' + ctor + '|' + result + r'|The @id value|The empty vector|The tuple(?: \(@id\(…\), None\))?) moves into ' + dest,
          ctor + r' moves as a whole',
          r'(?:The (?:@id|tuple|vector|array|range \d+\.\.=?\d+)|' + pair + r') moves to (?:the inner )?@fn' + suffix,
          r'The array moves as @fn’s receiver',
          ctor + r' and ' + ctor + r' move into (?:array elements|vector elements|(?:temporary )?tuple fields) \d+ and \d+, respectively',
          ctor + ', ' + ctor + ' and ' + ctor + r' move into tuple fields 0, 1 and 2, respectively',
          r'Their tuples move into ' + place + ' and ' + place + r', respectively',
          make + '’s and ' + make + r'’s results move to elements \d+ and \d+, respectively',
          r'The results of ' + make + ' and ' + make + r' move into (?:vector |@id in )elements \d+ and \d+, respectively',
          r'Before calling @fn, (?:' + result + '|' + ctor + r') moved into element \d+ of the vector borrowed for argument [1-9]\d*',
          r'Before the write, ' + ctor + r' moved into @id',
          r'The @type returned by @fn moves into @id in a temporary @type',
          r'(?:Move from @id|The String from @id moves) into a temporary for the empty array',
          r'It held the String (?:moved )?from @id',
          r'(?:the String|it) moves to @id in @fn',
          r'The String moves from @id to @id\[0\]')
    rules('calls',
          r'(?:For the @side operand, )?@fn receives (?:' + pair + '|' + array + ')' + suffix,
          r'@fn receives an immutable reference to that @id value')
    rules('store', r'A temporary holds it before the test', r'String in a temporary before the test')


construction_rules()

# Parse the whole predicate. This never credits a compiler event. Keep the
# earlier move into a temporary distinct from the later replacement store.
def returned_write_forms():
    ident = r"(?:r#)?[^\W\d]\w*"
    member = rf"(?:{ident}|[0-9]+)"
    slot = rf"(?:the @ord field|the field named {ident}|field (?:\.\d+|{ident})(?:\.{member})*)"
    ty = rf"(?:value of type )?{ident}"
    via = r"through @fn’s returned reference"
    start = rf"Rust drops the old {ty}"
    end = rf"[Oo]ld {ty} dropped(?: if needed)?"
    take = r"(?: if needed)?, then moves @fn’s result there"
    moved = r", then @fn’s result moved there"
    def pair(a,b):
        return re.compile(pattern(rf"(?:{a}|{b})"))
    plain = pair(rf"{start}(?: in {slot} reached)? {via}{take}",
                 rf"{end}(?: in {slot})? {via}{moved}")
    ref = r"through the reference in @fn’s result"
    question = pair(rf"{start} in {slot} reached {ref}{take}",
                    rf"{end} in {slot} {ref}{moved}")
    field = rf"(?:@fn\(\)\.{member}|{ident}(?:\.{member})*)"
    saved = pair(rf"{start} in {slot} {via}(?: if needed)?, then stores the value moved from {field}",
                 rf"{end} in {slot} {via}, then the value from {field} moved there")
    return plain,question,saved


_returned,_question_store,_staged = returned_write_forms()
_store_success = re.compile(r"(?:When \? succeeds|After (?:two|three|four|five) \? operations succeed), ")


def returned_predicate(role,prefix,body):
    if role not in ("fn","dot"):
        return False
    if _returned.fullmatch(body):
        return True
    if role=="dot":
        return bool(_staged.fullmatch(body) or
                    (_store_success.fullmatch(prefix) and _question_store.fullmatch(body)))
    return False


@lru_cache(maxsize=131072)
def recognize(role,s):
    if role=="fn" and glyph.fullmatch(s):
        return "callee","",s
    body=s.removesuffix(".")
    prefix=""
    while (m:=path.match(body)):
        prefix+=m[0]
        body=body[m.end():]
    if not s.endswith(".") and role!="header":
        if role=="fn" and prefix and glyph.fullmatch(body):
            return "callee",prefix,body
        return None,prefix,body
    if prefix.startswith("If ") and ((re.fullmatch(pattern(r"If Rust binds @item, "),prefix) and body=="it gets that value")
            or (prefix=="If bound, " and re.fullmatch(pattern(r"@item gets that value"),body))):
        return "move",prefix,body
    if role=="dot" and prefix.startswith("If "):
        # Keep the binding in the conditional and the destination paired.
        present = re.fullmatch(pattern(r"If @id matches Some\((@id)\), "),prefix)
        if present and body==f"its String moved to {present[1]}":
            return "drop",prefix,body
        if (re.fullmatch(pattern(r"If @id was None, "),prefix)
                and re.fullmatch(pattern(r"it held no String and the function returned at @line"),body)):
            return "drop",prefix,body
    if returned_predicate(role,prefix,body):
        return "drop",prefix,body
    if role in ("line","branch_line") and not prefix and body in (
            "Part of this temporary was moved out, so you can’t use it as a whole",
            "Temporary partly moved; can’t use it as a whole"):
        return "move",prefix,body
    if role=="line" and not prefix and body=="This temporary hasn’t been created yet":
        return "state",prefix,body
    if role in ("dot","call") and re.fullmatch(pattern(
            r"[Tt]he mutable borrow of a temporary mutable reference created for @id ends(?: here)?"),body):
        return "end",prefix,body
    if role=="dot" and not prefix and re.fullmatch(pattern(
            r"(?:@id receives a mutable reference to a temporary mutable reference"
            r"|a temporary mutable reference borrowed for @id \(mutable\))"),body):
        return "borrow",prefix,body
    if role=="line" and not prefix and re.fullmatch(r"Parameter [1-9]\d* owns its String",body):
        return "state",prefix,body
    if role=="dot" and body in ("Rust moves the Vec that vec! creates into the for loop",
                                "Move from the vec! result to the for loop",
                                "move from the vec! result to the for loop"):
        return "move",prefix,body
    for kind,productions in grammar.items():
        if any(rule.fullmatch(body) for rule in productions):
            return kind,prefix,body
    return None,prefix,body


# These productions only decide whether the complete sentence parses.
# They never credit an event. Keep the real operands in the cited text.
_site = r"L[1-9]\d*(?::C[1-9]\d*)?"
_label = r"(?:r#)?[^\W\d]\w*"
_inline = re.compile(rf"(?<![\w#])({_label})\({_site}\)(?![\w(])")
_placed = rf"{_label}(?:\.\w+)*(?: on {_site})?"
_guard = re.compile(rf"In this guard, {_label} refers to {_label}\({_site}\)\.")
_declaration = re.compile(rf"{_label} (?:was declared on|from) {_site}\.")
_head = re.compile(pattern(
    rf"(?:(?:Parameter )?{_placed} (?:is (?:@perm|a field)|holds a mutable reference)"
    rf"|It’s a new @perm variable named {_label}(?: of type @type)?"
    rf"|{_label} shadows the captured {_label}"
    rf"|{_label} shadows {_label} on {_site}"
    rf"|The new {_label} holds a mutable reference"
    rf"|You can change the value through (?:it|{_label})"
    rf"|You (?:can|can’t) reassign {_label}"
    rf"|You can change the value through {_label}, a mutable reference)\."
))
_bracket = re.compile(
    rf"(?:{_placed} is (?:a mutable|an immutable) reference(?: to {_placed})?"
    rf"|You can read(?: and change)? {_placed} through {_placed})\."
)


def reborrow_restriction(m, drawing):
    """The stroke after a join can have an incoming shared loan on one leg.

    Check the whole pair of readings against the typed region, binding and
    exit of that same loan. A successful conflicting use refutes the claim.
    """
    from rv3_inventory import region_points
    b = m.binding
    if (not b or m.role != "line" or not m.hit or m.lane or not m.handle
            or m.endpoints != (m.handle, None) or b.name != m.column
            or len(m.symbols) != 2 or m.symbols[1] or not m.symbols[0]
            or m.symbols[0].partition("@")[0] != b.name
            or drawing.symbol_handles.get(m.symbols[0]) != m.handle
            or not m.id.startswith(m.symbols[0] + "@L")
            or drawing.chosen.get(m.handle) != b or drawing.columns.get(m.handle) != b.name):
        return False
    value = "*" + b.name
    effect = f"you can’t assign to {value} through {b.name}."
    if m.words != [
        f"While the immutable borrow of {value} lasts, {effect}",
        f"During {value}’s immutable borrow, {effect}",
    ]:
        return False
    raw = drawing.bodies[b.body]
    v = raw["vars"][b.local]
    if not v["ref"] or v["immutable_ref"] or not any(
        p["name"] == b.name and p["place"] == {"local":b.local, "projection":[]}
        and p["source"]["span"] == [b.start, b.stop] for p in v.get("names", [])
    ):
        return False
    dst = {"local":b.local, "projection":["deref"]}
    matches = []
    for loan in raw["loans"]:
        if loan["kind"] != "Shared" or loan["place"] != dst:
            continue
        issued = [e for e in raw["events"] if e["k"] == "Borrow" and
                  all(e.get(k) == loan[k] for k in ("at", "kind", "place", "loan", "store"))]
        if len(issued) != 1:
            continue
        region = set(region_points(raw["indexed"].get(str(issued[0]["region"]), "")))
        if tuple(loan["at"]) not in region:
            continue
        for e in raw["events"]:
            if (e["k"] != "LoanEnd" or e.get("imaginary") or e["place"] != dst
                    or e["loan"] != loan["loan"] or tuple(e["successor"]) in region):
                continue
            bb, end = e["at"]
            block = raw["blocks"][bb]
            if (not block["real"] or block["cleanup"] or e["at"] != block["end"]
                    or e["successor"] not in block["targets"]
                    or not all((bb, k) in region for k in range(end + 1))):
                continue
            rows = [raw["sites"][f"bb{bb}[{k}]"]["line"] for k in range(end + 1)]
            if (rows[0], rows[-1]) == (m.line, m.end) and all(m.line <= n <= m.end for n in rows):
                matches.append(loan["loan"])
    return len(set(matches)) == 1 and drawing.probe(m, b, value, "mut") == "E0502"


def qualified_argument(s, m, drawing):
    """The qualification covers the entire effect on this parameter.
    Require the complete pair in both styles, on the bound column."""
    if m.role != "dot" or not m.binding or m.binding.name != m.column:
        return False
    name = m.column
    full = (f"If the function reaches the end without returning early, any String in {name} "
            "has moved out, so nothing is left to drop.")
    short = "Without an early return, no String is left to drop."
    if s not in (full, short) or not m.words[0].startswith(
            f"Parameter {name} goes out of scope when the function returns. {full}") or not (
            m.words[1].startswith(f"{name} goes out of scope on return. {short}")):
        return False
    body = drawing.bodies[m.binding.body]
    local = m.binding.local
    slot = body["vars"][local]
    if not slot["arg"] or slot["ty"] != "std::option::Option<std::string::String>":
        return False
    part = dict(local=local, projection=[dict(downcast=1), dict(field=0)])
    root = dict(local=local, projection=[])
    sites = set()
    moved = False
    for e in body["events"]:
        if body["blocks"][e["at"][0]]["cleanup"]:
            continue
        if e["k"] == "Move" and e["place"] == part and e.get("move_out"):
            moved = True
        if e["k"] == "DropSite" and e["place"] == root and not e["replace"]:
            sites.add(tuple(e["at"]))
    return moved and len(sites) > 1


def short_borrow(s, m, drawing):
    """The shortened explanation refers to the preceding lender and conflict.

    Read both actual loans and probe the holder across the conflict even on a
    later span that carries this warning.
    """
    from dataclasses import replace
    from rv3_holder_paint import words

    b = m.binding
    if m.role != "line" or m.lane or not b or b.name != m.column:
        return False
    claim = words(m)
    if not claim:
        return False
    cause, row, owner, access, kind = claim
    if kind != "borrow" or cause != f"the mutable borrow of {owner}" or row <= b.line:
        return False
    body = drawing.bodies[b.body]
    value = body["vars"][b.local]
    ty = value["ty"].split("<", 1)[0].rsplit("::", 1)[-1]
    head = f"{b.name} owns its {ty}. You can’t use {b.name} after {cause} on L{row}. "
    brief = f"That would keep {owner} {access} borrowed."
    if (value["copy_type"] or value["ref"] or s != brief[:-1] + " across that borrow."
            or list(m.words) != [head + s, head + brief]):
        return False
    named = [q for q in drawing.bindings.get(owner, ()) if q.body == b.body and q.line <= b.line]
    if len(named) != 1:
        return False
    place = dict(local=named[0].local, projection=[])
    mutable = "Mut { kind: Default }"
    before_kind = "Shared" if access == "immutably" else mutable
    loans = [(body["sites"]["bb%d[%d]" % tuple(loan["at"])]["line"], loan["kind"])
             for loan in body["loans"] if loan["place"] == place]
    if loans.count((b.line, before_kind)) != 1 or loans.count((row, mutable)) != 1:
        return False

    def read(line):
        return drawing.probe(replace(m, line=line, end=line+1), b, b.name, conflict=True)

    conflict = "E0502" if access == "immutably" else "E0499"
    return read(row-1) == "ok" and read(row) == conflict


def parse(s,m,drawing):
    if s.endswith(("’s current reference is last used directly here.", "’s current reference.")):
        from rv3_boolean_arm import current_reference
        if current_reference(drawing, m, s):
            return "borrow"
    if s.endswith(" across that borrow."):
        return "permission" if short_borrow(s, m, drawing) else None
    if joined := getattr(drawing, "break_claims", {}).get((id(m), s)):
        return joined
    if "! copies " in s:
        from rv3_guard_positions import macro_copies
        if kind := macro_copies(drawing,m,s):
            return kind
    if m.id in getattr(drawing, "bypass_results", ()):
        from rv3_bypasses import caption
        if m.words == caption(m.column) and any(s in w.split(". ") or s.removesuffix(".") in w.split(". ")
                                              for w in m.words):
            return "assignment jump"
    if note := getattr(drawing, "conditional_notes", {}).get((id(m), s)):
        return note[0]
    if m.id in getattr(drawing, "loop_results", ()):
        from rv3_loop_exits import caption
        expected = caption(m.column)
        if m.words == expected and (s == expected[0].split(". ")[0] + "." or
                                      s in [w.split(". ")[1] for w in expected]):
            return "loop postcondition"
    if m.role in ("dot","branch_line") and "If the guard fails on L" in m.words[0] and s.endswith((" scope then.", " scope here.")):
        from rv3_guard_ends import read_clause
        return read_clause(s,m,drawing)
    if s.startswith(("If the function reaches the end without returning early, ", "Without an early return, ")):
        return "drop" if qualified_argument(s, m, drawing) else None
    kind,prefix,body=recognize(m.role,s)
    if kind:
        return kind
    if "else-if branch" in s or "() on L" in s:
        from rv3_else_if import read
        if kind := read(s,m,drawing):
            return kind
    if (("!(" in s and (" returns early" in s or "inside " in s
            or " finishes without returning early, " in s
            or " succeeds and Rust matches Some, " in s or " reaches the ? operator, " in s)) or s.startswith("There's nothing left in ")):
        from rv3_scope_exits import invocation_clause
        if kind := invocation_clause(s,m,drawing):
            return kind
    if m.binding and m.role == "dot" and " is dropped. Then " in m.words[0] and (
            s.startswith("Then ") or "borrow of " in s and " ends when " in s):
        from rv3_before_lender import ordered
        from rv3_observe import Body
        b = Body(drawing, drawing.bodies[m.binding.body], [])
        if ordered(b, m):
            if s == "Then " + m.column + " goes out of scope.":
                return "scope"
            if s == "Then " + m.column + " leaves scope." and not b.v[m.binding.local]["needs_drop"]:
                return "scope"
            if any(w.startswith(s + " Then ") for w in m.words):
                return "end"
    if (s.startswith("Then ") and "scope." in s or "? is true, " in s
            or "? is false, " in s or " is bound and the condition finishes " in s
            or " is bound and the condition is false, " in s or " is bound and the function reaches " in s
            or ".is_empty() is true, " in s or s.startswith(("If it is false, ", "When the condition is true, "))
            or "the first " in s and "?" in s or "the second " in s and "?" in s
            or "the third " in s and "?" in s or s.startswith(("If either ", "If any "))):
        from rv3_scope_exits import condition_clause
        if kind := condition_clause(s,m,drawing):
            return kind
    if "you can’t assign to *" in s and s in m.words and reborrow_restriction(m, drawing):
        return "restriction"
    # Reuse the ordinary predicate grammar for a qualified identifier.
    # With mixed or malformed qualifiers the complete sentence still has
    # to match. No free text is discarded.
    text = _inline.sub(r"\1",s)
    if text!=s and (kind:=recognize(m.role,text)[0]):
        return kind
    if m.role == "dot" and " scope after the move on L" in s and m.binding:
        from rv3_outcome_claims import chains, named_chain
        b = m.binding
        for bid, local, subject, brace, _, proof in chains(drawing.hir, drawing.bodies):
            if (bid, local, subject, brace) != (b.body, b.local, m.column, m.line):
                continue
            pair = named_chain(drawing.source, drawing.hir, drawing.bodies[bid],
                               local, proof, subject, drawing.physical)
            if pair and tuple(m.words) == pair and any(s in clauses(word) for word in pair):
                return "scope"
    if m.role in ("dot","call") and _guard.fullmatch(s):
        return "guard"
    if m.role=="header" and _head.fullmatch(text):
        return "binding"
    if m.role=="bracket" and _bracket.fullmatch(text):
        return "reference"
    if m.role in ("dot","call","line","arrow","branch_line") and _declaration.fullmatch(s):
        return "declaration"
    return None
