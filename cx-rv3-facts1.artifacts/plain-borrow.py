"""Keep compiler terminology out of the tooltip text in both panels."""
from read import *
from concurrent.futures import ProcessPoolExecutor
import multiprocessing,re

bad=re.compile(r"\b(?:reserv(?:e(?:d|s)?|ing|ations?)|becomes active|activates?|activated"
               r"|prepares? (?:an? (?:\w+ ){0,2}(?:re)?borrow|to (?:re)?borrow)"
               r"|(?:re)?borrow prepared)\b",re.I)

def observe(f):
    stats=collections.Counter(files=1)
    rows=[]
    data=get(f)
    for panel in ("code_panel","timeline_panel"):
        for n in ET.fromstring(data[panel]).iter():
            for attr in ("text","brief"):
                text=html.unescape(n.get("data-tooltip-"+attr,""))
                if not text:
                    continue
                stats[attr]+=1
                if bad.search(text):
                    stats[attr+" banned"]+=1
                    rows.append([str(f.relative_to(base)),panel,n.get("data-rv-id",""),attr,text])
    return stats,rows

base=Path(os.environ["RUNDIR"])/"big"
for case in ["reserves","reserved","reserving","becomes active","activated",
             "prepares a mutable borrow","prepare a mutable reborrow",
             "prepares to borrow","Mutable borrow prepared"]:
    assert bad.search(case)
total=collections.Counter()
with ProcessPoolExecutor(int(os.getenv("JOBS",3)),mp_context=multiprocessing.get_context("fork"))as pool:
    for tag in sys.argv[1:]:
        part=collections.Counter()
        for stats,rows in pool.map(observe,files(tag),chunksize=7):
            part+=stats
            for row in rows:
                print(*row,sep="\t")
        print(tag,dict(part),file=sys.stderr)
        assert part["files"] and part["text"] and part["brief"]
        total+=part
print("all",dict(total),file=sys.stderr)
assert total["files"] and not (total["text banned"]+total["brief banned"])
