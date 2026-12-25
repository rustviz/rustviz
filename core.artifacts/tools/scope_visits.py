"""Find exit claims with no binding definition before this particular jump.

For each mark, read the body and places of all contributing scope events,
including the individual effects in a coalesced dot. Reconstruct both
ordinary and checked predecessor lists from raw rustc blocks. No shared
StorageDead is allowed to supply the value for another entrance. Report
declarations without initializers for separate review, since they introduce
names even on paths without stores.
"""
from collections import Counter, defaultdict
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip
import json
import os
import sys


class Reach:
    def __init__(self, body):
        self.args = {i for i,v in enumerate(body["vars"]) if v["arg"]}
        self.before = [defaultdict(list), defaultdict(list)]
        self.stores = defaultdict(list)
        for block in body["blocks"]:
            if block["cleanup"]:
                continue
            for pred, key in zip(self.before, ["targets", "checked_targets"]):
                for dest, _ in block[key]:
                    pred[dest].append(tuple(block["end"]))
        for e in body["events"]:
            if e["k"] not in ("ScopeEnd","Assignment","CallResult","Parameter","YieldResult"):
                continue
            if "place" in e and not e["place"]["projection"]:
                b, r = e["at"]
                self.stores[e["place"]["local"],b].append((r,e["k"]))
        self.cache = {}

    def definitions(self, subject, start, graph):
        if subject in self.args:
            return ["input"]
        key = (subject, tuple(start), graph)
        if key in self.cache:
            return self.cache[key]
        todo = [tuple(start)]
        seen, places = set(), set()
        while todo:
            b, r = todo.pop()
            if (b,r) in seen:
                continue
            seen.add((b,r))
            action = max((p for p in self.stores.get((subject,b),()) if p[0] <= r
                          and (p[1] != "ScopeEnd" or (b,p[0]) != tuple(start))), default=None)
            if action:
                if action[1] != "ScopeEnd":
                    places.add((b,action[0]))
                continue
            todo.extend(self.before[graph].get(b,()))
        self.cache[key] = sorted(places)
        return self.cache[key]


def inspect(file):
    data = json.load(gzip.open(file))
    checks = data["checks"]
    raw = {t["body"]: t for t in checks["rustc"]}
    locs = {w["body"]: w["locations"] for w in checks["witnesses"]}
    marks = checks["marks"]
    counts, issues, table = Counter(), [], {}
    for mid, i in marks["elements"]:
        mark = marks["list"][i]
        here = []
        for body, part in mark["reason"]["parts"]:
            for c in part["causes"]:
                end = c["data"].get("Event", {}).get("what", {}).get("Leaves")
                if end and end["what"].get("place"):
                    here.append((body,c,end))
        if not here:
            continue
        counts["exit marks"] += 1
        counts["marks with jump"] += int(any(c.get("jump") is not None for _,c,_ in here))
        for body, c, end in here:
            place = end["what"]["place"]
            var = place["local"]
            jump = c.get("jump")
            node = c["at"]
            if body not in table:
                table[body] = Reach(raw[body])
            scope = table[body]
            at = locs[body][node]
            target = locs[body][jump] if jump is not None else at
            kind = next(iter(c["fact"]))
            counts["causes"] += 1
            counts[kind] += 1
            counts["with jump"] += int(jump is not None)
            counts["of part"] += int(end["part"] is not None)
            actual = [scope.definitions(var, target, g) for g in (0,1)]
            if all(actual):
                counts["definition reaches visit"] += 1
                continue
            merged = [scope.definitions(var, at, g) for g in (0,1)]
            why = "ordinary only" if actual[0] else "checked only" if actual[1] else (
                  "other entrance" if any(merged) else "no assignment")
            counts[why] += 1
            v = raw[body]["vars"][var]
            issues.append(dict(mark=mid, body=body, fn=raw[body]["name"], slot=var,
                               reason=why, kind=kind, name=end["what"]["text"], part=end["part"],
                               at=at, visit=target, jump=jump, on_path=actual,
                               at_instruction=merged, source=v.get("source")))
    return file.name[:-8], counts, issues


def scan(root, dest):
    dest.mkdir(exist_ok=True,parents=True)
    counts, pages, issues = Counter(), Counter(), {}
    inputs = sorted((root/"pages").glob("*.json.gz"))
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for tag, numbers, found in pool.map(inspect,inputs,chunksize=12):
            counts.update(numbers)
            pages.update(k for k,v in numbers.items() if v)
            if found:
                issues[tag] = found
    summary = dict(files=len(inputs), counts=counts, programs=pages, review=len(issues))
    print(root, counts, len(issues), "for review",flush=True)
    (dest/"scope-visits.json").write_text(json.dumps(summary, indent=1, sort_keys=True)+"\n")
    with gzip.GzipFile(dest/"scope-visits.issues.json.gz","wb",mtime=0) as f:
        f.write(json.dumps(issues,ensure_ascii=False,separators=(",",":")).encode())


if __name__ == "__main__":
    scan(*map(Path,sys.argv[1:]))
