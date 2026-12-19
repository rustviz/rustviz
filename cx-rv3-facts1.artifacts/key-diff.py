"""Track newly readable, newly lost and carved keys between two same-input passes.

A join across different builds requires the full raw compiler records to agree
apart from CP25's two new debug observations and CP26's declaration
metadata on a static body, plus CP35's allocation, receiver coercion
and field observations and CP42's diverging panic identity. links-audit.py still requires
identical compiler digests for replays of the *same* build.
"""
import sys, gzip, json, os, zlib, hashlib
from collections import Counter
from pathlib import Path

base=Path(os.environ["RUNDIR"])/"big"
old,tag1,new,tag2=sys.argv[1:]
def rows(ledger):
    with gzip.open(base/(ledger+".ledger.gz")) as f:
        for l in f:yield json.loads(l)
def raw(tag,row):
    data=zlib.decompress((base/tag/(row["program"]+".rustc")).read_bytes())
    assert hashlib.sha256(data).hexdigest()==row["compiler"]
    return list(map(json.loads,data.splitlines()))
def compare(a,b):
    assert a["program"]==b["program"]
    if a["compiler"]==b["compiler"]:return
    r,s=raw(tag1,a),raw(tag2,b)
    for x,y in zip(r,s,strict=True):
        if 'static_item' not in x and 'static_item' in y:
            assert x["kind"].startswith("Static ") and x["kind"]==y["kind"]
            assert set(y["static_item"])=={"item","name","mutable","nested","token"}
            y.pop("static_item")
        for l,h in zip(x["vars"],y["vars"],strict=True):
            if 'item_path' not in l and 'item_path' in h:
                assert l.get("static") and h.get("static")
                assert type(h["thread_local"]) is bool and h["item_path"].split("::")[-1] == h["item"]
                h.pop("thread_local")
                h.pop("item_path")
        for l,h in zip(x['events'],y['events'],strict=True):
            if "fields" not in l and "fields" in h:
                assert h["k"] in ("Borrow","Reservation","FakeLoan")
                assert len(h["fields"])==sum(isinstance(p,dict) and "field" in p for p in h["place"]["projection"])
                h.pop("fields")
            if "static_address" not in l and "static_address" in h:
                v=y["vars"][h["place"]["local"]]
                assert v["static"] and v["item_body"]==h["static_address"]
                assert h["k"]=="Assignment" and h["op"]=="Use" and h["constant"] and not h["place"]["projection"]
                h.pop("static_address")
            if 'unsize_ref' not in l and 'unsize_ref' in h:
                assert h['k']=='Assignment' and h['op']=='Cast' and h['unsize_ref'] is True and h['type'].startswith('&')
                h.pop('unsize_ref')
            if 'usize' not in l and 'usize' in h:
                assert h['k']=='Assignment' or (h['k']=='CallResult' and h['usize'] is None)
                h.pop('usize')
            if l.get('operator') is None and h.get('operator')=='PtrMetadata':
                assert 'operator' in l
                h['operator']=None
        for l,h in zip(x["blocks"],y["blocks"],strict=True):
            if "panic_target" not in l and "panic_target" in h:
                names={"PanicFmt":"panic_fmt","Panic":"panic","PanicDisplay":"panic_display",
                       "AssertFailed":"assert_failed"}
                assert "panic" in l and "call_source" in l and l["callee"].split("::")[-1]==names[h["panic_target"]]
                assert all(x["blocks"][bb]["cleanup"] for bb,_ in l["targets"])
                h.pop("panic_target")
            if "failure_macro" not in l and "failure_macro" in h:
                assert "panic" in l and "call_source" in l
                assert h.pop("failure_macro") in ("assert_macro","assert_ne_macro","assert_eq_macro",
                    "debug_assert_macro","debug_assert_ne_macro","debug_assert_eq_macro","unreachable_macro")
        assert x==y, (a["program"], x["body"])
def evidence(doc,event):
    return sorted({doc["claims"][c]["reason"] for c in event["links"]})
def group(n):
    return n.split("/")[0] if n.startswith(("book/","combos/")) else "corpus"

diff=Counter()
cases=Counter()
with (base/(new+'-keys.tsv')).open('w') as f:
    for a,b in zip(rows(old),rows(new),strict=True):
        compare(a,b)
        name=b["program"]
        for x,y in zip(a['events'],b['events'],strict=True):
            assert all(x[k]==y[k] for k in ("body","index","at","k","place","to","line"))
            cases[group(name)]+=1
            if x["result"]==y["result"]:continue
            key=group(name),x["result"],y["result"]
            diff[key]+=1
            print(*key,name,x["body"],x["index"],x["k"],x["line"],evidence(a,x),evidence(b,y),sep="\t",file=f)
for k,n in sorted(cases.items()): print(k,n,"compared")
for k,n in sorted(diff.items()):print(*k,n)
