"""Exact duplicate-work check on the straight-line, repeated-if fixture."""
from pathlib import Path
import json,sys
d=Path(sys.argv[1])
log=(d/"phases").read_text().splitlines()
solves=[s.split(" solve ")[-1] for s in log if " solve " in s]
places,samples,rows,table_builds,queries,index_checks,definition_checks,visits,original_visits=json.loads(next(s[7:] for s in log if s.startswith("counts ")))
print(d.name,dict(places=places,samples=samples,row_lookups=rows,cell_tables=table_builds,point_queries=queries,
                  solves=solves,index_checks=index_checks,definition_checks=definition_checks,visits=visits,original_visits=original_visits),flush=True)
assert places>0 and samples>places and queries>=samples
assert (rows,table_builds,len(solves))==(samples,places,2), "repeated row selection, table construction or Polonius solve"
assert index_checks>0, "index differential did not run"
assert definition_checks>0 and 0<visits<original_visits, "fixed point differential did not run or work did not decrease"
