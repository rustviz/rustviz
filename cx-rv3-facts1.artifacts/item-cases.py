"""Inventory the original explanations for loop desugarings, including the cue on other events."""
from read import *
from concurrent.futures import ProcessPoolExecutor
import multiprocessing,csv
B=Path(os.environ["RUNDIR"])/"big"
def scan(job):
    tag,p=job
    raw=zlib.decompress(p.read_bytes())
    case=("one iterator ends and another yields","this iterator yields an item after another ends","iterator’s next ")
    if not any(phrase.encode()in raw for phrase in case):
        return []
    data=json.loads(raw)
    out=[]
    for r in data["audit"]["records"]:
        s=r["explain"]
        k="+".join(label for label,phrase in zip(["old","new","item"],case) if phrase in s)
        if not k:continue
        out.append((tag,str(p.relative_to(B/tag))[:-2],r["body"],r["witness"],r["mark"],k,r["fact"]["kind"],r.get("result_type",""),s,r["brief"]))
    return out
if __name__=="__main__":
    jobs=[(tag,p)for tag in sys.argv[1:]for p in files(tag)]
    w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    c=collections.Counter()
    with ProcessPoolExecutor(4,mp_context=multiprocessing.get_context("fork"))as pool:
        for rows in pool.map(scan,jobs,chunksize=11):
            for row in rows:
                w.writerow(row)
                c[(row[5],row[6])]+=1
    print(len(jobs),"programs",sum(c.values()),"records",c,file=sys.stderr)
