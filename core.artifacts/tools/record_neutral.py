"""Run the independent properties, retaining every verdict and transformation.

Set OTHER to the directory holding the reader's invariance.py, shrink.py,
reader_check.py and progen.py. Pass exactly the same arguments as to
invariance.py, one property per invocation. Use a fresh cache directory
for each driver. Worker arguments, results and verdicts pass through.
"""

import concurrent.futures, functools, gzip, hashlib, json, os, sys
from pathlib import Path

folder = Path(os.environ["OTHER"])
sys.path.insert(0, str(folder))
import invariance as iv


class KeepExcess:
    """Retain the generator's last, unused candidates outside its cache."""

    def __getattr__(self, k):
        return getattr(os, k)

    def unlink(self, path):
        src = Path(path)
        dest = Path(os.environ["RUNDIR"]) / "trash" / (src.parents[1].name + "-unused")
        dest.mkdir(exist_ok=True, parents=True)
        assert src.parent.name in ("pages", "src")
        assert not (dest / src.name).exists()
        src.rename(dest / src.name)


def collect(fn, scratch, inputs):
    render = iv.shrink.render_page
    got = []

    def record(src, *args, **kwargs):
        r = render(src, *args, **kwargs)
        got.append(
            (
                src,
                r.get("timeline_panel", ""),
                r["status"],
                "" if r["status"] == "ok" else str(r)[:1400],
            )
        )
        return r

    iv.shrink.render_page = record
    try:
        result = fn(inputs)
    finally:
        iv.shrink.render_page = render
    if got:
        with gzip.open(
            scratch / (result["prog_id"] + ".json.gz"), "wt", compresslevel=2
        ) as f:
            json.dump(got, f, ensure_ascii=False, separators=(",", ":"))
    return result


class Report(concurrent.futures.ProcessPoolExecutor):
    def map(self, fn, *args, **kwargs):
        assert fn.__name__ in ("_prop3_worker", "_prop4_worker", "_prop5_worker")
        write = functools.partial(collect, fn, scratch)
        with gzip.open(scratch / "results.jsonl.gz", "wt", compresslevel=4) as f:
            for item in super().map(write, *args, **kwargs):
                print(
                    json.dumps(item, ensure_ascii=False, separators=(",", ":")), file=f
                )
                yield item


if __name__ == "__main__":
    root = Path(sys.argv[sys.argv.index("--cache-dir") + 1])
    iv.os = KeepExcess()
    if "RV_SOURCE_MAP" in os.environ:
        iv.CORPUS_SOURCES_JSON = os.environ["RV_SOURCE_MAP"]
    if "--build-cache" in sys.argv:
        root.mkdir(exist_ok=True, parents=True)
        scripts = {
            name: hashlib.sha256((folder / (name + ".py")).read_bytes()).hexdigest()
            for name in ["invariance", "reader_check", "progen", "shrink"]
        }
        (root / "tools.json").write_text(
            json.dumps(scripts, indent=2, sort_keys=True) + "\n"
        )
        iv.main()
    else:
        prop = sys.argv[sys.argv.index("--prop") + 1]
        wording = (
            sys.argv[sys.argv.index("--wording") + 1]
            if "--wording" in sys.argv
            else "1"
        )
        scratch = root / ("prop" + prop + "w" + wording)
        scratch.mkdir()
        iv.ProcessPoolExecutor = Report
        iv.main()
        raw = (root / ("prop_" + prop + ".json")).read_bytes()
        (scratch / "summary.json").write_bytes(raw)
        summary = json.loads(raw)
        count = len(json.loads((root / "manifest.json").read_bytes())["programs"])
        seen = set()
        with gzip.open(scratch / "results.jsonl.gz", "rt") as f:
            for line in f:
                item = json.loads(line)
                name = item["prog_id"]
                assert name not in seen
                seen.add(name)
        assert len(seen) == count, (len(seen), count)
        for key in ("counts", "bc_counts", "fmt_counts"):
            if key in summary:
                assert sum(summary[key].values()) == count
