"""The sentences about borrows, ends of scope and drops, each as one question.

The page's reader (`claims.py`) calls these and nothing else, so the judge never
sees how a page writes a claim. For a page with other claims only the reader
changes: it hands over names (`claims.name`, which keeps the page's own place
beside the text), rows, and "immutably" or "mutably". The numbers are those of
the closed list of 28 sentences.

    3  borrowed, limited      a loan in force, who has it, and until which row
    5  barred                 a loan that something on a row has broken
   13  lent_to_call           a loan nobody keeps when the call returns
   14  lent_to, lent_to_loop  a loan, who holds it, where it is over
   15  stays_borrowed         a loan in a value that arrives here
   16  goes_to_caller         a loan that leaves the function
   17  borrow_ends            a loan that isn't in force behind this row
   21  out_of_scope           22  dropped      23  old_dropped      24  moved_before

Each gives [(kind, form, parts)], the judge's own form. The words in front are
no part of it: a claim's conditions are tried on the ways through its row
(`verdict.Judge.under`), "may" is `Claim.may`, and a sentence without either is
taken to hold on every way."""


def ask(kind, form, **parts):
    return [(kind, form, {a: b for a, b in parts.items() if b is not None and b is not False})]


# -- where a borrow is over ------------------------------------------------
def last_use(of, line): return dict(end="use", end_of=of, end_line=line)
def new_value(of, line): return dict(end="new", end_of=of, end_line=line)
def drop_of(of, line): return dict(end="drop", end_of=of, end_line=line)
def row(line): return dict(end="line", end_line=line)
def while_used(of): return dict(end="used", end_of=of)


# -- borrows ---------------------------------------------------------------
def borrowed(xs, how, by=None, sure=True):
    """3: "s is borrowed immutably by r." `by`: all who hold it. Not `sure`: "may be"."""
    return ask("holder", "borrowed" if sure else "maybe", x=xs, how=how, by=by or None)


def limited(x, what, during=None, line=None, by=None, parts=None, whole=False, copy=None):
    """3: "Until L9, you can read s but not change or move it." `what`: "read",
    "nothing", "not move". `during`: "Line" (until `line`), "Used" (while `by` is
    used), "Dropped" (until `by` is dropped), "Loop", "LoopOn", "Open"."""
    k = dict(x=x, during=during, dl=line, dby=by)
    if what == "nothing": return (ask("state", "limit", **{**k, "x": parts}) if parts else []) + ask("state", "limit", whole=whole or bool(parts), **k)
    if what == "not move": return ask("state", "pinned", **k)
    return ask("state", "readonly", parts=parts, copy=copy, **k)


def barred(x, lender, how, does, line=None):
    """5: "r needs the borrow of s, and L7 changes s, so you can't use r any more."
    `line` None: this row does it."""
    return ask("path", "barred", x=x, how=how, lender=lender, does=does, l=line)


def lent_to_call(x, how, call, result_keeps=False):
    """13: "push borrows s mutably until it returns." `call` "this line": told
    without a name."""
    return ask("holder", "lend", x=x, how=how, h=call, here=True, returns=not result_keeps)


def lent_to(x, how, holder, until=None, keeps=None):
    """14: "r borrows s mutably until r's last use on L9." `keeps`: told of a call
    whose result these variables hold ("max borrows v, and m keeps this borrow")."""
    return ask("holder", "lend", x=x, how=how, h=holder, keep=keeps, **(until or {}))


def lent_to_loop(x, how, by="this line"):
    """14: "… until the loop ends." """
    return lent_to(x, how, by, keeps="the for loop")


def stays_borrowed(x, by, sure=True):
    """15: "It borrows s, so s stays borrowed while o is used." """
    return ask("holder", "stays", x=x, by=by, sure=sure)


def goes_to_caller(x, ref=None):
    """16: "What the caller gets borrows what list points to." """
    return ask("holder", "back", x=x, ref=ref)


def borrow_ends(xs, how, holder=None, why="", line=None):
    """17: "r isn't used after this, so the immutable borrow of s ends here."
    `why`: "used", "gone" (dropped or out of scope), "new" (another value for
    `holder`), "loop", "" (not told). `line`: where it ends, None: here."""
    return ask("until", "ends", x=xs, how=how, l=line, why=why, h=holder) if why else [("until", "ends", {**ask("", "", x=xs, how=how, l=line, h=holder)[0][2], "why": ""})]


# -- ends of scopes and drops ----------------------------------------------
def out_of_scope(x, whole=None):
    """21: "s goes out of scope." Without a condition: on every way through this row."""
    return ask("drop", "scope", x=x, z=whole)


def dropped(x=None, noun=None, parts=None, state="all", when=None):
    """22: "Its String is dropped here." `state`: "all"; "maybe" ("If it still has
    its value, …"); "rest" ("What is left of it …"); "restmaybe"."""
    if state == "all": return ask("drop", "dropped", x=x, t=noun, parts=parts, when=when)
    return ask("drop", {"maybe": "stillmaybe", "rest": "rest", "restmaybe": "leftmaybe"}[state], x=x, when=when)


def old_dropped(x=None, state="all", line=None):
    """23: "The old value of s is dropped." `state`: "all"; "maybe" ("If s still has
    its old value, …"); "rest"; "moved" (none: it moved on `line`)."""
    return ask("drop", {"all": "old", "maybe": "oldmaybe", "rest": "oldrest", "moved": "oldmoved"}[state], x=x, l=line)


def moved_before(x=None, line=None, parts=None):
    """24: "Its value moved on L5, so nothing is dropped here." `parts`: only these moved."""
    if parts: return ask("drop", "before", parts=parts)
    return ask("drop", "itsmoved", l=line) if x is None else ask("drop", "notdropped", x=x, l=line)
