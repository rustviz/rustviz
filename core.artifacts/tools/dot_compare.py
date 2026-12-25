"""Join the two independent order screens without assuming either is right.

Run after dot_steps.py and the table session's prop_m2_order.py --out
DIR/m2.jsonl. Compare the mark, the claim pair and the actual locations
M2 attributed to it. Preserve even disagreements caused by reporting
limits or two sentences of a single explanation.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from dot_steps import anchor,Graph,tag


def label(claim):
    return next(iter(claim)) if isinstance(claim,dict) else claim


def compare(job):
    file,inputs=job
    doc=json.load(gzip.open(file))
    raw=doc["checks"]
    marks=raw["marks"]
    keys=dict(marks["elements"])
    loc={w["body"]:w["locations"] for w in raw["witnesses"]}
    data={t["body"]:t for t in raw["rustc"]}
    graphs={}
    cases=[]
    for issue in inputs:
        i=keys[issue["mark"]]
        mark=marks["list"][i]
        links=raw["steps"].get(str(i))
        records=[]
        if links:
            sentences=doc["claims"][issue["mark"]]
            def positions(kind):
                return [j for j,s in enumerate(sentences)
                        if label(s["claim"])==kind and s.get("when")==issue["when"]]
            for a in positions(issue["printed_first"]):
                for b in positions(issue["printed_second"]):
                    if b<=a:
                        continue
                    for pa,x in links[a]:
                        for pb,y in links[b]:
                            if pa!=pb:
                                continue
                            body,reasons=mark["reason"]["parts"][pa]
                            if body not in graphs:
                                graphs[body]=Graph(data[body],"targets")
                            left,right=(reasons["causes"][k] for k in (x,y))
                            c,d=(anchor(loc[body],r) for r in (left,right))
                            match=list(c[0]) in issue["first_locs"] and list(d[0]) in issue["second_locs"]
                            records.append(dict(indices=[pa,x,y],printed=[a,b],actions=[tag(left),tag(right)],
                                at=[c,d],match=match,order=graphs[body].order(c,d)))
        if not records:
            why="no common body" if links else "outside dots"
        elif any(x["order"]=="after" for x in records):
            why="also reversed"
        elif not any(x["match"] for x in records):
            why="different locations"
        else:
            why="/".join(sorted({x["order"] for x in records if x["match"]}))
        cases.append(dict(why=why,m2=issue,steps=records))
    return cases


def run(root):
    before=json.load(gzip.open(root/"dot-steps.issues.json.gz"))
    first=[(k,r["mark"]) for k,rows in before.items() for r in rows if r["status"]=="backward"]
    m2=[json.loads(s) for s in (root/"m2.jsonl").read_text().splitlines() if s]
    second=[(r["program"],r["mark"]) for r in m2]
    batches={}
    for r in m2:
        batches.setdefault(r["program"],[]).append(r)
    jobs=[(root/"pages"/(k+".json.gz"),rows) for k,rows in sorted(batches.items())]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        pairs=[result for part in pool.map(compare,jobs,chunksize=4) for result in part]
    assert len(pairs)==len(m2)
    counts=Counter(r["why"] for r in pairs)
    stats=dict(step_pairs=len(first),m2_pairs=len(second),step_marks=len(set(first)),m2_marks=len(set(second)),
               common_marks=len(set(first)&set(second)),only_steps=len(set(first)-set(second)),
               only_m2=len(set(second)-set(first)),m2_evidence=counts)
    print(root.name,stats,flush=True)
    (root/"dot-compare.json").write_text(json.dumps(stats,indent=1,sort_keys=True)+"\n")
    with gzip.GzipFile(root/"dot-compare.json.gz","wb",mtime=0) as dest:
        dest.write(json.dumps(pairs,ensure_ascii=False,separators=(",",":")).encode())


if __name__=="__main__":
    for directory in sys.argv[1:]:
        run(Path(directory))
