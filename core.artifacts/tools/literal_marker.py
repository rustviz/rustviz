"""Distinguish a probe in a literal from a statement in the same body.
Run after interior_body. Preserve all its raw results. Require a second
copy with an unresolved name, and an actual call terminator for code.
"""
import os,sys,json,re,tempfile
from pathlib import Path
from collections import Counter
sys.path.insert(0,str(Path(__file__).parent))
from try_interior import root,probe,sources

totals=Counter()
results=[]
for group,key,row,original,seen,marks in map(json.loads,(root/'interior-bodies.jsonl').read_text().splitlines()):
    if not group.startswith('same function'):continue
    lines=Path(sources[key]).read_text().rstrip('\n').split('\n')
    with tempfile.TemporaryDirectory() as work:
        ok,msgs=probe.rustc(work,probe.put(lines,row-1,'let () = __here();'),'-Zdump-mir=built',f'-Zdump-mir-dir={work}/mir')
        assert ok
        hits=[]
        for f in Path(work,'mir').glob('*.mir'):
            hits.extend(line.strip() for line in f.read_text().splitlines() if '= __here()' in line)
        name='__rv_gap_unbound'
        assert name not in '\n'.join(lines)
        ok,diags=probe.rustc(work,probe.put(lines,row-1,'let () = '+name+'();'))
        unresolved=any(probe.code(m)=='E0425' and name in m['message'] for m in diags)
        call=any(re.match(r'_\d+ = __here\(\) ->',l)for l in hits)
        if ok and hits and not call:result='characters only'
        elif unresolved and call:result='call' if group=='same function' else 'unreachable call'
        else:result='unresolved'
        totals[result]+=1
        results.append(dict(key=key,row=row,previous=group,probe_in_mir=hits,
                            unresolved_name_rejected=unresolved,result=result))
(root/'literal-marker.json').write_text(json.dumps(results,indent=2)+'\n')
print(root.name,'checks of possible same-body insertions',dict(totals))
assert not totals['call'] and not totals['unresolved']
