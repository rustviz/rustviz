"""Verify the exact unavailable whole-array use and both moved ranges."""
from pathlib import Path
import os,sys,subprocess,json,tempfile,re
from nll65 import key,source,run,load

name="scope_drop_review.rs"
assert run((key(name),name))[-1] is None
txt=load(name)["large_empty"]
bare=[x.strip().split("//")[0].strip() for x in txt.splitlines() if x.startswith("        ")]
for want in ("_2 = move _1[0 of 65];","_3 = move _1[1..65];"):
    assert bare.count(want)==1,(want,bare)
for x in txt.splitlines():
    if x.startswith(('fn large_empty(', '    debug ','    bb0:')) or '_1[' in x or 'FakeRead' in x or x.strip().startswith("drop("):
        print(x[:151])
s=source(name).read_text().splitlines(True)
assert s[24].strip()=="let [head, tail @ ..] = a;" and s[25].strip()=="}"
with tempfile.TemporaryDirectory(dir=os.environ['TMPDIR']) as wd:
    src=Path(wd)/'lib.rs'
    for after,stmt,expected in [(24,"let _ = &a;",None),(25,"let _ = &a;","E0382"),(25,"let _again = a;","E0382"),
                                (25,"let _: &String = &head; let _: &[String; 64] = &tail;",None)]:
        src.write_text(''.join(s[:after]+['    '+stmt+'\n']+s[after:]))
        p=subprocess.run(["rustc","--edition=2024","--emit=mir","--crate-type=lib","-Awarnings","--error-format=json",src],
                         cwd=wd,capture_output=True,text=True)
        errors=[]
        for r in map(json.loads,p.stderr.splitlines()):
            if not r.get("code"):continue
            locs=[x["line_start"]for x in r["spans"] if x["is_primary"]]
            errors.append((r["code"]["code"],locs,r["message"]))
        print("after",after,stmt,p.returncode,errors)
        assert p.returncode==int(bool(expected))
        if expected:assert [(k,a)for k,a,_ in errors]==[(expected,[after+1])]
        else:assert errors==[]
