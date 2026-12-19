"""Compile original sources and counterfactual edits. Require a diagnostic
at the inserted use when a failed read or write is the evidence."""
from pathlib import Path
import json, os, subprocess as sp
root = Path(os.environ['RUNDIR']) / 'big'
here = Path("scripts/attachment-tests")
tests = Path("rustviz-plugin/tests")
dest = root / 'rustc-evidence'
dest.mkdir(exist_ok=True)
def compile_case(source, after, stmt, expected):
    lines = source.read_text().splitlines()
    assert 0 < after < len(lines)
    edited = lines[:after] + [stmt] + lines[after:]
    name = source.stem + '-' + str(after) + '-' + str(expected)
    f = dest / (name + '.rs')
    f.write_text('\n'.join(edited) + '\n')
    p=sp.run(['rustc','--edition','2024','--crate-type','lib','--crate-name','rv','-Awarnings','-Dunreachable-code',
              '--emit=metadata','--error-format=json','-o',dest/'example.rmeta',f],capture_output=True)
    (dest/(name+'.jsonl')).write_bytes(p.stderr)
    diagnostics = [json.loads(t) for t in p.stderr.splitlines() if t.startswith(b'{')]
    errors=[((d.get('code') or {}).get('code'),d['message']) for d in diagnostics
            if d['level']=='error' and any(s['is_primary'] and s['line_start']==after+1 for s in d['spans'])]
    print(source.stem, after, lines[after-1].strip(), stmt, p.returncode, errors)
    assert (expected is None and p.returncode == 0) or (expected and p.returncode and expected in dict(errors))
for f, place, row, end in [('dead_else_987','s2',34,36),('dead_else_review_1873','b',91,93),
                           ('1595_struct_arm_parts_moved','de.a',260,262)]:
    path=next(tests.rglob(f+'.rs'))
    compile_case(path,row,'let _ = &'+place+';',None)
    compile_case(path,end,'let _ = &'+place+';','E0382')
compile_case(here/'n1_lane.rs',8,'let _ = &v; let _m = v;',None)
compile_case(here/'n3_nested.rs',5,'let _ = &o.i.y;',None)
compile_case(here/'n3_nested.rs',6,'let _ = &o.i.x;','E0382')
compile_case(here/'n7_holder.rs',4,'mm.push(\'x\');','E0596')
compile_case(root/'generated/seed97001_002133.rs',51,'let _ = &s2; let _m = s2;',None)
compile_case(root/'generated/seed97001_002133.rs',52,'let _ = &s2;','E0382')
compile_case(root/'generated/seed97001_003067.rs',36,'let _ = &s2; let _m = s2;',None)
compile_case(root/'generated/seed97001_000489.rs',39,'let _ = &mut p.a;','unreachable_code')
compile_case(root/'generated/seed97001_000489.rs',40,'let _ = &mut p.a;','E0502')
compile_case(here/'inner_join.rs',14,'let _ = &s;',None)
compile_case(here/'inner_join.rs',15,'let _ = &s;','E0382')
compile_case(here/'n2_fields.rs',3,'let _ = &o;','E0382')
compile_case(here/'n3_nested.rs',6,'let _ = &o.i.y; let _ = &o.z;',None)
case=tests/'edition2024/dead_else_review_1873.rs'
compile_case(case,125,'let _ = &partial;',None)
compile_case(case,127,'let _ = &partial;','E0382')
compile_case(case,127,'let _ = &partial.1;','E0382')
case=tests/'edition2024/assignment_review_p4.rs'
compile_case(case,55,'let _ = &pair.left;','E0382')
compile_case(case,55,'let _ = &pair.right;',None)
