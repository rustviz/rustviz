"""Diff *every* visible program, and retain the same pointer observations
only with byte-identical SVGs in both panels and unchanged viewer hashes.
Check the only intended compiler observation difference separately."""
from read import *
import csv,hashlib,shutil,re
from concurrent.futures import ProcessPoolExecutor
import multiprocessing
base=Path(os.environ["RUNDIR"])/"big"
old,new=sys.argv[1:3]
sha=lambda v:hashlib.sha256(v).hexdigest()
js=sha(Path("rustviz-lib/src/helpers.js").read_bytes())
def one(rel):
    a,b=(base/k/rel for k in (old,new))
    l,r=get(a),get(b)
    family=rel.parts[0] if rel.parts[0]in {'book','combos'}else "corpus"
    for k in ('code_panel','timeline_panel'):
        assert l[k]==r[k],(rel,k)
    audit_delta=l['audit']!=r['audit']
    if audit_delta:
        def canonical(d):
            return re.sub(r'(~ user_code)\[[0-9a-f]{4}\]',r'\1[]',json.dumps(d['audit'],sort_keys=True))
        assert canonical(l)==canonical(r),(rel,'audit')
    timeline=sha(r['timeline_panel'].encode())
    src=base/("hit-"+old)/rel
    target=base/("hit-"+new)/rel
    hit=get(src)
    assert hit['hash']==timeline and js==hit['helperHash']
    target.parent.mkdir(exist_ok=True,parents=True)
    if not target.exists():shutil.copyfile(src,target)
    assert get(target)==hit
    a,b=(zlib.decompress(f.with_suffix('.rustc').read_bytes()) for f in (a,b))
    count=0
    if a!=b:
        for p,q in zip(map(json.loads,a.splitlines()),map(json.loads,b.splitlines()),strict=True):
            for x,y in zip(p["blocks"],q["blocks"],strict=True):
                if "failure_macro" in y and "failure_macro" not in x:
                    assert "panic" in x and "call_source" in x
                    assert y.pop("failure_macro") in ("assert_macro","assert_ne_macro","assert_eq_macro",
                           "debug_assert_macro","debug_assert_ne_macro","debug_assert_eq_macro","unreachable_macro")
                    count+=1
            assert p==q,(rel,p["body"])
        assert count
    return family,str(rel)[:-2],sha(r["code_panel"].encode()),timeline,len(hit['list']),sum(bool(m.get('hit')) for i,m in hit['list']),count,sha(a),sha(b),int(audit_delta)
if __name__=='__main__':
    left=[p.relative_to(base/old)for p in files(old)]
    assert left==[p.relative_to(base/new)for p in files(new)]
    counts=collections.defaultdict(collections.Counter)
    w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
    w.writerow("suite program code timeline targets reachable macroInfo rawBefore rawAfter auditHashDelta".split())
    with ProcessPoolExecutor(4,mp_context=multiprocessing.get_context("fork"))as pool:
        for row in pool.map(one,left,chunksize=7):
            w.writerow(row)
            counts[row[0]].update(same=1,targets=row[4],reachable=row[5],new_fields=row[6],changed_raw=int(bool(row[6])),audit_hash_only=row[-1])
    for s,c in sorted(counts.items()):print(s,c,file=sys.stderr)
