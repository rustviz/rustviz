# new.py SET... : every claim not confirmed, one line for each sentence (V=con|und to choose)
import os,sys
T=os.environ["TMPDIR"]; V=os.environ.get("V","")
for s in sys.argv[1:]:
    seen={}
    for l in open(f"{T}/out/{s}.tsv").read().split("\n")[1:]:
        r=l.split("\t")
        if len(r)>8 and r[2]!="confirmed" and r[2].startswith(V): seen.setdefault((r[0],r[7],r[8]),r)
    print("==",s,len(seen))
    for r in seen.values(): print(r[2][:3],r[0][-28:],r[1],r[3]+"/"+r[4],"|",r[7][:150],"|",r[8][:120])
