"""Last direct use and loan exit. Read the exact body and issue against
the NLL dump and locate both sentences on the reached mark in both styles.
Count indistinguishable repeated words as such, not as a successful check.
"""
from read import *
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from functools import lru_cache
import runpy,re
B=Path(os.environ['B'])
D=runpy.run_path(str(Path(__file__).with_name("nll65-trace.py")))
tag=sys.argv[1]


def read(job):
    name,rows=job
    path=D['locate'](name,tag)
    suite=path.relative_to(B).parts[0]
    compiler={r['body']:r for r in map(json.loads,zlib.decompress(path.with_suffix(".rustc").read_bytes()).splitlines())}
    proofs=defaultdict(list)
    records=get(path)["audit"]["records"]
    for q in records:proofs[q["mark"]].append(q)
    dumps=D["load"](name)
    hits=get(B/("hit-"+suite)/(name+".z"))["list"]
    for x in rows:
        s,e=records[x["last"]],records[x["end"]]
        assert e["mark"]==s["mark"]==x["mark"] and s["body"]==e["body"]==x["body"]
        assert s["witness"]=="Point(At("+x["issue"]+"))" and e["witness"]==x["exit"]
        assert e["fact"]["loan"]==x["loan"]
        record,status=D['inspect'](dict(x,marks=[x['mark']]*2),proofs,compiler,dumps)
        raw=compiler[x["body"]]
        holder=s["fact"]["holder"]["id"]
        last=[i for i,q in enumerate(raw["events"]) if q["k"]=="ReferenceLastUse"
              and q["place"]==holder and tuple(q["at"])==D["bb"](x["issue"])]
        shown=[]
        for i,u in hits:
            if u["id"]!=x['mark'] or not u["hit"]:continue
            for j,k in enumerate(("explain","brief")):
                text=u["words"][j]
                a,z=s[k],e[k]
                positions=[text.find(w) for w in (a,z)]
                if not a or not z or any(text.count(w)!=1 for w in (a,z)) or positions[0]==positions[1]:
                    check="ambiguous"
                elif positions[0]<positions[1]:
                    check="use first"
                else:
                    check="release first"
                shown.append(dict(target=i,style=k,check=check,text=text,positions=positions))
        yield dict(file=name,body=x["body"],mark=x["mark"],kind=x["kind"],issue=x['issue'],exit=x['exit'],
                   projection=x["projection"],gap=x["gap"],last=x['last'],end=x['end'],holder=holder,events=last,
                   status=status,mir=record,readings=shown)


def audit(job):
    return list(read(job))


if __name__=="__main__":
    by=defaultdict(list)
    stats=Counter()
    with open(B/(tag+"-local68.jsonl"))as f:
        for x in map(json.loads,f):by[x["file"]].append(x)
    with ProcessPoolExecutor(int(os.getenv('JOBS',3)))as pool:
        for result in pool.map(audit,by.items(),chunksize=5):
            for r in result:
                print(json.dumps(r,ensure_ascii=False))
                stats[r["status"]]+=1
                stats["event count",len(r["events"])]+=1
                stats["styles",len(r["readings"])]+=1
                for u in r["readings"]:stats[u["check"]]+=1
    print('files',len(by),'pairs',sum(map(len,by.values())),stats,file=sys.stderr)
