"""CP61 interaction test on the previous and current SVGs with the same reader.
Require all original keys, rederive one moved sentence position, separately
challenge the single additional loan end before comparing the whole ledger.
"""
from observe_case import Path,base,rb
from rv3_ledger import process
from links.evidence import citations
import json,gzip,shutil,sys,subprocess,zlib

def read(tag,viewer,stem,owner,n):
    f=base/tag/(stem+".rs.z")
    rb.viewer=rb.digest(viewer.read_bytes())
    suite,_,line=process((base/tag,f))
    a=json.loads(line)
    e,=[x for x in a["events"] if x["body"]==owner and x["index"]==n]
    claims=list(citations(a,e))
    print(tag,stem,owner,n,e["result"],e["at"],e["to"],claims)
    assert e["k"]=="LoanEnd" and e["lane"]=="normal"
    raw,=[x for x in map(json.loads,zlib.decompress(f.with_suffix(".rustc").read_bytes()).splitlines()) if x["body"]==owner]
    end,=[x for x in raw["events"] if x["k"]=="LoanEnd" and x["place"]==e["place"] and
          x["at"]==e["at"] and x["successor"]==e["to"] and x["loan"]==(4 if owner==3 else 2)]
    start,=[x for x in raw["events"] if x["k"]=="Borrow" and x["loan"]==end["loan"]]
    assert start["place"]==end["place"] and start["at"]==([6,1] if owner==3 else [4,5])
    return dict(suite=suite,program=a["program"],compiler=a["compiler"],event=e,
                before="missing",claims=claims)

work=base/"joint61-controls"
work.mkdir(exist_ok=True)
viewer=Path("rustviz-lib/src/helpers.js")
tag,out,oldtag=sys.argv[1:4]
sources=list(map(Path,sys.argv[4:]))
def pair(*row):
    old=read(oldtag,base/"v61r-view"/viewer,*row)
    new=read(tag,viewer,*row)
    assert old["compiler"]==new["compiler"]
    return old,new

old,new=pair("vfix5_chain_operand_conditions",22,26)
assert old["event"]==new["event"] and new["event"]["at"]==[4,7] and new["event"]["to"]==[5,0]
claim,=old["claims"]
c,=claim["cites"]
assert c["target"]==288 and c["at"]==54 and c["lane"]=="6.0" and c["column"]=="v"
assert c["explain"]==c["brief"]==[0,1]
c["explain"]=c["brief"]=[1,1]
assert old==new
src,=[p for p in sources if p.name=="links2-30"]
adjusted=work/"o30"
adjusted.mkdir(exist_ok=True)
shutil.copyfile(src/"keys.tsv.gz",adjusted/"keys.tsv.gz")
count=0
with gzip.open(src/"evidence.jsonl.gz") as f,gzip.open(adjusted/"evidence.jsonl.gz","wt") as g:
    for row in map(json.loads,f):
        if row["program"]==new["program"] and row["event"]["body"]==22 and row["event"]["index"]==26:
            c,=row["claims"][0]["cites"]
            assert c["explain"]==c["brief"]==[0,1]
            c["explain"]=c["brief"]=[1,1]
            # The original packet numbers claims in its own run.
            assert len(row["event"]["links"])==1
            row["event"]["links"]=new["event"]["links"]
            assert row==new
            count+=1
        print(json.dumps(row,ensure_ascii=False),file=g)
assert count==1
old,new=pair("shadow_match_arm",3,42)
assert old["event"]["result"]=="missing" and not old["claims"]
e=new["event"]
assert e["result"]=="stated" and (e["at"],e["to"])==([6,7],[8,0])
assert e["place"]==dict(local=2,projection=[dict(downcast=1),dict(field=0)])
claim,=new["claims"]
assert claim["reason"]=="guard reference on success and resuming match" and claim["indices"]==[42]
assert set(claim["via"])=={33,34,3,2,41,39,44,32,46}
for i,(c,(target,start,lane)) in enumerate(zip(claim["cites"],[(126,0,"13.0"),(126,1,"13.0"),(127,0,"13.1")],strict=True)):
    assert c["column"]=="opt" and c["target"]==target and c["binding"]==[3,2] and c["lane"]==lane
    assert c["at"]==9 and c["explain"]==c["brief"]==[start,1]
    assert all(len(q)==1 and "Some part of opt" in q[0] and
               ["prevent","n > 2,","(n > 2) is false,"][i] in q[0] for q in c["quotes"])
extra=work/"cp61-with-o32"
extra.mkdir(exist_ok=True)
with gzip.open(extra/"evidence.jsonl.gz","wt") as g:
    print(json.dumps(new,ensure_ascii=False),file=g)
with gzip.open(extra/"keys.tsv.gz","wt") as g:
    print("corpus","missing","stated",new["program"],3,42,"LoanEnd",9,[],[claim["reason"]],sep="\t",file=g)
sys.stdout.flush()
subprocess.run([sys.executable,Path(__file__).with_name("integrated-evidence.py"),out,
              *(adjusted if f==src else f for f in sources),extra],check=True)
