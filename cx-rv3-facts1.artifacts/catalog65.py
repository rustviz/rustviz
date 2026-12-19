from read import *
from concurrent.futures import ProcessPoolExecutor
from collections import Counter
from pathlib import Path
import re
B=Path(os.environ['B'])
def sample(job):
 tag,file=job
 name=str(file.relative_to(B/tag))[:-2]
 data=get(file)
 s=Counter(files=1)
 examples=[]
 for row in data['audit']['records']:
    words=row['explain']
    k=None
    if "boxed trait object" in words or "a shared trait object reference" in words or "a mutable trait object reference"in words:
        k="dynamic"
    if "When the loop runs out of items," in words:
        k="loop"
    if k:
        s[k]+=1
        examples.append(dict(k=k,program=name,**{z:row[z]for z in ("body","arm","mark","id","witness","fact","explain","brief","cue")}))
 if examples:s["relevant"]+=1
 return s,examples
if __name__=="__main__":
 s=Counter()
 with ProcessPoolExecutor(4) as p:
    for item, rows in p.map(sample,[(tag,f)for tag in sys.argv[1:]for f in files(tag)],chunksize=5):
        s.update(item)
        for r in rows:print(json.dumps(r,ensure_ascii=False))
 print(s,file=sys.stderr)
