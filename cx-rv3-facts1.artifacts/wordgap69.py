"""Survey whole marks suppressed by the proof word limit. Keep
separate counts when other proofs on that mark remain visible."""
from read import *
from concurrent.futures import ProcessPoolExecutor
from collections import Counter
B=Path(os.environ["RUNDIR"])/'big'
tag=sys.argv[1]
def work(inp):
    root,path=inp
    raw=get(B/root/path)
    gaps=raw["audit"]["gaps"]
    limit=[r for r in gaps if r.get("reason")=="word limit"]
    def summarize(r):
        panel=r.get("panel")
        i=r.get("node")
        d=dict(file=str(path)[:-2],panel=panel,node=i)
        if i is not None:
            item=list(ET.fromstring(raw[panel+"_panel"]).iter())[i]
            d.update(mark=item.get("data-rv-id"),role=item.get("data-rv-kind"),
                     tooltip=item.get("data-tooltip-brief"),label=item.get("data-rv-label"))
            d["gaps"]=[g.get("mark")for g in gaps if g.get("panel")==panel and g.get("node")==i and g.get("mark")]
        else:
            d["gap"]=r
        return d
    return list(map(summarize,limit))
if __name__=='__main__':
    jobs=[]
    for prefix in ("","generated-","examples-"):
        root=prefix+tag
        jobs.extend((root,f.relative_to(B/root))for f in files(root))
    stats=Counter()
    nprog=0
    with ProcessPoolExecutor(int(os.getenv("JOBS","3")))as pool:
        for group in pool.map(work,jobs,chunksize=9):
            nprog+=bool(group)
            for x in group:
                stats[x["panel"],x.get("role"),bool(x.get("tooltip"))]+=1
                print(json.dumps(x,ensure_ascii=False))
    print("word limit",len(jobs),nprog,stats,file=sys.stderr)
