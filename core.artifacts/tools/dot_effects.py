"""Count conclusions on every dot and check their own prerequisites."""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from dot_steps import tag


def audit(file):
    p=json.load(gzip.open(file))
    c=p["checks"]
    marks=c["marks"]
    count=Counter()
    issues=[]
    planted=Counter()
    for mid,i in marks["elements"]:
        mark=marks["list"][i]
        if mark["kind"]!="Dot":
            continue
        steps=c["steps"][str(i)]
        labels=[next(iter(q["claim"])) for q in p["claims"].get(mid,[])]
        ends={tuple(w):n for n,causes in enumerate(steps) if labels[n]=="BorrowEnds" for w in causes}
        if ends:
            count["end dots"]+=1
            count["end causes"]+=len(ends)
        for n,causes in enumerate(steps):
            if labels[n]!="Borrowed":
                continue
            # A closure can begin with a restriction. It is an entry
            # state directly, with no preceding release.
            inputs=[mark['reason']['parts'][b][1]['causes'][j] for b,j in causes]
            if all(tag(r)=="State" and "Entry" in r["fact"] for r in inputs):
                count["entry restrictions"]+=1
                continue
            anchor=[ends.get(tuple(w)) for w in causes]
            count["following sentences"]+=1
            count["following causes"]+=len(anchor)
            if len(causes)>1:
                count["several causes"]+=1
            if len(set(anchor))>1:
                count["several ends"]+=1
            def wrong(pos,required):
                return any(q is None or q>=pos for q in required)
            def report(status):
                issues.append(dict(program=file.name[:-8],mark=mid,position=n,links=causes,
                    ends=anchor,labels=labels,status=status))
                count[status]+=1
            if wrong(n,anchor):
                report("early or missing")
            for q in set(anchor):
                if q is None:
                    continue
                # Insist even on the last prerequisite of a shared limit.
                shifted=[a if a!=q else n+1 for a in anchor]
                planted["trials"]+=1
                planted["rejected"]+=wrong(n,shifted)
        exits={}
        for part,(b,reasons) in enumerate(mark['reason']['parts']):
            for j,r in enumerate(reasons['causes']):
                if tag(r)!="Leaves":
                    continue
                which=[n for n,group in enumerate(steps) if [part,j] in group and labels[n]=="OutOfScope"]
                count["exit causes"]+=1
                for n in which:
                    who=r['data']['Event']['what']['Leaves']['what']
                    key=(part,str(who['place']),tuple(r.get('piece') or ()))
                    exits.setdefault(key,[]).append((n,r['at'],r.get('jump'),j))
        for key,rows in exits.items():
            if len(rows)>1:
                count["same exit place and piece"]+=1
            if len({n for n,*_ in rows})>1:
                count["distinct claims on same piece"]+=1
                issues.append(dict(program=file.name[:-8],mark=mid,exit=rows,labels=labels,
                                   status="distinct claims on same piece"))
    return count,planted,issues


def run(root):
    files=sorted((root/'pages').glob('*.json.gz'))
    totals=Counter()
    pages=Counter()
    planted=Counter()
    cases=[]
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for counts,tests,issues in pool.map(audit,files,chunksize=12):
            totals.update(counts)
            pages.update(q for q,n in counts.items() if n)
            planted.update(tests)
            cases.extend(issues)
    print(root.name,totals,planted,flush=True)
    (root/'dot-effects.json').write_text(json.dumps(dict(inputs=len(files),counts=totals,
        pages=pages,plants=planted,cases=cases),indent=1,sort_keys=True)+'\n')
    assert planted['trials']==planted['rejected']
    return totals["early or missing"]


if __name__=='__main__':
    sys.exit(bool(sum(run(Path(d)) for d in sys.argv[1:])))
