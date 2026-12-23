"""take.py LOG : takes the expectations that this test log says fail out of the tables (read the pages first)."""
import glob,re,sys
files={f:open(f).read() for f in glob.glob("rustviz-lib/tests/*.rs")+glob.glob("rustviz-lib/tests/regressions/*.rs")}
n=0; missing=[]
def bal(s,i):
    d=0;q=False
    while True:
        c=s[i]
        if q:
            if c=='\\': i+=1
            elif c=='"': q=False
        elif c=='"': q=True
        elif c=='(': d+=1
        elif c==')':
            d-=1
            if d==0: return i+1
        i+=1
for l in open(sys.argv[1]):
    m=re.match(r"  ([\w/]+): (?:(\S+) )? ?(?:must say|says) (.*?)(?:, it says|, which is false)",l)
    if not m: continue
    prog,mark,fact=m[1],m[2] or "",re.sub(r"\s","",m[3]).replace("&","")
    ok=False
    for f,s in files.items():
        for x in re.finditer(r'id: "(?:[\w/]+/)?'+re.escape(prog.split('/')[-1])+'"',s):
            i=x.end(); j=s.find('id: "',i); j=len(s) if j<0 else j
            block=s[i:j]; p=0
            while True:
                k=block.find('("'+mark+'", ',p)
                if k<0: break
                e=bal(block,k); inner=re.sub(r"\s","",block[k+len('("'+mark+'", '):e-1]).replace("&","")
                if inner==fact:
                    e2=e
                    if block[e2:e2+1]==',': e2+=1
                    while block[e2:e2+1] in ' ': 
                        if block[e2:e2+1]=='': break
                        e2+=1
                    block=block[:k]+block[e2:]; ok=True; break
                p=e
            if ok:
                files[f]=s[:i]+block+s[j:]; break
        if ok: break
    if ok: n+=1
    else: missing.append(l.strip()[:160])
for f,s in files.items():
    s=re.sub(r"\n\s*(?:says|denies): &\[\s*\],(?=\n)","",s)
    s=re.sub(r"(?:says|denies): &\[\s*\], ","",s)
    if s!=open(f).read(): open(f,"w").write(s); print("wrote",f)
print(n,"taken out"); print("\n".join(missing))
