"""Replay the exact binding denominator. Account for both directions of
coverage changes and retain every unmatched question for investigation."""
from pathlib import Path
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
import json,gzip,os,sys
old,new,markers,questions=map(Path,sys.argv[1:5])

def classify(item):
    prog=item['program']
    evidence=markers/'states'/(prog+'.json')
    keys={}
    sites=defaultdict(set)
    if evidence.exists():
        for fn,row,name,ident in json.loads(evidence.with_suffix('.lookup').read_bytes()):
            keys[fn,row,name]=ident
        for row,fn,*_ in json.loads(evidence.read_bytes()):
            sites[row].add(fn)
    rows={int(k):v for k,v in item.get('lines',{}).items()}
    def one(folder):
        page=folder/'tables'/(prog+'.json')
        entries=defaultdict(set)
        columns=defaultdict(list)
        for body in json.loads(page.read_bytes())['bodies']:
            fn=body['name']
            for a,b,s,name,decl,n,e,_,word,_ in body['positions']:
                mine=body['bindings'].get(str(s))
                columns[fn,name].append((a,b,mine))
                for row in range(a+1,b+1):
                    asked=rows.get(row)
                    if not asked or name not in asked['vars']:continue
                    match=fn in sites[row] and mine is not None and mine==keys.get((fn,row,name.split('.')[0]))
                    if word and word['claim']=='OtherPathBeside':
                        entries[row,name].add('waiting' if match else 'other wait')
                    else:entries[row,name].add('matched' if match else 'other binding')
        def answer(r,v):
            if rows[r]['unreachable']:return 'unreachable','unreachable'
            here=entries[r,v]
            if 'matched' in here:return 'matched','matched'
            if 'other binding' in here:return 'other binding','other binding'
            if 'waiting' in here:return 'no solid line','waiting'
            base=v.split('.')[0]
            got=[(f,keys[f,r,base]) for f in sites[r] if (f,r,base) in keys]
            why='no binding in marker'
            for f,ident in got:
                ranges=[(a,b) for a,b,mine in columns[f,v] if mine==ident]
                if not ranges:
                    if base!=v and any(mine==ident for a,b,mine in columns[f,base]):why='only whole has pieces'
                    else:why='no piece for this name'
                    continue
                if all(b<r for a,b in ranges):why='after last piece'
                elif all(a>=r for a,b in ranges):why='before first piece'
                else:why='between active pieces'
                break
            return 'no solid line',why
        return {(r,v):answer(r,v) for r,i in rows.items() for v in i['vars']}
    before=one(old)
    after=one(new)
    total=Counter()
    keep=[]
    for (r,v),(to,why) in after.items():
        prior,pwhy=before[r,v]
        total['before '+prior]+=1
        total['after '+to]+=1
        total['transition '+prior+' -> '+to]+=1
        if to=='no solid line':total['cause '+why]+=1
        if prior=='matched' and to!='matched':total['lost '+why]+=1
        if to=='matched' and prior!='matched':total['gained '+pwhy]+=1
        if prior!=to or to=='no solid line':
            keep.append([prog,r,v,prior,pwhy,to,why])
    return total,keep

if __name__=='__main__':
    counts=Counter();files=Counter()
    with gzip.open(questions,'rt') as data, (new/'solid-coverage.jsonl').open('w') as f,ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for cs,keep in pool.map(classify,map(json.loads,data),chunksize=8):
            counts.update(cs)
            files.update(cs.keys())
            for x in keep:print(json.dumps(x,ensure_ascii=False),file=f)
    for label,folder in [('before ',old),('after ',new)]:
        saved=json.loads((folder/'exact.json').read_bytes())
        for item in ('no solid line','other binding','unreachable','matched'):
            assert [counts[label+item],files[label+item]]==saved['q '+item],(item,counts,saved)
    stats={k:[v,files[k]] for k,v in sorted(counts.items())}
    (new/'solid-coverage.json').write_text(json.dumps(stats,indent=2)+'\n')
    for group in ('transition','lost','gained','cause'):
        print(old.name,'to',new.name,group,'cases/programs',', '.join(f'{k[len(group)+1:]} {n}/{p}' for k,(n,p) in stats.items() if k.startswith(group+' ')))
