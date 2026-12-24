"""Prove that the silent geometry checks reject a false state or an
unlabelled event. Change only the copy of the actual page in memory.
"""
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import json,gzip,os,sys
from pathlib import Path
import xml.etree.ElementTree as ET
sys.path.insert(0,str(Path(__file__).parent))
from svg_audit import audit

def one(f):
    d=json.load(gzip.open(f))
    marks=d['checks']['marks']
    ids=dict(marks['elements'])
    tree=ET.fromstring(d['timeline_panel'])
    trials=Counter()
    def test(issue,mutation=None):
        tag=mutation or issue
        trials[tag]+=1
        if 'bad.'+issue not in audit(d)[0]:trials['missed '+tag]+=1
    if any('Guard' in s['claim'] for cs in d['claims'].values() for s in cs):
        # A guard text at a dot needs a real compiler operation on
        # the protected place. Change the evidence, leaving words intact.
        guards=[r for m in marks['list'] if m['kind']=='Dot'
                for _,part in m['reason']['parts'] for r in part['causes']
                if 'Access' in r['fact'] and 'Guard' in r['data'].get('State',{}).get('Here',{})]
        if guards:
            x=guards[0]['data']['State']['Here']['Guard']['what']
            here=x['place']
            x['place']=dict(here,local=-1)
            test('non-event-dot','guard on a different place')
            x['place']=here
            actual=[]
            for body in d['checks']['rustc']:
                for row in body['events']:
                    if row['k']=='FakeLoan':
                        actual.append(row)
                        row['k']='Borrow'
            test('non-event-dot','guard without FakeLoan')
            for row in actual:row['k']='FakeLoan'

    for el in tree.iter():
        k=el.get('data-rv-kind')
        if k not in ('dot','bracket'):continue
        mid=el.get('data-rv-id')
        claims=d['claims'][mid]
        if k=='dot' and claims:
            if not trials['silent-dot']:
                d['claims'][mid]=[]
                test('silent-dot')
                d['claims'][mid]=claims
            if trials['untyped-junction']:continue
            original=d['timeline_panel']
            text=el.get('data-tooltip-text')
            el.set('data-tooltip-text','')
            d['timeline_panel']=ET.tostring(tree,encoding='unicode')
            test('dot-without-tooltip')
            el.set('data-tooltip-text',text)
            d['timeline_panel']=original
            mark=marks['list'][ids[mid]]
            parts=mark['reason']['parts']
            why={'fact':{'Junction':{'change':'Fork','slot':0,'node':0}},
                 'data':{'Junction':{'incoming':1,'outgoing':2}}}
            mark['reason']['parts']=[[parts[0][0],{'causes':[why]}]]
            d['claims'][mid]=[]
            test('junction-dot')
            test('non-event-dot')
            test('silent-hover')
            geom=why['data']
            assert 'Junction' in geom
            why['data']={'State':'Elsewhere'}
            test('untyped-junction')
            why['data']=geom
            out=geom['Junction']
            a,c=out['incoming'],out['outgoing']
            out['incoming']=out['outgoing']=0
            test('wrong-junction')
            out['incoming'],out['outgoing']=a,c
            d['claims'][mid]=[{'claim':'OtherPathBeside'}]
            test('junction-state')
            d['claims'][mid]=claims
            mark['reason']['parts']=parts
            continue
        if claims:continue
        [(b,part)]=marks['list'][ids[mid]]['reason']['parts']
        [why]=part['causes']
        if k=='bracket' and not trials['bracket-pointer']:
            inside=why['data']['State']['Inside']
            table=next(w for w in d['checks']['witnesses'] if w['body']==b)
            assert inside['below'] not in table['gaps']
            table['gaps'].append(inside['below'])
            test('silent-over-statement')
            table['gaps'].pop()
            [path]=el
            style=path.get('style')
            path.set('style','pointer-events: stroke')
            original=d['timeline_panel']
            d['timeline_panel']=ET.tostring(tree,encoding='unicode')
            test('bracket-pointer')
            path.set('style',style)
            d['timeline_panel']=original
    return trials

if __name__=='__main__':
    root=Path(sys.argv[1])
    count=Counter()
    with ProcessPoolExecutor(int(os.environ['STEVEDORE_THREADS'])) as pool:
        for c in pool.map(one,sorted((root/'pages').glob('*.json.gz')),chunksize=6):count.update(c)
    stats=dict(count)
    stats['missed']=sum(n for k,n in count.items() if k.startswith('missed '))
    print(root.name,'geometry mutations, one per eligible file and kind',stats)
    (root/'geometry-trials.json').write_text(json.dumps(stats,sort_keys=True,indent=2)+'\n')
    assert stats['missed']==0
