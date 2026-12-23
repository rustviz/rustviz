"""findings.py RULE FINDINGS.tsv : new findings of a rule, grouped by their message."""
import sys,re
from collections import defaultdict
from pathlib import Path
W=Path(__file__).resolve().parents[2]/'rustviz-lib/tests/page/known.tsv'
k={tuple(l.split('\t')[:3]) for l in open(W) if l.strip() and l[0]!='#'}
f=[l.rstrip('\n').split('\t') for l in open(sys.argv[2])][1:]
E=defaultdict(list)
for x in f:
    if tuple(x[:3]) in k or x[0]!=sys.argv[1]: continue
    E[re.sub(r"[a-z_]\w*(?=[@.])|\d+",'~',x[3].split(':')[0])[:60]+' | '+re.sub(r'.*:(\w[\w+]*)(#\d+)?$',r'\1',x[2])].append(x)
for g,l in sorted(E.items(),key=lambda x:-len(x[1])):
    print(len(l),g); s=max(1,len(l)//6)
    for x in l[::s][:7]: print('     ',x[1],x[2],'|',x[3][:110])
