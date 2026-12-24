"""Recompile changed sites with stock rustc. Enumerate the *possible*
tag/flag tuples in textual MIR, without joining the alternatives.
Unrelated choices take every normal edge. No program is run.
"""
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip,json,sys,os,re,subprocess,itertools

root=Path(sys.argv[1]).resolve()
prior=Path(sys.argv[2]).resolve()
sources=json.load(open(root/'sources.json'))

def read(base,k):
    return json.loads(gzip.decompress((base/'pages'/(k+'.json.gz')).read_bytes()))['checks']

def compile(k):
    folder=root/'variants'/k
    if not (folder/'libuser_code.rmeta').exists():
        folder.mkdir(exist_ok=True,parents=True)
        cmd = [str(Path(os.environ['TC'])/'bin/rustc'),'--crate-name=user_code','--crate-type=lib',
            '--edition=2024','--emit=metadata','-Awarnings','-Zalways-encode-mir',
            '-Zdump-mir=SimplifyCfg-pre-optimizations','-Zdump-mir-exclude-pass-number',
            '-Zdump-mir-dir=.',sources[k]]
        subprocess.run(cmd,cwd=folder,env={**os.environ,'CARGO_MANIFEST_DIR':str(folder)},check=True,timeout=90)
    return folder

def dump(folder,b):
    name=b['name'].replace('::','-')
    files=list(folder.glob("user_code."+name+".SimplifyCfg-pre-optimizations.after.mir"))
    if not files:files=list(folder.glob("user_code.*-"+name.split('-')[-1]+".SimplifyCfg-pre-optimizations.after.mir"))
    assert len(files)==1,(folder,name,files)
    text=files[0].read_text()
    blocks={int(n):[z.strip() for z in body.splitlines() if z.strip()] for n,body in
            re.findall(r'^    bb(\d+): \{\n(.*?)^    \}',text,flags=re.S|re.M)}
    graph={node['bb']:node for node in b['runtime_graph'] if not node['cleanup']}
    for bb,v in graph.items():
        lines=blocks[bb]
        edges=set(map(int,re.findall(r'\bbb(\d+)\b',lines[-1])))&blocks.keys()
        needed=set(v['targets'])&graph.keys()
        assert needed==edges,(folder,b['name'],bb,edges,needed,lines[-1])
    return blocks,graph

def decision(lines):
    m=re.search(r'switchInt\((?:move|copy) _(\d+)\) -> \[(.*)\];',lines[-1])
    if not m:return
    values={}
    for num,target in re.findall(r'(\d+|otherwise): bb(\d+)',m[2]):
        values[num]=int(target)
    local=int(m[1])
    test=None
    if len(lines)>1:
        stmt=re.fullmatch(rf'_{local} = discriminant\(_(\d+)\);',lines[-2])
        if stmt:test=int(stmt[1])
    return (local,test,values)

def verify(b,site,c,mir):
    blocks,graph=mir
    level={n for n,m in graph.items() if m['at']==site}
    flags=sorted({graph[n]['flag']['local'] for n in level if graph[n]['flag']})
    tags={}
    for n in level:
        test=graph[n]['dispatch']
        if test and not test['subject']['projection']:
            tags[test['subject']['local']]=sorted({int(x['tag'])for x in test['tags']})
    assert tags,(b['name'],site,level)
    # All legal tags on entry and after every definition. Never use
    # an initializer or a user's branch value to decide a path.
    choices=dict(tags)
    choices.update({f:[0,1] for f in flags})
    names=sorted(choices)
    variants=[choices[n]for n in names]
    tests={bb:decision(lines) for bb,lines in blocks.items()}
    instructions=defaultdict(list)
    for bb,lines in blocks.items():
        for stmt in lines:
            m=re.match(r'_(\d+) = (.*)',stmt)
            if m and int(m[1])in names:
                var=int(m[1])
                bits=re.fullmatch(r'const (false|true);',m[2])
                new=[int(bits[1]=='true')]if bits and var in flags else choices[var]
                instructions[bb].append((names.index(var),new))
            m=re.match(r'Storage(?:Live|Dead)\(_(\d+)\);',stmt)
            if m and int(m[1])in names:
                var=int(m[1])
                instructions[bb].append((names.index(var),choices[var]))
    todo=[(0,t,False) for t in itertools.product(*variants)]
    visits=set()
    outcomes=set()
    hit=set()
    state=defaultdict(set)
    while todo:
        bb,values,did=todo.pop()
        if (bb,values,did)in visits:continue
        visits.add((bb,values,did))
        if bb in level:state[bb].add(values)
        if bb in c['blocks']:did=True;hit.add(bb)
        versions={values}
        for i,options in instructions[bb]:
            versions={v[:i]+(y,)+v[i+1:] for v in versions for y in options}
        for v in versions:
            test=tests[bb]
            nxt=set(graph[bb]['targets'])&graph.keys()
            if test:
                local,subject,table=test
                key=subject if subject in tags else local if local in flags else None
                if key is not None:
                    go=table.get(str(v[names.index(key)]),table['otherwise'])
                    assert go in nxt
                    nxt={go}
            for succ in nxt:
                stay=succ in level
                if bb in level and not stay:outcomes.add(did)
                todo.append((succ,v,did if stay else False))
    if not hit:mode='Never'
    elif False in outcomes:mode='Sometimes'
    else:mode='Always'
    return dict(observed=mode,places=names,alternatives=variants,possible={n:sorted(v) for n,v in state.items()},
        exited=sorted(outcomes),seen=sorted(hit),blocks={n:blocks[n] for n in sorted(blocks) if n in level or instructions[n]
            or (tests[n]and tests[n][1]in tags)})

def one(k):
    old=read(prior,k)
    new=read(root,k)
    changes=[]
    before={w['body']:w for w in old['witnesses']}
    bodies={b['body']:b for b in new['rustc']}
    for w in new['witnesses']:
        b=bodies[w['body']]
        raw=None
        a,z=before[w['body']]['cleanup'],w['cleanup']
        assert len(a)==len(z)
        for i,(x,y) in enumerate(zip(a,z)):
            assert all(x[n]==y[n] for n in ['at','inputs','blocks','place','jump','whole'])
            if x==y:continue
            if raw is None:raw=dump(compile(k),b)
            at=w['locations'][y['at']]
            record=dict(body=b['name'],index=i,site=at,before=x,after=y)
            record.update(verify(b,at,y,raw))
            changes.append(record)
    return k,changes

if __name__=='__main__':
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS']))as pool:
        rows={k:z for k,z in pool.map(one,sorted(sources),chunksize=5) if z}
    stats=Counter((x['before']['original'],x['after']['original'],x['observed'])for z in rows.values() for x in z)
    print('Changed enum drops and independent enumeration',len(rows),stats)
    (root/'variant-proof.json.gz').write_bytes(gzip.compress(json.dumps(rows,separators=(',',':')).encode(),mtime=0))
    assert all(x['after']['original']==x['observed'] for z in rows.values() for x in z)
