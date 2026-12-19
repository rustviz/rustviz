"""Confirm the moved component and its usable siblings at exact
straight-line insertions. The separate reader proves paths and identity."""
from pathlib import Path
import sys,os,subprocess as sp,json
out=Path(os.environ["RUNDIR"])/"big"/sys.argv[1]
out.mkdir(exist_ok=False)
root=Path('rustviz-plugin/tests')
count=0
def probe(stem,name,after,expected):
    global count
    lines=(root/(stem+'.rs')).read_text().splitlines(True)
    for expr,ok in expected:
        b=lines.copy()
        b.insert(after,"let _check = &"+expr+";\n")
        f=out/(name+"-"+str(count)+".rs")
        f.write_text(''.join(b))
        r=sp.run(['rustc','--edition=2024','--crate-type=lib','--crate-name=proof',
                  '--emit=metadata','-Awarnings','--error-format=json','-o',out/'probe.rmeta',f],capture_output=True)
        f.with_suffix('.json').write_bytes(r.stderr)
        matches=[]
        for d in map(json.loads,r.stderr.splitlines()):
            if any(s['is_primary'] and s['line_start']==after+1 for s in d['spans']):
                matches.append(((d['code']or{}).get('code'),d['message'],[s['line_start']for s in d['spans']]))
        print(stem,name,'after',after,expr,r.returncode,matches,flush=True)
        if ok:
            assert not r.returncode
        else:
            assert r.returncode and any(k=="E0382"for k,_,_ in matches)
        count+=1

owner="rv3_owner_lines_1852"
for line,ok0,ok1 in [(25,True,True),(26,False,True),(27,False,False),(28,False,False)]:
    probe(owner,"box",line,[("b",ok0 and ok1),("b.0",ok0),("b.1",ok1)])
for line in (13,15):
    probe("known_bugs/1711_struct_inner_move_chain","pair",line,
          [("r",False),("r.pair",False),("r.pair[0]",False),("r.pair[1]",False)])
print(count,'probes')
