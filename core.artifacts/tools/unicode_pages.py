"""Compare columns, moves, source spellings, and linked pieces for equivalent identifiers.

Only the controlled variants are normalized. Keep the original byte and
character ranges when reading the actual code panel and hover pieces.
"""
import sys,json,gzip
from collections import Counter
from pathlib import Path
from unicodedata import normalize
from xml.etree.ElementTree import fromstring
from copy import deepcopy


def canon(s):
    return normalize("NFC",s)


def extract(doc,source):
    s={}
    lines=source.splitlines()
    s["columns"]=[]
    s["words"]=[]
    s["marks"]=[]
    s["claims"]=doc["claims"]
    for m in doc["checks"]["marks"]["list"]:
        kind=m["kind"]
        if kind=="Header":
            s["columns"].append(m["on"]["Column"])
        if isinstance(kind,dict) and "CodeWord" in kind:
            w=kind["CodeWord"]
            raw=lines[m["rows"][0]-1].encode()
            token=raw[w["from"]:w["to"]].decode()
            endpoint=deepcopy(m["on"])
            if "Column" in endpoint:
                # Unlike the header, this label is the exact spelling at
                # this occurrence. Check those bytes before comparing NFC.
                assert endpoint["Column"]["label"]==token
                endpoint["Column"]["label"]=canon(token)
            s["words"].append([endpoint,m["rows"],canon(token)])
        else:
            s["marks"].append([kind,m["on"],m["rows"],m.get("to")])
    code=fromstring(doc["code_panel"])
    shown={}
    s["highlights"]=[]
    for node in code.iter():
        if not node.get("data-rv-line"):continue
        row=int(node.get("data-rv-line"))
        raw="".join(node.itertext())
        gutter=next(x for x in node if x.get("class")=="line-number")
        shown[row]=raw[len(node.text or "")+len(gutter.text):]
        for word in node.iter():
            if word.get("data-hash") is not None:
                s["highlights"].append([row,word.get("data-hash"),canon("".join(word.itertext()))])
    s["altered source"]=[i for i,x in enumerate(lines,1) if shown.get(i)!=x+" "]
    s["hovers"]={}
    for node in fromstring(doc["timeline_panel"]).iter():
        if not node.get("data-rv-details"):continue
        details=json.loads(node.get("data-rv-details"))
        details["pieces"]=[[[n,canon(shown[n][l:r])] for n,l,r in piece] for piece in details["pieces"]]
        mid=node.get("data-rv-id")
        assert mid not in s["hovers"]
        s["hovers"][mid]=details
    return s


def compare(a,b):
    return [key for key in a if a[key]!=b[key]]


def run(root):
    docs={}
    counts=Counter()
    for key,src in sorted(json.load(open(root/"sources.json")).items()):
        page=json.load(gzip.open(root/"pages"/(key+".json.gz")))
        docs[key]=extract(page,Path(src).read_text())
    ref=docs["nfc"]
    assert len(docs)>=4 and not ref["altered source"]
    diffs={}
    for name,observed in docs.items():
        differences=compare(ref,observed)
        print(name,len(observed["columns"]),len(observed["words"]),len(observed["marks"]),len(observed["hovers"]),differences,flush=True)
        if differences:
            diffs[name]={k:[len(ref[k]),len(observed[k])] for k in differences}
        counts.update({k:len(v) for k,v in observed.items()})
        for k in ("columns","words","marks","highlights","claims","hovers"):
            bad=deepcopy(observed)
            if isinstance(bad[k],dict):bad[k].pop(next(iter(bad[k])))
            else:bad[k].pop()
            assert compare(observed,bad)==[k]
            counts["refused omission"]+=1
        bad=deepcopy(observed)
        i,j=[j for j,(_,_,word) in enumerate(bad["highlights"]) if word in ("á","à")][-2:] if name=="nfc" else (0,1)
        if name=="nfc":
            x,y=bad["highlights"][i],bad["highlights"][j]
            assert x[2]!=y[2] and x[1]!=y[1]
            x[1],y[1]=y[1],x[1]
            assert compare(observed,bad)==["highlights"]
            counts["refused swapped binding"]+=1
    (root/"unicode.json").write_text(json.dumps(dict(counts=counts,differences=diffs),indent=1,ensure_ascii=False)+"\n")
    return bool(diffs)

if __name__=="__main__":sys.exit(run(Path(sys.argv[1])))
