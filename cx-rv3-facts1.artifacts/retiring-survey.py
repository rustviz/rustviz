"""Find written or implicit writes to _0 before ordinary lexical end proofs.
Inputs are for regression discovery, not part of the independent claim ledger."""
from read import *
import re
from concurrent.futures import ProcessPoolExecutor

def scan(f):
    doc=get(f)
    targets=[]
    for r in doc['audit']['records']:
        if (r['fact']['kind']!='StorageEnd' or r["fact"].get("parameter") or
            not (r.get("home") or "").startswith("Operand(")):continue
        at=re.fullmatch(r'Point\(At\(bb(\d+)\[(\d+)\]\)\)',r["witness"])
        if at: targets.append((r,*map(int,at.groups())))
    if not targets:return []
    data={u["body"]:u for u in map(json.loads,zlib.decompress(f.with_suffix(".rustc").read_bytes()).splitlines())}
    out=[]
    for r,k,j in targets:
        raw=data[r['body']]
        sites=raw['sites']
        op=[e for e in raw['events'] if e['k']=='Assignment' and e['place']['local']==0 and not e['place']['projection'] and e['at'][0]==k and e['at'][1]<j]
        if not op:continue
        e=max(op,key=lambda e:e['at'][1])
        def site(z):return sites[f"bb{k}[{z}]"]
        if site(e['at'][1])['line']==site(j)['line']:continue
        if any(q['k'] not in ('ScopeEnd','LoanEnd','ReferenceLastUse','CallerBoundary') and q['at'][0]==k and e['at'][1]<q['at'][1]<j for q in raw['events']):continue
        out.append((f.name[:-2],r['body'],k,j,r['fact']['place']['id']['local'],site(j)['line'],site(e['at'][1])['line'],e['at'][1],e['type'],r['mark'],r['explain'],r['evidence']))
    return out

if __name__=='__main__':
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        for mode in sys.argv[1:]:
            paths=files(mode);n=0
            for claims in pool.map(scan,paths,chunksize=5):
                for c in claims:
                    print(mode,*c,sep="\t")
                    n+=1
            print(mode,len(paths),n,file=sys.stderr)
