"""Check final serialized tooltip sentences, including joined proof fragments.
Whitespace separates words. Split at a full stop followed by whitespace or
a line break, leaving member projections such as p.0 intact."""
from read import *
import re
samples=collections.defaultdict(collections.Counter)
def median(counts):
    n=(sum(counts.values())+1)//2
    for length in sorted(counts):
        n-=counts[length]
        if n<=0:return length
def read_figure(f):
    d=get(f)
    for panel in ("timeline_panel","code_panel"):
        for n in ET.fromstring(d[panel]).iter():
            for style in ('text','brief'):
                tip=n.get("data-tooltip-"+style)
                if not tip:continue
                for s in re.split(r'(?<=\.)\s+|\n+',html.unescape(tip)):
                    k=len(s.split())
                    if not k:continue
                    samples[style][k]+=1
                    if f.parent.name=="book":samples["book "+style][k]+=1
                    if k>25:print(json.dumps([str(f.name),panel,n.get("data-rv-id"),style,k,s],ensure_ascii=False))
for mode in sys.argv[1:]:
    for f in files(mode):read_figure(f)
for key,c in sorted(samples.items()):
    print(key,"sentences",sum(c.values()),"median",median(c),"longest",max(c),"over 25",sum(n for k,n in c.items() if k>25),file=sys.stderr)
sys.exit(any(max(c)>25 for c in samples.values()))
