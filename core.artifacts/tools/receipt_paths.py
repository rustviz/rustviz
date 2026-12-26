"""Find mutually exclusive sources on the same receiving dot.

Check the compiler points behind each distinct store or call result.
Never infer a branch from the row, or from the order of the bullets.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,sys,os
sys.path.insert(0,str(Path(__file__).resolve().parent))
from prior_values import one_pass


def inspect(path):
    page=json.load(gzip.open(path))
    c=page["checks"]
    stats=Counter()
    groups=[]
    raw={b["body"]:b for b in c["rustc"]}
    ws={w["body"]:w for w in c["witnesses"]}
    reach={}
    beginnings={}
    for mid,i in c["marks"]["elements"]:
        m=c["marks"]["list"][i]
        if m["kind"]!="Dot":continue
        stores=defaultdict(list)
        for b,part in m["reason"]["parts"]:
            for z in part["causes"]:
                e=z["data"].get("Event",{})
                action=e.get("what",{})
                store=action.get("Store")
                if not store:
                    rr=action.get("Transfer",{}).get("Result")
                    if not rr:continue
                    store=rr["to"]["value"]
                stats["receipts"]+=1
                stores[b].append((e,z,store))
        for b,ss in stores.items():
            if len(ss)<2:continue
            stats["several"]+=1
            w=ws[b]
            if b not in reach:
                reach[b]=one_pass(w)
                source=defaultdict(set)
                for route in w["routes"]:
                    a=route[0]
                    site=raw[b]["sites"].get("bb{}[{}]".format(*w["locations"][a]),{})
                    for key in ["span","callsite"]:
                        source[route[-1],tuple(site.get(key,()))].add(a)
                beginnings[b]=source
            def point(z):
                src=beginnings[b][z["at"],tuple(z.get("piece") or ())]
                return next(iter(src)) if len(src)==1 else z["at"]
            pts=[]
            for e,z,store in ss:
                p=point(z)
                pts.append((p,z["at"],e["may"],e["when"],store))
            before=reach[b]
            for j,(p,n,may,lane,left) in enumerate(pts):
                others=[]
                for k,(q,m,_,way,right) in enumerate(pts):
                    if p==q or lane!=way or left==right:continue
                    if before(p,p,q) or before(q,q,p):continue
                    others.append(k)
                if not others:continue
                key="common" if any(n==pts[k][1] for k in others) else "distinct"
                stats[key]+=1
                stats[key+" "+("possible" if may else "certain")]+=1
                if next(iter(left))=="Borrow" and left["Borrow"]["reborrow"]:
                    stats["reborrows"]+=1
                groups.append([mid,b,j,others,key,pts])
    return stats,groups


def run(root):
    stats=Counter()
    groups={}
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        names=json.load(open(root/"sources.json"))
        paths=(root/"pages"/(key+".json.gz") for key in names)
        for k,(counts,marks) in zip(names,pool.map(inspect,paths,chunksize=8)):
            stats.update(counts)
            if marks:groups[k]=marks
    print(root.name,len(groups),stats,flush=True)
    (root/"receipt-paths.json").write_text(json.dumps(dict(stats=stats,cases=groups),ensure_ascii=False,indent=1)+"\n")


if __name__=="__main__":
    for arg in sys.argv[1:]:run(Path(arg))
