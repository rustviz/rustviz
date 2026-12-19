"""Count reached hover targets and separately printed occurrences per style.
Search both readbacks, including text contributed by adjacent marks."""
from read import *
from collections import Counter,defaultdict
import hashlib,csv,re
from concurrent.futures import ProcessPoolExecutor

version=sys.argv[1]
B=Path(os.environ["RUNDIR"])/"big"
tests={"line":r"\b[Ww]hen L[0-9]+\b", "borrow":r"\b[Ww]hen L[0-9]+ borrows\b",
       "rust":r"\b[Ww]hen Rust borrows [^,!?]+ on L[0-9]+\b",
       "assignment":r"\b[Ww]hen the assignment to \w+ on L[0-9]+ borrows\b",
       "during":r"\b[Dd]uring the (?:im)?mutable borrow of [^,!?]+ on L[0-9]+, you can’t",
       "possible":r"\b[Tt]he checker stops tracking a possible\b"}
compiled={k:re.compile(r) for k,r in tests.items()}

def one(pair):
    prefix,name=pair
    group=prefix[:-1] or (name.parts[0] if name.parts[0] in ("book","combos") else "corpus")
    hits=get(B/("hit-"+prefix+version)/name)
    doc=get(B/(prefix+version)/name)
    assert hashlib.sha256(doc["timeline_panel"].encode()).hexdigest()==hits["hash"]
    count=Counter(programs=1)
    report=[]
    for index,m in hits["list"]:
        if not m.get("hit"):continue
        count["targets"]+=1
        x,y=m["words"]
        for key,expr in compiled.items():
            a=len(expr.findall(x))
            b=len(expr.findall(y))
            if not a+b:continue
            count[key+" programs"]=1
            count[key+" targets"]+=1
            count[key+" Explain"]+=a
            count[key+" Brief"]+=b
            report.append([group,str(name)[:-2],index,m["id"],key,a,b,x,y])
    return group,count,report

if __name__=="__main__":
    rows=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    rows.writerow("suite program slot mark term Explain Brief long short".split())
    work=[(p,f.relative_to(B/(p+version))) for p in ("","examples-","generated-") for f in files(p+version)]
    totals=defaultdict(Counter)
    with ProcessPoolExecutor(int(os.getenv("JOBS",4))) as pool:
        for group,counts,report in pool.map(one,work,chunksize=8):
            totals[group]+=counts
            rows.writerows(report)
    totals["all"]=sum(totals.values(),Counter())
    for k,v in totals.items():print(k,dict(v),file=sys.stderr)
