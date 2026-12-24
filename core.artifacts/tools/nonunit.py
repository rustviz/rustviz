"""After each non-unit tail, add a statement to that block alone.

Same arguments as operations.py. A rejected copy and a copy with a
changed block result are separate negative controls. No original facts
are read from either copy.
"""
import os,sys,json,gzip
from concurrent.futures import ThreadPoolExecutor
from collections import Counter
from pathlib import Path

sys.path.insert(0,str(Path(__file__).resolve().parent))
import operations as op

def questions():
    for k in op.keys:
        data=json.loads(gzip.decompress((op.out/'original'/(k+'.json.gz')).read_bytes()))
        tails={(a,b):(x,y,kind) for items in data['positions'].values() for side,(a,b,x,y,kind) in items if side=='before'}
        types={tuple(block):(unit,never) for b in data['base']for block,_,unit,never in b['results']}
        for (a,b),(x,y,kind) in tails.items():
            if kind not in ('expression','block expr','macro'):continue
            unit,never=types[a,b]
            if not unit:yield k,a,b,x,y,never

def one(question):
    k,a,b,x,y,never=question
    source=Path(op.files[k]).read_text(encoding='utf-8-sig').encode()
    code=b';let _ = 19065u32;'
    copy,_=op.mark(source,[y],code)
    try:
        r=op.compiler('typed',copy,'--error-format=json')
        if r.returncode:
            errors=[]
            for row in r.stderr.splitlines():
                if not row.startswith(b'{'):continue
                d=json.loads(row)
                if d.get('level')!='error' or not d.get('spans'):continue
                errors.append([d.get('code') and d['code'].get('code'),d['message'][:140]])
            if errors and r.returncode==1:return question,'rejected',errors
            return question,'compile failure',r.stderr.decode(errors='replace')[:192]
        record=json.loads(r.stdout)
        hits=[(no_expr,unit,diverges) for block,no_expr,unit,diverges in record['blocks'] if block==[a,b+len(code)]]
        marker=[span for span in record['points'] if y<span[0]<span[1]<=y+len(code)]
        if hits and all(no_expr and unit for no_expr,unit,_ in hits):return question,'now unit',[hits,marker]
        if hits and all(no_expr and diverges for no_expr,_,diverges in hits) and not marker:
            return question,'no successor',[hits,marker]
        return question,'unresolved',[hits,marker]
    except Exception as e:
        return question,'error',str(e)[:126]

def main():
    total=Counter()
    files={}
    examples={}
    with (op.out/'nonunit.jsonl').open('w') as f,ThreadPoolExecutor(int(os.environ['STEVEDORE_THREADS']))as pool:
        for q,result,details in pool.map(one,questions()):
            key=('never' if q[-1] else 'value')+' '+result
            total[key]+=1
            files.setdefault(key,set()).add(q[0])
            examples.setdefault(key,[q,details])
            print(json.dumps([q,result,details]),file=f)
    summary={key:(n,len(files[key]))for key,n in total.items()}
    (op.out/'nonunit.json').write_text(json.dumps(dict(cases=summary,examples=examples),indent=2)+'\n')
    print('Non-unit final expressions checked separately in copies, cases/programs',summary)
    assert sum(total.values())>0 and all(k.endswith((' rejected',' now unit',' no successor'))for k in total)

if __name__=='__main__':main()
