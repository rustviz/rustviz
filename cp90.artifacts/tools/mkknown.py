"""mkknown.py DRAWING.tsv ROUTES.tsv [-w]: known.tsv from the two full runs: gone lines off, counts as they are, new lines with a cause."""
import sys
from collections import Counter
from pathlib import Path
F=Path(__file__).resolve().parents[2]/'rustviz-lib/tests/page/known.tsv'
text=open(F).read().split('\n'); head=[l for l in text if l.startswith('#')]; K=[l.split('\t') for l in text if l and l[0]!='#']
rows=set()
for f in [a for a in sys.argv[1:] if a!='-w']:
    for l in list(open(f))[1:]: r,p,m,t=l.rstrip('\n').split('\t'); rows.add((r,p,m,t))
own={(r,p,m):(n,c) for r,p,m,n,c in K if p!='*'}; sh={(r,m):(n,c) for r,p,m,n,c in K if p=='*'}
NEW={ 'arrow-along-line':'leaves or arrives steeply, close beside the line of its own column','arrow-over-sign':None,
 'arrows-on-one-shaft':'more arrows between the same columns on one row than there are free tracks','arrow-through-dot':'its ways around the dot are taken by other arrows',
 'arrow-elsewhere':'a second end of a loan the model lists beside the graph\'s; goes with the one arrow list','borrow-unsaid':'an unnamed value is lent to a call, and no sign says so',
 'dots-on-one-spot':'a function on the row of another: both draw it','tick-in-the-way':'the tick stands on the side where an arrow leaves on the same row',
 'goes-unsaid':'one arm of a pattern test leaves on the row where the others go on, and the dot has no tick for it','triangle-missing':'the drop runs on the row of the brace, which the program has in the same row as the `continue`',
 'value-not-drawn':'a closure\'s own column stops on the row where the closure is made; what it holds after that isn\'t drawn','way-broken':'the whole has no value between a part\'s move and its new value, and no line stands for that',
 'way-impossible':'two ways share a row, and the line shows them one after the other','sign-covered':'a call sign beside a lane or a bracket: there is no free place on the row',
 'arrow-in-later-row':'the arrow needs more free rows than there are','arrow-end-loose':'?','lines-on-one-another':'a parameter and a closure\'s variable of one function in one place','triangle-false':'?','event-without-dot':'?','partly-wrong':'?','value-looks-gone':'?','dot-on-another-row':'?'}
EACH={
 ('triangle-missing','break_track'):'on this way `pair.0` is known to be `None`: decided, no triangle where nothing is left to drop',
 ('value-not-drawn','return_paths'):'the MIR has an instruction of this row before the call above moves the closure; it is gone when the row runs',
 ('value-not-drawn','arm_occurrences'):'inside the closure: its variable is drawn on the row of its own body only',
 ('value-not-drawn','closure_place'):'inside the closure the value is the closure\'s; it has no column there',
 ('way-impossible','break_with_value'):'the way out of the loop by the first `break` joins the line at the second `break`, before the loop\'s end (as break_join_boundaries_1966)',
 ('way-impossible','tooltip_jump'):'the lane of `break \'blk` stops waiting on a row that only the other way runs',
 ('way-impossible','ends_tests'):'`if let … && …`: the way where the pattern fails and the one where the condition fails share their first rows',
 ('goes-unsaid','review_guards'):'rustc moves the value on the row of the pattern, the drawing on the last row of the guard',
}
out=[];c=Counter();new=Counter()
for r,p,m,t in sorted(rows):
    if (r,p,m) in own: out.append((r,p,m,'1',own[(r,p,m)][1])); continue
    k=next((k for k in ((r,m),(r,'*')) if k in sh),None)
    if k: c[k]+=1; continue
    cause=next((v for (a,b),v in EACH.items() if a==r and b in p),None) or NEW.get(r) or '?'; new[(r,cause)]+=1; out.append((r,p,m,'1',cause))
for k,(n,cause) in sh.items():
    if n=='every' and c[k]: out.append((k[0],'*',k[1],n,cause))
    elif c[k]: out.append((k[0],'*',k[1],str(c[k]),cause))
out=sorted(set(out)); print(len(K),'->',len(out),'lines'); 
for k,n in new.items(): print(n,k)
if '-w' in sys.argv: open(F,'w').write('\n'.join(head+['\t'.join(o) for o in out])+'\n')
