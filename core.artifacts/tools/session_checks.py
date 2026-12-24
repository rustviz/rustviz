"""Replay compiler input edge cases with two driver builds. Never execute examples."""

import json, os, sys, subprocess, tempfile, hashlib
from pathlib import Path

old, new, out = map(lambda x: Path(x).resolve(), sys.argv[1:])
tc = Path(os.environ["TC"])

linted = """fn main() {
    let mut a = 1;
    let mut b = 2;
    b += a;
    println!("{b}");
}
"""
bounds = """fn big(s: String) -> usize {
    let a = s;
    let b = a;
    let c = || b.len();
    c()
}
fn small(n: u32) -> u32 { n }
"""
mods = {
    "main.rs": "mod side;\nfn main() { let s = String::new(); side::take(s); }\n",
    "side.rs": "pub fn take(value: String) { let end = value; drop(end); }\n",
}
tests = []
for i, attr in enumerate(
    [
        "",
        "#[allow(unused_mut)]",
        "#[expect(unused_mut)]",
        "#![allow(warnings)]",
        "#![allow(unused_mut)]",
        "#![deny(unused_mut)]",
    ]
):
    tests.append(("lint" + str(i), {"main.rs": attr + linted}, None, {}))
for key, amount in [
    (None, None),
    ("RV3_MAX_WORK", "300"),
    ("RV3_MAX_CELLS", "8"),
    ("RV3_MAX_STEPS", "30000"),
    ("RV3_MAX_STEPS", "10000"),
    ("RV3_MAX_STEPS", "5000"),
    ("RV3_MAX_STEPS", "2500"),
    ("RV3_MAX_STEPS", "1000"),
]:
    tests.append(
        (
            f"bound {key} {amount}",
            {"main.rs": bounds},
            None,
            {key: amount} if key else {},
        )
    )
for module in (None, "main.rs", "side.rs"):
    tests.append(("module " + str(module), mods, module, {}))


def run(driver, module, extras, tmp):
    env = {
        k: v
        for k, v in os.environ.items()
        if not k.startswith(("RV3_", "RUSTVIZ", "PLUGIN_ARGS", "RV_"))
    }
    env.update(
        CARGO_PRIMARY_PACKAGE="1",
        PLUGIN_ARGS=json.dumps(dict(write_to_cwd=False, file=module)),
        RV_CLAIMS="1",
        RV3_CHECKS="1",
        RV3_STRICT="1",
        CARGO_CRATE_NAME="user_code",
        CARGO_PKG_NAME="user-code",
        CARGO_MANIFEST_DIR=str(tmp),
        LD_LIBRARY_PATH=str(tc / "lib"),
        **extras,
    )
    cmd = [
        driver / "rv-plugin-driver",
        "--edition=2024",
        "--crate-name=user_code",
        "--crate-type=lib",
        "--emit=metadata",
        "--sysroot=" + str(tc),
        "--out-dir=" + str(tmp),
        "main.rs",
    ]
    process = subprocess.run(
        cmd, cwd=tmp, env=env, capture_output=True, text=True, timeout=45
    )
    if process.returncode:
        return dict(
            status=process.returncode, errors=process.stderr.replace(str(tmp), "<temp>")
        )
    page = json.loads(process.stdout)
    headers = {k[4:]: v for k, v in page["claims"].items() if k.startswith("hdr:")}

    def used(x):
        return [
            a["claim"]["Assigning"]["binding"]["Mutable"]["used"]
            for a in headers.get(x, [])
            if "Assigning" in a["claim"]
        ]

    return dict(
        status=0,
        headers=sorted(headers),
        notes=page.get("notes", []),
        used=(
            [used("a"), used("b")]
            if "a" in headers and "b" in headers and not "s" in headers
            else None
        ),
        unused_warnings=process.stderr.count("does not need to be mutable"),
        full_hash=hashlib.sha256(json.dumps(page, sort_keys=True).encode()).hexdigest(),
    )


results = {}
for test, files, selected, extras in tests:
    with tempfile.TemporaryDirectory() as d:
        for name, src in files.items():
            (Path(d) / name).write_text(src)
        before, after = [run(binary, selected, extras, d) for binary in [old, new]]
    results[test] = after
    if before != after:
        results[test]["before"] = before
    print(
        test,
        after.get("headers"),
        after.get("notes"),
        after.get("used"),
        after.get("status"),
        "match" if before == after else "changed",
        flush=True,
    )
out.mkdir(parents=True, exist_ok=True)
(out / "compiler-inputs.json").write_text(
    json.dumps(results, indent=2, ensure_ascii=False) + "\n"
)
for name, answer in results.items():
    if name == "lint5" and "before" in answer:
        # -Ztrack-diagnostics also names the checker's lint emission site.
        old_location = (
            "-Ztrack-diagnostics: created at rustviz-plugin/src/used_mut.rs:101:5"
        )
        new_location = "-Ztrack-diagnostics: created at rustviz-plugin/src/checker/mutability.rs:197:9"
        previous = answer["before"]
        assert previous["errors"].count(old_location) == 1
        assert answer["errors"] == previous["errors"].replace(
            old_location, new_location
        )
        assert previous["status"] == answer["status"] == 1
    else:
        assert "before" not in answer, (name, answer)
    if name == "lint5":
        assert (
            answer["status"]
            and answer["errors"].count("does not need to be mutable") == 1
        )
    else:
        assert not answer["status"], (name, answer)
    if name.startswith("lint") and name != "lint5":
        assert answer["unused_warnings"] == 0 and answer["used"] == [[False], [True]]
    if name.startswith("module"):
        assert ("value" in answer["headers"]) == (name == "module side.rs")
        assert ("s" in answer["headers"]) != (name == "module side.rs")
assert not results["bound None None"]["notes"]
for kind in ["WORK", "CELLS", "STEPS"]:
    amount = {"WORK": 300, "CELLS": 8, "STEPS": 30000}[kind]
    a = results[f"bound RV3_MAX_{kind} {amount}"]
    assert len(a["notes"]) == 1 and "big" in a["notes"][0], kind
    assert a["headers"] == ["n"], kind
