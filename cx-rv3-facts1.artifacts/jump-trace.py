"""Product experiment. Find all witnessed exits with an existing physical end dot,
including those whose current hover is empty. Not a reader credit."""
from read import *
from collections import Counter
import re,csv
base=Path(os.environ["B"])
def one(tag,f):
    data=get(f)
    by_witness={}
    out=[]
    for r in data["audit"]["records"]:
        if r['fact']['kind'] in ['Drop','StorageEnd','NoPayload']:
            at=re.findall(r'bb\d+\[\d+\]',r["witness"])
            if len(at)==1:by_witness.setdefault((r['body'],at[0]),[]).append(r)
    hits=dict(get(base/('hit-'+tag)/f.relative_to(base/tag))['list'])
    j=-1
    for i,e in enumerate(ET.fromstring(data["timeline_panel"]).iter()):
        if not e.get("data-rv-id"):continue
        j+=1
        if e.get("data-rv-kind")!="dot":continue
        if not (e.get("data-rv-effect") and e.get("data-rv-site")):continue
        h=hits.get(j,{})
        b=int(e.get("data-rv-site").split(':')[0])
        for kind,point,exit,local in re.findall(r'(ScopeEnd|Drop)@(bb\d+\[\d+\])(?:\^(bb\d+\[\d+\]))?/_([0-9]+)\b',e.get('data-rv-effect')):
            term=by_witness.get((b,point),[])
            if not term and kind=="Drop":
                if not (exit or e.get('data-rv-origin')=='scope_end'):continue
                facts={q['body']:q for q in map(json.loads,zlib.decompress(f.with_suffix('.rustc').read_bytes()).splitlines())}
                raw=facts[b]
                n=int(re.search(r'bb(\d+)',point)[1])
                touched=set()
                while n not in touched:
                    touched.add(n)
                    bb=raw['blocks'][n]
                    targets=[k for k,_ in bb['targets'] if not raw['blocks'][k]['cleanup']]
                    if len(targets)!=1:break
                    n=targets[0]
                    m=[v for v in raw['events'] if v['k']=='ScopeEnd' and v['at'][0]==n and v['place']['local']==int(local)]
                    if m:
                        loc=m[0]['at']
                        term=by_witness.get((b,f'bb{loc[0]}[{loc[1]}]'),[])
                        break
            for r in term or [None]:
                status="missing" if not r else "jump" if "; jump at " in r['evidence'] else "here" if r["node"]==i else "elsewhere"
                out.append([tag,str(f.relative_to(base/tag))[:-2],b,local,e.get("data-rv-id"),kind,point,exit,e.get('data-rv-leg',''),e.get('data-rv-mark',''),status,int(bool(h.get('hit'))),r and r['mark'],r and r['witness'],r and r['arm'],r and r['explain']])
    return out
if __name__=="__main__":
    import multiprocessing as mp
    writer=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    writer.writerow('tag file body local id kind point exit leg mark status hit actual witness arm text'.split())
    counts=Counter()
    with mp.Pool(3) as pool:
        for rows in pool.starmap(one,[(tag,f)for tag in sys.argv[1:] for f in files(tag)],chunksize=6):
            writer.writerows(rows)
            counts.update((x[0],x[10]) for x in rows)
    print(counts,file=sys.stderr)
