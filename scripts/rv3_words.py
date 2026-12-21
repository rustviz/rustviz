"""Token boundaries and source vocabulary for the independent SVG readers."""
import re


def clauses(words):
    return [s.strip() for s in re.split(r"(?<!\.\.)(?<=\.)\s+|\n+",words) if s.strip()]


# The subject of a generated description has sentence case only at
# the opening. Test whole English phrases. Rust names such as String,
# The::new and the Move variant stay case-sensitive anywhere.
subject=re.compile(r"(?<![\w.:#])(?:This (?:temporary|iterator)\b|The value (?:for|in|behind|returned by|moved from)\b|Parameter [1-9]\d*\b)")


def interior_subject(sentence):
    return subject.search(sentence,1)


# Source tokens, line citations, and natural descriptions of projected
# places. No free-text wildcard for the rest of a sentence.
atoms={
    "lhs":r"\**@id(?:\.@id(?:\(\w*\))?|\[\w+\]|::@id)*",
    "incoming":r"(?:the value moved from @obj|@fn’s result|the new @id value)",
    "test":r"(?:\(?@item(?:\(\))?(?: [=!<>]+ (?:@item(?:\(\))?|\d+))?\)?(?: is (?:false|true))?|the comparison is (?:false|true)|the @line slice (?:is (?:non)?empty|(?:has (?:fewer than )?|doesn’t have exactly )\d+\+? elements?))",
    "lines":r"@line(?:, @line)*(?:,? (?:or|and) @line)?",
    "target":r"(?:@obj|@item in @fn|argument \d+ of @fn|the (?:\? operator|caller|for loop|conversion))",
    "piece":r"(?:the (?:value from @obj|contents of the result of @fn))",
    "side":r"(?:left|right)",
    "id":r"(?:r#)?[\w]+",
    "type":r"(?:&(?:mut )?)?(?:\[\w+\]|(?:\w+::)*\w+(?:<[^<>\n.]+>)?)",
    "req":r"(?: \(requires mut on @item\))?",
    "line":r"L\d+",
    "fn":r"(?:@\w+|[a-zA-Z_]\w*)(?:::\w+)*!?",
    "perm":r"(?:im)?mutable",
    "how":r"(?:im)?mutably",
    "ord":r"(?:first|second|third|fourth|fifth|sixth|seventh|eighth|ninth|tenth|\d+(?:th|nd|st|rd))",
    "item":r"(?:\*+|&(?:mut )?\**)?(?:@id(?:\(\))?|\(\*+@id\))(?:\.@id(?:\(\))?|\[(?:\w+|…|\w*\.\.=?\w*)\])*(?: from @line)?",
    "list":r"(?:@item, )*@item(?:,? and @item)?",
    "alternatives":r"(?:(?:@item, )*@obj,? or @obj|the (?:@ord, )*@ord,? or @ord field of @tag in @item|the @nth fields of @tag or @obj|the @tag part, (?:@tag part, )+or @obj|@id in the @tag variant or @id in the @tag variant of @item)",
    "nth":r"(?:@ord, )*@ord(?:,? and @ord)?",
    "tag":r"(?:@fn(?:\(…\))?|[?])",
    "obj":r"(?:@tag in |the value behind |the temporary reference to |the target of the reference moved from |(?:the (?:@nth fields?|last element|slice \d+\.\.\d+|payload|@tag (?:part|payload)|@id value|contents|indexed element|value|allocation|(?:@perm )?reference|return value|target|result|@tag|@tag field)|field (?:@id|number \d+)|element \d+) (?:of|in|from|for) ){0,4}(?:@item in the @tag variant of @item|@tag in @item|@item(?: in @fn)?|parameter \d+|the for loop|@tag inside the returned @tag|the try block|what the copy of @item points to|argument \d+(?: of (?:@fn|the closure|this invocation)| stored in the future)?|(?:the )?static @fn|the repetition count in @fn|@fn’s (?:@side operand|argument|receiver)|the slice of @item starting at \d+|the slice of @item excluding the first \d+ and last \d+ elements|the slice from @call|the (?:pointer|reference|boxed value) returned by @fn|the future’s output|the closure’s result|union @item|\(\*@item\)\[\d+\]|the @type reached through @item|the (?:@id in @item|slice returned by @call|return value|success value from \?|caller|closure|captured @item)|@tag(?:’s result)?|the (?:iterable|iterator item|resulting slice|value behind @item)|this (?:temporary(?: from @line)?|iterator)|a temporary(?: (?:tuple|array|@id))?|element \d+ of the new vector)",
    "value":r"(?:the (?:result of @call|value moved from @obj)|an? (?:copy of @obj|constant|@noun (?:moved from|to) @obj))",
    "deny":r"(?:(?:(?:move|replace) (?:all of )?@obj(?: as a whole)?, )?(?:change|assign to) @obj or borrow @obj mutably|use @obj (?:directly|as a whole)|(?:access|change|use) @obj through @obj)",
    "ref":r"(?:an? |the )?@perm reference",
    "call":r"(?:@fn(?:\([\w .,&*+-]*\))?|@item\(\)|@item|the captured @item|the call(?: (?:in|to) @fn)?|the comparison|the operator|the closure|\?)",
    "kind":r"(?:@perm |planned mutable )?(?:re)?borrow",
    "noun":r"(?:@perm reference|@type guard|@type|value(?: of (?:a Copy type|type @type))?|Copy value|tuple|array|closure|slice|pair|struct|iterator|reference|resource|raw pointer|function pointer)",
    "patternarm":r"the [\w \t@.,:(){};=!<>&*\[\]+?&\'\"…/|#-]{1,128} arm",
    "arm":r"(?:the (?:if|else|then) branch|the else-if branch(?!, when )|the inner (?:if|else) branch|the path that (?:skips the if body|evaluates the right operand)|the (?:assertion|short-circuit path|loop (?:body|exit)|successful match|failed match|else block|loop|match|guard)|match arm \d+|@patternarm)",
    "timing":r"(?: once the let ends on @line| at binding \(@line\))?",
}


def pattern(s):
    # '@' followed by a built-in nonterminal.
    return re.sub(r"@([a-z]+)",lambda m:"(?:"+pattern(atoms[m[1]])+")",s)


# Match the actual boundary of a path phrase. Commas inside tuple
# patterns and argument lists are part of the Rust syntax.
path=re.compile(pattern(
    r"(?:(?:When \? returns early on @lines|On return at @lines|In (?:either arm|@arm|the @id! macro|the if [\w.: '\"()&<>!=*+-]{1,52} branch)|On (?:this path|either path|the other path|the first pass|each pass(?: where [^,\n]{1,120})?)"
    r"|On the (?:break|continue) at L\d+|(?:Before|After) the @ord reassignment"
    r"|After (?:the move on @line|both iterators run out|the loop ends on @tag|the paths rejoin|the loop|the match|the if|the join|initialization|(?:two|three|four|five) \? operations succeed)"
    r"|With the @ord pattern(?: in @arm)?|When @patternarm runs|When \.await completes|On either break|On unwind|Inside the (?:inner )?closure|While polling (?:@item(?:’s future)?|this future)|On the failure branch|On failure|At the join|At the block’s exit|By the end of @line"
    r"|When matching Some, the first \? succeeds and the second \? fails"
    r"|When [\w.:*()?&<>, \x22]{1,41}\?(?: on L\d+)? (?:succeeds|fails|returns early on L\d+)"
    r"|For values other than [^,\n]{1,80}|(?:If|When) [^,\n]{1,168}|On (?:the |early )?return at @lines)"
    r", )"
),re.I)


# Identify competing claims within a *whole* hover. The two clauses
# may come from separate witnesses, or differ in just one style.
_reassignment = pattern(r"(@ord)")
timing = re.compile(r"(Before|After) the "+_reassignment+r" reassignment, ")
_subject = pattern(r"(@lhs)")
_no_drop = re.compile(r"(?:[Tt]his write runs no destructor for |[Nn]o destructor for )"+_subject+r"\.")
_replaced = re.compile(r"(?:Rust drops the old value in "+_subject+r"(?: before replacing it)?|[Oo]ld value in "+_subject+r" dropped|Rust runs the Box destructor for the old value in "+_subject+r"|[Bb]ox destructor for the old value in "+_subject+r" runs)\.")
_dropped = re.compile(r"(?:Rust drops "+_subject+r" here|"+_subject+r" dropped|[Tt]he value in "+_subject+r" is dropped here)\.")
_writes = re.compile(r"(?:"+_subject+r" (?:is written here\.|(?:now )?(?:holds|owns|gets|receives) )|(?:[Tt]his assignment writes a new value to |[Ww]rite to )"+_subject+r"(?:\.| ))")


def replacement_issues(words):
    if "drop" not in words and "destructor" not in words:
        return
    latest={}
    pending=set()
    yes={}
    no={}
    for part in clauses(words):
        heading=timing.match(part)
        step=heading[2] if heading else None
        s=part[heading.end():] if heading else part
        while (cue:=path.match(s)):
            s=s[cue.end():]
        if written:=_writes.match(s):
            place=next(group for group in written.groups() if group)
            if not re.match(_subject+r" receives ",s):
                pending.discard(place)
            latest[place]=step
        if vacant:=_no_drop.fullmatch(s):
            place=vacant[1]
            no.setdefault(place,set()).add(step or latest.get(place))
        if old:=_replaced.fullmatch(s):
            place=next(group for group in old.groups() if group)
            yes.setdefault(place,set()).add(step)
            if not step and place in latest:
                pending.add(place)
        if drop:=_dropped.fullmatch(s):
            place=next(group for group in drop.groups() if group)
            if place in latest:
                yield "write then drop",place
    for place in no.keys() & yes.keys():
        if None in no[place] or None in yes[place] or no[place] & yes[place]:
            yield "conflicting destructor",place
    for place in sorted(pending):
        yield "replacement out of order",place
