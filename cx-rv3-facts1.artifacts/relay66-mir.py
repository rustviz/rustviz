"""Independently trace the delayed inputs picked by relay66-scan.
Check the same normal call at both ends of the result's reborrow.
"""
from read import *
import runpy,re
from collections import Counter
D=runpy.run_path(str(Path(__file__).with_name("nll65-trace.py")))
B=Path(os.environ['B'])

def check(row,tag):
    name=row["file"]
    path=D["locate"](name,tag)
    body,=[v for v in map(json.loads,zlib.decompress(path.with_suffix(".rustc").read_bytes()).splitlines())if v['body']==row['body']]
    key=body['name'].replace('::','-')
    mir=D['Dump'](D['load'](name)[key])
    at=D['bb'](row["who"]["at"])
    text=mir.code[at]
    result,callee,args,next_bb=re.fullmatch(r'(_\d+) = (.*?)\((.*)\) -> \[return: bb(\d+), .*?\];',text).groups()
    arg=args.split(', ')[row['who']['argument']-1]
    passed=re.fullmatch(r'(?:move|copy) (_\d+)',arg)[1]
    assert callee.split('::')[-1]==row['who']['callee']
    delayed,before=([q for q in row['items']if q["id"]==row[k]][0]for k in ('after','before'))
    assert (delayed['fact'],before['fact'])==("Borrow","Relay")
    issue=D['bb'](re.fullmatch(r"Point\(At\((.*)\)\)",delayed['at'])[1])
    assert issue[0]==at[0] and issue[1]<at[1]
    source=mir.code[issue]
    # Explicit &s then the reborrow passed to the formal.
    stages=[source]
    if not source.startswith(passed+' = &'):
        ref=re.fullmatch(r"(_\d+) = &_\d+;",source)[1]
        adjustment=issue[0],issue[1]+1
        assert adjustment[1]<at[1] and mir.code[adjustment]==f"{passed} = &(*{ref});"
        stages.append(mir.code[adjustment])
    assert stages[-1].startswith(passed+' = &')
    assert before['at']==f"Edge({row['who']['at']}, bb{next_bb}[0])"
    target=int(next_bb)
    relay=mir.code[target,0]
    borrowed=re.fullmatch(r"(_\d+) = &\(\*"+result+r"\);",relay)
    if borrowed:
        local=borrowed[1]
    else:
        # Relaying a result by value needs its exact destination local.
        assert relay.startswith("StorageDead(")
        local=result
        relay=None
    uses=[v for (i,j),v in mir.code.items()if i==target and re.search(r"\b(?:move|copy) "+local+r"\b",v)]
    use,=uses
    records=get(path)["audit"]["records"]
    issue_doc,=[q for q in records if q['id']==row['after']]
    relay_doc,=[q for q in records if q['id']==row['before']]
    outer=relay_doc["fact"]["receiver"]
    assert (re.search(r"\b"+re.escape(outer)+r"(?:::[<].*[>])?\(",use)
            and int(local[1:])==relay_doc["fact"]["passed"]["local"]),(name,relay_doc["fact"],use)
    hit,=row["targets"]
    assert hit["hit"]
    styles=[]
    for field,seen in zip(("explain","brief"),hit["words"],strict=True):
        first,second=relay_doc[field],issue_doc[field]
        assert seen.count(first)==seen.count(second)==1,(name,first,second,seen)
        styles.append(dict(input=second,result=first,text=seen,reversed=seen.index(first)<seen.index(second)))
    return dict(program=name,body=body["body"],method=key,mark=row["mark"],input=stages,
        inner=text,relay=relay,outer=use,old=styles,point=hit["hit"])
rows=list(map(json.loads,open(B/(sys.argv[1]+"-relay66.jsonl"))))
n=Counter()
for row in rows:
    z=check(row,sys.argv[1])
    course=z['program'].split('/')[0]
    n[course if course in ('book','combos','generated')else'corpus',tuple(i["reversed"]for i in z["old"])]+=1
    print(json.dumps(z,ensure_ascii=False))
print(dict(n),len({x['file']for x in rows}),file=sys.stderr)
