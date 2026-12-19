"""Account for additions and removed records in the fixed panic pass."""
from read import *
import csv,re,importlib
from collections import Counter,defaultdict
B=Path(os.environ["RUNDIR"])/"big"
prior,build,delta=sys.argv[1:4]
tools=importlib.import_module("panic-delta")
changes=defaultdict(set);suite={}
count=Counter()
output=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
output.writerow("program direction body kind mark witness account evidence".split())
with open(B/(delta+'-witness.jsonl')) as f:
 for raw in f:
    name,sign,limit,body,kind,where,mark,words,brief=json.loads(raw)
    assert not limit
    if sign=='-':before,after=prior,build
    else:before,after=build,prior
    docs=[get(B/tag/(name+'.z')) for tag in [before,after]]
    facts={q['body']:q for q in map(json.loads,zlib.decompress((B/build/(name+'.rustc')).read_bytes()).splitlines())}
    candidates=[r for r in docs[0]["audit"]["records"] if (r['mark'],r['body'],r['witness'],r['fact']['kind'],r["explain"],r['brief'])==
                                            (mark,body,where,kind.partition("/")[0],words,brief)]
    assert candidates,(name,kind,mark,where)
    r=candidates[0]
    evidence=r["evidence"]
    if sign=="-":
        reason=tools.retire(dict(proof=[r],id=mark),docs,facts)
        evidence=tools.proof(r,docs[0]["audit"]["records"])["evidence"]
        if "unwind cleanup" in reason:label="Internal unwind proof"
        elif "comparison reporter" in reason:label="Internal assertion reporter"
        else:raise AssertionError(reason)
    else:
        f=r["fact"]
        assert kind=="CopyBehavior"
        origin=next(a for a in docs[1]['audit']['records'] if a['body']==body and a['witness']==where and
          a['fact']['kind']==f["origin"] and a['fact']['source']==f['subject'])
        l=f["subject"]["id"]["local"]
        assert facts[body]["vars"][l]["copy_type"]==f['copy'] and not f['subject']['id']['projection']
        reason=origin["explain"]
        label="Copy property on existing operation"
    output.writerow([name,sign,body,kind,mark,where,reason,evidence])
    count[label,kind]+=1
    changes[name].add(label)
for row in csv.DictReader(open(B/'panic-delta.tsv'),delimiter='\t'):
    name=row['program']
    suite[name]=row["suite"]
    if row["change"]=="words":
        if any(w in row['old_explain'] for w in ('In the if branch','In the else branch')) and "In the assertion" in row['explain']:
            changes[name].add("Assertion instead of a synthetic branch")
        if 'If this assert! fails' in row['explain']:
            changes[name].add("Identify the assertion failure edge")
        if row['old_explain']!=row["explain"] and "unwind" not in row['old_explain'] and 'In the assertion' not in row['explain'] and 'If this assert! fails' not in row['explain']:
            changes[name].add("Passing assertion no longer qualifies subsequent operations")
    elif row["change"]=="renumbered":
        changes[name].add("Later ordinal changes")
    else:
        assert row["change"] in ("removed generated mark","silenced")
        changes[name].add("Generated mark removed" if not row["id"] else "Mark retained without hover")
assert set(changes)==set(suite)
with open(B/'panic-programs.tsv','w') as out:
    print("suite\tfile\treason",file=out)
    for name in sorted(suite,key=lambda k:(suite[k],k)):
        assert changes[name]
        print(suite[name],name,". ".join(sorted(changes[name]))+".",sep="\t",file=out)
print(count,Counter(suite.values()),file=sys.stderr)
