"""Two categorizations on the identical compiler and viewer outputs.
Verify each new exception by a forward walk separate from the reader.
"""
from collections import Counter,defaultdict
from pathlib import Path
import csv,os,zlib,sys,json,hashlib,gzip
root=Path(os.environ["RUNDIR"])
base=root/"big"
tag,old,new=sys.argv[1:4]
compared={}
if len(sys.argv)>4:
    with open(base/sys.argv[4])as checks:
        compared={r['program']:(r['rawBefore'],r['rawAfter'])for r in csv.DictReader(checks,delimiter='\t')}
before=defaultdict(Counter)
after=defaultdict(Counter)
changes=defaultdict(Counter)
reasons=Counter()
suite=lambda n: n.split('/')[0] if n.startswith(("book/","combos/")) else "corpus"
data=[]
def rows(tag):
    with gzip.open(base/(tag+".ledger.gz"))as f:
        for v in f:yield json.loads(v)
def proof(b,e):
    g=b["blocks"]
    at=e["at"]
    step=e["to"] or at
    q=g[at[0]]
    assert e["lane"]=="normal" and q["real"] and not q["cleanup"] and 0<=at[1]<=q["end"][1]
    if e["to"]:
        assert step in (q["targets"] if at==q["end"] else [[at[0],at[1]+1]])
    assert all(pt!=at for _,pt in b['cleanup_keeps'])
    assert e["to"] and e["k"]in ("ReferenceBranch","LoanEnd","CallerBoundary") and step[1]==0
    assert q["end"]==at and q["switch"] and at[0]!=step[0] and step[0] not in q.get("invalid",())
    target=g[step[0]]
    assert target["failure_macro"] in ("assert_macro","assert_ne_macro","assert_eq_macro",
        "debug_assert_macro","debug_assert_ne_macro","debug_assert_eq_macro","unreachable_macro")
    assert target["panic_target"] and not target["cleanup"]
    if target["failure_macro"]!="unreachable_macro":
        assert len(q["switch"])==1 and q["switch"][0][0]=="0"
        assert (q["otherwise"] if "assert_ne_" in target["failure_macro"] else q["switch"][0][1])==step[0]
    def endpoints(k,visited):
        q=g[k]
        assert k not in visited and q["real"] and not q["cleanup"]
        if q.get('panic_target'):
            assert all(g[z]["cleanup"] for z,_ in q['targets'])
            assert q['callee'] in ("core::panicking::assert_failed","core::panicking::panic",
                                   "std::rt::panic_fmt","std::rt::panic_display")
            return {k}
        assert q['switch'] and q['targets'] and 'call_source' not in q
        return set.union(*(endpoints(z,visited|{k}) for z,_ in q['targets']))
    return [g[j]for j in sorted(endpoints(step[0],set()))]
def loc(e):
    return 'bb%d[%d]'%tuple(e)
for x,y in zip(rows(old),rows(new),strict=True):
    n=x['program']
    s=suite(n)
    assert n==y["program"] and (x["compiler"]==y["compiler"] or compared[n]==(x["compiler"],y["compiler"]))
    raw=None
    for p,q in zip(x['events'],y['events'],strict=True):
        assert all(p[k]==q[k]for k in ('body','index','k','line','at','place','to','lane'))
        a,h=p['result'],q['result']
        before[s][a]+=1
        after[s][h]+=1
        if a==h:continue
        assert a in ('missing','stated') and h=='C6' and q['reason'], (n,p,q)
        if raw is None:
            buf=zlib.decompress((base/tag/(n+'.rustc')).read_bytes())
            assert hashlib.sha256(buf).hexdigest()==y['compiler']
            raw={b["body"]:b for b in map(json.loads,buf.splitlines())}
            path=(root/'dirs/task/ref/combos/programs'/n[7:] if n.startswith('combos/') else Path('rustviz-plugin/tests')/n)
            code=path.read_text().splitlines()
        ends=proof(raw[q['body']],q)
        for t in ends:
            assert loc(t['end']) in q['reason'] and t['callee'] in q['reason']
        changes[s][a]+=1
        for t in ends:reasons[s,t['panic_target']]+=1
        data.append([s,n,q["body"],q["index"],q["line"],q["k"],json.dumps(q['place'],separators=(',',':')),a,h,
                     q["reason"],code[q["line"]-1].strip().replace('\t',' ')])
for s in ("book","corpus","combos"):
    a,b=before[s],after[s]
    print(s,"rows",sum(a.values()),"before/after C6",a["C6"],b["C6"],"stated",a["stated"],b["stated"],
          "missing",a["missing"],b["missing"],"new C6",dict(changes[s]))
print("new rows",len(data),"programs",len(set(r[1]for r in data)),"terminal calls per row by kind",dict(reasons))
with open(base/(new+"-c6.tsv"),'w')as f:
    w=csv.writer(f,delimiter='\t',lineterminator='\n')
    w.writerow("suite program body index line event place before after reason source".split())
    w.writerows(data)
with open(base/(new+"-c6.md"),'w')as f:
    print("# Compiler failure-edge C6 additions on",tag,"\n",file=f)
    print("The TSV lists every changed row. This selection gives the first two per suite, callee, event and prior disposition. The arrow connects the switch to the failure block. The final location is the diverging call. The visible text stays unchanged.\n",file=f)
    seen=Counter()
    for s,n,k,i,line,kind,place,orig,_,reason,code in data:
        key=s,reason.split()[-1],kind,orig
        seen[key]+=1
        if seen[key]>2:continue
        print(f"- **{s}** \x60{n}\x60 L{line}, body {k} row {i} ({orig} → C6). {kind} \x60{place}\x60, {reason}. Written \x60{code.replace(chr(96),chr(39))}\x60.",file=f)
