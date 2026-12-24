"""Recompile every transformed input that did not produce a page.

Run inside the toolchain checkout, with the same OTHER, helper scripts
and arguments as neutral_audit.py. No verdict from the reader is changed.
"""

import sys, tempfile, gzip, os, json, subprocess, re, hashlib
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import xml.etree.ElementTree as ET

sys.path.insert(0, os.environ["OTHER"])
import invariance as check


def retry(spec):
    name, kind, infile, edition = spec
    data = json.load(gzip.open(infile))
    out = []
    with tempfile.TemporaryDirectory() as wd:
        f = Path(wd) / "example.rs"
        for pos, (src, svg, status, err) in enumerate(data):
            if status == "ok":
                continue
            f.write_text(src)
            try:
                p = subprocess.run(
                    [
                        "rustc",
                        "--edition=" + edition,
                        "--crate-name",
                        "user_code",
                        "--crate-type=lib",
                        "--emit=metadata",
                        "--cap-lints=allow",
                        "--error-format=json",
                        "-o",
                        str(f.with_suffix(".rmeta")),
                        str(f),
                    ],
                    capture_output=True,
                    timeout=45,
                )
            except subprocess.TimeoutExpired:
                out.append(
                    dict(
                        name=name,
                        kind=kind,
                        edition=edition,
                        position=pos,
                        status=status,
                        code="timeout",
                        driver=err,
                        src=src,
                    )
                )
                continue
            errors = []
            for l in p.stderr.splitlines():
                if not l.startswith(b"{"):
                    continue
                d = json.loads(l)
                if d.get("level") != "error":
                    continue
                if d["message"].startswith("aborting due to"):
                    continue
                errors.append(
                    [(d.get("code") or {}).get("code", ""), d["message"][:192]]
                )
            row = dict(
                name=name,
                kind=kind,
                edition=edition,
                position=pos,
                status=status,
                code=p.returncode,
                errors=errors,
                sha256=hashlib.sha256(src.encode()).hexdigest(),
            )
            if not errors or status != "compile_err" or p.returncode != 1:
                row.update(src=src, driver=err)
            out.append(row)
    assert out, spec
    return out


def difference(a, b):
    def all_marks(svg):
        d = {
            x.attrib["data-rv-id"]: x.attrib
            for x in ET.fromstring(svg).iter()
            if "data-rv-id" in x.attrib
        }
        return d

    l, r = all_marks(a), all_marks(b)
    diff = []
    for k in l.keys() | r.keys():
        if l.get(k) == r.get(k):
            continue
        diff.append(dict(key=k, before=l.get(k), after=r.get(k)))
    return diff


def sensitivity(root, out):
    report = {}
    for label in ("prop3w1", "prop4w1", "prop4w2", "prop5w1"):
        p = json.load(gzip.open(out / (label + ".json.gz")))["planted_faults"]
        for what, row in (p.items() if label.startswith("prop3") else [(label, p)]):
            if not row:
                continue
            name = row["prog_id"]
            for fault, (found, cause) in row["results"].items():
                report[what + "/" + fault] = dict(id=name, detected=found, cause=cause)
                if found:
                    continue
                assert label == "prop5w1"
                a, b = check.load_cached(str(root), name)
                transformed, meta = check.transform_prop5(a)
                items = json.load(gzip.open(root / label / (name + ".json.gz")))
                assert items[-1][0] == transformed
                s = items[-1][1]
                assert check.compare_prop5(b, s, meta, name) is None
                t = check.plant_svg_fault(s, fault)
                assert t and t != s
                assert check.compare_prop5(b, t, meta, name) is None
                changes = difference(s, t)
                assert len(changes) == 1, changes
                report[what + "/" + fault].update(change=changes[0])
    return report


if __name__ == "__main__":
    root, out = map(Path, sys.argv[1:])
    manifest = json.loads((root / "manifest.json").read_bytes())["programs"]
    jobs = []
    for label in ["prop3w1", "prop4w1", "prop4w2", "prop5w1"]:
        with gzip.open(out / (label + ".jsonl.gz")) as fp:
            for x in map(json.loads, fp):
                if not any(
                    v == "trans_compile_err"
                    for k, v in x.items()
                    if k.endswith("status")
                ):
                    continue
                n = x["prog_id"]
                jobs.append(
                    (
                        n,
                        x.get("kind", label),
                        root / label / (n + ".json.gz"),
                        manifest[n]["edition"],
                    )
                )
    counts = Counter()
    codes = Counter()
    kept = []
    with ProcessPoolExecutor(int(os.environ["STEVEDORE_THREADS"])) as pool, gzip.open(
        out / "exceptions.jsonl.gz", "wt"
    ) as fp:
        for rows in pool.map(retry, jobs, chunksize=3):
            for r in rows:
                counts[r["kind"], r["status"], str(r["code"])] += 1
                if r.get("errors"):
                    codes[r["errors"][0][0]] += 1
                if "src" in r:
                    kept.append(r)
                print(json.dumps(r), file=fp)
    sensitivity_checks = sensitivity(root, out)
    data = dict(
        program_pairs=len(jobs),
        retries=[[*k, v] for k, v in sorted(counts.items())],
        first_error=codes,
        look_at=kept,
        controls=sensitivity_checks,
    )
    (out / "exceptions.json").write_text(json.dumps(data, indent=2) + "\n")
    print(
        len(jobs),
        counts,
        codes,
        len(kept),
        Counter(v["detected"] for v in sensitivity_checks.values()),
    )
