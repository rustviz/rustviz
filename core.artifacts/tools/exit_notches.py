"""Count every expression sharing a notch and separate written exits.
Counts are by body and dot. A notch on a separate tick speaks for the
corresponding exit. This records candidates for review, not an oracle
for all drops. Replacements may be common to all ways before a split.
"""

from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import json, sys, os, gzip


def scan(f):
    p = json.load(gzip.open(f))
    c = p["checks"]
    s = Counter()
    out = []
    for mid, i in c["marks"]["elements"]:
        m = c["marks"]["list"][i]
        if m["kind"] != "Dot":
            continue
        for b, r in m["reason"]["parts"]:
            exits = defaultdict(list)
            old = []
            for z in r["causes"]:
                if z["fact"] in r.get("omitted", []):
                    continue
                ev = z["data"].get("Event")
                if not ev:
                    continue
                w = ev["what"]
                effect = 0
                if "Leaves" in w:
                    answer = w["Leaves"]["then"]
                    if "Dropped" in answer:
                        effect = 2
                    elif answer == "IfPresent":
                        effect = 1
                elif "Destruction" in w:
                    d = w["Destruction"]
                    v = d.get("Old", d.get("Part"))
                    effect = 1 if v["frequency"] == "Conditional" else 2
                    if "Old" in d:
                        if ev["may"] and effect == 1:
                            continue
                        old.append([z["fact"], ev["may"], effect])
                        continue
                else:
                    continue
                exits[z.get("jump")].append(
                    [
                        z["fact"],
                        z.get("piece"),
                        ev["when"],
                        min(effect, 1 if ev["may"] else 2),
                    ]
                )
            if not exits and not old:
                continue
            s["dots"] += 1
            if old:
                s["old"] += 1
            if exits:
                s["leave"] += 1
            if exits and old:
                s["both"] += 1
            if len(exits) < 2:
                continue
            s["distinct exits"] += 1
            states = [max(k[-1] for k in group) for group in exits.values()]
            why = (
                "uniform"
                if min(states) == max(states)
                else ("some certain" if max(states) == 2 else "some possible")
            )
            s[why] += 1
            tick = any(k[2] for group in exits.values() for k in group)
            s[why + (" when" if tick else " together")] += 1
            out.append(
                dict(
                    mid=mid,
                    b=b,
                    why=why,
                    tick=tick,
                    exits=list(exits.items()),
                    old=old,
                    falls=m["falls"],
                )
            )
    return s, out


if __name__ == "__main__":
    for d in map(Path, sys.argv[1:]):
        stats = Counter()
        rows = {}
        with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
            files = sorted((d / "pages").glob("*.json.gz"))
            for f, (s, r) in zip(
                files, pool.map(scan, files, chunksize=9), strict=True
            ):
                stats.update(s)
                if r:
                    rows[f.name[:-8]] = r
        print(d, len(files), stats, flush=True)
        (d / "exit-notches.json").write_text(
            json.dumps(dict(stats=stats, cases=rows), indent=1) + "\n"
        )
