"""Screen every hover. Later check the candidates against each rustc place,
span and actual normal successor before attributing a replacement."""
from read import *
from collections import Counter
import csv
sys.path.insert(0,"scripts")
from rv3_words import replacement_issues
b=Path(os.environ["RUNDIR"])/"big"
w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
counts=Counter()
for prefix in ("","examples-","generated-"):
 tag="hit-"+prefix+sys.argv[1]
 for f in files(tag):
    name=str(f.relative_to(b/tag))[:-2]
    counts['files']+=1
    for i,m in get(f)['list']:
        counts['marks']+=1
        for style,text in enumerate(m['words']):
            for kind,place in replacement_issues(text):
                w.writerow((name,i,m['id'],int(bool(m.get('hit'))),style,kind,place,text))
                counts[kind]+=1
print(counts,file=sys.stderr)
