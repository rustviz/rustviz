"""Check identity and legibility of temporary holders in pages.py --checks output.

A drop obligation with the same lender and loan id as the restriction must
still have a holder at that gap. This implication only exercises restrictions
for which a drop obligation was printed. Inspect column collisions separately,
including projections that don't themselves keep any borrow alive.
"""
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, json, os, re, sys

sys.path.insert(0,str(Path(__file__).resolve().parent))
from dot_steps import Graph


def key(place):
    return place["local"], json.dumps(place["projection"],sort_keys=True)


def names(obj):
    if isinstance(obj,dict):
        if "text" in obj and isinstance(obj.get("place"),dict) and "local" in obj["place"]:
            yield obj
        else:
            for v in obj.values():
                yield from names(v)
    if isinstance(obj,list):
        for v in obj:
            yield from names(v)


def missing(by, required):
    return required - {key(h["place"]) for h in by if h.get("place")}


def deliveries(t,w,at,loan,holder):
    """Can this value already have reached the destructor's place?

    A guard that names the eventual drop does not imply an early store.
    Check each absence separately, without discarding the raw finding.
    """
    bs=[e["at"] for e in t["events"] if e["k"]=="Borrow" and e.get("loan")==loan]
    stores=[e["at"] for e in t["events"] if e["k"] in ("Assignment","CallResult","YieldResult")
            and e["place"]["local"]==holder[0]]
    if not bs or not stores or "Before" not in at:
        return "unknown"
    end=w["locations"][at["Before"]]
    each=[]
    for mode in ("targets","checked_targets"):
        g=Graph(t,mode)
        each.append(any((b==s or g.follows(b,s)) and g.follows(s,end) for s in stores for b in bs))
    return "possible" if any(each) else "no receipt yet"


def inspect(f):
    page=json.load(gzip.open(f))
    checks=page["checks"]
    marks=checks["marks"]
    count=Counter(pages=1)
    issues=[]
    headings=defaultdict(set)
    owners=defaultdict(set)
    roots=defaultdict(set)
    aliases=defaultdict(set)
    oblig=defaultdict(set)
    for mid,i in marks["elements"]:
        mark=marks["list"][i]
        col=mark["on"].get("Column") if isinstance(mark.get("on"),dict) else None
        if not col:
            continue
        b=col["body"]
        if mid.startswith("hdr:"):
            count["headers"]+=1
            label=col["label"]
            if label.startswith("the temporary "):
                count["temporary headers"]+=1
                for p in col["places"]:
                    headings[b,label].add(key(p))
                    if not p["projection"]:
                        roots[b,p["local"]].add(label)
                    else:
                        count["temporary field labels"]+=1
        for entry in page["claims"].get(mid,[]):
            for c in [entry["claim"], *entry.get("also",[])]:
                if not isinstance(c,dict):
                    continue
                for name in names(c):
                    if "the temporary " in name["text"]:
                        p=name["place"]
                        count["temporary mentions"]+=1
                        aliases[b,p["local"]].add((name["text"],bool(p["projection"])))
                if "Borrowed" in c:
                    by=c["Borrowed"]["by"]
                    count["lists"]+=1
                    count["lists with temporary"]+=any("the temporary " in v["text"] for v in by)
                    count["lists with loop"]+=any(v["text"].startswith("the loop") for v in by)
                    if len(set(h["text"] for h in by))<len(by):
                        count["indistinguishable names"]+=1
                        issues.append([f.name,"list",mid,by])
                if "UntilDrop" in c:
                    d=c["UntilDrop"]
                    if "loan" not in d or not d["holder"].get("place") or not d["what"].get("place"):
                        count["untraced drop claims"]+=1
                        continue
                    count["drop claims"]+=1
                    h=d["holder"]
                    s=key(d["what"]["place"])
                    n=key(h["place"])
                    oblig[b,d["loan"],s,d["how"]].add(n)
                    owners[b,s,h["text"]].add(n)
    for (b,label),group in headings.items():
        if len({p[0] for p in group})>1:
            count["shared temporary labels"]+=1
            issues.append([f.name,"header",b,label,sorted(group)])
    for (b,root),mentions in aliases.items():
        headings_for_place=roots[b,root]
        for label,part in mentions:
            if not headings_for_place:
                count["temporary names without root header"]+=1
            elif not any(re.search(re.escape(x)+r"(?![₀-₉])",label) if part
                         else label in (x, "what "+x+" points to") for x in headings_for_place):
                count["different name"]+=1
                issues.append([f.name,"name",b,root,label,sorted(headings_for_place)])
    count["same lender and label"]=sum(len(h)>1 for h in owners.values())
    for w in checks["witnesses"]:
        for slot,at,status,loans,row in w["gap_table"]["states"]:
            if not status:
                continue
            for c in status[1]:
                claim=c["claim"]["Borrowed"]
                if not claim["what"].get("place"):
                    continue
                s=key(claim["what"]["place"])
                by=claim["by"]
                need=set()
                for k in loans:
                    need.update(oblig[w["body"],k,s,claim["how"]])
                count["gap lists"]+=1
                if not need:
                    continue
                count["with drop"]+=1
                count["multiple"]+=len(need)>1
                absent=missing(by,need)
                if absent:
                    count["missing"]+=1
                    t=next(t for t in checks["rustc"] if t["body"]==w["body"])
                    why=[deliveries(t,w,at,k,h) for k in loans for h in absent
                         if h in oblig[w["body"],k,s,claim["how"]]]
                    count["absent, "+", ".join(sorted(set(why)))]+=1
                    issues.append([f.name,"gap",w["body"],row,at,loans,sorted(absent),by,why])
                else:
                    for k in need:
                        partial=[h for h in by if not h.get("place") or key(h["place"])!=k]
                        assert missing(partial,need)=={k}
                        count["refused omissions"]+=1
    count["pages with shared labels"]=int(count["shared temporary labels"]>0)
    count["pages with temporary holder"]=int(count["lists with temporary"]>0)
    count["pages with same lender and label"]=int(count["same lender and label"]>0)
    return count,issues


def run(root):
    files=sorted((root/"pages").glob("*.json.gz"))
    total=Counter()
    issues=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for counts,found in pool.map(inspect,files,chunksize=5):
            total.update(counts)
            issues.extend(found)
    total["cases for review"]=len(issues)
    print(root.name,total,flush=True)
    (root/"keeper-labels.json").write_text(json.dumps(total,indent=1,sort_keys=True)+"\n")
    with gzip.GzipFile(root/"keeper-labels.json.gz","wb",mtime=0) as out:
        out.write(json.dumps(issues,ensure_ascii=False).encode())
    return bool(issues) or not files


if __name__=="__main__":
    sys.exit(run(Path(sys.argv[1])))
