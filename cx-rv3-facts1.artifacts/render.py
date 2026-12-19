import os,sys,json,zlib,tempfile,pathlib,subprocess,concurrent.futures,time
P=pathlib.Path
r=P(os.environ['RUNDIR'])
mode=sys.argv[1]
root=r/('base-root' if mode=='base' else ('dev-root' if mode.startswith('dev') else 'release-root'))
if os.getenv('PINNED'):root=P(os.environ['PINNED'])
out=r/'big'/mode
out.mkdir(parents=True,exist_ok=True)
tests=P('rustviz-plugin/tests')
files=sorted([*tests.glob('*.rs'),*tests.glob('*/*.rs')])
combos=r/'dirs/task/ref/combos/programs'
if os.getenv('COMBOS','1')=='1':
    files+=sorted(combos.glob('*.rs'))
if os.getenv("GENERATED"):
    files=sorted(P(os.environ['GENERATED']).glob("*.rs"))
def key(f):
    if os.getenv("GENERATED"):return 'generated/'+f.name
    return str(f.relative_to(tests)) if f.is_relative_to(tests) else 'combos/'+f.name
times={}
for log in [*sorted(out.parent.glob('*.run'),key=lambda p:p.stat().st_mtime)]:
    for line in log.read_text().splitlines():
        parts=line.split()
        if len(parts)==3 and parts[1]=='ok':times[parts[0]]=float(parts[2])
files.sort(key=lambda p:-times.get(key(p),0))
def render(f):
    name=key(f)
    if os.getenv("QUICK") and name=='shapes/cr_p27_big.rs':return
    if len(sys.argv)>2 and not any(p in name for p in sys.argv[2:]):return
    j=out/(name+'.z')
    j.parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory() as wd:
        d=P(wd); (d/'src').mkdir();(d/'src/lib.rs').write_bytes(f.read_bytes())
        (d/'Cargo.toml').write_text('[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n')
        (d/'rust-toolchain.toml').write_bytes(P('rust-toolchain.toml').read_bytes())
        (d/'home').mkdir(); (d/'home/bin').symlink_to(root/'bin')
        env=dict(os.environ,CARGO_HOME=str(d/'home'),CARGO_TERM_COLOR="never",PATH=str(root/'bin')+':'+os.environ['PATH'])
        if mode not in ('base','off') and not mode.startswith("off-"):env.update(RV3_TOOLTIP_V2="1",RV3_TOOLTIP_LOG=str(d/'audit.json'))
        if mode=="plain":env.pop("RV3_TOOLTIP_LOG",None)
        if os.getenv("MAP"):env.update(RV3_FACT_MAP=str(d/'map.jsonl'))
        if os.getenv("INVENTORY"):env.update(RV3_RUSTC_EVENTS=str(d/"rustc.jsonl"))
        t=time.time()
        p=subprocess.run(['cargo','rv-plugin'],cwd=wd,env=env,capture_output=True)
        if os.getenv('SAVELOG'):j.with_suffix('.stderr').write_bytes(p.stderr)
        if (d/'map.jsonl').exists():j.with_suffix('.map').write_bytes((d/'map.jsonl').read_bytes())
        if (d/"rustc.jsonl").exists():j.with_suffix(".rustc").write_bytes(zlib.compress((d/"rustc.jsonl").read_bytes(),2))
        try:
            data=json.loads(p.stdout)
            if not os.getenv("KEEP_FACTS"):data.pop("facts",None)
            assert p.returncode==0 and data['timeline_panel']
            if (d/'audit.json').is_file(): data['audit']=json.loads((d/'audit.json').read_bytes())
            j.write_bytes(zlib.compress(json.dumps(data,ensure_ascii=False).encode(),2))
            print(name,'ok',round(time.time()-t,3),flush=True)
        except Exception:
            j.write_bytes(zlib.compress(json.dumps(dict(error=p.returncode,stderr=p.stderr.decode(errors='replace'))).encode()))
            print(name,'fail',p.returncode,flush=True)
with concurrent.futures.ThreadPoolExecutor(int(os.getenv('JOBS',8))) as pool:list(pool.map(render,files))
