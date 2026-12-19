"""Compare token byte spans to an independent SAX pass over the whole
visible string. Record the two coordinates of every former discrepancy.
"""
from collections import Counter, defaultdict
from pathlib import Path
from xml.parsers import expat
from xml.etree import ElementTree as ET
from concurrent.futures import ProcessPoolExecutor
import json, zlib, os, sys
from observe_case import rb, base

def panel_lines(panel):
    rows = {}
    depth = 0
    active = 0
    skip = False
    text = ""
    tokens = []
    def start(tag, attrs):
        nonlocal depth, active, skip, text, tokens, ident
        depth += 1
        if attrs.get("data-rv-kind") == "code_line":
            assert not active
            active = depth
            ident = int(attrs["data-rv-line"])
            text = ""
            tokens = []
        elif active and depth == active + 1:
            skip = attrs.get("class") == "line-number"
            if not skip:
                key = attrs.get("hash") if attrs.get("class")=="fn" else attrs.get("data-hash")
                tokens.append([key,len(text),None])
    def data(chars):
        nonlocal text
        if active and not skip:
            text += chars
    def stop(tag):
        nonlocal active, skip, depth
        if active:
            if depth == active:
                rows[ident] = (text,tokens)
                active = 0
            elif depth == active+1:
                if not skip:
                    tokens[-1][2] = len(text)
                skip = False
        depth -= 1
    ident = None
    parser = expat.ParserCreate()
    parser.StartElementHandler = start
    parser.CharacterDataHandler = data
    parser.EndElementHandler = stop
    parser.Parse(panel,True)
    return rows

def audit(job):
    tag, name, fixed = job
    src=rb.source_of(name).read_bytes()
    panel=json.loads(zlib.decompress((base/tag/(name+".z")).read_bytes()))["code_panel"]
    physical,found,offsets=rb.rows(ET.fromstring(panel),src)
    original=src.decode().splitlines(keepends=True)
    totals=Counter(figures=1)
    bad=[]
    uneven=[]
    expected=defaultdict(set)
    for ident,(printed,tokens) in panel_lines(panel).items():
        row=physical.get(ident)
        if not row:
            totals["unmatched"]+=1
            continue
        line=original[row-1]
        totals["mapped"]+=1
        equal=line.strip()==printed.strip()
        if not equal:
            uneven.append([tag,name,row,printed,line,[k for k,*_ in tokens if k]])
            totals["unequal"]+=1
        else:
            totals["equal"]+=1
        cursor=0
        def offset(i):
            return offsets[row-1]+len(line[:i].encode())
        for key,x,y in tokens:
            word=printed[x:y].strip()
            if not word:
                continue
            old=line.find(word,cursor)
            if old>=0:
                cursor=old+len(word)
            if not key:
                continue
            if not equal:
                totals["tokens other"]+=1
                if old>=0:
                    expected[key].add((offset(old),offset(cursor)))
                continue
            totals["tokens exact"]+=1
            before=printed[:x]+printed[x:y][:len(printed[x:y])-len(printed[x:y].lstrip())]
            here=len(before.lstrip())+len(line)-len(line.lstrip())
            pair=offset(here),offset(here+len(word))
            assert src[slice(*pair)].decode()==word
            prior=(offset(old),offset(cursor)) if old>=0 else None
            if pair!=prior:
                totals["shifted"]+=1
                if name.startswith("book/"):
                    totals["book shifts"]+=1
                if name.startswith("combos/"):
                    totals["combo shifts"]+=1
                bad.append([tag,name,row,word,key,prior,pair,line.rstrip()])
            if fixed or prior:
                expected[key].add(pair if fixed else prior)
    assert dict(expected)==dict(found),(name,sorted((k,p)for k,v in expected.items()for p in v-found.get(k,set()))[:3])
    if bad:
        totals["affected"]+=1
    return tag,totals,bad,uneven

if __name__=="__main__":
    fixed=sys.argv[1]=="after"
    assert fixed or sys.argv[1]=="before"
    out=base/sys.argv[2]
    jobs=[(t,str(f.relative_to(base/t))[:-2],fixed) for t in sys.argv[3:] for f in sorted((base/t).rglob("*.rs.z"))]
    assert jobs
    counts=defaultdict(Counter)
    with out.with_suffix(".jsonl").open("w") as changes,out.with_suffix(".other").open("w") as other,ProcessPoolExecutor(int(os.getenv("JOBS",2))) as pool:
        for tag,stats,bad,uneven in pool.map(audit,jobs,chunksize=8):
            counts[tag].update(stats)
            for data in bad:
                print(json.dumps(data,ensure_ascii=False),file=changes)
            for data in uneven:
                print(json.dumps(data,ensure_ascii=False),file=other)
    for tag,stats in counts.items():
        print(tag,stats)
