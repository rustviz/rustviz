"""Check preservation of every claim, including the MIR places of both
ends of every arrow, when switching a caption to its heading.
"""
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from collections import Counter
import gzip,json,sys,os,re,subprocess

old,new=map(Path,sys.argv[1:3])


def base(s):
    return re.sub('[₀-₉]+','',s)


def names(t):
    if isinstance(t,dict):
        if t.get('place') and 'text' in t:
            t['text']=base(t['text'])
        for v in t.values():names(v)
    if isinstance(t,list):
        for v in t:names(v)


def compare(k):
    def read(path):
        q=json.load(gzip.open(path/'pages'/(k+'.json.gz')))
        marks=q['checks']['marks']
        r=Counter()
        for mid,i in marks['elements']:
            m=marks['list'][i]
            args=[m[t] for t in ['body','kind','rows','on','to']]
            for ep in args[3:]:
                if isinstance(ep,dict) and 'Column' in ep:
                    c=ep['Column']
                    c['label']=base(c['label'])
            claims=q['claims'][mid]
            names(claims)
            r[json.dumps(args+[claims],ensure_ascii=False,sort_keys=True)]+=1
        return r
    a,b=read(old),read(new)
    return k,sum(b.values()),list((a-b).elements()),list((b-a).elements())


def check_prefix(diff):
    # A raw identifier also gains its lexical prefix in the text. Keep
    # the entire subscript-only difference. Require matching local and
    # byte span for every changed name and a failing compiler control.
    proof=[]
    for k,(out,added) in diff.items():
        page=json.load(gzip.open(new/'pages'/(k+'.json.gz')))
        bodies={b['body']:b for b in page['checks']['rustc']}
        source=Path(files[k]).read_bytes()
        spans=set()
        def strip(row):
            b,kind,rows,start,end,claims=json.loads(row)
            def verify(value):
                if isinstance(value,list):
                    for x in value:verify(x)
                if isinstance(value,dict):
                    if value.get('place') and value.get('text','').startswith('r#'):
                        ident=value['text']
                        v=bodies[b]['vars'][value['place']['local']]
                        x=next(x for x in v['names'] if x['name']==ident[2:])
                        a,z=x['source']['span']
                        offset=source[a:z].index(ident.encode())
                        spans.add((a+offset,z))
                        value['text']=ident[2:]
                    for x in value.values():verify(x)
            verify(claims)
            return json.dumps([b,kind,rows,start,end,claims],ensure_ascii=False,sort_keys=True)
        assert Counter(map(strip,added))==Counter(out),(k,len(added))
        assert spans
        def accepted(src):
            p=subprocess.run([str(Path(os.environ['TC'])/'bin/rustc'),'-','--crate-type=lib',
                              '--edition=2024','--emit=metadata','-o','-'],input=src,capture_output=True)
            return p.returncode==0,p.stderr.decode().splitlines()[:2]
        assert accepted(source)[0]
        for a,z in sorted(spans):
            ok,err=accepted(source[:a]+source[a+2:])
            assert not ok and 'keyword' in err[0]
            proof.append([k,a,z,source[a:z].decode(),err])
    print('prefix changes with compiler refusals',len(proof))
    (new/'prefixes.json').write_text(json.dumps(proof,indent=2)+'\n')


if __name__=='__main__':
    files=json.load(open(new/'sources.json'))
    diff={}
    count=0
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for k,n,out,added in pool.map(compare,sorted(files),chunksize=10):
            count+=n
            if out or added:diff[k]=[out,added]
    summary=dict(programs=len(files),marks=count,different=len(diff),
                 changes=sum(len(r[0])for r in diff.values()))
    print(old.name,new.name,'allowing subscripts in name.text and column labels',summary)
    (new/'labels.json').write_text(json.dumps(summary,indent=2)+'\n')
    (new/'labels.json.gz').write_bytes(gzip.compress(json.dumps(diff).encode(),mtime=0))
    check_prefix(diff)
