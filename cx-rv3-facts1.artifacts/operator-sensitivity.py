"""Diagnostic only. Does the additional unary operator name alone affect outcomes?

Take both old and current panels, use the same reader and complete current exports.
On separate copies remove just the new operator names where CP16 had a null tag.
Require identical operations in each pair. Compare key-by-key results.
"""
from pathlib import Path
import gzip,json,os,sys,zlib
from collections import Counter

b=Path(os.environ["RUNDIR"])/'big'
old,fresh,paired,previous,latest,prefix=sys.argv[1:]
def raw(f):
    return list(map(json.loads,zlib.decompress(f.read_bytes()).splitlines()))
def named(tag):
    with gzip.open(b/(tag+'.ledger.gz')) as h:
        for row in map(json.loads,h):
            yield row['program'],row['events']
def restore():
    n=0
    for f in sorted((b/fresh).rglob('*.rs.rustc')):
        rel=f.relative_to(b/fresh)
        original=raw(b/old/rel)
        xs=raw(f)
        changed=0
        for r,s in zip(original,xs,strict=True):
            assert r["body"]==s["body"]
            for a,c in zip(r["events"],s["events"],strict=True):
                if a.get('operator')!=c.get('operator'):
                    assert a['operator'] is None and c['operator']=='PtrMetadata'
                    assert a['k']==c['k']=='Assignment' and a['op']==c['op']=='Operator'
                    c['operator']=None
                    changed+=1
        if changed:
            n+=changed
            mod=zlib.compress(b'\n'.join(json.dumps(x,separators=(',',':')).encode() for x in xs)+b'\n')
            for tag,x in [(paired,prefix+'-start'),(fresh,prefix)]:
                file=b/x/rel
                file.parent.mkdir(exist_ok=True,parents=True)
                file.write_bytes(mod)
                panel=rel.with_suffix('.z')
                (b/x/panel).symlink_to(b/tag/panel)
    assert n==120,n
    for tag,x in [(paired,prefix+'-start'),(fresh,prefix)]:
        (b/('hit-'+x)).symlink_to(b/('hit-'+tag),target_is_directory=True)
    print('Names reset to CP16 value',n)
def diffs(tag,control):
    saved=dict(named(control))
    c=Counter()
    changes={}
    for p,events in named(tag):
        if p not in saved: continue
        c['inputs']+=1
        for a,x in zip(events,saved.pop(p),strict=True):
            assert all(a[k]==x[k] for k in ('body','index','k','at','place','to','line'))
            c['keys']+=1
            if a['result']!=x['result']:
                c[(x['result'],a['result'],a['k'])]+=1
                changes[p,a['body'],a['index']]=(x['result'],a['result'])
    assert c['inputs'] and not saved
    print(tag,'when restoring PtrMetadata',dict(c))
    return changes
if not (b/prefix).exists():
    restore()
else:
    l=diffs(previous,prefix+"-start")
    r=diffs(latest,prefix)
    print("Only on starting panels",sorted(l.keys()-r.keys()))
    print("Only on current panels",sorted(r.keys()-l.keys()))
    print("On both",len(l.keys()&r.keys()),"different",sum(l[k]!=r[k] for k in l.keys()&r.keys()))
