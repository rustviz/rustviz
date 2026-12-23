"""The claims of a page, as the page gives them: values, no English.

Beside each mark's text the page lists what it says (`claims:`), one value for
each claim, with its places, lines, holders and condition. `read` turns them
into the questions this check can decide. Of the texts' own code nothing is used
but the names of the kinds: what a kind means is what its sentence says to a
reader, and that is written down here a second time.

Kinds of question: `until` (who keeps a borrow alive, and to where), `holder`
(who holds a borrow, what a reference points to), `state` (what may be done with
a variable on a stretch of line), `move`, `drop`, `reason` (why, and what a line
does), `path` (where ways part and meet, what comes next on one of them) and
`closure` (what a closure's body does to the variables around it)."""
import json
import re
from . import sentences as say
from .source import blank


class Name(str):
    """A name as the text writes it. `place`: the one the page means by it, as
    rustc numbers it: only used to choose between variables the name fits."""
    place = None


class Names(str):
    """Several names, read as one string."""
    items, one = (), False


def name(j):
    text = j["text"] if isinstance(j, dict) else j
    # ("the List behind rest", "the Node in b": `**rest`, `*b`, as deep as the page's own place says)
    m = re.match(r"(?:the .+? (?:behind|in) |what (?=.+ holds$))(.+?)(?: holds)?$", text)
    if m and isinstance(j, dict) and j.get("place"):
        steps = j["place"].get("projection", [])
        deep = len(steps) - max([i + 1 for i, e in enumerate(steps) if e != "deref"], default=0)
        if deep: text = "*" * deep + m[1]
    n = Name(text)
    if isinstance(j, dict) and j.get("place"): n.place = place(j["place"])
    return n


def place(p):
    """rustc's place, in the spelling of `facts.rs`."""
    out = []
    for e in p.get("projection", ()):
        if e == "deref": out.append("*")
        elif isinstance(e, dict) and "field" in e: out.append(".%s" % e["field"])
        elif isinstance(e, dict) and "constant_index" in e: out.append("[%s%d]" % ("-" if e["constant_index"]["from_end"] else "", e["constant_index"]["offset"]))
        elif isinstance(e, dict) and "subslice" in e or e == "subslice": out.append("[]")
        else: out.append(None)      # (an index or a variant: not told apart by it)
    return (p["local"], tuple(out))


def several(j, one=None):
    """[names], {"All": [names]} or {"One": [names]}."""
    if isinstance(j, dict): (tag, j), = j.items(); one = tag == "One"
    l = [name(x) for x in j]
    s = Names((", ".join(l[:-1]) + (" or " if one else " and ") + l[-1]) if len(l) > 1 else "".join(l))
    s.items, s.one = tuple(l), bool(one)
    return s


def listed(l):
    s = Names(", ".join(l))
    s.items = tuple(l)
    return s


def names(s):
    """The single names of a list."""
    if isinstance(s, Names): return list(s.items)
    if isinstance(s, Name): return [s]
    if re.match(r"the [a-z]", s) and "," not in s: return [s]
    return [x.strip() for x in re.sub(r",? (and|or) ", ", ", s).split(", ") if x.strip()]


class Claim:
    """One question. `k` holds its parts; `heads`: the conditions it is told under."""
    def __init__(self, kind, form, sentence, head=(), **k):
        self.kind, self.form, self.sentence, self.heads, self.k = kind, form, sentence, tuple(head), k
    said, paired, either, told, later, line, may, row = "", False, None, False, (), None, False, None

    @property
    def head(self): return ", ".join(self.heads) or None

    def bare(self, **k):
        c = Claim(self.kind, self.form, self.sentence, (), **{**self.k, **k})
        c.said = self.said
        return c


HOW = {"Shared": "immutably", "Mutable": "mutably"}


def tagged(j):
    """An enum's value: (its case, its fields)."""
    if isinstance(j, str): return j, {}
    (t, v), = j.items()
    return t, v


def until(j):
    """How long a borrow lasts: parts of a question."""
    t, v = tagged(j)
    if t == "LastUse": return say.last_use(several(v["of"]), v["line"])
    if t == "NewValue": return say.new_value(name(v["of"]), v["line"])
    if t == "Dropped": return say.drop_of(name(v["what"]), v["line"])
    if t == "Line": return say.row(v)
    return say.while_used(several(v["by"]))


def borrows(j):
    """(everything it borrows on every way, on some)"""
    return dict(of=several(j["sure"]) if j["sure"] else several(j["open"], True), more=several(j["open"], True) if j["sure"] and j["open"] else None,
                may=not j["sure"] and not j["one"], one=j["one"])


def lacks(j):
    t, v = tagged(j)
    return {"Value": lambda: dict(form="none", here=True), "MovedOut": lambda: dict(form="moved", l=v.get("line")), "Parts": lambda: dict(form="partly", parts=several(v))}[t]()


def to(j):
    """Where a value goes, as a name `Moves.matches` knows."""
    t, v = tagged(j)
    return {"Place": lambda: name(v), "Call": lambda: v, "ArgumentFor": lambda: v, "ThisCall": lambda: "this call", "Drop": lambda: "drop", "DropHere": lambda: "drop",
            "Closure": lambda: "the closure", "ClosureFor": lambda: "the closure", "Match": lambda: "the match", "New": lambda: "?", "Building": lambda: "?", "Out": lambda: "?", "Caller": lambda: "the caller",
            "ClosureForCaller": lambda: "the closure", "ValueForCaller": lambda: "the caller"}[t]()


def caller(j):
    """Who calls the body on this line, a question of its own: "the closure's caller",
    or the function a closure is written for."""
    t, v = tagged(j)
    return [] if t == "OfFunction" else [("closure", "caller", {"f": v} if t == "Function" else {})]


BY = {"ThisCall": "this call", "ThisLine": "this line", "ForLoop": "the for loop", "Nobody": None}


def fuller(t, v):
    """A claim of the short list (23.12.: options that hardly occur are gone) with the options it had before."""
    if not isinstance(v, dict): return ("Old", "Dropped") if t == "OldDropped" else (t, v)
    v = dict(v)
    has = lambda l: {"sure": l, "open": [], "one": False, "together": False}
    if t == "Moves":
        k, w = tagged(v["to"])
        if k == "Into": v["to"] = {"Closure": None} if w == "the closure" else "Match" if w == "the match" else {"Call": w}
        elif k == "New": v["to"] = {"New": w["noun"]}
        elif w["text"].startswith("the ") and w["text"].endswith("caller"): v["to"] = {"Caller": "OfFunction"}
    elif t == "CopiedTo" and v["to"]["text"].endswith("’s caller"): v["to"] = {"text": "the caller"}
    elif t == "Reads": v.setdefault("only", False)
    elif t == "Changes": v["needs_mut"] = None
    elif t == "ChangesThrough" and "inside" not in v: v.update(what=[v["what"]], inside=False)
    elif t == "ItBorrows" and "what" in v: v["borrows"] = has(v.pop("what"))
    elif t == "IsBorrowing" and isinstance(v["borrows"], list): v["borrows"] = has(v["borrows"])
    elif t == "BorrowMade" and isinstance(v["then"], dict) and isinstance(v["then"].get("For"), list):
        v["then"] = "Made" if v["then"]["For"][0]["text"] == "the for loop" else {"For": {"All": v["then"]["For"]}}      # (until when, it doesn't say)
    elif t == "BorrowEnds" and "last" in v: v.update(why=v["last"] and {"LastUse": {"of": v["last"], "anew": False}}, line=None)
    elif t == "Borrowed" and "sure" not in v: v.update(what=[v["what"]], sure="Is", by={"All": v["by"]}, more=[])
    elif t == "Restricted" and "line" in v:
        v.update(during={"Line": v["line"]} if v["line"] else "Open", limits={"NoUse": {"what": None}} if v["limits"] == "NoUse" else {"Read": {"what": None, "copy": False}})
    elif t == "IsReference" and "text" in v["to"]: v["to"] = [v["to"]]
    elif t == "MovedOut" and "lines" in v:
        if v["whole"] and not v["may"]: return "PartsMovedOut", {"parts": v["what"], "whole": v["whole"]}
        if v["whole"]: return "MayLack", {"what": v["whole"], "ways": [{"Parts": [v["what"], v["lines"]]}], "surely": False}
        if v["may"] or len(v["lines"]) != 1: return "MayLack", {"what": v["what"][0], "ways": [{"MovedOut": {"line": l}} for l in v["lines"] or [None]], "surely": not v["may"]}
        return t, {"what": v["what"][0], "line": v["lines"][0]}
    elif t == "ItMovedOut" and "lines" in v: v.update(line=v["lines"][0] if len(v["lines"]) == 1 else None, nothing_dropped=True)
    elif t == "NotMut": v.setdefault("cell", False)
    elif t == "PartDropped": v.setdefault("left", "All")
    elif t == "TemporaryDropped": v.setdefault("rest", False); v.setdefault("when", None)
    elif t == "Is" and v["what"]["text"] == "this temporary value": return "ThisIs", {"noun": v["noun"]}
    elif t == "Is" and v["noun"] == "static": return "Static", {"name": v["what"]["text"], "outside": False}
    return t, v


def one(t, v, ctx):
    """[(kind, form, parts)] of one claim. ctx: what the claims before it were about."""
    t, v = fuller(t, v)
    n = lambda f: name(v[f])
    q = lambda kind, form, **k: [(kind, form, {a: b for a, b in k.items() if b is not None and b is not False})]
    how = HOW.get(v.get("how")) if isinstance(v, dict) else None
    # ---- a value goes somewhere
    if t == "Moves":
        ctx["moved"] = n("what")
        where = tagged(v["to"])[0]
        ctx["into"] = to(v["to"]) if where == "Place" else None
        if where == "Match": return q("move", "taken", x=n("what"))
        if where in ("Building", "Out", "New"): return q("move", "building", x=n("what"), how="moves")
        if where == "DropHere": return q("move", "dropcall", x=n("what"))
        return q("move", "moves", x=n("what"), y=to(v["to"]), how="moves", inside=where in ("ArgumentFor", "ValueForCaller"))
    if t in ("CopiedTo", "CopiedToCaller", "CopiedToCallerBorrowed", "CopiedIntoClosure"):
        ctx["moved"] = n("what")
        y = "the caller" if "Caller" in t else "the closure" if t == "CopiedIntoClosure" else n("to")
        if y == "the indexing": y = "indexing"
        return q("move", "moves", x=n("what"), y=y, how="copied")
    if t == "Indexes": ctx["moved"] = n("what"); return q("move", "moves", x=n("what"), y="indexing", how="copied")
    if t == "CopiedIntoNew": return q("move", "building", x=n("what"), how="copied", anywhere=not v.get("noun"))
    if t == "Goes": ctx["moved"], ctx["into"] = n("what"), n("to"); return q("move", "moves", x=n("what"), y=n("to"), how="copied" if v["copied"] else "moves")
    if t == "GoesAlong": return q("move", "moves", x=n("from"), y=n("whole"), how="copied" if v["copied"] else "moves") + q("move", "with", y=n("what"), it=n("from"), into=n("whole"))
    if t == "GoesWithIt": return q("move", "with", y=n("what"), it=ctx.get("moved"), into=ctx.get("into"))
    if t == "OnlyTheReference": return q("reason", "onlyref", x=ctx.get("moved"))
    if t == "CantUseAfter": return q("state", "gonewhole" if v["whole"] else "gone", x=n("what"), refused=True)
    if t == "Reads": return q("reason", "reads", x=n("what"), only=v["only"], also=v.get("also"))
    if t == "NotUsedAfter": return q("reason", "unused", x=n("what"))
    # ---- a value arrives
    if t == "Arrives": return q("move", "inside", v=v["inside"], y=n("to"), how="copied" if v["copied"] else "moves", t=v["noun"])
    if t == "Gets": return q("move", "moves", x=n("from"), y=n("what"), how="either")
    if t == "ItsDropped": return say.dropped(ctx.get("scope"), v["noun"])
    if t == "PartDropped" and v["left"] != "All": return say.dropped(n("what"), state={"IfAny": "maybe", "Rest": "rest", "RestIfAny": "restmaybe"}[v["left"]])
    if t == "PartDropped": return say.dropped(n("whole"), parts=several([v["what"]]))
    if t == "PartMoves": return q("move", "with", y=n("what"), it=n("whole"))
    if t == "NextElement": return q("holder", "next", h=n("what"), of=v["of"])
    if t == "NextMoves": return q("move", "next", y=n("to"), t=v["noun"], how="moves")
    if t == "GetsNext": return q("move", "next", y=n("what"), t=v["noun"], how="either")
    if t == "CopiedFromInside": return q("move", "moves", x="a value inside " + n("of"), y=n("to"), how="copied")
    if t == "OwnsNow": return q("move", "owns", y=n("who"), t=v["noun"])
    if t == "WaitsForLet": return q("move", "late", y=n("to"), l=v["line"])
    if t == "ClosureAt": return q("move", "late", y=n("what"), l=v["line"])
    if t == "GetsAsPart": return q("move", "field", y=n("what"), z=n("whole"))
    if t == "Completed": return q("move", "field", y=n("what"), z=n("whole"), l=v["line"])
    if t == "ChangesBehind": return q("reason", "changesthat", r=n("through"))
    if t == "Changes": return q("reason", "mustmut", x=n("what"), y=name(v["needs_mut"])) if v["needs_mut"] else q("reason", "changes", x=n("what"))
    if t == "ChangesInside": return q("reason", "changes", x=n("what"))
    if t == "ChangesThrough": ctx["through"] = n("through"); return q("reason", "changes", x=several(v["what"]), r=n("through"), inside=v["inside"])
    if t == "PointsTo": return q("holder", "now", h=n("what"), of=several(v["to"]), into=v["into"])
    if t == "NewReference": return q("move", "newvalue", y=n("what"), t="reference")
    if t == "KeepsBorrowed": return q("holder", "it", h=ctx.get("who"), of=several(v["what"]))
    if t == "HolderBorrows": ctx["who"], ctx["lent"] = n("who"), borrows(v["borrows"])["of"]; return q("holder", "has", h=n("who"), **borrows(v["borrows"]))
    if t == "ItBorrows": return q("holder", "it", h=n("who"), **borrows(v["borrows"]))
    if t == "GetsNew": ctx["anew"] = n("what"); return q("move", "newvalue", y=n("what"), t=v["noun"])
    if t == "Old":
        t, v = tagged(v)
        if t == "Value": return q("drop", "oldbehind", r=ctx.get("through"))      # ("This line changes *r through r. The old value is dropped")
        x = ctx.get("anew")
        if x: base, q = q, lambda *a, **k: base(*a, **{**k, "x": x})      # ("p.a gets a new String. The old one …": of p.a, on p's mark too)
        if t == "ValueOf": return say.old_dropped(x or name(v["what"]))
        if t == "WasEmpty": return q("drop", "oldempty")
        return {"Dropped": lambda: say.old_dropped(x), "Then": lambda: say.old_dropped(x), "IfAny": lambda: say.old_dropped(x, "maybe"), "Rest": lambda: say.old_dropped(x, "rest"), "MovedOut": lambda: say.old_dropped(x, "moved", v["line"]),
                "HadNone": lambda: q("drop", "oldmoved"), "PartsMoved": lambda: q("drop", "oldparts", parts=several(v["parts"])), "NoNeed": lambda: q("drop", "oldnone")}[t]()
    if t == "HoldsNow": return q("move", "now", y=n("what"), t=v["noun"], owns=v["owns"])
    if t == "OneMore": return q("move", "clone", y=n("what"), t=v["noun"])
    if t == "NotCloned": return q("move", "noclone")
    if t == "GetsResult": return q("move", "result", y=n("what"), t=v["noun"], f=v["of"], why="to")
    if t == "ResultMovesInto": return q("move", "result", y="the caller" if n("to").startswith("what ") else n("to"), t=v["noun"], f=v["of"], why="to", into=True)
    if t == "GetsFromResult": return q("move", "result", y=n("what"), f=v["of"], why="to")
    if t == "GetsValueOf": return q("move", "newvalue", y=n("what"))
    if t in ("ItCatches", "HoldsClosure"):
        out = [] if t == "ItCatches" else q("move", "now", y=n("what"), t="closure")
        for c in v["what"] if t == "ItCatches" else v["catches"]:
            c, w = tagged(c)
            out += q("closure", "owns", x=name(w), h=t == "HoldsClosure" and n("what") or None) if c == "Owns" else q("closure", "borrows", x=name(w[0]), how=HOW[w[1]], h=t == "HoldsClosure" and n("what") or None)
        return out or q("closure", "made")
    if t == "RunsWhenCalled": return q("reason", "lazybody", x=n("what"))
    if t == "Passed": return q("move", "param", y=n("to"), t=v["noun"], how="moves" if v["moves"] else "passes", closure=tagged(v["caller"])[0] != "OfFunction")
    # ---- a borrow
    if t == "BorrowMade":
        x, (b, w), (then, u) = n("what"), tagged(v["by"]), tagged(v["then"])
        if b == "Holders":      # ("value and rest borrow list": each its own borrow)
            ctx["several"] = (x, how, [name(h) for h in w])
            return sum((say.lent_to(x, how, h) for h in ctx["several"][2]), [])
        h = w if b == "Call" else name(w) if b in ("Holder", "Closure") else BY[b]
        ctx["lent"], ctx["who"] = x, h
        if then == "FromHere" or h is None and then == "Made": return q("holder", "from", x=x, how=how)
        if then == "Into": return q("holder", "going", x=x, how=how, f=h, by=name(u))
        if then == "For": return q("holder", "going", x=x, how=how, f=h, by=several(u))
        h = h or "this line"
        # ("Its result isn't used after this line, so the borrow ends here": the result has it, and it is over behind this line.)
        if then in ("OnlyHere", "ResultKeeps", "ResultOver"): return say.lent_to_call(x, how, h, then != "OnlyHere")
        if then == "CallerGets": return say.lent_to(x, how, h) + say.goes_to_caller(x)
        if then == "Keeps": return say.lent_to(x, how, h, until(u["until"]), several(u["who"]))
        if then == "ForLoop": return say.lent_to_loop(x, how, h)
        return say.lent_to(x, how, h, until(u) if then == "Lasts" else None)
    if t == "LoopKeeps": ctx["lent"] = n("what"); return say.lent_to_loop(n("what"), how, v["by"])
    if t == "MayComeFrom": return q("until", "stretches", h=n("who"), of=several([v["what"]]), **until(v["until"])) if v["until"] else q("until", "stretches", h=n("who"), of=several([v["what"]]))
    if t == "ArmGets": return q("until", "stretches", h=n("who"), of=several([v["what"]]), l=v["line"])
    if t == "CanKeep": return q("holder", "cankeep", h=several(v["who"]), x=ctx.get("lent"))
    if t == "IfMatches": return sum((q("until", "keeps", h=x) for x in several(v["who"]).items), [])
    if t == "BorrowLasts": return q("until", "stretches", of_x=ctx.get("lent"), **until(v))
    if t == "GoesOnInCaller": return say.goes_to_caller(ctx.get("lent"))
    if t == "ForResult": ctx["lent"] = n("what"); return say.lent_to(n("what"), how, "this line")
    if t == "IfReturned": return say.goes_to_caller(n("what"))
    if t == "CallerGetsFrom": return say.goes_to_caller(n("root"))
    if t == "CallerGetsRef": return say.goes_to_caller(n("to"), "immutable")
    if t == "ResultBorrows": return say.goes_to_caller(n("root"))      # (`how` is the borrow's, not the type's: `&mut s` can come back as a `&str`)
    if t == "ResultInto": return say.goes_to_caller(n("root"), "immutable" if how == "immutably" else "mutable")
    # ---- a borrow ends
    if t == "BorrowEnds":
        x = several(v["of"])
        w, u = tagged(v["why"]) if v["why"] else ("", {})
        why = {"LastUse": "value" if u and u.get("anew") else "used", "NewValue": "new", "NewUnused": "value", "Dropped": "old" if u and u.get("old") else "gone", "OutOfScope": "gone", "LoopOver": "loop"}.get(w, "")
        if w == "NoneUsed":      # (each of them had it to the end)
            return sum((say.borrow_ends(x, how, name(h), "used", v["line"]) for h in u["of"]), [])
        h = "the for loop" if w == "LoopOver" else name(u.get("of") or u.get("what")) if u else None
        return say.borrow_ends(x, how, h, why, v["line"])
    if t == "OtherPathBeside": return []      # (that the lines beside it are another way's: no claim about the variable)
    if t == "SameReference":
        ctx["about"] = n("who")
        return q("move", "newvalue", y=n("who"))
    if t == "StillBorrows": return q("holder", "borrows", x=ctx.get("about"), **borrows(v["borrows"]))
    if t == "AllEnd":
        x, how, hs = ctx.get("several") or (None, None, [])
        return sum((q("until", "ends", x=several([{"text": str(x), "place": None}]), how=how, l=None, why="used", h=h) for h in hs), [])
    if t == "MayEnd": return q("until", "ends", x=several(v["of"]), how=how, l=None, why="", may=True)
    if t == "NotBorrowedAfter": return q("until", "ended", x=several(v["of"]))
    if t == "StaysBorrowed": return say.stays_borrowed(n("what"), several(v["through"], not v["sure"]), v["sure"])
    if t == "Happens":
        w, u = tagged(v)
        if w == "NoneUsed": return sum((q("reason", "unused", x=name(x)) for x in u["of"]), [])
        if w == "LastUse": return q("reason", "unused", x=name(u["of"]), anew=u["anew"])
        if w == "NewValue": return q("move", "newvalue", y=name(u["of"]))
        if w == "NewUnused": return q("reason", "unused", x=name(u["of"]), anew=True)
        if w == "Dropped": return q("drop", ("oldmaybe" if u["unsure"] else "old") if u["old"] else "stillmaybe" if u["unsure"] else "dropped", x=name(u["what"]))
        if w == "OutOfScope": return say.out_of_scope(name(u["what"]))
        if w == "LoopOver": return q("path", "loopover")
        return q("path", "nobody")
    # ---- a scope ends
    if t == "OutOfScope": return say.out_of_scope(n("what"))
    if t in ("PartOutOfScope",): return say.out_of_scope(n("what"), n("whole"))
    if t == "OnlyThisEnds": return say.out_of_scope(n("what")) + q("drop", "onlythis", x=n("what"))
    if t == "BelongsTo": return q("reason", "behind", x=n("what"), y=v["whole"] and name(v["whole"]))
    if t == "IfScopeEnds": return q("drop", "dropped", x=n("what"), t=v["noun"], may=True)
    if t == "DroppedIfNeeded": return q("drop", "generic")
    if t == "DroppedIfThere": return say.dropped(ctx.get("scope"), state="maybe")
    if t == "DroppedWhen": return say.dropped(ctx.get("scope"), v["noun"], when=v["when"])
    if t == "OnlyRestWhen": return q("drop", "rest", when=v["when"], x=ctx.get("scope")) + q("drop", "always", t=v["noun"], x=ctx.get("scope"))
    if t in ("LeftDroppedWhen", "LeftDropped"): return say.dropped(ctx.get("scope"), state="rest", when=v.get("when"))
    if t == "RestDropped": return say.dropped(n("of"), state="rest")
    if t == "LeftDroppedIfAny": return say.dropped(ctx.get("scope"), state="restmaybe")
    if t == "OnlyBoxes": return q("drop", "emptybox", parts=several(v["moved"]))
    if t == "MovedBefore": return say.moved_before(parts=several(v["moved"]))
    if t == "NothingLeft": return q("drop", "nothing")
    if t == "ItMovedOut": return say.moved_before(ctx.get("scope"), v["line"]) if v["nothing_dropped"] else q("state", "moved", x=ctx.get("scope"), l=v["line"])
    if t == "PartMovedBefore": return say.moved_before(n("what"), v["line"])
    if t == "NeverGetsValue": return q("move", "neverset", y=n("what"))
    if t in ("TemporaryDropped", "TemporaryEmpty", "TemporaryLeft", "TemporaryPart", "TemporaryOnly", "TemporaryMaybe", "ThisIs"):
        return q("drop", {"TemporaryDropped": "temporary", "TemporaryEmpty": "tempempty", "TemporaryLeft": "templeft", "TemporaryPart": "temppart", "TemporaryOnly": "temponly", "TemporaryMaybe": "tempmaybe", "ThisIs": "temphere"}[t], t=v["noun"], rest=v.get("rest"), when=v.get("when"))
    # ---- a state
    if t == "NotInScope": return q("state", "early", x=n("what"), l=v["line"])
    if t == "LoopItems": return q("reason", "loopitems")
    if t == "MovedOut": return q("state", "moved", x=n("what"), l=v["line"])
    if t == "CantUse": return q("state", "gone", x=n("what"))
    if t == "DeadCodeCounts": return q("state", "dead", x=n("what"))
    if t == "NoValue": return q("state", "none", x=n("what"), here=not v["yet"])
    if t == "PartsMovedOut": return q("state", "partly", x=n("whole"), parts=several(v["parts"]))
    if t == "StillUsable": return q("state", "still", x=several(v["what"]))
    if t == "MayLack":
        # ("s may have moved on L5", "s.0 may have moved on L5", "s may have no value": on some of the ways here, not on all)
        out, moved, sure = [], [], v["surely"]
        for l in v["ways"]:
            w, u = tagged(l)
            if w == "Parts" and any(tagged(m)[0] == "MovedOut" for m in v["ways"]): moved += u[1]      # ("s or a part of it may have moved on L5 or L9")
            elif w == "MovedOut": moved.append(u.get("line"))
            elif w == "Parts" and sure and len(v["ways"]) > 1: out += q("state", "gone", x=n("what"), certain=True)      # (not the same part on every way)
            elif w == "Parts": out += q("state", "partly", x=n("what"), parts=several(u[0]) if u[0] else None, some=not sure, certain=sure)
            else: out += q("state", "none" if sure and len(v["ways"]) == 1 else "gone" if sure else "some", x=n("what"), **({"here": True} if sure else {}))
        if moved: out += q("state", "gone" if sure else "mayhave", x=n("what"), ls=[l for l in moved if l], certain=sure)
        return out
    if t == "LacksWhen": return sum((q("state", x=n("what"), when=c, **lacks(l)) for l, c in v["ways"]), []) + q("state", "mayhave", x=n("what"))
    if t == "GivenBack": return q("state", "value", x=n("what"), when=v["when"]) + q("state", "mayhave", x=n("what"))
    if t == "WholeOnly": return q("state", "value", x=n("what"), when=v["when"]) + q("state", "mayhave", x=n("what"))
    if t == "Unclear":
        return {"PartMoved": lambda: q("state", "partly", x=n("what"), some=True), "PartGone": lambda: q("state", "partly", x=n("what")), "AllOrPart": lambda: q("state", "gonewhole", x=n("what")),
                "Nothing": lambda: q("state", "none", x=n("what"), here=True), "MayHaveMoved": lambda: q("state", "mayhave", x=n("what")), "OnSomeWays": lambda: q("state", "some", x=n("what"))}[v["why"]]()
    if t == "ClosureBorrows": return q("holder", "closure", x=n("what"), how=how)
    if t == "Borrowed":
        by = several(v["by"])
        out = say.borrowed(several(v["what"]), how, by, v["sure"] == "Is")
        for m in v["more"]:
            on, r = tagged(m["on"])
            a, b = {"Until": (None, r), "From": (r, None), "Between": r}.get(on, (None, None))
            out += q("holder", "also", x=several(v["what"]), how=how, by=several(m["by"]), a=a, b=b, some=on == "Perhaps")
        return out
    if t == "Reserved": return q("state", "reserved", x=n("what"))
    if t == "Restricted":
        limit, l = tagged(v["limits"])
        during, d = tagged(v["during"])
        what = l.get("what") if isinstance(l, dict) else None
        return say.limited(n("what"), {"NoUse": "nothing", "NoMove": "not move"}.get(limit, "read"), during, d if during in ("Line", "LoopOn") else None,
                           several(d) if during == "Used" else name(d) if during == "Dropped" else None, what and several(what), copy=l.get("copy") if isinstance(l, dict) else None)
    if t == "NotUsedAnyMore": return q("reason", "unused", x=n("what"), anew=v["anew"])
    if t == "IsReference": return q("holder", "points", x=n("what"), of=several(v["to"]), into=v["into"], ref=v["noun"])
    if t == "IsBorrowing": return q("holder", "borrows", x=n("what"), t=v["noun"], **borrows(v["borrows"]))
    if t == "HoldsBorrowing": return q("holder", "borrows", x=n("what"), t=v["noun"], owns=v["owns"], **borrows(v["borrows"]))
    if t == "ComesFromOneOf": return q("holder", "oneof", x=n("what"), of=several(v["from"], True), t=v["noun"])
    if t == "Is": return q("state", "value", x=n("what"), t=v["noun"])
    if t == "Holds": return q("state", "value", x=n("what"), t=v["noun"], owns=v["owns"])
    if t == "CanChange": return q("state", "change", x=ctx.get("about"), r=v["through"] and name(v["through"]))
    if t == "NoName": return q("reason", "noname")
    if t == "OnlyReads": return q("state", "onlyread", r=n("because"))
    if t == "NotMut": return q("state", "notmut", x=n("what"), cell=v["cell"])
    # ---- a closure's body
    if t == "ClosureDoes":
        r, w = tagged(v["runs"])
        return q("closure", "does", x=n("what"), does=v["does"], runs=r, h=name(w) if r in ("Each", "Once") else None, when=v["when"], sure=v["sure"])
    # ---- a mark of the page
    if t == "Barred":
        d, w = tagged(v["does"])
        return say.barred(n("what"), n("lender"), how, "BorrowedMut" if d == "Borrowed" and w["mutably"] else d, v["line"])
    if t == "GuardReads": return q("path", "guardreads", x=n("what"))
    if t == "Tested": return q("path", "tested", x=n("what"))
    if t == "CallerGetsThis": return q("move", "callergets", t=v["noun"])
    if t in ("PathsMeet", "PathsPart", "PathEnds"): return q("path", {"PathsMeet": "meet", "PathsPart": "part", "PathEnds": "over"}[t])
    if t == "OneSkips": return q("path", "skips", a=v["from"], b=v["to"], one=True)
    if t == "Skips": return q("path", "skips", a=v["from"], b=v["to"], tested=v["tested"])
    if t == "CameWith": return q("move", "camewith", y=n("what"), z=n("whole"))
    if t == "Next":
        d, w = tagged(v["does"])
        return q("path", "next", x=n("what"), does="BorrowedMut" if d == "Borrowed" and w["mutably"] else d, l=v["line"], sure=v["sure"])
    if t == "CallerGetsResult": return q("move", "result", f=v["of"], why="caller")
    if t == "ResultGoesOn": return q("move", "result", f=v["of"], why="caller", inside=True)
    if t == "ResultIsTemporary": return q("move", "result", f=v["of"], why="temporary")
    if t == "Static": return q("reason", "static", x=v["name"], outside=v["outside"])
    if t in ("WayNeverRuns", "NeverRuns"): return q("reason", "never", way=t == "WayNeverRuns")
    return q("unread", "", t=t)


HEAD = re.compile(r"(?:When |In the .+ arms?\b|On |After the |If its pattern matches)", re.S)


def cut(s):
    """The conditions of "When a, when b"."""
    out, t = [], blank(s.replace("’", "_"))
    a = 0
    for m in re.finditer(r", (?=(?:when|in the|on|after the) )", t):
        d = t[a:m.start()]
        if any(d.count(x) != d.count(y) for x, y in ("()", "[]", "{}")): continue
        out.append(s[a:m.start()]); a = m.end()
    return out + [s[a:]]


def sentences(text, n):
    """The n claims' own words, for the reader of a verdict; the whole text if it can't be cut."""
    t, out, a = blank(text.replace("’", "_")).replace("\n", " "), [], 0
    for m in re.finditer(r"; |(?<=\.) (?=\S)", t):
        d = t[a:m.start()]
        if d.endswith("..") or any(d.count(x) != d.count(y) for x, y in ("()", "[]", "{}")): continue
        out.append(text[a:m.start()]); a = m.end()
    out.append(text[a:])
    return out if len(out) == n else [text] * n


def read(line, text=""):
    """All questions of one mark's `claims:` line."""
    out, ctx = [], {}
    told = json.loads(line)
    for s, words in zip(told, sentences(text, len(told))):
        when, c = s.get("when"), s["claim"]
        at, heads, may = None, [], False
        while True:
            t, v = tagged(c)
            if t == "FromLine": at, c = v["line"], v["claim"]
            elif t == "When": heads += [v["when"]]; c = v["claim"]
            elif t == "May": may, c = True, v
            else: break
        if when: heads.insert(0, when)
        heads = [h for x in heads for h in cut(x)]
        # ("On L13, a is borrowed …", on an arrow that lies further down: asked of that line.)
        row = next((int(m[1]) for h in heads if (m := re.fullmatch(r"On L(\d+)", h))), None)
        heads = [h for h in heads if not re.fullmatch(r"On L\d+", h)]
        arm = any(h.startswith("In this arm") for h in heads)      # (behind the guard on this row: some of its ways)
        heads = [h for h in heads if not h.startswith("In this arm")]
        # ("In this arm, s gets a new String. Then the old one is dropped.": under the words of the sentence before.)
        if t == "Old" and v == "Then" and not heads and out: heads, may = list(out[-1].heads), may or out[-1].may
        if t == "OutOfScope": ctx["scope"] = name(v["what"])
        if isinstance(v, dict) and isinstance(v.get("what"), dict) and "text" in v["what"]: ctx["about"] = name(v["what"])      # ("s owns a String. You can read and change it")
        for kind, form, k in one(t, v, ctx) + (caller(v["caller"]) if isinstance(v, dict) and "caller" in v else []):
            w = k.pop("when", None)
            if kind == "closure" and w: k["when"], w = cut(w), None      # (a test in the closure's body)
            q = Claim(kind, form, words, heads + (cut(w) if w else []), **k)
            q.said, q.either, q.line = {"WholeOnly": "GivenBack"}.get(t, t), None, at      # (a sentence without words in front holds on every way through its row, whatever the one before it was told under)
            q.may = may or k.get("may") is True and form in ("ends", "dropped") or arm
            if form in ("ends", "dropped"): q.k.pop("may", None)
            q.n, q.row = len(out), row
            out.append(q)
    # ("s is borrowed by a, until L9 by b, perhaps also by c", "a and b keep this borrow": all who are named.)
    for form in ("borrowed", "keeps"):
        named = [n for c in out if c.form in (form, "also" if form == "borrowed" else form) for n in names(c.k.get("by") or c.k.get("h") or "")]
        for c in out:
            if c.form == form: c.k["all"] = listed(named)
    longer = any(c.form == "cankeep" for c in out)
    for c in out:
        if c.form == "lend" and longer: c.k["longer"] = True
        # ("When c is true, …. When c is false, …": both ways are told, so neither says "only then".)
        c.paired = len(c.heads) == 1 and any(len(d.heads) == 1 and d.heads != c.heads and test(d.heads[0]) == test(c.heads[0]) for d in out)
    return out


def test(h):
    """The test a condition names, without its outcome."""
    if h.lower().startswith("in the") or re.search(r" arms?( on L\d+)? ran$", h): return "In the arm"
    return re.sub(r" (is true|is false|matches|doesn’t match|succeeds|returns early|runs|doesn’t run|was true|was false|ran|let[s]? it through)\b", " ?", h)
