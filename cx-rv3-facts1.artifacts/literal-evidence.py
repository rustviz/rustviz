from read import *
p = Path(os.environ["RUNDIR"])/"big"
tag=sys.argv[1]
for d,n,rows in [
 (tag,'scrutinee_literal_temps_954',[33,34]),
 (tag,'struct_reassign_from_self_1508',[74,81,88,95]),
 (tag,'edition2024/progen_1906_1127_remaining_01',[11]),
 ('literal-'+tag+'-root','generated/places',[6,10,11,12]),
 ('literal-'+tag+'-root','generated/arms',[5,8]),
 ('literal-'+tag+'-root','generated/slots',[6,10])]:
 if not (p/d/(n+'.rs.rustc')).exists():continue
 print(n)
 for r in map(json.loads,zlib.decompress((p/d/(n+'.rs.rustc')).read_bytes()).splitlines()):
  for j,e in enumerate(r["events"]):
    at="bb%d[%d]"%tuple(e["at"])
    l=r['sites'][at]['line']
    if r['blocks'][e['at'][0]]["cleanup"] or l not in rows or e['k'] not in ('Move','Assignment','CallResult','DropSite') or r['sites'][at]['macros']:continue
    print(r['body'],j,l,at,e['k'],str(e['place']),e.get('type','-'),e.get('op','-'),e.get('ordinal','-'),e.get('move_out','-'),e.get('aggregate')or e.get('callee')or '-',sep="\t")
