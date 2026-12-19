"""Extra challenges to the assertions in three sampled hovers.
Check the move-only capture after drop elaboration and use rustc on
insertions at the exact points where access is promised or denied.
"""
import json,sys,re,subprocess
from pathlib import Path
from tempfile import TemporaryDirectory
from nll65 import B,R,source

def rustc(text,kind='metadata'):
    with TemporaryDirectory(dir=R/'tmp') as t:
        p=Path(t)
        (p/'probe.rs').write_text(text)
        cmd=['rustc','--crate-type=lib','-Awarnings','--edition','2024','--emit='+kind,'probe.rs']
        r=subprocess.run(cmd,cwd=p,text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        return dict(source=text,command=cmd,exit=r.returncode,diagnostic=r.stderr,
                    mir=(p/'probe.mir').read_text()if kind=='mir'and r.returncode==0 else None)

def probe(row):
    s=source(row['file']).read_text()
    id=row['id']
    if id==3:
        ex=rustc(s,'mir')
        assert ex['exit']==0
        body=ex['mir'].split('fn main::{closure#0}',1)[1].split('\n}',1)[0]
        assert re.search(r'_0 = move \(_1\.0: std::string::String\);',body) and 'drop('not in body
        return dict(elaborated=ex,closure=body)
    if id==24:
        pos=7
        checks=[('let _check = &o.z;',0),('let _check = &o;',1)]
    elif id==27:
        pos=13
        checks=[('let _ = &v; v.clear(); let _check = v;',0)]
    elif id==30:
        ex=rustc(s.replace('let mut right = make();','let right = make();'))
        assert ex['exit']==1 and 'E0596' in ex['diagnostic'] and "right.push" in ex["diagnostic"]
        return dict(remove_mut=ex)
    else:return None
    result={}
    for code,expected in checks:
        lines=s.splitlines(True)
        lines.insert(pos,code+'\n')
        ex=rustc(''.join(lines))
        assert ex['exit']==expected
        if expected:assert 'E0382' in ex['diagnostic'] and code in ex['diagnostic']
        result[code]=ex
    return result
if __name__=='__main__':
    label=sys.argv[1]
    items=[json.loads(l)for l in open(B/(label+'-sample-mir.jsonl'))]
    assert len(items)==35
    for item in items:
        result=probe(item)
        if result: print(json.dumps(dict(id=item['id'],file=item['file'],probe=result),ensure_ascii=False))
