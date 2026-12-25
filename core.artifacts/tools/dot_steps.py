"""Check the order of all displayed actions on a dot.

The page exports only which reasons went into each sentence. Recover the
order constraints from rustc's own blocks and reconstruct both graphs. A
pair is ordered only within one traversal, never through a back edge.
Keep uncertain pairs, simultaneous explanations and repetitions separate.
"""
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from itertools import combinations
from pathlib import Path
import gzip,json,os,sys


class Graph:
    def __init__(self,t,edges):
        self.g={b["end"][0]:[y for y,_ in b[edges] if not t["blocks"][y]["cleanup"]]
                for b in t["blocks"] if not b["cleanup"]}
        # Compute natural loop edges independently. An edge y -> x goes
        # round a loop iff x dominates y. Cache that test only for edges
        # on a cycle in DFS. Keep both directions of irreducible cycles.
        self.back=set()
        stack=[(0,False)]
        active=set()
        self.live=set()
        while stack:
            b,leave=stack.pop()
            if leave:
                active.discard(b)
                continue
            if b in self.live:
                continue
            self.live.add(b)
            active.add(b)
            stack.append((b,True))
            for y in self.g.get(b,()):
                if y in active:
                    if b not in self.flood(0,y):
                        self.back.add((b,y))
                else:
                    stack.append((y,False))
        self.cache={}

    def flood(self,start,exclude):
        seen=set()
        todo=[start]
        while todo:
            b=todo.pop()
            if b==exclude or b in seen:
                continue
            seen.add(b)
            todo.extend(self.g.get(b,()))
        return seen

    def follows(self,x,y):
        if x[0]==y[0]:
            return x[1]<y[1]
        start=x[0]
        if start not in self.cache:
            reached=set()
            todo=[start]
            while todo:
                b=todo.pop()
                if b in reached:
                    continue
                reached.add(b)
                todo.extend(v for v in self.g.get(b,()) if (b,v) not in self.back)
            self.cache[start]=reached
        return y[0] in self.cache[start]

    def order(self,x,y):
        a,j=x
        b,k=y
        if a[0] not in self.live or b[0] not in self.live:
            return "absent"
        if x==y:
            return "same"
        if j is not None and k is not None and j!=k:
            return "separate"
        # A shared cleanup can only be visited on the named jump.
        ab=self.follows(a,b) and (k is None or k==j or a==k or self.follows(a,k))
        ba=self.follows(b,a) and (j is None or j==k or b==j or self.follows(b,j))
        if ab and ba:
            return "cycle"
        return "before" if ab else "after" if ba else "separate"


def anchor(loc,c):
    # The dot at a receipt describes the store, even when another
    # instruction produced the incoming value via an unnamed temporary.
    n=c["at"]
    result=c["data"].get("Event",{}).get("what",{}).get("Transfer",{}).get("Result")
    if result and "Column" in result["to"]["at"]:
        n=result["to"]["at"]["Column"][1]
    return tuple(loc[n]),tuple(loc[c["jump"]]) if c.get("jump") is not None else None


def tag(c):
    event=c["data"].get("Event",{}).get("what",{})
    for name in ("Transfer","Destruction"):
        if name in event:
            return next(iter(event[name]))
    return next(iter(event),next(iter(c["data"])))


def audit(file):
    p=json.load(gzip.open(file))
    checks=p["checks"]
    marks=checks["marks"]
    raw={t["body"]:t for t in checks["rustc"]}
    loc={w["body"]:w["locations"] for w in checks["witnesses"]}
    graphs={}
    counts,patterns,problems=Counter(),Counter(),[]
    for mid,i in marks["elements"]:
        m=marks["list"][i]
        if m["kind"]!="Dot":
            continue
        counts["dots"]+=1
        links=checks["steps"][str(i)]
        claims=p["claims"].get(mid,[])
        assert len(links)==len(claims)
        counts["sentences"]+=len(links)
        counts["multiple sentences"]+=int(len(links)>1)
        pos=defaultdict(list)
        for rank,who in enumerate(links):
            assert who
            for part,num in who:
                pos[part,num].append(rank)
        counts["multiple causes"]+=int(len(pos)>1)
        counts["represented"]+=len(pos)
        for part,(body,info) in enumerate(m["reason"]["parts"]):
            causes=info["causes"]
            counts["causes"]+=len(causes)
            ids=[k for k in range(len(causes)) if (part,k) in pos]
            for x,y in combinations(ids,2):
                counts["pairs"]+=1
                if body not in graphs:
                    graphs[body]=[Graph(raw[body],key) for key in ("targets","checked_targets")]
                a,b=(anchor(loc[body],causes[q]) for q in (x,y))
                order,checked=(g.order(a,b) for g in graphs[body])
                if order!=checked:
                    counts["different graphs"]+=1
                if order=="after":
                    x,y,a,b=y,x,b,a
                first,second=pos[part,x][0],pos[part,y][0]
                before,after=tag(causes[x]),tag(causes[y])
                if order in ("before","after"):
                    status=("backward" if first>second else "merged" if first==second else "forward")
                else:
                    status=order
                counts[status]+=1
                if status not in ("backward","merged","same"):
                    continue
                if status=="same" and first==second and before==after=="Part":
                    status="same drop"
                    counts[status]+=1
                if status=="same":
                    continue
                patterns[status+" "+before+" "+after]+=1
                problems.append(dict(mark=mid,body=body,fn=raw[body]["name"],status=status,
                    indices=[part,x,y],actions=[before,after],at=[a,b],positions=[first,second],
                    graph=[order,checked],claims=[next(iter(claims[q]["claim"])) for q in (first,second)]))
    return file.name[:-8],counts,patterns,problems


def run(root):
    files=sorted((root/"pages").glob("*.json.gz"))
    totals,pages,patterns,records=Counter(),Counter(),Counter(),{}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for key,counts,tags,issues in pool.map(audit,files,chunksize=12):
            totals.update(counts)
            pages.update(k for k,n in counts.items() if n)
            patterns.update(tags)
            if issues:
                records[key]=issues
    summary=dict(inputs=len(files),counts=totals,pages=pages,review=len(records),patterns=patterns)
    print(root.name,totals,patterns.most_common(10),flush=True)
    (root/"dot-steps.json").write_text(json.dumps(summary,indent=1,sort_keys=True)+"\n")
    with gzip.GzipFile(root/"dot-steps.issues.json.gz","wb",mtime=0) as dest:
        dest.write(json.dumps(records,separators=(",",":"),ensure_ascii=False).encode())
    return bool(totals["backward"])


if __name__=="__main__":
    sys.exit(any([run(Path(d)) for d in sys.argv[1:]]))
