"""Corrupt one fact at a time in independent inputs. Never replace an expected outcome by the observed text."""
from pathlib import Path
import sys,os,copy
from dataclasses import replace
sys.path.insert(0,'scripts')
sys.path.insert(0,str(Path(__file__).parent))
from types import SimpleNamespace
import rv3_readback as rb
from rv3_ledger import Body,pointer_targets
from rv3_replacements import replacement,plain_drop
import hashlib
import collections
run=Path(os.environ['RUNDIR']); root=run/'big'
rb.args=SimpleNamespace(view=root,work=root/'inspect',tests=Path('rustviz-plugin/tests'),combos=run/'dirs/task/ref/combos/programs',generated=root/'generated',examples=root/'examples')
rb.driver=hashlib.sha256(Path('scripts/rv3_attachment_hir.rs').read_bytes()).digest()
rb.viewer=rb.digest(Path('rustviz-lib/src/helpers.js').read_bytes())
cache=root/sys.argv[1]
counts=collections.Counter()
names=['rv3_1969_review','get_mut_write_861','index_assign','write_through_element_ref','combos/rc_refcell_list_pop_via_mem_replace','combos/ed2024_let_chain_drops_refcell_before_else','combos/enum_match_scrutinee_holds_refcell_guard','place_without_column','combos/refcell_option_box_take_avoids_double_borrow','field_of_method_result_assign','refcell_deref_assign_move','static_mut_write']
for n in names:
 d=rb.Drawing(cache,cache/(n+'.rs.z'))
 observed=d.marks
 for raw in d.bodies.values():
    def proof():
        b=Body(d,raw,list(pointer_targets(d)))
        replacement(b,site)
        return b
    first=Body(d,raw,[])
    for site in first.kind['DropSite']:
        b=proof()
        if not b.reasons[site]:continue
        indices,citations,why=b.conclusions[b.reasons[site][0]]
        counts['matched']+=1
        run=plain_drop(b,site)
        view=citations[0][0]
        e=b.events[site]
        hit=d.marks[view]
        lhs=b.source(site,'span')
        print(d.name,raw['body'],site,e['at'],lhs,run,b.events[run]['runtime'],hit.hit,hit.id,hit.words)
        def check(tag):
            assert not proof().reasons[site],(d.name,site,tag)
            counts['rejected '+tag]+=1
        def final(tag,**kwargs):
            d.marks=[replace(h,**kwargs) if h is hit else h for h in observed]
            try:check(tag)
            finally:d.marks=observed
        for k in (0,1):
            for tag,src,dest in [('slot',lhs,lhs+'.other'),('predicate','drops' if k==0 else 'dropped','keeps' if k==0 else 'kept')]:
                pair=list(hit.words)
                pair[k]=pair[k].replace(src,dest)
                assert pair!=hit.words
                final(tag+' '+str(k),words=pair)
        final('hit',hit=None)
        final('line',line=hit.line+1)
        final('binding',binding=replace(hit.binding,local=9999))
        final('invented lane',lane='99999999.0')
        def change(tag,x,key,value):
            prev=x[key];x[key]=value
            try:check(tag)
            finally:x[key]=prev
        old=next(r for r in raw['events'] if r['at']==e['at'] and r['k']=='DropSite')
        change('not replacement',old,'replace',False)
        change('successor',old,'normal',[1234567,0])
        end=next(r for r in raw['runtime']if r['runtime']==b.events[run]['runtime'] and r['at']==e['at'])
        change('drop guard',end,'guard',{'flag':42})
        change('cleanup',end,'cleanup',True)
        change('wrong pointer',end,'place',dict(local=123456,projection=['deref']))
        x=next(r for r in raw['events'] if r['at']==e['normal'] and r['k']=='Move')
        change('operand',x,'place',dict(local=0,projection=[]))
        if end['pointer']:
            change('pointer definition',end['pointer']['path'][0],'op','Move')
print('controls',dict(counts))
assert counts['matched']==13
