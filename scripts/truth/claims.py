"""The sentences of the page as claims, and what decides each.

Kinds: `until` (who keeps a borrow alive, and to where: see `until.py`),
`holder` (who holds a borrow, what a reference points to), `state` (what may be
done with a variable on a stretch of line), `move` (what moves or is copied
where, what a variable gets), `drop` (what is dropped, or not) and `reason`
(why, and what a line does). A sentence with "When …", "In the … arm", "On each
pass" keeps that as its head: see `fork.py`. Nothing here knows how a sentence
came to be: it is read as a student reads it. One sentence may hold several
claims ("s moves to t; you can’t use s after this")."""
import re
from .source import blank

NAME = r"(?:\*|&)*\(?[*&]*[A-Za-z_][\w₀-₉]*!?\)?(?:\.\*?\w+|\[[^\]\s]*\])*"
WITHIN = r"(?:the (?:rest|value|values|field \w+) (?:inside|of) |an element of |one of the values inside |a value inside |a part of |the (?:temporary )?[\w:]+ inside )"
SUBJ = rf"(?:{WITHIN})*(?:{NAME}|\(parameter \d+\))(?: from L\d+)?"
LIST = rf"{SUBJ}(?:, {SUBJ})*(?:,? (?:and|or) {SUBJ})?"
CODE = r"the (?:for )?loop|the match|the (?:if|while) let|the let else|the closure passed to [\w:.!]+|the closure|this call|the caller"
HOLD = rf"(?:(?:{CODE})(?: or (?:{SUBJ}))?|{LIST})"
HOW = r"(?P<how>immutably|mutably)"
WHEN = r"(?P<when>(?:when|in) .+)"


class Claim:
    def __init__(self, kind, form, sentence, head=(), **k):
        self.kind, self.form, self.sentence, self.heads, self.k = kind, form, sentence, tuple(head), k

    @property
    def head(self): return ", ".join(self.heads) or None

    part, paired = "", False

    def bare(self, **k):
        c = Claim(self.kind, self.form, self.sentence, (), **{**self.k, **k})
        c.part = self.part
        return c


def _blank(text): return blank(text.replace("’", "_")).replace("\n", " ")


def split(text):
    """Sentences. (`v1.iter`, `{ text, .. }` and "a. b" in a string end none.)"""
    out, a, t = [], 0, _blank(text)
    for m in re.finditer(r"(?<=\.) (?=\S)", t):
        if t[:m.start()].endswith("..") or _depth(t[a:m.start()]): continue
        out.append(text[a:m.start()]); a = m.end()
    return (out + [text[a:]]) if text else []


def _depth(t): return sum(t.count(c) for c in "([{") - sum(t.count(c) for c in ")]}")


def _cut(text, sep, once=False):
    """Split at `sep` outside brackets and strings."""
    out, a, t = [], 0, _blank(text)
    for m in re.finditer(re.escape(sep), t):
        if _depth(t[a:m.start()]): continue
        out.append(text[a:m.start()]); a = m.end()
        if once: break
    return out + [text[a:]]


def names(s):
    s = re.sub(r",? (and|or) ", ", ", s)
    return [x.strip() for x in s.split(", ") if x.strip()]


UNTIL = rf"(?:until L\d+|until the loop ends|until that borrow ends|while .+? (?:is|are) used), "
LINE = [
    ("holder", "borrowed", rf"^(?P<x>{LIST}) (?:is|are) borrowed {HOW}(?: by (?P<by>{HOLD}))?$"),
    ("holder", "maybe", rf"^(?P<x>{LIST}) may (?P<still>still )?be borrowed {HOW}(?: by (?P<by>{HOLD}))?$"),
    ("holder", "points", rf"^(?P<x>{SUBJ}) is (?:an? )(?P<ref>immutable reference|mutable reference|&\S+(?: \S+)*?) (?:to|into) (?P<of>{LIST})$"),
    ("holder", "borrows", rf"^(?P<x>{SUBJ}) (?:holds|owns|is) (?:an? |its )?(?P<what>.+?) that (?P<may>may )?borrows? (?:either )?(?P<of>{LIST})$"),
    ("holder", "closure", rf"^the closure borrows (?P<x>{LIST}) {HOW}$"),
    ("state", "limit", rf"^{UNTIL}you can’t use (?P<x>.+?)(?P<whole> as a whole)?$"),
    ("state", "readonly", rf"^{UNTIL}you can read (?P<x>{SUBJ}) but not change(?P<move> or move)? it$"),
    ("state", "readonly", rf"^you can read (?P<x>{SUBJ}) but not change(?P<move> or move)? it here$"),
    ("state", "pinned", rf"^{UNTIL}you can’t move (?P<x>{SUBJ}) or assign to it$"),
    ("state", "some", rf"^(?P<x>{SUBJ}) has a value on only some of the ways here, so you can’t use it$"),
    ("state", "none", rf"^(?P<x>{SUBJ}) has no value (?:yet|here, so you can’t use it)$"),
    ("state", "early", rf"^you can’t use (?P<x>{SUBJ}) yet: its let ends on L(?P<l>\d+)$"),
    ("state", "early", rf"^(?P<x>{SUBJ}) isn’t in scope until its let ends on L(?P<l>\d+)$"),
    ("state", "dead", rf"^you can’t use (?P<x>{SUBJ}) here, because Rust also counts code that never runs$"),
    ("state", "moved", rf"^(?P<x>{SUBJ})’s value moved out(?: on L(?P<l>\d+))?$"),
    ("state", "mayhave", rf"^(?P<x>{SUBJ})’s value may have moved out, so you can’t use (?P<y>{SUBJ})$"),
    ("state", "movedwhen", rf"^(?P<x>{SUBJ})’s value moved out(?: on L(?P<l>\d+))? {WHEN}, so you can’t use (?P<y>{SUBJ}) here$"),
    ("state", "partwhen", rf"^(?P<part>{LIST}) moved out(?: on L(?P<l>\d+))? {WHEN}, so you can’t use (?P<x>{SUBJ}) as a whole here$"),
    ("state", "gone", rf"^you can’t use (?P<x>{SUBJ})(?: here)?(?: until it gets a new value)?$"),
    ("state", "gonewhole", rf"^you can’t use (?P<x>{SUBJ}) as a whole(?: here)?$"),
    ("state", "partly", rf"^a part of (?P<part>{SUBJ}) (?P<may>may have )?moved out(?P<some> on some of the ways here)?(?: on L\d+)?, so you can’t use (?P<x>{SUBJ}) as a whole(?: here)?$"),
    ("state", "partly", rf"^(?P<parts>.+?) (?P<may>may have )?moved out(?P<some> on some of the ways here)?(?: on L\d+)?, so you can’t use (?P<x>{SUBJ}) as a whole(?: here)?$"),
    ("state", "still", rf"^you can still use (?P<x>{LIST})$"),
    ("state", "notmut", rf"^(?P<x>{SUBJ}) isn’t mut, so you can’t (?:change|assign to) it$"),
    ("state", "onlyread", rf"^you can only read it, because (?P<r>{SUBJ}) is an immutable reference$"),
    ("state", "change", rf"^you can read and change it(?: through (?P<r>{SUBJ}))?$"),
    ("state", "value", rf"^(?P<x>{SUBJ}) (?:holds|owns) (?P<what>.+)$"),
    ("reason", "unused", rf"^(?P<x>{SUBJ}) isn’t used any more$"),
    ("reason", "never", r"^this line never runs$"),
]
BORROWS = rf"the (?P<how>immutable|mutable) borrows? of (?P<x>{LIST}) ends? here"
FN = r"(?:<.+?>::)?[\w:₀-₉]+!?|the \S+ operator|[^\w\s]\S*|the closure|this call"
DEST = rf"(?:the caller|the closure|the for loop|the loop|the \S+ operator|this call|[\w]+(?:::[\w<>]+)+!?|{SUBJ})"
END = r"(?P<until> until .+| for as long as .+| only on this line|, only on this line)?"
EVENT = [
    ("until", "ends", rf"^(?P<h>{SUBJ}|the closure) isn’t used after this, so {BORROWS}$", "used"),
    ("until", "ends", rf"^(?P<h>{SUBJ}|the closure) isn’t used again with this value, so {BORROWS}$", "value"),
    ("until", "ends", rf"^the new value of (?P<h>{SUBJ}) isn’t used, so {BORROWS}$", "value"),
    ("until", "ends", rf"^nothing uses it after this, so {BORROWS}$", ""),
    ("until", "ends", rf"^the old value of (?P<h>{SUBJ}) is dropped, so {BORROWS}$", "old"),
    ("until", "ends", rf"^(?P<h>{SUBJ}) gets a new value, so {BORROWS}$", "new"),
    ("until", "ends", rf"^(?P<h>{SUBJ}) (?:is dropped|goes out of scope), so {BORROWS}$", "gone"),
    ("until", "ends", rf"^(?P<h>the (?:for )?loop) is over, so {BORROWS}$", "loop"),
    ("until", "ends", rf"^{BORROWS}$", ""),
    ("until", "ended", rf"^(?P<x>{LIST}) (?:isn’t|aren’t) borrowed any more after this$"),
    ("until", "stretches", rf"^(?:the borrow lasts|(?P<h>{SUBJ}) may come from (?P<of>{LIST}), so this borrow goes on)(?P<until> .+)$"),
    ("until", "keeps", rf"^(?P<h>{SUBJ}) keeps this borrow$"),
    ("holder", "stays", rf"^(?P<x>{SUBJ}) stays borrowed through (?P<by>{HOLD})$"),
    ("holder", "it", rf"^it borrows (?:either )?(?P<of>{LIST}), so .+ (?:stays?|count as) borrowed while (?P<h>{SUBJ}) is used$"),
    ("holder", "now", rf"^(?P<h>{SUBJ}) now points to (?P<of>{LIST})$"),
    ("holder", "next", rf"^(?P<h>{SUBJ}) points to the next element of (?P<of>{LIST})$"),
    ("holder", "from", rf"^(?P<x>{SUBJ}) is borrowed {HOW} from here on$"),
    ("holder", "going", rf"^(?P<f>this line|{FN}|{HOLD}) borrows (?P<x>{LIST}) {HOW} for (?:the value that goes into )?(?P<by>{SUBJ})$"),
    ("holder", "lend", rf"^(?P<h>.+?) borrows (?P<x>{LIST}) {HOW}(?:, and (?P<keep>{HOLD}) keeps this borrow)?{END}$"),
    ("holder", "has", rf"^(?P<h>{SUBJ}) (?P<may>may )?borrows? (?:either )?(?P<of>{LIST})$"),
    ("holder", "back", rf"^the caller gets back (?P<what>an? .+?) (?:to|into|that comes from) (?P<x>{LIST})(?:, so .+ stays? borrowed while the result is used)?$"),
    ("holder", "back", rf"^what the caller gets back borrows (?P<x>{LIST}) {HOW}, so .+ stays? borrowed while the result is used$"),
    # -- what a variable may be used for afterwards
    ("state", "gone", rf"^you can’t use (?P<x>{SUBJ}) after this(?: until it gets a new value)?$"),
    ("state", "gonewhole", rf"^you can’t use (?P<x>{SUBJ}) as a whole after this(?: until it gets a new value)?$"),
    # -- moves and copies
    ("move", "late", r"^(?:this value|this \w+’s value|what .+ returns) goes into (?P<y>.+) when the let ends on L(?P<l>\d+)$"),
    ("move", "field", rf"^(?P<y>{SUBJ}) gets its value when (?P<z>{SUBJ}) is complete, on L(?P<l>\d+)$"),
    ("move", "field", rf"^(?P<y>{SUBJ}) gets (?:its|a new) value as part of (?P<z>{SUBJ})$"),
    ("move", "dropcall", rf"^(?P<x>{SUBJ}) moves into (?P<f>(?:\w+::)*drop) and is dropped here$"),
    ("move", "building", rf"^(?P<x>{SUBJ}) (?P<how>moves) out here, into a value that is being built$"),
    ("move", "building", rf"^(?P<x>{SUBJ}) is (?P<how>copied) here, into a value that is being built$"),
    ("move", "next", rf"^the next (?P<t>.+?) (?:moves|is (?P<how>copied)) (?:to|into) (?P<y>{SUBJ})$"),
    ("move", "next", rf"^(?P<y>{SUBJ}) gets the next (?P<t>.+)$"),
    ("move", "result", rf"^what (?P<f>.+?) returns goes into the value that the caller gets$", "caller"),
    ("move", "result", rf"^what (?P<f>.+?) returns is a temporary value$", "temporary"),
    ("move", "result", rf"^the caller gets what (?P<f>.+?) returns$", "caller"),
    ("move", "result", rf"^the (?P<t>.+?) that (?P<f>.+?) returns moves (?:to|into) (?P<y>{DEST})$", "to"),
    ("move", "result", rf"^(?P<y>{SUBJ}|the caller) gets the (?P<t>.+?) that (?P<f>.+?) returns$", "to"),
    ("move", "inside", rf"^the (?P<t>.+?) inside (?P<v>Some|Ok|Err|[A-Z]\w*(?:::\w+)*) (?:(?P<how>moves)|is (?P<how2>copied)) (?:to|into) (?P<y>{DEST})$"),
    ("move", "moves", rf"^(?P<x>{SUBJ}) (?P<how>moves) (?:to|into) (?P<y>{DEST})(?:, and (?P<also>{LIST}) with it)?$"),
    ("move", "moves", rf"^(?P<x>{SUBJ}) is (?P<how>copied) (?:to|into) (?P<y>{DEST})(?:, and (?P<also>{LIST}) with it)?(?:, so what .+ points to stays borrowed while the result is used)?$"),
    ("move", "with", rf"^(?P<y>{SUBJ}) goes with it$"),
    ("move", "param", rf"^the (?P<closure>closure’s )?caller (?P<how>passes|moves) (?P<t>.+?) (?:as|into) (?P<y>{SUBJ})$"),
    ("move", "newvalue", rf"^(?P<y>{SUBJ}) gets a new (?P<t>.+)$"),
    ("move", "neverset", rf"^(?P<y>{SUBJ}) never gets a value$"),
    ("move", "owns", rf"^(?P<y>{SUBJ}) owns it now$"),
    ("move", "owns", rf"^(?P<y>{SUBJ}) owns the (?P<t>.+?) now$"),
    ("move", "now", rf"^(?P<y>{SUBJ}) now (?P<verb>holds|owns) (?:an? |its )?(?P<t>.+)$"),
    ("move", "clone", rf"^(?P<y>{SUBJ}) is one more (?P<t>\w+) for the same value$"),
    ("move", "noclone", r"^the value itself isn’t cloned$"),
    # -- drops
    ("drop", "scope", rf"^(?P<x>{SUBJ}) goes out of scope(?: with (?P<z>{SUBJ}))?$"),
    ("drop", "dropped", rf"^(?P<x>{SUBJ}) goes out of scope and (?:its (?P<t>.+?) is|is) dropped$"),
    ("drop", "dropped", rf"^(?P<x>{SUBJ}) goes out of scope and (?P<parts>{LIST}) (?:is|are) dropped with it$"),
    ("drop", "itsmoved", r"^its value moved out on L(?P<l>\d+)(?:, so nothing is dropped here)?$"),
    ("drop", "notdropped", rf"^(?P<x>{SUBJ}) moved out(?: on L(?P<l>\d+))? before, so it isn’t dropped here$"),
    ("drop", "oldmoved", r"^the old one moved out on L(?P<l>\d+), so there is nothing to drop$"),
    ("drop", "nothing", r"^nothing is left to drop$"),
    ("drop", "novalue", r"^it had no value left, so nothing is dropped$"),
    ("drop", "emptybox", rf"^(?P<parts>{LIST}) moved out(?: on L(?P<l>\d+))? before, so only the empty box(?:es)? (?:is|are) dropped$"),
    ("drop", "before", rf"^(?P<parts>{LIST}) moved out(?: on L(?P<l>\d+))? before$"),
    ("drop", "rest", rf"^(?:the rest of (?P<x>{SUBJ})|what is left of it) is dropped$"),
    ("drop", "old", r"^the old one is dropped(?: here)?$"),
    ("drop", "oldmaybe", r"^if it still had its old one, that is dropped$"),
    ("drop", "stillmaybe", r"^if it still has its value, that is dropped here$"),
    ("drop", "generic", r"^if its value needs a drop, it is dropped here$"),
    ("drop", "itswhen", rf"^its (?P<t>.+?) is dropped here {WHEN}$"),
    ("drop", "temporary", r"^the temporary (?P<t>.+?) is dropped here$"),
    ("drop", "temporary", r"^the (?P<t>.+?) is dropped here$"),
    # -- what a line does
    ("reason", "reads", rf"^this only reads (?P<x>{LIST})$"),
    ("reason", "calls", r"^this line calls (?P<f>.+)$"),
    ("reason", "mustmut", rf"^this line changes (?P<x>{SUBJ}), so (?P<y>{SUBJ}) must be mut$"),
    ("reason", "changesthat", rf"^this line changes the value that (?P<r>{SUBJ}) points to$"),
    ("reason", "changes", rf"^this line changes (?P<x>{LIST})(?: through (?P<r>{SUBJ}))?$"),
    ("reason", "lazybody", r"^its body runs only when (?P<x>.+?) is called$"),
    ("reason", "unused", rf"^(?P<x>{SUBJ}) isn’t used after this$"),
]
LINE = [(k, f, re.compile(p), w) for k, f, p, *w in LINE]
EVENT = [(k, f, re.compile(p), w) for k, f, p, *w in EVENT]
FIRST = re.compile(r"(You|The|This|It|Its|Nothing|What|If|One|A|An|Until|While|In|On|After|When|Either)\b(?=[ ’])")
HEAD = re.compile(r"(?:When |In the .+ arms?\b|On (?:each|the first|a later) pass|After the (?:last pass|loop)|Either way|If its pattern matches)")


def behead(s):
    """("When f(a, b) is true, x moves.") -> (["When f(a, b) is true"], "x moves.")"""
    heads = []
    while HEAD.match(s) or heads and re.match(r"when ", s):
        # (A pattern may hold a comma of its own: the head ends where its verb has come.)
        parts = _cut(s, ", ")
        for n in range(1, len(parts)):
            h = ", ".join(parts[:n])
            if re.match(r"[Ww]hen ", h) and not re.search(r" (is true|is false|matches|doesn’t match|succeeds|returns early|runs|doesn’t run)\b", h): continue
            if re.match(r"In the ", h) and not re.search(r" arms?( on L\d+)?$", h): continue
            break
        else: break
        heads.append(h); s = ", ".join(parts[n:])
    return heads, s


def lower(s): return FIRST.sub(lambda m: m[1].lower(), s, count=1) if FIRST.match(s) else s


def read(text, line_mark):
    """All claims of one mark's text."""
    out, last, moved, lent, test = [], None, None, None, None
    for whole in split(text):
        heads, s = behead(whole)
        s = s[:-1] if s.endswith(".") else s
        s = re.sub(r", either way$", "", s)
        # ("Either way": with the condition named before it, and without it)
        either = "Either way" in heads and test
        heads = [h for h in heads if h != "Either way"]
        if len(heads) == 1: test = heads[0]
        for part in _cut(s, "; "):
            part = lower(part)
            for kind, form, pat, why in (LINE if line_mark else EVENT + LINE[:4]):
                g = pat.match(part)
                if not g: continue
                k = {a: b for a, b in g.groupdict().items() if b}
                if "how2" in k: k["how"] = k.pop("how2")
                if form == "with": k["it"] = moved
                elif "x" not in k and (form in ("change", "onlyread") or kind == "drop") and last: k["x"] = last
                if form in ("lend", "going"): lent = k["x"]
                if form == "stretches" and part.startswith("the borrow") and lent: k["of_x"] = lent
                if form in ("moves", "dropcall", "building", "param"): moved = k.get("x") or k["y"]
                if form not in ("lend", "back", "ends") and (k.get("y") or k.get("x")): last = k.get("x") if kind != "move" or form in ("moves", "building", "dropcall") else k["y"]
                if why: k["why"] = why[0]
                if k.get("how") in ("mutable", "immutable"): k["how"] = {"mutable": "mutably", "immutable": "immutably"}[k["how"]]
                out.append(Claim(kind, form, whole, heads, **k))
                out[-1].part = part
                if either: out[-1].either = either
                break
            else:
                out.append(Claim("unread", "", whole, heads)); out[-1].part = part
    for c in out:
        # ("When c is true, …. When c is false, …": both ways are told, so neither says "only then".)
        c.paired = len(c.heads) == 1 and any(len(d.heads) == 1 and d.heads != c.heads and _test(d.heads[0]) == _test(c.heads[0]) for d in out)
    return out


def _test(h):
    """The test a head names, without its outcome."""
    if h.startswith("In the"): return "In the arm"
    return re.sub(r" (is true|is false|matches|doesn’t match|succeeds|returns early|runs|doesn’t run)\b", " ?", h)
