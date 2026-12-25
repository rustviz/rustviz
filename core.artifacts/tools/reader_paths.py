"""Follow adjacent lines, joins and scope ends to the compiler's instructions.

The reader compares consecutive heights and x coordinates. Here an observation
is an instruction and its incoming edges. Traverse the separately dumped
checked MIR and the real edges, with a bit for one particular move or loan.
Keep a path to the claim and a path that bypasses it. Also compile copies
at the two source gaps when a place can be spelled there.

Usage: reader_paths.py OUT PAGES... [--compile]
"""

from collections import Counter, defaultdict, deque
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
import os, gzip, json, re, sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from holder_gaps import compile_copy
from reader_marks import body, reasons
from drop_census import actual, origin, within


def gate(w, r):
    point = r["at"]
    at = r["fact"]["Line"][1]
    loc = lambda n: tuple(w["locations"][n])
    if "Before" in at:
        return loc(point), None
    if "Along" in at:
        a, b = w["edges"][at["Along"]]
        return loc(b), {loc(a)}
    i, n = at["Entering"]
    prev = {loc(w["edges"][e][0]) for e in w["cuts"][i][3] if w["edges"][e][1] == n}
    prev.update(map(tuple, w.get("checked_inputs", {}).get(str(i), [])))
    return loc(n), prev


def hit(gate, src, dest):
    return gate is not None and dest == gate[0] and (gate[1] is None or src in gate[1])


def overlap(p, q):
    return within(p, q) or within(q, p)


def trace(raw, place, target, prior=None, loan=None, real=False):
    # One independent bit of history for a single place. A loop carries
    # the bit, a whole write resets it and an end kills just its own loan.
    edges = defaultdict(list)
    for bb in raw["blocks"]:
        if bb["cleanup"] or not bb["real" if real else "checked"]:
            continue
        n, k = bb["end"]
        for i in range(k):
            edges[n, i].append((n, i + 1))
        edges[n, k].extend(map(tuple, bb["targets" if real else "checked_targets"]))
    events = defaultdict(list)
    for e in raw["events"]:
        p = e.get("place")
        if p and overlap(p, place):
            events[tuple(e["at"])].append(e)
    start = "live" if raw["vars"][place["local"]]["arg"] else "empty"
    if loan is not None:
        start = "free"
    queue = deque([((0, 0), start, False, None, [])])
    seen = set()
    ends = {}
    while queue:
        at, bit, passed, why, path = queue.popleft()
        src = path[-1] if path else None
        passed |= hit(prior, src, at)
        if hit(target, src, at):
            ends.setdefault(
                (bit, passed),
                dict(
                    value=bit,
                    prior=passed,
                    cause=why,
                    blocks=[p[0] for p in path if p[1] == 0],
                    last=src,
                ),
            )
        if (at, bit, passed) in seen:
            continue
        seen.add((at, bit, passed))
        for succ in edges[at]:
            take = bit
            cause = why
            for e in events[at]:
                k = e["k"]
                if loan is not None:
                    if e.get("loan") != loan:
                        continue
                    if k in ("Borrow", "Reservation"):
                        take = "loan"
                    elif k == "LoanEnd" and e.get("successor") == list(succ):
                        take = "free"
                    else:
                        continue
                elif k == "Move" and e.get("move_out"):
                    take = "moved"
                elif within(e["place"], place) and k in ("DropSite", "ScopeEnd"):
                    take = "empty"
                else:
                    continue
                cause = (k, at, e["place"])
            if loan is None:
                for e in events[at]:
                    if e["k"] in ("Assignment", "CallResult", "Parameter") and within(
                        e["place"], place
                    ):
                        take = "live"
                        cause = (e["k"], at, e["place"])
            queue.append((succ, take, passed, cause, path + [at]))
    return list(ends.values())


def states(m):
    for n, r in reasons(m):
        if "Line" not in r["fact"]:
            continue
        state = r["data"].get("State")
        obj = state.get("Here") if isinstance(state, dict) else None
        if obj:
            tag, v = next(iter(obj.items()))
            if tag in ("Moved", "Lent", "Held", "Empty"):
                subject = v["loan"]["what"] if tag == "Lent" else v["what"]
                if not isinstance(subject, list):
                    subject = [subject]
                if tag == "Moved":
                    subject = [*subject, *(name for cause in v.get("also", []) for name in cause["what"])]
                for item in subject:
                    if item.get("place"):
                        yield n, r, tag, v, item


def runtime(b, w, c):
    site = tuple(w["locations"][c["at"]])
    t = c["place"]
    blocks = [
        u
        for u in b["runtime"]
        if not u["cleanup"] and origin(u) == site and actual(b, u) == t
    ]
    return [
        dict(block=u["runtime"][0], guard=u.get("guard"), variant=u.get("variant_gate"))
        for u in blocks
    ]


def lasting(c, ms, q, m, w, b, record):
    # Follow the exact loan on all borrow-check edges to this gap. Some
    # results last beyond the call only in the other arm of a pattern.
    target = next(
        (gate(w, r) for n, r in reasons(m) if n == w["body"] and "Line" in r["fact"]),
        None,
    )
    if not target:
        return "no observation"
    prefix = q["mark"].split("@L")[0] + "@L" + str(q["line"]) + ":dot:"
    found = []
    for key, j in ms["elements"]:
        if not key.startswith(prefix):
            continue
        for n, r in reasons(ms["list"][j]):
            if n != b["body"]:
                continue
            passage = (
                r["data"]
                .get("Event", {})
                .get("what", {})
                .get("Transfer", {})
                .get("Lend")
            )
            if not passage:
                continue
            issued = passage["from"]["value"]
            who = issued["what"]["place"]
            loan = issued.get("loan")
            if loan is None:
                continue
            start = tuple(w["locations"][r["at"]])
            if not any(
                u["loan"] == loan and u["place"] == who and tuple(u["at"]) == start
                for u in b["loans"]
            ):
                continue
            proof = trace(b, who, target, (start, None), loan)
            end = any(
                t["prior"] and t["cause"] and t["cause"][0] == "LoanEnd" for t in proof
            )
            found.append(
                dict(
                    dot=key,
                    body=n,
                    loan=loan,
                    at=start,
                    place=who,
                    trace=proof,
                    end=end,
                )
            )
    record["visits"] = found
    if not found:
        return "no tracked loan"
    if all(z["end"] and {t["value"] for t in z["trace"]} == {"free"} for z in found):
        return "loan ended on way into gap"
    return "check loan at gap"


def classify(q, d, record):
    c = d["checks"]
    ms = c["marks"]
    mid = q["mark"]
    m = ms["list"][dict(ms["elements"])[mid]]
    n = m["reason"]["parts"][0][0]
    w, b = body(d, n)
    if q["rule"] == "story_borrow_not_reflected":
        return lasting(c, ms, q, m, w, b, record)
    prior = [
        (key, v)
        for key, j in ms["elements"]
        if key.split("@L")[0] == mid.split("@L")[0]
        and "line:" in key
        and (v := ms["list"][j])["rows"][1] == q["line"]
        and list(states(v))
    ]
    if len(prior) != 1:
        return "unpaired"
    old = prior[0][1]
    record.update(previous=prior[0][0], body=n, attempts=[])
    for name, r, tag, v, subject in states(old):
        if name != n:
            continue
        p = subject["place"]
        a = gate(w, r)
        loan = v.get("loan", {}).get("loan")
        before = trace(b, p, a, loan=loan)
        trial = dict(place=p, first=before, location=a[0], kind=tag)
        record["attempts"].append(trial)
        if q["rule"] == "story_certainty_flip":
            for nn, other, form, s, y in states(m):
                if nn != n or form != tag or y["place"] != p:
                    continue
                after = gate(w, other)
                trace2 = trace(b, p, after, a, loan)
                trial.update(second=trace2, following=after[0])
                needed = "moved" if tag == "Moved" else "loan"
                if tag == "Lent":
                    trial["loans"] = [loan, s["loan"]["loan"]]
                    if s["loan"]["loan"] != loan:
                        continue
                if v["may"] or not s["may"] or {z["value"] for z in before} != {needed}:
                    continue
                if not any(z["prior"] for z in trace2) and {
                    z["value"] for z in trace2
                } == {needed, "free"}:
                    return "sibling arm with two inputs for " + tag
                if any(z["value"] == needed and z["prior"] for z in trace2) and any(
                    z["value"] != needed and not z["prior"] for z in trace2
                ):
                    return "additional checked input for " + tag
                if any(z["value"] == needed for z in trace2) and any(
                    z["value"] != needed and z["prior"] and z["cause"] for z in trace2
                ):
                    return "intervening instruction for " + tag
        elif q["rule"] == "story_drop_contradicts_state":
            for j, z in reasons(m):
                if j != n or "Cleanup" not in z["fact"]:
                    continue
                effect = w["cleanup"][z["fact"]["Cleanup"]]
                if not overlap(effect["place"], p):
                    continue
                at = w["locations"][effect["at"]]
                drops = runtime(b, w, effect)
                raw_end = next(
                    (
                        e
                        for e in b["events"]
                        if e["k"] == "DropSite"
                        and e["at"] == at
                        and e["place"] == effect["whole"]
                    ),
                    None,
                )
                if not raw_end:
                    continue
                site = (tuple(at), None)
                real = trace(b, p, site, a, real=True)
                checked = trace(b, p, site, a)
                trial.update(
                    cleanup=effect, site=at, real=real, checked=checked, lowered=drops
                )
                arrived = {e["value"] for e in real}
                here = {e["value"] for e in before}
                if v.get("may") and effect["frequency"] == "Always" and drops:
                    if (
                        here >= {"live", ("moved" if tag == "Moved" else "empty")}
                        and arrived == {"live"}
                        and {e["value"] for e in checked} >= here
                    ):
                        return "analysis edge only for " + tag
                elif (
                    tag == "Held"
                    and effect["frequency"] == "Sometimes"
                    and drops
                    and within(p, effect["place"])
                ):
                    if p != effect["place"] and any(
                        isinstance(u, dict) and "downcast" in u
                        for u in effect["place"]["projection"][len(p["projection"]) :]
                    ):
                        return "tested variant of an owned enum"
                elif (
                    tag == "Held"
                    and not drops
                    and arrived == {"moved"}
                    and here == {"live"}
                ):
                    if any(
                        e["prior"] and e["cause"][0] == "Move" and e["cause"][2] == p
                        for e in real
                    ):
                        return "move between gap and cleanup"
    return "unresolved"


def probe(q, d, src, record):
    if not record.get("attempts"):
        return
    subject = q["mark"].split("@")[0]
    if not re.fullmatch(r"[A-Za-z_]\w*(?:\.\w+)*", subject):
        return
    name = re.sub("[₀-₉]+", "", subject)
    tmp = Path(os.environ["RUNDIR"]) / "probe-changes" / str(os.getpid())
    tmp.mkdir(exist_ok=True, parents=True)
    lines = src.splitlines(True)
    rows = d["checks"]["rows"]
    tries = {}
    record["probes"] = tries
    assert not compile_copy(tmp / "baseline.rs", src)
    for r, v in rows.items():
        if v not in (q["line"], q["line"] + 1):
            continue
        if v > q["line"] and q["rule"] != "story_certainty_flip":
            continue
        arg = ("[&mut " if "borrow" in q["sentence"] else "[&") + name + "]"
        read = "::std::hint::black_box(" + arg + ");"
        i = int(r) - 1
        errs = compile_copy(
            tmp / "test.rs", "".join(lines[:i] + [read + "\n"] + lines[i:])
        )
        tries[r] = dict(read=read, errors=errs)


def check(arg):
    root, source, q, compile_ = arg
    x = q["program"]
    d = json.load(gzip.open(root / "pages" / (x + ".json.gz")))
    r = dict(finding=q)
    r["reason"] = classify(q, d, r)
    if compile_:
        probe(q, d, Path(source).read_text(), r)
    return r


if __name__ == "__main__":
    out = Path(sys.argv[1])
    args = []
    keys = set()
    for path in sys.argv[2:]:
        if path.startswith("--"):
            continue
        root = Path(path)
        sources = json.loads((root / "sources.json").read_text())
        for file in sorted(root.glob("reader*-findings.jsonl")):
            for q in map(json.loads, file.open()):
                if q["rule"] not in (
                    "story_drop_contradicts_state",
                    "story_certainty_flip",
                    "story_borrow_not_reflected",
                ):
                    continue
                key = (q["program"], q["mark"], q["rule"])
                if key in keys:
                    continue
                keys.add(key)
                args.append((root, sources[q["program"]], q, "--compile" in sys.argv))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        rows = list(pool.map(check, args))
    groups = Counter(r["reason"] for r in rows)
    codes = Counter(
        (e["code"] or "parse")
        for r in rows
        for t in r.get("probes", {}).values()
        for e in t["errors"]
    )
    counts = dict(
        total=len(rows),
        evidence=groups,
        diagnostics=codes,
        trials=sum(len(e.get("probes", {})) for e in rows),
    )
    print(counts)
    for r in rows:
        if r["reason"] in (
            "unpaired",
            "unresolved",
            "no tracked loan",
            "check loan at gap",
        ):
            print(
                r["finding"]["mark"],
                r["finding"]["program"],
                str(r.get("attempts"))[:194],
            )
    (out / "reader-paths.json.gz").write_bytes(
        gzip.compress(json.dumps(rows, ensure_ascii=False).encode(), mtime=0)
    )
    (out / "reader-paths.json").write_text(json.dumps(counts, indent=2) + "\n")
