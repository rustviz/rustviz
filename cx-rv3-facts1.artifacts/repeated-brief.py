from read import *
import re
pat=re.compile(r"(?<!\w)([Mm]utable borrow of [^.]{1,40}(?:\.[\w*]+)* for [\w():]+) until return\.")
for tag in sys.argv[1:]:
 t=collections.Counter()
 for f in files("hit-"+tag):
    obs=get(f)
    for _,r in obs["list"]:
        s=r['words'][1]
        for m in pat.finditer(s):
            if m[1]+"." in s:
                t[str(f.name)]+=1
 print(tag,len(t),sum(t.values()),list(t.items())[:12])
