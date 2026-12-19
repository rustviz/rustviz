"""Compare code-panel links against source byte slices, including tspan tails."""
from observe_case import *
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from read import ET,get,files
import runpy,json,bisect

before,after=[runpy.run_path(q)['rows'] for q in sys.argv[1:3]]
def examine(job):
    root,path=job
    program=str(path.relative_to(base/root))[:-2]
    source=rb.source_of(program).read_bytes()
    code=ET.fromstring(get(path)['code_panel'])
    physical,tokens,offs=before(code,source)
    pos,fixed,starts=after(code,source)
    assert pos==physical and offs==starts
    old,new=[{(k,i,j) for k,pairs in links.items() for i,j in pairs}for links in (tokens,fixed)]
    removed=old-new
    added=new-old
    data=[]
    for label,items in [('old',removed),('new',added)]:
        for h,i,j in sorted(items,key=lambda q:q[1:]):
            n=bisect.bisect_right(offs,i)
            text=source[offs[n-1]:offs[n] if n<len(offs) else len(source)]
            data.append([program,n,h,label,i,j,source[i:j].decode(),text.decode().rstrip()])
    return Counter(files=1,old=len(old),new=len(new),removed=len(removed),added=len(added),changed=bool(data),
                   unbalanced=len(old)!=len(new),fewer=len(new)<len(old)),data

if __name__=="__main__":
    counts=Counter()
    jobs=[(root,path)for root in sys.argv[3:]for path in files(root)]
    assert jobs
    with ProcessPoolExecutor(int(os.getenv("JOBS",3)))as pool:
        for c,data in pool.map(examine,jobs,chunksize=6):
            counts.update(c)
            for x in data:print(json.dumps(x,ensure_ascii=False))
    print(counts,file=sys.stderr)
