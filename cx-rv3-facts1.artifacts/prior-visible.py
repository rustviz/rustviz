"""The student-visible questions from all three early hand readings."""
from pathlib import Path
from collections import Counter
import sys
root=Path(__file__).parent
out=Path(sys.argv[1])
out.mkdir(exist_ok=True,parents=True)
with open(out/'s.tsv','w')as rows,open(out/'prior.tsv','w')as human:
    counts=Counter()
    for cp in ('cp23','cp28','cp33'):
        draw=(root/(cp+'-sample.tsv')).read_text().splitlines()
        notes=(root/(cp+'-hand.txt')).read_text().splitlines()
        for q,h in zip(draw,notes,strict=True):
            num,score,ids,text=h.split(' ',3)
            key,*cols=q.split('\t')
            assert num==key
            if score!='S':continue
            counts[cp]+=1
            id=cp[2:]+'-'+key
            print(id,*cols,sep='\t',file=rows)
            print(id,text,sep='\t',file=human)
print(counts,file=sys.stderr)
