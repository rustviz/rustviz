"""Select complete readings for review, including replacements at old witnesses."""
import sys,os,gzip,json
from pathlib import Path
B=Path(os.environ['B'])
for row in map(json.loads,gzip.open(B/(sys.argv[1]+'-lost.jsonl.gz'))):
    if row['status'] in ('same reading','each prior proof quoted','no prior tooltip'):continue
    print(json.dumps(row,ensure_ascii=False))
