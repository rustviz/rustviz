"""Replay with the isolated driver built by scripts/rv3_attachment_mutants.py.
Pass its install root (bin -> scratch/target/debug). RUNDIR contains the
combination suite. A crash, skipped statement, or stale output is not a kill."""

import json, os, sys, subprocess, pathlib, tempfile

here = pathlib.Path(__file__).resolve().parent
root = pathlib.Path(os.environ["RUNDIR"]) / "big"
rust = pathlib.Path(sys.argv[1]).resolve()
assert (rust / "bin" / "rv-plugin-driver").is_file()


def render(m, sample, fault, guard=False):
    run = tempfile.mkdtemp(prefix="challenge-" + m + "-", dir=root)
    env = dict(
        os.environ,
        RV_ATTACHMENT_FAULT=fault,
        RV_ATTACHMENT_CHALLENGE=m if guard else "",
        PINNED=str(rust),
        RV3_CONTRACT="1",
        INVENTORY="1",
        SAVELOG="1",
    )
    env.pop("CARGO_TARGET_DIR", None)
    if sample == "proof_inputs":
        env["GENERATED"] = str(pathlib.Path("scripts/attachment-tests").resolve())
    results = subprocess.run(
        [sys.executable, here / "render.py", pathlib.Path(run).name, sample + ".rs"],
        env=env,
        capture_output=True,
        check=True,
        text=True,
    )
    (line,) = results.stdout.splitlines()
    name, status, _ = line.split()
    assert status == "ok", line
    if guard:
        return [
            s
            for s in (pathlib.Path(run) / (name + ".stderr"))
            .read_text()
            .splitlines()
            if s.startswith("GUARD " + m + " ")
        ]
    check = subprocess.run(
        [sys.executable, "scripts/rv3_attachment_words.py", run],
        text=True,
        capture_output=True,
    )
    assert check.returncode in (0, 1) and "Counter(" in check.stderr, check.stderr
    return list(map(json.loads, check.stdout.splitlines()))


arm = "arm_value_after_early_exit_1501"
for m, fixture, reason in [
    ("M01", "list_cursor_mut_reborrow_loop", "inside"),
    ("M11", arm, "certainty"),
    ("M12", "nested_match_inner_arm_moves_outer_field", "certainty"),
    ("M15", "c10_01_largest_generic", "issuer"),
    ("M17", "c10_01_largest_generic", "kind"),
    ("M18", arm, "certainty"),
    ("M23", "c4_08_string_slices", "row"),
    ("M24", "c4_08_string_slices", "row"),
]:
    if sys.argv[2:] and m not in sys.argv[2:]:
        continue
    assert render(m, fixture, "control") == [], m
    bad = render(m, fixture, m)
    assert any(x["issue"] == reason for x in bad), (m, bad)
    print(
        m, fixture, "killed", next(x for x in bad if x["issue"] == reason), flush=True
    )
for i in [2, 3, 4, 5, 6, 7, 8, 9, 10, 13, 14, 16, 19, 20, 21, 22]:
    m = f"M{i:02d}"
    if sys.argv[2:] and m not in sys.argv[2:]:
        continue
    sample = arm if i in (8, 13, 14, 16) else "proof_inputs"
    control = render(m, sample, "control", True)
    fault = render(m, sample, m, True)
    assert control and all(s.endswith("rejected=true") for s in control), (m, control)
    caught = [s for s in control if s.removesuffix("true") + "false" in fault]
    assert caught, (m, control, fault)
    print(m, sample, "killed", caught[0], flush=True)
