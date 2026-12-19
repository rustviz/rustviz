"""Contrast stored value descriptions, proof cuts and new operand modes of a targeted build."""
from read import *
import csv,multiprocessing
from concurrent.futures import ProcessPoolExecutor
base=Path(os.environ["RUNDIR"])/"big"
old,new=sys.argv[1:3]
def group(d):
    out=collections.defaultdict(list)
    for r in d["audit"]["records"]:
        out[r["body"],r["witness"],r["fact"]["kind"],r["mark"]].append(r)
    return out
def inspect(file):
    name=file.relative_to(base/new)
    a,b=get(base/old/name),get(file)
    if not os.getenv("PROOF_ONLY"):assert a["code_panel"]==b["code_panel"]
    if a["timeline_panel"]==b["timeline_panel"]:return []
    left,right=group(a),group(b)
    out=[]
    for key in sorted(left.keys()|right.keys(),key=str):
        for x,y in zip(left[key],right[key],strict=True):
            if x['explain']==y['explain']and x['brief']==y['brief']:continue
            typ=y['fact'].get("stored",{}).get("source",{})
            why=' '.join(typ.keys())or y['fact']['kind']
            out.append([str(name)[:-2],*key,why,x["explain"],y["explain"],x["brief"],y["brief"],y.get('evidence','')])
    if not os.getenv("PROOF_ONLY"):assert out,name
    return out
if __name__=='__main__':
    s=collections.Counter()
    w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    data=files(new)
    with ProcessPoolExecutor(int(os.environ.get("JOBS",2)),mp_context=multiprocessing.get_context("fork")) as pool:
        for rec in pool.map(inspect,data,chunksize=5):
            if rec:s['programs']+=1
            for line in rec:
                w.writerow(line)
                s[line[5]]+=1
    print(len(data),s,file=sys.stderr)
