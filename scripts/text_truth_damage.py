#!/usr/bin/env python3
"""text_truth_damage.py --pages DIR PROGRAM.rs... : does the check notice a false sentence?

Takes sentences the check confirmed, makes each false by a hand-written rule
and counts how many it contradicts, by rule. The false word is taken from the
page itself, from a mark whose own sentence was confirmed, so that the changed
sentence is really false:
  other holder   the holder is a variable that holds no borrow there
  other target   a reference points to a variable it doesn't borrow
  how            immutably / mutably, immutable / mutable turned round
  other row      a borrow, or its limit, told where the variable is free
  usable         "moved out" / "can't use" told of a variable that is usable
  not usable     "owns …" told of a variable that is moved out, "You can read
                 and change it" of one that is lent mutably
  mut            "isn't mut" and "read and change" exchanged
  other last user, other last line, ends too early, new value
                 where a borrow ends, and by whose last use, told wrongly
  part as whole  "an element of v" told as "v"
  still          "you can still use" the part that moved out
  condition turned round   true for false, matches for doesn't match, … (not for
                 a sentence that the check itself finds true on both ways)
  other arm      "In the A arm" told as another arm of the same match
  condition too many       a condition from before put in front of what holds on
                 both its ways
  condition left out       (a stretch of line only)
  moved for copied, copied for moved
  other destination, other call, other type   of a move, a copy, a new value
  dropped for not dropped, not dropped for dropped   (also of an old value)
  part for whole  what is left of it is dropped, told of the whole variable
  other scope end          "goes out of scope" told on another line
  still used     "isn't used any more" of a variable with a use further down
  reads for changes, changes for reads
  other function  "This line calls f\""""
import argparse, collections, os, random, re, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
import text_truth
from truth import claims, fork
from truth.source import Source

ASK = os.environ.get("TRUTH_NO_ASK") != "1"


def damage(items, good, rng, src):
    """[(item, rule)] with the claim changed; `good`: (id, sentence) confirmed."""
    ok = [x for x in items if x[2] and (x[0], x[3].sentence) in good and not x[3].heads]
    events = [x for x in items if not x[2] and (x[0], x[3].sentence) in good and not x[3].heads]
    sure = {x[0] for x in ok if x[3].form in ("change", "notmut")}      # ("owns a String" is true of a lent variable too)
    free = collections.defaultdict(set)      # variables that hold nothing, usable, by row
    for i, w, lm, c, n in ok:
        if i in sure and c.form == "value" and re.fullmatch(r"[a-z_]\w*", c.k["x"]) and "borrows" not in c.sentence and re.search(r" (owns|holds) an? (String|i32|usize|Vec|bool|u32|char|u8|f64)\.$", c.sentence):
            for r in range(w[1], max(w[2], w[1] + 1)): free[r].add(c.k["x"])
    out = []
    def put(x, rule, sentence, mark=None):
        i, w, lm, c, n = x
        new = [d for d in claims.read(sentence, lm) if d.kind != "unread"]
        if new: out.append(((mark or i, w, lm, new[-1], n), rule))
    line = lambda i: ":line:" in i
    for x in ok:
        i, w, lm, c, n = x
        s, k = c.sentence, c.k
        here = sorted(v for v in set.intersection(*[free[r] for r in range(w[1], max(w[2], w[1] + 1))]) if v not in s.split())
        if c.form == "borrowed" and k.get("by") and re.fullmatch(r"[a-z_]\w*", k["by"]) and here:
            put(x, "other holder", s.replace(f" by {k['by']}.", f" by {rng.choice(here)}."))
        if c.form in ("points", "borrows") and re.fullmatch(r"[a-z_]\w*", k["of"]) and here:
            put(x, "other target", s[:s.rindex(k["of"])] + rng.choice(here) + ".")
        if c.form == "borrowed":
            put(x, "how", s.replace(" mutably", " IM").replace(" immutably", " mutably").replace(" IM", " immutably"))
        if c.form == "value" and line(i) and k["x"] in free[w[1]]:
            put(x, "usable", rng.choice([f"{k['x']}’s value moved out.", f"You can’t use {k['x']}."]))
            others = [y for y in ok if y[3].form in ("borrowed", "readonly", "limit") and y[3].k["x"] == k["x"] and y[1][0] == w[0]]
            if others: put(x, "other row", rng.choice(others)[3].sentence)
        # ("owns a String" stays true of a variable that is only lent.)
        if c.form in ("moved", "limit", "gone") and line(i) and re.fullmatch(r"[a-z_]\w*", k["x"]): put(x, "not usable", f"{k['x']} owns a String." + (" You can read and change it." if c.form != "moved" else ""))
        if c.form == "notmut" and line(i): put(x, "mut", f"{k['x']} owns a String. You can read and change it.")
        if c.form == "change" and line(i): put(x, "mut", f"{k['x']} isn’t mut, so you can’t change it.")
        if c.form == "points" and k["of"].startswith("an element of "): put(x, "part as whole", s.replace("an element of ", ""))
        if c.form == "partly" and k.get("parts") and line(i): put(x, "still", f"You can still use {claims.names(k['parts'])[0]}.")
    for x in events:
        i, w, lm, c, n = x
        s, k = c.sentence, c.k
        until = re.search(r"until ([a-z_]\w*)’s last use on L(\d+)", s)
        if until and not c.heads and k.get("how") and until[0] in c.part:
            spare = sorted({v for r in free for v in free[r] if v not in s.split() and v != until[1] and r < int(until[2])} - {v for v in free[int(until[2])]})
            other = sorted(v for v in free[int(until[2])] if v not in s.split() and v != until[1])
            if spare: put(x, "other last user", s.replace(until[0], f"until {rng.choice(spare)}’s last use on L{until[2]}"))
            elif other: put(x, "other last user", s.replace(until[0], f"until {rng.choice(other)}’s last use on L{until[2]}"))
            put(x, "other last line", s.replace(until[0], f"until {until[1]}’s last use on L{int(until[2]) + rng.choice((-1, 1))}"))
            how = "mutable" if k["how"] == "mutably" else "immutable"
            put(x, "ends too early", f"{until[1]} isn’t used after this, so the {how} borrow of {k['x']} ends here.")
        if c.form == "ends" and k["why"] == "used" and not c.heads: put(x, "new value", s.replace("isn’t used after this", "gets a new value"))
    return out + conditions(items, good, rng, src) + acts(items, good, rng, src)


TURN = {"is true": "is false", "is false": "is true", "doesn’t match": "matches", "matches": "doesn’t match", "succeeds": "returns early", "returns early": "succeeds"}


def _said(c, part=None, heads=None):
    """The one claim as a sentence of its own."""
    heads = c.heads if heads is None else heads
    s = part or c.part
    return ", ".join([*heads, s] if heads else [re.sub(r"^(the|this|it|its|nothing|what|if|one|a|an|you|until|while)\b", lambda m: m[1].capitalize(), s)]) + "."


def _put(out, item, rule, sentence, mark=None, where=None, **more):
    i, w, lm, c, n = item
    new = [d for d in claims.read(sentence, lm) if d.kind != "unread"]
    if len(new) != 1: return
    # (What the sentence before it named: "its value", "the old one".)
    for a in ("x", "it", "leg", "arm"):
        if a in c.k and a not in new[0].k and a not in c.k.get("own", ()): new[0].k[a] = c.k[a]
    new[0].k.update(more)
    out.append(((mark or i, where or w, lm, new[0], n), rule))


def conditions(items, good, rng, src):
    out = []
    row = lambda o: src.clean.count("\n", 0, o) + 1
    tests = fork.tests(src)
    for x in items:
        i, w, lm, c, n = x
        if (i, c.sentence) not in good: continue
        if len(c.heads) == 1 and not c.both and c.form not in ("back", "keeps"):
            h = c.heads[0]
            turned = re.sub(r" (is true|is false|doesn’t match|matches|succeeds|returns early)\b", lambda m: " " + TURN[m[1]], h)
            if turned != h and not re.match(r"In the", h): _put(out, x, "condition turned round", _said(c, heads=[turned]))
            m = re.match(r"In the (.+?) arm( on L(\d+))?$", h)
            if m:
                arms = [t.arms for t in tests if any(claims_same(m[1], a[1]) and (not m[3] or row(a[0]) == int(m[3]) or row(t.at) == int(m[3])) for a in t.arms)]
                others = [a for a in (arms[0] if len(arms) == 1 else ()) if not claims_same(m[1], a[1])]
                if others:
                    a = rng.choice(others)
                    _put(out, x, "other arm", _said(c, heads=[f"In the {a[1]} arm on L{row(a[0])}"]))
            if lm and c.kind == "state": _put(out, x, "condition left out", _said(c, heads=()))
        if not c.heads and not lm and c.kind in ("move", "drop") and c.form in ("moves", "result", "now", "owns", "dropped") and not c.k.get("z"):
            here = src.around(w[1])
            for t in tests:
                # (An `if` in the same block, over before this line, and both its ways come here.)
                if t.kind != "if" or row(t.end - 1) >= w[1] or t.ops[0][2] or len(t.ops) > 1: continue
                block = next((b for b in reversed(src.blocks) if b[0] < t.at < b[1] and b[2] in ("fn", "block")), None)
                mine = next((b for b in reversed(src.blocks) if b[0] < src.offset(w[1]) + 1 <= b[1] and b[2] in ("fn", "block")), None)
                if block is None or block != mine or re.search(r"\b(return|break|continue|panic|unreachable|exit)\b|\?", src.clean[t.at:t.end]): continue
                _put(out, x, "condition too many", _said(c, heads=[f"When the condition on L{row(t.at)} is {rng.choice(('true', 'false'))}"]))
                break
    return out


def claims_same(a, b): return re.sub(r"\s+", "", a) == re.sub(r"\s+", "", b)


def acts(items, good, rng, src):
    """Moves, copies, drops, and what a line does."""
    out = []
    ok = [x for x in items if (x[0], x[3].sentence) in good]
    plain = [x for x in ok if not x[3].heads]
    vars_ = sorted({x[1][0] for x in ok if re.fullmatch(r"[a-z_]\w*", x[1][0])})
    calls = sorted(set(re.findall(r"\b([a-z_]\w*)\(", src.clean)) - {"main"} - set(re.findall(r"\bfn (\w+)", src.clean)) | {"swap_remove"})
    ends = collections.defaultdict(set)
    for x in ok:
        if x[3].kind == "drop" and x[3].k.get("x"): ends[x[3].k["x"]].add(x[1][1])
    used = collections.defaultdict(set)      # plain variable -> rows of confirmed uses
    for x in plain:
        if not x[2] and (x[3].form in ("moves", "reads", "changes") and re.fullmatch(r"[a-z_]\w*", x[3].k.get("x", "")) or x[3].form == "lend"):
            for v in claims.names(x[3].k["x"]): used[v].add(x[1][1])
    block = lambda n: next((b for b in reversed(src.blocks) if b[0] < src.offset(n) + 1 <= b[1] and b[2] in ("fn", "block", "closure", "match")), None)
    kinds = ("String", "Vec", "bool", "i32", "HashMap", "char")
    for x in ok:
        i, w, lm, c, n = x
        k, p, f = c.k, c.part, c.form
        if c.kind == "move":
            if f in ("moves", "inside", "next", "building"):
                if " moves" in p: _put(out, x, "copied for moved", _said(c, re.sub(r" moves (into|to|out)", lambda m: " is copied " + {"out": ""}.get(m[1], m[1]), p, count=1).replace("copied  here", "copied here")))
                elif " is copied" in p: _put(out, x, "moved for copied", _said(c, p.split(", so what ")[0].replace(" is copied here", " moves out here").replace(" is copied", " moves", 1)))
            if f in ("moves", "result", "inside") and k.get("y") and k.get("why", "to") == "to":
                spare = [v for v in vars_ if v not in p.split() and v != k["y"] and not re.search(rf"\b{re.escape(v)}\b", i)]
                if spare: _put(out, x, "other destination", _said(c, rng.choice(spare).join(p.rsplit(k["y"], 1))))
            if f == "result" and k.get("f"):
                line = src.rows[w[1] - 1]
                far = [g for g in calls if g not in line and g != k["f"]]
                if far and p.count(k["f"] + " ") == 1: _put(out, x, "other call", _said(c, p.replace(k["f"] + " ", rng.choice(far) + " ")))
            if f in ("result", "owns", "now") and k.get("t") and p.count(k["t"]) == 1 and "reference" not in k["t"]:
                far = [t for t in kinds if t not in k["t"]]
                _put(out, x, "other type", _said(c, p.replace(k["t"], rng.choice(far))))
        if c.kind == "drop" and k.get("x"):
            var = k["x"]
            if f == "dropped": _put(out, x, "not dropped for dropped", _said(c, rng.choice([f"its value moved out on L{max(1, w[1] - 1)}, so nothing is dropped here", "nothing is left to drop"])), x=var)
            if f in ("itsmoved", "nothing", "notdropped", "novalue") and "so nothing" in p + ", so nothing" and re.fullmatch(r"[a-z_]\w*", var): _put(out, x, "dropped for not dropped", _said(c, f"{var} goes out of scope and is dropped"))
            if f == "rest" and re.fullmatch(r"[a-z_]\w*", var): _put(out, x, "whole for part", _said(c, f"{var} goes out of scope and is dropped"))
            if f == "old": _put(out, x, "not dropped for dropped", _said(c, f"the old one moved out on L{max(1, w[1] - 1)}, so there is nothing to drop"), x=var)
            if f in ("scope", "dropped") and not k.get("z") and re.fullmatch(r"[a-z_]\w*", var) and not c.heads:
                far = [y for y in plain if not y[2] and not re.search(r"\b(return|break|continue)\b|\?", src.clean.split("\n")[y[1][1] - 1]) and y[1][1] not in ends[var] and y[1][1] < w[1] and block(y[1][1]) and block(w[1]) and block(y[1][1])[0] >= block(w[1])[0] and re.search(rf"\b{var}\b", src.clean[block(w[1])[0]:src.offset(y[1][1])])]
                if far:
                    y = rng.choice(far)
                    _put(out, x, "other scope end", _said(c), mark=y[0], where=y[1])
        if c.kind == "reason" and not c.heads:
            if f == "reads" and re.fullmatch(r"[a-z_]\w*", k["x"]): _put(out, x, "changes for reads", f"This line changes {k['x']}, so {k['x']} must be mut." if rng.random() < .5 else f"This line changes {k['x']}.")
            if f == "changes" and "r" not in k and re.fullmatch(r"[a-z_]\w*", k["x"]): _put(out, x, "reads for changes", f"This only reads {k['x']}.")
            if f == "calls":
                far = [g for g in calls if g not in src.rows[w[1] - 1]]
                if far: _put(out, x, "other function", f"This line calls {rng.choice(far)}.")
    for x in plain:
        i, w, lm, c, n = x
        if not lm or ":line:" not in i or c.kind not in ("state", "holder") or not re.fullmatch(r"[a-z_]\w*", w[0]): continue
        a = block(w[2])
        late = [r for r in used[w[0]] if r > w[2] and a and block(r) and block(r)[0] <= a[0] and a[1] <= block(r)[1] and not re.search(r"\b(return|break|continue)\b|\?", src.clean[src.offset(w[1]):src.offset(r)])]
        if late: _put(out, x, "still used", f"{w[0]} isn’t used any more.")
    return out



def run(job):
    path, page, seed = job
    rows, stats = text_truth.check(path, page, ASK)
    if stats.get("failed"): return []
    good = {(i, s) for i, s, k, f, a in rows if a.v == "confirmed"}
    bad = {(i, s) for i, s, k, f, a in rows if a.v != "confirmed"}
    rules, src = [], Source(Path(path).read_text())
    both = {(r[0], c.sentence, c.part) for r, c in zip(rows, stats["claims"]) if getattr(r[4], "both", False)}
    def extra(items):
        for x in items: x[3].both = (x[0], x[3].sentence, x[3].part) in both
        got = damage(items, good - bad, random.Random(seed + Path(path).stem), src)
        rules.extend(got)
        return [x for x, _ in got]
    rows, _ = text_truth.check(path, page, ASK, extra=extra)
    return [(Path(path).stem, r, x[0], x[3].sentence, a.v, a.why) for (x, r), (*_, a) in zip(rules, rows)]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("programs", nargs="+"); ap.add_argument("--pages", required=True); ap.add_argument("--out"); ap.add_argument("--per-rule", type=int, default=25)
    ap.add_argument("--seed", default="1"); ap.add_argument("--jobs", type=int, default=int(os.environ.get("STEVEDORE_THREADS", 4)))
    a = ap.parse_args()
    text_truth.driver()
    with ProcessPoolExecutor(a.jobs) as pool: res = [x for r in pool.map(run, [(p, Path(a.pages) / (Path(p).stem + ".txt"), a.seed) for p in a.programs]) for x in r]
    rng, by = random.Random(a.seed), collections.defaultdict(list)
    for x in sorted(res): by[x[1]].append(x)
    lines = []
    print("rule                      false  contradicted  undecided  confirmed")
    total = collections.Counter()
    for rule, xs in sorted(by.items()):
        # (Few from one program, or one long program decides the number.)
        rng.shuffle(xs); per = collections.Counter(); pick = []
        for x in xs:
            if per[x[0]] < 2 and len(pick) < a.per_rule: per[x[0]] += 1; pick.append(x)
        c = collections.Counter(x[4] for x in pick); total += c
        print(f"{rule:24} {len(pick):6} {c['contradicted']:7} {100 * c['contradicted'] / len(pick):4.0f} %  {c['undecided']:8} {c['confirmed']:10}")
        lines += ["\t".join(x) for x in pick]
    n = sum(total.values())
    print(f"{'all':24} {n:6} {total['contradicted']:7} {100 * total['contradicted'] / max(1, n):4.0f} %  {total['undecided']:8} {total['confirmed']:10}")
    if a.out: Path(a.out).write_text("program\trule\tmark\tfalse sentence\tverdict\treason\n" + "\n".join(lines) + "\n")


if __name__ == "__main__": main()
