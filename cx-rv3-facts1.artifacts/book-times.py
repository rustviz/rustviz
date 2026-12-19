"""Measure uncached child CPU for each Book program with the installed release.

Rotate order by program, do one render at a time and use a separate temporary
crate and CARGO_HOME each time. No audit or inventory sidecars. Both modes.
"""
import argparse,hashlib,json,math,os,resource,statistics,subprocess,sys,tempfile,time
from pathlib import Path
from collections import defaultdict

def cpu():
    r=resource.getrusage(resource.RUSAGE_CHILDREN)
    return r.ru_utime+r.ru_stime

def render(name,src,release,v2):
    bin=(R/(release+'-root')/'bin').resolve(strict=True)
    with tempfile.TemporaryDirectory() as wd:
        d=Path(wd)
        (d/'src').mkdir()
        (d/'src/lib.rs').write_bytes(src)
        (d/'Cargo.toml').write_text('[package]\nname="user-code"\nversion="0.1.0"\nedition="2024"\n[dependencies]\n')
        (d/'rust-toolchain.toml').write_bytes(Path('rust-toolchain.toml').read_bytes())
        (d/'home').mkdir()
        (d/'home/bin').symlink_to(bin)
        env=dict(os.environ,CARGO_HOME=str(d/'home'),CARGO_TERM_COLOR="never",PATH=str(bin)+':'+os.environ['PATH'])
        for key in [x for x in env if x.startswith(('RV3_','RV_RENDER_'))]:
            del env[key]
        if v2:
            env["RV3_TOOLTIP_V2"]="1"
        start=cpu()
        t=time.monotonic()
        result=subprocess.run(['cargo','rv-plugin'],cwd=wd,env=env,capture_output=True,check=True)
        seconds=cpu()-start
        wall=time.monotonic()-t
        panels=json.loads(result.stdout)
        assert ('data-tooltip-brief=' in panels['timeline_panel'])==v2
        digest=hashlib.sha256()
        for panel in ['timeline_panel','code_panel']:
            digest.update(panels[panel].encode())
        return dict(name=name,release=release,mode="V2" if v2 else "default",cpu=seconds,wall=wall,sha=digest.hexdigest())

R=Path(os.environ['RUNDIR'])
parser=argparse.ArgumentParser(description=__doc__)
parser.add_argument('out')
parser.add_argument('releases',nargs='+')
parser.add_argument('--count',type=int,default=1)
args=parser.parse_args()
jobs=[(x,mode) for x in args.releases for mode in [False,True]]
all_times=defaultdict(lambda: defaultdict(list))
files=sorted(Path("rustviz-plugin/tests/book").glob("*.rs"))
assert len(files)==127
with (R/'big'/(args.out+'.jsonl')).open('x') as f:
    for rep in range(args.count):
        for i,p in enumerate(files):
            j=(i+rep)%len(jobs)
            for tag,v2 in jobs[j:]+jobs[:j]:
                record=render(p.name,p.read_bytes(),tag,v2)
                all_times[tag,record["mode"]][p.name].append(record['cpu'])
                print(json.dumps(record),file=f,flush=True)
for k,table in all_times.items():
    data=sorted((statistics.median(xs),name) for name,xs in table.items())
    print(*k,len(data),'programs,',args.count,'trial(s), CPU seconds, nearest-rank p99')
    print('p50',*data[len(data)//2],'p99',*data[math.ceil(len(data)*.99)-1],'max',*data[-1])
