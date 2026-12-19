"""Survey remaining path labels. These are search hints, not verdicts."""
from read import *
import csv,re
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
tag=sys.argv[1]
def cue(x):
    if not x:return ""
    if isinstance(x,str):return x
    k,v=next(iter(x.items()))
    if k=="All":
        return ' '.join(cue(z) for a,b,z in v)
    if k=="Enum": return str(v['choice']).replace('\\','')
    if k=="Comparison":
        if v.get("condition"):return v['condition'][1]
        return "Test" if v.get("written") else "Cmp"
    return k
def inspect(job):
    suite,f=job
    doc=get(f)
    if "audit" not in doc:return []
    rows=[]
    raw=None
    for p in doc["audit"]["records"]:
        if not any("On this path, " in p[k] for k in ("explain","brief")):continue
        x=p.get('arm') or ''
        group=cue(p.get("cue"))
        src,ty,mac,category="","","",""
        if x:
            if raw is None:raw={r['body']:r for r in map(json.loads,zlib.decompress(f.with_suffix('.rustc').read_bytes()).splitlines())}
            b=raw[p["body"]]
            start=x.split(' -> ')[0]
            q=b['blocks'][int(start.split('[')[0][2:])]
            site=b["sites"][start]
            src=site["line"]
            mac=" ".join(map(str,site["macros"]))
            if 'tested' in q:
                l=q['tested']['local']
                var=b["vars"][l]
                ty=var['ty']
                z={t['op'] if t.get('op') else t['k'] for t in b['events'] if t['k'] in ('CallResult','Assignment') and t.get('place',{}).get('local')==l}
                category="+".join(sorted(z)) or ("Input" if var["user"] else "?")
        rows.append([suite,f.name[:-2],p["body"],p["mark"],p["fact"]["kind"],src,ty,mac,category,x,group,p["explain"]])
    return rows
if __name__=="__main__":
    jobs=[]
    for s in (tag,'examples-'+tag,'generated-'+tag):
        for f in files(s):
            jobs.append(('generated' if s.startswith('generated-') else 'examples' if s.startswith('examples-') else ('combos' if f.parent.name=='combos' else 'corpus'),f))
    counts=Counter()
    w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    w.writerow("suite file body mark kind line type macros lhs arm cues text".split())
    with ProcessPoolExecutor(4) as pool:
        for rows in pool.map(inspect,jobs,chunksize=12):
            for row in rows:
                w.writerow(row)
                counts[(row[0],row[10] or (row[6][:25],row[8]))]+=1
    for suite in ("corpus","combos","generated"):
        c=Counter({t:n for (s,t),n in counts.items() if s==suite})
        print(suite,sum(c.values()),c.most_common(18),file=sys.stderr)
