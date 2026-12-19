"""Require an additional ownership check on temporary marks. Captures belong
to the outer column when there is one. A compiler-generated Deref returned to
a scratch local has at least one operand we need to resolve before credit.
Saving a candidate means it cannot yet be counted as delivered.
"""
from read import *
from collections import Counter,defaultdict
from visible import subject
import gzip,re
from visible import nodes_in_panel
def own_producer(r,via,panel):
    q=via.get('receiver')
    producer=via.get('produced')
    if not q or not producer or q['id']['projection']:return False
    root,byid,hidden=panel
    n=byid[r['id']]
    if n in hidden or 'acquire' not in n.get('data-rv-event','').split():return False
    effect='Init@'+producer['producer']+'/_'+str(q['id']['local'])
    if effect not in n.get('data-rv-effect','').split():return False
    if ('b='+str(r['body'])) not in n.get('data-rv-mark','').split(';'):return False
    return any(h.get('data-rv-kind')=='header' and h.get('data-rv-var')==n.get('data-rv-var')
        and h.get('data-hash')==n.get('data-hash') for h in root.iter())
def own_drop(r,obligations,panel):
    # A named temporary, e.g. a guard inside a closure, can be
    # borrowing a captured local while still having its *own* column.
    # Match the same MIR drop in record, contract, variable and dot.
    f=r["fact"]
    if f["kind"]!="Drop" or not f["temporary"] or not obligations:return False
    root,byid,hidden=panel
    n=byid[r["id"]]
    if n in hidden or "temporary_drop" not in n.get("data-rv-event","").split():return False
    var=n.get("data-rv-var")
    if not var or not var.startswith("(temporary)@b"+str(r["body"])+"_"):return False
    if not any(h.get("data-rv-kind")=="header" and h.get("data-rv-var")==var and
        h.get("data-hash")==n.get("data-hash") for h in root.iter()):return False
    for o in obligations:
        if o["role"]!="TempDrop" or o["effect"]["slot"]["Place"]!=f["place"]["id"]:return False
        bb,i=o["effect"]["occurrence"]["at"]
        at=f"bb{bb}[{i}]"
        effect=f'TempDrop@{at}/_{f["place"]["id"]["local"]}'
        if r["witness"]!=f"Point(At({at}))" or effect not in n.get("data-rv-effect","").split():return False
        if o["stmt"]!=str(r["body"])+"#"+effect:return False
    return True
b=Path(os.environ['B']);mode=sys.argv[1]
cnt=Counter();rows=Counter();types=Counter()
with gzip.open(b/(mode+'-risks.tsv.gz'),'wt') as out:
 for file in files(mode):
    name=str(file.relative_to(b/mode))[:-2]
    d=get(file);a=d.get('audit')
    if not a:continue
    tag='combo' if name.startswith('combos/') else 'book' if name.startswith('book/') else 'rest'
    used=defaultdict(list)
    for o in a['obligations']:
        if o['proof']!=None:
            used[o['proof']].append(o)
    for r in a['records']:
        if not re.match(r'\(temporary(?:_\d+)?\)@',r['mark']):continue
        f=r['fact'];q=subject(r)
        why=None
        if not r['capture'] and 'the captured ' in str(f):
            if own_drop(r,used[r['id']],nodes_in_panel(d,'timeline')):
                cnt[tag,'own temporary verified']+=1
            else:why='capture'
        if f['kind']=='Result' and isinstance(f.get('via'),dict) and 'Deref' in f['via']:
            if own_producer(r,f['via']['Deref'],nodes_in_panel(d,'timeline')):
                cnt[tag,'own receiver verified']+=1
            else:why='implicit dereference'
        if f['kind']=='Result' and f.get('callee') in ('deref','deref_mut') and f.get('via')=='Scratch':
            why='implicit dereference'
        types[f['kind']]+=1
        if not why:continue
        cnt[tag,why]+=1
        for o in used[r['id']]:
            if o['disposition'] in ('exempt:operator','exempt:constant','exempt:not_runtime') or o.get('c1'):continue
            rows[tag,o['role']]+=1
        print(name,r['id'],why,r['mark'],r['explain'],r['evidence'][:140],sep='\t',file=out)
print(cnt);print(rows);print(types)
