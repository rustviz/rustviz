"""Census of repeated hover items and a use ahead of the first receipt on a dot.

The latter is a question, not necessarily an error. A replacement of a value
can use its old value. Record the binding span and all compiler guard aliases.
A prior archive is optional. It can predate the export of checks.bullets.
"""
import gzip, json, os, sys
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
from xml.etree.ElementTree import fromstring


def tag(c):
    claim = c["claim"]
    return next(iter(claim)) if isinstance(claim, dict) else claim


def items(page):
    return {e.get("data-rv-id"):json.loads(e.get("data-rv-details"))["items"]
            for e in fromstring(page["timeline_panel"]).iter()
            if e.get("data-rv-kind")=="dot" and e.get("data-rv-details")}


def same(a,b):
    return a.get("heading")==b.get("heading") and a["text"]==b["text"]


def places(node):
    if isinstance(node, list):
        for e in node:
            yield from places(e)
    if isinstance(node, dict):
        if "place" in node and isinstance(node["place"], dict) and "local" in node["place"]:
            yield node["place"]
        else:
            for e in node.values():
                yield from places(e)


def receipt(claim):
    k=tag(claim)
    args=claim["claim"]
    if k in ("Moves","CopiedTo","Passed"):
        return args[k].get("to")
    if k in ("GetsNew","RawPointer"):
        return args[k].get("what")
    if k in ("BorrowMade","Reserved"):
        return args[k].get("by")


def scan(args):
    src,prior=args
    name=src.name[:-8]
    doc=json.load(gzip.open(src))
    now=items(doc)
    checks=doc["checks"]
    before=None
    stats=Counter(pages=1)
    cases=[]
    identifiers=dict(checks["marks"]["elements"])
    rustc={b["body"]:b for b in checks["rustc"]}
    for mid,buttons in now.items():
        stats["dots"]+=1
        i=identifiers[mid]
        mark=checks["marks"]["list"][i]
        col=(mark.get("on") or {}).get("Column") if isinstance(mark.get("on"),dict) else {}
        claims=doc["claims"][mid]
        origins=checks["bullets"][str(i)]
        links=checks["steps"][str(i)]
        evidence=mark["reason"]["parts"]
        if len(buttons)<2:
            continue
        stats["multi"]+=1
        def add(label,at,**kw):
            nonlocal before
            if prior and before is None:
                before=items(json.load(gzip.open(prior/src.name)))
            old=(before or {}).get(mid,[])
            changed=[(b.get("heading"),b["text"]) for b in old]!=[(b.get("heading"),b["text"]) for b in buttons]
            stats[label]+=1
            if changed and prior:
                stats[label+" changed"]+=1
            causes=[[evidence[p][1]["causes"][j] for p,j in links[js[0]]] for js in origins]
            cases.append(dict(program=name, mark=mid, kind=label, position=at,
                              tags=[tag(claims[js[0]]) for js in origins],
                              here=buttons,previous=old if changed else None,
                              sources=[[r.get("piece") for r in group] for group in causes],**kw))
        for idx,(a,b) in enumerate(zip(buttons,buttons[1:])):
            if same(a,b):
                left,right=[row[0] for row in origins[idx:idx+2]]
                add("repetition",idx,distinct=claims[left]!=claims[right],
                    common=any(q in links[right] for q in links[left]))
            if any(same(a,k) for k in buttons[idx+2:]):
                stats["same with intervening action"]+=1
        if not col or col["body"] not in rustc:
            continue
        aliases=col["places"]
        body=rustc[col["body"]]
        root=aliases[0]["local"]
        declaration=body["vars"][root]
        guards={p["local"] for p in aliases if body["vars"][p["local"]]["guard_ref"]}
        seen=[]
        for pos,group in enumerate(origins):
            c=claims[group[0]]
            if any(p in aliases for p in places(receipt(c))):
                if seen:
                    add("preceding use",pos,guard=bool(guards),guard_use=any(p["local"] in guards for p in seen),
                        binding=declaration["source"]["span"],user=declaration["user"],arg=declaration["arg"],
                        copy=declaration["copy_type"],places=aliases)
                break
            if tag(c) in ("Moves","CopiedTo","Reads","BorrowMade","Reserved","Guard","Changes",
                           "ChangesThrough","RawPointer","CopiedIntoNew"):
                seen.extend(p for p in places(c["claim"]) if p in aliases)
    return stats,cases


def run(root,prior=None):
    files=sorted((root/"pages").glob("*.json.gz"))
    counts=Counter()
    rows=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for stats,records in pool.map(scan,((f,prior/"pages" if prior else None) for f in files),chunksize=5):
            counts.update(stats)
            rows.extend(records)
    by=defaultdict(list)
    for r in rows:
        by[r["kind"]].append(r)
        if r["kind"]=="preceding use":
            by["guard alias" if r["guard"] else "without guard alias"].append(r)
    out=dict(counts=counts,sets={})
    for key,cases in sorted(by.items()):
        out['sets'][key]={}
        for sub,group in (("all",cases),("changed",[r for r in cases if r["previous"]])):
            out["sets"][key][sub]=dict(pages=len({r["program"] for r in group}),
                    dots=len({(r["program"],r["mark"]) for r in group}),
                    cases=len(group),tags=Counter(r["tags"][r["position"]] for r in group))
    print(root.name,json.dumps(counts),flush=True)
    (root/"dot-reading.json").write_text(json.dumps(out,indent=2,sort_keys=True)+"\n")
    with gzip.GzipFile(root/"dot-reading.json.gz","wb",mtime=0) as f:
        f.write(json.dumps(rows,ensure_ascii=False).encode())


if __name__=="__main__":
    run(*map(Path,sys.argv[1:]))
