"""Coercion, ordinary reference, and mutable reference to a reference.

All test the variable and the pointee separately. Compile the repository
programs again. The edits make the variable assignable where necessary.
"""
from pathlib import Path
import json,subprocess,sys

folder=Path(sys.argv[1])
paths=json.load(open(folder/'sources.json'))
runs=[]
def check(key,edits,expect=None):
    src=Path(paths[key]).read_text()
    for before,after in edits:
        assert src.count(before)==1,before
        src=src.replace(before,after)
    p=subprocess.run(['rustc','-','--edition=2024','--crate-type=lib','--emit=metadata',
        '-Awarnings','--error-format=json','-o',str(folder/'coercion.rmeta')],
        input=src,text=True,capture_output=True,timeout=30)
    errors=[d for d in map(json.loads,p.stderr.splitlines()) if d['level']=='error' and d.get('code')]
    actual=[d['code']['code'] for d in errors]
    runs.append(dict(key=key,edits=edits,exit=p.returncode,errors=errors))
    print(key,edits[-1:] or 'baseline',actual)
    assert p.returncode==int(bool(expect)) and actual==([expect] if expect else []),p.stderr

a='shared_borrow_of_ref_var_925'
b='coerced_reborrow_arrow_926'
check(a,[])
check(b,[])
shared=[('let c =','let mut c ='),('let gx =','let mut gx =')]
def after(s,t):return s,s+' '+t
new='let s: &String = &gx;'
check(a,shared)
check(a,shared+[after(new,'gx = &c;')])
check(a,shared+[after(new,"c.push('!');")],'E0502')
check(a,shared+[after('println!("{}", s);',"c.push('!');")])
plain=[('let x =','let mut x =')]
check(a,plain)
check(a,plain+[after('let rr = &x;','x = &a;')],'E0506')
check(a,plain+[after('println!("{}", rr);','x = &a;')])
held='let s: &mut String = &mut gm;'
check(b,[after(held,'let mut other=String::new(); gm = &mut other;')],'E0506')
check(b,[after(held,"gm.push('!');")],'E0499')
check(b,[after("s.push('#');","gm.push('!');")])
check(b,[after('add(&mut gn);',"gn.push('!');")])
(folder/'coercion-probes.json').write_text(json.dumps(runs,indent=2)+'\n')
