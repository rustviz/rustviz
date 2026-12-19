"""Read every hit pair across builds, including changes to the viewer alone.
Use before/after geometry checks separately. Here we pair by exact mark ID
and occurrence. Count every loss of focus or compiler fact even when the
shape changed. The output includes every changed pair of visible strings.
"""
from read import *
from collections import Counter,defaultdict
import csv,re,runpy
from concurrent.futures import ProcessPoolExecutor

old,new=sys.argv[1:3]
path=Path(__file__).parent
jump=runpy.run_path(str(path/"jump-delta.py"))
lib=jump["lib"]
base=lib["B"]


def render_key(raw):
    marks={}
    seen=Counter()
    for x in raw.values():
        identity=x["id"]
        seen[identity]+=1
        marks[(identity,seen[identity])]=x
    return marks


def read(job):
    prefix,name=job
    suite=prefix[:-1] or (name.parts[0] if name.parts[0] in ("book","combos") else "corpus")
    tags=[prefix+x for x in [old,new]]
    hits=[get(base/("hit-"+s)/name) for s in tags]
    cnt=Counter(files=1)
    emitted=[]
    diffs=[]
    if hits[0]['hash']==hits[1]['hash']:
        if hits[0]['list']==hits[1]['list']:
            cnt["identical timeline and hovers"]+=1
            return suite,cnt,[],[]
        assert hits[0]["helperHash"]!=hits[1]["helperHash"]
        for (i,u),(j,v) in zip(hits[0]['list'],hits[1]['list'],strict=True):
            assert i==j and {k:s for k,s in u.items() if k!="words"}=={k:s for k,s in v.items() if k!="words"},(name,i,j)
        cnt["viewer only"]+=1
    else:
        cnt["timeline changed"]+=1
    docs=[get(base/s/name) for s in tags]
    marks=[render_key(lib["index"](d,h,shared=True)) for d,h in zip(docs,hits,strict=True)]
    facts,reach=zip(*(jump["at"](d,m) for d,m in zip(docs,marks)))
    a,b=marks
    empty=dict(at=None,id=None,hit=0,proof=[],words=["",""])
    for key in dict.fromkeys([*a,*b]):
        x,y=a.get(key,empty),b.get(key,empty)
        p,q=x["words"],y["words"]
        left,right=[jump["stems"](d,m) for d,m in zip(docs,(x,y))]
        if key not in b:change="removed"
        elif key not in a:change="new"
        elif x["hit"]!=y["hit"]:change="hit change"
        elif p!=q:
            if not p[0] or not q[0]:change="voiced" if not p[0] else "silenced"
            elif all(Counter(re.split(r"(?<=\.)\s+|\n+",s))==Counter(re.split(r"(?<=\.)\s+|\n+",t))
                     for s,t in zip(p,q,strict=True)):
                change="permutation"
            else:change="words"
        elif left!=right:change="proof only"
        else:continue
        if cnt["viewer only"]:
            assert change=="permutation" and left==right,(name,key,x["hit"],y["hit"],change,p,q)
        cnt[change]+=1
        if x["hit"]>y["hit"]:cnt["lost hit"]+=1
        if y["hit"]>x["hit"]:cnt["gained hit"]+=1
        moved=[]
        for seq,dst,direction in ((left-right,1,"to"),(right-left,0,"from")):
            for proof in sorted(seq):
                moved.append(jump["tag"](proof)+" "+direction+" "+" ".join(facts[dst].get(proof,[])))
        emitted.append([suite,str(name)[:-2],change,*key,x["at"],y["at"],x["hit"],y["hit"],
                        " | ".join(moved),*p,*q])
    for src,dst,what in ((0,1,"lost"),(1,0,"gained")):
        for k in sorted((facts[src].keys()-facts[dst].keys())|(reach[src]-reach[dst])):
            state=("proof" if k not in facts[dst] else "hit")+" "+what
            cnt[state]+=1
            diffs.append([suite,str(name)[:-2],state,*k,",".join(facts[src][k]),int(k in reach[src])])
    if emitted:cnt["changed observations"]+=1
    return suite,cnt,emitted,diffs

if __name__=="__main__":
    jobs=[]
    for prefix in sys.argv[4:] or ("","examples-","generated-"):
        a,b=[[p.relative_to(base/(prefix+s)) for p in files(prefix+s)] for s in [old,new]]
        assert a==b and a
        jobs.extend((prefix,name) for name in a)
    counts=defaultdict(Counter)
    with Path(sys.argv[3]).open("w") as extra, ProcessPoolExecutor(int(os.getenv("JOBS",2))) as pool:
        write=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
        details=csv.writer(extra,delimiter="\t",lineterminator="\n")
        write.writerow("suite program change mark occurrence before after old_hit hit details old_explain old_brief explain brief".split())
        details.writerow("suite program change body witness fact marks hit".split())
        for s,c,rows,deltas in pool.map(read,jobs,chunksize=4):
            write.writerows(rows)
            details.writerows(deltas)
            counts[s].update(c)
        for s,c in sorted(counts.items()):
            print(s,c,file=sys.stderr)
    if any(c[k] for c in counts.values() for k in ["lost hit","hit lost","proof lost","removed","silenced"]):
        raise SystemExit(1)
