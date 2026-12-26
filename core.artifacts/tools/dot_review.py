"""Keep the original step screen, then resolve the remaining candidates.

In particular, a release may be attached to just one edge entering a
common instruction. Check for a path through both edges in its order.
Also record which steps the two-phase loan's two endpoints explain.
No claim or event is dropped from the original counts.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from dot_steps import Graph,anchor,tag


def limits(reason,w,raw):
    loc=w['locations']
    n,jump=anchor(loc,reason)
    start=finish=n
    evidence={}
    edge=reason.get("way")
    if edge is not None:
        a,b=w['edges'][edge]
        start,finish=tuple(loc[a]),tuple(loc[b])
        evidence["edge"]=[start,finish]
        if "End" in reason["fact"]:
            end=w['releases'][reason["fact"]["End"]]
            assert edge==end["edge"]
    if tag(reason)=="Lend":
        source=reason["data"]["Event"]["what"]["Transfer"]["Lend"]
        then=source["duration"]
        loan=source["from"]["value"].get("loan")
        for x in raw["events"]:
            if x["k"]!="Activation" or x["loan"]!=loan:
                continue
            evidence["activation"]=x["at"]
            if isinstance(then,dict) and then["Borrow"]["then"]=="OnlyHere":
                start=finish=tuple(x["at"])
    return start,finish,jump,evidence


def review(case):
    file,rows=case
    doc=json.load(gzip.open(file))
    c=doc['checks']
    mm=c['marks']
    ids=dict(mm['elements'])
    raw={t['body']:t for t in c['rustc']}
    wit={t['body']:t for t in c['witnesses']}
    gs={}
    result=[]
    for row in rows:
        x=row["mark"]
        i=ids[x]
        part,l,r=row['indices']
        b,d=mm["list"][i]["reason"]["parts"][part]
        a,z=[d["causes"][i] for i in [l,r]]
        t,w=raw[b],wit[b]
        if b not in gs:
            gs[b]=Graph(t,"targets")
        g=gs[b]
        (u,v,j,ea),(p,q,k,ez)=[limits(i,w,t) for i in (a,z)]
        meet=g.order((v,j),(p,k))
        reverse=g.order((q,k),(u,j))
        why="review"
        if row["actions"]==["Part","Leaves"]:
            # Are the StorageDead and the field cleanup explanations
            # both linked to this exact scope claim?
            attached=c["steps"][str(i)][row["positions"][1]]
            owner=[d["causes"][n] for part2,n in attached if part2==part]
            if any(tag(y)=="Leaves" and y["at"]==a["at"] and
                   y.get("jump")==a.get("jump") for y in owner):
                why="scope with member at that cleanup"
        elif any('edge' in e for e in [ea,ez]) and meet in ("after","separate") and reverse in ("after","separate"):
            why="no path through both visits"
        elif any('activation' in e for e in [ea,ez]) and meet=='after':
            why="activation after operand"
        elif row['claims'][0]=="Borrowed" or row['claims'][1]=="Borrowed":
            why="restriction in following gap"
        elif row['actions']==['Old','Store']:
            earlier=row["positions"][1]
            linked=[d["causes"][n] for part2,n in c["steps"][str(i)][earlier] if part2==part]
            if any(tag(y)=="Give" and g.order(anchor(w['locations'],y),(u,j))=="before" for y in linked):
                why="movement brackets old value"
        result.append(dict(program=file.name[:-8],**row,why=why,meeting=meet,reverse=reverse,
                           steps=[ea,ez],keys=[a["fact"],z["fact"]]))
    return result


def run(d):
    rows=json.load(gzip.open(d/'dot-steps.issues.json.gz'))
    jobs=[]
    for k,issues in rows.items():
        backward=[r for r in issues if r['status']=='backward']
        if backward:
            jobs.append((d/'pages'/(k+'.json.gz'),backward))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        result=[j for group in pool.map(review,jobs,chunksize=4) for j in group]
    assert len(result)==json.loads((d/'dot-steps.json').read_text())['counts'].get('backward',0)
    counts=Counter(s['why'] for s in result)
    print(d.name,len(result),counts,flush=True)
    (d/'dot-review.json').write_text(json.dumps(counts,indent=1,sort_keys=True)+'\n')
    with gzip.GzipFile(d/'dot-review.json.gz','wb',mtime=0) as dest:
        dest.write(json.dumps(result,separators=(',',':')).encode())


if __name__=='__main__':
    for arg in sys.argv[1:]:
        run(Path(arg))
