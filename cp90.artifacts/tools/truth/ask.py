# ask.py PROGRAM MARK-REGEX [row]: the judge's own answer to these claims, also asked of another row
import sys,os,re,json,gzip,glob; sys.path.insert(0,"scripts"); import text_truth as t
from truth.mir import Body; from truth import verdict,claims; from truth.source import Source
T=os.environ["TMPDIR"]; fs={os.path.basename(p)[:-3]:p for s in glob.glob(T+"/sets/*.txt") for p in open(s).read().split()}
f=fs[sys.argv[1]]; src=open(f).read(); d,_=t.dump(f,src); pr=verdict.Program(Source(src),[Body(x,"x") for x in d]); J=verdict.Judge(pr,None)
for i,st,text,said in t.marks(t.load(f,T+"/pages",T)):
    if said and re.search(sys.argv[2],i):
        for c in claims.read(said,text):
            l=int(sys.argv[3]) if len(sys.argv)>3 else t.where(i)[1]; c.k["mark"]=t.ends_of(i)
            for b in pr.bodies_at(l):
                a=J.event(c,b,l); print(i,l,b.name,c.kind,c.form,{k:(v,getattr(v,"place",None)) for k,v in c.k.items()},c.heads,a.v,a.why,a.cause)
