"""Reader for the student-facing English in a drawing.

Recognize the complete predicate, including its complements. The lexicon
is independent of the V2 fact and template catalogues. A word or an
identifier alone isn't an assertion. The short names on call glyphs and
headers have their own productions. Return the path clause separately
from the action so it can be checked at the participant and row.
"""
from functools import lru_cache
import re


def clauses(words):
    return [s.strip() for s in re.split(r"(?<!\.\.)(?<=\.)\s+|\n+",words) if s.strip()]


# Source tokens, line citations, and natural descriptions of projected
# places. No free-text wildcard for the rest of a sentence.
atoms={
    "test":r"(?:\(?@item(?:\(\))?(?: [=!<>]+ (?:@item(?:\(\))?|\d+))?\)?(?: is (?:false|true))?|the comparison is (?:false|true))",
    "lines":r"@line(?:, @line)*(?:,? (?:or|and) @line)?",
    "target":r"(?:@obj|@item in @fn|argument \d+ of @fn|the (?:\? operator|caller|for loop|conversion))",
    "piece":r"(?:the (?:value from @obj|contents of the result of @fn))",
    "side":r"(?:left|right)",
    "id":r"(?:r#)?[\w]+",
    "type":r"(?:&(?:mut )?)?(?:\w+::)*\w+(?:<[^<>\n.]+>)?",
    "req":r"(?: \(requires mut on @item\))?",
    "line":r"L\d+",
    "fn":r"(?:@\w+|[a-zA-Z_]\w*)(?:::\w+)*!?",
    "perm":r"(?:im)?mutable",
    "how":r"(?:im)?mutably",
    "ord":r"(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|\d+(?:th|nd|st|rd))",
    "item":r"(?:\*+|&(?:mut )?)?@id(?:\.@id|\[(?:\w+|…|\d*\.\.\d*)\])*(?: from @line)?",
    "list":r"(?:@item, )*@item(?:,? and @item)?",
    "nth":r"(?:@ord, )*@ord(?:,? and @ord)?",
    "tag":r"(?:@fn(?:\(…\))?|[?])",
    "obj":r"(?:(?:the (?:@nth fields?|@tag (?:part|payload)|@id value|contents|indexed element|value|allocation|(?:@perm )?reference|return value|target|result|@tag|@tag field)|field @id|element \d+) (?:of|in|from|for) ){0,4}(?:@tag in @item|@item(?: in @fn)?|argument \d+ of @fn|the @type reached through @item|the (?:@id in @item|slice returned by @call|return value|success value from \?|caller|closure|captured @item)|@tag(?:’s result)?|the (?:iterable|iterator item|resulting slice|value behind @item)|this (?:temporary|iterator)|a temporary(?: (?:tuple|array|@id))?|element \d+ of the new vector)",
    "value":r"(?:the (?:result of @call|value moved from @obj)|an? (?:copy of @obj|constant|@noun (?:moved from|to) @obj))",
    "deny":r"(?:(?:(?:move|replace) (?:all of )?@obj(?: as a whole)?, )?(?:change|assign to) @obj or borrow @obj mutably|use @obj (?:directly|as a whole)|(?:access|change|use) @obj through @obj)",
    "ref":r"(?:an? |the )?@perm reference",
    "call":r"(?:@fn(?:\([\w .,&*+-]*\))?|@item|the call(?: (?:in|to) @fn)?|the comparison|the operator|the closure|\?)",
    "kind":r"(?:@perm |planned mutable )?(?:re)?borrow",
    "noun":r"(?:@perm reference|@type guard|@type|value(?: of (?:a Copy type|type @type))?|Copy value|tuple|array|closure|slice|pair|struct|iterator|reference|resource|raw pointer|function pointer)",
    "arm":r"(?:the (?:if|else|then) branch|the path that (?:skips the if body|evaluates the right operand)|the (?:short-circuit path|loop (?:body|exit)|successful match|failed match|else block|loop|match|guard)|match arm \d+|the [\w \t@.,:(){};=!<>&*\[\]+?&\'\"…/|#-]{1,128} arm)",
    "timing":r"(?: once the let ends on @line| at binding \(@line\))?",
}


def pattern(s):
    # '@' followed by a built-in nonterminal.
    return re.sub(r"@([a-z]+)",lambda m:"(?:"+pattern(atoms[m[1]])+")",s)


# Match the actual boundary of a path phrase. Commas inside tuple
# patterns and argument lists are part of the Rust syntax.
path=re.compile(pattern(
    r"(?:(?:When \? returns early on @lines|On return at @lines|In (?:either arm|@arm)|On (?:this path|either path|the other path|the first pass|each pass(?: where [^,\n]{1,120})?)"
    r"|After (?:the loop ends on @tag|the paths rejoin|the loop|the match|the if|the join|initialization|two \? operations succeed)"
    r"|On unwind|Inside the (?:inner )?closure|While polling @item|At the join"
    r"|For values other than [^,\n]{1,80}|(?:If|When) [^,\n]{1,168}|On (?:the |early )?return at @lines)"
    r", )"
),re.I)


# Use full matches. Lowercasing only the first English word keeps types
# and student identifiers intact in the matched string.
grammar={}


def rules(kind,*forms):
    for form in forms:
        grammar.setdefault(kind,[]).append(re.compile(pattern(form),re.I))


rules("track",
    r"The gray stretch skips code outside @arm",
    r"This line tracks @item in @arm",
    r"This line shows @item until @item goes out of scope",
    r"The function has finished using @item directly",
    r"Body of the closure (?:passed to @fn|on line \d+)",
    r"The _ pattern binds no name",
    r"A temporary value with no variable name",
    r"@item, (?:an? )?(?:@perm(?: reference)?(?: parameter)?|field|parameter|reference)",
    r"No reassignment",
)
rules("state",
    r"@item (?:still |now )?owns (?:its|an?) @noun(?: here)?@timing",
    r"@item (?:still |now )?holds (?:its|an?) @noun(?: here)?@timing",
    r"@item (?:still owns its @type|still holds a value) before the paths rejoin",
    r"@item has no value yet",
    r"Rust is still evaluating its initializer",
    r"(?:The new )?@item isn’t in scope (?:yet|until its let ends)",
    r"@item gets its value when Rust finishes constructing @item",
    r"@item is @ref(?: to @obj)?",
)
rules("scope",
    r"(?:Parameter )?@item (?:goes out of scope|leaves scope)(?: (?:when the function returns|on return(?: at @line)?|with @item))?",
    r"(?:Execution leaves this scope|Scope ends|(?:Execution )?returns? at @line) without initializing @item",
    r"(?:The scope for @item ends(?: here)?|End of scope for @item)",
)
rules("drop",
    r"(?:Its )?(?:resource|value) (?:is )?dropped",
    r"(?:The value in )?@obj (?:is )?dropped(?: here)?",
    r"Rust drops @list(?: here)?",
    r"Rust drops @obj(?: here)?",
    r"(?:There is )?[Nn]othing (?:is )?left to drop",
    r"(?:No|The) resource (?:is )?dropped",
    r"Rust checks a drop flag and drops @obj only if it still holds a value",
    r"@obj dropped if initialized",
    r"Rust drops the old value in @obj before replacing it",
    r"Old value in @obj dropped",
)
rules("trait",
    r"@obj has a (?:non-)?Copy type",
    r"(?:This (?:@type(?: value)?|tuple|array)|@item) isn’t Copy",
    r"(?:This value’s type|The type of @item|@type) implements Copy(?:, so the copy leaves @item initialized)?",
    r"(?:Its type is Copy|The original stays initialized)",
)
rules("move",
    r"Both fields of @item’s Some part move out, so you can’t use @item as a whole",
    r"(?:Move|Copy) from @obj(?: to @obj)?",
    r"@obj (?:was |may have been |may have )?moved(?: out)?(?: on an earlier path)?(?:, so you can’t (?:read it here|use @obj as a whole))?",
    r"@list (?:were |may have been )?moved out",
    r"(?:Part of @obj may have (?:been )?moved(?: out)?|Possible partial move|Possible move of @obj)",
    r"(?:This )?moves (?:the value in )?@obj(?: to @obj)?",
    r"Moving @obj out means you can’t use @obj as a whole",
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
    r"(?:(?:You )?can |)(?:read, (?:copy, )?borrow(?:, change)? or (?:move|change)|(?:read|borrow|move|change)) (?:@obj|it)(?: here)?",
    r"You can still read @list",
    r"@list still usable",
    r"(?:No whole use of @obj|No read here|Unusable|No direct (?:access|use)(?: to @obj)?)",
    r"You can’t (?:read|use|move|reassign|change|assign to|access) @obj(?: here| as a whole| directly(?: here)?)?",
    r"You can read @obj, but can’t (?:move it, )?(?:assign to it|change it) or borrow it mutably",
    r"(?:While|During) (?:the |an? )?@kind of @obj(?: from @line)?(?: lasts)?, you can’t (?:move @obj, )?(?:change it|assign to it) or borrow it mutably",
    r"@obj is read-only (?:while borrowed through @list|during the immutable borrow)",
)
rules("borrow",
    r"@obj is (?:(?:@how borrowed)|borrowed @how)(?: through @list)?",
    r"@obj borrowed(?: for @call)? \(@perm\)",
    r"@call (?:re)?borrows @obj @how(?: (?:as @item|for formatting))?(?: \(requires mut on @item\))?(?: until the call returns)?",
    r"@kind of @obj(?: for @call)?",
    r"(?:The |An? )?@kind of @obj starts here",
    r"The immutable reference @item keeps (?:the mutable borrow of @obj active|@obj mutably borrowed)",
    r"@item (?:receives|gets) @ref to @obj",
)
rules("end",
    r"(?:The )?@kind of @obj ends (?:when @call returns|on return (?:in|from) @call|after this step|here)",
    r"(?:The )?@kind of @obj ends",
    r"This (?:re)?borrow ends here(?: if \? fails)?",
)
rules("use",
    r"(?:This is the )?last direct use of (?:the (?:current )?reference in )?@obj",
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
    r"The guard borrows @obj @how for @item, preventing reassignment",
    r"@obj borrowed for @obj \(@perm\)",
    r"(?:An? )?@kind from @line",
    r"@obj (?:stays|is) borrowed through @item’s last direct use",
    r"Rust keeps @obj borrowed through the last direct use of @item",
    r"(?:The )?@kind of @obj continues through @item",
)
rules("reserve",
    r"Rust prepares to borrow @obj mutably for the call@req",
    r"Prepare a mutable borrow of @obj@req",
)
rules("end",
    r"The checker stops tracking a possible @kind of @obj(?: created for @item)? here",
    r"A possible @kind of @obj(?: created for @item)? ends",
    r"(?:The )?@kind of @obj(?: (?:created|used) for @item)? ends(?: here| on return in @call| when @call returns)?(?: on both paths)?",
    r"The @kind of @obj ends for @id and continues for @id",
    r"The @kind of @obj ends when the comparison @item [=<>!]+ @item finishes",
)
rules("permission",
    r"Only some incoming paths leave @obj fully initialized, so you can’t use it as a whole",
    r"@obj isn’t initialized on every path",
    r"(?:No value left to read|No whole use|Read-only here|Direct access blocked|Allocation still owned)",
    r"@obj may have no value(?: here)?",
    r"You can’t use @obj after this",
    r"You can’t read @obj, but it still owns its allocation",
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
    r"The variant of @obj determines what is dropped",
    r"No @type left to drop",
    r"Rust checks a drop flag before dropping @obj",
    r"@obj dropped if its flag is set",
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
    r"This call borrows @obj @how",
    r"Rust uses a temporary @perm reference to access @obj",
    r"Temporary @perm reference for @obj",
)
rules("track", r"Gray lines skip code outside @arm")
rules("capture",r"(?:The closure in )?@obj captures @ref to @obj")
rules("state",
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
    r"(?:This function returns without using the caller’s reference in @obj|Leave @obj unused)",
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
    r"The value extracted by \? moves to @obj, leaving its old location empty",
    r"@obj receives ownership of the payload from @call’s result",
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
    r"@obj’s resource is dropped when the function returns",r"@obj dropped on return",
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
    r"While @line prepares to borrow @obj mutably, you can’t (?:move it, )?change it or borrow it mutably",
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
    r"@obj (?:gets|holds) @ref to (?:the value in @item’s @tag variant|the next element of @obj)",
    r"@obj starts this branch borrowed",
    r"@fn borrows @obj @how and copies (?:its value for )?the @side operand",
    r"@fn uses @ref to @fn’s result for formatting",
    r"Format through @ref to @fn’s result in @fn",
    r"The guard borrows @obj immutably",r"The guard’s immutable borrow prevents reassigning @obj",
    r"@fn borrows @fn’s temporary result @how",
    r"Rust borrows (?:this|the) guard @how",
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
    r"Leave parameter \d+ unused",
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
    r"Reassigning @item ends tracking of this loan through the old reference",
    r"Tracking through the old @item ends",
    r"The @kind of @obj and its @kind end (?:when @call returns|on return from @call)",
    r"Its lifetime continues",
    r"The @kind of @obj ends when @test and continues when @test",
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
    r"@item\(\) can read @obj because @fn borrows @obj mutably only when called",
    r"@item\(\) reads @obj before @fn borrows it mutably",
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
    r"@call can read @obj because @fn borrows @obj mutably only when called@req",
    r"@call reads @obj before @fn borrows it mutably@req",
    r"Mutable borrow of @obj for @call@req",
    r"The mutable borrow of @obj takes effect as the reference enters the new value",
    r"Mutable borrow of @obj during construction",
    r"Rust prepares to borrow @obj mutably for the new value",
    r"Prepare a mutable borrow of @obj for the new value",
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
    r"This writes through @obj, a mutable reference yielded by the loop over @obj",
    r"The loop over @obj writes through @obj",
    r"This writes through the mutable RefCell borrow obtained via @obj",
    r"The write uses the RefMut obtained via @obj",
)

glyph=re.compile(pattern(r"(?:@fn|\?|[+\-*/%=!&|<>]+|@item)"))


@lru_cache(maxsize=131072)
def recognize(role,s):
    if role=="fn" and glyph.fullmatch(s):
        return "callee","",s
    if not s.endswith(".") and role!="header":
        return None,"",s
    body=s.removesuffix(".")
    prefix=""
    while (m:=path.match(body)):
        prefix+=m[0]
        body=body[m.end():]
    for kind,productions in grammar.items():
        if any(rule.fullmatch(body) for rule in productions):
            return kind,prefix,body
    return None,prefix,body


def parse(s,m,drawing):
    kind,prefix,body=recognize(m.role,s)
    return kind
