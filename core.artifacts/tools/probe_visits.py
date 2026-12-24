"""Independent use-site evidence for the separate exits and possible events.

Run with the directory containing sources.json. Each request starts
from an original test. Rustc produces metadata only.
"""
import json, subprocess, sys
from pathlib import Path

root=Path(sys.argv[1])
files=json.load(open(root/'sources.json'))
observed=[]

def check(name, before=None, code='', error=None, change=None):
    text=Path(files[name]).read_text()
    if change:
        old,new=change
        assert text.count(old)==1
        text=text.replace(old,new)
    rows=text.splitlines()
    if before is not None:rows.insert(before-1,code)
    p=subprocess.run(['rustc','-','--crate-type=lib','--edition=2024','--emit=metadata',
                      '--color=never','--error-format=json','-Awarnings','-o',str(root/'visits.rmeta')],
                     input='\n'.join(rows)+'\n',text=True,capture_output=True,timeout=60)
    ds=[x for x in map(json.loads,p.stderr.splitlines()) if x.get('level')=='error' and x.get('code')]
    got=[(x['code']['code'],s['line_start']) for x in ds for s in x['spans'] if s['is_primary']]
    observed.append(dict(name=name,before=before,edit=change,code=code,expected=error,errors=ds))
    print(name,before,code,got,flush=True)
    assert p.returncode==int(bool(error)) and got==([(error,before)] if error else []),p.stderr[:600]

a='p4_loop_review'
b='aggregate_hold_end_1941'
c='arm_binding_value_1327'
d='inline__skipped_moves_return_leaves_above_both_moves'
e='known_bugs__1677_drop_holder_rhs'
f='edition2024__box_write_in_condition_1391'
for k in (a,b,c,d,e,f):check(k)
for n in (107,109,113,116,119):
    check(a,n,'let _ = &text;','E0502' if n in (113,116) else None)
g=('fn repeated_guard(value:', 'fn repeated_guard(mut value:')
for n in (151,153,160):
    check(b,n,'value.0 = false;','E0510' if n==153 else None,g)
for n in (15,17,18,19):
    check(c,n,'s2.clear();','E0502' if n in (17,18) else None,('let s2 =','let mut s2 ='))
for name in ('x','y'):
    for n in (3,4,6):
        check(d,n,f'let _ = &{name};','E0382' if n==6 else None)
check(d,6,'let _ = &v;')
for n in (57,61):
    check(e,n,'new.clear();','E0502' if n==61 else None,('fn loop_rhs(c: bool) {\n    let old = String::new();\n    let new =',
        'fn loop_rhs(c: bool) {\n    let old = String::new();\n    let mut new ='))
for n in (16,20):
    check(f,n,'let _ = &*b;')
(root/'visit-probes.json').write_text(json.dumps(observed,indent=2,ensure_ascii=False)+'\n')
