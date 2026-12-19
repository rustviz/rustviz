"""Pair retained marks by identity and all geometric attributes even
when removing a cleanup-only dot renumbers later #occ marks. List all
word, reach, or element changes. Require a complete compiler account
of each silenced mark and a bijection for the rest of the drawing."""
from read import *
import re,csv,hashlib
from collections import Counter,defaultdict
from concurrent.futures import ProcessPoolExecutor
B=Path(os.environ["B"] if "B" in os.environ else os.environ["RUNDIR"]+"/big")
old,new=sys.argv[1:3]

def key(elem):
    attrs=dict(elem.attrib)
    for field in ['data-tooltip-text','data-tooltip-brief','data-rv-proofs']:
        attrs.pop(field,None)
    attrs["data-rv-id"]=re.sub(r'#occ-(\d+)-\d+$',r'#occ-\1',attrs["data-rv-id"])
    attrs["class"]=" ".join(v for v in attrs.get("class","").split() if v not in ["tooltip-trigger","fn-trigger"])
    return elem.tag,tuple(sorted(attrs.items()))

def index(doc,hits,*,shared=False):
    assert hashlib.sha256(doc['timeline_panel'].encode()).hexdigest()==hits['hash']
    raw=doc['audit']['records']
    svg=list(ET.fromstring(doc['timeline_panel']).iter())
    obs=dict(hits['list'])
    steps=defaultdict(list)
    for r in raw:
        assert r["panel"]=="timeline"
        i=r["node"]
        assert r["mark"]==svg[i].get("data-rv-id")
        steps[i].append(r)
    marks={}
    seen=Counter()
    places=[k for k,e in enumerate(svg) if e.get("data-rv-id")]
    def at_point(n):
        xy=(n.get('cx',n.get('x')),n.get('cy',n.get('y')))
        return xy+tuple(n.get(k) for k in ["data-hash","data-rv-var","data-rv-line"])
    def stored(n):
        return [html.unescape(n.get(k,"")) for k in ["data-tooltip-text","data-tooltip-brief"]]
    def interleaved(dot, call):
        # A marked insertion before an interior dot event. Recover both
        # original streams, require the exact proof IDs in both panels,
        # and account for both styles in the actual Chromium reading.
        a,z=steps[dot],steps[call]
        plan=svg[call].get("data-rv-before","").split()
        before=[int(t) for t in plan if t.isdecimal()]
        if not a or not z or len(z)!=len(before):
            return
        for idx,records in ((dot,a),(call,z)):
            tags=svg[idx].get("data-rv-proofs","").split()
            if [str(q["id"])for q in records]!=[x.split(":")[0]for x in tags]:
                return
            if [" ".join(q[s]for q in records)for s in ("explain","brief")]!=stored(svg[idx]):
                return
        order=[]
        i=0
        for q in a:
            while i<len(z) and before[i]==q["id"]:
                order.append((z[i],True))
                i+=1
            order.append((q,False))
        if i!=len(z):
            return
        split=lambda v:re.split(r"(?<=\.)\s+|\n+",v)
        styles=[]
        for s in ("explain","brief"):
            done=split(" ".join(q[s]for q in a))
            parts=[]
            for q,inserted in order:
                if not inserted:parts.append(q[s]);continue
                parts.extend(t for t in split(q[s]) if t not in done)
            styles.append(" ".join(parts))
        return styles,[q for q,_ in order]
    def receipts(i,e,hit):
        if stored(e)==hit["words"] and steps[i]:return steps[i]
        if (shared and e.get("data-rv-kind")=="dot" and not steps[i]
                and e.get("data-rv-event")=="branch_join" and stored(e)==["",""]
                and e.get("cx") and e.get("cy") and e.get("data-hash") and hit.get("hit")):
            # The reverse layering also occurs. A bare join in front
            # of the populated circle carries the exact move text.
            def transforms(n):
                return [q.get("transform")for q in svg if q.get("transform")and n in q.iter()]
            behind=[j for j in places if j<i and steps[j]
                    and svg[j].get("data-rv-kind")=="dot" and at_point(svg[j])==at_point(e)
                    and transforms(svg[j])==transforms(e) and stored(svg[j])==hit["words"]]
            if len(behind)==1:return steps[behind[0]]
        if shared and not hit.get("hit") and type(hit.get("over")) is int:
            # Coincident branch joins can have two logical rows on
            # the very same pixel. A hidden blank dot gets the
            # foreground's text, but never credit it as a new hit.
            visible=places[hit["over"]]
            peer=svg[visible]
            if (stored(e)==["",""] and not steps[i] and steps[visible]
                    and e.get("data-rv-kind")==peer.get("data-rv-kind")=="dot"
                    and e.get("cx") and e.get("cy") and e.get("data-hash")
                    and at_point(e)[:-1]==at_point(peer)[:-1] and stored(peer)==hit["words"]):
                return steps[visible]
        # The viewer can give a coincident call and dot one shared
        # hover. "over" is an occlusion test, not a proof reference.
        result=[]
        for pos in places:
            q=svg[pos]
            if (q is e or {q.get("data-rv-kind"),e.get("data-rv-kind")}!={"dot","call"}
                    or at_point(q)!=at_point(e)):continue
            dot,call=(i,pos) if e.get("data-rv-kind")=="dot" else (pos,i)
            joined=[" ".join(w for w in pair if w) for pair in zip(stored(svg[dot]),stored(svg[call]),strict=True)]
            before=[" ".join(w for w in pair if w) for pair in zip(stored(svg[call]),stored(svg[dot]),strict=True)]
            def distinct(a,b):
                split=lambda v: re.split(r'(?<=\.)\s+|\n+',v)
                seen=split(a)
                return " ".join([a]+[s for s in split(b) if s not in seen]).strip()
            trimmed=[distinct(a,b) for a,b in zip(stored(svg[dot]),stored(svg[call]),strict=True)]
            if hit["words"]==stored(q):result.append(steps[pos])
            elif joined==hit["words"]:result.append(steps[dot]+steps[call])
            elif before==hit["words"]:result.append(steps[call]+steps[dot])
            elif (shared or sys.argv[3:]==["assertion"]) and hit["words"]==trimmed:
                result.append(steps[dot]+steps[call])
            elif shared and (exact:=interleaved(dot,call)) and exact[0]==hit["words"]:
                result.append(exact[1])
            elif ((shared or sys.argv[3:]==["assertion"]) and hit["words"]==[before[0],joined[1]]
                  and stored(svg[dot])[0].startswith("The immutable borrow of ")
                  and (stored(svg[call])[0].startswith("Rust borrows ") or
                       (shared and re.match(r"\w+ borrows \S+ immutably\. \w+’s result goes to ",
                                            stored(svg[call])[0])))):
                # helpers.js places this call before the interval end
                # in Explain only. Both styles contain both pieces.
                result.append(steps[dot]+steps[call])
            elif shared and hit["words"]==[joined[0],before[1]]:
                # The relay "The result of len goes to push" has a
                # different subject in Brief. helpers.js moves only
                # that style, on a verified shared call/loan site.
                d,c=svg[dot],svg[call]
                key="data-rv-"
                loan=d.get(key+"loan","")
                label=d.get(key+"label") or d.get(key+"var")
                site=set(c.get(key+"from-site","").split())
                issue=c.get(key+"effect","")
                both=d.get(key+"effect","").split()
                pair=re.fullmatch(r"(\w+) borrows (.+) immutably\. The result of (\w+) goes to (\w+)\.",stored(c)[0])
                if not (label and loan.isdigit() and loan==c.get(key+"loan")
                        and (c.get(key+"label") or c.get(key+"var"))==label
                        and d.get(key+"proofs") and c.get(key+"proofs")
                        and site and site<=set(d.get(key+"site","").split())
                        and re.fullmatch(r"Borrow@bb\d+\[\d+\]/loan"+loan,issue)
                        and issue in both and len(both)==2
                        and any(t.startswith("BorrowEnd@") and t.endswith("/loan"+loan) for t in both)
                        and pair and pair[1]==pair[3] and pair[2]==label):
                    continue
                if (stored(c)[1]==f"Immutable borrow of {label} for {pair[1]}. {pair[1]}’s result goes to {pair[4]}."
                        and stored(d)==[f"The immutable borrow of {label} ends when {pair[1]} returns.",
                                        f"The immutable borrow of {label} ends on return from {pair[1]}."]):
                    result.append(steps[dot]+steps[call])
        assert len(result)==1 and result[0],(i,hit,len(result),stored(e))
        return result[0]
    j=-1
    for i,e in enumerate(svg):
        mark=e.get("data-rv-id")
        if not mark:continue
        j+=1
        if j in obs:
            hit=obs.pop(j)
            assert hit["id"]==mark,(j,mark,hit)
            proof=receipts(i,e,hit)
            words=hit["words"]
            reached=bool(hit.get("hit"))
        else:
            assert not (e.get("data-tooltip-text") or e.get("data-tooltip-brief")) and not steps[i]
            words=['',''];reached=False;proof=[]
        k=key(e)
        seen[k]+=1
        marks[k,seen[k]]=dict(id=mark,at=i,slot=j,hit=int(reached),words=words,proof=proof)
    assert not obs
    return marks

def proof(r,records):
    if r["fact"]["kind"]=="Caption":
        if related:=r["fact"]["label"].get("Related"):
            r=records[related['original']]
    return r

def retire(p,docs,facts):
    runs=[]
    for raw in p["proof"]:
        r=proof(raw,docs[0]["audit"]["records"])
        same=[q for q in docs[1]["audit"]["internal"] if q['body']==r['body'] and
                q['witness']==r['witness'] and q['fact']==r['fact']]
        assert same,(p["id"],r['witness'],r['fact']['kind'])
        bb=list(map(int,re.findall(r"bb(\d+)\[",r['witness'])))
        b=facts[r["body"]]["blocks"]
        if any(x.get("rule")=="C6" for x in same):
            assert bb and any(b[i]["cleanup"] for i in bb)
            why="unwind cleanup"
        else:
            assert any("AssertFailure" in str(x['cue']) for x in same),same
            assert bb and any(b[i].get('failure_macro') in ('assert_eq_macro','assert_ne_macro') for i in bb)
            why="generated comparison reporter"
        runs.append(f"b{r['body']} {r['witness']} {r['fact']['kind']} {why}")
    return " | ".join(runs)

def failure_proof(r,docs,facts):
    """Only a failed plain assertion. Its success effects must stay."""
    assert any(q['body']==r['body'] and q['witness']==r['witness'] and q['fact']==r['fact']
               and q['cue']==r['cue'] and "AssertFailure" in str(q['cue']) and q['route']==r['route']
               for q in docs[1]["audit"]["internal"]),(r["body"],r["witness"],r["fact"]["kind"])
    raw=facts[r["body"]]
    blocks=raw["blocks"]
    source,fail=map(int,re.findall(r"bb(\d+)\[",r["arm"]))
    assert [fail,0] in blocks[source]["targets"] and blocks[source]["otherwise"]!=fail
    kind=r['fact']['kind']
    if kind=="Drop":
        assert r['fact']['temporary'] and not r['fact']['exit']
        at=[int(i) for i in re.findall(r'\d+',r["witness"])]
        assert at[0]==fail
        def at_drop(k):
            event,=[e for e in raw["events"] if e["k"]=="DropSite" and e["at"]==blocks[k]["end"]]
            assert event["place"]==r["fact"]["place"]["id"] and event["glue"] and event["drop_live"]
            return event
        success=at_drop(blocks[source]["otherwise"])
        end=at_drop(fail)
        assert end["at"]==at and success["normal"]!=end["normal"]
        target=end["normal"][0]
    else:
        assert kind in ("DirectLimit","End")
        assert r["witness"]==f'Edge(bb{source}[{blocks[source]["end"][1]}], bb{fail}[0])'
        target=fail
    stop=blocks[target]
    assert stop["failure_macro"]=="assert_macro" and stop["panic_target"] in ("Panic","PanicFmt","PanicDisplay")
    assert not stop["cleanup"] and not any(not blocks[k]["cleanup"] for k,_ in stop["targets"])
    return f'b{r["body"]} {r["witness"]} {kind} to bb{target} {stop["callee"]}'

def failed_assertion(p,docs,facts):
    return " | ".join(failure_proof(proof(q,docs[0]["audit"]["records"]),docs,facts) for q in p["proof"])

def one(args):
    prefix,name=args
    suite=prefix[:-1] or (name.parts[0] if name.parts[0] in ('book','combos') else "corpus")
    tags=[prefix+x for x in [old,new]]
    hits=[get(B/("hit-"+s)/name) for s in tags]
    stats=Counter({(suite,"inputs"):1})
    if hits[0]['hash']==hits[1]['hash']:
        assert hits[0]["list"]==hits[1]["list"]
        return stats,[]
    docs=[get(B/s/name) for s in tags]
    assert docs[0]['code_panel']==docs[1]['code_panel']
    pairs=[]
    A,C=[index(d,h) for d,h in zip(docs,hits,strict=True)]
    assert [k for k in A if k in C]==list(C),(str(name),list(C.keys()-A.keys())[:1])
    facts=None
    for k,l in A.items():
        r=C.get(k)
        if r and (l['hit'],l["words"],l["id"])==(r["hit"],r["words"],r["id"]):continue
        if not r or l["words"][0] and not r["words"][0]:
            kind='removed generated mark' if not r else 'silenced'
            assert l["proof"]
            if facts is None:
                facts={q['body']:q for q in map(json.loads,zlib.decompress((B/tags[1]/name.with_suffix('.rustc')).read_bytes()).splitlines())}
            why=(failed_assertion if sys.argv[3:]==["assertion"] else retire)(l,docs,facts)
        elif l["words"]==r["words"]:
            kind='renumbered' if l['hit']==r['hit'] else "reach only"
            why="earlier mark removed"
        else:
            kind='new wording' if not l["words"][0] else "words"
            why=", ".join(sorted({x["fact"]["kind"] for x in l["proof"]+r["proof"]}))
        stats[suite,kind]+=1
        if r and l['hit']!=r['hit']:stats[suite,"reach loss" if l['hit'] else "reach gain"]+=1
        if not r and l['hit']:stats[suite,"reached removal"]+=1
        pairs.append([suite,str(name)[:-2],kind,l["at"],l["id"],l["hit"],r["at"] if r else "",r["id"] if r else "",r["hit"] if r else "",why,*l["words"],*(r["words"] if r else ("",""))])
    if pairs:stats[suite,"programs with differences"]+=1
    return stats,pairs

if __name__=="__main__":
    jobs=[]
    out=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    out.writerow("suite program change old_node old_id old_hit node id hit reason old_explain old_brief explain brief".split())
    for prefix in ("","examples-","generated-"):
        a,b=[[p.relative_to(B/(prefix+s)) for p in files(prefix+s)] for s in [old,new]]
        assert a==b and a
        jobs.extend((prefix,name) for name in a)
    counts=Counter()
    with ProcessPoolExecutor(int(os.getenv("JOBS",3))) as pool:
        for st,rows in pool.map(one,jobs,chunksize=4):
            counts.update(st)
            out.writerows(rows)
    print(counts,file=sys.stderr)
