import os,sys,subprocess,collections,hashlib,re,json
from types import SimpleNamespace
from pathlib import Path
from concurrent.futures import ProcessPoolExecutor
from dataclasses import replace
sys.path.insert(0,"scripts")
import rv3_readback as rb
root=Path(os.getenv('B'))
rd=Path(os.getenv('R'))
rb.args=SimpleNamespace(view=root,work=root/'inspect',tests=Path('rustviz-plugin/tests'),combos=Path(os.getenv('F'))/'combos/programs',generated=root/'generated',examples=root/'examples')
rb.driver=hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
rb.sysroot=subprocess.check_output(["rustc","--print","sysroot"],text=True).strip()
def examine(pair):
    r,f=pair
    d=rb.Drawing(r,f)
    group=d.name.split('/')[0]
    if group not in ('book','combos','generated'):group='corpus'
    if r.name.startswith('examples'):group='examples'
    by={e.get('data-rv-id'):e for e in d.panel.iter() if e.get('data-rv-kind','') in ('line','branch_line')}
    seen=set();out=collections.Counter(); trials=[]
    for m in d.marks:
        if m.role not in ('line','branch_line'):continue
        e=by[m.id];st=e.get('data-rv-state','')
        out[st,"targets"]+=1
        key=(m.column,m.line,m.end,m.lane,st,m.binding)
        if key in seen:continue
        seen.add(key)
        b=m.binding
        leg=d.leg(m)
        out[st,'distinct']+=1
        if not b:out[st,'unresolved']+=1
        if m.lane and not leg:out[st,'no leg']+=1
        if not any(m.words):out[st,'silent']+=1
        if not m.line:out[st,'no line']+=1
        if st.endswith('_gray') or not b or not m.line or (m.lane and not leg):continue
        place=b.name+m.column[len(m.column.split('.')[0]):]
        if not re.fullmatch(r'(?:r#)?\w+(?:\.\w+)*',place):continue
        if not any(x>b.stop for x,z in d.inserts(m)):continue
        a=d.probe(m,b,place)
        out[st,a]+=1
        secondary=None
        if a=='ok' and st in ('partial_privilege','revoked_privilege') and not d.bodies[b.body]['vars'][b.local]['immutable_ref']:
            secondary=d.probe(m,b,place,'mut')
            out[st,"mut "+secondary]+=1
        trials.append((d.name,m.id,st,m.column,m.line,m.end,m.lane,b.body,b.local,b.start,a,secondary))
    out['totals','input']=1
    return group,out,trials
def main():
    suffix=sys.argv[1];modes=sys.argv[2:]
    rb.viewer=rb.digest(((rd/'base-src' if 'start' in modes or 'examples-n-start' in modes else Path('.')) / 'rustviz-lib/src/helpers.js').read_bytes())
    jobs=[(root/m,f) for m in modes for f in sorted((root/m).rglob('*.rs.z')) if re.search(os.environ.get('SELECT',''),str(f))]
    tot=collections.defaultdict(collections.Counter)
    allgroups=collections.Counter()
    with ProcessPoolExecutor(int(os.getenv('JOBS','4')),mp_context=rb.multiprocessing.get_context("fork")) as pool,open(root/(suffix+'.ndjson'),'w') as f:
        for i,(g,c,trials) in enumerate(pool.map(examine,jobs,chunksize=1)):
            tot[g].update(c);allgroups.update(c)
            for x in trials:print(json.dumps(x),file=f)
            if i%30==0:
                print(i,jobs[i][1].name,file=sys.stderr,flush=True)
                f.flush()
    tot['all']=allgroups
    for g,counts in tot.items():
        for st in sorted({k[0] for k in counts}):print(g,st,{k[1]:v for k,v in counts.items() if k[0]==st})
if __name__=='__main__':main()
