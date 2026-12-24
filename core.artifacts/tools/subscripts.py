"""Check ordering over the independent compiler declaration spans.

A closure can introduce another variable of this name between two in
the parent block, so gaps are possible. Check order within a body and
bound each suffix by the number of declarations in the entire input.
"""
from pathlib import Path
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
import json,gzip,sys,os,re
from itertools import combinations

digits=str.maketrans('₀₁₂₃₄₅₆₇₈₉','0123456789')
root=Path(sys.argv[1])
files=json.load(open(root/'sources.json'))


def one(k):
    q=json.load(gzip.open(root/'pages'/(k+'.json.gz')))['checks']
    src=Path(files[k]).read_bytes()
    declarations=defaultdict(set)
    spans={}
    for raw in q['rustc']:
        for i,v in enumerate(raw['vars']):
            if not v['user'] or v['guard_ref']:continue
            for n in v.get('names',[]):
                if n['place']['projection']:continue
                a,z=n['source']['span']
                name=n['name']
                if name.encode() not in src[a:z]:continue
                declarations[name].add((a,z))
                spans[raw['body'],i]=(a,z,name)
    groups=defaultdict(list)
    count=Counter()
    out=[]
    for m in q['marks']['list']:
        if m['kind']!='Header':continue
        c=m['on']['Column']
        p=c['places'][0]
        if p['projection'] or (c['body'],p['local']) not in spans:continue
        a,z,name=spans[c['body'],p['local']]
        match=re.fullmatch('(?:r#)?'+re.escape(name)+'([₀-₉]*)',c['label'])
        if not match:continue
        number=int(match[1].translate(digits) or 1)
        if number>len(declarations[name]):out.append(['larger than declarations',c['body'],p['local'],c['label'],sorted(declarations[name])])
        else:count['bounded']+=1
        groups[c['body'],name].append((a,z,number,p['local']))
    for key,items in groups.items():
        for x,y in combinations(sorted(items),2):
            if x[:2]==y[:2]:continue
            if x[2]>=y[2]:out.append(['order',key,x,y])
            else:count['ordered']+=1
    return k,count,out


if __name__=='__main__':
    summary=Counter()
    bad={}
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for k,c,errs in pool.map(one,sorted(files),chunksize=12):
            summary.update(c)
            if errs:bad[k]=errs
    categories=Counter(x[0]for v in bad.values()for x in v)
    print(root.name,'numbering',summary,len(bad),'files with review',categories)
    (root/'subscripts.json').write_text(json.dumps(dict(counts=summary,flags=categories,review=bad),indent=2,ensure_ascii=False)+'\n')
