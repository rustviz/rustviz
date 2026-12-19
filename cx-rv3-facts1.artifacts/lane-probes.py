"""Verify the default drawing exceptions in a fresh directory with rustc.
A wrap preserves the old arm's value and inserts both uses after it,
still in that arm. A separate negative control reads after the join.
"""
from pathlib import Path
import json,os,subprocess as sp,sys

B=Path(os.environ["RUNDIR"])/"big"
out=B/sys.argv[1]
out.mkdir(exist_ok=True)
expected = {
    # stem : displayed first row(s), lane, source arm lines, local, after merge
    "n1_lane": ((9,13),"25.0",(4,9),"v",14),
    "n1_loop": ((11,),"26.0",(4,7),"v",12),
    "seed97001_000885": ((37,),"153.1",(0,37),"o",38),
    "seed97001_001647": ((45,),"44.1",(0,45),"o",46),
    "seed97001_003067": ((37,),"107.2",(0,37),"s2",38),
}
def check(src,target,probe,err):
    assert probe in src
    f=out/(target+".rs")
    f.write_text(src)
    args=['rustc','--edition=2024','--crate-name=rv','--crate-type=lib','--emit=metadata','-Awarnings',
          '-Dunreachable-code','--error-format=json','-o',out/'test.rmeta',f]
    result=sp.run(args,capture_output=True)
    (out/(target+'.jsonl')).write_bytes(result.stderr)
    for_print=[]
    for diag in (json.loads(l) for l in result.stderr.splitlines() if l.startswith(b'{')):
        for span in diag["spans"]:
            if span["is_primary"] and probe in src.splitlines()[span["line_start"]-1]:
                for_print.append(((diag["code"] or {}).get("code"),diag["message"]))
    print(target,repr(probe),result.returncode,for_print,flush=True)
    assert result.returncode==0 if err is None else (result.returncode and err in dict(for_print)), target

for stem,(rows,leg,arm,v,join) in expected.items():
    src=((B/'generated' if stem.startswith("seed") else Path('scripts/attachment-tests'))/(stem+'.rs')).read_text()
    lines=src.splitlines(keepends=True)
    use='let _ = &'+v+';'
    both=use+' let _m = '+v+';'
    a,z=arm
    if stem=='n1_loop':
        # place the insertion after both outcomes of the loop expression
        code=''.join(lines[a-1:z])
        before,tail=code.split('=> ',1)
        body,after=tail.rsplit(',',1)
        new=before+'=> { let _out = '+body+'; '+both+' _out },'+after
        data=''.join(lines[:a-1])+new+''.join(lines[z:])
    else:
        assert lines[z-1].strip()=='}'
        data=''.join(lines[:z-1])+both+'\n'+''.join(lines[z-1:])
    print(stem,leg,rows,flush=True)
    check(data,stem+'-on-arm',both,None)
    check(''.join(lines[:join])+use+'\n'+''.join(lines[join:]),stem+'-post-join',use,"E0382")

# The closing brace of the state-machine loop has different
# states on a pass that repeats and an iteration that breaks.
if os.environ.get("LATCH"):
    stem="fsm_loop_consume_and_reinit_state"
    src=(Path(os.environ['RUNDIR'])/'dirs/task/ref/combos/programs'/(stem+'.rs')).read_text()
    lines=src.splitlines(keepends=True)
    assert lines[19].strip()==lines[20].strip()=="}"
    use="let _ = &phase;"
    check("".join(lines[:20])+use+"\n"+"".join(lines[20:]),stem+"-repeat",use,None)
    lines[8]=lines[8].replace("loop {","let out = loop {")
    lines[20]="    };\n"+use+"\n    out\n"
    check("".join(lines),stem+"-after",use,"E0382")
    expected[stem]=((20,),"",(0,20),"phase",21)

if len(sys.argv)>2:
    # Read the output of compare-paint.py, including any byte-only changes.
    actual={}
    required_guards={}
    guard_changes=set()
    if os.environ.get("GUARD_PAINT"):
        import guard61_default
        required_guards=guard61_default.cases
    for old,new,name,diffs in map(json.loads,open(B/(sys.argv[2]+'.jsonl'))):
        assert old.startswith('off-') and new.startswith('off-')
        stem=Path(name).stem
        if stem in required_guards:
            assert name==stem+".rs" and name not in guard_changes and diffs
            guard61_default.check(stem,out,B/old/(name+".z"),B/new/(name+".z"))
            guard_changes.add(name)
            continue
        rows,leg,arm,v,join=expected[stem]
        found=set()
        for panel,id,arm,rule,delta in diffs:
            if 'data-rv-state' in delta:
                assert delta['data-rv-state']==["full_privilege_uninit","full_privilege"],id
                assert arm==leg or (not arm and '/bevel' in id),id
                assert id.startswith(v+'@L'),id
                n=int(id.split('@L')[1].split('-')[0])
                found.add(n)
        assert set(rows)==found,(stem,rows,found)
        assert stem not in actual
        actual[stem]=sorted(found)
    assert guard_changes=={k+".rs" for k in required_guards}
    print("Default changes",actual,sorted(guard_changes))
    assert actual.keys()==expected.keys()
