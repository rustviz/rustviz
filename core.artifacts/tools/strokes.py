"""Compare a program's solid pieces to ask.py replies at the represented lines."""
import os,json,sys,collections,gzip,time
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor

source=Path(sys.argv[1])
out=Path(sys.argv[2])
known={'E0381','E0382','E0499','E0502','E0503','E0505','E0506','E0500','E0501','E0524'}
ops=['read','mut','move','assign']
def assess(item):
    report=collections.Counter()
    issues=[]
    src=item['program']
    path=out/'tables'/(src+'.json')
    if not path.is_file():return {'no-file':1},[]
    for body in json.loads(path.read_bytes())['bodies']:
        for a,b,name,k,text,reason in body['marks']:
            if k!='line':continue
            report['line']+=1
            claims=reason["sentences"] if "sentences" in reason else [s for c in reason['causes'] for s in c['text']]
            if len(claims)!=1:
                report['raw-count-wrong']+=1
                causes=reason.get('proof',{}).get('causes',[])
                gap={'State':{'Inside':{'above':a,'below':b}}}
                if not claims and len(causes)==1 and causes[0]['data']==gap and not any(
                    a<int(r)<=b for r in body['gaps']):report['expression interior']+=1
                else:report['count-wrong']+=1
            if any('when' in s for s in claims):report['condition']+=1
        for a,b,slot,name,r,n,e,states,sent,edges in body['positions']:
            c=sent['claim'] if sent else {}
            if c=='OtherPathBeside':report['other-path']+=1;continue
            k,p=next(iter(c.items()),(None,None))
            categorised=False
            for row in range(a+1,b+1):
                q=item.get('lines',{}).get(str(row))
                if not q or name not in q['vars'] or q['unreachable']:continue
                categorised=True
                report['point']+=1
                expected={}
                if k in ('MovedOut','NoValue'):expected['read']=False
                if k=='Borrowed':
                    if p['how']=='Shared':expected.update(read=True,mut=False,assign=False)
                    else:expected.update(read=False,mut=False)
                if k=='Reserved':expected['read']=True
                for op,reply in q['vars'][name].items():
                    here=[x for x in reply if x[1]=='here']
                    if reply and (not here or here[0][0] not in known):
                        report['elsewhere' if not here else 'declaration-or-other']+=1
                        continue
                    code='accepted' if not here else here[0][0]
                    def record(tag):
                        report[tag]+=1
                        issues.append((tag,src,row,name,op,code,k,body['name'],r,[a,b],p,n,e,reply))
                    if states[ops.index(op)]!=bool(not reply):record('state')
                    else:report['state-agree']+=1
                    if op in expected:
                        if expected[op]!=bool(not reply):record('word')
                        else: report['word-agree']+=1
                    elif op=='read' and here:record('unexplained-read')
            report['asked' if categorised else 'no-probe']+=1
    return report,issues

if __name__=='__main__':
    with gzip.open(source,'rt') as f:items=[json.loads(x) for x in f]
    counts=collections.Counter()
    kinds=collections.Counter()
    with ProcessPoolExecutor(max_workers=int(os.environ['STEVEDORE_THREADS'])) as pool, (out/'comparison.jsonl').open('w') as log:
        for count,issues in pool.map(assess,items,chunksize=10):
            counts.update(count)
            for issue in issues:
                kinds[' '.join([issue[0],*issue[4:7]])]+=1
                log.write(json.dumps(issue,separators=(',',':'))+'\n')
    summary={'programs':len(items),'counts':counts,'issues':kinds}
    (out/'comparison.json').write_text(json.dumps(summary,indent=2,sort_keys=True)+'\n')
    print(dict(counts))
    print(kinds.most_common(12))
