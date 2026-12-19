"""Record every loss by program and original event key. Compare as multisets."""
from read import *
from collections import Counter,defaultdict
import gzip
b=Path(os.environ["B"])
old,cur=sys.argv[1:3]
strict=bool(os.getenv('WITHHOLD'))
withheld={}
if strict:
    for suffix in ('risks','visibility','loose','icons'):
        with gzip.open(b/f'{cur}-{suffix}.tsv.gz','rt') as fp:
            for l in fp:
                program,i,reason,*_=l.split('\t')
                withheld[program,int(i)]='review '+reason
def table(d,name,previous):
    seen=Counter()
    rows={}
    a=d.get('audit',{})
    for o in a.get('obligations',[]):
        key=(o['role'],o['stmt'])
        seen[key]+=1
        r=a['records'][o['proof']] if o['proof']!=None else {}
        if strict and r:
            if '#extra-' in r['mark'] or ':fn:result' in r['mark']:
                r={}
            elif not previous and (name,r['id']) in withheld:
                if not o.get('c1') and o['disposition'] not in ('exempt:constant','exempt:not_runtime','exempt:operator'):
                    o['disposition']=withheld[name,r['id']]
                r={}
        rows[(*key,seen[key])]=(r,o['disposition'])
    return rows
c=Counter()
kind='strict-lost' if strict else 'lost'
with gzip.open(b/f'{old}-{cur}-{kind}.tsv.gz','wt') as out:
 print('program','role','stmt','occurrence','old_mark','old_explain','old_disposition','new_disposition',sep='\t',file=out)
 for f in files(old):
    path=f.relative_to(b/old)
    a=table(get(f),str(path)[:-2],True)
    now=b/cur/path
    if not now.is_file():raise SystemExit('missing '+str(path))
    z=table(get(now),str(path)[:-2],False)
    for k,(r,disp) in a.items():
        if not r:continue
        new,rule=z.get(k,({},'gone'))
        if new:continue
        c[k[0],rule]+=1
        print(str(path)[:-2],*k,r['mark'],r['explain'],disp,rule,sep='\t',file=out)
print(c)
