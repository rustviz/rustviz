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
  still          "you can still use" the part that moved out"""
import argparse, collections, os, random, re, sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
sys.dont_write_bytecode = True
sys.path.insert(0, str(Path(__file__).parent))
import text_truth
from truth import claims


def damage(items, good, rng):
    """[(item, rule)] with the claim changed; `good`: (id, sentence) confirmed."""
    ok = [x for x in items if x[2] and (x[0], x[3].sentence) in good and not x[3].head]
    events = [x for x in items if not x[2] and (x[0], x[3].sentence) in good and not x[3].head]
    sure = {x[0] for x in ok if x[3].form in ("change", "notmut")}      # ("owns a String" is true of a lent variable too)
    free = collections.defaultdict(set)      # variables that hold nothing, usable, by row
    for i, w, lm, c, n in ok:
        if i in sure and c.form == "value" and re.fullmatch(r"[a-z_]\w*", c.k["x"]) and "borrows" not in c.sentence and re.search(r" (owns|holds) an? (String|i32|usize|Vec|bool|u32|char|u8|f64)\.$", c.sentence):
            for r in range(w[1], max(w[2], w[1] + 1)): free[r].add(c.k["x"])
    out = []
    def put(x, rule, sentence, mark=None):
        i, w, lm, c, n = x
        new = [d for d in claims.read(sentence, lm) if d.kind not in ("unread", "later")]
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
        if c.form in ("moved", "limit", "gone") and line(i) and re.fullmatch(r"[a-z_]\w*", k["x"]): put(x, "not usable", f"{k['x']} owns a String." + (" You can read and change it." if c.form == "limit" else ""))
        if c.form == "notmut" and line(i): put(x, "mut", f"{k['x']} owns a String. You can read and change it.")
        if c.form == "change" and line(i): put(x, "mut", f"{k['x']} isn’t mut, so you can’t change it.")
        if c.form == "points" and k["of"].startswith("an element of "): put(x, "part as whole", s.replace("an element of ", ""))
        if c.form == "partly" and k.get("parts"): put(x, "still", f"You can still use {claims.names(k['parts'])[0]}.")
    for x in events:
        i, w, lm, c, n = x
        s, k = c.sentence, c.k
        until = re.search(r"until ([a-z_]\w*)’s last use on L(\d+)", s)
        if until and not c.head:
            spare = sorted({v for r in free for v in free[r] if v not in s.split() and v != until[1] and r < int(until[2])} - {v for v in free[int(until[2])]})
            other = sorted(v for v in free[int(until[2])] if v not in s.split() and v != until[1])
            if spare: put(x, "other last user", s.replace(until[0], f"until {rng.choice(spare)}’s last use on L{until[2]}"))
            elif other: put(x, "other last user", s.replace(until[0], f"until {rng.choice(other)}’s last use on L{until[2]}"))
            put(x, "other last line", s.replace(until[0], f"until {until[1]}’s last use on L{int(until[2]) + rng.choice((-1, 1))}"))
            how = "mutable" if k["how"] == "mutably" else "immutable"
            put(x, "ends too early", f"{until[1]} isn’t used after this, so the {how} borrow of {k['x']} ends here.")
        if c.form == "ends" and k["why"] == "used" and not c.head: put(x, "new value", s.replace("isn’t used after this", "gets a new value"))
    return out


def run(job):
    path, page, seed = job
    rows, stats = text_truth.check(path, page)
    if stats.get("failed"): return []
    good = {(i, s) for i, s, k, f, a in rows if a.v == "confirmed"}
    bad = {(i, s) for i, s, k, f, a in rows if a.v != "confirmed"}
    rules = []
    def extra(items):
        got = damage(items, good - bad, random.Random(seed + Path(path).stem))
        rules.extend(got)
        return [x for x, _ in got]
    rows, _ = text_truth.check(path, page, extra=extra)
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
    print("rule            false  contradicted  undecided  confirmed")
    total = collections.Counter()
    for rule, xs in sorted(by.items()):
        # (Few from one program, or one long program decides the number.)
        rng.shuffle(xs); per = collections.Counter(); pick = []
        for x in xs:
            if per[x[0]] < 3 and len(pick) < a.per_rule: per[x[0]] += 1; pick.append(x)
        c = collections.Counter(x[4] for x in pick); total += c
        print(f"{rule:14} {len(pick):6} {c['contradicted']:7} {100 * c['contradicted'] / len(pick):4.0f} %  {c['undecided']:8} {c['confirmed']:10}")
        lines += ["\t".join(x) for x in pick]
    n = sum(total.values())
    print(f"{'all':14} {n:6} {total['contradicted']:7} {100 * total['contradicted'] / max(1, n):4.0f} %  {total['undecided']:8} {total['confirmed']:10}")
    if a.out: Path(a.out).write_text("program\trule\tmark\tfalse sentence\tverdict\treason\n" + "\n".join(lines) + "\n")


if __name__ == "__main__": main()
