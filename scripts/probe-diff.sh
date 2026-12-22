#!/usr/bin/env bash
# Zero-output-change check for refactors: run two plugin builds over every
# fixture and Book snippet and list the snippets whose output differs.
#
# Usage:
#   scripts/probe-diff.sh <old-plugin-root> <new-plugin-root>
#
# A plugin root is the `--root` of `cargo install --locked --path
# rustviz-plugin --root <dir>` (it holds bin/cargo-rv-plugin and
# bin/rv-plugin-driver). Inputs: rustviz-plugin/tests/*.rs and every
# rustviz-plugin/tests/*/*.rs: edition2024/, book/, known_bugs/, rv3_issues/,
# geometry_1907/ and the shapes corpus shapes/ (S0; the structural rounds'
# identity gate must cover it). A new subdirectory is included automatically.
#
# For each snippet and each build it records, per snippet:
#   * the sorted `data-tooltip-text` attributes of the timeline SVG (order
#     ignored),
#   * a hash of the timeline SVG with those attributes removed (geometry,
#     colours, arrows) and a hash of the code-panel SVG,
#   * or, if the plugin fails, the exit code and the last stderr line, so a
#     new crash or a changed compile error also shows up.
# Prints the snippets that differ (with a tooltip diff when the tooltips
# changed) and exits 1; prints "identical" and exits 0 otherwise.
#
# Renders are cached: a successful render's stdout is stored (zlib) under a
# key of the plugin binaries, toolchain file, manifest, source and the
# RV*/RUSTVIZ* and build env vars (the key and layout of rustviz-lib's
# src/render_cache.rs, so the two share entries), in $RV_RENDER_CACHE_DIR or
# ${XDG_CACHE_HOME:-~/.cache}/rustviz/render-cache. The base side of a round
# is then rendered once per base build, not once per probe-diff run.
# RV_RENDER_CACHE=0 renders everything afresh. Failures are never cached.
#
# Env: JOBS (parallel runs, default: the number of cores), KEEP=1 (keep the
# work dir and print its path; it holds the per-snippet records under old/
# and new/, and the scratch crates of the renders not cached), STRIP (a
# Python regex removed from both panels of both builds before comparing:
# `STRIP=' data-rv-[a-z-]+="[^"]*"'` checks that a change adds only the
# `data-rv-*` attributes).

set -euo pipefail

if [ $# -ne 2 ]; then
    echo "usage: $0 <old-plugin-root> <new-plugin-root>" >&2
    exit 2
fi
repo="$(cd "$(dirname "$0")/.." && pwd)"
export RV_REPO="$repo"
export RV_OLD="$(cd "$1" && pwd)"
export RV_NEW="$(cd "$2" && pwd)"
for r in "$RV_OLD" "$RV_NEW"; do
    [ -x "$r/bin/cargo-rv-plugin" ] || { echo "$r/bin/cargo-rv-plugin not found" >&2; exit 2; }
done

work="$(mktemp -d "${TMPDIR:-/tmp}/probe-diff.XXXXXX")"
export RV_WORK="$work"
if [ -z "${KEEP:-}" ]; then trap 'rm -rf "$work"' EXIT; else echo "work dir: $work" >&2; fi

python3 -I - "${JOBS:-0}" <<'PY'
import difflib, glob, hashlib, json, os, re, shutil, subprocess, sys, time, zlib
from concurrent.futures import ThreadPoolExecutor

repo, work = os.environ["RV_REPO"], os.environ["RV_WORK"]
builds = {"old": os.environ["RV_OLD"], "new": os.environ["RV_NEW"]}
tests = os.path.join(repo, "rustviz-plugin", "tests")
snippets = sorted(glob.glob(tests + "/*.rs") + glob.glob(tests + "/*/*.rs"))
toolchain = open(os.path.join(repo, "rust-toolchain.toml")).read()
TT = re.compile(r'data-tooltip-text="([^"]*)"')
STRIP = re.compile(os.environ["STRIP"]) if os.environ.get("STRIP") else None
strip = (lambda s: STRIP.sub("", s)) if STRIP else (lambda s: s)

# cargo looks for `cargo-rv-plugin` in $CARGO_HOME/bin before PATH, so each
# render gets a private CARGO_HOME whose bin is the build under test. (One
# per render, not per build: every cargo run takes an exclusive lock in its
# CARGO_HOME, which held a shared one to about 45 renders a second.)

def h(s):
    return hashlib.sha256(s.encode()).hexdigest()[:16]

# The scratch crate rustviz-lib's run_local writes (SCRATCH_MANIFEST).
MANIFEST = '[package]\nname = "user-code"\nversion = "0.1.0"\nedition = "2024"\n\n[dependencies]\n'

# ── Render cache: the key and layout of rustviz-lib/src/render_cache.rs ──
NOT_IN_KEY = {"RV_RENDER_CACHE", "RV_RENDER_CACHE_DIR", "RV_RENDER_CACHE_MAX_AGE_DAYS", "RV_RENDER_JOBS",
              "RV_RUNNER", "RV_RUNNER_IMAGE", "RV_RUNNER_SCRIPT", "RV_SANDBOX_CMD", "RV_WORKDIR",
              "RV_BIND",
              "RV_BOOK_JOBS", "RV_BOOK_ONLY", "RV_BOOK_DUMP", "RV_RENDER_BUDGET", "RV_ORACLE_CACHE",
              "RV_REPO", "RV_WORK", "RV_OLD", "RV_NEW"}
BUILD_VARS = {"RUSTUP_TOOLCHAIN", "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "CARGO_BUILD_RUSTFLAGS", "RUSTC",
              "CARGO_INCREMENTAL", "CARGO_BUILD_INCREMENTAL", "CARGO_PROFILE_DEV_INCREMENTAL",
              "CARGO_BUILD_RUSTC", "RUSTC_WRAPPER", "CARGO_BUILD_RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER",
              "CARGO_BUILD_RUSTC_WORKSPACE_WRAPPER", "CARGO_BUILD_TARGET", "RUSTC_BOOTSTRAP", "CARGO_VERBOSE"}
def sha(b):
    return hashlib.sha256(b if isinstance(b, bytes) else b.encode()).hexdigest()
def in_key(k):
    return (k.startswith(("RV", "RUSTVIZ")) and k not in NOT_IN_KEY) or k in BUILD_VARS
def writes_files(env):
    f = env.get("RV3_FACTS", "")
    return bool(env.get("RUSTVIZ_DEBUG_LOG")) or f not in ("", "0", "1")
cache_root = None
if os.environ.get("RV_RENDER_CACHE") != "0":
    cache_root = os.path.join(os.environ.get("RV_RENDER_CACHE_DIR") or os.path.join(
        os.environ.get("XDG_CACHE_HOME") or os.path.expanduser("~/.cache"), "rustviz", "render-cache"), "v1")
builds_hash = {}
for tag, root in builds.items():
    plugin = os.path.join(root, "bin", "cargo-rv-plugin")
    driver = os.path.join(os.path.dirname(os.path.realpath(plugin)), "rv-plugin-driver")
    builds_hash[tag] = sha("%s\n%s\n" % (sha(open(plugin, "rb").read()), sha(open(driver, "rb").read())))
def cache_path(tag, src, env):
    if cache_root is None or writes_files(env):
        return None
    m = "rustviz-render-cache v1\nbuild %s\ntoolchain %s\nmanifest %s\n" % (builds_hash[tag], sha(toolchain), sha(MANIFEST))
    for k in sorted(k for k in env if in_key(k)):
        m += "env %s=%s\n" % (k, sha(env[k]))
    m += "src %s\n" % sha(src)
    k = sha(m)
    return os.path.join(cache_root, builds_hash[tag], k[:2], k)
def cache_put(path, out):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    tmp = "%s.tmp.%d.%d" % (path, os.getpid(), time.time_ns())
    try:
        with open(tmp, "wb") as f:
            f.write(zlib.compress(out, 1))
        os.replace(tmp, path)
    except OSError:
        try: os.remove(tmp)
        except OSError: pass
    touch_build(path)
def touch_build(path):
    try: open(os.path.join(os.path.dirname(os.path.dirname(path)), "last-used"), "wb").close()
    except OSError: pass
if cache_root and os.path.isdir(cache_root):
    max_age = 86400 * int(os.environ.get("RV_RENDER_CACHE_MAX_AGE_DAYS") or 7)
    for b in os.listdir(cache_root):
        d = os.path.join(cache_root, b)
        if b in builds_hash.values() or not os.path.isdir(d):
            continue
        stamp = os.path.join(d, "last-used")
        used = os.path.getmtime(stamp if os.path.exists(stamp) else d)
        if time.time() - used > max_age:
            shutil.rmtree(d, ignore_errors=True)
hits = {tag: 0 for tag in builds}

def run(tag, path):
    rel = os.path.relpath(path, tests)
    proj = os.path.join(work, "proj-" + tag, rel[:-3].replace("/", "__"))
    src = open(path).read()
    env = dict(os.environ, CARGO_TERM_COLOR="never")
    cached = cache_path(tag, src, env)
    stdout = None
    if cached and os.path.isfile(cached):
        try:
            stdout = zlib.decompress(open(cached, "rb").read())
            json.loads(stdout)  # (not whole, e.g. cut off by a crash: render again)
            hits[tag] += 1
            touch_build(cached)
        except (ValueError, zlib.error):
            stdout = None
    if stdout is None:
        os.makedirs(os.path.join(proj, "src"))
        open(os.path.join(proj, "Cargo.toml"), "w").write(MANIFEST)
        open(os.path.join(proj, "rust-toolchain.toml"), "w").write(toolchain)
        open(os.path.join(proj, "src", "lib.rs"), "w").write(src)
        home = proj + ".cargo-home"  # (beside the crate, not in it)
        os.makedirs(home)
        os.symlink(os.path.join(builds[tag], "bin"), os.path.join(home, "bin"))
        p = subprocess.run(["cargo", "rv-plugin"], cwd=proj, env=dict(env, CARGO_HOME=home), capture_output=True)
        if not os.environ.get("KEEP"):
            shutil.rmtree(proj, ignore_errors=True)  # its target/ is ~50 inodes
            shutil.rmtree(home, ignore_errors=True)
        if p.returncode != 0:
            last = (p.stderr.decode(errors="replace").strip().splitlines() or [""])[-1]
            return rel, {"fail": "exit %d: %s" % (p.returncode, last), "tooltips": []}
        stdout = p.stdout
        if cached and stdout.strip():
            cache_put(cached, stdout)
    try:
        out = json.loads(stdout)
        tl = strip(out["timeline_panel"])
        rec = {"tooltips": sorted(TT.findall(tl)),
               "timeline": h(TT.sub("", tl)), "code": h(strip(out["code_panel"]))}
    except Exception as e:
        rec = {"fail": "unparseable output: %s" % e, "tooltips": []}
    return rel, rec

jobs = int(sys.argv[1]) or os.cpu_count() or 4
res = {}
with ThreadPoolExecutor(jobs) as ex:
    for tag in builds:
        for rel, rec in ex.map(lambda p: run(tag, p), snippets):
            res.setdefault(rel, {})[tag] = rec
for tag in builds:
    os.makedirs(os.path.join(work, tag), exist_ok=True)
for rel, r in res.items():
    for tag in builds:
        json.dump(r[tag], open(os.path.join(work, tag, rel.replace("/", "__") + ".json"), "w"), indent=1)

diffs = [(rel, r) for rel, r in sorted(res.items()) if r["old"] != r["new"]]
if cache_root:
    print("render cache %s: %s" % (os.path.dirname(cache_root), ", ".join(
        "%s %d/%d hits" % (tag, hits[tag], len(snippets)) for tag in builds)), file=sys.stderr)
print("%d snippets, %s" % (len(res), "identical" if not diffs else "%d differ" % len(diffs)))
for rel, r in diffs:
    o, n = r["old"], r["new"]
    kinds = []
    if o.get("fail") != n.get("fail"):
        kinds.append("failure: %r -> %r" % (o.get("fail"), n.get("fail")))
    if o["tooltips"] != n["tooltips"]:
        kinds.append("tooltips")
    if o.get("timeline") != n.get("timeline") and o["tooltips"] == n["tooltips"]:
        kinds.append("timeline geometry")
    elif o.get("timeline") != n.get("timeline"):
        kinds.append("timeline geometry too")
    if o.get("code") != n.get("code"):
        kinds.append("code panel")
    print("DIFF %s: %s" % (rel, "; ".join(kinds)))
    for line in difflib.unified_diff(o["tooltips"], n["tooltips"], "old", "new", lineterm="", n=0):
        if not line.startswith(("---", "+++", "@@")):
            print("    " + line)
sys.exit(1 if diffs else 0)
PY
