#!/usr/bin/env python3
"""rv3_route_check.py over whole folders of programs, on V2 (the default text).

    scripts/rv3_route_corpus.py --out DIR [--jobs 4] [--names FILE] [--cache DIR] NAME...

Each NAME is a program below rustviz-plugin/tests without its `.rs`. Every
one is rendered once with the `cargo rv-plugin` on PATH, with rustc's own
event dump (RV3_RUSTC_EVENTS) beside it, and the drawn routes are checked
against that dump. DIR/findings.tsv gets one row per finding:
family, reason, program, mark, proof. `tests/drawing_routes.rs` compares
them with its list of known flaws.
"""

import argparse
import concurrent.futures
import itertools
import json
import os
import shutil
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from rv3_route_check import Machine, digest, encoded, inspect_program  # noqa: E402
from rv3_route_v2 import explained, marks  # noqa: E402

ROOT = Path(__file__).resolve().parents[1]
FINDINGS = ("missing", "unsupported", "merged")
TESTS = ROOT / "rustviz-plugin/tests"


def cargo_home(tmp):
    """A home of its own (cargo locks the shared one), with the real `bin`."""
    real = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo")
    home = tmp / "cargo-home"
    home.mkdir()
    for name in ("bin", "config.toml", "config"):
        if (real / name).exists():
            (home / name).symlink_to(real / name)
    return home


def render(source):
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        crate = tmp / "user-code"
        (crate / "src").mkdir(parents=True)
        (crate / "src/lib.rs").write_bytes(source)
        (crate / "rust-toolchain.toml").write_bytes((ROOT / "rust-toolchain.toml").read_bytes())
        (crate / "Cargo.toml").write_text('[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n')
        env = {k: v for k, v in os.environ.items() if k not in ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR")}
        env.update(CARGO_HOME=str(cargo_home(tmp)), CARGO_TERM_COLOR="never", RV3_TOOLTIP_V2="1",
                   RV3_CONTRACT="1", RV3_RUSTC_EVENTS=str(tmp / "events.jsonl"))
        run = subprocess.run(["cargo", "rv-plugin"], cwd=crate, env=env, capture_output=True, timeout=300)
        if run.returncode or not run.stdout.strip():
            raise RuntimeError("the plugin failed: " + run.stderr.decode(errors="replace")[-400:])
        events = (tmp / "events.jsonl").read_text(encoding="utf-8").splitlines()
        return json.loads(run.stdout), [json.loads(line) for line in events if line.strip()]


def plugin_build():
    """The plugin's own bytes: a render is good for exactly this build."""
    home = Path(os.environ.get("CARGO_HOME") or Path.home() / ".cargo") / "bin"
    found = shutil.which("cargo-rv-plugin", path=os.pathsep.join([str(home), os.environ.get("PATH", "")]))
    if not found:
        sys.exit("no cargo-rv-plugin on PATH")
    plugin = Path(found).resolve()
    return digest(plugin.read_bytes() + plugin.with_name("rv-plugin-driver").read_bytes())


def rendered(source, cache, build):
    """`render`, kept in `cache` by the source, the build and the settings."""
    if not cache:
        return render(source)
    settings = sorted((k, v) for k, v in os.environ.items() if k.startswith(("RV", "RUSTVIZ")))
    path = cache / (digest(encoded([build, digest(source), settings]).encode()) + ".z")
    if path.exists():
        return json.loads(zlib.decompress(path.read_bytes()))
    panel, bodies = render(source)
    out = {"timeline_panel": panel["timeline_panel"]}, bodies
    part = path.with_suffix(f".{os.getpid()}")
    part.write_bytes(zlib.compress(json.dumps(out).encode(), 3))
    part.replace(path)
    return out


def check(name, cache=None, build=""):
    try:
        source = (TESTS / (name + ".rs")).read_bytes()
        panel, bodies = rendered(source, cache, build)
        result = inspect_program(name, panel, bodies, digest(source))
        dots, machines = marks(panel["timeline_panel"]), {b["body"]: Machine(b) for b in bodies}
        rows, counts = [], dict(result["counts"])
        for row in result["rows"]:
            # `unplaced` and `cosmetic` say what the checker couldn't match
            # or only notes. They are counted, not reported.
            if row["family"] in FINDINGS:
                why = explained(row, dots, machines, source.decode().split("\n"))
                if why is None:
                    rows.append(row)
                else:
                    counts["right: " + why] = counts.get("right: " + why, 0) + 1
        return name, rows, counts, None
    except Exception as e:  # a program that can't be checked is reported, never skipped
        return name, [], {}, type(e).__name__ + ": " + str(e)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--jobs", type=int, default=4)
    p.add_argument("--names", type=Path, help="a file of names, one per line")
    p.add_argument("name", nargs="*")
    p.add_argument("--cache", type=Path, help="keep the renders here")
    args = p.parse_args()
    build = plugin_build()
    if args.cache:
        args.cache.mkdir(parents=True, exist_ok=True)
    names = args.name + (args.names.read_text().split("\n") if args.names else [])
    names = sorted({n for n in names if n})
    if not names:
        p.error("no programs")
    args.out.mkdir(parents=True, exist_ok=True)
    clean = lambda s: s.replace("\t", " ").replace("\n", " ")
    failed, rows, totals = [], [], {}
    with concurrent.futures.ProcessPoolExecutor(args.jobs) as pool:
        for name, found, counts, error in pool.map(check, names, itertools.repeat(args.cache), itertools.repeat(build), chunksize=4):
            if error:
                failed.append(name + "\t" + clean(error))
            for k, v in counts.items():
                totals[k] = totals.get(k, 0) + v
            for r in found:
                marks = " > ".join(x for x in (r["from"], r["to"]) if x) or " ".join(r["marks"][:2])
                rows.append("\t".join(map(clean, (r["family"], r["reason"], name, marks, encoded(r)))))
    (args.out / "findings.tsv").write_text("".join(r + "\n" for r in sorted(rows)), encoding="utf-8")
    (args.out / "failed.tsv").write_text("".join(r + "\n" for r in failed), encoding="utf-8")
    (args.out / "totals.json").write_text(json.dumps(totals, sort_keys=True, indent=2) + "\n", encoding="utf-8")
    print(len(names), "programs,", len(rows), "findings,", len(failed), "failed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
