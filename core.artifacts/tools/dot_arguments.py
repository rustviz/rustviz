"""Compare the pieces on call-related dots against the raw input sites.

Keep numbers for broad highlights, for multiple sites sharing a call,
and for a piece spanning another action. The broad count includes an
intentionally highlighted simple call. The last two warrant inspection.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import gzip,json,os,sys
from pathlib import Path


def inside(a,b):
    return a and b and b[0]<=a[0]<a[1]<=b[1]


def one(f):
    k=f.name[:-8]
    p=json.load(gzip.open(f))
    c=p['checks']
    marks=c['marks']
    raw={t['body']:t for t in c['rustc']}
    loc={w['body']:w['locations'] for w in c['witnesses']}
    counts=Counter()
    cases=[]
    for mid,i in marks['elements']:
        m=marks['list'][i]
        if m['kind']!='Dot':
            continue
        for b,part in m['reason']['parts']:
            candidates=[]
            for j,r in enumerate(part['causes']):
                w=r['data'].get('Event',{}).get('what',{}).get('Transfer',{})
                if not isinstance(w,dict) or not ('Give' in w or 'Lend' in w):
                    continue
                val=w.get('Give',w.get('Lend'))
                to=val['to']['at']
                if not isinstance(to,dict) or 'Call' not in to:
                    continue
                duration=val.get('duration')
                method=val.get('method') or (duration if isinstance(duration,str) else duration['Borrow']['then'])
                tag=method if isinstance(method,str) else next(iter(method))
                block,idx=loc[b][r['at']]
                site=raw[b]['sites'].get(f'bb{block}[{idx}]',{})
                piece=r.get('piece')
                actual=site.get('span')
                sign=r.get('sign',{}).get('token')
                candidates.append(dict(index=j,at=r['at'],call=to['Call'],piece=piece,span=actual,
                                       callsite=site.get('callsite'),token=sign,method=tag))
            for q in candidates:
                tag=q['method']
                counts['inputs']+=1
                counts[tag]+=1
                piece,actual=q['piece'],q['span']
                if piece==actual:
                    counts['exact']+=1
                    continue
                if not inside(actual,piece):
                    counts['other']+=1
                    continue
                counts['broader']+=1
                counts[tag+' broader']+=1
                if inside(q['token'],actual):
                    counts['includes sign']+=1
                    continue
                for label,test in (
                    ('same call',lambda u:u['call']==q['call'] and u['piece']==piece),
                    ('other covered input',lambda u:u['call']!=q['call']),
                ):
                    affected=[u for u in candidates if u['at']!=q['at'] and u['span']!=actual
                              and inside(u['span'],piece) and not inside(u['span'],actual) and test(u)]
                    if affected:
                        counts[label]+=1
                        counts[tag+' '+label]+=1
                        cases.append(dict(key=k,mid=mid,body=b,kind=label,subject=q,others=affected))
    return counts,cases


def run(d):
    totals=Counter()
    inputs=Counter()
    findings=[]
    files=sorted((d/'pages').glob('*.json.gz'))
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for counts,cases in pool.map(one,files,chunksize=12):
            totals.update(counts)
            inputs.update(counts.keys())
            findings.extend(cases)
    stats={'files':len(files),'counts':totals,'pages':inputs,
           'marks':len({(x['key'],x['mid']) for x in findings})}
    (d/'dot-operands.json').write_text(json.dumps(stats,indent=1,sort_keys=True)+'\n')
    with gzip.GzipFile(d/'dot-operands.json.gz','wb',mtime=0) as out:
        out.write(json.dumps(findings,separators=(',',':')).encode())
    print(d.name,totals,'marks',stats['marks'],flush=True)


if __name__=='__main__':
    for arg in sys.argv[1:]:
        run(Path(arg))
