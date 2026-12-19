"""Relate independently identified compiler occurrences to recorded wording to inspect the chosen mark."""
from read import *
import csv,ast
root=Path(os.environ["RUNDIR"])/"big"
tag,dump=sys.argv[1:3]
ws=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
for row in csv.reader(open(root/dump),delimiter='\t'):
    name,body,n,line,l,r,label,kind,k,point,size,via,source,why,limit,mac,ty,ty2=row
    if via not in ('Shared','Mut') or size!='1':continue
    place=ast.literal_eval(source)[0]
    path=next(root/g/(name+'.z')for g in [tag,'generated-'+tag,'examples-'+tag]if (root/g/(name+'.z')).exists())
    d=get(path)
    b=next(z for z in map(json.loads,zlib.decompress(path.with_suffix('.rustc').read_bytes()).splitlines())if z['body']==int(body))
    m=b['events'][int(n)];q=b['sites'][point]
    marks=[x for x in d['audit']['records']if x["body"]==int(body)and x["witness"]==f'Point(At({point}))'and x['fact']['kind']=='Store']
    F='|'.join(str(x['fact'].get("origin")) for x in marks)
    ref=next(x for x in b['events']if x.get('k')=='Borrow' and x['at']==b['events'][place[2]]['at'])
    word='|'.join(x['explain'] for x in marks)
    spans=place[-1]
    rng=ast.literal_eval(limit)
    end=[e for e in rng if b["sites"][e[2]]["line"]==int(line)]
    desc='local'if not place[1].startswith('_')and '['not in place[1]else 'proj'if '['in place[1]else'tmp'
    ws.writerow([name,body,n,line,l,r,label,'sh'if kind=='Shared'else'mu',via,desc,place[1],spans,why,len(end),len(marks),F,word,point,str(q.get("span")),str(rng)])
