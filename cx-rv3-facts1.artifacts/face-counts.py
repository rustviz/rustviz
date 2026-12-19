import json, sys, os
from pathlib import Path
from collections import Counter

for tag in sys.argv[1:]:
    B = Path(os.environ["RUNDIR"]) / "big"
    data = json.loads((B / (tag+".stats")).read_text())
    rows = (B/(tag+".jsonl")).read_text().splitlines()
    print(tag, len(rows), "findings")
    data["all"] = sum(map(Counter, data.values()), Counter())
    for suite, g in sorted(data.items()):
        unread = g.get("unread", 0)
        assert unread + sum(n for k, n in g.items() if k.startswith("read ")) == g["sentences"]
        print(suite, g["figures"], "figures", g["pointer targets"], "reachable",
              g["joined targets"], "observations", g["sentences"], "units", unread, "unread",
              g["figures with findings"], "flagged")
