"""Single-use tests of the loan ends, the other arm and the last use."""
from pathlib import Path
import os,subprocess,sys,json

root=Path(sys.argv[1])
sources=json.load(open(root/"sources.json"))
cases=[]
def test(key,n,line,code):
    src=Path(sources[key]).read_text().splitlines()
    was=src[n-1]
    src[n-1]=line.replace("$",was)
    p=subprocess.run(["rustc","-","--edition=2024","--crate-type=lib","--emit=metadata",
        "-Awarnings","--error-format=json","-o",str(root/"one.rmeta")],
        input="\n".join(src)+"\n",text=True,capture_output=True,timeout=60)
    errors=[d for d in map(json.loads,p.stderr.splitlines()) if d.get("code") and d["level"]=="error"]
    cases.append(dict(program=key,row=n,was=was,now=src[n-1],status=p.returncode,details=errors))
    actual=[e["code"]["code"] for e in errors]
    print(key,n,src[n-1].strip(),actual)
    assert p.returncode==int(bool(code)) and actual==([code] if code else []),p.stderr

s="ref_reassigned_other_ref_dead_1439"
v="known_bugs__1694_nested_overlapping_loans"
a="arm_binding_value_1327"
b="branch_mut_lend_move_1132"
for k in [s,v,a,b]:test(k,1,"$",None)
test(s,67,"$ drop(s5);","E0505")
test(s,69,"$ drop(s5);","E0505")
test(s,71,"$ drop(s5);",None)
test(v,25,"$ else { drop(v17); }","E0505")
test(v,26,"$ drop(v17);",None)
test(a,17,"let r2 = if let Some(x2) = o2 { drop(s2); x2 } else { d2 };","E0505")
test(a,17,"let r2 = if let Some(x2) = o2 { x2 } else { drop(s2); d2 };","E0505")
test(a,18,"$ drop(s2);",None)
test(b,20,"        0 => { r = &mut t; other.push('!'); },",None)
test(b,21,"        1 => { drop(t); other.push('!'); },","E0499")
test(b,24,"other.push('!'); $","E0499")
test(b,24,"$ other.push('!');",None)
(root/"continued.json").write_text(json.dumps(cases,indent=2,ensure_ascii=False)+"\n")
