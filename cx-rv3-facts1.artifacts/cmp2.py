import os,re,json,html,subprocess,collections,tempfile,concurrent.futures as F,sys
W=sys.argv[1]; TAG=re.compile(r'<[a-zA-Z][\w-]*(?:\s+[\w:-]+="[^"]*")*\s*/?>'); env=dict(os.environ)
def rustc(src):
    d=tempfile.mkdtemp(dir=W+"/tmp"); f=d+"/m.rs"; open(f,"w").write(src); r=subprocess.run(["rustc","--edition=2024","--emit=metadata","-Awarnings","-o",d+"/m",f],capture_output=True,text=True,env=env)
    return "ok" if r.returncode==0 else ",".join(sorted(set(re.findall(r"error\[(E\d+)\]",r.stderr)))) or "syntax"
T=0;bad=0
for n in sorted(x[:-3] for x in os.listdir(W+"/p") if x.endswith(".rs") and not x.startswith(".")):
    L=open(f"{W}/p/{n}.rs").read().rstrip("\n").split("\n"); s=json.load(open(f"{W}/out/{n}.json"))["timeline_panel"].replace("\n"," "); M={}
    for t in TAG.findall(s):
        i=re.search(r'data-rv-id="([^"]*)"',t); x=re.search(r'data-tooltip-text="([^"]*)"',t)
        if i and x: M[re.sub(r"/.*","",html.unescape(i[1]))]=re.sub(r"<[^>]+>","",html.unescape(x[1]))
    J=[]
    for k,t in M.items():
        m=re.match(r"([a-z_]\w*)(?:@b\w+)?@L(\d+)-(\d+):(line|branch_line):(\w+)",k)
        if not m or "gray" in k: continue
        no=bool(re.search(r"can.t (read|use) (it|%s)( here| as a whole)?|may have been moved|was moved out|were moved out|isn.t in scope"%m[1],t)); yes=bool(re.search(r"\b(owns|holds)\b|You can read",t)) and not no
        if not(no or yes): continue
        a=int(m[2]); src="\n".join(L[:a]+["let _ = &%s;"%m[1]]+L[a:]); J.append((k,t,yes,src,a,m[4]))
    with F.ThreadPoolExecutor(12) as ex: R=list(ex.map(rustc,[j[3] for j in J]))
    for (k,t,yes,_,a,kind),r in zip(J,R):
        if r=="syntax" or "E0308" in r or "E0277" in r: continue
        T+=1
        if (r=="ok")!=yes: bad+=1; print(n,k,"| text:",t[:130],"| rustc after L%d: %s"%(a,r))
print("claims tested",T,"mismatches",bad)
