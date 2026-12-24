"""Make three incorrect versions of the returned table.

Use the same raw marker comparison as operations.py. For the two positions
whose statements are legal, also test the effect of a real use there.
"""
import json,copy,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
import operations as op

src=(Path(__file__).resolve().parents[1]/'written/changes.rs').read_bytes()
position=op.census(op.compile_copy('syntax',src))
marked,adds=op.mark(src,position)
base=next(b for b in op.compile_copy('table',src) if b['name']=='split')
new=next(b for b in op.compile_copy('marked',marked) if b['name']=='split')
observed,error=op.align(base,new,op.mapping(adds))
assert error is None
position={at:ops for at,ops in position.items() if any(info[0]>=src.index(b'pub fn split') for side,info in ops)}
assert set(position)==set(observed)

def record(b):
    mismatches=[]
    def check(name,detail=None):
        if name not in ('agrees','edges agree'):mismatches.append([name,detail])
    op.compare(position,{i:[['split',v]]for i,v in observed.items()},[b],check)
    return mismatches

def check_use(at,use):
    text=src[:at]+use+src[at:]
    result=op.compiler('marked',text,'--error-format=json')
    if not result.returncode:return 'accepted'
    assert result.returncode==1
    for row in result.stderr.splitlines():
        if not row.startswith(b'{'):continue
        d=json.loads(row)
        if d['level']=='error' and d['code'] and d['spans']:
            return d['code']['code']
    raise AssertionError(result.stderr[:210])

assert not record(base)
def index(at):
    [i]=[n for n,(_,_,right,_)in enumerate(base['cuts']) if right and right[0]==at]
    return i
def entry(at):
    (n,)=base['cuts'][index(at)][3]
    return n

def test(why,at,newpoint,controls):
    b=copy.deepcopy(base)
    original=entry(at)
    assert newpoint!=original
    b['cuts'][index(at)][3]=[newpoint]
    b['ops']['incoming'][index(at)]=[[i,newpoint] for i,p in enumerate(b['points']) if newpoint in p[3]]
    mismatches=record(b)
    assert len(mismatches)==2 and {m[0]for m in mismatches}=={'wrong point','wrong incoming edges'}
    assert next(m[1][0]for m in mismatches if m[0]=='wrong point')==at
    return dict(change=why,byte=at,original=original,wrong=newpoint,rustc=controls,detected=mismatches)

cases=[]
free=src.index(b'let _free')
busy=src.index(b'let _busy')
answers=[check_use(at,b'let _ = &mut s; ') for at in (free,busy)]
assert answers==['accepted','E0502']
cases.append(test('Give the exit with no later use of r the use from its sibling',free,entry(busy),answers))
pair=src.index(b'let pair')
stmt=next(s for s in base['ops']['statements'] if s[0][0]==pair)
inside=next(i for i in stmt[3] if base['points'][i][1]=='Call')
assert all(inside not in qs for qs in observed.values())
cases.append(test('Put the gap at an operand inside the tuple assignment',pair,inside,['no inserted marker there']))
before,after=src.index(b'let moved'),src.index(b'drop(moved)')
answers=[check_use(at,b'let _ = s.len(); ')for at in (before,after)]
assert answers==['accepted','E0382']
cases.append(test('Use the incoming state after the move',after,entry(before),answers))
(op.out/'planted.json').write_text(json.dumps(cases,indent=2)+'\n')
print('Unmodified table clean, detected',len(cases),'of 3 planted errors')
