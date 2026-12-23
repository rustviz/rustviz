#!/usr/bin/env python3
"""Cross-host determinism check: render fixtures and compare the bytes.

The plugin's output must not depend on the host (macOS, Linux, Windows)
or on the run. `plugin_output_is_deterministic` and
`plugin_output_ignores_line_endings` (rustviz-lib/tests/page_basics.rs) check
one host; this script compares two hosts, or two runs.

Usage:
  scripts/render-manifest.py render ROOT OUT [FIXTURE.rs ...]
      Render each fixture (default: every rustviz-plugin/tests/*.rs and
      */*.rs) with the plugin installed in ROOT (`cargo install --locked
      --path rustviz-plugin --root ROOT`). Writes OUT/manifest.tsv (fixture,
      status, sha256 of the code panel, sha256 of the timeline panel) and
      OUT/<fixture>.tips (each mark's data-rv-id and tooltip, sorted), so a
      difference can be read without the SVGs.
  scripts/render-manifest.py compare OUT_A OUT_B
      List the fixtures whose bytes differ, with their tooltip diffs. Exits 1
      if any differ.

Run `render` twice on one machine and once on another (e.g. a Mac and a
Linux box, with the same commit), then `compare` each pair. Env: JOBS
(parallel renders, default 4).
"""
import difflib, glob, hashlib, html, json, os, re, subprocess, sys, tempfile
from concurrent.futures import ThreadPoolExecutor

REPO = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MARK = re.compile(r'<[^>]*?data-tooltip-text="([^"]*)"[^>]*?data-rv-id="([^"]*)"')


def sha(s):
    return hashlib.sha256(s.encode()).hexdigest()[:16]


def fixture_name(path):
    rel = os.path.relpath(path, os.path.join(REPO, "rustviz-plugin", "tests"))
    return rel[:-3].replace(os.sep, "__").replace("/", "__")


def render(root, out, fixtures):
    tests = os.path.join(REPO, "rustviz-plugin", "tests")
    fixtures = fixtures or sorted(glob.glob(tests + "/*.rs") + glob.glob(tests + "/*/*.rs"))
    toolchain = open(os.path.join(REPO, "rust-toolchain.toml")).read()
    os.makedirs(out, exist_ok=True)
    work = tempfile.mkdtemp(prefix="rv-manifest.")
    # cargo looks for `cargo-rv-plugin` in $CARGO_HOME/bin before PATH.
    home = os.path.join(work, "home")
    os.makedirs(home)
    os.symlink(os.path.join(os.path.abspath(root), "bin"), os.path.join(home, "bin"))

    def one(path):
        name = fixture_name(path)
        proj = os.path.join(work, name)
        os.makedirs(os.path.join(proj, "src"))
        with open(os.path.join(proj, "Cargo.toml"), "w") as f:
            f.write('[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n')
        with open(os.path.join(proj, "rust-toolchain.toml"), "w") as f:
            f.write(toolchain)
        with open(path, newline="") as src, open(os.path.join(proj, "src", "lib.rs"), "w", newline="") as dst:
            dst.write(src.read())
        env = dict(os.environ, CARGO_HOME=home, CARGO_TERM_COLOR="never")
        env.setdefault("RUSTUP_HOME", os.path.join(os.path.expanduser("~"), ".rustup"))
        p = subprocess.run(["cargo", "rv-plugin"], cwd=proj, env=env, capture_output=True, text=True)
        if p.returncode != 0:
            return name, "exit-%d" % p.returncode, "-", "-"
        try:
            d = json.loads(p.stdout)
        except ValueError:
            return name, "unparseable", "-", "-"
        tl = d["timeline_panel"]
        tips = sorted("%s\t%s" % (i, html.unescape(t)) for t, i in MARK.findall(tl))
        with open(os.path.join(out, name + ".tips"), "w", newline="\n") as f:
            f.write("\n".join(tips) + "\n")
        return name, "ok", sha(d["code_panel"]), sha(tl)

    with ThreadPoolExecutor(int(os.environ.get("JOBS", "4"))) as ex:
        rows = sorted(ex.map(one, fixtures))
    with open(os.path.join(out, "manifest.tsv"), "w", newline="\n") as f:
        for r in rows:
            f.write("\t".join(r) + "\n")
    print("%d rendered, %d failed" % (len(rows), sum(r[1] != "ok" for r in rows)))


def compare(a, b):
    load = lambda d: {r.split("\t")[0]: r.rstrip("\n") for r in open(os.path.join(d, "manifest.tsv"))}
    ma, mb = load(a), load(b)
    differ = sorted(n for n in ma.keys() | mb.keys() if ma.get(n) != mb.get(n))
    print("%d fixtures, %s" % (len(ma.keys() | mb.keys()), "identical" if not differ else "%d differ" % len(differ)))
    for n in differ:
        print("DIFF", n, "|", ma.get(n, "missing"), "|", mb.get(n, "missing"))
        ta, tb = (os.path.join(d, n + ".tips") for d in (a, b))
        if os.path.exists(ta) and os.path.exists(tb):
            for line in difflib.unified_diff(open(ta).read().splitlines(), open(tb).read().splitlines(), lineterm="", n=0):
                if not line.startswith(("---", "+++", "@@")):
                    print("    " + line[:300])
    return 1 if differ else 0


if __name__ == "__main__":
    if len(sys.argv) >= 4 and sys.argv[1] == "render":
        render(sys.argv[2], sys.argv[3], sys.argv[4:])
    elif len(sys.argv) == 4 and sys.argv[1] == "compare":
        sys.exit(compare(sys.argv[2], sys.argv[3]))
    else:
        sys.exit(__doc__)
