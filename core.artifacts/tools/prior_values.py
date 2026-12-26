"""Which displayed transfers carry a value beyond the next write to its place?

Use the public ends of each arrow. Compare the two instants with the other
arrows and with rustc's stores, including replacing a tuple as a whole.
Do not use source rows as a proxy for time.
"""
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, sys


def one_pass(w):
    edges = defaultdict(list)
    for a,b in w["edges"]:
        edges[a].append(b)
    state = {}
    cuts = set()
    stack = [(0, iter(edges[0]))]
    state[0] = 1
    while stack:
        p, pending = stack[-1]
        q = next(pending, None)
        if q is None:
            state[p] = 2
            stack.pop()
        elif q not in state:
            state[q] = 1
            stack.append((q, iter(edges[q])))
        elif state[q] == 1:
            cuts.add((p,q))

    def between(a,b,c):
        return before(a,b) and before(b,c)

    def before(a,b):
        if a==b:
            return True
        seen = {a}
        pending = [a]
        while pending:
            p = pending.pop()
            for q in edges[p]:
                if q in seen or (p,q) in cuts:
                    continue
                if q==b:
                    return True
                seen.add(q)
                pending.append(q)
        return False

    return between


def transfers(c, stats):
    book = c["marks"]
    out = defaultdict(list)
    for mid, i in book["elements"]:
        mark = book["list"][i]
        if mark["kind"] != "Arrow":
            continue
        for body, part in mark["reason"]["parts"]:
            for cause in part["causes"]:
                g = cause["data"].get("Event",{}).get("what",{}).get("Transfer",{}).get("Give")
                if not g:
                    continue
                stats["all gives"] += 1
                tips = [g[k]["at"] for k in ["from","to"]]
                if not all(type(e)==dict and "Column" in e for e in tips):
                    continue
                ((u,a),(v,b)) = (e["Column"] for e in tips)
                if u==v:
                    stats["same place"] += 1
                    continue
                stats["columns "+g["method"]] += 1
                name = g["from"]["value"]
                out[body].append((u,a,v,b,g["method"],mid,name))
    return out


def scan(path):
    page=json.load(gzip.open(path))
    stats=Counter()
    found=[]
    if "checks" not in page:
        return stats,found
    c=page["checks"]
    w={x["body"]:x for x in c["witnesses"]}
    raw={b["body"]:b for b in c["rustc"]}
    for body, arr in transfers(c,stats).items():
        witness = w[body]
        between = one_pass(witness)
        positions = {tuple(loc):i for i,loc in enumerate(witness["locations"])}
        writes = defaultdict(list)
        for e in raw[body]["events"]:
            if e["k"] not in ("Assignment","CallResult") or not e.get("place"):
                continue
            p=e["place"]
            if (n:=positions.get(tuple(e["at"]))) is not None:
                writes[p["local"]].append((n,p["projection"]))
        received = defaultdict(list)
        for u,a,v,b,how,mid,name in arr:
            received[v].append((a,b,mid))
        for u,a,v,b,how,mid,name in arr:
            label = name["text"]
            old = label.lower().startswith("the old value of ")
            if old:
                stats["marked old"] += 1
            if a==b:
                stats["direct"] += 1
                if old:
                    stats["old on direct"] += 1
                continue
            shared = []
            # Both routes are in flight on at least one common edge.
            for x,y,m in received[u]:
                if x==y or a==y or b==x:
                    continue
                if (between(a,x,b) and between(a,x,y)) or (between(x,a,b) and between(x,a,y)):
                    shared.append(m)
            p = name.get("place")
            rewrite = []
            if p:
                for n,projection in writes[p["local"]]:
                    if a!=n and p["projection"][:len(projection)]==projection and between(a,n,b):
                        rewrite.append(n)
            if shared or rewrite or old:
                stats["overlap"] += bool(shared)
                stats["write"] += bool(rewrite)
                stats["both"] += bool(rewrite and shared)
                stats["candidates"] += bool(rewrite or shared)
                stats["missing"] += bool((rewrite or shared) and not old)
                stats["extra"] += bool(not(rewrite or shared) and old)
                found.append([mid,body,u,a,v,b,how,shared,rewrite,label])
    return stats,found


def run(root):
    sources=json.load(open(root/"sources.json"))
    stats=Counter()
    cases={}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        paths=(root/"pages"/(k+".json.gz") for k in sources)
        for k,(counts, findings) in zip(sources,pool.map(scan,paths,chunksize=8)):
            stats.update(counts)
            if findings:
                cases[k]=findings
    print(root.name,len(cases),stats,flush=True)
    (root/"prior-values.json").write_text(
        json.dumps(dict(stats=stats,cases=cases),ensure_ascii=False,indent=1)+"\n")


if __name__=="__main__":
    for arg in sys.argv[1:]:
        run(Path(arg))
