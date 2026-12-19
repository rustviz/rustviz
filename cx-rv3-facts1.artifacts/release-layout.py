"""Check dimensions on both panels and identify changed static declarations.
Measure the Book's actual browser hovers separately from book-words.py.
"""
import csv, re
from read import *
from collections import Counter

B = Path(os.environ["RUNDIR"])/"big"
before, after, dest = sys.argv[1:]
def directory(tag):
    return Path(os.environ.get("EARLIER_ROOT",B)) if tag==before else B
id8 = Path(__file__).with_name("cp26-widths.tsv")
archived = {x["program"]: x for x in csv.DictReader(id8.open(), delimiter="\t")}
seen = set()
books = {}
for tag in (before,after):
    totals = Counter()
    with (B/(dest+"-"+tag+"-book-hovers.tsv")).open("w") as stream:
        t = csv.writer(stream,delimiter="\t",lineterminator="\n")
        t.writerow(["figure","reached","Explain","Brief","Explain unique","Brief unique"])
        for f in sorted((directory(tag)/("hit-"+tag)/"book").glob("*.rs.z")):
            items=[x for _,x in get(f)["list"] if x.get("hit")]
            words=[[x["words"][s] for x in items] for s in (0,1)]
            counts=[sum(len(w.split()) for w in seq) for seq in (*words, *map(set, words))]
            totals.update(dict(figures=1,hits=len(items),explain=counts[0],brief=counts[1],
                               explain_once=counts[2],brief_once=counts[3]))
            t.writerow([f.name[:-2],len(items),*counts])
    print(tag,dict(totals))
    books[tag]=totals
assert books[after]["figures"] == books[before]["figures"] > 0
assert all(books[after][style] <= books[before][style] for style in ("explain","brief"))


def widths(d):
    def width(panel):
        return int(re.match(r'^\s*<svg\s+width="(\d+)px"',d[panel]).group(1))
    return width("timeline_panel"),width("code_panel"),int(d["height"])


def statics(d):
    root=ET.fromstring(d["timeline_panel"])
    labels=[]
    for record in d["audit"]["records"]:
        fact=record["fact"]
        if fact["kind"]!="StaticInit":continue
        nodes=[n for n in root.iter() if n.get("data-hash")==str(fact["hash"])]
        hdr,=[n for n in nodes if n.get("data-rv-kind")=="header"]
        dot,=[n for n in nodes if n.get("data-rv-kind")=="dot" and n.get("data-rv-id")==record["mark"]]
        name=fact["dest"]["name"]
        assert fact["dest"]["id"]==dict(local=0,projection=[])
        assert dot.get("cx")==hdr.get("x") and dot.get("data-rv-var")==hdr.get("data-rv-var")
        title=name+", "+("mutable" if fact["mutable"] else "immutable")+" static"
        assert all(html.unescape(hdr.get("data-tooltip-"+s,""))==title for s in ("text","brief"))
        assert record["explain"] and record["brief"]
        labels.append(name+" L"+dot.get("data-rv-line"))
    return labels


counts=Counter()
with (B/(dest+"-dimensions.tsv")).open("w") as output:
    tab=csv.writer(output,delimiter="\t",lineterminator="\n")
    tab.writerow(["suite","program","timeline px before","timeline px after","code px before","code px after",
                  "height before","height after","static declarations","reason for layout changes"])
    for r in csv.DictReader((B/(dest+"-programs.tsv")).open(),delimiter="\t"):
        f=r["program"]
        prefix=r["suite"]+"-" if r["suite"] in ("examples","generated") else ""
        a,z=(get(directory(tag)/(prefix+tag)/(f+".z")) for tag in (before,after))
        x,y=widths(a),widths(z)
        changed=a["code_panel"]!=z["code_panel"]
        assert changed == ("code" in r["flags"].split(", "))
        counts["changed programs"]+=1
        rows=[]
        why="Both panel sizes unchanged"
        if changed:
            rows=statics(z)
            assert rows and f in archived,(f,rows)
            old=archived[f]
            assert sorted(rows)==sorted(re.split(r"; |, ",old["static declarations"])),(f,rows,old)
            for place, ix in (("timeline",0),("code",1)):
                expected = tuple(int(old[s+" "+place+" px"]) for s in ("before","after"))
                assert (x[ix],y[ix])==expected,(f,x,y,expected)
                if x[ix]!=y[ix]:
                    counts[place+" width changed"]+=1
            seen.add(f)
            counts["changed source panels"]+=1
            counts["declarations"]+=len(rows)
            why="Link student static identifiers to the declaration columns and dots (I08)"
            if x[0]!=y[0]:
                why+=". Expand the timeline for the headers"
            if x[2]!=y[2]:
                assert y[2]>x[2] and (y[2]-x[2])%30==0,(f,x,y)
                why+=". Make room for the additional drawing rows"
                counts["taller"]+=1
        else:
            assert x==y
        tab.writerow([r["suite"],f,x[0],y[0],x[1],y[1],x[2],y[2],", ".join(rows),why])
print(dict(counts),"matched prior list",sorted(seen)==sorted(archived))
assert seen==set(archived)
