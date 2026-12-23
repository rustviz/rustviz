import json,os,subprocess,sys,re
from pathlib import Path
root=Path.cwd(); tool=re.search(r'channel\s*=\s*"([^"]+)"',(root/"rust-toolchain.toml").read_text())[1]
def page(prog):
    d=Path("/tmp/w9/cl")/prog.replace("/","_"); (d/"src").mkdir(parents=True,exist_ok=True)
    (d/"Cargo.toml").write_text('[package]\nname = "p"\nversion = "0.1.0"\nedition = "2021"\n[workspace]\n'); (d/"src/main.rs").write_text((root/"rustviz-plugin/tests"/(prog+".rs")).read_text())
    r=subprocess.run(["cargo","rv-plugin"],cwd=d,env={**os.environ,"RUSTUP_TOOLCHAIN":tool,"RV_CLAIMS":"1"},capture_output=True,text=True)
    return json.loads(r.stdout[r.stdout.find("{"):])
def claims(x,out):
    if isinstance(x,dict):
        if isinstance(x.get("claims"),dict): out.update(x["claims"])
        for v in x.values(): claims(v,out)
    elif isinstance(x,list):
        for v in x: claims(v,out)
    return out
for a in sys.argv[1:]:
    prog,want=a.split("=")
    c=claims(page(prog),{})
    for m in sorted(c):
        if re.search(want,m): print(prog,m,json.dumps(c[m],sort_keys=True,separators=(",",":"),ensure_ascii=False)[:700])
