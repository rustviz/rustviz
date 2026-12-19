"""Exact permutations on timeline targets; this inventory selects reviews.
Refer to the final readback and the NLL check for actual words and order."""
from read import *
from collections import defaultdict,Counter
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ['RUNDIR'])/'big'
one,two=sys.argv[1:3]
def work(job):
    prefix,name=job
    left,right=[get(B/(prefix+tag)/name)for tag in (one,two)]
    assert left["code_panel"]==right["code_panel"] and left["height"]==right["height"],(prefix,name)
    if left["timeline_panel"]==right["timeline_panel"]:return []
    def groups(r):
        out=defaultdict(list)
        for t in r['audit']['records']:
            if t['panel']=='timeline':out[t['mark']].append(t)
        return out
    a,b=map(groups,(left,right))
    def internal(q):return (q['body'],q['fact']['kind'],q['witness'],q['explain'],q['brief'])
    def summarize(v,rel):
        g=[]
        for t in v:
            if t.get("before_dot"):
                marks=rel["audit"]["records"]
                g.append([(q.startswith("a"),marks[int(q.strip("a"))]["mark"], internal(marks[int(q.strip("a"))]))if q.strip('a').isdigit() else q for q in t["before_dot"].split()])
        return g
    changes=[]
    for k in sorted(set(a)|set(b)):
        seq=[list(map(internal,rows))for rows in (a[k],b[k])]
        anchors=[summarize(t,r)for t,r in [(a[k],left),(b[k],right)]]
        why=[]
        if anchors[0]!=anchors[1]:why.append("anchor")
        if seq[0]!=seq[1]:why.append("shuffle" if Counter(seq[0])==Counter(seq[1])else "words")
        if not why:continue
        file=name.as_posix()[:-2]
        changes.append(dict(file=file,prefix=prefix,mark=k,bodies=sorted({r[0]for s in seq for r in s}),why=why,
            order=seq,anchors=anchors))
    return changes

if __name__=="__main__":
    samples=defaultdict(Counter)
    jobs=[]
    for prefix in ["","generated-","examples-"]:
        if len(sys.argv)>3 and prefix:continue
        for f in sorted((B/(prefix+two)).rglob("*.rs.z")):
            jobs.append((prefix,f.relative_to(B/(prefix+two))))
    with ProcessPoolExecutor(int(os.getenv('JOBS','4')))as pool:
        for g in pool.map(work,jobs,chunksize=6):
            if g:
                suite=g[0]["prefix"]or("book"if g[0]["file"].startswith("book/")else"combos"if g[0]["file"].startswith("combos/")else"corpus")
                samples[suite]['programs']+=1
                for x in g:
                    samples[suite]['/'.join(x["why"])]+=1
                    print(json.dumps(x,ensure_ascii=False))
    print("pairs",len(jobs),dict(samples),file=sys.stderr)
