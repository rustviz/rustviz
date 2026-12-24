"""Check every unnamed place on the finished page against its lifetime.

Count columns and names separately. Use the MIR number, including for a
projection of an unnamed value. Labels such as 'the value inside Some'
would slip through a check for the word 'temporary'.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,os,sys

root=Path(sys.argv[1])

def names(value):
    if isinstance(value,list):
        for x in value:yield from names(x)
    elif isinstance(value,dict):
        if 'text' in value and value.get('place'):
            yield value
        for x in value.values():yield from names(x)

def one(key):
    data=json.loads(gzip.decompress((root/'pages'/(key+'.json.gz')).read_bytes()))
    checks=data['checks']
    marks=checks['marks']
    compiler={b['body']:b for b in checks['rustc']}
    tables={b['body']:b for b in checks['witnesses']}
    tally=Counter()
    samples={}
    bad=[]
    columns=defaultdict(set)
    used=defaultdict(set)
    matches=defaultdict(set)
    def note(tag,*ev):
        tally[tag]+=1
        record=[tag,key,*ev]
        samples.setdefault(tag,record)
        if tag.startswith('error '):bad.append(record)
    for mid,i in marks['elements']:
        mark=marks['list'][i]
        b=mark['body']
        for x in [mark.get('on'),mark.get('to')]:
            if not isinstance(x,dict) or 'Column' not in x:continue
            c=x['Column']
            for q in c['places']:
                sb=c['body']
                local=str(q['local'])
                if local in tables[sb]['temporaries']:
                    columns[sb,local].add(c['hash'])
        # A shared dot can have parts from different bodies. Its typed
        # reasons identify the body of each name independently.
        parts=mark['reason']['parts']
        for name in names(data['claims'].get(mid,[])):
            local=str(name['place']['local'])
            owners={b} if len(parts)<=1 else {u for u,r in parts if any(n==name for n in names(r))}
            if not owners:owners={b}
            for sb in owners:
                if local not in tables.get(sb,{}).get('temporaries',{}):continue
                used[sb,local].add(mid)
                if 'the temporary on L' in name['text']:note('old spelling',mid,name)
    for b,table in tables.items():
        raw=compiler[b]
        locs=table['locations']
        for s,meta in table['temporaries'].items():
            v=raw['vars'][int(s)]
            shown=columns[b,s]
            ids=used[b,s]
            if not shown and not ids:
                if s in table['lifetimes']:note('lifetime hidden',b,s,meta,table['lifetimes'][s][0],v['ty'])
                continue
            desc=[b,s,meta,v['ty'],sorted(ids)[:2],sorted(shown)]
            if shown:note('visible place',*desc)
            if ids:note('named place',*desc)
            if s not in table['lifetimes']:
                if shown:note('error column without lifetime',*desc)
                if ids:note('error name without lifetime',*desc)
                continue
            cause,proof=table['lifetimes'][s]
            matches[b,meta[1],v['ty']].add(s)
            if 'Drop' in cause:
                needs,drop=proof
                blocks=drop['blocks']
                if not (needs and drop['frequency']!='Never' and blocks and v.get('needs_drop')):
                    note('error drop',*desc,proof)
                else:
                    found=[x for x in raw['runtime'] if not x['cleanup'] and x['runtime'][0] in blocks and
                           x.get('place',{}).get('local')==int(s)]
                    note('drop matched twice' if found else 'drop blocks only',*desc,proof)
            else:
                at,live,by,chain=proof
                loan=cause['Keeper']['loan']
                if (not at or not any(f['id']==loan for f in live) or by!=[int(s)] or
                    chain['loan']!=loan or not chain['via'] or
                    str(raw['loans'][loan]['place']['local']) in table['temporaries']):
                    note('error keeper',*desc,proof)
                else:note('sole keeper at boundary',*desc,cause)
    for k,s in matches.items():
        if len(s)>1:note('same type and row',*k,sorted(s))
    return tally,samples,bad

if __name__=='__main__':
    keys=sorted(json.loads((root/'sources.json').read_bytes()))
    tally=Counter();programs=Counter();examples={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool,(root/'visible-temps.jsonl').open('w') as out:
        for count,samples,bad in pool.map(one,keys,chunksize=5):
            tally.update(count)
            programs.update(count.keys())
            for k,v in samples.items():examples.setdefault(k,v)
            for v in bad:print(json.dumps(v,ensure_ascii=False,separators=(',',':')),file=out)
    cases={k:[n,programs[k]] for k,n in sorted(tally.items())}
    (root/'visible-temps.json').write_text(json.dumps(dict(cases=cases,examples=examples),ensure_ascii=False,indent=2)+'\n')
    print(root.name,'unnamed places',len(keys),'files,',sum(k.startswith('error ') for k in cases),'error groups. Cases/programs',', '.join(f'{k} {n}/{p}' for k,(n,p) in cases.items()))
