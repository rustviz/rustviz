from pathlib import Path
import os,sys,collections,zlib,json,re
import xml.etree.ElementTree as ET
B = Path(os.environ["RUNDIR"])/"big"
group = collections.Counter()
first={}
for tag in sys.argv[1:]:
    root=B/tag
    for f in sorted(root.rglob("*.rs.z")):
        doc=json.loads(zlib.decompress(f.read_bytes()))
        for el in ET.fromstring(doc['timeline_panel']).iter():
            val=el.get('data-tooltip-text','')
            matches=re.findall(r"(?:When (?:neither loop|one loop|both loops|one iterator).*?, |After both (?:iterators|loops).*?, |(?:When | and )no item arrives[^,]{0,72}, )",val)
            for m in matches:
                name=str(f.relative_to(root))[:-2]
                cat="book" if name.startswith("book/") else "combos" if name.startswith("combos/") else "gen" if name.startswith("generated/")else"corp"
                group[cat,m]+=1
                first.setdefault((cat,m),(name,el.get("data-rv-id")))
                print(name,el.get("data-rv-id"),m,val,el.get("data-tooltip-brief"),sep="\t")
for k,n in group.most_common():print(n,k,*first[k],file=sys.stderr)
