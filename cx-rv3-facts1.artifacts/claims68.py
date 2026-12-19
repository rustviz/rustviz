"""For each changed citation on the same drawn product, require a
paired occurrence, both quotations and attachment. Include replacements
in the independent removal/replay suite along with actual gains.
"""
from read import *
from collections import Counter
B=Path(os.environ["B"])
p=sys.argv[1]
counts=Counter()
trials=set()


def entries(data):
    return data[0]['cites']


def same_dot(u,v):
    return all(u.get(k)==v.get(k)for k in ("id","hit","role","symbols","column","binding","at","lane"))


def sample(name,b,i,before,after):
    key=(name,b,i)
    assert key not in trials
    trials.add(key)
    suite="combos"if name.startswith("combos/")else "book" if name.startswith("book/")else "corpus"
    return (suite,before,after,name,b,i)


with open(B/(p+"-compare.tsv"),"w")as out:
    for ev in map(json.loads,open(B/(p+"-claimdiff.jsonl"))):
        name,b,i=ev['program'],ev['body'],ev['index']
        a=ev['before']
        z,=ev['after']
        old,new=entries(a),entries(z)
        assert any(i in set(q[0]["indices"]) for q in (a,)) and i in z[0]['indices']
        assert all(q['hit'] and len(q['quotes'])==2 and all(q['quotes']) for q in old+new)
        if len(old)==1 and len(new)==1 and same_dot(old[0],new[0]):
            if old[0]['quotes']==new[0]['quotes']:
                label="same place, same quote"
            else:
                label="same place, different clause in both readings"
                assert a[2]==z[2] and all(
                    first[0].removeprefix("On each pass, ")==second[0] for first,second in
                    zip(old[0]['quotes'],new[0]['quotes'],strict=True))
        elif len(old)==2 and len(new)==1:
            assert {u['role']for u in old}=={"call","dot"} and new[0]['role']=="dot"
            assert any(same_dot(u,new[0])for u in old)
            assert all(u['binding']==new[0]['binding'] for u in old)
            assert all(pairs[0]==q[0] and len(q)==1 for u in old
                       for pairs,q in zip(u['quotes'],new[0]['quotes'],strict=True))
            label="paired call and dot to direct borrow sentence"
        else:
            assert len(old)==1 and len(new)==2 and [v["role"]for v in new]==['arrow','dot']
            assert old[0]['quotes']==new[0]['quotes'] and old[0]['at']==new[0]['at']
            assert old[0]['symbols'][0]==new[0]['symbols'][0]
            assert new[0]['symbols'][1]==new[1]['symbols'][0]
            label="same lender sentence on arrow plus receipt on destination"
        counts[label]+=1
        print(*sample(name,b,i,'stated','stated'),label,a[0]['reason'],z[0]['reason'],sep='\t',file=out)
    print(counts,file=sys.stderr)
print(len(trials),"changed links selected")
