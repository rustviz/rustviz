"""Ask about the binding and the pointee separately. Use the original rustc probe."""
import concurrent.futures,importlib.util,json,os,sys,tempfile
from pathlib import Path
ask,conflicts,out=map(Path,sys.argv[1:])
sys.argv=[str(ask),'.',str(out.parent),'1']
spec=importlib.util.spec_from_file_location("ask",ask)
probe=importlib.util.module_from_spec(spec)
spec.loader.exec_module(probe)
work=set()
for line in conflicts.open():
    k,why,prog,r,v,op,code,tag,*rest=json.loads(line)
    if k=='word' and why=='word disagrees with chosen instruction' and tag=='Borrowed' and op=='assign':
        for place in [v,'*'+v]:
            for test in ['read','mut','assign']:
                work.add((prog,r,place,test))

def query(q):
    prog,r,v,test=q
    lines=Path(prog).read_text().splitlines()
    added=probe.OPS[test].format(v)
    with tempfile.TemporaryDirectory() as d:
        ok,msg=probe.rustc(d,probe.put(lines,r-1,added))
        return [*q,ok,probe.errors(msg,r,len(added))]

with concurrent.futures.ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
    data=list(pool.map(query,sorted(work)))
out.write_text(json.dumps(data,indent=2)+'\n')
from collections import Counter
print(len(data),'copies in',len(set(q[0] for q in data)),'programs',Counter((p.startswith('*'),op,'accepted' if ok else err[0][0]) for f,r,p,op,ok,err in data))
