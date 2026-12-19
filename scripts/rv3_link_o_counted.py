"""Several loans of one lender ending on the same edge, counted.

rv3_lending accepts an unqualified "The immutable borrow of v ends here."
only when it is the lender's sole end on that edge, because one sentence
cannot tell two ends apart. When rustc ends k loans of the same place on
the same edge, the drawing often states k sentences: k identical copies,
or some naming a holder ("created for x") and the rest plain.

Here the ends of one lender place on one edge form a group. Every end
must be an exact NLL edge of its own indexed loan (edge_matches), all on
the normal path at the same point and successor. The sentences are the
lender-dot sentences on that row, in both styles, of the form
"<prefix>The <kind> borrow of <src><holder> ends <tail>." with the end
phrases rv3_lending accepts for this edge. A holder suffix is
" created for H" where H is a column of the named local the loan was
assigned to. The number of such sentences must equal the number of ends
in each style. Each end needs a sentence of its own kind whose holder,
if any, is its own and whose prefix check_path accepts. Identical texts
are interchangeable, so ends are matched to texts as a multiset; the
group is credited only if exactly one multiset assignment exists. Each
open end cites its own copy; ends already stated keep their citation
and must cite one of these sentences.
"""
from collections import Counter, defaultdict
from itertools import permutations
import re

from rv3_borrows import edge_matches, issue_store, loan_key
from rv3_contact import access_name, anchors, on_site, qualifier
from rv3_lending import end_phrases
from rv3_observe import quote


def holder_labels(b, i):
    p = b.events[i]["store"]
    if p["projection"] or not b.root(p["local"]):
        return set()
    return {name for _, name in anchors(b, p["local"])}


def run(b):
    groups = defaultdict(list)
    for n in b.kind["LoanEnd"]:
        e = b.events[n]
        if b.rows[n]["rule"] or e["loan"] is None or e.get("imaginary"):
            continue
        groups[repr(e["place"]), tuple(e["at"]), tuple(e["successor"])].append(n)
    for (_, at, succ), ends in groups.items():
        if len(ends) < 2 or len(ends) > 6 or all(b.reasons[n] for n in ends):
            continue
        issue = {}
        for n in ends:
            found = [i for i in b.kind["Borrow"] if loan_key(b.events[i]) == loan_key(b.events[n])]
            if len(found) != 1 or not edge_matches(b, found[0], n) or issue_store(b, found[0]) is None:
                break
            issue[n] = found[0]
        else:
            if len(set(issue.values())) == len(ends):
                claim(b, ends, issue)


def claim(b, ends, issue):
    first = issue[ends[0]]
    l = b.events[first]["place"]["local"]
    if not b.root(l):
        return
    phrases = list(end_phrases(b, ends[0]))
    if not phrases:
        return
    for t in b.participants[l]:
        m = t.m
        if m.role != "dot" or not all(on_site(b, n, m) for n in ends):
            continue
        src = {access_name(b, issue[n], m) for n in ends}
        if len(src) != 1 or None in src:
            continue
        src = src.pop()
        kinds = {n: "immutable" if b.events[issue[n]]["kind"] == "Shared" else "mutable" for n in ends}
        labels = {n: holder_labels(b, issue[n]) for n in ends}
        # Every end sentence about this access on this mark, both styles.
        allow = {}
        texts = [[], []]
        for style in (0, 1):
            for k, (prefix, body) in enumerate(t.words[style]):
                g = re.fullmatch("[Tt]he (immutable|mutable) borrow of " + quote(src)
                                 + r"( created for \S+)? ends(.*)\.", body)
                if not g:
                    continue
                texts[style].append(k)
        if not texts[0] or len(texts[0]) != len(ends) or len(texts[1]) != len(ends):
            continue
        for style in (0, 1):
            for k in texts[style]:
                prefix, body = t.words[style][k]
                for n in ends:
                    tails = [(" " + x if style == 0 else y) for x, y in phrases]
                    for suffix in [""] + [" created for " + h for h in sorted(labels[n])]:
                        if any(body in ("The " + kinds[n] + " borrow of " + src + suffix + " ends" + tail + ".",
                                        "the " + kinds[n] + " borrow of " + src + suffix + " ends" + tail + ".")
                               for tail in tails) and qualifier(b, n)(m, t.words[style], k, 1):
                            allow.setdefault((style, n), set()).add(k)
        # An end stated by another rule keeps its own sentence on this mark.
        fixed = {}
        for n in ends:
            if not b.reasons[n]:
                continue
            cites = [c for k in b.reasons[n] for c in b.conclusions[k][1] if c[0] == t.target]
            spans = {(c[1][0], c[2][0]) for c in cites if c[1][1] == 1 and c[2][1] == 1}
            if len(spans) != 1:
                return
            fixed[n] = spans.pop()
        picks = {}
        for style in (0, 1):
            taken = {fixed[n][style] for n in fixed}
            if any(fixed[n][style] not in allow.get((style, n), ()) for n in fixed):
                return
            rest = [n for n in ends if n not in fixed]
            pool = [k for k in texts[style] if k not in taken]
            if len(taken) != len(fixed) or len(pool) != len(rest):
                return
            choice = assign(rest, pool, [t.words[style][k] for k in pool],
                            {n: allow.get((style, n), set()) for n in rest})
            if choice is None:
                break
            picks[style] = choice
        else:
            for n in ends:
                if n in fixed:
                    continue
                b.record([n], [(t.target, [picks[0][n], 1], [picks[1][n], 1])],
                         "counted loan ends of one lender on one edge",
                         via=[issue[x] for x in ends])
            return


def assign(ends, positions, words, allow):
    """Unique multiset matching of ends to sentence texts; copies in order."""
    text = {k: w for k, w in zip(positions, words)}
    kinds = sorted(set(map(tuple, words)))
    supply = Counter(tuple(w) for w in words)
    solutions = set()
    for perm in permutations(positions):
        if all(k in allow[n] for n, k in zip(ends, perm)):
            solutions.add(tuple(tuple(text[k]) for k in perm))
            if len(solutions) > 1:
                return None
    if len(solutions) != 1:
        return None
    chosen = solutions.pop()
    assert Counter(chosen) == supply and kinds
    copies = defaultdict(list)
    for k in positions:
        copies[tuple(text[k])].append(k)
    out = {}
    for n, w in zip(ends, chosen):
        out[n] = copies[w].pop(0)
    return out
