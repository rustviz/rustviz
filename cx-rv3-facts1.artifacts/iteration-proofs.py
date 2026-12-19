"""Check witness and visible changes independently. Report every changed program."""
from read import *
from collections import Counter,defaultdict
import importlib,csv,re
prior,build,delta=sys.argv[1:4]
tools=importlib.import_module("panic-delta")
B=tools.B
out=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
out.writerow("suite program body kind mark witness arm proof".split())
log=Counter()
programs=defaultdict(set)
suites={}
for line in open(B/(delta+"-witness.jsonl")):
    name,sign,limit,body,kind,where,mark,words,brief=json.loads(line)
    assert sign=="-" and not limit,(name,kind,sign,limit)
    prefix=next(pre for pre in ("","generated-","examples-") if (B/(pre+build)/(name+".z")).is_file())
    suite=prefix[:-1] or ("combos" if name.startswith("combos/") else "book" if name.startswith("book/") else "corpus")
    docs=[get(B/(prefix+tag)/(name+".z")) for tag in [prior,build]]
    raw=(B/(prefix+build)/(name+".rustc")).read_bytes()
    facts={q["body"]:q for q in map(json.loads,zlib.decompress(raw).splitlines())}
    r,=[q for q in docs[0]["audit"]["records"] if
        (q["body"],q["fact"]["kind"],q["witness"],q["mark"],q["explain"],q["brief"])==
        (body,kind.partition("/")[0],where,mark,words,brief)]
    q=tools.proof(r,docs[0]["audit"]["records"])
    reason=tools.failure_proof(q,docs,facts)
    log[suite,kind]+=1
    programs[name].add("Internal assertion failure "+kind)
    out.writerow([suite,name,body,kind,mark,where,q["arm"],reason])
for row in csv.DictReader(open(B/'iteration-delta.tsv'),delimiter='\t'):
    file=row["program"]
    suites[file]=row["suite"]
    change=row['change']
    if change=="words":
        changed=False
        for col in ("explain","brief"):
            left,right=row["old_"+col],row[col]
            if left==right: continue
            if 'If this assert! fails' in left:
                assert any(x.startswith("Internal assertion failure") for x in programs[file]),file
                changed=True
            if re.search(r'\b(?:the (?:inner loop|loop on L\d+)|(?:L\d+’s|the inner) iterator)\b',right):
                programs[file].add("Identify the exhausted inner loop")
                changed=True
            if 'On this path' in left and '+' in right:
                programs[file].add("Name the written test including addition")
                changed=True
        assert changed,(file,change,row["old_explain"],row["explain"])
    elif change=="renumbered":
        programs[file].add("Later mark ordinal changes")
    elif change=="silenced":
        programs[file].add("Mark retained without a failure-only hover")
    else:
        assert change=="removed generated mark",(file,change)
        programs[file].add("Generated failure-only dot removed")
assert set(programs)==set(suites)
with open(B/"iteration-programs.tsv","w") as f:
    print("suite\tfile\treason",file=f)
    for name in sorted(programs,key=lambda s:(suites[s],s)):
        print(suites[name],name,". ".join(sorted(programs[name]))+".",sep="\t",file=f)
print(log,Counter(suites.values()),file=sys.stderr)
