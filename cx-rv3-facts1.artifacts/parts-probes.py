"""Confirm the moved component and its usable siblings at exact
straight-line insertions. The separate reader proves paths and identity."""
from pathlib import Path
import sys,os,subprocess as sp,json
out=Path(os.environ["RUNDIR"])/"big"/sys.argv[1]
out.mkdir(exist_ok=False)
root=Path('rustviz-plugin/tests')
count=0
def probe(stem,name,after,expected,arm=False):
    global count
    lines=(root/(stem+'.rs')).read_text().splitlines(True)
    for expr,ok in expected:
        b=lines.copy()
        if arm:
            # Insert inside the match arm and preserve its old result.
            lhs,body=b[after-1].split("=> ")
            b[after-1]=lhs+"=> {\n"
            b.insert(after,body.rstrip().removesuffix(",")+" },\n")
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
for line in (3,5,7):
    probe("or_pattern_if_let_different_values_else","choose",line,
          [(part,line==5) for part in ["t","t.0","t.1"]])
probe("or_pattern_nested_if_let","nested",3,[("t.0",True),("t.1",False),("t",False)])
probe("known_bugs/1595_struct_arm_parts_moved","closing",194,
      [("ap",False),("ap.a",False),("ap.xs",False),("ap.tag",True)])
probe("scope_drop_review","refill",13,[("a",False),("a[0]",False),("a[1]",False)])
for line in (12,13,18,19,20):
    p="b1" if line<15 else "b2"
    probe("box_payload_whole_move_898","arm",line,
          [(p,line==20),(p+".0",line==20),(p+".1",line in (12,18,20))],True)
print(count,'probes')
