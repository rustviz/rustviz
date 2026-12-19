"""Locate potentially displaced ends. Producer diagnostic only, no ledger credit."""
from read import *
from observe_case import rb
import csv,re,multiprocessing
from concurrent.futures import ProcessPoolExecutor
base=Path(os.environ['B'] if os.environ.get('B') else os.environ['RUNDIR']+'/big')

def investigate(item):
    tag,f=item
    name=str(f.relative_to(base/tag))[:-2]
    d=get(f)
    phys=rb.rows(ET.fromstring(d['code_panel']),rb.source_of(name).read_bytes())[0]
    timeline=list(ET.fromstring(d['timeline_panel']).iter())
    bodies={b["body"]:b for b in map(json.loads,zlib.decompress(f.with_suffix('.rustc').read_bytes()).splitlines())}
    values=collections.Counter(figures=1);items=[]
    for record in d['audit']['records']:
        if record['panel']!='timeline':continue
        fact=record['fact']
        if fact['kind']=='Caption' and 'Related' in fact['label']:
            parent=d['audit']['records'][fact['label']['Related']['original']]
            fact=parent['fact']
        else:parent=record
        if fact['kind']!='End':continue
        values['ends']+=1
        b=bodies[parent['body']]
        node=timeline[record['node']]
        line=phys.get(int(node.get('data-rv-line','0')))
        issue=fact['loan']['issue']
        at=re.search(r'bb\d+\[\d+\]',parent['witness'])[0]
        lo=b['sites'][issue]
        hi=b['sites'][at]
        cause=None
        if not line:cause='unmapped'
        elif line<lo['line']:cause='before issue'
        elif line<hi['line']:cause='before end'
        elif line>hi['line']:cause='after end'
        if cause:
            values[cause]+=1
            block=b['blocks'][int(at.split('[')[0][2:])]
            items.append((tag,name,record['id'],record['body'],record['mark'],parent['home'],node.get('data-rv-leg',''),issue,lo['line'],at,hi['line'],line,cause,int(bool(lo['macros'])),int(bool(hi['macros'])),int(bool(block.get('switch'))),record['explain'],record['brief']))
    return values,items

if __name__=="__main__":
    w=csv.writer(sys.stdout,delimiter="\t",lineterminator="\n")
    w.writerow("set file id body mark home lane issue source end actual row cause issue_macro end_macro switch explain brief".split())
    stats=collections.Counter()
    fileset=[(tag,f)for tag in sys.argv[1:] for f in files(tag)]
    with ProcessPoolExecutor(int(os.environ.get('JOBS',4)),mp_context=multiprocessing.get_context("fork")) as pool:
        for v,it in pool.map(investigate,fileset,chunksize=4):
            stats.update(v)
            w.writerows(it)
    print(stats,file=sys.stderr)
