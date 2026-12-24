"""Get every diagnostic label for disagreeing questions, including the self-move label."""
import sys,os,json,subprocess,tempfile,importlib.util
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
gaps,out,script=map(Path,sys.argv[1:4])
sys.argv=[str(script),os.getcwd(),str(out),os.environ['STEVEDORE_THREADS']]
spec=importlib.util.spec_from_file_location('ask',script)
ask=importlib.util.module_from_spec(spec)
spec.loader.exec_module(ask)
def probe(item):
    key,program,row,name,op,original,*_=item
    pre=ask.OPS[op].format(name)
    lines=Path(program).read_text().rstrip('\n').split('\n')
    with tempfile.TemporaryDirectory() as tmp:
        ok,msgs=ask.rustc(tmp,ask.put(lines,row-1,pre))
    labels=[]
    for m in msgs:
        if m.get('level')!='error': continue
        labels.append([ask.code(m),m['message'],[[s['line_start'],s['column_start'],s.get('label'),s['is_primary']] for s in m['spans']]])
    return [program,row,name,op,ok,labels,ask.errors(msgs,row,len(pre))==original]
todo=[]
for l in gaps.read_text().splitlines():
    a=json.loads(l)
    if a[0].startswith(('accepted','refused','reason')):todo.append(a)
with ThreadPoolExecutor(max_workers=ask.WORKERS) as pool, out.open('w') as log:
    for i,record in enumerate(pool.map(probe,todo),1):
        print(json.dumps(record,separators=(',',':')),file=log)
        if i%500==0 or i==len(todo): print(i,flush=True)
