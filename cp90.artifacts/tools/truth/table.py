# table.py OUT-DIR : contradictions.tsv (each sentence once per mark place) and by-cause.md, from out/*.tsv
import sys,os,re,collections,glob
T=os.environ["TMPDIR"]; O=sys.argv[1]; os.makedirs(O,exist_ok=True)
fs={os.path.basename(p)[:-3]:p for s in glob.glob(T+"/sets/*.txt") for p in open(s).read().split()}
SETS=[("c2",["c2"]),("Book",["book"]),("learner",["lr0","lr1","lr2"]),("q",["q0","q1","q2","q3"]),("m",["m0","m1","m2","m3"]),("n",["n0","n1","n2","n3"])]
# (sentence number, cause, form, words of the sentence, rustc's answer)
R=[
("13","\"until it returns\", but the borrow goes on in the result","lend",r"until it returns",r"goes on behind|keeps the borrow"),
("13","\"its result keeps this borrow until f returns\", but it goes on behind f","lend",r"until \S+ returns",r"goes on behind"),
("14","\"Indexing/iter borrows a for x\", but x gets a copy (or nothing) of it","going",r" for ",r""),
("14","the for loop \"until it ends\", but it is kept behind the loop","lend",r"until it ends",r""),
("14","\"The guard borrows x\": rustc's code only reads or copies x","lend",r"^The guard",r""),
("13","told of a call that doesn't get this borrow, or on a row where it isn't made","lend",r"until it returns|until \S+ returns",r"doesn't get|makes no borrow"),
("14","another end of the borrow than rustc's","lend",r"until L|keeps this borrow",r"still in force|over already"),
("3","a holder left out","borrowed",r"",r"isn't named"),
("3","a holder that no longer has it","borrowed",r"",r"isn't used any more"),
("3","\"Until Lx\" on a line that leads out earlier","limit",r"^Until",r"ends on"),
("3, 15","a borrow told on a way that doesn't have it","borrowed|borrows|limit|closure|oneof",r"",r""),
("17","\"the borrow ends here\", but it is still in force","ends",r"",r"still in force|used again"),
("21","\"goes out of scope\" on the row of the last expression: rustc's end is the `}` below","scope",r"",r"scope ends on"),
("21","\"goes out of scope\" without a condition, where a way goes on","scope",r"",r"goes on from"),
("23","\"If it still had its old one\", but it has one on every way","oldmaybe",r"",r""),
("24","\"moved on Lx\": another line","notdropped|itsmoved|before",r"",r"moved out on"),
("22","\"is dropped\" / \"what is left\": true of some ways only, or of none","dropped|rest|stillmaybe|leftmaybe",r"",r""),
("8","`v[0] = …`: \"v gets a Vec\"","newvalue",r"gets a Vec",r""),
("8","\"s gets … from f\" on the row of another value (labelled block)","result",r"",r"it comes from"),
("20","\"This line changes x\" on the arrow of a row that changes nothing","changes",r"",r""),
]
rows=[]
for g,ss in SETS:
    for s in ss:
        if not os.path.exists(f"{T}/out/{s}.tsv"): continue
        for l in open(f"{T}/out/{s}.tsv").read().split("\n")[1:]:
            r=l.split("\t")
            if len(r)>8 and r[2]=="contradicted":
                for n,(num,cause,form,said,why) in enumerate(R):
                    if re.fullmatch(form,r[4]) and re.search(said,r[7]) and re.search(why,r[8]): break
                else: n,num,cause=99,"?","single cases"
                rows.append((n,num,cause,g,r[0],r[1],r[7],r[8]))
with open(O+"/contradictions.tsv","w") as f:
    f.write("sentence no.\tcause\tset\tprogram\tmark\tsentence\trustc\n")
    for x in sorted(rows): f.write("\t".join(x[1:])+"\n")
size=lambda p: sum(1 for l in open(fs[p.split("/")[-1]]) if l.strip())
by=collections.defaultdict(list)
for x in rows: by[x[:3]].append(x)
names=[g for g,_ in SETS]
print("| no. | what is wrong | "+" | ".join(names)+" | smallest program | the page says | rustc |\n|---|---|"+"---|"*len(names)+"---|---|---|")
tot=collections.Counter()
for k in sorted(by,key=lambda k:-len({(x[4],x[6],x[5].split(":")[0]) for x in by[k]})):
    c=[]
    for g in names:
        xs={(x[4],x[6],x[5].split(":")[0]) for x in by[k] if x[3]==g}; c.append(f"{len(xs)} / {len({x[0] for x in xs})}" if xs else "–"); tot[g]+=len(xs)
    e=min(by[k],key=lambda x:(size(x[4]),x[4]))
    m=re.search(r"@(?:b\d+_p\d+@)?(L[\d-]+)",e[5]); at=e[5].split("@")[0]
    print(f"| {k[1]} | {k[2]} | {' | '.join(c)} | `{e[4].split('/')[-1]}` {m[1]}, {at} | {e[6]} | {e[7]} |")
print("| | **all** | "+" | ".join(f"**{tot[g]}**" for g in names)+" | | | |")
