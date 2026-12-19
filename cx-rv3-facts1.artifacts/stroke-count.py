"""Count issues, unique interval marks and programs independently for each suite."""
import json,os,sys,collections
from pathlib import Path
for tag in sys.argv[1:]:
    base=Path(os.environ['RUNDIR'])/'big'/tag
    numbers=json.loads(base.with_suffix('.stats').read_bytes())
    rows=[json.loads(line) for line in base.with_suffix('.jsonl').open()]
    print(tag,len(rows),'issues')
    for suite in ['all',*numbers]:
        sums=collections.Counter()
        for part,summary in numbers.items():
            if suite in ('all',part):sums.update(summary)
        def suite_key(name):
            d=name.split('/')[0]
            if d=='generated':return "generated" if name.startswith("generated/seed") else "focused"
            if d in ("book","combos"):return d
            return "corpus"
        issues=[r for r in rows if suite in ('all',suite_key(r["file"]))]
        variants=[r for r in issues if 'variant' in r['issue']]
        print(suite,sums['figures'],'figures',sum(n for k,n in sums.items()if k.startswith('shapes ')),'shapes',
              sum(n for k,n in sums.items() if k.startswith('interval ')),'intervals',
              len(issues),'issues',len({x['file']for x in issues}),'affected',
              sums['certain variant exits'],'certain samples',len(variants),'variant issues',
              len({(x["file"],x["mark"])for x in variants}),'marks',len(set(x["file"]for x in variants)),'programs')
    print(collections.Counter(x['issue']for x in rows))
