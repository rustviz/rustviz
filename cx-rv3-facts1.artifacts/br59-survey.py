from read import *
import re
from collections import Counter
c=Counter()
for ver in sys.argv[1:]:
 for file in files(ver):
    d=get(file)
    panel=d['timeline_panel']
    if 'When the assignment to ' not in panel:continue
    for x in ET.fromstring(panel).iter():
        w=x.get("data-tooltip-text","")
        if "When the assignment to " not in w:continue
        print(file.relative_to(file.parents[len(file.parts)-list(file.parts).index(ver)-2]),x.get("data-rv-kind"),x.get("data-rv-line"),x.get("data-rv-leg"),w[:176],sep="\t")
        c[w]+=1
print(c,file=sys.stderr)
