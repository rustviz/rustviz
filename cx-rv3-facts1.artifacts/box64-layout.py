"""Locate every explicit statement of heap allocation or of Box ownership independently."""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import sys, json, re, os, hashlib, zlib
from observe_case import rb, base
def item(job):
    tag,name=job
    path=base/tag/(name+'.z')
    d=rb.Drawing(base/tag,path)
    out=[]
    for i,m in enumerate(d.marks):
        if not any(re.search(r'allocat|\bheap\b|own the Box|the Box for .*? without dropping|only the Box (?:for .*? )?is dropped',s,re.I) for s in m.words):continue
        b=m.binding
        layout=[(size,q)for a,z,_,_,owner,size,q in d.hir["box_size"]
                if b and (owner,a,z)==(b.body,b.start,b.stop)]
        family="access" if any("still owns its allocation" in s or "still own the Box" in s for s in m.words) else "drop" if any("Box allocation" in s or "the Box for " in s for s in m.words) else "other"
        out.append(dict(program=name,tag=tag,mark=m.id,i=i,role=m.role,lane=m.lane,binding=vars(b) if b else None,size=layout,family=family,hit=bool(m.hit),words=m.words))
    return out
def main():
    ts=set((j["tag"],j["program"])for j in map(json.loads,open(sys.argv[1])))
    groups=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS","3")))as p:
        for items in p.map(item,sorted(ts),chunksize=10):
            for i in items:
                s=i["size"]
                k='missing' if not s else 'many' if len(s)!=1 else 'nonzero' if type(s[0][0])==int and s[0][0]>0 else s[0][0]
                groups[i["family"],k,i["role"]]+=1
                print(json.dumps(i,ensure_ascii=False))
    print(len(ts),sum(groups.values()),groups,file=sys.stderr)
if __name__=='__main__':main()
