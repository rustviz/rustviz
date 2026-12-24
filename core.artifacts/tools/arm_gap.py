"""Check the test's two neighboring positions and the empty arm itself."""
from pathlib import Path
import os,subprocess
src=Path('rustviz-plugin/tests/known_bugs/1595_struct_arm_parts_moved.rs').read_text()
out=Path(os.environ['RUNDIR'])/'match-or'
out.mkdir(exist_ok=True)
mark='let _ = &m;'
examples=[('unchanged',src),
          ('in_arm',src.replace('        _ => {}\n    }\n}\n\nfn if_let',f'        _ => {{ {mark} }}\n    }}\n}}\n\nfn if_let')),
          ('before_62',''.join(src.splitlines(True)[:61])+mark+'\n'+''.join(src.splitlines(True)[61:])),
          ('before_63',''.join(src.splitlines(True)[:62])+mark+'\n'+''.join(src.splitlines(True)[62:]))]
assert len(set(v for _,v in examples))==4
for key,example in examples:
    path=out/(key+'.rs')
    path.write_text(example)
    p=subprocess.run(['rustc','--edition=2024','-Awarnings','--crate-type=lib','--emit=metadata',
        '--error-format=short','--out-dir',out,path],stdout=subprocess.PIPE,stderr=subprocess.PIPE,text=True)
    print((' '.join([key,'accepted' if not p.returncode else 'rejected',p.stderr.replace(str(out)+'/','').strip()])).rstrip())
    if key in ('unchanged','in_arm'):assert p.returncode==0
    elif key=='before_62':assert p.returncode and 'expected' in p.stderr
    else:assert p.returncode and 'E0382' in p.stderr
