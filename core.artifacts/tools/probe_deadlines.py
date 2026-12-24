"""Insert one use in each gap. Verify the intended error on that line."""
import json,subprocess,sys
from pathlib import Path

pages=Path(sys.argv[1])
morning=Path(sys.argv[2])
paths=json.load(open(pages/'sources.json'))
runs=[]
def test(k,before=None,command=None,code=None):
    path=morning/(k+'.rs') if k=='e_loop' else Path(paths[k])
    src=path.read_text().splitlines()
    if before:
        src.insert(before-1,command)
    p=subprocess.run(['rustc','-','--edition=2024','--crate-type=lib','--emit=metadata','-Awarnings',
        '--error-format=json','-o',str(pages/'deadline.rmeta')],capture_output=True,text=True,
        timeout=60,input='\n'.join(src)+'\n')
    ds=[d for d in map(json.loads,p.stderr.splitlines())if d.get('level')=='error' and d.get('code')]
    actual=[(d['code']['code'],next(s['line_start']for s in d['spans']if s['is_primary']))for d in ds]
    print(k,before,command,actual)
    runs.append(dict(file=k,before=before,command=command,returncode=p.returncode,diagnostics=ds))
    assert p.returncode==int(bool(code)) and actual==([(code,before)] if code else []),p.stderr

a='e_loop'
b='for_iter_method_borrow_1347'
c='rtfix1_rt18_iter_mut_break_keep_ref'
for k in (a,b,c):test(k)
for n in range(3,9):
    test(a,n,'let _ = &grid;','E0502'if 4<=n<=7 else None)
for n in range(3,9):
    test(a,n,'grid.clear();','E0499'if 4<=n<=7 else None)
for n in (8,9,10,11,12,13,18,19,20):
    test(b,n,'v.clear();','E0502' if n in (11,12) else 'E0499' if n in (8,9,18,19) else None)
test(c,14,'words.clear();','E0499')
test(c,17,'words.clear();')
(pages/'deadline-probes.json').write_text(json.dumps(runs,indent=2)+'\n')
