"""Place identities on headers and in claims vs the original source.

The checker here reads the unmodified rustc dump, the source file and
the mark IDs on a completed page. No product HIR or name lookup.
"""
import json,gzip,os,re,sys
from concurrent.futures import ProcessPoolExecutor
from collections import Counter,defaultdict
from pathlib import Path

digits = "₀₁₂₃₄₅₆₇₈₉"


def names(x):
    if isinstance(x,dict):
        if "text" in x and "place" in x:
            yield x
        else:
            for v in x.values():
                yield from names(v)
    if isinstance(x,list):
        for y in x:
            yield from names(y)


def capture_heading(var, p):
    """Rebuild a capture header from rustc's debug field and HIR projections.
    Fields implicitly dereference their base. Explicit dereferences left
    over after the fields are part of the displayed place.
    """
    if not var.get("captures"):
        return
    matched = [d for d in var.get("names", []) if d["place"] == p]
    if len(matched) != 1:
        return
    fields = [e["field"] for e in p["projection"] if isinstance(e, dict) and "field" in e]
    if not fields:
        return
    up = var["captures"][fields[0]]
    name = up["place"].lstrip("*")
    assert name.split(".")[0] == up["root"]
    path = up["path"]
    last_field = max((i for i, step in enumerate(path) if isinstance(step, dict) and "field" in step), default=-1)
    rest = [step for step in path[last_field + 1:] if step not in ("opaque", "unwrap")]
    if not rest:
        return
    expected = name
    if len(rest) > 1 and set(rest) == {"deref"} and not up["reference"]:
        expected = "what " + name + " transitively points to"
    else:
        for step in rest:
            assert step in ("deref", "box")
            expected = "the value inside " + expected if step == "box" else "what " + expected + " points to"
    return name, expected


def positions(raw,src,name,p):
    v = raw["vars"][p["local"]]
    for x in v.get("names",[]):
        if x['place']['projection']:
            # The closure argument has one debug entry per captured
            # field. Check both its full id and the original path.
            q=x['place']
            if q['projection']!=p['projection'][:len(q['projection'])]:
                continue
            ident,*fields=name.split(".")
            # A field of a captured object can be a separate column.
            # Require the prefix represented by this debug place and
            # validate the complete path against the user's source.
            # MIR debug identifiers omit the raw-identifier prefix.
            # Remove it for that *one* comparison. Keep every r# in
            # the full source-path and binding checks below.
            debug=[piece.removeprefix("r#") for piece in [ident,*fields]]
            if not any("__".join(debug[:i+1])==x["name"] for i in range(len(fields)+1)):
                continue
            a,b=x['source']['span']
            if not re.search(r"(?<!\w)"+re.escape(ident)+r"(?!\w)",src[a:b].decode(errors="replace")):
                continue
            if fields:
                lo,hi=v['source']['callsite']
                body=src[lo:hi].decode(errors='replace')
                access=r"(?<!\w)"+r"\s*\.\s*".join(map(re.escape,[ident]+fields))+r"(?!\w)"
                if not re.search(access,body):
                    continue
            return a,b
        if x["name"] != name:
            continue
        for field in (x["source"],v["source"],v.get("pattern")):
            if not field or field["macros"]:
                continue
            if field["lowering"]:
                # The desugared function argument has the user's own
                # span even though rustc has added an Async context.
                if not (v['arg'] and v['user'] and v['source']==x['source']==field and
                        field['lowering']==['Desugaring(Async)'] and
                        field['span']==field['callsite']):
                    continue
            a,b = field["span"]
            tokens = src[a:b].decode(errors="replace")
            if re.fullmatch(r"(?:(?:ref|mut)\s+|&\s*|'\w+\s+)*(?:r#)?"+re.escape(name),tokens.strip()):
                return a,b
    if v["static"]:
        for k in ("source",):
            a,b=v[k]["callsite"]
            if name in src[a:b].decode(errors="replace"):
                return a,b
    return None


def dereference(raw,src,p,label,display,headers):
    """Prove a name for **t when rustc introduced t = &r to coerce &r to &T."""
    if not label or p['projection']!=['deref','deref']:
        return None
    l=p['local']
    v=raw['vars'][l]
    if not v['ref'] or v['arg'] or v['user'] or v['guard_ref'] or v.get('names'):
        return None
    t=dict(local=l,projection=[])
    stores=[e for e in raw['events'] if e['k']=='Assignment' and e['place']==t]
    if len(stores)!=1 or stores[0]['op']!='Ref':
        return None
    loans=[e for e in raw['loans'] if e['store']==t and e['at']==stores[0]['at']]
    if len(loans)!=1:
        return None
    referent=loans[0]['place']
    j=referent['local']
    if referent['projection'] or not raw['vars'][j]['ref']:
        return None
    if not positions(raw,src,label,referent):
        return None
    ident=headers.get((raw['body'],j))
    if not ident or display!='what '+ident+' points to':
        return None
    reads=[e for e in raw['events'] if e['k'] in ('Borrow','Reservation','Move','Copy')
           and e['place']['local']==l]
    if len(reads)!=1 or reads[0]['k'] not in ('Borrow','Reservation') or reads[0]['place']!=p:
        return None
    return loans[0],reads[0]


def one(pair):
    base,k,file=pair
    src=Path(file).read_bytes()
    q=json.load(gzip.open(base/"pages"/(k+".json.gz")))
    checks=q["checks"]
    bodies={b["body"]:b for b in checks["rustc"]}
    marks=checks["marks"]
    count=Counter()
    review=[]
    labels={}
    columns=[]
    for mid,j in marks["elements"]:
        m=marks["list"][j]
        if m["kind"]!="Header" or "Column" not in m["on"]:
            continue
        c=m["on"]["Column"]
        b=c["body"]
        p=c["places"][0]
        label=c["label"]
        if label.startswith("the temporary "):
            count["temporary column"]+=1
            continue
        if not p["projection"]:
            labels[b,p["local"]]=label
        projected = capture_heading(bodies[b]["vars"][p["local"]], p)
        if projected:
            ident, expected = projected
            assert re.sub("[₀-₉]+", "", label) == expected and expected != ident, (k,mid,label,expected)
            label = ident
            count["capture dereference"] += 1
        columns.append((mid,b,p,label))
    seen={}
    def run(kind,mid,b,p,label,display):
        l=p["local"]
        v=bodies[b]["vars"][l]
        capture=any(d['place']['projection'] for d in v.get('names',[]))
        ident=label if capture else label.split(".")[0]
        plain=re.sub("[₀-₉]+","",ident).removeprefix("r#")
        x=(b,l,plain,repr(p["projection"]) if capture else "")
        if x not in seen:
            seen[x]=positions(bodies[b],src,plain,p)
        if not seen[x] and kind=='claim' and dereference(bodies[b],src,p,plain,display,labels):
            count["dereference span"]+=1
            for pt,who,text in ((dict(p,projection=['deref']),plain,display),
                                (p,plain+'__unknown',display),(p,plain,display+'₂')):
                assert not dereference(bodies[b],src,pt,who,text,labels),(b,mid,pt,who,text)
                count["dereference planted"]+=1
        elif not seen[x]:
            review.append((kind+" span",mid,b,l,label,display,v.get("source")))
        else:
            count[kind+" span"]+=1
            if positions(bodies[b],src,"__planted_"+plain,p) is None:
                count[kind+" planted"]+=1
            else:
                raise AssertionError((k,mid))
        if kind=="claim":
            header=labels.get((b,l))
            if header and display:
                stem=re.escape(plain)
                match=re.search(r"(?<!\w)(?:r#)?"+stem+r"[₀-₉]*(?!\w)",display)
                if match:
                    if match[0].removeprefix("r#")!=header.removeprefix("r#"):
                        review.append(("other column",mid,b,l,label,display,header))
                    else:
                        count["column"]+=1
                        if match[0].removeprefix("r#")!=header.removeprefix("r#")+"₂":
                            count["column planted"]+=1
    for mid,b,p,label in columns:
        run("header",mid,b,p,label,None)
    for mid,j in marks["elements"]:
        m=marks["list"][j]
        for record in q["claims"][mid]:
            for n in names(record["claim"]):
                if n.get("var") and n["text"]!="the caller":
                    run("claim",mid,m["body"],n["place"],n["var"],n["text"])
                else:
                    count["special"]+=1
    return k,dict(count),review


if __name__=="__main__":
    base = Path(sys.argv[1])
    paths = json.load(open(base / "sources.json"))
    rows={}
    stats=defaultdict(Counter)
    errors=defaultdict(Counter)
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for k,n,review in pool.map(one,((base,k,paths[k]) for k in sorted(paths)),chunksize=10):
            if review:
                rows[k]=review
            for tag,v in n.items():stats[tag][k]=v
            for tag,*_ in review:errors[tag][k]+=1
    def metrics(a):
        return {key:[v.total(),len(v)] for key,v in a.items()}
    summary=dict(files=len(paths),counts=metrics(stats),review=metrics(errors))
    print(base.name,"written names",summary)
    (base/"written-names.json").write_text(json.dumps(summary,indent=2)+"\n")
    (base/"written-names.json.gz").write_bytes(gzip.compress(json.dumps(rows,ensure_ascii=False).encode(),mtime=0))
