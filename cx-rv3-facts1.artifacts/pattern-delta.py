"""Tabulate the CP38 release delta. Check every removed proof on its original edge."""
from read import *
import csv,re
B=Path(os.environ["RUNDIR"])/'big'
left,right,pairs=sys.argv[1:]
marks=collections.defaultdict(list)
for f,side,markid,body,kind,edge,mark,explain,brief in map(json.loads,(B/(pairs+'-witness.jsonl')).read_text().splitlines()):
    if side!='-' or not edge.startswith('Edge'):continue
    d=get(B/right/(f+'.z'))
    def failure(c):
        if isinstance(c,list):return any(map(failure,c))
        if not isinstance(c,dict):return False
        return "AssertFailure" in c or any(map(failure,c.values()))
    proofs=[r for r in d['audit']['internal'] if r['body']==body and r['fact']['kind']==kind and r["witness"]==edge and failure(r.get('cue'))]
    assert proofs,(f,body,kind,edge)
    marks[f].append((body,kind,edge,mark,explain,brief))
w=csv.writer(sys.stdout,delimiter='\t',lineterminator='\n')
w.writerow(['program','change','mark','before','after','brief before','brief after','reason'])
c=collections.Counter()
def panel(r):
 return {n.get("data-rv-id"):(n.get("data-tooltip-text",""),n.get("data-tooltip-brief","")) for n in ET.fromstring(r).iter() if n.get("data-rv-id")}
for base in ('','examples-','generated-'):
 for f in files(base+right):
    name=f.relative_to(B/(base+right))
    a,b=get(B/(base+left)/name),get(f)
    if [a[p]==b[p] for p in ('code_panel','timeline_panel')]==[True,True]:continue
    c['programs']+=1
    name=str(name)[:-2]
    for panel_name in ['code_panel','timeline_panel']:
        old,new=panel(a[panel_name]),panel(b[panel_name])
        for m in sorted(old.keys()|new.keys()):
            if old.get(m)==new.get(m):continue
            before=old.get(m,('',''))
            after=new.get(m,('',''))
            kind='edit'
            failures=[str(num)+" "+k+" "+e for num,k,e,key,x,y in marks[name] if key==m]
            if failures:
                why='assertion reporter only. Kept internally at '+', '.join(failures)
                if not after[0]:kind='removed' if m not in new else 'inactive'
            elif m not in new or m not in old:
                other,words=(new,before) if m not in new else (old,after)
                others=[n for n,y in other.items() if n.partition('#occ-')[0]==m.partition('#occ-')[0] and y==words]
                assert len(others)==1,(m,others)
                why='occurrence renumbered after removals, paired with '+others[0]
                kind='renumbered'
            elif 'Both borrows end' in after[0]:why='payload, formatting use and common end in execution order'
            elif 'String in ' in after[0]:why='name the payload type of the matched field and its borrow'
            elif "last direct use of" in after[0]:why='final use of a single immutable pattern definition'
            else:raise ValueError((name,m,before,after))
            w.writerow([name,kind,m,before[0],after[0],before[1],after[1],why])
            c[kind]+=1
print(c,'internal failures',sum(len(v) for v in marks.values()),file=sys.stderr)
