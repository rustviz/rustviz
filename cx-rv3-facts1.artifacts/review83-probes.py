"""Recompile the supplied edits with the pinned compiler. Leave spans and NLL dumps for review."""
import collections, concurrent.futures as futures, hashlib, json, os
from pathlib import Path
import subprocess, sys, tarfile

HERE = Path(__file__).resolve().parent
OUT = Path(os.environ['RUNDIR'])/'big'/sys.argv[1]
EXPECTED = {
    'E0382': 'after array_index boxfield1 capmove0 capmove1 capmove_probe3 capture_probe3 chain_after_pair chain_move guard_move iter_moved nested2_tail nested3_tail nomove_tail shadowref0 update1 writes_before',
    'OK': 'alias0 alias20 arm_type boxfield0 capin capmove2 capref0 capture1 chain0 chain_fail change0 cleared else else_assign else_x hold1 iter_late iter_ok looparm0 mutshadow_change nested0 pushed reborrow3 shadow0 shadowcap slices0 subslice0 twophase0 vec_ok writes_read',
    'E0499': 'alias1 change1 reborrow2 slices1 subslice1 twophase1',
    'E0502': 'alias21 armref0 armref1 capture0 capture_probe7 hold0 reborrow0 reborrow1 split0 split1 update0',
    'E0308': 'arm_type2 shadow1',
    'E0501': 'capout',
    'E0505': 'iter_early',
    'E0425': 'multi0 nested1',
    'E0384,E0716': 'mutshadow_rebind',
    'E0384': 'true_assign',
}
codes = {name:k for k,names in EXPECTED.items() for name in names.split()}
def trial(path):
    folder, name = path.parent.name, path.stem
    dest = OUT/(folder+'-mir')
    cmd = ['rustc','--edition=2024','--crate-type=lib','--crate-name','review_'+name,
           '--error-format=json','--emit=mir','-Zdump-mir=nll','-Zmir-include-spans=yes',
           '-Zdump-mir-exclude-pass-number','-Zdump-mir-dir='+str(dest),'--out-dir',str(dest),str(path)]
    ran = subprocess.run(cmd, capture_output=True, text=True)
    path.with_suffix('.log').write_text(ran.stderr)
    errors = [d for line in ran.stderr.splitlines() if (d:=json.loads(line))['level']=='error']
    actual = ','.join(sorted({d['code']['code'] for d in errors if d['code']})) if ran.returncode else 'OK'
    expected = codes[name] if folder=='variants' else 'OK'
    spans = ['%s@L%d.%d %s' % (d['code']['code'],s['line_start'],s['column_start'],s['text'][0]['text'].strip())
             for d in errors if d['code'] for s in d['spans'] if s['is_primary'] and s['text']]
    ok = actual == expected and ran.returncode == int(expected!='OK')
    print(str(path.relative_to(OUT)),hashlib.sha256(path.read_bytes()).hexdigest(),expected,actual,
          ' | '.join(spans),'match' if ok else 'MISMATCH',sep='\t',flush=True)
    return folder,actual,ok

OUT.mkdir(parents=True,exist_ok=True)
files = []
with tarfile.open(HERE/'review83-source.tar.gz') as tar:
    for m in tar:
        p = Path(m.name)
        if p.suffix!='.rs' or p.parent.as_posix() not in ('cases','variants'): continue
        path = OUT/p
        path.parent.mkdir(exist_ok=True)
        (OUT/(p.parent.name+'-mir')).mkdir(exist_ok=True)
        path.write_bytes(tar.extractfile(m).read())
        files.append(path)
assert len(files)==len(set(files))==160
assert {p.stem for p in files if p.parent.name=='variants'} == codes.keys() and len(codes)==72
print(subprocess.check_output(['rustc','-Vv'],text=True),flush=True)
with futures.ThreadPoolExecutor(int(os.getenv('JOBS','3'))) as pool:
    results = list(pool.map(trial,files))
print('rustc outcomes',dict(collections.Counter(results)))
assert all(ok for _,_,ok in results)
