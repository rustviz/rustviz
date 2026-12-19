"""Validate every verdict against the blind input and report the Wilson 95% intervals."""
from statistics import NormalDist
from math import sqrt
from pathlib import Path
from collections import Counter
import csv,sys,json
d=Path(sys.argv[1])
left=[r for r in csv.reader(open(d/'draw.tsv'),delimiter='\t')]
right=[r for r in csv.reader(open(sys.argv[2]),delimiter='\t')]
c={x:Counter()for x in ('C','X')}
z=NormalDist().inv_cdf(.975)
for row,verdict,packet in zip(left,right,map(json.loads,open(d/'draw.jsonl')),strict=True):
    key,grade,target,cause,why=verdict
    assert key==row[0]==packet["num"] and row[1]==packet["name"] and grade in ('R','S','I','C')
    assert not (grade=='R' and target=='-') and len(why)>15 and cause
    if target!='-':
        assert set(map(int,target.split(','))) <= {m["target"]for m in packet["marks"]},(key,target)
    c[key[0]][grade]+=1
for key,total in [('C',400),('X',100)]:
    assert sum(c[key].values())==total
    for grade in "RSIC":
        x=c[key][grade]
        p=x/total
        centre=p+z*z/(2*total)
        radius=z*sqrt((p*(1-p)+z*z/(4*total))/total)
        a,b=[(centre+t*radius)/(1+z*z/total)for t in (-1,1)]
        print(key,grade,x,total,f"{p:.2%}",f"[{max(0,a):.2%}, {min(b,1):.2%}]")
