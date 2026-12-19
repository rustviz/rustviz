import sys
from observe_case import *
import rv3_receiver_order as rs
from rv3_paths import written_row
mids=set()
for l in (Path(os.environ["A"])/"phase64-anchors.tsv").read_text().splitlines()[1:]:
 _,pr,bi,q,at,targets=l.split("\t")
 mid=int(targets.split('|')[1].split()[0])
 if (pr,mid) in mids: continue
 mids.add((pr,mid))
 f=base/sys.argv[1];d=rb.Drawing(f,f/(pr+".z"))
 b=Body(d,d.bodies[int(bi)],list(pointer_targets(d)))
 print(pr,mid)
 for i in b.kind["Reservation"]:
  if d.marks[mid].binding.local!=b.events[i]["place"]["local"]:continue
  ph=rs.reservation(b,i)
  if not ph or not rs.same_loan(b,b.events[i]):
   print(i,'no ph',bool(ph),'same',rs.same_loan(b,b.events[i]));continue
  inputs=rs.steps(b,ph)
  t=next((t for t in b.participants[b.events[i]["place"]["local"]]if t.target==mid),None)
  print(i,'ph',ph.cuts(),ph.end,'row',written_row(b,i),'same',rs.same_row(b,i),'steps',[(a[0],a[1].function,a[-1]) for a in inputs or ()],'target',t is not None,'overlay',t and rs.overlay(b,t))
  if t and inputs:
   need=rs.clauses(b,ph,inputs,t)
   print('clauses',bool(need), need and rs.match(b,t,need[1:3]))
   print(t.m.words[0])
