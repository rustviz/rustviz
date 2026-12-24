"""Check the complete input of a previous strict run, in order, before reusing it.

Given two folders from pages.py and an output directory, retranslate all
claims from the second. Require equality of the program list and of every
compressed checker input in the first. Refuse to reuse any changed result.
"""

from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import gzip, hashlib, json, os, sys

sys.path.insert(0, str(Path(__file__).parent))
import translate

old, new, out = map(Path, sys.argv[1:4])


def convert(name):
    path = name + ".json.gz"
    before, after = Counter(), Counter()
    with gzip.open(new / "pages" / path) as f:
        doc = translate.translate(json.load(f), before, after)
    data = json.dumps(doc, ensure_ascii=False, separators=(",", ":")).encode()
    wire = gzip.compress(data, compresslevel=1, mtime=0)
    assert (old / "translated" / path).read_bytes() == wire, name
    (new / "translated" / path).write_bytes(wire)
    return name, before, after, hashlib.sha256(wire).digest()


if __name__ == "__main__":
    programs = json.loads((new / "sources.json").read_text())
    assert programs == json.loads((old / "sources.json").read_text())
    assert set(programs) == {
        p.name[:-8] for p in (old / "translated").glob("*.json.gz")
    }
    (new / "translated").mkdir(exist_ok=True)
    digest = hashlib.sha256()
    before, after = Counter(), Counter()
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool:
        for name, a, b, hashed in pool.map(convert, sorted(programs), chunksize=10):
            digest.update(name.encode() + b"\0" + hashed)
            before.update(a)
            after.update(b)
    counts = dict(
        programs=len(programs),
        before=before,
        after=after,
        originals=sum(before.values()),
        translated=sum(after.values()),
    )
    assert counts == json.loads((old / "translation.json").read_text())
    (new / "translation.json").write_text(
        json.dumps(counts, sort_keys=True, indent=2) + "\n"
    )
    report = dict(
        before=old.name,
        current=new.name,
        identical=len(programs),
        originals=counts["originals"],
        translated=counts["translated"],
        sha256=digest.hexdigest(),
    )
    print(report)
    (out / "judge-inputs.json").write_text(json.dumps(report, indent=2) + "\n")
