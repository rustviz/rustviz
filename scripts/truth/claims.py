"""The sentences of the page as claims, and what decides each.

Kinds of this hand-in: `until` (who keeps a borrow alive, and to where: see
`until.py`), `holder` (who holds a borrow, what a reference points
to) and `state` (what may be done with a variable on a stretch of line). A
sentence of another kind is counted as `later`. Nothing here knows how a
sentence came to be: it is read as a student reads it."""
import re

NAME = r"(?:\*|&)*\(?[*&]*[A-Za-z_][\w₀-₉]*!?\)?(?:\.\*?\w+|\[[^\]\s]*\])*"
SUBJ = rf"(?:the value inside |an element of )*(?:{NAME}|\(parameter \d+\))(?: from L\d+)?"
LIST = rf"{SUBJ}(?:, {SUBJ})*(?:,? (?:and|or) {SUBJ})?"
HEAD = r"^(?:(When .+?|In the .+? arms?(?: on L\d+)?(?:, when .+?)?|On each pass|After the (?:last pass|loop)|Either way), )"
HOW = r"(immutably|mutably)"
HOLD = rf"(?:the (?:for )?loop|the closure passed to [\w:.!]+|the closure|this call|{LIST})"


class Claim:
    def __init__(self, kind, form, sentence, head=None, **k):
        self.kind, self.form, self.sentence, self.head, self.k = kind, form, sentence, head, k


def split(text):
    """Sentences. (`v1.iter`, `String::from` hold no space after their dot.)"""
    return re.split(r"(?<=\.) (?=\S)", text) if text else []


def names(s):
    s = re.sub(r",? (and|or) ", ", ", s)
    return [x.strip() for x in s.split(", ") if x.strip()]


LINE = [
    ("holder", "borrowed", rf"^(?P<x>{LIST}) (?:is|are) borrowed (?P<how>immutably|mutably)(?: by (?P<by>{HOLD}))?\.$"),
    ("holder", "points", rf"^(?P<x>{SUBJ}) is (?:an? )(?P<ref>immutable reference|mutable reference|&\S+(?: \S+)*?) (?:to|into) (?P<of>{LIST})\.$"),
    ("holder", "borrows", rf"^(?P<x>{SUBJ}) (?:holds|owns) (?:an? |its )?(?P<what>.+?) that borrows (?P<of>{LIST})\.$"),
    ("state", "limit", rf"^(?:Until L\d+|Until the loop ends|Until that borrow ends|While .+? (?:is|are) used), you can’t use (?P<x>.+?)(?P<whole> as a whole)?\.$"),
    ("state", "readonly", rf"^(?:Until L\d+|Until the loop ends|Until that borrow ends|While .+? (?:is|are) used), you can read (?P<x>{SUBJ}) but not change(?P<move> or move)? it\.$"),
    ("state", "pinned", rf"^(?:Until L\d+|Until the loop ends|Until that borrow ends|While .+? (?:is|are) used), you can’t move (?P<x>{SUBJ}) or assign to it\.$"),
    ("state", "some", rf"^(?P<x>{SUBJ}) has a value on only some of the ways here, so you can’t use it\.$"),
    ("state", "none", rf"^(?P<x>{SUBJ}) has no value yet\.$"),
    ("state", "early", rf"^You can’t use (?P<x>{SUBJ}) yet: its let ends on L(?P<l>\d+)\.$"),
    ("state", "dead", rf"^You can’t use (?P<x>{SUBJ}) here, because Rust also counts code that never runs\.$"),
    ("state", "moved", rf"^(?P<x>{SUBJ})’s value moved out(?: on L(?P<l>\d+))?\.$"),
    ("state", "gone", rf"^You can’t use (?P<x>{SUBJ})(?: until it gets a new value)?\.$"),
    ("state", "partly", rf"^(?:A part of (?P<part>{SUBJ}) (?:may have )?|(?P<parts>.+?) (?P<may>may have )?)moved out(?: on L\d+)?, so you can’t use (?P<x>{SUBJ}) as a whole\.$"),
    ("state", "still", rf"^You can still use (?P<x>{LIST})\.$"),
    ("state", "notmut", rf"^(?P<x>{SUBJ}) isn’t mut, so you can’t (?:change|assign to) it\.$"),
    ("state", "onlyread", rf"^You can only read it, because (?P<r>{SUBJ}) is an immutable reference\.$"),
    ("state", "change", rf"^You can read and change it(?: through (?P<r>{SUBJ}))?\.$"),
    ("state", "value", rf"^(?P<x>{SUBJ}) (?:holds|owns) (?P<what>.+)\.$"),
    ("later", "unused", rf"^(?P<x>{SUBJ}) isn’t used any more\.$"),
    ("later", "never", r"^This line never runs\.$"),
]
BORROWS = rf"the (?P<how>immutable|mutable) borrows? of (?P<x>{LIST}) ends? here"
EVENT = [
    ("until", "ends", rf"^(?P<h>{SUBJ}|the closure) isn’t used after this, so {BORROWS}\.$", "used"),
    ("until", "ends", rf"^(?P<h>{SUBJ}|the closure) isn’t used again with this value, so {BORROWS}\.$", "value"),
    ("until", "ends", rf"^(?P<h>{SUBJ}) gets a new value, so {BORROWS}\.$", "new"),
    ("until", "ends", rf"^(?P<h>{SUBJ}) (?:is dropped|goes out of scope), so {BORROWS}\.$", "gone"),
    ("until", "ends", rf"^(?P<h>[Tt]he (?:for )?loop) is over, so {BORROWS}\.$", "loop"),
    ("until", "ends", rf"^[Tt]he (?P<how>immutable|mutable) borrows? of (?P<x>{LIST}) ends? here\.$", ""),
    ("holder", "lend", rf"^(?P<h>.+?) borrows (?P<x>{LIST}) (?P<how>immutably|mutably)(?:, and (?P<keep>{HOLD}) keeps this borrow)?(?P<until> until .+| for as long as .+| only on this line|, only on this line)?\.$"),
    ("holder", "stays", rf"^(?P<x>{SUBJ}) stays borrowed through (?P<by>{HOLD})\.$"),
    ("holder", "it", rf"^It borrows (?P<of>{LIST}), so .+ (?:stays?) borrowed while (?P<h>{SUBJ}) is used\.$"),
    ("holder", "now", rf"^(?P<h>{SUBJ}) now points to (?P<of>{LIST})\.$"),
]


def read(text, line_mark):
    """All claims of one mark's text."""
    out, head = [], None
    last = None
    for s in split(text):
        whole = s
        m = re.match(HEAD, s)
        if m: head = m[1]; s = s[m.end():]; s = s[0].upper() + s[1:] if re.match(r"(you|the|this|it) ", s) else s
        for kind, form, pat, *why in (LINE if line_mark else EVENT + LINE[:3]):
            g = re.match(pat, s)
            if g:
                k = {a: b for a, b in g.groupdict().items() if b}
                if "x" not in k and form in ("change", "onlyread") and last: k["x"] = last
                if k.get("x"): last = k["x"]
                if why: k["why"] = why[0]; k["how"] = {"mutable": "mutably", "immutable": "immutably"}[k["how"]]
                out.append(Claim(kind, form, whole, head, **k))
                break
        else: out.append(Claim("later" if not line_mark else "unread", "", whole, head))
    return out
