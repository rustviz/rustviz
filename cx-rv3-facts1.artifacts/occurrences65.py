"""Resolve repeated-word alerts by exact occurrence.

Enumerate all interleavings of the two original streams that agree with
the actual hit. Never consult the insertion plan. Keep proof IDs only
to identify which original occurrence to challenge. Each pair is
cross-checked against an independent NLL dump (nll65-trace.py).
No operation is credited by this diagnostic.
"""
from read import *
import re
from collections import Counter
B=Path(os.environ["B"])
tag=sys.argv[1]

def file_of(name):
    f,=[p for t in ('','examples-','generated-') if (p:=B/(t+tag)/(name+'.z')).exists()]
    return f

def tokens(node,records,style):
    seq=[]
    attr='data-tooltip-text' if style=='explain' else 'data-tooltip-brief'
    data=html.unescape(node.attrib[attr]).encode()
    cursor=0
    for expr in node.attrib["data-rv-proofs"].split():
        key,a,b,c,d=map(int,re.split(r'[:-]',expr))
        r=records[key]
        assert r['mark']==node.attrib['data-rv-id']
        i,j=(a,b)if style=='explain' else(c,d)
        assert (i,j)==tuple(r["range"if style=="explain"else"brief_range"])
        assert cursor==i and data[i:j].decode()==r[style] and j>i
        seq.append((key,r[style]))
        cursor=j+1
    assert cursor==len(data)+1
    return seq

def arrangements(s,left,right):
    if not s:
        if not left and not right: yield []
        return
    for i,stream in enumerate((left,right)):
        if not stream:continue
        key,value=stream[0]
        if s==value or s.startswith(value+' '):
            for tail in arrangements(s[len(value)+1:],left[1:] if not i else left,right[1:] if i else right):
                yield [key]+tail

def key(x):
    loan=x['loan']
    return x['file'],x['body'],x['marks'][0],loan['index'],loan["issue"],loan["region"]

def nll_key(x):
    return x["file"],x["body"],x["label"],x["index"],'bb%d[%d]'%tuple(x["start"]),x["region"]

evidence={nll_key(q):q for q in map(json.loads,open(B/(tag+'-recheck-nll.jsonl')))}
counts=Counter()
for row in map(json.loads,open(B/('overlay65-'+tag+'.jsonl'))):
    nll=evidence.pop(key(row))
    assert nll["verdict"] in ("indexed NLL","region only","write kill, region continues")
    f=file_of(row['file'])
    raw=get(f)
    records={q['id']:q for q in raw['audit']['records']}
    panel=ET.fromstring(raw['timeline_panel'])
    call,dot=row['marks']
    nodes=[]
    for m in (call,dot):
        n,=[n for n in panel.iter()if n.get("data-rv-id")==m]
        nodes.append(n)
    def same(q):
        return q['body']==row['body']and q["fact"].get("loan")==row['loan']
    begin,=[q for q in records.values() if q['mark']==call and same(q)
             and q["fact"]["kind"]in("Activate","Borrow","Reserve")]
    end,=[q for q in records.values() if q['mark']==dot and same(q) and q["fact"]["kind"]=="End"]
    assert end["witness"]==nll["release"]
    if begin['fact']['kind']=='Activate':
        reserve,=[q for q in records.values() if q['mark']==dot and same(q)and q["fact"]["kind"]=="Reserve"]
        assert nll["verdict"]=="write kill, region continues"and nll["activation"]
        chain=[reserve['id'],end['id'],begin['id']]
        decision="reserve then overwrite then activation"
    else:
        chain=[begin['id'],end['id']]
        decision="distinct occurrences"
    proof=[]
    for style,s in zip(("explain","brief"),row["words"],strict=True):
        streams=[tokens(n,records,style)for n in nodes]
        compatible=list(arrangements(s,*streams))
        assert compatible and all([k for k in p if k in chain]==chain for p in compatible),(
            key(row),style,s,streams,compatible,chain)
        proof.append(dict(text=s,streams=streams,possible=compatible))
    counts[decision]+=1
    print(json.dumps(dict(program=row['file'],decision=decision,order=chain,readings=proof,mir=nll),ensure_ascii=False))
assert not evidence
print(counts,file=sys.stderr)
