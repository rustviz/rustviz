"""Before assigning any credit, examine the rendered statements and
identify the usable compiler evidence. Does not load the producer log."""
from observe_case import *
import csv
import re
from rv3_calls import call
from rv3_link_captured import environment
from rv3_captures import closure_at
from rv3_contact import column, resolved_use, on_site
from rv3_results import parameter
from rv3_transfers import using
from rv3_arguments import sole
from rv3_paths import outcomes, loc
from rv3_observe import statement
from rv3_words import clauses
from read import files,get

out=csv.writer(sys.stdout, delimiter="\t",lineterminator="\n")
out.writerow("suite file element mark hit line role binding stage test matched body event field flags info words".split())
for pre in ("","examples-","generated-"):
    tag=pre+sys.argv[1]
    for path in files("hit-"+tag):
        file=path.relative_to(base/("hit-"+tag))
        counts["files"]+=1
        if not any("the captured " in x or "nothing left to drop from" in x
                for _,row in get(path)['list'] for x in row["words"]):
            continue
        d=rb.Drawing(base/tag,base/tag/file)
        target=list(pointer_targets(d))
        readers=[]
        for raw in d.bodies.values():
            if raw["kind"]!="Closure":continue
            b=Body(d,raw,target)
            captures=list(environment(b))
            readers.append((b,captures))
        for i,m in enumerate(d.marks):
            for part in clauses(m.words[0]):
                cue,word=statement(part)
                match=re.fullmatch(r"(move|copy) from the captured (\S+) to (.+)\.",word)
                if match:
                    if match[3]=="the return value":stage="return"
                    else:stage="pass"
                elif re.match("nothing is left to drop from the captured ",word):stage="empty"
                elif re.search("when the captured ",cue,re.I):stage="test"
                else:continue
                counts[stage]+=1
                opts=[]
                for b,fields in readers:
                    for field in fields:
                        if field.binding!=m.binding:continue
                        flags=[]
                        if m.role!="dot":flags.append("role")
                        if m.lane:flags.append("lane")
                        if d.chosen.get(m.handle)!=m.binding:flags.append("chosen")
                        if not column(field.parent,field.binding.local,m):flags.append("label")
                        for j in b.users[1]:
                            e=b.events[j]
                            if e["k"]!="DropSite" and (e["k"] not in ("Move","Copy") or e["place"]!=field.place):
                                continue
                            if (stage=="empty")!=(e["k"]=="DropSite") or b.blocks[e["at"][0]]["cleanup"]:continue
                            more=flags.copy()
                            if not on_site(b,j,m):more.append("row")
                            if e["k"]!="DropSite" and not resolved_use(field.parent,field.binding.local,b.site(j)["span"],True):more.append("use")
                            if tuple(b.site(j)["span"]) not in d.tokens[m.handle]:more.append("token")
                            seq=[e["k"],loc(e["at"])]
                            st=only(b.peers(e["at"],"Assignment"))
                            consuming=sole(b,st) if st is not None else None
                            if consuming is not None and (c:=call(b,consuming)):
                                seq.extend([st,consuming,c.function,parameter(c,b.events[consuming]["ordinal"])])
                            opts.append((b.body,j,field.place["projection"],",".join(more)or"ok",seq))
                if not opts:opts=[("-","-","-","absent","-")]
                for rec in opts:
                    counts[stage,rec[3]]+=1
                    out.writerow([pre or "normal",str(file)[:-2],i,m.id,bool(m.hit),m.line,m.role,m.binding,stage,cue,len(opts),*rec,part])
print(counts,file=sys.stderr)
