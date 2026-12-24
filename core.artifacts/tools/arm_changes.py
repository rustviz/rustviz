"""Rebuild the changes to arm ends separately, in order, on every changed drawing.

Run under a single Steve allocation, in the root of a checkout at this step.
Supply a fresh scratch directory, output directory and before/after page folders
(in pairs). Recreate the previous and final drawings too. The list of changes
is relative to 4bf2d99d. Use with the source of the arm-ends step.
"""

import difflib, gzip, json, os, shutil, subprocess, sys
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

old = "4bf2d99d"
scratch, out, *folders = (Path(a).resolve() for a in sys.argv[1:])
root = Path.cwd()
workspace = scratch / "build"
stages = [
    "previous",
    "scope of a moved binding",
    "loop exit and scope position",
    "arm span",
    "silent check with a loan end",
    "end at a guard drop",
    "end at the last holder position",
    "return to the parent lane",
    "close at the shared gap",
]
axes = ["code_panel", "height", "timeline_panel", "claims"]
workers = int(os.environ["STEVEDORE_THREADS"])


def group(path, first):
    if path.endswith("drawing/plan.rs"):
        if first > 398 or first in {364, 368}:
            return 6
        return {119: 6, 121: 6, 181: 6, 193: 4, 218: 8, 384: 8, 398: 5}[first]
    if path.endswith("/ways.rs") and first == 376:
        return 6
    if path.endswith("/lines.rs"):
        if first in {648, 659, 669, 865, 898}:
            return 1
        if 714 <= first <= 722 or first == 750:
            return 6
        if first in {497, 545, 813}:
            return 7
        return 8
    return {
        "limits.rs": 1,
        "structure.rs": 6,
        "rows.rs": 2,
        "source.rs": 3,
        "ways.rs": 5,
        "strokes.rs": 8,
        "graph_page.rs": 8,
        "dataflow.rs": 8,
        "inspect.rs": 8,
        "plugin.rs": 8,
    }[Path(path).name]


def git(*args):
    return subprocess.check_output(["git", *args])


def changes():
    # Read the production inputs. Copy no build outputs and change nothing
    # in the worktree. Each edit belongs to exactly one feature.
    edit = {}
    for name in (
        git("diff", "--name-only", old, "--", "rustviz-plugin").decode().splitlines()
    ):
        if not name.endswith(".rs") or "tests" in Path(name).parts:
            continue
        a = git("show", old + ":" + name).decode().splitlines(True)
        b = (root / name).read_text().splitlines(True)
        parts = []
        for kind, i, j, k, l in difflib.SequenceMatcher(
            None, a, b, autojunk=False
        ).get_opcodes():
            if kind == "equal":
                continue
            if name.endswith("/lines.rs") and i == 864:
                # Adjacent lines. The new Drawn field belongs to the join.
                parts.append((1, i, j - 1, b[k : l - 1]))
                parts.append((8, j - 1, j, b[l - 1 : l]))
            else:
                parts.append((group(name, i + 1), i, j, b[k:l]))
        edit[name] = a, parts
    return edit


def sources(edit, stage):
    for name, (a, parts) in edit.items():
        b, end = [], 0
        for n, i, j, replacement in parts:
            b.extend(a[end:i])
            b.extend(a[i:j] if n > stage else replacement)
            end = j
        b.extend(a[end:])
        content = "".join(b)
        if stage == len(stages) - 1:
            assert content == (root / name).read_text()
        dest = workspace / name
        if not dest.is_file() or dest.read_text() != content:
            dest.parent.mkdir(exist_ok=True, parents=True)
            dest.write_text(content)


def page(d, name):
    return json.loads(gzip.decompress((d / "pages" / (name + ".json.gz")).read_bytes()))


def diff(a, b):
    return [t for t in axes if a[t] != b[t]]


def compare(job):
    key, before, after, name, source = job
    a, b = page(before, name), page(after, name)
    changed = diff(a, b)
    raw_a = a["checks"]["rustc"]
    raw_b = b["checks"]["rustc"]
    updates = []
    for w1, w2 in zip(a["checks"]["witnesses"], b["checks"]["witnesses"], strict=True):
        assert w1["body"] == w2["body"]
        for field in [
            "locations",
            "edges",
            "operations",
            "cuts",
            "decisions",
            "cleanup",
            "releases",
        ]:
            if w1[field] != w2[field]:
                updates.append((w1["body"], field))
    if raw_a != raw_b:
        for w1, w2 in zip(raw_a, raw_b, strict=True):
            updates.extend((w1["body"], "raw." + k) for k in w1 if w1[k] != w2[k])
    return key, dict(axes=changed, compiler=updates)


def replay(job):
    key, before, after, name, source = job
    current = page(before, name)
    result = {}
    errors = []
    for i, label in enumerate(stages):
        next_page = page(scratch / str(i), key)
        delta = diff(current, next_page)
        if delta:
            if i == 0:
                errors.append(["previous", delta])
            else:
                result[label] = delta
        current = next_page
    drift = diff(current, page(after, name))
    if drift:
        errors.append(["current", drift])
    if not result:
        errors.append(["unattributed", []])
    return key, dict(by_step=result, errors=errors)


def main(select=changes, install=sources, record="arm-changes"):
    assert len(folders) % 2 == 0
    rows = {}
    jobs = {}
    summary = {}
    for i in range(0, len(folders), 2):
        before, after = folders[i : i + 2]
        original, new = [
            json.loads((x / "sources.json").read_text()) for x in (before, after)
        ]
        if original.keys() - new.keys():
            raise ValueError("dropped input")
        summary[after.name] = dict(
            compared=len(original), added=sorted(new.keys() - original.keys())
        )
        for name, source in original.items():
            key = after.name + "__" + name
            assert key not in jobs and source == new[name], key
            jobs[key] = (key, before, after, name, source)
    with ProcessPoolExecutor(workers) as pool:
        for key, entry in pool.map(compare, jobs.values(), chunksize=6):
            if entry["axes"] or entry["compiler"]:
                rows[key] = entry
    selected = [j for key, j in jobs.items() if rows.get(key, {}).get("axes")]
    print("Compared", len(jobs), "Replaying", len(selected), flush=True)
    suite = scratch / "suite"
    suite.mkdir(exist_ok=True, parents=True)
    for key, _, _, _, source in selected:
        link = suite / (key + ".rs")
        if not link.exists():
            link.symlink_to(source)
        assert link.resolve() == Path(source)
    assert len(list(suite.glob("*.rs"))) == len(selected)
    edit = select()
    if not workspace.is_dir():
        workspace.mkdir()
        for name in ["Cargo.lock", "rust-toolchain.toml"]:
            shutil.copy(root / name, workspace / name)
        (workspace / "Cargo.toml").write_text(
            '[workspace]\nresolver="2"\nmembers=["rustviz-plugin","rustviz-plugin/page","rustviz-plugin/words"]\n'
        )
        for name in ["rustviz-plugin", "rustviz-plugin/page", "rustviz-plugin/words"]:
            (workspace / name).mkdir(exist_ok=True)
            shutil.copytree(root / name / "src", workspace / name / "src")
            shutil.copy(root / name / "Cargo.toml", workspace / name / "Cargo.toml")
        shutil.copy(
            root / "rustviz-plugin/words/wordings.md",
            workspace / "rustviz-plugin/words/wordings.md",
        )
    env = {
        k: v
        for k, v in os.environ.items()
        if k not in {"GIT_DIR", "GIT_WORK_TREE", "CARGO_TARGET_DIR"}
    }
    for i, label in enumerate(stages):
        print("Step", i, label, flush=True)
        install(edit, i)
        subprocess.run(
            ["cargo", "build", "--offline", "-q", "-p", "rustviz-plugin"],
            cwd=workspace,
            env=env,
            check=True,
        )
        subprocess.run(
            [
                sys.executable,
                "-IB",
                "core.artifacts/tools/pages.py",
                str(scratch / str(i)),
                "--suite",
                str(suite),
                "--driver",
                str(workspace / "target/debug/rv-plugin-driver"),
                "--checks",
            ],
            env=env,
            check=True,
        )
    with ProcessPoolExecutor(workers) as pool:
        for key, entry in pool.map(replay, selected, chunksize=3):
            rows[key].update(entry)
    counts = Counter(what for entry in rows.values() for what in entry["axes"])
    effects = Counter(c for entry in rows.values() for c in entry.get("by_step", []))
    bad = [key for key, entry in rows.items() if entry.get("errors")]
    compiler = Counter(f for entry in rows.values() for b, f in entry["compiler"])
    result = dict(
        baseline=old,
        inputs=summary,
        pages=len(jobs),
        changed=len(selected),
        order=stages,
        axes=counts,
        by_step=effects,
        errors=bad,
        compiler_updated=compiler,
    )
    out.mkdir(exist_ok=True, parents=True)
    (out / (record + ".json")).write_text(
        json.dumps(result, indent=2, sort_keys=True) + "\n"
    )
    (out / (record + ".json.gz")).write_bytes(
        gzip.compress(json.dumps(rows, sort_keys=True).encode(), mtime=0)
    )
    print(result)
    if bad:
        sys.exit(1)


if __name__ == "__main__":
    main()
