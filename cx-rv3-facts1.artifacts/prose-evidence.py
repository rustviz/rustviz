"""Raw rustc evidence for changes to return, Box and reborrow wording."""
import subprocess as sp,json,os
from pathlib import Path
dest=Path(os.environ['RUNDIR'])/'big/prose'
dest.mkdir(exist_ok=True)
for stem,slot,probe in (
    ('aggregate_operand_loans_1657','std::hint::black_box(raw_pair);','*through = 44;'),
    ('rv3_part_loan_titles','println!("{x}");','s.v.unwrap().clear();'),
    ('vfix14c_nc14_expr_tree_eval','',''),('struct_update_return','','')):
    p=Path('rustviz-plugin/tests')/(stem+'.rs')
    src=p.read_text()
    mir=dest/(stem+'.mir')
    sp.run(['rustc','--edition=2024','-Awarnings','--emit=mir',p,'-o',mir],check=True)
    print(mir.name)
    if not slot:continue
    i=src.index(slot,src.index('fn deref_payload()') if stem.startswith('rv3')else 0)
    body=src[:i]+probe+'\n'+src[i:]
    q=dest/p.name
    q.write_text(body)
    c=sp.run(['rustc','--edition=2024','-Awarnings','--emit=metadata','--error-format=json',q,'-o',dest/'m.rmeta'],capture_output=True)
    q.with_suffix('.jsonl').write_bytes(c.stderr)
    errors=[(x['code']['code'],x['message']) for l in c.stderr.splitlines()if (x:=json.loads(l)).get('code') and
       x['level']=='error' and any(p['is_primary'] and probe in body.splitlines()[p['line_start']-1]for p in x['spans'])]
    print(probe,errors)
    assert c.returncode and errors
