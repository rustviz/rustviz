"""At a changed gap, is this still a path to the original loan?

Use events and normal CFG successors from the independent pre-product
dump. Consider every issue through the named place. Enumerate whether
the base changed and whether the carrier was assigned before the gap.
Preserve the witness of each result, including other possibilities.
"""
from pathlib import Path
from collections import Counter, deque, defaultdict
import gzip, os, sys, json
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "judge"))
from evidence import Body, prefix, variant, key

before, root = map(Path, sys.argv[1:3])
changes = json.load(gzip.open(root / "claim-changes.json.gz"))
paths = json.load(open(root / "sources.json"))


def changed_at(b, holder, place, end, entrance):
    local = place['local']
    def writes(e):
        return e["k"] in ("Move", "Assignment", "ScopeEnd", "CallResult")
    def reset(e):
        p = e.get("place")
        return (p and writes(e) and prefix(p, place)
                and "deref" in place["projection"][len(p["projection"]):])
    def receipt(e):
        p = e.get("place")
        return p and e["k"] in ("Assignment", "CallResult") and (
                prefix(p, holder) or prefix(holder, p))
    def issue(e):
        return e["k"] in ("Borrow", "Reservation") and e.get("place") == place
    found = {}
    starts = sorted(set(tuple(e["at"]) for e in b.events if issue(e) and b.active(e["at"])))
    todo = deque((x, False, False, x, None, None, False) for x in starts)
    seen = set()
    while todo:
        point, retired, written, start, first, last, carried = todo.popleft()
        state = point, retired, written, start, carried
        if state in seen:
            continue
        seen.add(state)
        for e in b.by_point[point]:
            if reset(e) and not retired:
                carried = written
                retired, first = True, (point, e["k"], b.line(point))
            if receipt(e):
                carried = False
                written, last = True, (point, e["k"], b.line(point))
        for target in b.after(point):
            if target == end and (not entrance or point in entrance):
                found.setdefault((retired, written, start, carried), dict(
                    issue=start, first=first, receipt=last, via=point, changed=retired, stored=written, carried=carried))
            todo.append((target, retired, written, start, first, last, carried))
    def alternative():
        # Follow a specific reborrow as a value, independently of
        # origin liveness. A store to the holder can itself return the
        # old value (match old { Some(v) => Some(v), ... }).
        paths = deque((at, None, frozenset(), []) for at in starts)
        checked = set()
        way = {}
        while paths and len(way) < 2:
            point, changed, origins, path = paths.popleft()
            current = point, bool(changed), origins
            if current in checked:
                continue
            checked.add(current)
            es = b.by_point[point]
            change = next((e for e in es if reset(e)),None)
            if not changed and change:
                changed = (point, change["k"], b.line(point))
            stores = [e["place"]["local"] for e in es if e["k"] == "Assignment"]
            # The signature of Deref::deref ties the output
            # reference to its sole input. Record this step too.
            stores += [e["place"]["local"] for e in es if e["k"] == "CallResult"
                       and e["callee"] == "std::ops::Deref::deref" and e["arity"] == 1
                       and e["type"].startswith("&")]
            tag = set(origins)
            ids = [e["place"]["local"] for e in es if e["k"] in ("Move","Copy","Reservation","Borrow")
                   and e["place"]["local"] in origins]
            for e in es:
                if e["k"] in ("ScopeEnd", "Move", "CallResult", "Assignment") and not e["place"]["projection"]:
                    tag.discard(e["place"]["local"])
            if (not path or ids) and stores:
                tag.update(stores)
                path = path + [(point,ids,stores)]
            if not tag:
                continue
            for target in b.after(point):
                if target == end and (not entrance or point in entrance) and holder["local"] in tag:
                    way.setdefault(bool(changed),dict(change=changed,assignments=path,via=point))
                paths.append((target, changed, frozenset(tag),path))
        return list(way.values())

    passes = []
    if not starts:
        why = "derived"
    elif not found:
        why = "no path"
    elif all(r for r, w, s, c in found):
        why = "pointer changed"
    elif not any(not r and w for r, w, s, c in found):
        why = "no new store"
    else:
        passes = alternative()
        why = "different passes" if len(passes)==2 else "open"
    return dict(name=place, status=why, traces=list(found.values()), passes=passes)


def views(claim):
    k = variant(claim)
    if k == "IsReference":
        return [claim[k]["to"]]
    if k == "IsBorrowing":
        return claim[k]["borrows"]
    assert k == "Holds", k
    return []


def count(k):
    doc = json.load(gzip.open(before / "pages" / (k + ".json.gz")))
    d = doc["checks"]
    w = {v["body"]:v for v in d["witnesses"]}
    src = Path(paths[k]).read_bytes()
    raw = {v["body"]:Body(v, src) for v in d["rustc"]}
    marks = {mid:d["marks"]["list"][j] for mid,j in d["marks"]["elements"]}
    data = []
    for action, p, q, claim in changes[k]:
        if not p:
            continue
        mid = p[0]
        new, = [c for a,u,v,c in changes[k] if v == p]
        old, now = views(claim), views(new)
        lost = [n for n in old if n not in now]
        if not lost:
            continue
        m = marks[mid]
        (body, cause), = [(i,c) for i,z in m["reason"]["parts"] for c in z["causes"]
                          if "Line" in c["fact"] or "Strand" in c["fact"]]
        witness = w[body]
        b = raw[body]
        loc = lambda idx: tuple(witness["locations"][idx])
        edge = lambda no: tuple(map(loc, witness["edges"][no][:2]))
        entrance = []
        gap = cause['fact'].get('Line', (None, {"Before":cause["at"]}))[1]
        if "Before" in gap:
            pos = loc(gap["Before"])
        elif "Along" in gap:
            via, pos = edge(gap["Along"])
            entrance.append(via)
        else:
            cut, n = gap["Entering"]
            pos = loc(n)
            entrance = [edge(e)[0] for e in witness["cuts"][cut]["ways"] if edge(e)[1] == pos]
            assert entrance
        carrier = claim[variant(claim)]["what"]["place"]
        for name in lost:
            result = changed_at(b, carrier, name["place"], pos, entrance)
            result.update(mark=mid, body=b.id, at=pos, loss=name["text"], holder=carrier,
                          stayed=[n["text"] for n in now])
            data.append(result)
    return data


if __name__ == "__main__":
    answers = {k:v for k in changes if (v:=count(k))}
    rows = [r for v in answers.values() for r in v]
    print(root.name, "lost", len(rows), "in", len(answers),
          dict(Counter(x["status"] for x in rows)))
    (root / "former.json.gz").write_bytes(
        gzip.compress(json.dumps(answers,separators=(",",":")).encode(),mtime=0))
