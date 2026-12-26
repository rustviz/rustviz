"""Compare neighbouring uses and all their numbered underlines before and after.

Check the exact partition against the typed places in the original program.
Do not collect two equal-looking writes, different places, or two different
releases. Retain every compiler step, including more than one loan identity.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys
sys.path.insert(0,str(Path(__file__).parent))
from dot_reading import items, tag, same


def names(row):
    return [row["claim"], *row.get("also",[])]


def subject(row):
    if tag(row) not in ("Reads","BorrowMade","CopiedTo","CopiedIntoNew"):
        return None
    values=[]
    for claim in names(row):
        k=next(iter(claim))
        if k=="BorrowMade":
            claim={k:{a:v for a,v in claim[k].items() if a!="loan"}}
        values.append(claim)
    if not all(v==values[0] for v in values):
        return None
    return values[0],row.get("when"),row.get("may",False)


def index(p):
    ids=dict(p["checks"]["marks"]["elements"])
    for mid,group in items(p).items():
        key=str(ids[mid])
        caption=p["claims"][mid]
        refs=p["checks"]["steps"][key]
        order=p["checks"]["bullets"][key]
        yield mid,[(b,[caption[j] for j in positions],[refs[j] for j in positions])
                   for b,positions in zip(group,order,strict=True)]


def plan(rows,stats):
    proposed=[]
    for item,claims,refs in rows:
        if proposed and same(proposed[-1][0],item):
            previous,words,oldlinks=proposed[-1]
            identity=subject(claims[0])
            k=tag(claims[0])
            stats["adjacent "+k]+=1
            if len(words)==len(claims)==1 and identity and subject(words[0])==identity:
                stats["combine "+k]+=1
                pieces=sorted(set(previous["pieces"]+item["pieces"]))
                link=oldlinks[0]+[r for r in refs[0] if r not in oldlinks[0]]
                old=words[0]
                support=names(old)
                for value in names(claims[0]):
                    if value not in support:
                        support.append(value)
                old={**old}
                if len(support)>1:
                    old["also"]=support[1:]
                proposed[-1]=({**previous,"pieces":pieces},[old],[ [*link] ])
                stats["combined"]+=1
                continue
        proposed.append((item,claims,refs))
    return proposed


def scan(job):
    original,latest=job
    before=json.load(gzip.open(original))
    stats=Counter(pages=1)
    issues=[]
    other={}
    if latest:
        after=json.load(gzip.open(latest))
        other=dict(index(after))
        for k in ("rustc","marks"):
            assert before["checks"][k]==after["checks"][k],(original,k)
    for mid,rows in index(before):
        stats["dots"]+=1
        stats["items"]+=len(rows)
        possible=plan(rows,stats)
        if len(possible)<len(rows):
            stats["affected dots"]+=1
        if latest:
            observed=other.pop(mid,None)
            if possible!=observed:
                issues.append([original.name,mid,possible,observed])
    assert not other
    return stats,issues


def run(base,dest=None):
    files=sorted((base/"pages").glob("*.json.gz"))
    jobs=[(f,dest/"pages"/f.name if dest else None) for f in files]
    totals=Counter()
    problems=[]
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for counts,issues in pool.map(scan,jobs,chunksize=6):
            counts["affected pages"]=int(bool(counts["affected dots"]))
            totals.update(counts)
            problems.extend(issues)
    totals["errors"]=len(problems)
    print(base.name,totals,flush=True)
    output=dest or base
    (output/"dot-adjacent.json").write_text(json.dumps(totals,indent=1,sort_keys=True)+"\n")
    with gzip.GzipFile(output/"dot-adjacent.json.gz","wb",mtime=0) as f:
        f.write(json.dumps(problems,ensure_ascii=False).encode())
    return bool(problems) or not jobs


if __name__=="__main__":
    sys.exit(run(*map(Path,sys.argv[1:])))
