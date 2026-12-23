"""arrowdiff.py A B SET...: the arrows that go and come between two output directories (A/SET, B/SET)."""
import sys
from pathlib import Path
a,b,*S=sys.argv[1:]; n=0
for s in S:
    for f in sorted(Path(a,s).glob('*/*.arrows')):
        x={l for l in f.read_text().split('\n') if l}; g=Path(b,s,f.parent.name,f.name); y={l for l in g.read_text().split('\n') if l} if g.exists() else set()
        for q in sorted(x-y): print('-',f.parent.name,*q.split('\t')[:5]); n+=1
        for q in sorted(y-x): print('+',f.parent.name,*q.split('\t')[:5]); n+=1
print(n)
