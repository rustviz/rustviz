# src.py PROGRAM:LINE... : prints the source lines around these places
import sys,os,glob
T=os.environ["TMPDIR"]; fs={os.path.basename(p)[:-3]:p for s in glob.glob(T+"/sets/*.txt") for p in open(s).read().split()}
for a in sys.argv[1:]:
    n,l=a.rsplit(":",1); l=int(l); r=open(fs[n]).read().split("\n"); print("//",a)
    for i in range(max(1,l-5),min(len(r),l+2)+1): print(f"{i:4} {r[i-1]}")
